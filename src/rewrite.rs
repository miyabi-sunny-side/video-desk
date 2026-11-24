//! Asking the LLM to turn what the user wrote into a prompt for the video model.
use crate::shot::Shape;
use serde_json::{Value, json};

/// What the LLM is told about its job.
pub const SYSTEM: &str = include_str!("rewrite_system.txt");

/// How many replies are read before giving up.
pub const TRIES: u64 = 3;

/// A picture the LLM looks at, as a `data:` URL, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sight {
    pub role: Role,
    pub data_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    First,
    Last,
    /// The number the prompt calls the picture by, from 1.
    Reference(usize),
}

/// The tag a prompt uses for reference picture `n` (from 1).
#[must_use]
pub fn tag(n: usize) -> String {
    format!("<Picture {n}>")
}

impl Role {
    fn announce(self) -> String {
        match self {
            Self::First => "First frame:".into(),
            Self::Last => "Last frame:".into(),
            Self::Reference(n) => format!("Reference image {}:", tag(n)),
        }
    }
}

/// What the user asked for, as the LLM is told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask<'a> {
    pub instruction: &'a str,
    pub seconds: u32,
    pub shape: Shape,
    pub sights: &'a [Sight],
    pub seed: u64,
}

/// The body for `POST /chat/completions`.
#[must_use]
pub fn body(model: Option<&str>, ask: &Ask) -> Value {
    let mut content = vec![json!({
        "type": "text",
        "text": format!(
            "Length of the video: {} seconds. Frame: {}.",
            ask.seconds,
            ask.shape.words()
        ),
    })];
    for sight in ask.sights {
        content.push(json!({"type": "text", "text": sight.role.announce()}));
        content.push(json!({"type": "image_url", "image_url": {"url": sight.data_url}}));
    }
    content.push(json!({
        "type": "text",
        "text": format!("The request:\n{}", ask.instruction),
    }));
    let mut body = json!({
        "messages": [
            {"role": "system", "content": SYSTEM},
            {"role": "user", "content": content},
        ],
        "max_tokens": 2048,
        "temperature": 0.7,
        "seed": ask.seed,
        // llama.cpp hands this to the chat template: answer without thinking first
        "chat_template_kwargs": {"enable_thinking": false},
        "response_format": {
            "type": "json_schema",
            "json_schema": {
                "name": "video_prompt",
                "strict": true,
                "schema": {
                    "type": "object",
                    "properties": {"prompt": {"type": "string"}, "gist": {"type": "string"}},
                    "required": ["prompt", "gist"],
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

/// What the LLM wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub prompt: String,
    /// What will happen in the video, in the user's language.
    pub gist: String,
}

/// Reads a reply. A reply without a prompt is refused: an empty prompt would make a video of nothing.
pub fn read(reply: &Value) -> Result<Written, String> {
    let choice = &reply["choices"][0];
    let text = choice["message"]["content"].as_str().unwrap_or("").trim();
    if text.is_empty() {
        return Err(format!(
            "the LLM returned no text (finish_reason: {})",
            choice["finish_reason"]
        ));
    }
    let start = text.find('{').ok_or_else(|| brief("no JSON in", text))?;
    let end = text.rfind('}').ok_or_else(|| brief("no JSON in", text))?;
    let data: Value = serde_json::from_str(text.get(start..=end).unwrap_or(""))
        .map_err(|e| brief(&format!("unreadable JSON ({e}) in"), text))?;
    let prompt = data["prompt"].as_str().unwrap_or("").trim();
    if prompt.is_empty() {
        return Err(brief("no prompt in", text));
    }
    Ok(Written {
        prompt: prompt.to_owned(),
        gist: data["gist"].as_str().unwrap_or("").trim().to_owned(),
    })
}

fn brief(what: &str, text: &str) -> String {
    let head: String = text.chars().take(200).collect();
    format!("{what} the LLM's reply: {head}")
}

/// Makes sure the prompt names every reference picture: one that is never named is ignored by
/// the video model. A missing tag is introduced in a sentence at the top.
#[must_use]
pub fn with_tags(prompt: &str, refs: usize) -> String {
    let missing: Vec<String> = (1..=refs)
        .map(tag)
        .filter(|tag| !prompt.contains(tag.as_str()))
        .collect();
    if missing.is_empty() {
        return prompt.to_owned();
    }
    let lines: Vec<String> = missing
        .iter()
        .map(|tag| format!("The look of the subject follows {tag}."))
        .collect();
    format!("{}\n\n{prompt}", lines.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(sights: &[Sight]) -> Ask<'_> {
        Ask {
            instruction: "猫が振り向く",
            seconds: 5,
            shape: Shape::Wide,
            sights,
            seed: 11,
        }
    }

    fn reply(content: &str) -> Value {
        json!({"choices": [{"message": {"content": content}, "finish_reason": "stop"}]})
    }

    #[test]
    fn the_request_states_the_length_and_the_frame_before_the_users_words() {
        let body = body(None, &ask(&[]));
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][0]["content"], SYSTEM);
        let content = body["messages"][1]["content"].as_array().expect("parts");
        assert_eq!(
            content[0]["text"],
            "Length of the video: 5 seconds. Frame: 16:9, landscape."
        );
        assert_eq!(content[1]["text"], "The request:\n猫が振り向く");
        assert_eq!(content.len(), 2, "no picture");
        assert_eq!(body["seed"], 11);
        assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
        assert_eq!(
            body["response_format"]["json_schema"]["schema"]["required"],
            json!(["prompt", "gist"])
        );
        assert!(body.get("model").is_none(), "no model unless one is set");
    }

    #[test]
    fn each_picture_is_announced_by_what_it_is() {
        let sights = [
            Sight {
                role: Role::First,
                data_url: "data:a".into(),
            },
            Sight {
                role: Role::Last,
                data_url: "data:b".into(),
            },
            Sight {
                role: Role::Reference(1),
                data_url: "data:c".into(),
            },
            Sight {
                role: Role::Reference(2),
                data_url: "data:d".into(),
            },
        ];
        let body = body(Some("gemma"), &ask(&sights));
        assert_eq!(body["model"], "gemma");
        let content = body["messages"][1]["content"].as_array().expect("parts");
        let texts: Vec<&str> = content.iter().filter_map(|p| p["text"].as_str()).collect();
        assert_eq!(
            texts[1..5],
            [
                "First frame:",
                "Last frame:",
                "Reference image <Picture 1>:",
                "Reference image <Picture 2>:"
            ]
        );
        assert_eq!(content[2]["image_url"]["url"], "data:a", "after its line");
        assert_eq!(content[8]["image_url"]["url"], "data:d");
        assert_eq!(content[9]["text"], "The request:\n猫が振り向く", "last");
    }

    #[test]
    fn the_prompt_and_the_gist_are_read_from_the_reply() {
        let written = read(&reply(
            r#"{"prompt": " A cat turns.\n\nTimeline:\n- [0s-5s] It turns. ", "gist": "猫が振り向きます。"}"#,
        ))
        .expect("readable");
        assert_eq!(
            written.prompt,
            "A cat turns.\n\nTimeline:\n- [0s-5s] It turns."
        );
        assert_eq!(written.gist, "猫が振り向きます。");
    }

    #[test]
    fn text_around_the_json_is_ignored_and_a_missing_gist_is_empty() {
        let written = read(&reply("```json\n{\"prompt\": \"A cat.\"}\n```")).expect("readable");
        assert_eq!(
            written,
            Written {
                prompt: "A cat.".into(),
                gist: String::new()
            }
        );
    }

    #[test]
    fn a_reply_without_a_prompt_is_refused() {
        for content in [
            "",
            "   ",
            "I cannot help",
            "{\"prompt\": \"\"}",
            "{\"gist\": \"x\"}",
            "{broken",
        ] {
            assert!(read(&reply(content)).is_err(), "accepted {content:?}");
        }
        let error =
            read(&json!({"choices": [{"message": {"content": null}, "finish_reason": "length"}]}))
                .expect_err("no text");
        assert!(error.contains("length"), "{error}");
    }

    #[test]
    fn reference_pictures_the_prompt_forgot_are_introduced_at_the_top() {
        assert_eq!(with_tags("A cat.", 0), "A cat.");
        let named = "The girl is the character shown in <Picture 1>.";
        assert_eq!(with_tags(named, 1), named, "already named");
        assert_eq!(
            with_tags(named, 2),
            format!("The look of the subject follows <Picture 2>.\n\n{named}")
        );
        assert!(
            with_tags("A cat.", 2).starts_with(
                "The look of the subject follows <Picture 1>. The look of the subject follows <Picture 2>.\n\n"
            ),
            "{}",
            with_tags("A cat.", 2)
        );
    }
}
