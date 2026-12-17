//! Fila das páginas lidas online (M08): a página que a pessoa está vendo passa na frente.
//!
//! Antes, a vaga entre as 4 buscas simultâneas ia para quem chegasse primeiro, e uma página distante podia
//! ocupar o lugar da que estava na tela. Agora cada pedido espera numa fila ordenada pela distância até a
//! página em foco do capítulo (a de agora e as seguintes primeiro, as anteriores depois), e quem ficou longe
//! depois de um salto desiste, liberando a fila. Um pedido feito depois do último salto nunca desiste: ele
//! pode ter chegado antes do aviso do novo foco.

use std::collections::HashMap;
use std::sync::{Condvar, Mutex};

use crate::error::{AppError, AppResult};

/// Buscas de página ao mesmo tempo, como antes.
const SLOTS: usize = 4;
/// Até onde, a partir do foco, um pedido antigo continua valendo.
pub const BEHIND: usize = 4;
pub const AHEAD: usize = 20;
/// Capítulos lembrados. Passando disso, esquece todos (quem está lendo avisa de novo na próxima página).
const MAX_FOCUSED: usize = 16;

struct Ticket {
    id: u64,
    chapter: i64,
    index: usize,
    /// Geração do foco quando o pedido chegou.
    born: u64,
}

#[derive(Clone, Copy)]
struct Focus {
    index: usize,
    generation: u64,
}

#[derive(Default)]
struct State {
    used: usize,
    focus: HashMap<i64, Focus>,
    waiting: Vec<Ticket>,
    next_ticket: u64,
    generation: u64,
}

impl State {
    fn rank(&self, ticket: &Ticket) -> (usize, u64) {
        let distance = match self.focus.get(&ticket.chapter) {
            Some(focus) if ticket.index >= focus.index => (ticket.index - focus.index) * 2,
            Some(focus) => (focus.index - ticket.index) * 2 + 1,
            None => ticket.index * 2,
        };
        (distance, ticket.id)
    }

    /// Ficou longe de um foco que mudou depois do pedido.
    fn abandoned(&self, ticket: &Ticket) -> bool {
        self.focus.get(&ticket.chapter).is_some_and(|focus| {
            focus.generation > ticket.born && (ticket.index + BEHIND < focus.index || ticket.index > focus.index + AHEAD)
        })
    }

    fn best(&self) -> Option<u64> {
        self.waiting.iter().min_by_key(|ticket| self.rank(ticket)).map(|ticket| ticket.id)
    }
}

#[derive(Default)]
pub struct PageQueue {
    state: Mutex<State>,
    changed: Condvar,
}

pub struct QueuePermit<'a>(&'a PageQueue);

impl Drop for QueuePermit<'_> {
    fn drop(&mut self) {
        self.0.lock().used -= 1;
        self.0.changed.notify_all();
    }
}

impl PageQueue {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A página que a pessoa está vendo neste capítulo.
    pub fn set_focus(&self, chapter: i64, index: usize) {
        let mut state = self.lock();
        if state.focus.get(&chapter).is_some_and(|focus| focus.index == index) {
            return;
        }
        if state.focus.len() >= MAX_FOCUSED && !state.focus.contains_key(&chapter) {
            state.focus.clear();
        }
        state.generation += 1;
        let generation = state.generation;
        state.focus.insert(chapter, Focus { index, generation });
        drop(state);
        self.changed.notify_all();
    }

    /// Espera a vez desta página. Desiste (`page_skipped`) se a leitura foi para longe enquanto esperava.
    pub fn enter(&self, chapter: i64, index: usize) -> AppResult<QueuePermit<'_>> {
        let mut state = self.lock();
        let id = state.next_ticket;
        state.next_ticket += 1;
        let born = state.generation;
        state.waiting.push(Ticket { id, chapter, index, born });
        loop {
            let position = state.waiting.iter().position(|ticket| ticket.id == id).expect("o pedido está na fila");
            if state.abandoned(&state.waiting[position]) {
                state.waiting.remove(position);
                drop(state);
                self.changed.notify_all();
                return Err(AppError::user("page_skipped", "A leitura foi para outra parte do capítulo antes desta página."));
            }
            if state.used < SLOTS && state.best() == Some(id) {
                state.waiting.remove(position);
                state.used += 1;
                drop(state);
                // Outra vaga pode ter sobrado para o próximo da fila.
                self.changed.notify_all();
                return Ok(QueuePermit(self));
            }
            state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::Duration;

    /// Ocupa todas as vagas, enfileira pedidos e solta uma vaga por vez, anotando a ordem de entrada.
    fn order(queue: &Arc<PageQueue>, requests: &[(i64, usize)], before_release: impl FnOnce(&PageQueue)) -> Vec<Result<usize, String>> {
        let held: Vec<_> = (0..SLOTS).map(|i| queue.enter(99, i).unwrap()).collect();
        let (tx, rx) = mpsc::channel();
        let mut threads = Vec::new();
        for &(chapter, index) in requests {
            let shared = queue.clone();
            let tx = tx.clone();
            threads.push(std::thread::spawn(move || {
                let result = shared.enter(chapter, index).map_err(|e| e.code().to_string());
                match result {
                    Ok(permit) => {
                        tx.send(Ok(index)).unwrap();
                        // Segura a vaga até o teste soltar a próxima.
                        std::thread::sleep(Duration::from_millis(30));
                        drop(permit);
                    }
                    Err(code) => tx.send(Err(code)).unwrap(),
                }
            }));
            // Um de cada vez, na ordem: as vagas estão todas presas, então a fila só cresce.
            while queue.lock().waiting.len() < threads.len() {
                std::thread::yield_now();
            }
        }
        before_release(queue);
        let mut seen = Vec::new();
        // Solta uma vaga só: as outras três continuam presas, então entra um por vez.
        let mut held = held.into_iter();
        drop(held.next());
        for _ in requests {
            seen.push(rx.recv_timeout(Duration::from_secs(5)).unwrap());
        }
        drop(held);
        for thread in threads {
            thread.join().unwrap();
        }
        seen
    }

    #[test]
    fn the_page_in_focus_goes_first_then_the_next_ones_then_the_previous() {
        let queue = Arc::new(PageQueue::default());
        queue.set_focus(1, 30);
        let seen = order(&queue, &[(1, 33), (1, 29), (1, 31), (1, 30)], |_| {});
        assert_eq!(seen, [Ok(30), Ok(31), Ok(29), Ok(33)]);
    }

    #[test]
    fn after_a_jump_far_pages_give_up_and_the_new_one_goes_first() {
        let queue = Arc::new(PageQueue::default());
        queue.set_focus(1, 3);
        let seen = order(&queue, &[(1, 4), (1, 5), (1, 2), (1, 40)], |queue| queue.set_focus(1, 40));
        let skipped = seen.iter().filter(|r| matches!(r, Err(code) if code == "page_skipped")).count();
        assert_eq!(skipped, 3, "{seen:?}");
        assert_eq!(seen.iter().find(|r| r.is_ok()), Some(&Ok(40)));
    }

    #[test]
    fn a_request_made_after_the_jump_but_before_the_notice_still_waits() {
        let queue = Arc::new(PageQueue::default());
        queue.set_focus(1, 3);
        // Pede a 40 antes de o foco mudar: não desiste, só fica no fim da fila.
        let seen = order(&queue, &[(1, 40), (1, 4)], |_| {});
        assert_eq!(seen, [Ok(4), Ok(40)]);
    }

    #[test]
    fn chapters_without_focus_go_in_page_order() {
        let queue = Arc::new(PageQueue::default());
        let seen = order(&queue, &[(2, 5), (2, 0), (2, 2)], |_| {});
        assert_eq!(seen, [Ok(0), Ok(2), Ok(5)]);
    }
}
