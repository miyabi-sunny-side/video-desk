//! Asking the LLM to carry what the user wrote over into a prompt for an image model.
//!
//! As for a video ([`crate::rewrite`]), the LLM does not write the prompt. It answers with the
//! parts of the request, each with the user's own words it carries, and [`Written::prompt`] puts
//! them together: a still has no timeline and no sounds, so its prompt is one paragraph. The
//! words the LLM copied nowhere are found the same way.
//!
//! A change to a picture is told with how what it changes or adds looks: without that the
//! image models miscount what is added and drop what was to stay. A picture made from words
//! alone is told in the user's words only: what the LLM added there outweighed them, and a
//! style or a number the user asked for was lost.
use crate::{
    rewrite::{self, Role, Sight},
    shot::Shape,
    tags::Tags,
};
use serde::Serialize;
use serde_json::{Value, json, value::RawValue};

/// What the LLM is told about its job when pictures come with the request.
pub const CHANGE: &str = include_str!("depict_change.txt");
/// What it is told when a still is made from words alone.
pub const NEW: &str = include_str!("depict_new.txt");

/// What the user asked for, as the LLM is told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask<'a> {
    pub instruction: &'a str,
    /// The shape of a still made without a picture to change; with one, the still has its shape.
    pub shape: Option<Shape>,
    /// The pictures, in the order the prompt counts them: [`Role::Base`] is the first,
    /// and a [`Role::Reference`] carries the number of its own tag.
    pub sights: &'a [Sight],
    pub seed: u64,
    /// The parts of the instruction the last answer left out ([`Written::left_out`]).
    pub missed: &'a [String],
    /// The form of the tags the image model reads its pictures under.
    pub tags: Tags,
}

/// What the LLM is told about its job: how a still with `pictures` pictures is asked for,
/// the tags in the form the image model reads.
fn system(pictures: usize, tags: Tags) -> String {
    if pictures == 0 {
        return NEW.to_owned();
    }
    // the text names the pictures in the one form, and any picture as number N
    let any = |tags: Tags| tags.tag(0).replace('0', "N");
    tags.rewritten(&CHANGE.replace(&any(Tags::Picture), &any(tags)))
}

/// The body for `POST /chat/completions`.
///
/// It is its own type, and not a [`Value`], for the schema in it: the LLM writes the keys
/// of its answer in the order the schema names them, and a `Value` would name them in the
/// order of the alphabet.
#[derive(Debug, Serialize)]
pub struct Body {
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    messages: Value,
    max_tokens: u32,
    temperature: f64,
    seed: u64,
    chat_template_kwargs: Value,
    response_format: Format,
}

#[derive(Debug, Serialize)]
struct Format {
    #[serde(rename = "type")]
    kind: &'static str,
    json_schema: Named,
}

#[derive(Debug, Serialize)]
struct Named {
    name: &'static str,
    strict: bool,
    schema: Box<RawValue>,
}

/// The body for `POST /chat/completions`.
#[must_use]
pub fn body(model: Option<&str>, ask: &Ask) -> Body {
    let mut content = Vec::new();
    if let Some(shape) = ask.shape {
        content.push(json!({"type": "text", "text": format!("Frame: {}.", shape.words())}));
    }
    for sight in ask.sights {
        content.push(json!({"type": "text", "text": sight.role.announce_in(ask.tags)}));
        content.push(json!({"type": "image_url", "image_url": {"url": sight.data_url}}));
    }
    content.push(json!({
        "type": "text",
        "text": format!("The request:\n{}", ask.instruction),
    }));
    if !ask.missed.is_empty() {
        content.push(json!({
            "type": "text",
            "text": format!(
                "Your last answer left these pieces of the request out of the \"words\" of every \
                 part: {}. Hand them out too.",
                rewrite::quoted(ask.missed)
            ),
        }));
    }
    let pictures = ask.sights.len();
    Body {
        model: model.map(str::to_owned),
        messages: json!([
            {"role": "system", "content": system(pictures, ask.tags)},
            {"role": "user", "content": content},
        ]),
        max_tokens: 2048,
        // low: the user's words are carried over, not retold
        temperature: 0.3,
        seed: ask.seed,
        // llama.cpp hands this to the chat template: answer without thinking first
        chat_template_kwargs: json!({"enable_thinking": false}),
        response_format: Format {
            kind: "json_schema",
            json_schema: Named {
                name: "still_prompt",
                strict: true,
                schema: schema(pictures, ask.tags),
            },
        },
    }
}

/// A JSON schema for an object with these properties, in this order, all of them required.
/// `properties` are a name and the schema of its value, as JSON.
fn object(properties: &[(&str, String)]) -> String {
    let name = |name: &str| Value::from(name).to_string();
    let named: Vec<String> = properties
        .iter()
        .map(|(key, schema)| format!("{}:{schema}", name(key)))
        .collect();
    let required: Vec<String> = properties.iter().map(|(key, _)| name(key)).collect();
    format!(
        r#"{{"type":"object","properties":{{{}}},"required":[{}],"additionalProperties":false}}"#,
        named.join(","),
        required.join(",")
    )
}

/// What the LLM answers with, in the order it has to think in: for a still that changes or
/// takes from `pictures` pictures, what each shows, the parts and what stays; for one from
/// words alone, the parts and the style. A part goes from the user's own words to their
/// translation and back.
fn schema(pictures: usize, tags: Tags) -> Box<RawValue> {
    const TEXT: &str = r#"{"type":"string"}"#;
    let text = |key| (key, TEXT.to_owned());
    // how a part looks is asked for only where a picture is changed
    let part = if pictures > 0 {
        object(&[text("words"), text("says"), text("looks"), text("back")])
    } else {
        object(&[text("words"), text("says"), text("back")])
    };
    let parts = format!(r#"{{"type":"array","minItems":1,"items":{part}}}"#);
    let tags: Vec<String> = (1..=pictures).map(|n| tags.tag(n)).collect();
    let shown: Vec<(&str, String)> = tags.iter().map(|tag| text(tag.as_str())).collect();
    let schema = if pictures > 0 {
        object(&[
            ("pictures", object(&shown)),
            ("parts", parts),
            text("keeps"),
        ])
    } else {
        object(&[("parts", parts), text("style")])
    };
    RawValue::from_string(schema).expect("the schema is JSON")
}

/// One thing the user asks of the picture, carried over from their words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// The part itself, translated: a change to make, or what the picture shows.
    pub says: String,
    /// How what it changes or adds looks. Empty for a part of a picture made from words alone.
    pub looks: String,
    /// The part said back in the user's language.
    pub back: String,
}

/// What the LLM wrote: the parts of a prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// What the user asks for, in their order. Never empty.
    pub parts: Vec<Part>,
    /// What stays as the pictures show it.
    pub keeps: String,
    /// The medium and style of a still made from words alone.
    pub style: String,
    /// What each picture shows, in their order: "the cat", "the red hat".
    pub shows: Vec<String>,
    /// The user's words as the LLM copied them, part by part.
    pub quoted: Vec<String>,
}

impl Written {
    /// The prompt: every part in the user's order, each with how it looks, then what stays
    /// and the style. One paragraph, as the image models are written to.
    #[must_use]
    pub fn prompt(&self) -> String {
        // a style the LLM names once more, after a part that carries the user's own
        let said = |text: &str| text.trim_end_matches(['.', ' ']).to_lowercase();
        let style = said(&self.style);
        let again = self
            .parts
            .iter()
            .any(|part| said(&part.says).ends_with(&style));
        let style = if again { "" } else { self.style.as_str() };
        let mut sentences = Vec::new();
        // a part cut off before its sentence ends leads into the next one: what it looks
        // like is told after the sentence they make together
        let (mut lead, mut held) = (String::new(), Vec::new());
        for part in &self.parts {
            let says = format!("{lead}{}", part.says);
            if part.says.ends_with(',') {
                lead = says + " ";
                held.push(part.looks.as_str());
                continue;
            }
            lead.clear();
            sentences.push(says);
            sentences.extend(held.drain(..).map(str::to_owned));
            sentences.push(part.looks.clone());
        }
        sentences.push(lead.trim_end_matches([',', ' ']).to_owned());
        sentences.extend(held.into_iter().map(str::to_owned));
        sentences.extend([self.keeps.clone(), style.to_owned()]);
        sentences
            .iter()
            .filter(|text| !text.is_empty())
            .map(|text| closed(text))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The parts of `request` this answer carries nowhere.
    #[must_use]
    pub fn left_out(&self, request: &str) -> Vec<String> {
        rewrite::left_out(request, &self.quoted)
    }

    /// Every part said back in the user's language, one sentence after the other.
    #[must_use]
    pub fn said(&self) -> String {
        rewrite::said(self.parts.iter().map(|part| part.back.as_str()))
    }

    /// What the user reads to check the answer against their `request`
    /// ([`rewrite::Written::gist`]).
    #[must_use]
    pub fn gist(&self, request: &str) -> String {
        rewrite::gist(&self.said(), &self.left_out(request))
    }
}

/// `text` as a sentence of the paragraph: closed with a full stop unless it ends in a mark
/// that closes a sentence, or in a quote that holds one.
fn closed(text: &str) -> String {
    const ENDS: [char; 6] = ['.', '!', '?', '。', '！', '？'];
    let bare = text.trim_end_matches(['"', '\'', ')', '”', '’']);
    if bare.ends_with(ENDS) {
        text.to_owned()
    } else {
        format!("{text}.")
    }
}

/// Reads a reply to a request that named the pictures by `tags`. A reply without a part is
/// refused: it would make a picture of nothing the user asked for.
pub fn read(reply: &Value, tags: Tags) -> Result<Written, String> {
    let (data, text) = rewrite::answer(reply)?;
    let told: Vec<(String, Part)> = data["parts"]
        .as_array()
        .map(|parts| parts.iter().filter_map(part).collect())
        .unwrap_or_default();
    if told.is_empty() {
        return Err(rewrite::brief("no parts in", &text));
    }
    let quoted = told
        .iter()
        .map(|(words, _)| words.trim())
        .filter(|words| !words.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(Written {
        parts: told.into_iter().map(|(_, part)| part).collect(),
        keeps: rewrite::english(data["keeps"].as_str()),
        style: rewrite::english(data["style"].as_str()),
        shows: rewrite::shows(&data["pictures"], tags),
        quoted,
    })
}

/// A part of the reply with the user's words it carries, unless it says nothing.
fn part(entry: &Value) -> Option<(String, Part)> {
    let says = rewrite::english(entry["says"].as_str());
    (!says.is_empty()).then(|| {
        let part = Part {
            says,
            looks: rewrite::english(entry["looks"].as_str()),
            back: rewrite::one_line(entry["back"].as_str()),
        };
        (entry["words"].as_str().unwrap_or("").to_owned(), part)
    })
}

/// Makes sure the prompt names every picture by a tag of the form the image model reads
/// (`tags`): one that is never named so is not looked at by the model. A tag of the other
/// form is rewritten. A missing tag is introduced in a sentence at the start, by what the
/// LLM said its picture shows (`shows`, in the pictures' order).
#[must_use]
pub fn with_tags(prompt: &str, pictures: usize, shows: &[String], tags: Tags) -> String {
    let prompt = tags.rewritten(prompt);
    let named = (1..=pictures)
        .map(|n| tags.tag(n))
        .enumerate()
        .filter(|(_, tag)| !prompt.contains(tag.as_str()))
        .map(
            |(n, tag)| match shows.get(n).filter(|name| !name.is_empty()) {
                Some(name) => format!("{tag} shows {name}."),
                None => format!("{tag} is a picture to go by."),
            },
        );
    named.chain([prompt.clone()]).collect::<Vec<_>>().join(" ")
}

/// The roles of a still's pictures, in the order its prompt counts them: with a picture to
/// change that is the first and the reference pictures follow; without one the reference
/// pictures are counted from 1.
#[must_use]
pub fn roles(base: bool, refs: usize) -> Vec<Role> {
    let first = usize::from(base);
    let refs = (1..=refs).map(|n| Role::Reference(n + first));
    base.then_some(Role::Base).into_iter().chain(refs).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sight(role: Role, data: &str) -> Sight {
        Sight {
            role,
            data_url: data.into(),
        }
    }

    fn ask(shape: Option<Shape>, sights: &[Sight]) -> Ask<'_> {
        Ask {
            instruction: "猫の毛を白くする",
            shape,
            sights,
            seed: 11,
            missed: &[],
            tags: Tags::Picture,
        }
    }

    fn reply(content: &Value) -> Value {
        json!({"choices": [{"message": {"content": content.to_string()}, "finish_reason": "stop"}]})
    }

    fn part(says: &str, looks: &str, back: &str) -> Part {
        Part {
            says: says.into(),
            looks: looks.into(),
            back: back.into(),
        }
    }

    /// The body as it is sent, to be looked into, and the schema in it as it is written.
    fn sent(model: Option<&str>, ask: &Ask) -> (Value, String) {
        let body = body(model, ask);
        let schema = body.response_format.json_schema.schema.get().to_owned();
        (serde_json::to_value(&body).expect("a body is JSON"), schema)
    }

    fn texts(body: &Value) -> Vec<&str> {
        let content = body["messages"][1]["content"].as_array().expect("parts");
        content.iter().filter_map(|p| p["text"].as_str()).collect()
    }

    #[test]
    fn a_still_from_words_alone_is_asked_for_with_its_shape_and_no_length() {
        let (body, _) = sent(None, &ask(Some(Shape::Tall), &[]));
        assert_eq!(body["messages"][0]["content"], NEW);
        assert_eq!(
            texts(&body),
            ["Frame: 9:16, portrait.", "The request:\n猫の毛を白くする"],
            "nothing about seconds: a still has no length"
        );
        let schema = &body["response_format"]["json_schema"];
        assert_eq!(schema["name"], "still_prompt");
        assert_eq!(schema["schema"]["required"], json!(["parts", "style"]));
        let parts = &schema["schema"]["properties"]["parts"];
        assert_eq!(parts["minItems"], 1, "a picture of nothing is refused");
        assert_eq!(
            parts["items"]["required"],
            json!(["words", "says", "back"]),
            "the user's own words, their translation, and nothing the LLM adds"
        );
        assert_eq!(body["seed"], 11);
        assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
        assert!(body.get("model").is_none(), "no model unless one is set");
    }

    #[test]
    fn the_picture_to_change_and_the_reference_pictures_are_announced_by_their_tags() {
        let sights = [
            sight(Role::Base, "data:a"),
            sight(Role::Reference(2), "data:b"),
            sight(Role::Reference(3), "data:c"),
        ];
        let (body, _) = sent(Some("gemma"), &ask(None, &sights));
        assert_eq!(body["model"], "gemma");
        assert_eq!(body["messages"][0]["content"], CHANGE);
        assert_eq!(
            texts(&body),
            [
                "The picture to change, <Picture 1>:",
                "Reference image <Picture 2>:",
                "Reference image <Picture 3>:",
                "The request:\n猫の毛を白くする"
            ],
            "no frame: the still has the shape of the picture it changes"
        );
        let content = body["messages"][1]["content"].as_array().expect("parts");
        assert_eq!(content[1]["image_url"]["url"], "data:a", "after its line");
        assert_eq!(content[5]["image_url"]["url"], "data:c");
        let schema = &body["response_format"]["json_schema"]["schema"];
        assert_eq!(schema["required"], json!(["pictures", "parts", "keeps"]));
        assert_eq!(
            schema["properties"]["parts"]["items"]["required"],
            json!(["words", "says", "looks", "back"]),
            "how a change looks is told with it"
        );
        assert_eq!(
            schema["properties"]["pictures"]["required"],
            json!(["<Picture 1>", "<Picture 2>", "<Picture 3>"]),
            "each picture is named under its own tag"
        );
    }

    #[test]
    fn the_answer_is_asked_for_in_the_order_the_llm_has_to_think_in() {
        // the LLM writes its keys in the order the schema names them: the user's own words
        // before their translation, the translation before it is said back
        let ordered = |schema: &str, keys: &[&str]| {
            let at = |key: &str| {
                let named = format!("\"{key}\":");
                schema
                    .find(&named)
                    .unwrap_or_else(|| panic!("{key} is named in {schema}"))
            };
            assert!(
                keys.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
                "{keys:?} are named in this order in {schema}"
            );
        };
        let sights = [
            sight(Role::Base, "data:a"),
            sight(Role::Reference(2), "data:b"),
        ];
        let (_, changing) = sent(None, &ask(None, &sights));
        ordered(
            &changing,
            &[
                "pictures",
                "<Picture 1>",
                "<Picture 2>",
                "parts",
                "words",
                "says",
                "looks",
                "back",
                "keeps",
            ],
        );
        let (_, new) = sent(None, &ask(Some(Shape::Wide), &[]));
        ordered(&new, &["parts", "words", "says", "back", "style"]);
    }

    #[test]
    fn pictures_are_counted_from_the_one_to_change_or_from_the_first_reference() {
        assert_eq!(
            roles(true, 2),
            [Role::Base, Role::Reference(2), Role::Reference(3)]
        );
        assert_eq!(roles(false, 2), [Role::Reference(1), Role::Reference(2)]);
        assert_eq!(roles(true, 0), [Role::Base]);
        assert!(roles(false, 0).is_empty());
    }

    #[test]
    fn pieces_the_last_answer_left_out_are_named_when_asking_again() {
        let missed = ["首に".to_owned(), "赤いリボン".to_owned()];
        let again = Ask {
            missed: &missed,
            ..ask(Some(Shape::Wide), &[])
        };
        let (body, _) = sent(None, &again);
        assert_eq!(
            texts(&body)[2],
            "Your last answer left these pieces of the request out of the \"words\" of every \
             part: 「首に」「赤いリボン」. Hand them out too."
        );
    }

    #[test]
    fn the_parts_are_read_from_the_reply() {
        let written = read(
            &reply(&json!({
            "pictures": {"<Picture 1>": "the cat in <Picture 1>", "<Picture 2>": " the red hat "},
            "parts": [
                {"words": "猫の毛を白くして、", "says": " Change the fur of the cat\nto white. ",
                 "looks": "Its coat is clean white.", "back": " 猫の毛を白くします。 "},
                {"words": "", "says": " ", "looks": "Nothing.", "back": ""},
                {"words": "「ねこ」と書く", "says": "Write 「ねこ」 on the wall", "looks": "", "back": "壁に「ねこ」と書きます"},
            ],
            "keeps": " Everything else stays\nas in <Picture 1>. ",
            })),
            Tags::Picture,
        )
        .expect("readable");
        assert_eq!(
            written.parts,
            [
                part(
                    "Change the fur of the cat to white.",
                    "Its coat is clean white.",
                    "猫の毛を白くします。"
                ),
                part("Write \"ねこ\" on the wall", "", "壁に「ねこ」と書きます"),
            ],
            "on one line each, in English quotes; a part that says nothing is left out"
        );
        assert_eq!(written.keeps, "Everything else stays as in <Picture 1>.");
        assert_eq!(written.style, "", "none for a picture that is changed");
        assert_eq!(written.shows, ["the cat", "the red hat"]);
        assert_eq!(written.quoted, ["猫の毛を白くして、", "「ねこ」と書く"]);
    }

    #[test]
    fn a_reply_without_a_part_is_refused() {
        for content in [
            json!({}),
            json!({"parts": []}),
            json!({"parts": [{"words": "猫", "says": "", "looks": "White."}]}),
            json!({"prompt": "A white cat."}),
        ] {
            assert!(
                read(&reply(&content), Tags::Picture).is_err(),
                "accepted {content}"
            );
        }
        let cut = json!({"choices": [{"message": {"content": "{\"parts\": [{\"wor"}, "finish_reason": "length"}]});
        assert!(
            read(&cut, Tags::Picture).is_err(),
            "an answer that was cut off"
        );
    }

    #[test]
    fn a_change_is_put_together_from_its_parts_and_ends_with_what_stays() {
        let written = Written {
            parts: vec![
                part(
                    "Change the fur of the cat in <Picture 1> to white.",
                    "Its whole coat is clean white",
                    "",
                ),
                part("Tie a red ribbon around the cat's neck", "", ""),
                part("Keep the window as it is.", "", ""),
            ],
            keeps: "Everything else stays exactly as in <Picture 1>: the sofa and the framing."
                .into(),
            style: String::new(),
            shows: Vec::new(),
            quoted: Vec::new(),
        };
        assert_eq!(
            written.prompt(),
            "Change the fur of the cat in <Picture 1> to white. Its whole coat is clean white. \
             Tie a red ribbon around the cat's neck. Keep the window as it is. \
             Everything else stays exactly as in <Picture 1>: the sofa and the framing.",
            "one paragraph, every part in the user's order, no timeline and no line about sound"
        );
    }

    #[test]
    fn a_part_that_ends_in_a_comma_leads_into_the_next() {
        let written = |parts: Vec<Part>| Written {
            parts,
            keeps: String::new(),
            style: "A photograph.".into(),
            shows: Vec::new(),
            quoted: Vec::new(),
        };
        assert_eq!(
            written(vec![
                part("On a wooden desk,", "The desk is smooth.", ""),
                part("there are three red apples.", "They shine.", ""),
            ])
            .prompt(),
            "On a wooden desk, there are three red apples. The desk is smooth. They shine. \
             A photograph.",
            "one sentence, and what each part looks like after it"
        );
        assert_eq!(
            written(vec![part("On a wooden desk,", "The desk is smooth.", "")]).prompt(),
            "On a wooden desk. The desk is smooth. A photograph.",
            "nothing follows: the sentence ends there"
        );
    }

    #[test]
    fn a_style_the_user_named_is_not_said_twice() {
        let mut written = Written {
            parts: vec![
                part("Three red apples lie on a wooden desk.", "", ""),
                part(
                    "The picture is a photograph taken from directly above.",
                    "",
                    "",
                ),
            ],
            keeps: String::new(),
            style: "A photograph taken from directly above.".into(),
            shows: Vec::new(),
            quoted: Vec::new(),
        };
        assert_eq!(
            written.prompt(),
            "Three red apples lie on a wooden desk. \
             The picture is a photograph taken from directly above.",
            "the part carries it already"
        );
        written.style = "A natural photograph in soft daylight.".into();
        assert!(
            written
                .prompt()
                .ends_with("above. A natural photograph in soft daylight.")
        );
        // a part that only speaks of such a thing does not carry the style
        written.parts = vec![part("A man holds a photograph of a cat.", "", "")];
        written.style = "A photograph.".into();
        assert_eq!(
            written.prompt(),
            "A man holds a photograph of a cat. A photograph."
        );
    }

    #[test]
    fn every_part_is_a_sentence_of_its_own_in_the_paragraph() {
        for (text, sentence) in [
            ("Tie a red ribbon", "Tie a red ribbon."),
            ("Keep the room.", "Keep the room."),
            ("The sign reads \"ねこ\"", "The sign reads \"ねこ\"."),
            ("The cat says \"にゃあ！\"", "The cat says \"にゃあ！\""),
            ("Is it raining?", "Is it raining?"),
            ("猫を白くする", "猫を白くする."),
        ] {
            assert_eq!(closed(text), sentence);
        }
    }

    #[test]
    fn a_new_picture_is_described_part_by_part_and_its_style_comes_last() {
        let written = Written {
            parts: vec![
                part("A grey cat sleeps curled up on a windowsill.", "", ""),
                part("It is raining outside.", "", ""),
            ],
            keeps: String::new(),
            style: "A natural photograph in soft daylight.".into(),
            shows: Vec::new(),
            quoted: Vec::new(),
        };
        assert_eq!(
            written.prompt(),
            "A grey cat sleeps curled up on a windowsill. It is raining outside. \
             A natural photograph in soft daylight."
        );
    }

    #[test]
    fn pictures_the_prompt_forgot_are_named_at_its_start() {
        let shows = [
            "the cat".to_owned(),
            "the red hat".to_owned(),
            String::new(),
        ];
        let named = "Give the cat in <Picture 1> the hat from <Picture 2>.";
        let with_tags = |prompt: &str, pictures: usize, shows: &[String]| {
            with_tags(prompt, pictures, shows, Tags::Picture)
        };
        assert_eq!(with_tags(named, 2, &shows), named, "already named");
        assert_eq!(with_tags("A cat.", 0, &[]), "A cat.");
        assert_eq!(
            with_tags("Make the cat white.", 3, &shows),
            "<Picture 1> shows the cat. <Picture 2> shows the red hat. \
             <Picture 3> is a picture to go by. Make the cat white.",
            "one paragraph still"
        );
        assert_eq!(
            with_tags(named, 3, &shows[..2]),
            format!("<Picture 3> is a picture to go by. {named}"),
            "a picture the LLM did not describe"
        );
    }

    #[test]
    fn the_parts_are_said_back_and_what_was_left_out_is_told() {
        let written = Written {
            parts: vec![
                part("Change the fur to white.", "", "猫の毛を白くします"),
                part("Tie a ribbon.", "", "リボンを結びます。"),
            ],
            keeps: String::new(),
            style: String::new(),
            shows: Vec::new(),
            quoted: vec!["猫の毛を白くして".into()],
        };
        let request = "猫の毛を白くして、首に赤いリボンを結ぶ";
        assert_eq!(written.left_out(request), ["首に赤いリボンを結ぶ"]);
        assert_eq!(written.said(), "猫の毛を白くします。リボンを結びます。");
        assert_eq!(
            written.gist(request),
            "猫の毛を白くします。リボンを結びます。\n（prompt に入らなかった部分: 「首に赤いリボンを結ぶ」）"
        );
    }

    #[test]
    fn a_model_of_another_form_of_tags_is_asked_for_in_its_own_tags() {
        let sights = [
            sight(Role::Base, "data:a"),
            sight(Role::Reference(2), "data:b"),
        ];
        let asked = Ask {
            tags: Tags::Image,
            ..ask(None, &sights)
        };
        let (body, schema) = sent(None, &asked);
        assert_eq!(
            texts(&body),
            [
                "The picture to change, <image1>:",
                "Reference image <image2>:",
                "The request:\n猫の毛を白くする"
            ]
        );
        let schema: Value = serde_json::from_str(&schema).expect("JSON");
        assert_eq!(
            schema["properties"]["pictures"]["required"],
            json!(["<image1>", "<image2>"]),
            "each picture is named under the tag the model reads"
        );
        // what the LLM is told about its job names the pictures in the same form
        let system = body["messages"][0]["content"].as_str().expect("text");
        assert!(
            !system.contains("<Picture"),
            "a tag of the other form in {system}"
        );
        for said in [
            "\"The picture to change, <image1>\"",
            "\"Reference image <imageN>\"",
            "written exactly as given: <image1>, <image2>, ...",
            "\"Change the fur of the cat in <image1> to white.\"",
        ] {
            assert!(system.contains(said), "{said} is not in {system}");
        }
        // the other form is told as it always was
        let (plain, _) = sent(None, &ask(None, &sights));
        assert_eq!(plain["messages"][0]["content"], CHANGE);
        // words alone name no picture
        let (new, _) = sent(
            None,
            &Ask {
                tags: Tags::Image,
                ..ask(Some(Shape::Wide), &[])
            },
        );
        assert_eq!(new["messages"][0]["content"], NEW);
    }

    #[test]
    fn a_reply_is_read_under_the_tags_it_was_asked_for_in() {
        let written = read(
            &reply(&json!({
                "pictures": {"<image1>": "the cat in <image1>", "<image2>": "the red hat"},
                "parts": [{"words": "猫", "says": "Change the cat of <image1>.", "looks": "", "back": ""}],
                "keeps": "Everything else stays as in <image1>.",
            })),
            Tags::Image,
        )
        .expect("readable");
        assert_eq!(written.shows, ["the cat", "the red hat"]);
        assert_eq!(
            written.prompt(),
            "Change the cat of <image1>. Everything else stays as in <image1>."
        );
        // an LLM that repeats a tag in the other form after the name of a picture
        let mixed = read(
            &reply(&json!({
                "pictures": {"<image1>": "the cat in <Picture 1>", "<image2>": "the red hat shown in <Picture 2>"},
                "parts": [{"words": "猫", "says": "Change the cat.", "looks": "", "back": ""}],
                "keeps": "",
            })),
            Tags::Image,
        )
        .expect("readable");
        assert_eq!(mixed.shows, ["the cat", "the red hat"]);
    }

    #[test]
    fn pictures_are_named_in_the_form_the_model_reads_whatever_the_prompt_came_in() {
        let shows = ["the cat".to_owned(), "the red hat".to_owned()];
        assert_eq!(
            with_tags("Make the cat white.", 2, &shows, Tags::Image),
            "<image1> shows the cat. <image2> shows the red hat. Make the cat white.",
            "a picture the prompt forgot"
        );
        assert_eq!(
            with_tags(
                "Give the cat in <Picture 1> the hat.",
                2,
                &shows,
                Tags::Image
            ),
            "<image2> shows the red hat. Give the cat in <image1> the hat.",
            "a tag of the other form names its picture: it is rewritten, and not named again"
        );
        assert_eq!(
            with_tags(
                "Give the cat in <image1> the hat of <image2>.",
                2,
                &shows,
                Tags::Picture
            ),
            "Give the cat in <Picture 1> the hat of <Picture 2>."
        );
    }
}
