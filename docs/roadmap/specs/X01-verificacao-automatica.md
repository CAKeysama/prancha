# X01. Passagem automática da verificação anti-robô

| | |
|---|---|
| Identificador | X01 (fora do plano original) |
| Status | `TESTING` (versão 0.31.0) |
| Prioridade | P1 (pedido do mantenedor) |
| Complexidade | M |
| Depende de | nada |
| Tipo de mudança | `feat` |
| Origem | Decisão de 16/12/2026, revendo a seção 7 da [auditoria](../../audits/MIHON_COMPARISON.md) |

## 1. Problema

Muitos sites das fontes do Mihon ficam atrás da verificação anti-robô do Cloudflare. O servidor das fontes (Suwayomi) não passa por ela sozinho, então a obra ou o capítulo falhava com "Este site pede uma verificação anti-robô" e a pessoa precisava clicar em "Verificar no site", esperar a janela e tentar de novo. Com várias fontes e a verificação expirando, isso virava rotina.

A auditoria tinha deixado o contorno automático fora do plano. O mantenedor reviu a decisão.

## 2. O que já existe e deve ser preservado

- "Verificar no site" (janela `verificacao`, manual): continua como reserva quando a passagem automática não basta.
- A janela do site não alcança nada do app (o protocolo `prancha://` recusa outras janelas) e é anônima.
- O agente do navegador da janela é o mesmo do servidor (`suwayomi::USER_AGENT`): a liberação do Cloudflare vale só para o mesmo navegador.
- As extensões próprias (WebAssembly) e as regras de rede delas não mudam.

## 3. Como o Mihon resolve (referência)

No Android, o Mihon intercepta a resposta do desafio e carrega a página numa WebView escondida até o cookie `cf_clearance` aparecer. No servidor, o Suwayomi delega a um serviço externo no protocolo do FlareSolverr. Nada foi copiado: o Prancha implementa o lado do serviço desse protocolo (público e documentado) e usa a janela do navegador do sistema que já tinha.

## 4. Desenho

- **Endereço local** (`extensions/solver.rs`): na abertura do app, um servidor HTTP mínimo em 127.0.0.1, porta aleatória, com um segredo aleatório de 128 bits no caminho; sem o segredo, 404. Corpo limitado a 64 KB. Atende `request.get` e responde a `sessions.*` sem guardar nada.
- **Servidor das fontes**: inicia com `flareSolverrEnabled=true`, `flareSolverrUrl` apontando para esse endereço e `flareSolverrTimeout=40`. Sem o endereço (testes, ou porta indisponível), fica desligado como antes.
- **Janela** (`commands::solve_automatically`): abre o site no navegador do sistema, anônima, fora da tela (-32000, -32000), sem foco e fora da barra de tarefas, com o agente do servidor. A cada 300 ms lê os cookies; com `cf_clearance`, fecha e devolve os cookies e o agente. Até 25 s; se o site pedir um clique, desiste.
- **Limites**: só sites públicos em HTTPS (`Net::check`); uma janela por vez (nem quando a manual está aberta); a liberação de um site vale 60 s para os pedidos seguintes, sem abrir outra janela.
- **Falha**: a resposta de erro tem "Cloudflare" no texto, o Prancha a reconhece como `source_protected` e a tela mostra "Verificar no site". A mensagem passou a ser "Este site pede uma verificação anti-robô que não passou sozinha. Faça a verificação no site."
- **Opção**: Plugins › Acesso aos sites › "Passar sozinho pela verificação anti-robô" (`sources.autoVerify`, ligada por padrão). Desligada, o endereço responde com erro e tudo fica como antes, sem reiniciar o servidor.

## 5. Arquivos

`src-tauri/src/extensions/solver.rs` (novo), `extensions/mod.rs`, `extensions/suwayomi.rs` (`solver_url`, `solver_settings`, mensagem), `commands.rs` (`solve_automatically`, `cookies_of`, `has_clearance`), `lib.rs` (`start_solver`); `src/domain/settings.ts`, `src/features/online/PluginsScreen.tsx`.

Sem dependência nova e sem migração.

## 6. Critérios de aceitação

1. Uma fonte atrás de um desafio que se resolve sozinho abre sem a pessoa fazer nada.
2. Um desafio que pede clique termina em "Verificar no site", em até ~25 s.
3. Nenhum processo local sem o segredo consegue abrir a janela.
4. Desligar a opção volta ao comportamento anterior.

## 7. Testes

Rust: protocolo (`request.get`, `sessions.*`, comando desconhecido, JSON inválido), resposta de sucesso e de erro, endereços recusados (HTTP, IP local, nome local, `file:`), leitura do pedido com limites, e o servidor local de ponta a ponta (segredo, reaproveitamento da liberação recente, erro sem cache, endereço local sem abrir janela); configurações do servidor com e sem o endereço. Vitest: a opção vem ligada e grava ao desligar.

Faltam: conferir no Windows, com WebView2 e uma fonte real atrás do Cloudflare, que a janela fora da tela passa o desafio e que o Suwayomi usa os cookies devolvidos. O protocolo seguiu a documentação pública do FlareSolverr; o código do cliente no Suwayomi não pôde ser lido daqui.

## 8. Riscos e desvios

- Passar pela verificação de forma automática pode contrariar os termos de alguns sites. O Prancha não resolve desafios por conta própria nem usa serviços de terceiros: quem passa é o navegador do sistema, como passaria a pessoa, e um desafio que pede interação continua com ela.
- Se o Cloudflare voltar a desafiar o servidor mesmo com o cookie (por diferença de conexão entre o Java e o navegador), a passagem automática não resolve e a reserva manual também não; nesse caso, a tela mostra que o site recusa o Prancha.
