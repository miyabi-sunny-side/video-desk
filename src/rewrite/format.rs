//! `MiniMax` H3 official prompt formatting (`base-en` for T2VA/I2VA/FL2VA/L2VA, `ref-en` for
//! `Ref2VA`, `<d>` dialogue tokens, and shot-cut timestamps).
use super::{NO_MUSIC, STILL_CAMERA, Step, Written, is_redundant_detail, sentence};
use std::fmt::Write as _;

/// Conditioning context describing how ComfyUI encodes keyframes and reference assets for a
/// single generated video clip.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PromptSpec {
    /// Whether a first keyframe (`first_frame` or `MiniMaxH3AddGuide` at frame 0) is attached.
    pub has_first: bool,
    /// Whether a last keyframe (`last_frame` or `MiniMaxH3AddGuide` at frame -1) is attached.
    pub has_last: bool,
    /// Number of reference images (`<Picture 1>`..`<Picture N>`) attached to `MiniMaxH3ReferenceToVideo`.
    pub ref_images: usize,
    /// Number of reference videos (`<Video 1>`..`<Video N>`) attached to `MiniMaxH3ReferenceToVideo`.
    pub ref_videos: usize,
    /// 1-based `<Video k>` indices whose synchronized audio track is wired as `<Audio 1>`..`<Audio J>`.
    pub ref_video_audio_sources: Vec<usize>,
}

impl PromptSpec {
    /// Whether ComfyUI routes this clip through `MiniMaxH3ReferenceToVideo` (`ref-en` 6-section
    /// format) instead of `MiniMaxH3ImageToVideo` (`base-en` 3-section format).
    #[must_use]
    pub const fn is_ref_mode(&self) -> bool {
        self.ref_images > 0 || self.ref_videos > 0
    }
}

/// Official cut phrases from `base-en.txt` Section 4.2 that start a new `[Shot N]`.
const SHOT_CUT_PREFIXES: &[&str] = &[
    "the camera cuts to ",
    "the shot cuts to ",
    "the shot transitions to ",
    "the shot changes to ",
    "the shot switches to ",
];

/// Speech verbs eligible for automatic `<d>` dialogue normalization when the LLM writes quotes.
const SPEECH_VERBS: &[&str] = &[
    "says",
    "say",
    "saying",
    "shouts",
    "shout",
    "shouting",
    "whispers",
    "whisper",
    "whispering",
    "asks",
    "ask",
    "asking",
    "replies",
    "reply",
    "replying",
    "exclaims",
    "exclaim",
    "exclaiming",
    "murmurs",
    "murmur",
    "murmuring",
    "mutters",
    "mutter",
    "muttering",
    "sings",
    "sing",
    "singing",
    "yells",
    "yell",
    "yelling",
    "screams",
    "scream",
    "screaming",
    "calls",
    "calling",
    "cries",
    "crying",
    "speaks",
    "speak",
    "speaking",
    "adds",
    "add",
    "adding",
    "answers",
    "answer",
    "answering",
    "responds",
    "respond",
    "responding",
    "chants",
    "chant",
    "chanting",
    "mumbles",
    "mumble",
    "mumbling",
    "moans",
    "moan",
    "moaning",
    "pants",
    "pant",
    "panting",
    "gasps",
    "gasp",
    "gasping",
];

/// Surface nouns indicating visible on-screen text (never converted into `<d>` dialogue).
const SURFACE_NOUNS: &[&str] = &[
    "sign",
    "banner",
    "label",
    "neon",
    "poster",
    "screen",
    "shirt",
    "board",
    "card",
    "subtitle",
    "text",
    "note",
    "letter",
    "message",
    "plaque",
    "billboard",
    "display",
    "title",
    "caption",
    "paper",
    "page",
    "tag",
    "sticker",
    "badge",
    "menu",
    "book",
];

/// Keywords identifying a standalone visual style sentence at the opening of `scene`.
const STYLE_KEYWORDS: &[&str] = &[
    "style",
    "anime",
    "live-action",
    "live action",
    "photorealistic",
    "realistic",
    "3d",
    "2d",
    "cg",
    "cel-shaded",
    "watercolor",
    "cinematic",
    "claymation",
    "vintage film",
    "illustration",
    "illustrated",
    "animated",
    "animation",
    "pixel art",
    "stop-motion",
];

/// Whether `ch` is Japanese Hiragana or Katakana (including halfwidth katakana).
const fn is_kana(ch: char) -> bool {
    matches!(ch, '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}' | '\u{FF65}'..='\u{FF9F}')
}

/// Whether `ch` is Korean Hangul.
const fn is_hangul(ch: char) -> bool {
    matches!(ch, '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}')
}

/// Whether `ch` is a CJK Unified Ideograph.
const fn is_cjk_ideograph(ch: char) -> bool {
    matches!(ch, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}')
}

fn has_kana(text: &str) -> bool {
    text.chars().any(is_kana)
}

/// Detects the `MiniMax` H3 `[Language]` tag for a spoken utterance.
#[must_use]
pub(crate) fn detect_dialogue_language(text: &str, prefer_japanese_cjk: bool) -> &'static str {
    if text.chars().any(is_kana) {
        return "Japanese";
    }
    if text.chars().any(is_hangul) {
        return "Korean";
    }
    if text.chars().any(is_cjk_ideograph) {
        return if prefer_japanese_cjk {
            "Japanese"
        } else {
            "Chinese"
        };
    }
    "English"
}

/// Finds the first speaker ID token `(S<n>)` (positive integer `n`) in `text`.
fn find_speaker_id_span(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] == b'('
            && bytes[i + 1] == b'S'
            && bytes[i + 2].is_ascii_digit()
            && bytes[i + 2] != b'0'
        {
            let mut end = i + 3;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b')' {
                return Some((i, end + 1));
            }
        }
        i += 1;
    }
    None
}

fn has_speaker_id(text: &str) -> bool {
    find_speaker_id_span(text).is_some()
}

/// Removes one speaker ID span `(start, end)` cleanly without leaving double spaces.
/// Returns `(cleaned_string, bytes_removed_before_end)`.
fn remove_speaker_id_span(text: &str, start: usize, end: usize) -> (String, usize) {
    let before = &text[..start];
    let after = &text[end..];
    let (cut_start, cut_end) = if before.ends_with(' ')
        && (after.is_empty() || after.starts_with([' ', ',', '.', ';', ':', '!', '?']))
    {
        (start - 1, end)
    } else if before.is_empty() && after.starts_with(' ') {
        (start, end + 1)
    } else {
        (start, end)
    };
    let mut out = String::with_capacity(text.len() - (cut_end - cut_start));
    out.push_str(&text[..cut_start]);
    out.push_str(&text[cut_end..]);
    (out, cut_end - cut_start)
}

/// Removes any stray speaker ID tokens `(S1)`, `(S2)`, ... from a silent step sentence.
fn strip_speaker_ids(text: &str) -> String {
    let mut cur = text.to_owned();
    while let Some((start, end)) = find_speaker_id_span(&cur) {
        let (next, _) = remove_speaker_id_span(&cur, start, end);
        cur = next;
    }
    cur
}

/// Whether a speaker ID placed immediately after `before` sits after a conjunction, predicate
/// adverb, infinitive `to`, or clause punctuation instead of a speaker subject phrase.
fn is_misplaced_speaker_id(before: &str) -> bool {
    let trimmed = before.trim_end();
    if trimmed.is_empty() || trimmed.ends_with([',', ';', ':']) {
        return true;
    }
    if !trimmed
        .chars()
        .next_back()
        .is_some_and(|c| c.is_ascii_alphabetic())
    {
        return false;
    }
    let word = trimmed
        .rsplit(|c: char| !c.is_ascii_alphabetic())
        .next()
        .unwrap_or("");
    let lower = word.to_ascii_lowercase();
    is_clause_conjunction(&lower) || is_predicate_adverb(&lower) || lower == "to"
}

fn trim_outer_quotes(text: &str) -> &str {
    let mut s = text.trim();
    loop {
        let next = s
            .strip_prefix('"')
            .and_then(|t| t.strip_suffix('"'))
            .or_else(|| s.strip_prefix('「').and_then(|t| t.strip_suffix('」')))
            .or_else(|| s.strip_prefix('『').and_then(|t| t.strip_suffix('』')))
            .or_else(|| s.strip_prefix('“').and_then(|t| t.strip_suffix('”')));
        match next {
            Some(inner) => s = inner.trim(),
            None => return s,
        }
    }
}

/// Cleans one `<d>...</d>` body so it always has `[Language] content` without nested quotes.
fn clean_d_inner(inner: &str, prefer_japanese_cjk: bool) -> String {
    let trimmed = inner.trim();
    if let Some(rest) = trimmed.strip_prefix('[')
        && let Some(close) = rest.find(']')
    {
        let lang = rest[..close].trim();
        let speech = trim_outer_quotes(&rest[close + 1..]);
        if !lang.is_empty() && !speech.is_empty() {
            return format!("[{lang}] {speech}");
        }
    }
    let speech = trim_outer_quotes(trimmed);
    if speech.is_empty() {
        return String::new();
    }
    let lang = detect_dialogue_language(speech, prefer_japanese_cjk);
    format!("[{lang}] {speech}")
}

/// Finds the byte offset right after the last sentence-ending punctuation (`.`, `!`, `?`)
/// outside `<d>...</d>` and `"..."` spans.
fn last_sentence_start(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut in_quote = false;
    let mut last_end = 0;
    while i < bytes.len() {
        if !in_quote
            && bytes[i] == b'<'
            && text[i..].starts_with("<d>")
            && let Some(rel_close) = text[i + 3..].find("</d>")
        {
            i += 3 + rel_close + 4;
            continue;
        }
        match bytes[i] {
            b'"' => {
                in_quote = !in_quote;
                i += 1;
            }
            b'.' | b'!' | b'?' if !in_quote => {
                last_end = i + 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    last_end
}

/// Finds the byte span `(start, end)` of the last whole-word speech verb in `prefix[from..]`.
fn find_speech_verb_from(prefix: &str, from: usize) -> Option<(usize, usize)> {
    let clause = &prefix[from..];
    let lower = clause.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut best: Option<(usize, usize)> = None;
    for verb in SPEECH_VERBS {
        let mut search_from = 0;
        while let Some(rel) = lower[search_from..].find(verb) {
            let start = search_from + rel;
            let end = start + verb.len();
            let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
            let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
            if left_ok && right_ok && best.is_none_or(|(b_start, _)| start > b_start) {
                best = Some((start, end));
            }
            search_from = end;
        }
    }
    best.map(|(s, e)| (from + s, from + e))
}

fn contains_surface_noun(slice: &str) -> bool {
    let lower = slice.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for noun in SURFACE_NOUNS {
        let mut search_from = 0;
        while let Some(rel) = lower[search_from..].find(noun) {
            let start = search_from + rel;
            let end = start + noun.len();
            let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
            let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
            if left_ok && right_ok {
                return true;
            }
            search_from = end;
        }
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Word,
    Tag,
    ParenTag,
    Opaque,
    Comma,
}

struct Token<'a> {
    start: usize,
    end: usize,
    text: &'a str,
    kind: TokenKind,
}

fn tokenize_clause(clause: &str) -> Vec<Token<'_>> {
    let bytes = clause.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if bytes[i] == b'<' {
            let rest = &clause[i..];
            if rest.starts_with("<d>")
                && let Some(close) = rest[3..].find("</d>")
            {
                let end = i + 3 + close + 4;
                tokens.push(Token {
                    start: i,
                    end,
                    text: &clause[i..end],
                    kind: TokenKind::Opaque,
                });
                i = end;
                continue;
            }
            if (rest.starts_with("<Subject ") || rest.starts_with("<Picture "))
                && let Some(close) = rest.find('>')
            {
                let end = i + close + 1;
                tokens.push(Token {
                    start: i,
                    end,
                    text: &clause[i..end],
                    kind: TokenKind::Tag,
                });
                i = end;
                continue;
            }
        }
        if bytes[i] == b'(' {
            let rest = &clause[i..];
            if (rest.starts_with("(<Subject ") || rest.starts_with("(<Picture "))
                && let Some(close) = rest.find(">)")
            {
                let end = i + close + 2;
                tokens.push(Token {
                    start: i,
                    end,
                    text: &clause[i..end],
                    kind: TokenKind::ParenTag,
                });
                i = end;
                continue;
            }
        }
        if bytes[i] == b'"' {
            let end = clause[i + 1..]
                .find('"')
                .map_or(bytes.len(), |rel| i + 1 + rel + 1);
            tokens.push(Token {
                start: i,
                end,
                text: &clause[i..end],
                kind: TokenKind::Opaque,
            });
            i = end;
            continue;
        }
        if matches!(bytes[i], b',' | b';') {
            tokens.push(Token {
                start: i,
                end: i + 1,
                text: &clause[i..=i],
                kind: TokenKind::Comma,
            });
            i += 1;
            continue;
        }
        if bytes[i].is_ascii_alphanumeric() {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric()
                    || (matches!(bytes[i], b'-' | b'\'')
                        && i + 1 < bytes.len()
                        && bytes[i + 1].is_ascii_alphanumeric()))
            {
                i += 1;
            }
            tokens.push(Token {
                start,
                end: i,
                text: &clause[start..i],
                kind: TokenKind::Word,
            });
            continue;
        }
        // Advance past non-ASCII or punctuation characters safely on a UTF-8 boundary.
        let ch_len = clause[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
    }
    tokens
}

const SUBJECT_PRONOUNS: &[&str] = &[
    "she",
    "he",
    "they",
    "i",
    "we",
    "you",
    "it",
    "someone",
    "somebody",
    "everyone",
    "everybody",
    "anyone",
    "anybody",
    "nobody",
];

const DETERMINERS: &[&str] = &[
    "the", "a", "an", "this", "that", "these", "those", "her", "his", "their", "my", "our", "its",
    "both", "each", "every", "another", "several", "many", "some", "all", "two", "three", "four",
    "five",
];

const CLAUSE_CONJUNCTIONS: &[&str] = &[
    "and", "then", "but", "yet", "so", "or", "nor", "while", "whilst", "as", "when", "before",
    "after", "until", "because", "since",
];

const AUXILIARIES: &[&str] = &[
    "is", "are", "am", "was", "were", "be", "has", "have", "had", "does", "do", "did", "can",
    "could", "will", "would", "shall", "should", "may", "might", "must",
];

const SUBJECT_PREPOSITIONS: &[&str] = &[
    "in", "with", "without", "of", "from", "at", "on", "by", "near", "beside", "behind", "between",
    "under", "over", "next", "wearing",
];

const EXTRA_PREPOSITIONS: &[&str] = &[
    "to", "for", "into", "onto", "toward", "towards", "through", "across", "around", "against",
    "above", "below", "beneath", "about", "up", "down", "out", "off", "away", "back", "forward",
    "ahead", "aside",
];

const LY_ADJECTIVES: &[&str] = &[
    "friendly", "elderly", "lonely", "lovely", "curly", "ugly", "silly", "chilly", "daily",
    "early", "holy", "lively", "orderly", "bubbly", "cuddly", "sparkly", "girly", "only",
];

const NON_LY_ADVERBS: &[&str] = &[
    "not",
    "never",
    "always",
    "still",
    "also",
    "just",
    "now",
    "next",
    "again",
    "already",
    "almost",
    "even",
    "meanwhile",
    "afterward",
    "afterwards",
    "aloud",
    "together",
];

const ING_NOUNS: &[&str] = &[
    "morning",
    "evening",
    "ceiling",
    "building",
    "clothing",
    "wedding",
    "painting",
    "drawing",
    "lighting",
    "string",
    "spring",
    "thing",
    "nothing",
    "something",
    "everything",
    "anything",
    "earring",
    "stocking",
    "legging",
    "setting",
    "framing",
];

const PLURAL_SUBJECT_NOUNS: &[&str] = &[
    "girls",
    "boys",
    "friends",
    "students",
    "glasses",
    "jeans",
    "pants",
    "shorts",
    "trousers",
    "boots",
    "shoes",
    "gloves",
    "socks",
    "heels",
    "earrings",
    "bangs",
    "curls",
    "twintails",
    "pigtails",
    "braids",
    "eyes",
    "lips",
    "hands",
    "arms",
    "legs",
    "ears",
    "wings",
    "horns",
    "tails",
    "clothes",
    "uniforms",
    "dresses",
    "shirts",
    "jackets",
    "coats",
    "hats",
    "ribbons",
    "flowers",
    "petals",
    "leaves",
    "stars",
    "stripes",
    "dots",
    "spots",
    "freckles",
    "headphones",
    "sunglasses",
    "sneakers",
    "sandals",
    "stockings",
    "tights",
    "sleeves",
    "pockets",
    "buttons",
    "keys",
    "books",
    "cards",
    "papers",
    "notes",
    "bags",
    "cups",
    "mugs",
    "plates",
    "bowls",
    "chopsticks",
    "stairs",
    "doors",
    "windows",
    "lights",
    "trees",
    "birds",
    "cats",
    "dogs",
    "kids",
    "twins",
    "sisters",
    "brothers",
    "parents",
    "members",
    "players",
    "dancers",
    "singers",
    "characters",
    "subjects",
    "figures",
    "persons",
    "ladies",
    "guests",
    "visitors",
    "customers",
    "workers",
    "teachers",
    "guards",
    "soldiers",
    "knights",
    "others",
    "ones",
];

fn is_subject_pronoun(word: &str) -> bool {
    SUBJECT_PRONOUNS.contains(&word)
}

fn is_determiner(word: &str) -> bool {
    DETERMINERS.contains(&word)
}

fn is_clause_conjunction(word: &str) -> bool {
    CLAUSE_CONJUNCTIONS.contains(&word)
}

fn is_auxiliary(word: &str) -> bool {
    AUXILIARIES.contains(&word)
}

fn is_subject_preposition(word: &str) -> bool {
    SUBJECT_PREPOSITIONS.contains(&word)
}

fn is_any_preposition(word: &str) -> bool {
    SUBJECT_PREPOSITIONS.contains(&word) || EXTRA_PREPOSITIONS.contains(&word)
}

fn is_predicate_adverb(word: &str) -> bool {
    (word.len() > 3 && word.ends_with("ly") && !LY_ADJECTIVES.contains(&word))
        || NON_LY_ADVERBS.contains(&word)
}

fn is_ing_participle(word: &str) -> bool {
    word.len() > 4 && word.ends_with("ing") && !ING_NOUNS.contains(&word)
}

fn is_plural_subject_noun(word: &str) -> bool {
    PLURAL_SUBJECT_NOUNS.contains(&word)
}

const BASE_ACTION_VERBS: &[&str] = &[
    "nod", "turn", "smile", "laugh", "grin", "wave", "bow", "blink", "wink", "look", "gaze",
    "glance", "stare", "lean", "step", "walk", "run", "jump", "hop", "spin", "dance", "stand",
    "sit", "kneel", "crouch", "rise", "lift", "raise", "lower", "drop", "hold", "grab", "take",
    "reach", "point", "touch", "clap", "tap", "shake", "tilt", "open", "close", "shut", "pause",
    "stop", "start", "begin", "continue", "keep", "try", "move", "shift", "slide", "glide", "sway",
    "stretch", "sigh", "gasp", "breathe", "chuckle", "giggle", "beam", "blush", "frown", "pout",
    "shrug", "gesture", "beckon", "hug", "push", "pull", "give", "hand", "offer", "show", "set",
    "place", "put", "adjust", "wipe", "enter", "exit", "leave", "arrive", "approach", "retreat",
    "follow", "face", "greet", "cheer", "cry", "weep", "sob", "cough", "eat", "drink", "sip",
    "read", "write", "play", "listen", "watch", "see", "wait", "hesitate", "freeze", "relax",
    "settle", "fall", "twirl", "pivot", "bend", "fold", "cross", "extend", "release", "come", "go",
    "bring", "carry", "strike", "hit", "knock", "press", "flip", "snap", "remove", "slip",
    "brighten", "widen", "narrow", "squint", "tremble", "shiver", "swing", "hum", "whistle",
    "pass",
];

fn is_base_action_verb(word: &str) -> bool {
    SPEECH_VERBS.contains(&word) || BASE_ACTION_VERBS.contains(&word)
}

fn is_predicate_verb(word: &str) -> bool {
    if is_base_action_verb(word) || is_auxiliary(word) {
        return true;
    }
    if word.len() >= 3
        && word.ends_with('s')
        && !word.ends_with("ss")
        && !word.ends_with("us")
        && !word.ends_with("is")
        && !word.ends_with("ous")
        && !word.ends_with("ics")
        && !is_plural_subject_noun(word)
        && !is_clause_conjunction(word)
        && !is_any_preposition(word)
        && !is_determiner(word)
        && !is_subject_pronoun(word)
        && !is_predicate_adverb(word)
    {
        return true;
    }
    false
}

fn is_proper_name_token(tok: &Token<'_>) -> bool {
    if tok.kind != TokenKind::Word {
        return false;
    }
    let Some(first) = tok.text.chars().next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    let lower = tok.text.to_ascii_lowercase();
    !(is_any_preposition(&lower)
        || is_clause_conjunction(&lower)
        || is_predicate_adverb(&lower)
        || is_ing_participle(&lower)
        || is_predicate_verb(&lower)
        || is_determiner(&lower)
        || is_subject_pronoun(&lower))
}

fn is_subject_starter(tok: &Token<'_>) -> bool {
    match tok.kind {
        TokenKind::Tag => true,
        TokenKind::Word => {
            let lower = tok.text.to_ascii_lowercase();
            is_subject_pronoun(&lower) || is_determiner(&lower) || is_proper_name_token(tok)
        }
        _ => false,
    }
}

fn clause_has_predicate_or_prep(tokens: &[Token<'_>]) -> bool {
    let mut saw_head = false;
    for tok in tokens {
        if tok.kind != TokenKind::Word {
            continue;
        }
        let lower = tok.text.to_ascii_lowercase();
        if is_any_preposition(&lower) || is_ing_participle(&lower) || is_auxiliary(&lower) {
            return true;
        }
        if saw_head && is_predicate_verb(&lower) {
            return true;
        }
        if !is_determiner(&lower) && !is_clause_conjunction(&lower) {
            saw_head = true;
        }
    }
    false
}

fn split_clauses<'a>(tokens: &'a [Token<'a>]) -> Vec<&'a [Token<'a>]> {
    let mut clauses = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < tokens.len() {
        match tokens[i].kind {
            TokenKind::Comma => {
                let left = &tokens[start..i];
                let next = tokens.get(i + 1);
                let is_coord_adj_comma = !clause_has_predicate_or_prep(left)
                    && next.is_some_and(|n| {
                        n.kind == TokenKind::Word
                            && n.text
                                .as_bytes()
                                .first()
                                .is_some_and(u8::is_ascii_lowercase)
                            && !is_subject_starter(n)
                            && !is_clause_conjunction(&n.text.to_ascii_lowercase())
                            && !is_ing_participle(&n.text.to_ascii_lowercase())
                            && tokens.get(i + 2).is_some()
                    });
                if !is_coord_adj_comma {
                    clauses.push(left);
                    start = i + 1;
                }
            }
            TokenKind::Word => {
                let lower = tokens[i].text.to_ascii_lowercase();
                if is_clause_conjunction(&lower)
                    && i > start
                    && clause_has_predicate_or_prep(&tokens[start..i])
                    && tokens.get(i + 1).is_some_and(is_subject_starter)
                {
                    clauses.push(&tokens[start..i]);
                    start = i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    clauses.push(&tokens[start..]);
    clauses
}

fn is_predicate_boundary(word: &str) -> bool {
    is_auxiliary(word)
        || is_predicate_adverb(word)
        || word == "to"
        || is_clause_conjunction(word)
        || is_predicate_verb(word)
        || is_ing_participle(word)
}

#[derive(Default)]
struct SubjectScan {
    has_head: bool,
    in_prep_phrase: bool,
    pp_has_head: bool,
    last_valid_end: Option<usize>,
}

impl SubjectScan {
    /// Consumes one token of a candidate subject noun phrase, returning `false` when the
    /// predicate begins.
    fn consume(&mut self, tok: &Token<'_>, next: Option<&Token<'_>>) -> bool {
        match tok.kind {
            TokenKind::ParenTag => {
                self.has_head = true;
                self.last_valid_end = Some(tok.end);
                true
            }
            TokenKind::Tag => {
                self.has_head = true;
                if self.in_prep_phrase {
                    self.pp_has_head = true;
                }
                self.last_valid_end = Some(tok.end);
                true
            }
            TokenKind::Opaque => false,
            TokenKind::Comma => true,
            TokenKind::Word => self.consume_word(tok, next),
        }
    }

    fn consume_word(&mut self, tok: &Token<'_>, next: Option<&Token<'_>>) -> bool {
        let lw = tok.text.to_ascii_lowercase();
        if tok.text.ends_with("'s") || tok.text.ends_with("s'") {
            if self.in_prep_phrase {
                self.pp_has_head = false;
            } else {
                self.has_head = false;
            }
            return true;
        }
        if !self.in_prep_phrase {
            if !self.has_head {
                if !is_determiner(&lw) {
                    self.has_head = true;
                    self.last_valid_end = Some(tok.end);
                }
                return true;
            }
            if lw == "and" && next.is_some_and(is_subject_starter) {
                self.has_head = false;
                return true;
            }
            if is_predicate_boundary(&lw) {
                return false;
            }
            if is_subject_preposition(&lw) {
                if next.is_some() {
                    self.in_prep_phrase = true;
                    self.pp_has_head = false;
                    return true;
                }
                return false;
            }
            self.last_valid_end = Some(tok.end);
            return true;
        }
        if !self.pp_has_head {
            if is_determiner(&lw) {
                return true;
            }
            if is_auxiliary(&lw)
                || is_clause_conjunction(&lw)
                || lw == "to"
                || is_predicate_verb(&lw)
            {
                return false;
            }
            self.pp_has_head = true;
            self.last_valid_end = Some(tok.end);
            return true;
        }
        if is_predicate_boundary(&lw) {
            return false;
        }
        if is_subject_preposition(&lw) {
            if next.is_some() {
                self.pp_has_head = false;
                return true;
            }
            return false;
        }
        self.last_valid_end = Some(tok.end);
        true
    }
}

/// Finds the byte span `(start, end)` of the speaker subject noun phrase inside one clause.
fn find_subject_in_clause(tokens: &[Token<'_>]) -> Option<(usize, usize)> {
    let mut idx = 0;
    while idx < tokens.len() {
        if tokens[idx].kind == TokenKind::Word {
            let lower = tokens[idx].text.to_ascii_lowercase();
            if is_clause_conjunction(&lower) || is_predicate_adverb(&lower) {
                idx += 1;
                continue;
            }
        }
        break;
    }
    let first = tokens.get(idx)?;
    if first.kind == TokenKind::Tag {
        return Some((first.start, first.end));
    }
    if first.kind != TokenKind::Word {
        return None;
    }
    let first_lower = first.text.to_ascii_lowercase();
    if is_subject_pronoun(&first_lower) {
        return Some((first.start, first.end));
    }
    if !is_determiner(&first_lower) && !is_proper_name_token(first) {
        return None;
    }

    let mut scan = SubjectScan::default();
    for pos in idx..tokens.len() {
        if !scan.consume(&tokens[pos], tokens.get(pos + 1)) {
            break;
        }
    }
    scan.last_valid_end.map(|end| (first.start, end))
}

/// Finds the byte span `(start, end)` of the speaker's subject phrase within `sentence[..verb_start]`.
fn find_subject_span(sentence: &str, verb_start: usize) -> Option<(usize, usize)> {
    let tokens = tokenize_clause(&sentence[..verb_start]);
    let clauses = split_clauses(&tokens);
    clauses.into_iter().rev().find_map(find_subject_in_clause)
}

/// Inserts `(S1)` right after the speaker's subject phrase in `sentence` (before `verb_start`)
/// when no speaker ID is present in `sentence` yet, or relocates an existing speaker ID that the
/// LLM misplaced after a conjunction, predicate adverb, or infinitive `to`. Never places a speaker
/// ID after a conjunction, adverb, or infinitive `to`.
fn ensure_speaker_id(sentence: &str, verb_start: usize) -> String {
    if let Some((id_start, id_end)) = find_speaker_id_span(sentence) {
        if !is_misplaced_speaker_id(&sentence[..id_start]) {
            return sentence.to_owned();
        }
        let id = &sentence[id_start..id_end];
        let (cleaned, removed) = remove_speaker_id_span(sentence, id_start, id_end);
        let adj_verb_start = if id_end <= verb_start {
            verb_start.saturating_sub(removed)
        } else {
            verb_start.min(cleaned.len())
        };
        let Some((_, subject_end)) = find_subject_span(&cleaned, adj_verb_start) else {
            return sentence.to_owned();
        };
        return format!(
            "{} {id}{}",
            &cleaned[..subject_end],
            &cleaned[subject_end..]
        );
    }
    let Some((_, subject_end)) = find_subject_span(sentence, verb_start) else {
        return sentence.to_owned();
    };
    format!(
        "{} (S1){}",
        &sentence[..subject_end],
        &sentence[subject_end..]
    )
}

fn is_surface_text_subject(sentence: &str, local_from: usize, verb_start: usize) -> bool {
    match find_subject_span(sentence, verb_start) {
        Some((sub_start, sub_end)) => {
            let subject = &sentence[sub_start..sub_end];
            if contains_surface_noun(subject) {
                return true;
            }
            if subject.trim().eq_ignore_ascii_case("it") {
                return contains_surface_noun(&sentence[local_from..verb_start]);
            }
            false
        }
        None => contains_surface_noun(&sentence[local_from..verb_start]),
    }
}

/// Ensures the current sentence at the tail of `out` has a speaker ID placed after its
/// subject phrase whenever a speech verb precedes the dialogue tag, relocating misplaced IDs.
fn apply_speaker_id_to_tail(out: &mut String, search_from: usize) {
    let sentence_start = last_sentence_start(out);
    let tail = &out[sentence_start..];
    if let Some((id_start, _)) = find_speaker_id_span(tail)
        && !is_misplaced_speaker_id(&tail[..id_start])
    {
        return;
    }
    let effective_from = sentence_start.max(search_from);
    let Some((verb_start, _)) = find_speech_verb_from(out, effective_from) else {
        return;
    };
    let updated = ensure_speaker_id(&out[sentence_start..], verb_start - sentence_start);
    out.replace_range(sentence_start.., &updated);
}

#[derive(Clone, Copy)]
enum NextSpan {
    DTag { open: usize, close: usize },
    Quote { open: usize, close: usize },
}

fn find_next_span(text: &str, pos: usize) -> Option<NextSpan> {
    let rest = &text[pos..];
    let next_d = rest.find("<d>").and_then(|rel_open| {
        let inner_start = rel_open + 3;
        rest[inner_start..]
            .find("</d>")
            .map(|rel_close| NextSpan::DTag {
                open: pos + rel_open,
                close: pos + inner_start + rel_close,
            })
    });
    let next_q = rest.find('"').and_then(|rel_open| {
        let inner_start = rel_open + 1;
        rest[inner_start..]
            .find('"')
            .map(|rel_close| NextSpan::Quote {
                open: pos + rel_open,
                close: pos + inner_start + rel_close,
            })
    });
    match (next_d, next_q) {
        (
            Some(d @ NextSpan::DTag { open: d_open, .. }),
            Some(q @ NextSpan::Quote { open: q_open, .. }),
        ) => {
            if d_open <= q_open {
                Some(d)
            } else {
                Some(q)
            }
        }
        (Some(d), None) => Some(d),
        (None, Some(q)) => Some(q),
        _ => None,
    }
}

/// Normalizes all spoken dialogue in one step sentence into `MiniMax` H3 `<d>[Language] ...</d>`
/// tokens with speaker IDs placed after the speaker's subject phrase, while leaving visible
/// on-screen text in double quotes intact even when signs and speech coexist in the same step.
#[must_use]
pub(crate) fn normalize_dialogue(text: &str, prefer_japanese_cjk: bool) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut pos = 0;
    let mut last_span_end = 0;

    while let Some(span) = find_next_span(text, pos) {
        match span {
            NextSpan::DTag { open, close } => {
                out.push_str(&text[pos..open]);
                apply_speaker_id_to_tail(&mut out, last_span_end);
                let cleaned = clean_d_inner(&text[open + 3..close], prefer_japanese_cjk);
                let _ = write!(out, "<d>{cleaned}</d>");
                pos = close + 4;
                last_span_end = out.len();
            }
            NextSpan::Quote { open, close } => {
                out.push_str(&text[pos..open]);
                let quoted_text = text[open + 1..close].trim();
                let tail = &text[close + 1..];
                let sentence_start = last_sentence_start(&out);
                let search_from = sentence_start.max(last_span_end);

                let speech_verb = (!quoted_text.is_empty())
                    .then(|| find_speech_verb_from(&out, search_from))
                    .flatten()
                    .filter(|&(verb_start, verb_end)| {
                        let between = out[verb_end..].trim();
                        between.chars().count() <= 64
                            && !between.contains(['.', '!', '?'])
                            && !is_surface_text_subject(
                                &out[sentence_start..],
                                search_from - sentence_start,
                                verb_start - sentence_start,
                            )
                    });

                let Some((verb_start, _)) = speech_verb else {
                    out.push_str(&text[open..=close]);
                    pos = close + 1;
                    last_span_end = out.len();
                    continue;
                };

                let updated_sentence =
                    ensure_speaker_id(&out[sentence_start..], verb_start - sentence_start);
                out.replace_range(sentence_start.., &updated_sentence);

                let trimmed_len = out.trim_end().len();
                out.truncate(trimmed_len);
                let has_punct_sep = out.ends_with([':', ',']);
                let tail_trimmed = tail.trim_start();
                let ends_step = tail_trimmed.is_empty() || tail_trimmed == ".";
                let ends_clause_dot = tail.starts_with('.')
                    && (tail.len() == 1 || tail[1..].starts_with(char::is_whitespace));
                if has_punct_sep {
                    out.push(' ');
                } else if ends_step || ends_clause_dot {
                    out.push_str(": ");
                } else {
                    out.push(' ');
                }
                let lang = detect_dialogue_language(quoted_text, prefer_japanese_cjk);
                let _ = write!(out, "<d>[{lang}] {quoted_text}</d>");
                pos = if ends_step { text.len() } else { close + 1 };
                last_span_end = out.len();
            }
        }
    }

    out.push_str(&text[pos..]);
    if !out.contains("<d>") && has_speaker_id(&out) {
        return strip_speaker_ids(&out);
    }
    out
}

fn is_shot_cut(does: &str) -> bool {
    let lower = does.trim_start().to_ascii_lowercase();
    SHOT_CUT_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn lower_first(text: &str) -> String {
    let trimmed = text.trim_start();
    let mut chars = trimmed.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}

/// Formats `tenths` of a second as `MM:SS.mmm` for `[Shot N] At MM:SS.mmm, ...`.
fn shot_timestamp(tenths: u32) -> String {
    let total_ms = u64::from(tenths) * 100;
    let minutes = total_ms / 60_000;
    let seconds = (total_ms % 60_000) / 1_000;
    let millis = total_ms % 1_000;
    format!("{minutes:02}:{seconds:02}.{millis:03}")
}

fn format_step_text(step: &Step, prefer_japanese_cjk: bool, subjects: &[SubjectDef]) -> String {
    let does_src = if subjects.is_empty() {
        step.does.clone()
    } else {
        rewrite_picture_tags(&step.does, subjects)
    };
    let does = normalize_dialogue(&does_src, prefer_japanese_cjk);
    let base = sentence(&does);
    if step.how.is_empty() || is_redundant_detail(&step.does, &step.how) {
        base
    } else {
        let how_src = if subjects.is_empty() {
            step.how.clone()
        } else {
            rewrite_picture_tags(&step.how, subjects)
        };
        let how = normalize_dialogue(&how_src, prefer_japanese_cjk);
        format!("{base} {}", sentence(&how))
    }
}

fn format_keeps(keeps: &str) -> String {
    let trimmed = keeps.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    let has_verb = [
        "remain",
        "stay",
        "keep",
        "preserv",
        "consistent",
        "unchanged",
        "retain",
        "maint",
        " do not ",
        " does not ",
        " never ",
    ]
    .iter()
    .any(|kw| lower.contains(kw));
    if has_verb {
        sentence(trimmed)
    } else {
        format!("Preserving {}", sentence(&lower_first(trimmed)))
    }
}

/// Splits soundscape prose into individual sentences without breaking inside `<d>...</d>` tags
/// or double-quoted spans.
fn split_soundscape_sentences(sounds: &str) -> Vec<&str> {
    let bytes = sounds.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let mut in_quote = false;

    while i < bytes.len() {
        if !in_quote
            && bytes[i] == b'<'
            && sounds[i..].starts_with("<d>")
            && let Some(rel_close) = sounds[i + 3..].find("</d>")
        {
            i += 3 + rel_close + 4;
            if i < bytes.len() && bytes[i] == b'.' {
                i += 1;
            }
            let part = sounds[start..i].trim();
            if !part.is_empty() {
                parts.push(part);
            }
            start = i;
            continue;
        }
        match bytes[i] {
            b'"' => {
                in_quote = !in_quote;
                i += 1;
            }
            b'.' | b'!' | b'?' if !in_quote => {
                i += 1;
                let part = sounds[start..i].trim();
                if !part.is_empty() {
                    parts.push(part);
                }
                start = i;
            }
            _ => i += 1,
        }
    }
    let tail = sounds[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

/// Whether a single soundscape sentence contains leaked spoken dialogue (`<d>...</d>` or a
/// speech verb introducing quoted speech).
fn is_leaked_dialogue_sentence(part: &str) -> bool {
    if part.contains("<d>") || part.contains("</d>") {
        return true;
    }
    let mut pos = 0;
    let mut last_span_end = 0;
    while let Some(rel_open) = part[pos..].find('"') {
        let open = pos + rel_open;
        let Some(rel_close) = part[open + 1..].find('"') else {
            break;
        };
        let close = open + 1 + rel_close;
        let quoted_text = part[open + 1..close].trim();
        let prefix = &part[..open];
        if !quoted_text.is_empty()
            && let Some((verb_start, verb_end)) = find_speech_verb_from(prefix, last_span_end)
        {
            let between = prefix[verb_end..].trim();
            if between.chars().count() <= 64
                && !between.contains(['.', '!', '?'])
                && !is_surface_text_subject(prefix, last_span_end, verb_start)
            {
                return true;
            }
        }
        pos = close + 1;
        last_span_end = pos;
    }
    false
}

/// Removes legacy `"No speech."`, empty `"N/A"` placeholders, and any leaked spoken dialogue from
/// `overall_soundscape`.
fn sanitize_soundscape(sounds: &str) -> String {
    let mut kept = Vec::new();
    for raw in split_soundscape_sentences(sounds) {
        let trimmed = raw.trim();
        let bare = trimmed.trim_end_matches(['.', '!', '?']).trim();
        if bare.is_empty()
            || bare.eq_ignore_ascii_case("no speech")
            || bare.eq_ignore_ascii_case("n/a")
            || is_leaked_dialogue_sentence(trimmed)
        {
            continue;
        }
        kept.push(sentence(trimmed));
    }
    kept.join(" ")
}

fn build_soundscape(raw_sounds: &str, ref_audio_count: usize) -> String {
    let base = sanitize_soundscape(raw_sounds);
    let mut parts = Vec::new();
    if !base.is_empty() {
        parts.push(base);
    }
    if ref_audio_count > 0 {
        let audio_tags: Vec<String> = (1..=ref_audio_count)
            .map(|n| format!("<Audio {n}>"))
            .collect();
        let joined = join_english_list(&audio_tags);
        if parts.is_empty() {
            parts.push(format!(
                "The synchronized audio from {joined} continues throughout the target video."
            ));
        } else {
            parts.push(format!(
                "Synchronized audio from {joined} is reused in the target video."
            ));
        }
    }
    if parts.is_empty() {
        "N/A".to_owned()
    } else {
        parts.join(" ")
    }
}

fn join_english_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        many => {
            let head = &many[..many.len() - 1];
            let last = &many[many.len() - 1];
            format!("{}, and {last}", head.join(", "))
        }
    }
}

/// Builds the chronological `[Shot 1] ... [Shot N] ...` step sentences. `shots_vec[0]` holds
/// sentences for `[Shot 1]` (not prefixed by `[Shot 1]`); subsequent entries are complete
/// `[Shot K] At MM:SS.mmm, ...` strings.
fn build_shots(
    steps: &[(&Step, u32, u32)],
    prefer_japanese_cjk: bool,
    subjects: &[SubjectDef],
) -> Vec<String> {
    let mut shots: Vec<Vec<String>> = vec![Vec::new()];
    for (idx, &(step, start, _end)) in steps.iter().enumerate() {
        let text = format_step_text(step, prefer_japanese_cjk, subjects);
        if idx > 0 && is_shot_cut(&step.does) {
            let shot_num = shots.len() + 1;
            let ts = shot_timestamp(start);
            let cut_line = format!("[Shot {shot_num}] At {ts}, {}", lower_first(&text));
            shots.push(vec![cut_line]);
        } else if let Some(current) = shots.last_mut() {
            current.push(text);
        }
    }
    shots.into_iter().map(|parts| parts.join(" ")).collect()
}

fn push_non_empty(parts: &mut Vec<String>, text: &str) {
    let trimmed = text.trim();
    if !trimmed.is_empty() {
        parts.push(trimmed.to_owned());
    }
}

fn render_base_mode(
    written: &Written,
    scene: &str,
    steps: &[(&Step, u32, u32)],
    duration_secs: f64,
    spec: &PromptSpec,
    prefer_japanese_cjk: bool,
) -> String {
    let mut shots = build_shots(steps, prefer_japanese_cjk, &[]);
    let shot_count = shots.len().max(1);
    let final_shot_has_picture_2 = shots.last().is_some_and(|s| s.contains("Picture 2"));
    let final_shot_has_picture_1 = shots.last().is_some_and(|s| s.contains("<Picture 1>"));
    let duration = if duration_secs.is_finite() && duration_secs > 0.0 {
        duration_secs
    } else {
        5.0
    };

    let alignment_header = match (spec.has_first, spec.has_last) {
        (false, false) => None,
        (true, false) => Some(
            "For the target video, at 0.00 seconds into the target video, <Picture 1> (from [Shot 1]) is fully referenced.".to_owned(),
        ),
        (true, true) => Some(format!(
            "How the reference pictures align with the target video — Picture 1 (from Shot 1) aligns with the 0.00-second mark of the target video; Picture 2 (from Shot {shot_count}) aligns with the {duration:.2}-second mark of the target video."
        )),
        (false, true) => Some(format!(
            "How the reference pictures align with the target video — <Picture 1> (from [Shot {shot_count}]) aligns with the {duration:.2}-second mark of the target video."
        )),
    };

    let mut opening_parts = Vec::new();
    let scene_clean = scene.trim();
    if !scene_clean.is_empty() {
        push_non_empty(&mut opening_parts, &sentence(scene_clean));
    }
    match (spec.has_first, spec.has_last) {
        (true, false) if !scene_clean.contains("<Picture 1>") => {
            opening_parts.push(
                "The shot begins from the framing, subject appearance, and composition established in <Picture 1>.".to_owned(),
            );
        }
        (true, true) if !scene_clean.contains("Picture 1") => {
            opening_parts.push(
                "The shot begins in the framing, pose, and composition established by Picture 1."
                    .to_owned(),
            );
        }
        _ => {}
    }

    let camera = if written.camera.trim().is_empty() {
        STILL_CAMERA
    } else {
        written.camera.trim()
    };
    push_non_empty(&mut opening_parts, &sentence(camera));

    if let Some(first_shot_steps) = shots.first() {
        push_non_empty(&mut opening_parts, first_shot_steps);
    }
    let opening_shot = format!("[Shot 1] {}", opening_parts.join(" "));
    if shots.is_empty() {
        shots.push(opening_shot);
    } else {
        shots[0] = opening_shot;
    }

    // Add landing anchor to the final shot for FL2VA / L2VA when the final shot's steps do not
    // already reference the landing keyframe (ignoring any `<Picture 1>` in `scene` or earlier shots).
    match (spec.has_first, spec.has_last) {
        (true, true) if !final_shot_has_picture_2 => {
            if let Some(last) = shots.last_mut() {
                last.push_str(" By the end of the shot, the subject and framing settle into the pose, spacing, and composition established by Picture 2.");
            }
        }
        (false, true) if !final_shot_has_picture_1 => {
            if let Some(last) = shots.last_mut() {
                last.push_str(" Toward the end of the shot, the motion and framing converge into the pose, subject placement, and final composition established by <Picture 1>.");
            }
        }
        _ => {}
    }

    let keeps_text = format_keeps(&written.keeps);
    if !keeps_text.is_empty()
        && let Some(last) = shots.last_mut()
    {
        last.push(' ');
        last.push_str(&keeps_text);
    }

    let description = format!("integrated_multimodal_description: {}", shots.join(" "));
    let soundscape = format!(
        "overall_soundscape: {}",
        build_soundscape(&written.sounds, 0)
    );

    let mut blocks = Vec::with_capacity(4);
    if let Some(header) = alignment_header {
        blocks.push(header);
    }
    blocks.push(description);
    blocks.push(soundscape);
    blocks.push(NO_MUSIC.to_owned());
    blocks.join("\n\n")
}

struct SubjectDef {
    id: usize,
    label: String,
    pictures: Vec<usize>,
}

impl SubjectDef {
    fn tag(&self) -> String {
        format!("<Subject {}>", self.id)
    }

    fn picture_tags(&self) -> String {
        let tags: Vec<String> = self
            .pictures
            .iter()
            .map(|n| format!("<Picture {n}>"))
            .collect();
        join_english_list(&tags)
    }
}

fn collect_subjects(ref_images: usize, shows: &[String]) -> Vec<SubjectDef> {
    let mut subjects: Vec<SubjectDef> = Vec::new();
    for pic in 1..=ref_images {
        let raw_label = shows
            .get(pic - 1)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        if let Some(label) = raw_label
            && let Some(existing) = subjects
                .iter_mut()
                .find(|s| s.label.eq_ignore_ascii_case(label))
        {
            existing.pictures.push(pic);
            continue;
        }
        let id = subjects.len() + 1;
        subjects.push(SubjectDef {
            id,
            label: raw_label.unwrap_or("the referenced subject").to_owned(),
            pictures: vec![pic],
        });
    }
    subjects
}

/// Rewrites `<Picture N>` references inside `Ref2VA` prose into their corresponding `<Subject s>`.
fn rewrite_picture_tags(text: &str, subjects: &[SubjectDef]) -> String {
    let mut out = text.to_owned();
    for subject in subjects {
        let stag = subject.tag();
        if subject.pictures.len() > 1 {
            let joined = subject.picture_tags();
            out = replace_picture_expr(&out, &joined, &stag);
        }
        for &pic in &subject.pictures {
            let ptag = format!("<Picture {pic}>");
            out = replace_picture_expr(&out, &ptag, &stag);
        }
    }
    out
}

fn replace_picture_expr(text: &str, pic_expr: &str, subject_tag: &str) -> String {
    let mut out = text.to_owned();
    for (pat, rep) in [
        (
            format!("is the character shown in {pic_expr}"),
            format!("is {subject_tag}"),
        ),
        (
            format!("is the subject shown in {pic_expr}"),
            format!("is {subject_tag}"),
        ),
        (
            format!("is shown in {pic_expr}"),
            format!("is {subject_tag}"),
        ),
        (
            format!("as shown in {pic_expr}"),
            format!("as {subject_tag}"),
        ),
        (format!("shown in {pic_expr}"), format!("({subject_tag})")),
        (pic_expr.to_owned(), subject_tag.to_owned()),
    ] {
        if out.contains(&pat) {
            out = out.replace(&pat, &rep);
        }
    }
    out
}

/// Splits a standalone leading visual-style sentence (e.g. `"2D anime style."`) off `scene` so
/// `Ref2VA` `detailed_description` establishes style before `[Shot 1]` per `ref-en.txt` Section 5.2.
fn split_style_opening(scene: &str) -> (Option<String>, String) {
    let trimmed = scene.trim();
    let Some(dot) = trimmed.find('.') else {
        return (None, trimmed.to_owned());
    };
    let first = trimmed[..=dot].trim();
    let rest = trimmed[dot + 1..].trim();
    if rest.is_empty() || first.chars().count() > 100 {
        return (None, trimmed.to_owned());
    }
    let lower = first.to_ascii_lowercase();
    let is_style = STYLE_KEYWORDS.iter().any(|kw| lower.contains(kw));
    if is_style {
        (Some(first.to_owned()), rest.to_owned())
    } else {
        (None, trimmed.to_owned())
    }
}

fn ref_subject_definitions(subjects: &[SubjectDef], spec: &PromptSpec) -> String {
    let mut lines = Vec::new();
    for s in subjects {
        lines.push(format!(
            "{} is {} in {}.",
            s.tag(),
            s.label,
            s.picture_tags()
        ));
    }
    for k in 1..=spec.ref_videos {
        lines.push(format!(
            "<Video {k}> is a reference video providing motion, pose, and framing reference for the target video."
        ));
    }
    for (idx, &video_idx) in spec.ref_video_audio_sources.iter().enumerate() {
        let j = idx + 1;
        lines.push(format!(
            "<Audio {j}> is the synchronized audio track of <Video {video_idx}> and is reused in the target video."
        ));
    }
    format!("subject_definitions:\n{}", lines.join("\n"))
}

fn ref_summary(subjects: &[SubjectDef], spec: &PromptSpec, rewritten_scene: &str) -> String {
    let task_prefix = if spec.ref_video_audio_sources.is_empty() {
        "[reference generation]"
    } else {
        "[reference generation + audio reuse]"
    };
    let mut refs: Vec<String> = subjects.iter().map(SubjectDef::tag).collect();
    for k in 1..=spec.ref_videos {
        refs.push(format!("<Video {k}>"));
    }
    let joined_refs = join_english_list(&refs);
    let mut sentences = Vec::new();
    if joined_refs.is_empty() {
        sentences.push(format!(
            "{task_prefix} The target video follows the references."
        ));
    } else if refs.len() == 1 {
        sentences.push(format!(
            "{task_prefix} The target video uses {joined_refs} as a visual reference."
        ));
    } else {
        sentences.push(format!(
            "{task_prefix} The target video uses {joined_refs} as visual references."
        ));
    }
    if !spec.ref_video_audio_sources.is_empty() {
        let audio_tags: Vec<String> = (1..=spec.ref_video_audio_sources.len())
            .map(|j| format!("<Audio {j}>"))
            .collect();
        sentences.push(format!(
            "{} provides reused synchronized audio.",
            join_english_list(&audio_tags)
        ));
    }
    if !rewritten_scene.is_empty() {
        sentences.push(sentence(rewritten_scene));
    }
    format!("summary:\n{}", sentences.join(" "))
}

fn ref_retention_analysis(subjects: &[SubjectDef], spec: &PromptSpec, shot_count: usize) -> String {
    let shot_list: String = (1..=shot_count)
        .map(|n| format!("[Shot {n}]"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut lines = Vec::new();
    for s in subjects {
        lines.push(format!(
            "{} (appears in {shot_list}): fully_preserved - the identity, appearance, and key visual details of {} from {} are retained.",
            s.tag(),
            s.label,
            s.picture_tags()
        ));
    }
    for k in 1..=spec.ref_videos {
        lines.push(format!(
            "<Video {k}> (motion, pose, and framing reference): partially_preserved - the motion, pose, and framing from <Video {k}> guide the target video."
        ));
    }
    for (idx, &video_idx) in spec.ref_video_audio_sources.iter().enumerate() {
        let j = idx + 1;
        lines.push(format!(
            "<Audio {j}>: partially_copy - the synchronized audio track of <Video {video_idx}> is reused in the target video."
        ));
    }
    format!("retention_analysis:\n{}", lines.join("\n"))
}

fn ref_detailed_description(
    written: &Written,
    subjects: &[SubjectDef],
    spec: &PromptSpec,
    rewritten_scene: &str,
    mut shots: Vec<String>,
) -> String {
    let (style_opt, body_scene) = split_style_opening(rewritten_scene);
    let primary_ref = subjects
        .first()
        .map_or_else(|| "<Video 1>".to_owned(), SubjectDef::tag);
    let style_line = style_opt.unwrap_or_else(|| {
        format!("The target video maintains the visual style of {primary_ref}.")
    });

    let mut opening_parts = Vec::new();
    let existing_body = format!("{body_scene} {}", shots.join(" "));
    let missing_subjects: Vec<String> = subjects
        .iter()
        .filter(|s| !existing_body.contains(&s.tag()))
        .map(|s| format!("{} ({})", s.tag(), s.label))
        .collect();
    if !missing_subjects.is_empty() {
        opening_parts.push(format!(
            "{} appears in the scene.",
            join_english_list(&missing_subjects)
        ));
    }
    let missing_videos: Vec<String> = (1..=spec.ref_videos)
        .map(|k| format!("<Video {k}>"))
        .filter(|tag| !existing_body.contains(tag))
        .collect();
    if !missing_videos.is_empty() {
        opening_parts.push(format!(
            "The motion and framing follow {}.",
            join_english_list(&missing_videos)
        ));
    }
    if !body_scene.is_empty() {
        push_non_empty(&mut opening_parts, &sentence(&body_scene));
    }
    let camera = if written.camera.trim().is_empty() {
        STILL_CAMERA
    } else {
        written.camera.trim()
    };
    push_non_empty(&mut opening_parts, &sentence(camera));
    if let Some(first_shot_steps) = shots.first() {
        push_non_empty(&mut opening_parts, first_shot_steps);
    }
    let opening_shot = format!("[Shot 1] {}", opening_parts.join(" "));
    if shots.is_empty() {
        shots.push(opening_shot);
    } else {
        shots[0] = opening_shot;
    }

    let keeps_text = rewrite_picture_tags(&format_keeps(&written.keeps), subjects);
    if !keeps_text.is_empty()
        && let Some(last) = shots.last_mut()
    {
        last.push(' ');
        last.push_str(&keeps_text);
    }
    format!("detailed_description:\n{style_line}\n{}", shots.join("\n"))
}

fn render_ref_mode(
    written: &Written,
    scene: &str,
    steps: &[(&Step, u32, u32)],
    spec: &PromptSpec,
    prefer_japanese_cjk: bool,
) -> String {
    let subjects = collect_subjects(spec.ref_images, &written.shows);
    let shots = build_shots(steps, prefer_japanese_cjk, &subjects);
    let shot_count = shots.len().max(1);
    let rewritten_scene = rewrite_picture_tags(scene.trim(), &subjects);
    let soundscape = format!(
        "overall_soundscape: {}",
        build_soundscape(&written.sounds, spec.ref_video_audio_sources.len())
    );
    [
        ref_subject_definitions(&subjects, spec),
        ref_summary(&subjects, spec, &rewritten_scene),
        ref_retention_analysis(&subjects, spec, shot_count),
        ref_detailed_description(written, &subjects, spec, &rewritten_scene, shots),
        soundscape,
        NO_MUSIC.to_owned(),
    ]
    .join("\n\n")
}

/// Renders one `MiniMax` H3 prompt in the official `base-en` or `ref-en` format matching `spec`.
#[must_use]
pub(crate) fn render_prompt(
    written: &Written,
    scene: &str,
    steps: &[(&Step, u32, u32)],
    duration_secs: f64,
    spec: &PromptSpec,
) -> String {
    let prefer_japanese_cjk = written
        .setting
        .iter()
        .chain(&written.quoted)
        .any(|s| has_kana(s))
        || has_kana(scene);
    if spec.is_ref_mode() {
        render_ref_mode(written, scene, steps, spec, prefer_japanese_cjk)
    } else {
        render_base_mode(
            written,
            scene,
            steps,
            duration_secs,
            spec,
            prefer_japanese_cjk,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(does: &str, how: &str, seconds: f64) -> Step {
        Step {
            does: does.into(),
            how: how.into(),
            seconds,
        }
    }

    fn sample_written(steps: Vec<Step>) -> Written {
        Written {
            scene: String::new(),
            steps,
            camera: String::new(),
            keeps: String::new(),
            sounds: String::new(),
            shows: Vec::new(),
            setting: Vec::new(),
            quoted: Vec::new(),
            recommended_seconds: None,
        }
    }

    #[test]
    fn detects_dialogue_language_for_japanese_english_korean_and_kanji_in_japanese_requests() {
        assert_eq!(detect_dialogue_language("また明日！", true), "Japanese");
        assert_eq!(detect_dialogue_language("テスト", false), "Japanese");
        assert_eq!(detect_dialogue_language("Hello there!", true), "English");
        assert_eq!(detect_dialogue_language("안녕하세요", false), "Korean");
        assert_eq!(detect_dialogue_language("大丈夫！", true), "Japanese");
        assert_eq!(detect_dialogue_language("你好世界", false), "Chinese");
    }

    #[test]
    fn normalizes_quoted_speech_to_d_tokens_and_preserves_on_screen_text() {
        assert_eq!(
            normalize_dialogue("She says \"またね\"", true),
            "She (S1) says: <d>[Japanese] またね</d>"
        );
        assert_eq!(
            normalize_dialogue(
                "He shouts \"また明日！\" in a loud voice while stepping back.",
                true
            ),
            "He (S1) shouts <d>[Japanese] また明日！</d> in a loud voice while stepping back."
        );
        assert_eq!(
            normalize_dialogue(
                "The young woman (S1) says: <d>[Japanese] こんにちは！</d>",
                true
            ),
            "The young woman (S1) says: <d>[Japanese] こんにちは！</d>"
        );
        assert_eq!(
            normalize_dialogue("The boy says: <d>おはよう！</d>", true),
            "The boy (S1) says: <d>[Japanese] おはよう！</d>"
        );
        assert_eq!(
            normalize_dialogue("The boy (S1) says: <d>[Japanese] \"おはよう！\"</d>", true),
            "The boy (S1) says: <d>[Japanese] おはよう！</d>"
        );
        // Visible on-screen text must stay in double quotes and never become <d>.
        let sign = "A red neon sign reading \"営業中\" glows above the doorway.";
        assert_eq!(normalize_dialogue(sign, true), sign);
        let board = "The wooden sign says \"OPEN\" in white letters.";
        assert_eq!(normalize_dialogue(board, false), board);
    }

    #[test]
    fn t2va_renders_three_official_base_en_sections_without_alignment_header() {
        let written = Written {
            scene: "Anime style. A girl stands in an office.".into(),
            camera: "The camera pushes in with small amplitude at slow speed.".into(),
            keeps: "Her face and outfit.".into(),
            sounds: "Light footsteps on the floor. No speech.".into(),
            quoted: vec!["「またね」と言う".into()],
            ..sample_written(vec![
                step(
                    "She walks three steps toward the camera.",
                    "Her arms swing.",
                    3.0,
                ),
                step("She says \"またね\"", "", 1.0),
                step("She waves until the door has closed", "", 4.0),
            ])
        };
        let prompt = written.prompt_for(8.0, &PromptSpec::default());
        assert!(
            prompt.starts_with("integrated_multimodal_description: [Shot 1] "),
            "T2VA begins directly with integrated_multimodal_description:\n{prompt}"
        );
        assert!(
            prompt.contains("<d>[Japanese] またね</d>"),
            "dialogue wrapped in <d>:\n{prompt}"
        );
        assert!(prompt.contains("(S1)"), "speaker ID assigned:\n{prompt}");
        assert!(
            prompt.contains("\n\noverall_soundscape: Light footsteps on the floor.\n\n"),
            "No speech stripped when dialogue exists:\n{prompt}"
        );
        assert!(prompt.ends_with("non_diegetic_music: N/A"));
        assert!(!prompt.contains("Timeline:"));
        assert!(!prompt.contains("Style & Constraints:"));

        // Explicit "N/A" or "N/A." soundscape with dialogue must never leave a trailing dot ("N/A.").
        let silent = Written {
            sounds: "N/A.".into(),
            ..sample_written(vec![step("She says \"こんにちは！\"", "", 5.0)])
        };
        let silent_prompt = silent.prompt_for(5.0, &PromptSpec::default());
        assert!(
            silent_prompt.contains("\n\noverall_soundscape: N/A\n\nnon_diegetic_music: N/A"),
            "N/A soundscape stays exact without trailing period:\n{silent_prompt}"
        );
    }

    #[test]
    fn i2va_fl2va_and_l2va_emit_exact_official_alignment_headers() {
        let written = Written {
            scene: "2D anime style. A girl stands beside a train window.".into(),
            camera: String::new(),
            keeps: "Her face, hair, and uniform remain unchanged.".into(),
            sounds: "Rain taps against the window.".into(),
            ..sample_written(vec![step(
                "She turns toward the window and smiles.",
                "",
                5.0,
            )])
        };

        let first_only = written.prompt_for(
            5.0,
            &PromptSpec {
                has_first: true,
                ..Default::default()
            },
        );
        assert!(
            first_only.starts_with(
                "For the target video, at 0.00 seconds into the target video, <Picture 1> (from [Shot 1]) is fully referenced.\n\nintegrated_multimodal_description: [Shot 1] "
            ),
            "I2VA alignment header:\n{first_only}"
        );
        assert!(first_only.contains("<Picture 1>"));

        let fl2va = written.prompt_for(
            8.0,
            &PromptSpec {
                has_first: true,
                has_last: true,
                ..Default::default()
            },
        );
        assert!(
            fl2va.starts_with(
                "How the reference pictures align with the target video — Picture 1 (from Shot 1) aligns with the 0.00-second mark of the target video; Picture 2 (from Shot 1) aligns with the 8.00-second mark of the target video.\n\nintegrated_multimodal_description: [Shot 1] "
            ),
            "FL2VA alignment header:\n{fl2va}"
        );
        assert!(fl2va.contains("Picture 1") && fl2va.contains("Picture 2"));

        let last_only = written.prompt_for(
            6.0,
            &PromptSpec {
                has_last: true,
                ..Default::default()
            },
        );
        assert!(
            last_only.starts_with(
                "How the reference pictures align with the target video — <Picture 1> (from [Shot 1]) aligns with the 6.00-second mark of the target video.\n\nintegrated_multimodal_description: [Shot 1] "
            ),
            "L2VA alignment header:\n{last_only}"
        );
    }

    #[test]
    fn explicit_cut_step_advances_shot_number_and_updates_final_shot_index() {
        let written = Written {
            scene: "Live-action. A baker opens the wooden shutters.".into(),
            sounds: "Wooden shutters scrape open.".into(),
            ..sample_written(vec![
                step("He sets a loaf on the wooden counter.", "", 4.0),
                step(
                    "The camera cuts to a close-up of steam rising from the bread.",
                    "",
                    4.0,
                ),
            ])
        };
        let prompt = written.prompt_for(
            8.0,
            &PromptSpec {
                has_first: true,
                has_last: true,
                ..Default::default()
            },
        );
        assert!(
            prompt.starts_with(
                "How the reference pictures align with the target video — Picture 1 (from Shot 1) aligns with the 0.00-second mark of the target video; Picture 2 (from Shot 2) aligns with the 8.00-second mark of the target video."
            ),
            "final shot index N=2 in FL2VA header:\n{prompt}"
        );
        assert!(
            prompt.contains("[Shot 2] At 00:04.000, the camera cuts to a close-up"),
            "Shot 2 timestamped cut:\n{prompt}"
        );
    }

    #[test]
    fn ref2va_renders_six_official_ref_en_sections_without_colliding_with_guide_keyframes() {
        let written = Written {
            scene: "2D anime style. The girl is the character shown in <Picture 1>, standing in the office shown in <Picture 2>.".into(),
            camera: "The camera holds a static shot.".into(),
            keeps: "Her silver hair, jacket, and the bright office remain unchanged.".into(),
            sounds: "Soft footsteps on the tile floor.".into(),
            shows: vec!["the girl".into(), "the office".into()],
            ..sample_written(vec![step("She waves at the camera and smiles.", "", 5.0)])
        };
        // Even with first + last keyframes (MiniMaxH3AddGuide), <Picture 1>/<Picture 2> belong
        // exclusively to ref_images and must never receive FL2VA keyframe alignment headers.
        let prompt = written.prompt_for(
            5.0,
            &PromptSpec {
                has_first: true,
                has_last: true,
                ref_images: 2,
                ref_videos: 0,
                ref_video_audio_sources: Vec::new(),
            },
        );
        assert!(
            prompt.starts_with("subject_definitions:\n<Subject 1> is the girl in <Picture 1>.\n<Subject 2> is the office in <Picture 2>.\n\nsummary:\n[reference generation] "),
            "Ref2VA subject_definitions + summary:\n{prompt}"
        );
        assert!(
            !prompt.contains("How the reference pictures align"),
            "Ref2VA must not emit FL2VA alignment line:\n{prompt}"
        );
        assert!(
            prompt.contains(
                "retention_analysis:\n<Subject 1> (appears in [Shot 1]): fully_preserved - "
            ),
            "retention_analysis:\n{prompt}"
        );
        assert!(
            prompt.contains("<Subject 2> (appears in [Shot 1]): fully_preserved - "),
            "retention_analysis subject 2:\n{prompt}"
        );
        assert!(
            prompt.contains("detailed_description:\n2D anime style.\n[Shot 1] "),
            "detailed_description opens with style before [Shot 1]:\n{prompt}"
        );
        assert!(
            prompt.contains(
                "overall_soundscape: Soft footsteps on the tile floor.\n\nnon_diegetic_music: N/A"
            ),
            "soundscape + no music:\n{prompt}"
        );
    }

    #[test]
    fn ref2va_groups_identical_subject_pictures_and_supports_ref_videos_with_audio() {
        let written = Written {
            scene: "3D anime style. The girl shown in <Picture 1> and <Picture 2> performs the dance from <Video 1>.".into(),
            sounds: "Crisp footsteps.".into(),
            shows: vec!["the girl".into(), "the girl".into()],
            ..sample_written(vec![step("She spins and strikes a finishing pose.", "", 5.0)])
        };
        let prompt = written.prompt_for(
            5.0,
            &PromptSpec {
                has_first: false,
                has_last: false,
                ref_images: 2,
                ref_videos: 1,
                ref_video_audio_sources: vec![1],
            },
        );
        assert!(
            prompt.contains("<Subject 1> is the girl in <Picture 1> and <Picture 2>."),
            "identical shows merged into one Subject:\n{prompt}"
        );
        assert!(
            prompt.contains("<Video 1> is a reference video providing motion, pose, and framing reference for the target video."),
            "Video 1 defined:\n{prompt}"
        );
        assert!(
            prompt.contains("<Audio 1> is the synchronized audio track of <Video 1> and is reused in the target video."),
            "Audio 1 defined:\n{prompt}"
        );
        assert!(
            prompt.contains("[reference generation + audio reuse]"),
            "task prefix includes audio reuse:\n{prompt}"
        );
        assert!(
            prompt.contains("<Audio 1>: partially_copy - "),
            "audio retention marker:\n{prompt}"
        );
        assert!(
            prompt.contains("overall_soundscape:") && prompt.contains("<Audio 1>"),
            "overall_soundscape cites reused Audio 1:\n{prompt}"
        );
    }

    #[test]
    fn speaker_id_places_after_subject_across_conjunctions_adverbs_infinitives_and_ref_tags() {
        assert_eq!(
            normalize_dialogue(
                "The girl nods with a smile toward the camera and says \"おはよう！今日もいい天気だね！\"",
                true
            ),
            "The girl (S1) nods with a smile toward the camera and says: <d>[Japanese] おはよう！今日もいい天気だね！</d>"
        );
        assert_eq!(
            normalize_dialogue(
                "The girl nods with a smile toward the camera and says in a clear, bright voice: <d>[Japanese] おはよう！</d>",
                true
            ),
            "The girl (S1) nods with a smile toward the camera and says in a clear, bright voice: <d>[Japanese] おはよう！</d>"
        );
        assert_eq!(
            normalize_dialogue("She steps forward, then shouts \"行くよ！\"", true),
            "She (S1) steps forward, then shouts: <d>[Japanese] 行くよ！</d>"
        );
        assert_eq!(
            normalize_dialogue("He leans in while whispering \"秘密だよ\"", true),
            "He (S1) leans in while whispering: <d>[Japanese] 秘密だよ</d>"
        );
        assert_eq!(
            normalize_dialogue("The young woman quietly says \"大丈夫\"", true),
            "The young woman (S1) quietly says: <d>[Japanese] 大丈夫</d>"
        );
        assert_eq!(
            normalize_dialogue("She opens her mouth to say \"待って\"", true),
            "She (S1) opens her mouth to say: <d>[Japanese] 待って</d>"
        );
        assert_eq!(
            normalize_dialogue(
                "While walking two steps backward, the boy turns and says \"また明日！\"",
                true
            ),
            "While walking two steps backward, the boy (S1) turns and says: <d>[Japanese] また明日！</d>"
        );
        assert_eq!(
            normalize_dialogue(
                "The door opens, and the girl steps inside and says \"ただいま\"",
                true
            ),
            "The door opens, and the girl (S1) steps inside and says: <d>[Japanese] ただいま</d>"
        );
        assert_eq!(
            normalize_dialogue("<Subject 1> turns and says \"また明日！\"", true),
            "<Subject 1> (S1) turns and says: <d>[Japanese] また明日！</d>"
        );
        // Existing speaker ID placed after the subject must be preserved without double insertion.
        let already_tagged = "The girl (S1) nods with a smile toward the camera and says: <d>[Japanese] おはよう！</d>";
        assert_eq!(normalize_dialogue(already_tagged, true), already_tagged);
        assert_eq!(
            normalize_dialogue(
                "The girl (S1) nods with a smile and says \"おはよう！\"",
                true
            ),
            "The girl (S1) nods with a smile and says: <d>[Japanese] おはよう！</d>"
        );
        // Compound subjects, modifiers, coordinate adjectives, and subjectless fragments.
        assert_eq!(
            normalize_dialogue("The boy and the girl wave and say \"バイバイ！\"", true),
            "The boy and the girl (S1) wave and say: <d>[Japanese] バイバイ！</d>"
        );
        assert_eq!(
            normalize_dialogue("The tall, slender girl turns and says \"こんにちは\"", true),
            "The tall, slender girl (S1) turns and says: <d>[Japanese] こんにちは</d>"
        );
        assert_eq!(
            normalize_dialogue("The girl in the red coat nods and says \"おはよう\"", true),
            "The girl in the red coat (S1) nods and says: <d>[Japanese] おはよう</d>"
        );
        assert_eq!(
            normalize_dialogue("Quietly says \"おはよう\"", true),
            "Quietly says: <d>[Japanese] おはよう</d>"
        );
        assert_eq!(
            normalize_dialogue("The girl points at the sign and says \"こっちだよ\"", true),
            "The girl (S1) points at the sign and says: <d>[Japanese] こっちだよ</d>"
        );
        let board_it = "Written on the board, it says \"Welcome\".";
        assert_eq!(normalize_dialogue(board_it, false), board_it);
    }

    #[test]
    fn ref2va_places_speaker_id_after_subject_tag() {
        let written = Written {
            scene: "2D anime style. The girl is the character shown in <Picture 1>.".into(),
            sounds: "Quiet room tone.".into(),
            shows: vec!["the girl".into()],
            quoted: vec!["振り向いて「おはよう！」と言う".into()],
            ..sample_written(vec![step(
                "<Picture 1> turns and says \"おはよう！\"",
                "",
                5.0,
            )])
        };
        let prompt = written.prompt_for(
            5.0,
            &PromptSpec {
                ref_images: 1,
                ..Default::default()
            },
        );
        assert!(
            prompt.contains("<Subject 1> (S1) turns and says: <d>[Japanese] おはよう！</d>"),
            "Ref2VA speaker ID should follow <Subject 1>:\n{prompt}"
        );
        assert!(
            !prompt.contains("and (S1) says"),
            "must never place (S1) after conjunction:\n{prompt}"
        );

        let described = Written {
            scene: "2D anime style. The girl is the character shown in <Picture 1>.".into(),
            shows: vec!["the girl".into()],
            quoted: vec!["振り向いて「おはよう！」と言う".into()],
            ..sample_written(vec![step(
                "The girl shown in <Picture 1> turns and says \"おはよう！\"",
                "",
                5.0,
            )])
        };
        let described_prompt = described.prompt_for(
            5.0,
            &PromptSpec {
                ref_images: 1,
                ..Default::default()
            },
        );
        assert!(
            described_prompt.contains(
                "The girl (<Subject 1>) (S1) turns and says: <d>[Japanese] おはよう！</d>"
            ),
            "Ref2VA described subject tag should precede (S1):\n{described_prompt}"
        );
    }

    #[test]
    fn normalize_dialogue_handles_multiple_utterances_signs_and_mixed_d_tags() {
        assert_eq!(
            normalize_dialogue(
                "The girl smiles and says \"おはよう\" and then shouts \"行くよ！\"",
                true
            ),
            "The girl (S1) smiles and says <d>[Japanese] おはよう</d> and then shouts: <d>[Japanese] 行くよ！</d>"
        );
        assert_eq!(
            normalize_dialogue(
                "The boy says \"Hello\". The girl (S2) replies \"Hi\".",
                false
            ),
            "The boy (S1) says: <d>[English] Hello</d>. The girl (S2) replies: <d>[English] Hi</d>"
        );
        assert_eq!(
            normalize_dialogue(
                "A neon sign reading \"営業中\" glows above the door, and the girl smiles and says \"いらっしゃいませ\".",
                true
            ),
            "A neon sign reading \"営業中\" glows above the door, and the girl (S1) smiles and says: <d>[Japanese] いらっしゃいませ</d>"
        );
        assert_eq!(
            normalize_dialogue(
                "The wooden sign says \"OPEN\" and the girl says \"Welcome\".",
                false
            ),
            "The wooden sign says \"OPEN\" and the girl (S1) says: <d>[English] Welcome</d>"
        );
        assert_eq!(
            normalize_dialogue(
                "The girl says \"いらっしゃいませ\" beneath a neon sign reading \"営業中\".",
                true
            ),
            "The girl (S1) says <d>[Japanese] いらっしゃいませ</d> beneath a neon sign reading \"営業中\"."
        );
        assert_eq!(
            normalize_dialogue(
                "The girl (S1) says: <d>[Japanese] おはよう</d> and then adds \"今日もいい天気だね\"",
                true
            ),
            "The girl (S1) says: <d>[Japanese] おはよう</d> and then adds: <d>[Japanese] 今日もいい天気だね</d>"
        );
        assert_eq!(
            normalize_dialogue(
                "The girl nods and says: <d>おはよう</d>. She smiles and says \"またね\"",
                true
            ),
            "The girl (S1) nods and says: <d>[Japanese] おはよう</d>. She (S1) smiles and says: <d>[Japanese] またね</d>"
        );
    }

    #[test]
    fn build_soundscape_always_strips_no_speech_and_leaked_dialogue() {
        let non_dialogue = Written {
            scene: "Live-action. A cat sits on a mat.".into(),
            sounds: "A soft thud. No speech.".into(),
            ..sample_written(vec![step("The cat blinks slowly.", "", 5.0)])
        };
        let prompt = non_dialogue.prompt_for(5.0, &PromptSpec::default());
        assert!(
            prompt.contains("\n\noverall_soundscape: A soft thud.\n\nnon_diegetic_music: N/A"),
            "No speech. must be stripped even without dialogue:\n{prompt}"
        );

        let only_no_speech = Written {
            sounds: "No speech.".into(),
            ..sample_written(vec![step("She nods silently.", "", 5.0)])
        };
        let only_no_speech_prompt = only_no_speech.prompt_for(5.0, &PromptSpec::default());
        assert!(
            only_no_speech_prompt
                .contains("\n\noverall_soundscape: N/A\n\nnon_diegetic_music: N/A"),
            "No speech. alone becomes N/A:\n{only_no_speech_prompt}"
        );

        assert_eq!(
            build_soundscape(
                "Footsteps on gravel. The girl (S1) says: <d>[Japanese] おはよう！</d>",
                0
            ),
            "Footsteps on gravel."
        );
        assert_eq!(
            build_soundscape(
                "The girl (S1) says: <d>[English] Hello!</d> Light wind blows.",
                0
            ),
            "Light wind blows."
        );
        assert_eq!(
            build_soundscape("Light rain falls. She says \"Hello!\".", 0),
            "Light rain falls."
        );
        assert_eq!(build_soundscape("She shouts \"Wait!\".", 0), "N/A");
        assert_eq!(
            build_soundscape("A wooden sign reading \"OPEN\" creaks in the wind.", 0),
            "A wooden sign reading \"OPEN\" creaks in the wind."
        );
    }

    #[test]
    fn l2va_appends_convergence_anchor_even_when_scene_mentions_picture_1() {
        let written = Written {
            scene: "2D anime style. The girl shown in <Picture 1> stands in a bright room.".into(),
            sounds: "Quiet room tone.".into(),
            ..sample_written(vec![step("She turns slowly toward the window.", "", 5.0)])
        };
        let prompt = written.prompt_for(
            5.0,
            &PromptSpec {
                has_last: true,
                ..Default::default()
            },
        );
        assert!(
            prompt.contains("Toward the end of the shot, the motion and framing converge into the pose, subject placement, and final composition established by <Picture 1>."),
            "L2VA must still add final convergence anchor when <Picture 1> only appears in scene:\n{prompt}"
        );

        let multi_shot = Written {
            scene: "2D anime style. A hallway.".into(),
            ..sample_written(vec![
                step("She walks past the doorframe of <Picture 1>.", "", 3.0),
                step(
                    "The camera cuts to a close-up of her smiling face.",
                    "",
                    3.0,
                ),
            ])
        };
        let multi_prompt = multi_shot.prompt_for(
            6.0,
            &PromptSpec {
                has_last: true,
                ..Default::default()
            },
        );
        assert!(
            multi_prompt.contains("Toward the end of the shot, the motion and framing converge into the pose, subject placement, and final composition established by <Picture 1>."),
            "L2VA multi-shot must check final shot steps, not earlier shots:\n{multi_prompt}"
        );

        let explicit_converge = Written {
            scene: "2D anime style. A bright room.".into(),
            ..sample_written(vec![step(
                "She turns and settles into the final pose of <Picture 1>.",
                "",
                5.0,
            )])
        };
        let explicit_prompt = explicit_converge.prompt_for(
            5.0,
            &PromptSpec {
                has_last: true,
                ..Default::default()
            },
        );
        assert!(
            !explicit_prompt
                .contains("Toward the end of the shot, the motion and framing converge"),
            "L2VA must not duplicate convergence anchor when final shot already cites <Picture 1>:\n{explicit_prompt}"
        );
    }

    #[test]
    fn stray_speaker_id_on_silent_step_is_removed() {
        assert_eq!(
            normalize_dialogue(
                "The girl (S1) slowly takes one step toward the camera, smiles lightly, and gives a small wave with her right hand.",
                true
            ),
            "The girl slowly takes one step toward the camera, smiles lightly, and gives a small wave with her right hand.",
            "silent action step must not carry a stray speaker ID"
        );
        assert_eq!(
            normalize_dialogue("<Subject 1> (S2) turns around and smiles.", true),
            "<Subject 1> turns around and smiles.",
            "silent Ref2VA step must not carry a stray speaker ID"
        );
        assert_eq!(
            normalize_dialogue("She wears a jacket (S-size) and walks.", true),
            "She wears a jacket (S-size) and walks.",
            "non-speaker parentheticals must remain untouched"
        );
    }

    #[test]
    fn misplaced_speaker_id_after_conjunction_adverb_or_to_is_relocated_to_subject() {
        assert_eq!(
            normalize_dialogue(
                "The man steadily steers the small boat through the waves while watching the horizon, and the woman laughs, grips the wooden rail tightly, leans forward, and (S2) cries out with a gasp: <d>[Japanese] あっ、見て、イルカが跳ねたよ！</d>",
                true
            ),
            "The man steadily steers the small boat through the waves while watching the horizon, and the woman (S2) laughs, grips the wooden rail tightly, leans forward, and cries out with a gasp: <d>[Japanese] あっ、見て、イルカが跳ねたよ！</d>",
            "speaker ID placed after conjunction must relocate to the clause subject"
        );
        assert_eq!(
            normalize_dialogue(
                "The girl steps forward and softly (S1) says: <d>[Japanese] おはよう</d>",
                true
            ),
            "The girl (S1) steps forward and softly says: <d>[Japanese] おはよう</d>",
            "speaker ID placed after adverb must relocate to the subject"
        );
        assert_eq!(
            normalize_dialogue(
                "She opens her mouth to (S1) say: <d>[Japanese] 待って</d>",
                true
            ),
            "She (S1) opens her mouth to say: <d>[Japanese] 待って</d>",
            "speaker ID placed after infinitive to must relocate to the subject"
        );
        assert_eq!(
            normalize_dialogue(
                "The woman (S2) turns around and cries out: <d>[Japanese] 待って</d>",
                true
            ),
            "The woman (S2) turns around and cries out: <d>[Japanese] 待って</d>",
            "valid subject-attached speaker ID must stay untouched"
        );
    }

    #[test]
    fn panting_moaning_and_gasping_verbs_attach_speaker_id() {
        assert_eq!(
            normalize_dialogue(
                "The runner stops by the bench and pants: <d>[Japanese] はぁ、やっと着いた！</d>",
                true
            ),
            "The runner (S1) stops by the bench and pants: <d>[Japanese] はぁ、やっと着いた！</d>",
            "panting dialogue must attach speaker ID"
        );
        assert_eq!(
            normalize_dialogue(
                "She stretches her shoulders and moans \"うーん、疲れた…\"",
                true
            ),
            "She (S1) stretches her shoulders and moans: <d>[Japanese] うーん、疲れた…</d>",
            "moaning dialogue must convert quotes to <d> and attach speaker ID"
        );
        assert_eq!(
            normalize_dialogue("He looks up at the fireworks and gasps \"すごい！\"", true),
            "He (S1) looks up at the fireworks and gasps: <d>[Japanese] すごい！</d>",
            "gasping dialogue must convert quotes to <d> and attach speaker ID"
        );
    }
}
