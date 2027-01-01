//! A conta das recomendações, sem banco nem rede: o gosto vira pesos por gênero, cada candidata ganha uma nota e a
//! prateleira evita obras parecidas demais entre si.
//!
//! - **Gosto:** a soma dos gêneros das obras da pessoa, cada uma com o peso dela ([`weight`]). Um gênero raro entre as
//!   candidatas diz mais do que um que quase todas têm (TF-IDF).
//! - **Nota:** semelhança com o gosto e, em parte menor, a popularidade na fonte.
//! - **Variedade:** MMR, que troca um pouco da nota por diferença em relação ao que já entrou.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::extensions::similar::title_key;

/// Parte da nota que vem do gosto. O resto é popularidade.
const TASTE: f64 = 0.8;
/// Parte da escolha que vem da nota. O resto é diferença para o que já entrou na prateleira.
const RELEVANCE: f64 = 0.7;
/// Entre quantas das melhores a prateleira é montada, e entre quantas é a continuação dela ("Ver tudo").
const SHELF_POOL: usize = 30;
const MORE_POOL: usize = 60;
/// O peso de uma leitura cai pela metade neste prazo, até sobrar [`WEIGHT_FLOOR`].
const HALF_LIFE_DAYS: f64 = 90.0;
const WEIGHT_FLOOR: f64 = 0.25;
/// Uma obra guardada e ainda sem capítulo lido também diz algo do gosto.
const MIN_SIGNAL: f64 = 0.25;
/// Quanto uma recusada tira dos gêneros dela.
const DISMISSED_WEIGHT: f64 = 1.0;
/// Quem apareceu e continua fora da biblioteca desce um pouco a cada dia, até metade da nota.
const SHOWN_FACTOR: f64 = 0.9;
const SHOWN_FLOOR: f64 = 0.5;

/// Conteúdo explícito só é sugerido a quem já lê.
const EXPLICIT: &str = "adulto";

/// Nomes que as fontes dão ao mesmo gênero, em português, inglês e espanhol, já sem acentos e em minúsculas.
/// O que não está aqui vale com o próprio nome.
const SAME_GENRE: &[(&str, &[&str])] = &[
    ("acao", &["action", "accion"]),
    ("animais", &["animals", "animales"]),
    ("apocalipse", &["post apocalyptic", "pos apocaliptico", "apocalypse", "apocalipsis"]),
    ("artes marciais", &["martial arts", "artes marciales"]),
    ("aventura", &["adventure", "adventures"]),
    ("comedia", &["comedy"]),
    ("crime", &["crimen", "policial", "police"]),
    ("culinaria", &["cooking", "gourmet", "cocina", "gastronomia", "food"]),
    ("demonios", &["demons", "demon"]),
    ("esportes", &["sports", "sport", "esporte", "deportes", "deporte"]),
    ("fantasia", &["fantasy"]),
    ("ficcao cientifica", &["sci fi", "scifi", "science fiction", "ciencia ficcion"]),
    ("filosofico", &["philosophical", "filosofia"]),
    ("garotos magicos", &["magical girls", "mahou shoujo", "garotas magicas"]),
    ("harem", &["haren"]),
    ("harem reverso", &["reverse harem"]),
    ("historico", &["historical", "historia", "history"]),
    ("jogos", &["games", "game", "video games", "videogames", "juegos"]),
    ("long strip", &["webtoon", "webtoons", "manhwa", "manhua", "tira longa"]),
    ("magia", &["magic", "magica"]),
    ("medico", &["medical", "medicina"]),
    ("militar", &["military", "militares"]),
    ("misterio", &["mystery"]),
    ("monstros", &["monsters", "monstruos"]),
    ("musica", &["music", "musical"]),
    ("psicologico", &["psychological"]),
    ("reencarnacao", &["reincarnation", "reencarnacion"]),
    ("romance", &["romantic", "romantico"]),
    ("samurai", &["samurais"]),
    ("slice of life", &["vida cotidiana", "cotidiano", "recuentos de la vida", "fatia de vida"]),
    ("sobrenatural", &["supernatural"]),
    ("sobrevivencia", &["survival", "supervivencia"]),
    ("superpoderes", &["super power", "super powers", "superpower", "superhero", "super heroi", "super herois", "super poderes"]),
    ("suspense", &["thriller", "suspenso"]),
    ("tragedia", &["tragedy"]),
    ("vampiros", &["vampires", "vampire", "vampiro"]),
    ("viagem no tempo", &["time travel", "viajes en el tiempo"]),
    ("vida escolar", &["school life", "escolar", "school", "vida escolar colegial"]),
    ("vilania", &["villainess", "vila", "villana"]),
    ("vinganca", &["revenge", "venganza"]),
    ("artes marciais wuxia", &["wuxia"]),
    ("zumbis", &["zombies", "zumbi", "zombie"]),
    ("boys love", &["boys love", "bl", "yaoi", "shounen ai"]),
    ("girls love", &["girls love", "gl", "yuri", "shoujo ai"]),
    (EXPLICIT, &["adult", "hentai", "smut", "erotica", "erotico", "erotic", "pornographic", "porn", "18", "adulto 18", "r18"]),
];

/// Etiquetas que falam da edição, do formato ou do andamento, e não do gosto.
const NOT_TASTE: &[&str] = &[
    "full color", "colorido", "color", "official colored", "fan colored", "adaptation", "adaptacao", "adaptacion", "award winning", "premiado", "web comic", "webcomic", "user created", "self published", "4 koma", "oneshot",
    "one shot", "anthology", "antologia", "doujinshi", "manga", "mangas", "comic", "comics", "hq", "hqs", "novel", "light novel", "completo", "completed", "em andamento", "ongoing", "em lancamento", "hiato", "hiatus",
    "novo", "new", "popular", "destaque", "traduzido", "outros", "other", "others",
];

/// O nome único de um gênero, ou `None` quando a etiqueta não diz nada do gosto.
pub(crate) fn canonical(genre: &str) -> Option<String> {
    let key = title_key(genre);
    if key.is_empty() || NOT_TASTE.contains(&key.as_str()) {
        return None;
    }
    let known = SAME_GENRE.iter().find(|(name, others)| *name == key || others.contains(&key.as_str()));
    Some(known.map_or(key, |(name, _)| (*name).to_string()))
}

pub fn canonical_genres(genres: &[String]) -> BTreeSet<String> {
    genres.iter().filter_map(|genre| canonical(genre)).collect()
}

/// O que a pessoa fez com uma obra da biblioteca.
pub struct Signals {
    pub favorite: bool,
    pub following: bool,
    pub chapters_read: i64,
    pub idle_days: f64,
}

/// Largar uma obra no começo não conta contra ela: pode ter sido falta de tempo, e ela só pesa pouco.
pub fn weight(signals: &Signals) -> f64 {
    let mut signal = (signals.chapters_read as f64 / 25.0).clamp(0.0, 4.0);
    if signals.favorite {
        signal += 3.0;
    }
    if signals.following {
        signal += 2.0;
    }
    signal.max(MIN_SIGNAL) * 0.5f64.powf(signals.idle_days.max(0.0) / HALF_LIFE_DAYS).max(WEIGHT_FLOOR)
}

/// Uma obra da biblioteca com gêneros conhecidos.
#[derive(Debug, Clone)]
pub struct Liked {
    pub title: String,
    pub genres: BTreeSet<String>,
    pub weight: f64,
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub genres: BTreeSet<String>,
    /// 1 para a primeira da lista de populares, caindo até 0. A que só veio das recentes fica com 0.
    pub popularity: f64,
    /// Em quantas prateleiras já apareceu sem entrar na biblioteca.
    pub shown: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub candidate: usize,
    /// A obra da biblioteca que mais puxou esta.
    pub because: usize,
}

type Vector = BTreeMap<String, f64>;

fn unit(mut vector: Vector) -> Vector {
    let norm = vector.values().map(|x| x * x).sum::<f64>().sqrt();
    if norm > 0.0 {
        vector.values_mut().for_each(|x| *x /= norm);
    }
    vector
}

fn dot(a: &Vector, b: &Vector) -> f64 {
    a.iter().filter_map(|(genre, x)| b.get(genre).map(|y| x * y)).sum()
}

/// As candidatas que merecem aparecer, na ordem, com até `wanted` obras das quais `shelf` formam a prateleira.
/// Só entra quem tem algum gênero em comum com o gosto.
pub fn rank(library: &[Liked], dismissed: &[BTreeSet<String>], candidates: &[Candidate], shelf: usize, wanted: usize) -> Vec<Pick> {
    // A raridade de cada gênero entre as candidatas. O +1 fora do logaritmo mantém na conta o gênero que todas têm:
    // com poucas candidatas de uma fonte só, ele pode ser o único em comum.
    let mut having: HashMap<&str, usize> = HashMap::new();
    for genre in candidates.iter().flat_map(|candidate| &candidate.genres) {
        *having.entry(genre).or_default() += 1;
    }
    let rarity = |genre: &str| ((1 + candidates.len()) as f64 / (1 + having.get(genre).copied().unwrap_or(0)) as f64).ln() + 1.0;
    let vector = |genres: &BTreeSet<String>| unit(genres.iter().map(|genre| (genre.clone(), rarity(genre))).collect());

    let liked: Vec<Vector> = library.iter().map(|work| vector(&work.genres)).collect();
    let mut profile = Vector::new();
    for (work, genres) in library.iter().zip(&liked) {
        for (genre, x) in genres {
            *profile.entry(genre.clone()).or_default() += work.weight * x;
        }
    }
    let reads_explicit = profile.contains_key(EXPLICIT);
    for genres in dismissed.iter().map(vector) {
        for (genre, x) in genres {
            if let Some(total) = profile.get_mut(&genre) {
                *total = (*total - DISMISSED_WEIGHT * x).max(0.0);
            }
        }
    }
    let profile = unit(profile);

    let mut scored: Vec<(usize, f64, Vector)> = candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| reads_explicit || !candidate.genres.contains(EXPLICIT))
        .filter_map(|(index, candidate)| {
            let genres = vector(&candidate.genres);
            let taste = dot(&profile, &genres);
            let seen = SHOWN_FACTOR.powi(candidate.shown.min(100) as i32).max(SHOWN_FLOOR);
            (taste > 0.0).then(|| (index, (TASTE * taste + (1.0 - TASTE) * candidate.popularity.clamp(0.0, 1.0)) * seen, genres))
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    scored.truncate(MORE_POOL.max(wanted));

    let mut picked: Vec<(usize, Vector)> = Vec::new();
    while picked.len() < wanted && !scored.is_empty() {
        // O que ainda não entrou e está entre as melhores: a prateleira olha menos longe do que a continuação.
        let window = if picked.len() < shelf { SHELF_POOL.saturating_sub(picked.len()).max(1) } else { MORE_POOL };
        let value = |(_, score, genres): &(usize, f64, Vector)| {
            let closest = picked.iter().map(|(_, other)| dot(genres, other)).fold(0.0, f64::max);
            RELEVANCE * score - (1.0 - RELEVANCE) * closest
        };
        let mut best = 0;
        let mut best_value = f64::NEG_INFINITY;
        for (at, item) in scored.iter().take(window).enumerate() {
            let value = value(item);
            if value > best_value {
                (best, best_value) = (at, value);
            }
        }
        let (index, _, genres) = scored.remove(best);
        picked.push((index, genres));
    }
    picked
        .into_iter()
        .filter_map(|(candidate, genres)| {
            let pull = |at: &usize| library[*at].weight * dot(&liked[*at], &genres);
            let because = (0..library.len()).max_by(|a, b| pull(a).total_cmp(&pull(b)).then(b.cmp(a)))?;
            Some(Pick { candidate, because })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(genres: &[&str]) -> BTreeSet<String> {
        canonical_genres(&genres.iter().map(|genre| genre.to_string()).collect::<Vec<_>>())
    }

    fn liked(title: &str, weight: f64, genres: &[&str]) -> Liked {
        Liked { title: title.into(), genres: set(genres), weight }
    }

    fn candidate(genres: &[&str], popularity: f64) -> Candidate {
        Candidate { genres: set(genres), popularity, shown: 0 }
    }

    fn order(picks: &[Pick]) -> Vec<usize> {
        picks.iter().map(|pick| pick.candidate).collect()
    }

    #[test]
    fn the_same_genre_has_one_name_whatever_the_language() {
        assert_eq!(set(&["Ação", "Sci-Fi", "School Life"]), set(&["Action", "Ficção Científica", "Vida Escolar"]));
        assert_eq!(set(&["Full Color", "Adaptation", "Em andamento", "Mangá"]), BTreeSet::new());
        assert_eq!(set(&["Long Strip"]), set(&["Manhwa"]), "o formato vertical é gosto");
        assert_eq!(set(&["Máfia"]).into_iter().collect::<Vec<_>>(), ["mafia"], "um gênero fora da lista vale com o próprio nome");
    }

    #[test]
    fn each_name_of_a_genre_leads_to_only_one() {
        let mut names: Vec<&str> = SAME_GENRE.iter().flat_map(|(name, others)| std::iter::once(name).chain(others.iter().filter(move |other| other != &name))).copied().collect();
        assert!(names.iter().all(|name| title_key(name) == *name && !NOT_TASTE.contains(name)));
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total);
    }

    #[test]
    fn the_weight_grows_with_use_and_fades_with_time() {
        let read = |chapters_read, idle_days| weight(&Signals { favorite: false, following: false, chapters_read, idle_days });
        assert_eq!(read(50, 0.0), 2.0);
        assert_eq!(read(1000, 0.0), 4.0, "o teto");
        assert_eq!(read(50, 90.0), 1.0);
        assert_eq!(read(50, 5000.0), 0.5, "nunca some de todo");
        assert_eq!(read(1, 0.0), MIN_SIGNAL, "uma obra só começada pesa pouco, e não contra");
        assert_eq!(weight(&Signals { favorite: true, following: true, chapters_read: 0, idle_days: 0.0 }), 5.0);
    }

    #[test]
    fn what_matches_the_taste_beats_what_is_only_popular() {
        let library = [liked("Lâmina", 4.0, &["Ação", "Fantasia"]), liked("Quadra", 0.5, &["Esportes"])];
        let candidates = [candidate(&["Romance"], 1.0), candidate(&["Sports"], 0.5), candidate(&["Action", "Fantasy"], 0.0)];
        let picks = rank(&library, &[], &candidates, 12, 12);
        assert_eq!(order(&picks), [2, 1], "sem nenhum gênero em comum, a popular não entra");
        assert_eq!(picks.iter().map(|pick| pick.because).collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn popularity_decides_between_equals() {
        let library = [liked("Lâmina", 1.0, &["Ação"])];
        assert_eq!(order(&rank(&library, &[], &[candidate(&["Ação"], 0.1), candidate(&["Ação"], 0.9)], 12, 12)), [1, 0]);
    }

    #[test]
    fn a_shelf_is_not_made_of_copies_of_the_same_work() {
        let library = [liked("Lâmina", 3.0, &["Ação", "Fantasia"]), liked("Quadra", 2.0, &["Esportes", "Drama"])];
        let mut candidates = vec![candidate(&["Ação", "Fantasia"], 0.5); 5];
        candidates.push(candidate(&["Esportes", "Drama"], 0.5));
        let picks = order(&rank(&library, &[], &candidates, 3, 3));
        assert_eq!(picks[0], 0);
        assert_eq!(picks[1], 5, "a segunda é a diferente, e não mais uma igual");
    }

    #[test]
    fn dismissing_and_showing_without_interest_lower_a_work() {
        let library = [liked("Lâmina", 1.5, &["Ação"]), liked("Quadra", 1.0, &["Esportes"])];
        let mut candidates = vec![candidate(&["Ação"], 0.5), candidate(&["Esportes"], 0.5)];
        assert_eq!(order(&rank(&library, &[], &candidates, 1, 1)), [0]);
        assert_eq!(order(&rank(&library, &[set(&["Ação"])], &candidates, 1, 1)), [1]);
        candidates[0].shown = 20;
        assert_eq!(order(&rank(&library, &[], &candidates, 1, 1)), [1]);
    }

    #[test]
    fn explicit_works_are_only_for_who_already_reads_them() {
        let candidates = [candidate(&["Romance", "Hentai"], 1.0), candidate(&["Romance"], 0.0)];
        assert_eq!(order(&rank(&[liked("Farol", 1.0, &["Romance"])], &[], &candidates, 12, 12)), [1]);
        assert_eq!(rank(&[liked("Farol", 1.0, &["Romance", "Smut"])], &[], &candidates, 12, 12).len(), 2);
    }

    #[test]
    fn without_a_taste_there_is_nothing_to_suggest() {
        assert!(rank(&[], &[], &[candidate(&["Ação"], 1.0)], 12, 12).is_empty());
        assert!(rank(&[liked("Farol", 1.0, &["Ação"])], &[], &[], 12, 12).is_empty());
    }
}
