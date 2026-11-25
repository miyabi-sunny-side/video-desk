//! Asking the LLM to translate a passage of a prompt: into Japanese, for the user to read what
//! the prompt says, and into English from what the user wrote in its place.
//!
//! A translation may not touch two things: the words someone speaks, which stand in quotes in
//! their original language, and the tags of the pictures, in either form ([`crate::tags`]).
//! [`lost`] finds the ones a translation did not keep.
use crate::tags::{self, Tags};
use serde::Deserialize;
use serde_json::{Value, json};

/// What the LLM is told about translating a passage into Japanese.
pub const TO_JAPANESE: &str = include_str!("translate_to_japanese.txt");
/// What it is told about translating one into English.
pub const TO_ENGLISH: &str = include_str!("translate_to_english.txt");

/// How many replies are read before a translation that lost something is handed out as it is.
pub const TRIES: u64 = 2;

/// The most letters a passage may have: a few paragraphs, which the LLM still answers whole.
pub const LONGEST: usize = 2000;
/// The fewest tokens an answer is given room for.
const LEAST_ROOM: usize = 1024;
/// The most letters of the prompt around it the LLM is given.
pub const WIDEST: usize = 12000;

/// The language a passage is translated into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum To {
    /// Japanese, from the English of the prompt.
    Ja,
    /// English, from Japanese.
    En,
}

/// A passage to translate, as the LLM is told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask<'a> {
    pub text: &'a str,
    pub to: To,
    /// The prompt the passage stands in; empty when it is not known.
    pub context: &'a str,
    /// The English passage a translation into English takes the place of; empty when there is none.
    pub replaces: &'a str,
    pub seed: u64,
    /// What the last answer did not keep ([`lost`]).
    pub lost: &'a [String],
}

/// The prompt around a passage as the LLM is given it: all of it, or nothing when it is longer
/// than [`WIDEST`]. A part of it would tell the LLM a different story.
#[must_use]
pub fn around(context: &str) -> &str {
    if context.chars().count() > WIDEST {
        ""
    } else {
        context
    }
}

/// How many tokens the answer to a passage is given room for: two for each of its letters.
/// A Japanese letter can take more than one token, and an answer that is cut off is no JSON.
fn room(text: &str) -> usize {
    (2 * text.chars().count()).max(LEAST_ROOM)
}

/// What the LLM is told about translating into `to`. The tag it is shown has the form of
/// the tags of the passage, or of the prompt around it.
fn system(ask: &Ask) -> String {
    let told = match ask.to {
        To::Ja => TO_JAPANESE,
        To::En => TO_ENGLISH,
    };
    let form = [ask.text, ask.replaces, ask.context]
        .into_iter()
        .find_map(Tags::of);
    match form {
        Some(Tags::Image) => Tags::Image.rewritten(told),
        Some(Tags::Picture) | None => told.to_owned(),
    }
}

/// The body for `POST /chat/completions`.
#[must_use]
pub fn body(model: Option<&str>, ask: &Ask) -> Value {
    let mut said = Vec::new();
    if !ask.context.is_empty() {
        said.push(format!(
            "The prompt the passage belongs to:\n{}",
            ask.context
        ));
    }
    if ask.to == To::En && !ask.replaces.is_empty() {
        said.push(format!(
            "The English passage it takes the place of:\n{}",
            ask.replaces
        ));
    }
    said.push(format!("The passage:\n{}", ask.text));
    if !ask.lost.is_empty() {
        let named = ask
            .lost
            .iter()
            .fold(String::new(), |all, part| all + "「" + part + "」");
        said.push(format!(
            "Your last answer did not keep these parts as they are: {named}. Copy them into \
             the translation unchanged."
        ));
    }
    let content: Vec<Value> = said
        .into_iter()
        .map(|text| json!({"type": "text", "text": text}))
        .collect();
    let mut body = json!({
        "messages": [
            {"role": "system", "content": system(ask)},
            {"role": "user", "content": content},
        ],
        "max_tokens": room(ask.text),
        // low: the passage is carried over, not retold
        "temperature": 0.2,
        "seed": ask.seed,
        // llama.cpp hands this to the chat template: answer without thinking first
        "chat_template_kwargs": {"enable_thinking": false},
        "response_format": {
            "type": "json_schema",
            "json_schema": {
                "name": "translation",
                "strict": true,
                "schema": {
                    "type": "object",
                    "properties": {"text": {"type": "string"}},
                    "required": ["text"],
                    "additionalProperties": false,
                },
            },
        },
    });
    if let Some(model) = model {
        body["model"] = json!(model);
    }
    body
}

/// Reads a reply: the translation, with the quotes of English when it is English.
pub fn read(reply: &Value, to: To) -> Result<String, String> {
    let choice = &reply["choices"][0];
    let content = choice["message"]["content"].as_str().unwrap_or("").trim();
    let unreadable = || {
        let head: String = content.chars().take(200).collect();
        format!(
            "no translation in the LLM's reply (finish_reason: {}): {head}",
            choice["finish_reason"]
        )
    };
    let (start, end) = content
        .find('{')
        .zip(content.rfind('}'))
        .ok_or_else(unreadable)?;
    let data: Value =
        serde_json::from_str(content.get(start..=end).unwrap_or("")).map_err(|_| unreadable())?;
    let text = data["text"].as_str().unwrap_or("").trim();
    if text.is_empty() {
        return Err(unreadable());
    }
    Ok(match to {
        To::Ja => text.to_owned(),
        // the LLM now and then keeps the brackets a spoken line stood in
        To::En => text.replace(['「', '」', '『', '』'], "\""),
    })
}

/// The marks that open a quote, each with the one that closes it.
const QUOTES: [(char, char); 4] = [('"', '"'), ('“', '”'), ('「', '」'), ('『', '』')];

/// What a translation of `text` has to keep as it is: the tags of the pictures, and the
/// words that stand in quotes. Each is named once, the tags first.
#[must_use]
pub fn fixed(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let keep = |list: &mut Vec<String>, part: &str| {
        if !part.is_empty() && !list.iter().any(|kept| kept == part) {
            list.push(part.to_owned());
        }
    };
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let after = &rest[letter.len_utf8()..];
        if let Some(tag) = tags::at(rest) {
            keep(&mut tags, tag);
            rest = &rest[tag.len()..];
            continue;
        }
        let closed = QUOTES
            .iter()
            .find(|(open, _)| *open == letter)
            .and_then(|(_, close)| after.find(*close).map(|end| (end, close.len_utf8())));
        match closed {
            Some((end, close)) => {
                keep(&mut words, after[..end].trim());
                rest = &after[end + close..];
            }
            None => rest = after,
        }
    }
    tags.extend(words);
    tags
}

/// The parts of `source` a `translation` had to keep and did not.
#[must_use]
pub fn lost(source: &str, translation: &str) -> Vec<String> {
    fixed(source)
        .into_iter()
        .filter(|part| !translation.contains(part.as_str()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(text: &str, to: To) -> Ask<'_> {
        Ask {
            text,
            to,
            context: "",
            replaces: "",
            seed: 7,
            lost: &[],
        }
    }

    fn reply(content: &str) -> Value {
        json!({"choices": [{"message": {"content": content}, "finish_reason": "stop"}]})
    }

    fn texts(body: &Value) -> Vec<String> {
        body["messages"][1]["content"]
            .as_array()
            .expect("parts")
            .iter()
            .map(|part| part["text"].as_str().expect("text").to_owned())
            .collect()
    }

    #[test]
    fn a_passage_is_asked_for_in_the_language_it_goes_into() {
        let into_japanese = body(None, &ask("The boy stops and turns around.", To::Ja));
        assert_eq!(into_japanese["messages"][0]["role"], "system");
        assert_eq!(into_japanese["messages"][0]["content"], TO_JAPANESE);
        assert_eq!(
            texts(&into_japanese),
            ["The passage:\nThe boy stops and turns around."],
            "nothing around it unless it is given"
        );
        assert_eq!(into_japanese["seed"], 7);
        assert_eq!(
            into_japanese["chat_template_kwargs"]["enable_thinking"],
            false
        );
        let schema = &into_japanese["response_format"]["json_schema"]["schema"];
        assert_eq!(schema["required"], json!(["text"]), "the translation alone");
        assert!(
            into_japanese.get("model").is_none(),
            "no model unless one is set"
        );

        let into_english = body(Some("local"), &ask("少年が立ち止まって振り返る。", To::En));
        assert_eq!(into_english["messages"][0]["content"], TO_ENGLISH);
        assert_eq!(into_english["model"], "local");
    }

    #[test]
    fn the_prompt_around_the_passage_and_what_it_replaces_come_before_it() {
        let asked = Ask {
            context: "A boy stands at a gate.\n\nTimeline:\n- [0s-5s] The boy stops.",
            replaces: "The boy stops.",
            ..ask("少年が立ち止まる。", To::En)
        };
        assert_eq!(
            texts(&body(None, &asked)),
            [
                "The prompt the passage belongs to:\nA boy stands at a gate.\n\nTimeline:\n- [0s-5s] The boy stops.",
                "The English passage it takes the place of:\nThe boy stops.",
                "The passage:\n少年が立ち止まる。",
            ]
        );
        // into Japanese nothing is replaced
        let read = Ask {
            to: To::Ja,
            text: "The boy stops.",
            ..asked
        };
        assert_eq!(
            texts(&body(None, &read)),
            [
                "The prompt the passage belongs to:\nA boy stands at a gate.\n\nTimeline:\n- [0s-5s] The boy stops.",
                "The passage:\nThe boy stops.",
            ]
        );
    }

    #[test]
    fn what_the_last_answer_did_not_keep_is_named_when_asking_again() {
        let lost = vec!["<Picture 1>".to_owned(), "また明日！".to_owned()];
        let again = Ask {
            lost: &lost,
            ..ask("He says \"また明日！\" to the girl of <Picture 1>.", To::Ja)
        };
        assert_eq!(
            texts(&body(None, &again))[1],
            "Your last answer did not keep these parts as they are: 「<Picture 1>」「また明日！」. \
             Copy them into the translation unchanged."
        );
    }

    #[test]
    fn the_translation_is_read_from_the_reply() {
        assert_eq!(
            read(&reply("{\"text\": \" 少年が立ち止まります。 \"}"), To::Ja),
            Ok("少年が立ち止まります。".to_owned())
        );
        assert_eq!(
            read(
                &reply("Here it is: {\"text\": \"He says 「また明日！」 loudly.\\nHe waves.\"}"),
                To::En
            ),
            Ok("He says \"また明日！\" loudly.\nHe waves.".to_owned()),
            "English quotes in English, and the lines kept"
        );
        assert_eq!(
            read(&reply("{\"text\": \"「また明日！」と言います。\"}"), To::Ja),
            Ok("「また明日！」と言います。".to_owned()),
            "Japanese keeps its own brackets"
        );
    }

    #[test]
    fn a_longer_passage_is_given_more_room_to_be_answered_in() {
        let room = |text: &str| body(None, &ask(text, To::Ja))["max_tokens"].clone();
        assert_eq!(
            room("He waves."),
            1024,
            "never less than a short answer needs"
        );
        assert_eq!(
            room(&"門".repeat(LONGEST)),
            2 * 2000,
            "two tokens for every letter of the longest passage"
        );
        assert_eq!(room(&"a".repeat(600)), 1200);
    }

    #[test]
    fn a_prompt_too_long_to_be_read_along_is_left_out() {
        assert_eq!(around("A boy stands at a gate."), "A boy stands at a gate.");
        assert_eq!(around(&"門".repeat(WIDEST)).chars().count(), WIDEST);
        assert_eq!(around(&"門".repeat(WIDEST + 1)), "", "not cut: left out");
    }

    #[test]
    fn a_reply_without_a_translation_is_refused() {
        for content in ["", "no JSON", "{\"text\": \"  \"}", "{\"other\": 1}"] {
            let refused = read(&reply(content), To::Ja).expect_err(content);
            assert!(refused.contains("the LLM"), "{content}: {refused}");
        }
    }

    #[test]
    fn spoken_words_and_picture_tags_are_what_a_translation_keeps() {
        assert_eq!(
            fixed("The girl of <Picture 1> says \"また明日！\" in the office of <Picture 12>."),
            ["<Picture 1>", "<Picture 12>", "また明日！"]
        );
        assert_eq!(
            fixed("彼女は「お疲れ様です」と言い、『はい』と“yes”を続ける。"),
            ["お疲れ様です", "はい", "yes"]
        );
        assert_eq!(
            fixed("<Picture 1> and <Picture 1> again, \"hi\" and \"hi\""),
            ["<Picture 1>", "hi"],
            "each once"
        );
        assert!(
            fixed("A <Picture> without a number, an open 「bracket and an empty \"\".").is_empty(),
            "nothing that is not whole"
        );
        assert!(fixed("").is_empty());
    }

    #[test]
    fn what_a_translation_did_not_keep_is_found() {
        let source = "The girl of <Picture 1> says \"また明日！\" and waves.";
        assert!(
            lost(
                source,
                "<Picture 1> の女の子が「また明日！」と言って手を振ります。"
            )
            .is_empty(),
            "kept, in the brackets of the other language"
        );
        assert_eq!(
            lost(
                source,
                "女の子が「See you tomorrow!」と言って手を振ります。"
            ),
            ["<Picture 1>", "また明日！"]
        );
        assert!(lost("He waves.", "手を振ります。").is_empty());
    }

    #[test]
    fn tags_of_either_form_are_kept() {
        assert_eq!(
            fixed("The cat of <image1> wears the hat of <image12>, as in <Picture 2>."),
            ["<image1>", "<image12>", "<Picture 2>"]
        );
        assert_eq!(
            lost(
                "Change the cat of <image1> and keep <image2>.",
                "<image1> の猫を変えて、<Picture 2> は残します。"
            ),
            ["<image2>"],
            "a tag in the other form is another tag"
        );
    }

    #[test]
    fn the_llm_is_shown_a_tag_in_the_form_the_passage_uses() {
        for to in [To::Ja, To::En] {
            let system = |asked: &Ask| {
                let body = body(None, asked);
                body["messages"][0]["content"]
                    .as_str()
                    .expect("text")
                    .to_owned()
            };
            let told = match to {
                To::Ja => TO_JAPANESE,
                To::En => TO_ENGLISH,
            };
            assert_eq!(
                system(&ask("The girl of <Picture 1> waves.", to)),
                told,
                "as it always was"
            );
            assert_eq!(system(&ask("The girl waves.", to)), told, "no tag at all");
            let other = system(&ask("The cat of <image2> sleeps.", to));
            assert!(
                other.contains("A tag such as <image1> names a picture."),
                "{other}"
            );
            assert!(!other.contains("<Picture"), "{other}");
            // the prompt around the passage tells the form as well
            let around = Ask {
                context: "Change the cat of <image1>. Keep the room.",
                ..ask("部屋はそのまま。", to)
            };
            assert!(system(&around).contains("<image1>"));
        }
    }
}
