//! The one model-free matcher Project Memory uses to find cards for a piece of
//! text: the prompt hook, `hide memory search`, and the comparison set a new
//! card is checked against when it is written (PRD project-memory-v2 D-05,
//! D-13).
//!
//! A card is indexed by its words, the words with a Korean particle or ending
//! taken off, its aliases, and every two-syllable piece of its Hangul words,
//! so `테스트를 돌려줘` finds a card about `테스트` and a run of Hangul without
//! spaces still shares pieces with a spaced one. SQLite's FTS5 ranks the
//! candidates by BM25; each one is then scored here, so a text that shares no
//! word, stem, alias or piece with a card never receives it (B11, B12).
//!
//! A search and the comparison set keep a card above [`MINIMUM_SCORE`]: one
//! shared whole word is enough to list it. A prompt's cards must fit it
//! ([`fit`], above [`minimum_fit`]): each word counts by how few of the
//! Project's cards hold it ([`weight`]), and fully only when the card's title
//! or aliases hold it, so one word most cards share, or a word that only
//! happens to stand in a card's text, never gives a card to a prompt.

use unicode_normalization::UnicodeNormalization;

/// The most query terms one prompt or search uses; the rest is ignored.
pub(crate) const QUERY_TERM_LIMIT: usize = 24;
/// The most terms a comparison takes from a conversation it analyzes.
pub(crate) const COMPARISON_TERM_LIMIT: usize = 96;
/// A card a search lists needs one whole word, stem or alias, or two strong
/// pieces.
pub(crate) const MINIMUM_SCORE: f64 = 0.8;
/// The fit a card needs to be given to a prompt in a Project of few cards:
/// one rare word in its title or aliases, or two in its text; a word a
/// quarter of the cards hold adds nothing, and one most cards share stays
/// below it alone.
const MINIMUM_FIT: f64 = 0.8;
/// The fit it needs among very many: two rare words, one of them at least in
/// its title or aliases. Over 200 of one operator's messages and 1,156 cards,
/// most matches on one rare word were chance: this bar kept 22 of the 27
/// messages a card had helped and halved the cards that had nothing to do with
/// theirs (2026-12-26).
const CROWDED_FIT: f64 = 1.5;
/// Up to how many cards a Project has few, and from how many very many. One
/// word fits by at most 1, so past about 520 cards it takes two.
const FEW_CARDS: f64 = 400.0;
const MANY_CARDS: f64 = 1_000.0;
/// The share of the Project's cards at or under which a word counts whole.
const RARE_SHARE: f64 = 0.02;
/// The share of the Project's cards from which a word counts nothing.
const COMMON_SHARE: f64 = 0.25;
/// The fewest cards a share is taken of, so a word one card of a new
/// Project's few holds is not read as common for want of other cards.
const SHARE_FLOOR_CARDS: usize = 50;
/// What a word found only in a card's text, not in its title or aliases,
/// adds to a prompt's fit, as a share of what it would add there.
const TEXT_SHARE: f64 = 0.5;
/// The lower bar a card clears to be compared with new words, so the
/// analysis sees a same-meaning card said in other words (PRD
/// memory-self-improve D-38).
pub(crate) const COMPARISON_MINIMUM_SCORE: f64 = 0.4;
/// The share of a Hangul word's pieces a card must hold, starting with its
/// first, for the word to count when neither it nor its stem is found whole.
const GRAM_SHARE: f64 = 0.6;

/// Korean particles and verb endings taken off a Hangul word's end, longest
/// first. A stem shorter than two syllables keeps the whole word.
const KOREAN_SUFFIXES: &[&str] = &[
    "해주세요",
    "입니다",
    "합니다",
    "습니다",
    "에서는",
    "에서도",
    "으로는",
    "이라는",
    "에게서",
    "해줘",
    "해라",
    "세요",
    "니다",
    "에서",
    "으로",
    "에게",
    "한테",
    "까지",
    "부터",
    "처럼",
    "보다",
    "이랑",
    "하고",
    "이나",
    "이고",
    "이다",
    "라는",
    "하기",
    "하는",
    "했다",
    "한다",
    "된다",
    "되는",
    "줘",
    "를",
    "을",
    "이",
    "가",
    "은",
    "는",
    "의",
    "에",
    "로",
    "와",
    "과",
    "도",
    "만",
    "랑",
    "나",
    "고",
    "다",
];

/// Words that say nothing about a card's subject; a prompt term in this list
/// is not matched, so `하나` in `리뷰어 하나 띄워줘` finds nothing on its own.
const STOPWORDS: &[&str] = &[
    "하나",
    "이거",
    "그거",
    "저거",
    "이것",
    "그것",
    "여기",
    "거기",
    "지금",
    "그냥",
    "다시",
    "좀",
    "해줘",
    "해주세요",
    "주세요",
    "그리고",
    "근데",
    "그럼",
    "어떻게",
    "뭐",
    "the",
    "and",
    "for",
    "with",
    "this",
    "that",
    "from",
    "into",
    "please",
    "can",
    "you",
    "are",
    "was",
    "will",
    "not",
    "but",
    "have",
    "has",
    "what",
    "how",
    "why",
    "let",
    "lets",
    "now",
    "then",
    "just",
    "also",
    "is",
    "in",
    "it",
    "to",
    "of",
    "on",
    "do",
    "be",
    "as",
    "or",
    "if",
    "at",
    "by",
    "we",
    "an",
    "my",
    "me",
    "so",
    "no",
    "up",
    "ok",
];

/// The shortest non-Hangul stem a card word may merely start with: `test`
/// finds `tests`, but `is` does not find `issue` (B12).
const PREFIX_MINIMUM_CHARS: usize = 4;

/// A text's normalized form: NFC, lowercase, single spaces.
pub(crate) fn normalize(value: &str) -> String {
    value
        .nfc()
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn words(value: &str) -> impl Iterator<Item = String> + '_ {
    value
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .map(|word| word.trim_matches('-').to_owned())
        .filter(|word| word.chars().count() >= 2)
}

fn is_hangul(character: char) -> bool {
    matches!(character, '\u{AC00}'..='\u{D7A3}')
}

/// The word with one Korean particle or ending removed, or the word itself.
fn stem(word: &str) -> String {
    if !word.chars().last().is_some_and(is_hangul) {
        return word.to_owned();
    }
    for suffix in KOREAN_SUFFIXES {
        if let Some(stem) = word.strip_suffix(suffix)
            && stem.chars().count() >= 2
        {
            return stem.to_owned();
        }
    }
    word.to_owned()
}

/// Every two-syllable piece of each Hangul run in `word`.
fn grams(word: &str) -> Vec<String> {
    let mut grams = Vec::new();
    let mut run = Vec::new();
    for character in word.chars().chain(std::iter::once(' ')) {
        if is_hangul(character) {
            run.push(character);
            continue;
        }
        for pair in run.windows(2) {
            grams.push(pair.iter().collect());
        }
        run.clear();
    }
    grams
}

/// How much one prompt word says about a card, from how many of the
/// Project's `cards` hold it: 1 for a word at most [`RARE_SHARE`] of them
/// hold, 0 for one [`COMMON_SHARE`] of them hold, and between them the log of
/// the share scaled to that range (an inverse document frequency).
pub(crate) fn weight(holding: usize, cards: usize) -> f64 {
    let share = holding as f64 / cards.max(SHARE_FLOOR_CARDS) as f64;
    if share <= RARE_SHARE {
        return 1.0;
    }
    ((COMMON_SHARE / share).ln() / (COMMON_SHARE / RARE_SHARE).ln()).clamp(0.0, 1.0)
}

/// The most holders of a word worth counting among `cards`: from there on the
/// word weighs nothing, so a count stops at it.
pub(crate) fn holders_worth_counting(cards: usize) -> usize {
    (COMMON_SHARE * cards.max(SHARE_FLOOR_CARDS) as f64).ceil() as usize
}

/// The fit a card needs among a Project's `cards`: the more there are, the
/// more of them hold any one of a message's words by chance, so the bar rises
/// with the log of their number from [`MINIMUM_FIT`] to [`CROWDED_FIT`].
pub(crate) fn minimum_fit(cards: usize) -> f64 {
    let crowd = (cards as f64 / FEW_CARDS).ln() / (MANY_CARDS / FEW_CARDS).ln();
    MINIMUM_FIT + (CROWDED_FIT - MINIMUM_FIT) * crowd.clamp(0.0, 1.0)
}

/// A prompt's fit with a card: each word's credit ([`Query::credits`]) times
/// its weight ([`weight`]).
pub(crate) fn fit(credits: &[f64], weights: &[f64]) -> f64 {
    credits
        .iter()
        .zip(weights)
        .map(|(credit, weight)| credit * weight)
        .sum()
}

/// What a card is matched by, from its body and aliases.
#[derive(Debug, Default)]
pub(crate) struct CardTerms {
    words: Vec<String>,
    grams: std::collections::HashSet<String>,
}

impl CardTerms {
    pub(crate) fn new(body: &str, aliases: &[String]) -> Self {
        let mut terms = Self::default();
        for text in std::iter::once(body).chain(aliases.iter().map(String::as_str)) {
            for word in words(&normalize(text)) {
                terms.grams.extend(grams(&word));
                let stemmed = stem(&word);
                if stemmed != word {
                    terms.words.push(stemmed);
                }
                terms.words.push(word);
            }
        }
        terms.words.sort();
        terms.words.dedup();
        terms
    }

    /// The text stored in the search index's `normalized_terms` column: the
    /// normalized body, the aliases, the stems and the pieces, so BM25 sees
    /// every form a query can arrive in.
    pub(crate) fn index_text(body: &str, aliases: &[String]) -> String {
        let terms = Self::new(body, aliases);
        let mut grams = terms.grams.into_iter().collect::<Vec<_>>();
        grams.sort();
        let mut text = normalize(body);
        for part in aliases.iter().map(|alias| normalize(alias)) {
            text.push(' ');
            text.push_str(&part);
        }
        for part in terms.words.iter().chain(grams.iter()) {
            text.push(' ');
            text.push_str(part);
        }
        text
    }
}

/// One query word with the forms it is matched in.
#[derive(Debug)]
struct QueryTerm {
    word: String,
    stem: String,
    grams: Vec<String>,
}

impl QueryTerm {
    fn new(word: String) -> Self {
        Self {
            stem: stem(&word),
            grams: grams(&word),
            word,
        }
    }

    /// Whether a card word that only starts with this term's stem counts:
    /// a Hangul stem has its particle off already, and any other stem must
    /// be long enough to name something.
    fn prefixes(&self) -> bool {
        self.stem.chars().any(is_hangul) || self.stem.chars().count() >= PREFIX_MINIMUM_CHARS
    }
}

/// A text a lookup starts from: a prompt, a search, or new card text.
#[derive(Debug)]
pub(crate) struct Query {
    terms: Vec<QueryTerm>,
}

impl Query {
    pub(crate) fn new(text: &str) -> Self {
        Self::with_limit(text, QUERY_TERM_LIMIT)
    }

    pub(crate) fn with_limit(text: &str, limit: usize) -> Self {
        let mut seen = std::collections::HashSet::new();
        let terms = words(&normalize(text))
            .filter(|word| !STOPWORDS.contains(&word.as_str()))
            .filter(|word| seen.insert(word.clone()))
            .take(limit)
            .map(QueryTerm::new)
            .collect();
        Self { terms }
    }

    /// The `limit` words a long text repeats most, earlier first among
    /// equals: what a conversation is about, wherever in it that is, rather
    /// than its first words (D-13, B17).
    pub(crate) fn salient(text: &str, limit: usize) -> Self {
        let mut counts: Vec<(String, usize)> = Vec::new();
        let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for word in words(&normalize(text)).filter(|word| !STOPWORDS.contains(&word.as_str())) {
            match index.get(&word) {
                Some(&position) => counts[position].1 += 1,
                None => {
                    index.insert(word.clone(), counts.len());
                    counts.push((word, 1));
                }
            }
        }
        // A stable sort keeps first occurrence as the tie-break.
        counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        Self {
            terms: counts
                .into_iter()
                .take(limit)
                .map(|(word, _)| QueryTerm::new(word))
                .collect(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// The FTS5 expression that finds every card sharing a word, stem prefix
    /// or piece with the query; scoring decides which of them count.
    pub(crate) fn fts_expression(&self) -> String {
        let mut parts = Vec::new();
        for term in &self.terms {
            let star = if term.prefixes() { "*" } else { "" };
            parts.push(format!("\"{}\"{star}", term.stem.replace('"', "\"\"")));
            if term.word != term.stem {
                parts.push(format!("\"{}\"", term.word.replace('"', "\"\"")));
            }
            for gram in &term.grams {
                parts.push(format!("\"{gram}\""));
            }
        }
        parts.sort();
        parts.dedup();
        parts.join(" OR ")
    }

    /// How many words the query has.
    pub(crate) fn len(&self) -> usize {
        self.terms.len()
    }

    /// The FTS5 expression for the cards that hold word `index` whole: its
    /// stem, as a prefix where it may start a longer word, or the word. Its
    /// pieces are left out, so a word is not counted common for the pieces
    /// it shares with other words.
    pub(crate) fn holding_expression(&self, index: usize) -> String {
        let term = &self.terms[index];
        let star = if term.prefixes() { "*" } else { "" };
        let mut expression = format!("\"{}\"{star}", term.stem.replace('"', "\"\""));
        if term.word != term.stem {
            expression.push_str(&format!(" OR \"{}\"", term.word.replace('"', "\"\"")));
        }
        expression
    }

    /// How strongly `card` matches: one per whole word or stem, less for a
    /// prefix, and the share of a Hangul word's pieces the card holds when
    /// the word is not found whole.
    pub(crate) fn score(&self, card: &CardTerms) -> f64 {
        self.terms.iter().map(|term| term.strength(card)).sum()
    }

    /// Each word's credit toward a prompt's fit with a card: its strength in
    /// the card's title and aliases (`subject`), or [`TEXT_SHARE`] of its
    /// strength when only the card's text (`text`) holds it.
    pub(crate) fn credits(&self, subject: &CardTerms, text: &CardTerms) -> Vec<f64> {
        self.terms
            .iter()
            .map(|term| term.strength(subject).max(TEXT_SHARE * term.strength(text)))
            .collect()
    }
}

impl QueryTerm {
    /// One per whole word or stem, less for a prefix, and the share of a
    /// Hangul word's pieces `card` holds when the word is not found whole.
    fn strength(&self, card: &CardTerms) -> f64 {
        if card
            .words
            .binary_search(&self.word)
            .or_else(|_| card.words.binary_search(&self.stem))
            .is_ok()
        {
            1.0
        } else if self.prefixes() && card.words.iter().any(|word| word.starts_with(&self.stem)) {
            0.85
        } else if self
            .grams
            .first()
            .is_some_and(|first| card.grams.contains(first))
        {
            let found = self
                .grams
                .iter()
                .filter(|gram| card.grams.contains(*gram))
                .count();
            let share = found as f64 / self.grams.len() as f64;
            if share >= GRAM_SHARE { share } else { 0.0 }
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(query: &str, body: &str, aliases: &[&str]) -> f64 {
        let aliases = aliases
            .iter()
            .map(|alias| (*alias).to_owned())
            .collect::<Vec<_>>();
        Query::new(query).score(&CardTerms::new(body, &aliases))
    }

    #[test]
    fn a_korean_prompt_with_particles_finds_the_card_about_its_stem() {
        // B11: "테스트를 돌려줘" receives a card whose body says "테스트".
        assert!(score("테스트를 돌려줘", "테스트는 nextest로 돌린다", &[]) >= MINIMUM_SCORE);
    }

    #[test]
    fn an_alias_alone_is_enough() {
        // B11: "리뷰어 하나 띄워줘" receives the spawn card through its alias.
        let body = "Spawn delegated agents with hide agent spawn --parent here";
        assert!(score("리뷰어 하나 띄워줘", body, &["리뷰어", "reviewer"]) >= MINIMUM_SCORE);
        assert!(score("리뷰어 하나 띄워줘", body, &[]) < MINIMUM_SCORE);
    }

    #[test]
    fn a_prompt_sharing_no_word_stem_alias_or_piece_gets_nothing() {
        // B12
        assert_eq!(
            score(
                "오늘 점심 메뉴 추천",
                "테스트는 nextest로 돌린다",
                &["test runner"]
            ),
            0.0
        );
        assert_eq!(score("hook retrieval", "Prefer blue buttons", &[]), 0.0);
        assert!(score("하나 해줘", "하나의 규칙만 둔다", &[]) < MINIMUM_SCORE);
    }

    #[test]
    fn short_english_words_find_no_card_by_prefix() {
        // B12: "is it ok to push" shares no subject with these cards.
        let card = "Track issues, items and tokens in the tools";
        assert!(score("is it ok to push", card, &[]) < MINIMUM_SCORE);
        assert!(score("go", "Run gofmt before a commit", &[]) < MINIMUM_SCORE);
        assert!(
            Query::new("is it ok to push")
                .fts_expression()
                .split(" OR ")
                .all(|part| !part.ends_with('*') || part.len() > 6)
        );
    }

    #[test]
    fn english_words_match_whole_or_by_prefix() {
        assert_eq!(
            score("hook retrieval", "Keep hook retrieval local", &[]),
            2.0
        );
        assert!(score("migrations", "Run migration tests", &[]) < MINIMUM_SCORE);
        assert!(score("migration", "Run migrations first", &[]) >= MINIMUM_SCORE);
    }

    #[test]
    fn hangul_without_spaces_shares_pieces_with_spaced_text() {
        assert!(score("프로젝트기억", "프로젝트 기억은 로컬이다", &[]) >= MINIMUM_SCORE);
        assert!(score("기억", "프로젝트기억은 로컬이다", &[]) >= MINIMUM_SCORE);
        assert_eq!(score("기억력", "프로젝트기억은 로컬이다", &[]), 0.0);
    }

    #[test]
    fn index_text_carries_stems_aliases_and_pieces() {
        let text = CardTerms::index_text("테스트는 먼저", &["리뷰어".to_owned()]);
        for part in ["테스트는", "테스트", "리뷰어", "테스", "스트", "리뷰"] {
            assert!(
                text.split(' ').any(|word| word == part),
                "{part} missing from {text}"
            );
        }
    }

    #[test]
    fn a_long_texts_comparison_terms_are_what_it_repeats_not_its_first_words() {
        // B17: the subject named late but often still finds its card.
        let mut text = (0..200).map(|n| format!("word{n} ")).collect::<String>();
        text.push_str("nextest nextest nextest");
        let card = CardTerms::new("Run tests with nextest", &[]);
        assert_eq!(
            Query::with_limit(&text, COMPARISON_TERM_LIMIT).score(&card),
            0.0
        );
        assert!(Query::salient(&text, COMPARISON_TERM_LIMIT).score(&card) >= MINIMUM_SCORE);
    }

    #[test]
    fn the_fts_expression_quotes_terms_and_skips_stopwords() {
        let expression = Query::new("리뷰어 하나 \"띄워줘\"").fts_expression();
        assert!(expression.contains("\"리뷰어\"*"));
        assert!(expression.contains("\"띄워\"*"));
        assert!(!expression.contains("하나"));
        assert!(Query::new("하나 좀").is_empty());
    }

    #[test]
    fn a_word_weighs_by_how_few_of_the_projects_cards_hold_it() {
        // One card in fifty or fewer counts whole; a quarter of the cards
        // counts nothing; the geometric middle of the two shares counts half.
        assert_eq!(weight(0, 906), 1.0);
        assert_eq!(weight(18, 906), 1.0);
        assert_eq!(weight(227, 906), 0.0);
        assert_eq!(weight(540, 906), 0.0);
        assert!((weight(71, 1000) - 0.5).abs() < 0.01);
        // A new Project's few cards are no evidence a word is common.
        assert_eq!(weight(1, 3), 1.0);
        assert!(weight(3, 3) < 1.0);
        assert_eq!(holders_worth_counting(906), 227);
        assert_eq!(holders_worth_counting(3), 13);
    }

    #[test]
    fn one_rare_word_gives_a_card_among_few_and_not_among_very_many() {
        let subject = CardTerms::new("SSH 기기는 서버 연결을 먼저", &[]);
        let none = CardTerms::default();
        let one = fit(&Query::new("ssh").credits(&subject, &none), &[1.0]);
        let two = fit(
            &Query::new("ssh 서버").credits(&subject, &none),
            &[1.0, 1.0],
        );
        for cards in [0, 3, 400, 519] {
            assert!(one >= minimum_fit(cards), "{cards}");
        }
        for cards in [521, 1_156, 10_000] {
            assert!(one < minimum_fit(cards), "{cards}");
            assert!(two >= minimum_fit(cards), "{cards}");
        }
        assert_eq!(minimum_fit(400), MINIMUM_FIT);
        assert_eq!(minimum_fit(1_000), CROWDED_FIT);
    }

    #[test]
    fn a_word_counts_whole_in_a_cards_title_or_aliases_and_half_in_its_text() {
        let query = Query::new("ssh 서버");
        let subject = CardTerms::new("SSH 기기는 서버 연결을 먼저", &["ssh host".to_owned()]);
        let text = CardTerms::new("SSH로 기기를 더할 때 서버 연결을 권한다", &[]);
        let none = CardTerms::default();
        assert_eq!(query.credits(&subject, &text), vec![1.0, 1.0]);
        assert_eq!(query.credits(&none, &text), vec![0.5, 0.5]);
        let rare = [1.0, 1.0];
        assert_eq!(fit(&query.credits(&none, &text), &rare), 1.0);
        assert!(fit(&Query::new("ssh").credits(&none, &text), &rare) < MINIMUM_FIT);
        assert!(fit(&Query::new("ssh").credits(&subject, &none), &rare) >= MINIMUM_FIT);
        // A word most cards share never fits alone, wherever it stands.
        assert!(
            fit(
                &Query::new("ssh").credits(&subject, &text),
                &[weight(300, 906)]
            ) < MINIMUM_FIT
        );
    }
}
