//! Having the LLM read the prompt of a still once more, against the request, before the
//! picture is made.
//!
//! The prompt the parts of an answer were put together into ([`depict::Written::laid`]) is
//! shown to the LLM sentence by sentence, each marked with what it is, and with the tags of the
//! pictures put back into the names the user calls them by. Of what it answers, only the faults
//! the code can make sure of are read: a piece of the request that no instruction carries, an
//! instruction that carries nothing the user asked for, a reference picture the request names
//! that its instruction does not point at, and a thing the last sentence keeps that the
//! request changes. Its other judgments (a word said otherwise, a degree, a request cut in two)
//! were wrong more often than right when measured, and are not read.
use crate::{
    depict::{self, Line},
    rewrite::{self, Role},
    tags::{self, Tags},
};
use serde_json::{Value, json, value::RawValue};

/// What the LLM is told about its job as the reader of a prompt.
pub const SYSTEM: &str = include_str!("depict_check.txt");

/// What the reader answers with, in the order it is to think in.
const SCHEMA: &str = include_str!("depict_check_schema.json");

/// How many answers are read against the request before giving up: the first, and those the
/// LLM writes again, told where the one before differed. As many as the replies read for the
/// words an answer leaves out ([`rewrite::TRIES`]).
pub const TRIES: u64 = rewrite::TRIES;

/// The pictures of a still, as the prompt counts them and the user calls them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pictures {
    /// Whether there is a picture to change: then it is the first.
    pub based: bool,
    /// How many reference pictures follow it.
    pub refs: usize,
    /// The form of the tags the image model reads.
    pub tags: Tags,
}

impl Pictures {
    /// The pictures a still is asked for with.
    #[must_use]
    pub fn of(ask: &depict::Ask) -> Self {
        let has = |wanted: fn(&Role) -> bool| ask.sights.iter().filter(|s| wanted(&s.role)).count();
        Self {
            based: ask.based(),
            refs: has(|role| matches!(role, Role::Reference(_))),
            tags: ask.tags,
        }
    }

    /// How many pictures there are.
    #[must_use]
    pub fn count(self) -> usize {
        usize::from(self.based) + self.refs
    }

    /// The name the user calls picture `n` (its tag's number) by on the page.
    fn name(self, n: usize) -> Option<String> {
        if self.based && n == 1 {
            return Some("元画像".to_owned());
        }
        let k = n.checked_sub(usize::from(self.based))?;
        match k {
            0 => None,
            1 if self.refs == 1 => Some("設定画".to_owned()),
            k if k <= self.refs => Some(format!("設定画{k}")),
            _ => None,
        }
    }

    /// The line the reader is told the pictures in.
    fn line(self) -> String {
        let mut said = Vec::new();
        if self.based {
            said.push("元画像 (the picture to change)".to_owned());
        }
        if self.refs > 0 {
            let first = 1 + usize::from(self.based);
            let names: Vec<String> = (first..first + self.refs)
                .filter_map(|n| self.name(n))
                .collect();
            let what = if self.refs == 1 {
                "reference image"
            } else {
                "reference images"
            };
            said.push(format!("{} ({what})", names.join(", ")));
        }
        let line = said.join(", ");
        if self.alone() {
            format!("{line}. The prompt calls it \"the image\".")
        } else {
            line
        }
    }

    /// Whether the prompt calls its only picture "the image", with no tag
    /// ([`depict::with_tags`]).
    fn alone(self) -> bool {
        self.tags == Tags::Image && self.count() == 1
    }

    /// `sentence` with every picture called by its name.
    fn called(self, sentence: &str) -> String {
        let sentence = depict::tagged(sentence, self.count(), self.tags);
        let mut out = String::with_capacity(sentence.len());
        let mut rest = sentence.as_str();
        while let Some(letter) = rest.chars().next() {
            if let Some(tag) = tags::at(rest) {
                let name = tags::numbers(tag).first().and_then(|n| self.name(*n));
                out.push_str(name.as_deref().unwrap_or(tag));
                rest = &rest[tag.len()..];
            } else {
                out.push(letter);
                rest = &rest[letter.len_utf8()..];
            }
        }
        out
    }

    /// The numbers of the tags of the reference pictures `words` (of the request) name.
    fn named(self, words: &str) -> Vec<usize> {
        const REFERENCE: &str = "設定画";
        if self.alone() {
            // no tag points at the only picture
            return Vec::new();
        }
        let words: String = words.chars().map(half_width).collect();
        let mut named = Vec::new();
        for (at, _) in words.match_indices(REFERENCE) {
            let after = words[at + REFERENCE.len()..].trim_start_matches(SPACES);
            let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
            // 設定画3, 3枚目の設定画, or 設定画 alone, which is a number only when there is one
            let k = digits
                .parse()
                .ok()
                .or_else(|| counted(&words[..at]))
                .or((self.refs == 1).then_some(1));
            let n = k
                .filter(|k| (1..=self.refs).contains(k))
                .map(|k| k + usize::from(self.based));
            if let Some(n) = n.filter(|n| !named.contains(n)) {
                named.push(n);
            }
        }
        named
    }
}

/// The spaces the user may write between a word and its number.
const SPACES: [char; 2] = [' ', '\u{3000}'];

/// `letter`, with a full-width digit as its half-width one.
fn half_width(letter: char) -> char {
    match letter {
        '０'..='９' => {
            char::from_u32(u32::from(letter) - u32::from('０') + u32::from('0')).unwrap_or(letter)
        }
        _ => letter,
    }
}

/// The number `text` ends in when it counts a picture: 「2枚目の」.
fn counted(text: &str) -> Option<usize> {
    let rest = text.strip_suffix('の')?.trim_end_matches(SPACES);
    let rest = rest.strip_suffix("枚目")?.trim_end_matches(SPACES);
    let digits = rest.len() - rest.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    rest[rest.len() - digits..].parse().ok()
}

/// What the reader is given: the pictures, the request and the prompt, one numbered sentence
/// on each line, marked with what it is.
#[must_use]
pub fn text(pictures: Pictures, request: &str, laid: &[(Line, String)]) -> String {
    let sentences: Vec<String> = laid
        .iter()
        .enumerate()
        .map(|(n, (line, sentence))| {
            let mark = match line {
                Line::Order => "order",
                Line::Stays => "stays",
                Line::Looks | Line::Style => "looks",
            };
            format!("{}. [{mark}] {}", n + 1, pictures.called(sentence))
        })
        .collect();
    format!(
        "The pictures: {}\n\nThe request:\n{request}\n\nThe prompt:\n{}",
        pictures.line(),
        sentences.join("\n")
    )
}

/// The body for `POST /chat/completions`: no picture, and no warmth.
#[must_use]
pub fn body(model: Option<&str>, text: &str, seed: u64) -> depict::Body {
    let messages = json!([
        {"role": "system", "content": SYSTEM},
        {"role": "user", "content": text},
    ]);
    let schema = RawValue::from_string(SCHEMA.trim().to_owned()).expect("the schema is JSON");
    let max_tokens =
        depict::token_budget(1024 + text.chars().count().saturating_mul(2), 2048, 8192);
    depict::Body::new(
        model,
        messages,
        0.0,
        seed,
        "prompt_check",
        schema,
        max_tokens,
    )
}

/// Where a prompt does not say what the user said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Difference {
    /// A piece of the request that no instruction carries.
    Missing { words: String },
    /// A piece of the request whose instructions do not point at the reference pictures it
    /// names (`missing`, by the numbers of their tags).
    Unpointed {
        words: String,
        missing: Vec<usize>,
        sentences: String,
    },
    /// An instruction that carries nothing the user asked for.
    Unasked { sentence: String },
    /// A thing the last sentence keeps that the request does not leave as it is.
    Kept { thing: String, note: String },
}

impl Difference {
    /// The line the LLM is told it in, when it is asked to write its answer again.
    fn line(&self, pictures: Pictures) -> String {
        match self {
            Self::Missing { words } => {
                format!("- 「{words}」 stands in no instruction of the prompt.")
            }
            Self::Unasked { sentence } => {
                format!("- The instruction \"{sentence}\" carries nothing the user asked for.")
            }
            Self::Unpointed {
                words,
                missing,
                sentences,
            } => {
                let named: Vec<String> = missing
                    .iter()
                    .map(|n| {
                        let name = pictures.name(*n).unwrap_or_default();
                        format!("{name}, which is {}", pictures.tags.tag(*n))
                    })
                    .collect();
                format!(
                    "- 「{words}」 names {}, but its instruction \"{sentences}\" does not point at it.",
                    named.join(" and ")
                )
            }
            Self::Kept { thing, note } => {
                let line = format!(
                    "- \"keeps\" names \"{thing}\", which the request does not leave as it is."
                );
                if note.is_empty() {
                    line
                } else {
                    format!("{line} {note}")
                }
            }
        }
    }

    /// What the user is shown of it.
    #[must_use]
    pub fn shown(&self, pictures: Pictures) -> String {
        match self {
            Self::Missing { words } => format!("指示になっていない: {words}"),
            Self::Unasked { sentence } => format!("頼んでいない命令: {sentence}"),
            Self::Unpointed { words, missing, .. } => {
                let names: Vec<String> = missing.iter().filter_map(|n| pictures.name(*n)).collect();
                format!("{}を指していない: {words}", names.join("・"))
            }
            Self::Kept { thing, note } if note.is_empty() => format!("残すと書いている: {thing}"),
            Self::Kept { note, .. } => note.clone(),
        }
    }
}

/// Reads the reader's reply about the prompt laid out in `laid`.
pub fn read(
    reply: &Value,
    laid: &[(Line, String)],
    pictures: Pictures,
) -> Result<Vec<Difference>, String> {
    let (data, text) = rewrite::answer(reply)?;
    let (Some(orders), Some(stays)) = (data["orders"].as_array(), data["stays"].as_array()) else {
        return Err(rewrite::brief("no orders and stays in", &text));
    };
    let words = |entry: &Value| rewrite::one_line(entry["words"].as_str());
    // the numbers of the instructions each piece of the request is carried by
    let carried: Vec<(String, Vec<usize>)> = orders
        .iter()
        .map(|entry| {
            let by = entry["by"].as_array().into_iter().flatten();
            let by = by
                .filter_map(Value::as_u64)
                .filter_map(|n| usize::try_from(n).ok())
                .filter(|n| matches!(laid.get(n.wrapping_sub(1)), Some((Line::Order, _))));
            (words(entry), by.collect())
        })
        .collect();
    let mut differs = Vec::new();
    for (words, by) in &carried {
        if by.is_empty() {
            if !words.is_empty() {
                differs.push(Difference::Missing {
                    words: words.clone(),
                });
            }
            continue;
        }
        let sentences: Vec<&str> = by.iter().map(|n| laid[n - 1].1.as_str()).collect();
        let pointed: Vec<usize> = sentences.iter().flat_map(|s| tags::numbers(s)).collect();
        let missing: Vec<usize> = pictures
            .named(words)
            .into_iter()
            .filter(|n| !pointed.contains(n))
            .collect();
        if !missing.is_empty() {
            differs.push(Difference::Unpointed {
                words: words.clone(),
                missing,
                sentences: sentences.join(" "),
            });
        }
    }
    for (n, (line, sentence)) in laid.iter().enumerate() {
        if *line == Line::Order && !carried.iter().any(|(_, by)| by.contains(&(n + 1))) {
            differs.push(Difference::Unasked {
                sentence: sentence.clone(),
            });
        }
    }
    for entry in stays {
        if entry["fate"].as_str().is_some_and(|fate| fate != "stays") {
            differs.push(Difference::Kept {
                thing: rewrite::one_line(entry["thing"].as_str()),
                note: rewrite::one_line(entry["note"].as_str()),
            });
        }
    }
    Ok(differs)
}

/// What the LLM is told when asked to write its answer again: the `prompt` put together
/// from it, and where it `differs` from the request.
#[must_use]
pub fn told(prompt: &str, differs: &[Difference], pictures: Pictures) -> String {
    let lines: Vec<String> = differs.iter().map(|d| d.line(pictures)).collect();
    format!(
        "A reader checked the prompt that was put together from your last answer against the \
         request. That prompt was:\n{prompt}\nIt does not say what the user said in these \
         places:\n{}\nWrite your answer again so that these places say what the user said. \
         Change nothing else.",
        lines.join("\n")
    )
}

/// Why a prompt is not used when the reader still finds it to differ from the request where
/// `differs` says, after [`TRIES`] readings: what the user is told of the take that fails.
#[must_use]
pub fn unresolved(differs: &[Difference], pictures: Pictures) -> String {
    let shown: Vec<String> = differs.iter().map(|d| d.shown(pictures)).collect();
    format!("prompt が指示と食い違う所: {}", rewrite::quoted(&shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMAGE3: Pictures = Pictures {
        based: true,
        refs: 3,
        tags: Tags::Image,
    };

    fn laid(sentences: &[(Line, &str)]) -> Vec<(Line, String)> {
        sentences
            .iter()
            .map(|(line, text)| (*line, (*text).to_owned()))
            .collect()
    }

    /// The prompt of the example: three instructions and what stays.
    fn example() -> Vec<(Line, String)> {
        laid(&[
            (
                Line::Order,
                "Replace the background of <image1> with the beach from <image4>.",
            ),
            (
                Line::Order,
                "Change the hat of the girl in <image1> to the hat shown in <image2>.",
            ),
            (
                Line::Order,
                "Keep the clothes of the girl in <image1> as they are.",
            ),
            (
                Line::Stays,
                "Keep the girl's face, her pose and the lighting of <image1> unchanged.",
            ),
        ])
    }

    const REQUEST: &str = "背景を設定画3にすりかえて。帽子は設定画1に合わせて。服はそのまま。";
    const PIECES: [&str; 3] = [
        "背景を設定画3にすりかえて。",
        "帽子は設定画1に合わせて。",
        "服はそのまま。",
    ];

    fn reply(content: &Value) -> Value {
        json!({"choices": [{"message": {"content": content.to_string()}, "finish_reason": "stop"}]})
    }

    /// A reply whose orders are the pieces of the request, carried by `by`.
    fn orders(by: &[&[u64]]) -> Vec<Value> {
        PIECES
            .iter()
            .zip(by)
            .map(|(words, by)| {
                json!({"words": words, "by": by, "back": "", "same": "yes", "note": ""})
            })
            .collect()
    }

    fn stays_all() -> Value {
        json!([
            {"thing": "the girl's face", "fate": "stays", "note": ""},
            {"thing": "her pose", "fate": "stays", "note": ""},
            {"thing": "the lighting of 元画像", "fate": "stays", "note": ""},
        ])
    }

    fn read_of(
        orders: &[Value],
        stays: &Value,
        laid: &[(Line, String)],
        pictures: Pictures,
    ) -> Vec<Difference> {
        read(
            &reply(&json!({"orders": orders, "stays": stays})),
            laid,
            pictures,
        )
        .expect("readable")
    }

    #[test]
    fn the_pictures_are_told_by_the_names_the_user_calls_them() {
        let line = |based, refs, tags| Pictures { based, refs, tags }.line();
        for (based, refs, tags, wanted) in [
            (
                true,
                3,
                Tags::Image,
                "元画像 (the picture to change), 設定画1, 設定画2, 設定画3 (reference images)",
            ),
            (
                true,
                1,
                Tags::Image,
                "元画像 (the picture to change), 設定画 (reference image)",
            ),
            (
                true,
                0,
                Tags::Image,
                "元画像 (the picture to change). The prompt calls it \"the image\".",
            ),
            (true, 0, Tags::Picture, "元画像 (the picture to change)"),
            (false, 2, Tags::Image, "設定画1, 設定画2 (reference images)"),
            (
                false,
                1,
                Tags::Image,
                "設定画 (reference image). The prompt calls it \"the image\".",
            ),
            (false, 1, Tags::Picture, "設定画 (reference image)"),
        ] {
            assert_eq!(
                line(based, refs, tags),
                wanted,
                "based {based}, {refs} refs, {tags:?}"
            );
        }
    }

    #[test]
    fn the_reader_is_given_the_prompt_sentence_by_sentence_with_the_pictures_by_name() {
        assert_eq!(
            text(IMAGE3, REQUEST, &example()),
            "The pictures: 元画像 (the picture to change), 設定画1, 設定画2, 設定画3 (reference images)\n\
             \n\
             The request:\n\
             背景を設定画3にすりかえて。帽子は設定画1に合わせて。服はそのまま。\n\
             \n\
             The prompt:\n\
             1. [order] Replace the background of 元画像 with the beach from 設定画3.\n\
             2. [order] Change the hat of the girl in 元画像 to the hat shown in 設定画1.\n\
             3. [order] Keep the clothes of the girl in 元画像 as they are.\n\
             4. [stays] Keep the girl's face, her pose and the lighting of 元画像 unchanged."
        );
    }

    #[test]
    fn how_the_pictures_and_the_sentences_are_marked() {
        let sentences = laid(&[
            (Line::Order, "Turn <image1> into a <Picture 1> of <image5>."),
            (Line::Looks, "<image1> looks warm."),
            (Line::Style, "A photograph."),
        ]);
        let one = Pictures {
            based: true,
            refs: 0,
            tags: Tags::Image,
        };
        assert_eq!(
            text(one, "絵を暖かく", &sentences),
            "The pictures: 元画像 (the picture to change). The prompt calls it \"the image\".\n\
             \n\
             The request:\n\
             絵を暖かく\n\
             \n\
             The prompt:\n\
             1. [order] Turn the image into a the image of <image5>.\n\
             2. [looks] The image looks warm.\n\
             3. [looks] A photograph.",
            "one picture is the image; a tag past the pictures stays; a style is marked as looks"
        );
        let refs = Pictures {
            based: false,
            refs: 1,
            tags: Tags::Picture,
        };
        assert!(
            text(
                refs,
                "猫",
                &laid(&[(Line::Order, "Draw the cat of <image1>.")])
            )
            .ends_with("1. [order] Draw the cat of 設定画."),
            "the only reference picture is 設定画, whichever form its tag came in"
        );
        let two = Pictures {
            based: false,
            refs: 2,
            tags: Tags::Picture,
        };
        assert!(
            text(
                two,
                "猫",
                &laid(&[(Line::Order, "Put <Picture 1> on <Picture 2>.")])
            )
            .ends_with("1. [order] Put 設定画1 on 設定画2.")
        );
    }

    #[test]
    fn the_reader_is_asked_without_pictures_and_without_warmth_for_an_answer_in_its_schema() {
        let body = body(Some("gemma"), "The pictures: 元画像", 7);
        let schema = body_schema(&body);
        let sent = serde_json::to_value(&body).expect("JSON");
        assert_eq!(sent["model"], "gemma");
        assert_eq!(
            sent["messages"][0],
            json!({"role": "system", "content": SYSTEM})
        );
        assert_eq!(
            sent["messages"][1],
            json!({"role": "user", "content": "The pictures: 元画像"}),
            "one text, and no picture"
        );
        assert_eq!(sent["max_tokens"], 2048);
        assert_eq!(sent["temperature"], 0.0);
        assert_eq!(sent["seed"], 7);
        assert_eq!(
            sent["chat_template_kwargs"],
            json!({"enable_thinking": false})
        );
        assert_eq!(sent["response_format"]["type"], "json_schema");
        assert_eq!(
            sent["response_format"]["json_schema"]["name"],
            "prompt_check"
        );
        assert_eq!(sent["response_format"]["json_schema"]["strict"], true);
        // the LLM writes its keys in the order the schema names them
        let at = |key: &str| {
            schema
                .find(&format!("\"{key}\":"))
                .unwrap_or_else(|| panic!("{key} in {schema}"))
        };
        let keys = [
            "orders", "words", "by", "back", "same", "note", "stays", "thing", "fate",
        ];
        assert!(
            keys.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
            "{schema}"
        );
        assert_eq!(
            sent["response_format"]["json_schema"]["schema"]["properties"]["stays"]["items"]["properties"]
                ["fate"]["enum"],
            json!([
                "stays",
                "changed",
                "out of the frame",
                "gone with the background"
            ])
        );
    }

    fn body_schema(body: &depict::Body) -> String {
        let sent = serde_json::to_string(body).expect("JSON");
        let at = sent.find("\"schema\":").expect("a schema") + "\"schema\":".len();
        sent[at..sent.len() - 3].to_owned()
    }

    #[test]
    fn the_reference_pictures_a_piece_of_the_request_names_are_read_from_it() {
        let named = |words: &str, based: bool, refs: usize| {
            Pictures {
                based,
                refs,
                tags: Tags::Picture,
            }
            .named(words)
        };
        for (words, based, refs, wanted) in [
            ("背景を設定画3にすりかえて。", true, 3, vec![4]),
            ("設定画 1 の帽子", true, 2, vec![2]),
            ("１枚目の設定画の帽子", true, 2, vec![2]),
            ("設定画のマフラーを右の箱の上に置いて。", true, 1, vec![2]),
            ("設定画のマフラー", true, 2, vec![]),
            (
                "設定画1の人形が設定画2の浜辺に立って、",
                false,
                2,
                vec![1, 2],
            ),
            ("設定画5に合わせて", true, 3, vec![]),
            ("元画像の帽子を赤に", true, 2, vec![]),
        ] {
            assert_eq!(
                named(words, based, refs),
                wanted,
                "{words}: based {based}, {refs} refs"
            );
        }
        // one picture of a model that reads <image1> is "the image": no tag points at it
        let alone = Pictures {
            based: false,
            refs: 1,
            tags: Tags::Image,
        };
        assert!(alone.named("設定画の猫を描いて").is_empty());
    }

    #[test]
    fn only_the_differences_the_code_can_make_sure_of_are_read() {
        let lighting = json!([
            {"thing": "the girl's face", "fate": "stays", "note": ""},
            {"thing": "her pose", "fate": "stays", "note": ""},
            {"thing": "the lighting of 元画像", "fate": "gone with the background",
             "note": "背景を替えるのに、光を残すと書いています。"},
        ]);
        assert_eq!(
            read_of(&orders(&[&[1], &[2], &[3]]), &lighting, &example(), IMAGE3),
            [Difference::Kept {
                thing: "the lighting of 元画像".into(),
                note: "背景を替えるのに、光を残すと書いています。".into(),
            }]
        );
        let mut said = orders(&[&[1], &[2], &[3]]);
        said[0]["same"] = json!("no");
        said[0]["note"] = json!("背景を設定画2から取っています。");
        assert_eq!(
            read_of(&said, &stays_all(), &example(), IMAGE3),
            [],
            "what is said otherwise is not read"
        );
        let mut wrong = example();
        wrong[0].1 = "Replace the background of <image1> with the beach from <image3>.".into();
        assert_eq!(
            read_of(&orders(&[&[1], &[2], &[3]]), &stays_all(), &wrong, IMAGE3),
            [Difference::Unpointed {
                words: PIECES[0].into(),
                missing: vec![4],
                sentences: "Replace the background of <image1> with the beach from <image3>."
                    .into(),
            }]
        );
        let lost = [
            Difference::Missing {
                words: PIECES[2].into(),
            },
            Difference::Unasked {
                sentence: "Keep the clothes of the girl in <image1> as they are.".into(),
            },
        ];
        assert_eq!(
            read_of(
                &orders(&[&[1], &[2], &[]]),
                &stays_all(),
                &example(),
                IMAGE3
            ),
            lost
        );
        assert_eq!(
            read_of(
                &orders(&[&[1], &[2], &[4]]),
                &stays_all(),
                &example(),
                IMAGE3
            ),
            lost,
            "a number that is no instruction is not counted"
        );
        assert_eq!(
            read_of(
                &orders(&[&[1, 2], &[2], &[3]]),
                &stays_all(),
                &example(),
                IMAGE3
            ),
            [],
            "a piece carried by two instructions is no difference in itself"
        );
    }

    #[test]
    fn a_reference_picture_is_missed_in_either_form_of_tags() {
        let picture = laid(&[
            (
                Line::Order,
                "Replace the background in <Picture 1> with the background from <Picture 3>.",
            ),
            (
                Line::Order,
                "Change the hat of the girl in <Picture 1> to the hat shown in <Picture 2>.",
            ),
            (
                Line::Order,
                "Keep the clothes of the girl in <Picture 1> as they are.",
            ),
        ]);
        let pictures = Pictures {
            tags: Tags::Picture,
            ..IMAGE3
        };
        let found = read_of(&orders(&[&[1], &[2], &[3]]), &json!([]), &picture, pictures);
        assert_eq!(
            found,
            [Difference::Unpointed {
                words: PIECES[0].into(),
                missing: vec![4],
                sentences:
                    "Replace the background in <Picture 1> with the background from <Picture 3>."
                        .into(),
            }]
        );
        assert_eq!(
            told("P.", &found, pictures),
            "A reader checked the prompt that was put together from your last answer against the \
             request. That prompt was:\n\
             P.\n\
             It does not say what the user said in these places:\n\
             - 「背景を設定画3にすりかえて。」 names 設定画3, which is <Picture 4>, but its \
             instruction \"Replace the background in <Picture 1> with the background from \
             <Picture 3>.\" does not point at it.\n\
             Write your answer again so that these places say what the user said. Change nothing else."
        );
        // with no picture to change, the reference pictures are counted from 1
        let doll = laid(&[(Line::Order, "Place the doll from <image1> on a beach.")]);
        let refs = Pictures {
            based: false,
            refs: 2,
            tags: Tags::Image,
        };
        let on = vec![
            json!({"words": "設定画1の人形が設定画2の浜辺に立って、", "by": [1], "back": "", "same": "yes", "note": ""}),
        ];
        assert_eq!(
            read_of(&on, &json!([]), &doll, refs),
            [Difference::Unpointed {
                words: "設定画1の人形が設定画2の浜辺に立って、".into(),
                missing: vec![2],
                sentences: "Place the doll from <image1> on a beach.".into(),
            }]
        );
    }

    #[test]
    fn a_reply_that_is_no_reading_is_refused() {
        for content in [
            json!({}),
            json!({"orders": []}),
            json!({"stays": []}),
            json!({"orders": {}, "stays": []}),
        ] {
            assert!(
                read(&reply(&content), &example(), IMAGE3).is_err(),
                "{content}"
            );
        }
        let plain =
            json!({"choices": [{"message": {"content": "Looks fine."}, "finish_reason": "stop"}]});
        assert!(read(&plain, &example(), IMAGE3).is_err());
        assert_eq!(
            read(
                &reply(&json!({"orders": [], "stays": []})),
                &example(),
                IMAGE3
            )
            .expect("readable"),
            [
                Difference::Unasked {
                    sentence: example()[0].1.clone()
                },
                Difference::Unasked {
                    sentence: example()[1].1.clone()
                },
                Difference::Unasked {
                    sentence: example()[2].1.clone()
                },
            ],
            "no piece of the request is carried by any instruction"
        );
    }

    #[test]
    fn each_difference_is_told_on_a_line_of_its_own_when_asking_again() {
        let differs = [
            Difference::Missing {
                words: "服はそのまま。".into(),
            },
            Difference::Unasked {
                sentence: "Add a crown.".into(),
            },
            Difference::Unpointed {
                words: "帽子を設定画1、マフラーを設定画2から".into(),
                missing: vec![2, 3],
                sentences: "Change the hat. Wrap a scarf.".into(),
            },
            Difference::Kept {
                thing: "the lighting".into(),
                note: "背景を替えるのに、光を残すと書いています。".into(),
            },
            Difference::Kept {
                thing: "the window".into(),
                note: String::new(),
            },
        ];
        assert_eq!(
            told("Change the hat. Wrap a scarf.", &differs, IMAGE3),
            "A reader checked the prompt that was put together from your last answer against the \
             request. That prompt was:\n\
             Change the hat. Wrap a scarf.\n\
             It does not say what the user said in these places:\n\
             - 「服はそのまま。」 stands in no instruction of the prompt.\n\
             - The instruction \"Add a crown.\" carries nothing the user asked for.\n\
             - 「帽子を設定画1、マフラーを設定画2から」 names 設定画1, which is <image2> and \
             設定画2, which is <image3>, but its instruction \"Change the hat. Wrap a scarf.\" does \
             not point at it.\n\
             - \"keeps\" names \"the lighting\", which the request does not leave as it is. \
             背景を替えるのに、光を残すと書いています。\n\
             - \"keeps\" names \"the window\", which the request does not leave as it is.\n\
             Write your answer again so that these places say what the user said. Change nothing else."
        );
        let shown: Vec<String> = differs.iter().map(|d| d.shown(IMAGE3)).collect();
        assert_eq!(
            shown,
            [
                "指示になっていない: 服はそのまま。",
                "頼んでいない命令: Add a crown.",
                "設定画1・設定画2を指していない: 帽子を設定画1、マフラーを設定画2から",
                "背景を替えるのに、光を残すと書いています。",
                "残すと書いている: the window",
            ]
        );
    }

    #[test]
    fn differences_that_stay_are_why_the_prompt_is_turned_down() {
        let differs = [
            Difference::Kept {
                thing: "the light".into(),
                note: "背景を替えるのに、光を残すと書いています。".into(),
            },
            Difference::Unpointed {
                words: "背景を設定画3に".into(),
                missing: vec![4],
                sentences: "Replace the background.".into(),
            },
        ];
        assert_eq!(
            unresolved(&differs, IMAGE3),
            "prompt が指示と食い違う所: 「背景を替えるのに、光を残すと書いています。」「設定画3を指していない: 背景を設定画3に」"
        );
    }

    #[test]
    fn the_names_follow_the_count_of_the_pictures() {
        assert_eq!(IMAGE3.name(1).as_deref(), Some("元画像"));
        assert_eq!(IMAGE3.name(4).as_deref(), Some("設定画3"));
        assert_eq!(IMAGE3.name(5), None);
        let one = Pictures {
            based: true,
            refs: 1,
            tags: Tags::Image,
        };
        assert_eq!(one.name(2).as_deref(), Some("設定画"));
        let refs = Pictures {
            based: false,
            refs: 2,
            tags: Tags::Image,
        };
        assert_eq!(refs.name(1).as_deref(), Some("設定画1"));
        assert_eq!(refs.name(0), None);
    }
}
