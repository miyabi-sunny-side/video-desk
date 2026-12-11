//! Asking the LLM to carry what the user wrote over into a prompt for the video model.
//!
//! The LLM does not write the prompt. It answers with the parts (the scene, the user's steps one
//! by one, the camera, the sounds) and [`Written::prompt`] puts them together, so a part cannot be
//! lost between what the LLM understood and what the video model reads. With each step the LLM
//! copies the user's own words it carries, and [`left_out`] finds the words it copied nowhere.
use crate::{job::Background, shot::Shape, tags::Tags};
use serde::Serialize;
use serde_json::{Value, json, value::RawValue};

mod format;
mod sections;
pub use format::PromptSpec;
pub use sections::*;

/// What the LLM is told about its job.
pub const SYSTEM: &str = include_str!("rewrite_system.txt");

/// How many replies are read before giving up: an answer that still leaves words of the
/// request out after them is not used ([`unfinished`]).
pub const TRIES: u64 = 3;

/// The line that rules background music out, in the words the video model was trained on
/// (the prompt-writing guide of its maker: `N/A` when nothing but the scene itself is to be heard).
pub const NO_MUSIC: &str = "non_diegetic_music: N/A";

/// The camera of a video whose user asked for none.
const STILL_CAMERA: &str = "The camera holds a static shot.";

/// The least a step weighs when the video's length is shared out, in the LLM's seconds. A step
/// the LLM gave no time would otherwise get a line of no length.
const SHORTEST: f64 = 0.5;

/// How many letters in a row have to be handed to no step before they count as left out. Fewer
/// are what joins two parts (「てから」, "and").
const LEAST_LEFT_OUT: usize = 4;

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

/// The tag a prompt for the video model uses for reference picture `n` (from 1).
#[must_use]
pub fn tag(n: usize) -> String {
    Tags::Picture.tag(n)
}

impl Role {
    pub(crate) fn announce(self) -> String {
        match self {
            Self::First => "First frame:".into(),
            Self::Last => "Last frame:".into(),
            Self::Reference(n) => format!("Reference image {}:", tag(n)),
        }
    }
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

/// Rounds `estimate` up to a 1024-token boundary and clamps it within `floor..=ceil`.
#[must_use]
pub(crate) fn token_budget(estimate: usize, floor: u32, ceil: u32) -> u32 {
    let estimate = u32::try_from(estimate).unwrap_or(ceil);
    let rounded = estimate.div_ceil(1024).saturating_mul(1024);
    rounded.clamp(floor, ceil)
}

impl Body {
    /// A request for an answer in JSON that follows `schema`, called `name`, given without
    /// thinking first.
    pub(crate) fn new(
        model: Option<&str>,
        messages: Value,
        temperature: f64,
        seed: u64,
        name: &'static str,
        schema: Box<RawValue>,
        max_tokens: u32,
    ) -> Self {
        Self {
            model: model.map(str::to_owned),
            messages,
            max_tokens,
            temperature,
            seed,
            // llama.cpp hands this to the chat template: answer without thinking first
            chat_template_kwargs: json!({"enable_thinking": false}),
            response_format: Format {
                kind: "json_schema",
                json_schema: Named {
                    name,
                    strict: true,
                    schema,
                },
            },
        }
    }

    #[must_use]
    pub(crate) const fn max_tokens(&self) -> u32 {
        self.max_tokens
    }

    #[must_use]
    pub(crate) const fn with_max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = max_tokens;
        self
    }
}

/// A JSON schema for an object with these properties, in this order, all of them required.
/// `properties` are a name and the schema of its value, as JSON.
pub(crate) fn object(properties: &[(&str, String)]) -> String {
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

/// What the user asked for, as the LLM is told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask<'a> {
    /// What stays the whole video: the place, how things look, the camera. Empty when the
    /// user wrote none.
    pub setting: &'a str,
    /// The timeline: what happens, in its order. Empty for a video of its setting alone.
    pub instruction: &'a str,
    pub seconds: u32,
    /// When non-empty, the LLM selects the optimal video length from these allowed options
    /// (`seconds=auto` / 「おまかせ」 mode) instead of using fixed `seconds`.
    pub allowed_seconds: &'a [u32],
    pub shape: Shape,
    pub background: Background,
    pub sights: &'a [Sight],
    pub seed: u64,
    /// The parts of the instruction the last answer left out ([`Written::left_out`]).
    pub missed: &'a [String],
    /// Appearance summaries `(name, description)` of active `RefMod` bundles.
    /// Injected as visual context without polluting `setting`/`instruction` verbatim checks.
    pub refmod_hints: &'a [(String, String)],
    /// When true, a `ControlNet` motion video drives choreography/timing frame-by-frame.
    pub control_video: bool,
    /// Number of 24 fps reference videos (`<Video 1>`..`<Video N>`) attached to `MiniMaxH3ReferenceToVideo`.
    pub ref_video_count: usize,
    /// Optional context describing a locked lip-sync speech track attached to this video.
    pub speech_hint: Option<&'a str>,
}

/// Formats a concise English lip-sync context hint for the LLM when locked speech audio is
/// attached to a video job.
#[must_use]
pub(crate) fn format_speech_hint(
    character: Option<&str>,
    text: Option<&str>,
    start_secs: f64,
    duration_secs: f64,
) -> String {
    let start = start_secs.max(0.0);
    let end = start + duration_secs.max(0.0);
    let mut parts = vec![format!(
        "A locked lip-sync voice track is attached from {start:.2}s to {end:.2}s (duration {duration_secs:.2}s)."
    )];
    if let Some(name) = character.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("Speaker voice: {name}."));
    }
    if let Some(line) = text.map(str::trim).filter(|s| !s.is_empty()) {
        let single_line = line.replace(['\r', '\n'], " ");
        parts.push(format!("Spoken words: \"{single_line}\"."));
    }
    parts.push(
        "Show the speaking character moving their lips clearly in sync during that window; \
         do not invent different spoken words or background music, and do NOT copy this note \
         into \"setting\" or any step's \"words\"."
            .to_owned(),
    );
    parts.join(" ")
}

/// Formats non-empty `(name, description)` `RefMod` hints as visual context for the LLM.
#[must_use]
pub(crate) fn format_refmod_hints(hints: &[(String, String)]) -> Option<String> {
    let lines: Vec<String> = hints
        .iter()
        .filter_map(|(name, desc)| {
            let desc = desc.trim();
            (!desc.is_empty()).then(|| format!("- {name}: {desc}"))
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some(format!(
        "Active RefMod character/subject references (these appearance details are locked in \
         the video model; weave them directly as visual facts into \"scene\" and \"keeps\" in \
         English without mentioning \"RefMod\" or \"the description\", and do NOT copy these \
         lines into \"setting\" or any step's \"words\"):\n{}",
        lines.join("\n")
    ))
}

const DESCRIBE_REFMOD_SYSTEM: &str = "\
You inspect reference character or subject images for a video generation model.\n\
Return JSON with:\n\
- \"description\": a concise, objective visual description in English (2-3 sentences, max 320 characters) \
capturing art style (e.g. 2D cel-shaded anime, 3D render, realistic photo), hair color/style, \
eye color, main outfit pieces, and distinctive accessories or markings. \
Do NOT mention image counts, backgrounds, poses, or filenames.\n\
- \"ja\": a natural Japanese translation of \"description\" so the user can verify every detail.\n\
Return JSON only.";

/// Builds the `/chat/completions` body asking the LLM to summarize a `RefMod`'s appearance
/// from its source reference images (with a Japanese confirmation translation).
#[must_use]
pub fn describe_refmod_body(model: Option<&str>, name: &str, sights: &[Sight]) -> Body {
    let prompt_head = if name.trim().is_empty() {
        "Describe the recurring subject from these reference images.".to_owned()
    } else {
        format!(
            "Describe the recurring subject for RefMod \"{}\" from these reference images.",
            name.trim()
        )
    };
    let mut content = vec![json!({
        "type": "text",
        "text": prompt_head,
    })];
    for sight in sights {
        content.push(json!({"type": "text", "text": sight.role.announce()}));
        content.push(json!({"type": "image_url", "image_url": {"url": sight.data_url}}));
    }
    let messages = json!([
        {"role": "system", "content": DESCRIBE_REFMOD_SYSTEM},
        {"role": "user", "content": content},
    ]);
    let schema = RawValue::from_string(object(&[
        ("description", r#"{"type":"string"}"#.to_owned()),
        ("ja", r#"{"type":"string"}"#.to_owned()),
    ]))
    .expect("the schema is JSON");
    Body::new(model, messages, 0.2, 1, "refmod_description", schema, 768)
}

const TRANSLATE_REFMOD_SYSTEM: &str = "\
You write or revise a concise, objective English visual description (1-3 sentences, max 320 characters) \
for a video generation RefMod based on Japanese notes or revision instructions.\n\
When a current English description is provided:\n\
- Apply EVERY part of the user's Japanese revision instructions (additions, replacements, and removals).\n\
- If the instruction asks to remove, delete, or omit something (e.g. background, setting, pose, or an accessory), \
delete every phrase or clause describing it completely — do NOT leave remnants behind.\n\
- Keep all other unmentioned visual attributes intact.\n\
Return JSON with:\n\
- \"description\": the resulting English visual description (no commentary, no filenames).\n\
- \"ja\": a natural Japanese translation of \"description\" so the user can verify the exact meaning.\n\
Return JSON only.";

/// Builds the `/chat/completions` body asking the local LLM to either translate a Japanese
/// appearance note into English (`current: None`) or revise an existing English `RefMod`
/// description according to Japanese instructions (`current: Some(_)`).
#[must_use]
pub fn translate_refmod_description_body(
    model: Option<&str>,
    text: &str,
    current: Option<&str>,
    name: Option<&str>,
) -> Body {
    let clean_name = name.map(str::trim).filter(|s| !s.is_empty());
    let clean_current = current.map(str::trim).filter(|s| !s.is_empty());
    let user = match (clean_current, clean_name) {
        (Some(cur), Some(n)) => format!(
            "Current English description for RefMod \"{n}\":\n{cur}\n\nRevision instruction (Japanese):\n{}",
            text.trim()
        ),
        (Some(cur), None) => format!(
            "Current English description:\n{cur}\n\nRevision instruction (Japanese):\n{}",
            text.trim()
        ),
        (None, Some(n)) => format!(
            "Translate this Japanese appearance note for RefMod \"{n}\" into English:\n{}",
            text.trim()
        ),
        (None, None) => format!(
            "Translate this Japanese appearance note into English:\n{}",
            text.trim()
        ),
    };
    let messages = json!([
        {"role": "system", "content": TRANSLATE_REFMOD_SYSTEM},
        {"role": "user", "content": user},
    ]);
    let schema = RawValue::from_string(object(&[
        ("description", r#"{"type":"string"}"#.to_owned()),
        ("ja", r#"{"type":"string"}"#.to_owned()),
    ]))
    .expect("the schema is JSON");
    Body::new(model, messages, 0.2, 1, "refmod_translation", schema, 768)
}

/// English `RefMod` visual description paired with a Japanese confirmation translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefmodSummary {
    pub description: String,
    pub ja: String,
}

/// Reads the JSON reply to [`describe_refmod_body`] or [`translate_refmod_description_body`].
pub fn read_refmod_summary(reply: &Value) -> Result<RefmodSummary, String> {
    let (data, text) = answer(reply)?;
    let description = data["description"].as_str().unwrap_or("").trim().to_owned();
    if description.is_empty() {
        return Err(brief("no description in", &text));
    }
    let ja = data["ja"].as_str().unwrap_or("").trim().to_owned();
    Ok(RefmodSummary { description, ja })
}

/// Convenience reader returning only the English `description` field.
pub fn read_refmod_description(reply: &Value) -> Result<String, String> {
    read_refmod_summary(reply).map(|s| s.description)
}

const TRANSLATE_CUE_SYSTEM: &str = "\
You translate a short Japanese directing cue into one concise, literal, present-tense English \
sentence to splice into an existing MiniMax H3 video timeline.\n\
Rules:\n\
- Translate ONLY the directing cue (expression, gesture, action, pose, gaze, outfit/prop detail, \
or camera nuance). Do NOT rewrite or summarize the whole scene.\n\
- Match the subject/character pronoun or noun from \"Context:\" when provided.\n\
- Keep any spoken words verbatim in their original language inside MiniMax H3 dialogue tags (<d>[Language] ...</d>, e.g. <d>[Japanese] ありがとう！</d>) without surrounding quotation marks inside <d>; keep visible on-screen text in English double quotes.\n\
- Write plain concrete visual facts; never add unasked mood, lighting, or timestamps.\n\
Return JSON with:\n\
- \"cue\": the single English sentence.\n\
Return JSON only.";

/// Builds the `/chat/completions` body translating a single short Japanese directing cue into
/// English for splicing into an existing video timeline prompt.
#[must_use]
pub fn translate_cue_body(model: Option<&str>, text: &str, context: Option<&str>) -> Body {
    let clean_context = context.map(str::trim).filter(|s| !s.is_empty());
    let user = match clean_context {
        Some(ctx) => format!(
            "Context:\n{ctx}\n\nDirecting cue (Japanese):\n{}",
            text.trim()
        ),
        None => format!("Directing cue (Japanese):\n{}", text.trim()),
    };
    let messages = json!([
        {"role": "system", "content": TRANSLATE_CUE_SYSTEM},
        {"role": "user", "content": user},
    ]);
    let schema = RawValue::from_string(object(&[("cue", r#"{"type":"string"}"#.to_owned())]))
        .expect("the schema is JSON");
    Body::new(model, messages, 0.2, 1, "timeline_cue", schema, 256)
}

/// Reads the translated English directing cue from [`translate_cue_body`]'s reply.
pub fn read_translated_cue(reply: &Value) -> Result<String, String> {
    let (data, text) = answer(reply)?;
    let cue = english(data["cue"].as_str());
    if cue.is_empty() {
        return Err(brief("no cue in", &text));
    }
    Ok(cue)
}

/// Resolves the final video duration (in seconds) for `seconds=auto` mode from the LLM's
/// `recommended_seconds` (if valid in `allowed`) or by snapping the natural sum of `steps`
/// durations up to the shortest choice in `allowed` that fits without cutting off motion.
#[must_use]
pub fn pick_auto_seconds(
    recommended: Option<u32>,
    steps: &[Step],
    allowed: &[u32],
    fallback: u32,
) -> u32 {
    if allowed.is_empty() {
        return fallback;
    }
    let mut choices: Vec<u32> = allowed.iter().copied().filter(|&s| s > 0).collect();
    if choices.is_empty() {
        return fallback;
    }
    choices.sort_unstable();
    choices.dedup();
    if let Some(sec) = recommended
        && choices.contains(&sec)
    {
        return sec;
    }
    let total: f64 = steps
        .iter()
        .map(|s| {
            if s.seconds.is_finite() && s.seconds > 0.0 {
                s.seconds
            } else {
                SHORTEST
            }
        })
        .sum();
    let target = total.max(1.0);
    choices
        .iter()
        .copied()
        .find(|&sec| f64::from(sec) >= target - 0.2)
        .unwrap_or_else(|| *choices.last().expect("non-empty"))
}

/// The body for `POST /chat/completions`.
#[must_use]
pub fn body(model: Option<&str>, ask: &Ask) -> Body {
    let mut header = if ask.allowed_seconds.is_empty() {
        format!(
            "Length of the video: {} {}. Frame: {}.",
            ask.seconds,
            if ask.seconds == 1 {
                "second"
            } else {
                "seconds"
            },
            ask.shape.words()
        )
    } else {
        let choices: Vec<String> = ask.allowed_seconds.iter().map(u32::to_string).collect();
        format!(
            "Choose the best video length from these allowed options (in seconds): [{}]. \
             Estimate each step's natural real-time duration in \"seconds\" so no action starts \
             and gets cut off awkwardly, then set \"recommended_seconds\" to the shortest allowed \
             option that fits the full timeline comfortably. Frame: {}.",
            choices.join(", "),
            ask.shape.words()
        )
    };
    if let Some(hint) = ask.background.video_hint() {
        header.push(' ');
        header.push_str(hint);
    }
    if ask.control_video {
        header.push_str(
            " A motion-control video is attached to lock body pose, facing direction \
             (including front, side, and back turns), and timing frame by frame. Focus the \
             description on consistent character appearance and outfit from every angle, \
             visual style, stage/background, lighting, and a completely fixed static camera. \
             Do not invent conflicting choreography or camera movement.",
        );
    }
    if ask.ref_video_count > 0 {
        use std::fmt::Write as _;
        let tags: Vec<String> = (1..=ask.ref_video_count)
            .map(|n| format!("<Video {n}>"))
            .collect();
        let joined = tags.join(", ");
        let _ = write!(
            header,
            " Reference video(s) {joined} are attached for motion, pose, or framing reference. \
             Mention {joined} verbatim in \"scene\" or the relevant step's \"does\" so the video \
             model follows them."
        );
    }
    let mut content = vec![json!({
        "type": "text",
        "text": header,
    })];
    for sight in ask.sights {
        content.push(json!({"type": "text", "text": sight.role.announce()}));
        content.push(json!({"type": "image_url", "image_url": {"url": sight.data_url}}));
    }
    if let Some(hints) = format_refmod_hints(ask.refmod_hints) {
        content.push(json!({"type": "text", "text": hints}));
    }
    if let Some(speech_hint) = ask.speech_hint.map(str::trim).filter(|s| !s.is_empty()) {
        content.push(json!({"type": "text", "text": speech_hint}));
    }
    // the two parts the user wrote apart, each under its own head: none that is empty
    for (head, text) in [("Setting", ask.setting), ("Timeline", ask.instruction)] {
        if !text.trim().is_empty() {
            content.push(json!({"type": "text", "text": format!("{head}:\n{text}")}));
        }
    }
    if !ask.missed.is_empty() {
        content.push(json!({
            "type": "text",
            "text": format!(
                "Your last answer left these parts of the request out of \"setting\" and of every \
                 step's \"words\": {}. Hand them out too.",
                quoted(ask.missed)
            ),
        }));
    }
    let refs = ask
        .sights
        .iter()
        .filter(|sight| matches!(sight.role, Role::Reference(_)))
        .count();
    let messages = json!([
        {"role": "system", "content": SYSTEM},
        {"role": "user", "content": content},
    ]);
    // low: the user's words are carried over, not retold
    Body::new(
        model,
        messages,
        0.3,
        ask.seed,
        "video_prompt",
        schema(refs, ask.allowed_seconds),
        output_tokens(ask),
    )
}

/// Output token cap for video prompt writing: long prompts need more than 2048 tokens because
/// the structured JSON carries verbatim quotes, English translations, and Japanese
/// back-translations for every step.
#[must_use]
pub(crate) fn output_tokens(ask: &Ask) -> u32 {
    let chars = ask.setting.chars().count() + ask.instruction.chars().count();
    token_budget(2048 + chars.saturating_mul(4), 4096, 16384)
}

/// What the LLM answers with. The keys come in the order it has to think in, as the LLM writes
/// its answer in the order the schema names them: what each reference shows (under its own tag:
/// in a plain list it loses count with many pictures), which of the user's words are not steps,
/// the first moment, then the steps one by one, each from the user's own words to their
/// translation and back.
fn schema(refs: usize, allowed_seconds: &[u32]) -> Box<RawValue> {
    const TEXT: &str = r#"{"type":"string"}"#;
    let text = |key| (key, TEXT.to_owned());
    let tags: Vec<String> = (1..=refs).map(tag).collect();
    let shown: Vec<(&str, String)> = tags.iter().map(|tag| text(tag.as_str())).collect();
    let step = object(&[
        text("words"),
        text("does"),
        text("how"),
        ("seconds", r#"{"type":"number"}"#.to_owned()),
    ]);
    let mut fields: Vec<(&str, String)> = vec![
        ("pictures", object(&shown)),
        ("setting", format!(r#"{{"type":"array","items":{TEXT}}}"#)),
        text("scene"),
        (
            "steps",
            format!(r#"{{"type":"array","minItems":1,"items":{step}}}"#),
        ),
    ];
    if !allowed_seconds.is_empty() {
        let mut sorted: Vec<u32> = allowed_seconds.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let nums: Vec<String> = sorted.iter().map(u32::to_string).collect();
        fields.push((
            "recommended_seconds",
            format!(r#"{{"type":"integer","enum":[{}]}}"#, nums.join(",")),
        ));
    }
    fields.extend([text("camera"), text("keeps"), text("sounds")]);
    RawValue::from_string(object(&fields)).expect("the schema is JSON")
}

/// One thing that happens in the video, carried over from the user's words.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The step itself, translated.
    pub does: String,
    /// How the body or the thing carries it out.
    pub how: String,
    /// How long the LLM thinks it takes.
    pub seconds: f64,
}

/// What the LLM wrote: the parts of a prompt.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// The first moment: the style, the place and who is in it.
    pub scene: String,
    /// What happens, in the user's order. Never empty.
    pub steps: Vec<Step>,
    pub camera: String,
    /// What stays the same the whole time.
    pub keeps: String,
    pub sounds: String,
    /// What the video takes from each reference picture, in their order: "the girl", "the office".
    pub shows: Vec<String>,
    /// The user's words the LLM copied into the setting: all of the setting, and what of the
    /// timeline is not a step (a sentence about the camera).
    pub setting: Vec<String>,
    /// The user's words the LLM copied into the steps, those of each step.
    pub quoted: Vec<String>,
    /// Optimal video length selected by the LLM in `seconds=auto` mode.
    pub recommended_seconds: Option<u32>,
}

impl Written {
    /// The prompt for a video of `duration_secs` formatted according to `MiniMax` H3's official
    /// `base-en` (T2VA / I2VA / FL2VA / L2VA) or `ref-en` (`Ref2VA`) guide matching `spec`.
    #[must_use]
    pub fn prompt_for(&self, duration_secs: f64, spec: &PromptSpec) -> String {
        let whole_tenths = duration_tenths(duration_secs);
        let times: Vec<f64> = self.steps.iter().map(|step| step.seconds).collect();
        let scheduled: Vec<(&Step, u32, u32)> = self
            .steps
            .iter()
            .zip(spans_in_tenths(&times, whole_tenths))
            .map(|(step, (start, end))| (step, start, end))
            .collect();
        format::render_prompt(self, &self.scene, &scheduled, duration_secs, spec)
    }

    /// The prompt for a T2VA video of `seconds` in the official `MiniMax` H3 `base-en` format.
    #[must_use]
    pub fn prompt(&self, seconds: u32) -> String {
        self.prompt_for(f64::from(seconds), &PromptSpec::default())
    }

    /// Slices the scheduled timeline across `window_count` equal-duration regions matching
    /// ComfyUI's `MiniMaxH3ContextWindows` `split_conds_to_windows` region index mapping
    /// (`region = floor(center_ratio * N)`). Returns an empty list when a single prompt suffices
    /// (`window_count <= 1`, only one step, or every region resolves to the same text).
    #[must_use]
    pub fn window_prompts_for(
        &self,
        duration_secs: f64,
        spec: &PromptSpec,
        window_count: usize,
    ) -> Vec<String> {
        if window_count <= 1 || self.steps.len() <= 1 {
            return Vec::new();
        }
        let whole_tenths = duration_tenths(duration_secs);
        let times: Vec<f64> = self.steps.iter().map(|step| step.seconds).collect();
        let scheduled: Vec<(&Step, u32, u32)> = self
            .steps
            .iter()
            .zip(spans_in_tenths(&times, whole_tenths))
            .map(|(step, (start, end))| (step, start, end))
            .collect();
        let total = u64::from(whole_tenths);
        let n = window_count as u64;
        let mut prompts = Vec::with_capacity(window_count);
        for k in 0..window_count {
            let k_u64 = k as u64;
            let r_start = u32::try_from((k_u64 * total) / n).unwrap_or(0);
            let r_end = u32::try_from(((k_u64 + 1) * total) / n)
                .unwrap_or(whole_tenths)
                .max(r_start + 1);
            let mut local: Vec<(&Step, u32, u32)> = scheduled
                .iter()
                .filter_map(|&(step, s, e)| {
                    if s < r_end && e > r_start {
                        let ls = s.saturating_sub(r_start);
                        let le = e.min(r_end).saturating_sub(r_start).max(ls + 1);
                        Some((step, ls, le))
                    } else {
                        None
                    }
                })
                .collect();
            if local.is_empty() {
                let mid = r_start.midpoint(r_end);
                if let Some(&(step, _, _)) = scheduled
                    .iter()
                    .min_by_key(|&&(_, s, e)| s.midpoint(e).abs_diff(mid))
                {
                    local.push((step, 0, r_end - r_start));
                }
            }
            let region_spec = PromptSpec {
                has_first: spec.has_first && k == 0,
                has_last: spec.has_last && k + 1 == window_count,
                ref_images: spec.ref_images,
                ref_videos: spec.ref_videos,
                ref_video_audio_sources: spec.ref_video_audio_sources.clone(),
            };
            let local_secs = f64::from(r_end - r_start) / 10.0;
            prompts.push(format::render_prompt(
                self,
                &self.scene,
                &local,
                local_secs,
                &region_spec,
            ));
        }
        if prompts.windows(2).all(|pair| pair[0] == pair[1]) {
            return Vec::new();
        }
        prompts
    }

    /// The parts of the user's `setting` and `timeline` this answer carries nowhere: of the
    /// setting, what is not in its copy of the setting (a setting copied into a step became a
    /// step); of the timeline, what is in no copy.
    #[must_use]
    pub fn left_out(&self, setting: &str, timeline: &str) -> Vec<String> {
        let all: Vec<String> = self.setting.iter().chain(&self.quoted).cloned().collect();
        let mut missed = left_out(setting, &self.setting);
        missed.extend(left_out(timeline, &all));
        missed
    }
}

/// Why an answer is not used when it still leaves the parts `missed` of the request out after
/// [`TRIES`] replies: what the user is told of the take that fails.
#[must_use]
pub fn unfinished(missed: &[String]) -> String {
    format!("prompt に入らなかった部分: {}", quoted(missed))
}

/// `texts` in the brackets the user's language quotes with: 「a」「b」.
pub(crate) fn quoted(texts: &[String]) -> String {
    texts
        .iter()
        .fold(String::new(), |all, text| all + "「" + text + "」")
}

/// Whether `letter` is part of what a text says, and not a space or a mark around it.
fn says(letter: char) -> bool {
    !(letter.is_whitespace()
        || letter.is_ascii_punctuation()
        || "、。，．・：；？！「」『』（）［］【】〈〉《》…‥〜～“”‘’".contains(letter))
}

/// Case-insensitive comparison for ASCII letters while keeping non-ASCII characters exact.
fn same_letter(a: char, b: char) -> bool {
    a.eq_ignore_ascii_case(&b)
}

/// Marks every exact (ASCII case-insensitive) occurrence of `needle` inside `letters`.
/// Returns `true` when at least one occurrence matched.
fn mark_exact(letters: &[(usize, char)], needle: &[char], held: &mut [bool]) -> bool {
    if needle.len() < 2 || needle.len() > letters.len() {
        return false;
    }
    let mut found = false;
    for at in 0..=letters.len() - needle.len() {
        if (0..needle.len()).all(|n| same_letter(letters[at + n].1, needle[n])) {
            held[at..at + needle.len()].fill(true);
            found = true;
        }
    }
    found
}

/// Marks characters matched by a near-verbatim single-window LCS alignment of `piece` against
/// `letters` when at least 80% of `piece` aligns in order inside a tight window (`piece.len() + 4`).
/// Only matched positions are marked, so genuine omissions of >= [`LEAST_LEFT_OUT`] characters
/// still surface while 1–3 character copy typos inside a long clause do not fail the whole block.
fn mark_near_verbatim(letters: &[(usize, char)], piece: &[char], held: &mut [bool]) {
    const ANCHOR: usize = 4;
    const SLACK: usize = 4;
    if piece.len() < ANCHOR * 2 || letters.len() < ANCHOR * 2 {
        return;
    }
    let prefix = &piece[..ANCHOR];
    let suffix = &piece[piece.len() - ANCHOR..];
    let mut starts = Vec::new();
    for at in 0..=letters.len() - ANCHOR {
        if (0..ANCHOR).all(|n| same_letter(letters[at + n].1, prefix[n])) {
            starts.push(at);
        } else if (0..ANCHOR).all(|n| same_letter(letters[at + n].1, suffix[n])) {
            let start = (at + ANCHOR).saturating_sub(piece.len() + SLACK);
            starts.push(start);
        }
    }
    starts.sort_unstable();
    starts.dedup();
    let m = piece.len();
    for win_start in starts {
        let win_end = (win_start + m + SLACK).min(letters.len());
        let w = win_end - win_start;
        if w < m.saturating_sub(SLACK) {
            continue;
        }
        // Standard LCS DP over the tight candidate window (bounded to a single clause).
        let cols = w + 1;
        let mut dp = vec![0_u16; (m + 1) * cols];
        for i in 0..m {
            for j in 0..w {
                let diag = dp[i * cols + j];
                let up = dp[i * cols + (j + 1)];
                let left = dp[(i + 1) * cols + j];
                dp[(i + 1) * cols + (j + 1)] = if same_letter(piece[i], letters[win_start + j].1) {
                    diag + 1
                } else {
                    up.max(left)
                };
            }
        }
        let matched = usize::from(dp[m * cols + w]);
        if matched * 10 < m * 8 {
            continue;
        }
        let (mut i, mut j) = (m, w);
        while i > 0 && j > 0 {
            if same_letter(piece[i - 1], letters[win_start + j - 1].1) {
                held[win_start + j - 1] = true;
                i -= 1;
                j -= 1;
            } else if dp[(i - 1) * cols + j] >= dp[i * cols + (j - 1)] {
                i -= 1;
            } else {
                j -= 1;
            }
        }
        break;
    }
}

/// Marks matching characters of one `raw_quote` in `held`: first tries exact match of the whole
/// quote, then splits on sentence/clause boundaries with near-verbatim fallback so a 1–3 char
/// typo in a long paragraph does not reject sibling sentences or the whole block.
fn mark_quote(letters: &[(usize, char)], raw_quote: &str, held: &mut [bool]) {
    let quote: Vec<char> = raw_quote.chars().filter(|&letter| says(letter)).collect();
    if mark_exact(letters, &quote, held) {
        return;
    }
    for clause in raw_quote.split(['。', '！', '？', '\n', '、', '，', '.', '!', '?', ',']) {
        let piece: Vec<char> = clause.chars().filter(|&letter| says(letter)).collect();
        if piece.len() < LEAST_LEFT_OUT {
            continue;
        }
        if !mark_exact(letters, &piece, held) {
            mark_near_verbatim(letters, &piece, held);
        }
    }
}

/// The parts of `request` that none of `quotes` holds: what the LLM handed to no step. Spaces
/// and marks do not count, and neither do a few letters between two parts. A part is given as
/// the user wrote it, with the brackets it stands in.
#[must_use]
pub fn left_out(request: &str, quotes: &[String]) -> Vec<String> {
    // the letters that say something, and where each one stands in the request
    let letters: Vec<(usize, char)> = request
        .char_indices()
        .filter(|&(_, letter)| says(letter))
        .collect();
    let mut held = vec![false; letters.len()];
    for quote in quotes {
        mark_quote(&letters, quote, &mut held);
    }
    let (mut parts, mut at) = (Vec::new(), 0);
    while at < letters.len() {
        let run = held[at..].iter().take_while(|&&held| !held).count();
        if run >= LEAST_LEFT_OUT {
            let (first, last) = (letters[at].0, letters[at + run - 1]);
            parts.push(within_brackets(request, first, last.0 + last.1.len_utf8()).to_owned());
        }
        at += run.max(1);
    }
    parts
}

/// `request[start..end]`, widened over the brackets and the closing marks right around it.
fn within_brackets(request: &str, mut start: usize, mut end: usize) -> &str {
    while let Some(before) = request[..start].chars().next_back() {
        if !"「『（(\"“".contains(before) {
            break;
        }
        start -= before.len_utf8();
    }
    while let Some(after) = request[end..].chars().next() {
        if !"」』）)\"”！？!?".contains(after) {
            break;
        }
        end += after.len_utf8();
    }
    &request[start..end]
}

/// When each step starts and ends, in tenths of a second. The steps share the whole length in
/// proportion to the time the LLM gave them: its seconds seldom add up to the length.
#[must_use]
pub fn spans(seconds: &[f64], length: u32) -> Vec<(u32, u32)> {
    spans_in_tenths(seconds, length * 10)
}

/// Shares `whole` tenths of a second across `seconds` weights, ensuring every entry spans at
/// least one tenth when room permits.
fn spans_in_tenths(seconds: &[f64], whole: u32) -> Vec<(u32, u32)> {
    let weights: Vec<f64> = seconds
        .iter()
        .map(|&time| {
            if time.is_finite() {
                time.max(SHORTEST)
            } else {
                SHORTEST
            }
        })
        .collect();
    let total: f64 = weights.iter().sum();
    let (mut spans, mut start, mut passed) = (Vec::new(), 0, 0.0);
    for (n, weight) in weights.iter().enumerate() {
        passed += weight;
        // every later step keeps at least a tenth of a second
        let later = u32::try_from(weights.len() - n - 1).unwrap_or(u32::MAX);
        let (earliest, latest) = (start + 1, whole.saturating_sub(later));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // why: between 0 and `whole`, as `passed` never exceeds `total`
        let fair = (passed / total * f64::from(whole)).round() as u32;
        let end = if later == 0 {
            whole
        } else if earliest <= latest {
            fair.clamp(earliest, latest)
        } else {
            earliest.min(whole)
        };
        spans.push((start, end));
        start = end;
    }
    spans
}

/// Converts a positive duration in seconds into rounded tenths of a second (at least 10).
fn duration_tenths(seconds: f64) -> u32 {
    if !seconds.is_finite() || seconds <= 0.0 {
        return 10;
    }
    let scaled = (seconds * 10.0).round().clamp(10.0, f64::from(u32::MAX));
    let text = format!("{scaled:.0}");
    text.parse::<u32>().unwrap_or(10)
}

/// `text`, closed with a full stop when it ends in a letter or a digit.
pub(crate) fn sentence(text: &str) -> String {
    if text.ends_with(|last: char| last.is_ascii_alphanumeric()) {
        format!("{text}.")
    } else {
        text.to_owned()
    }
}

/// `text` on one line, with single spaces.
pub(crate) fn one_line(text: Option<&str>) -> String {
    text.unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// English `text` on one line, with the quotes of English: the LLM now and then closes a spoken
/// line with the bracket it stood in.
pub(crate) fn english(text: Option<&str>) -> String {
    one_line(text).replace(['「', '」'], "\"")
}

/// Whether `detail` (such as a video step's `how`, a still part's `looks`, or a repeated `style`)
/// adds no substantial new information beyond `base` and is merely a paraphrase of it.
pub(crate) fn is_redundant_detail(base: &str, detail: &str) -> bool {
    let normalize = |text: &str| {
        text.trim()
            .trim_end_matches(['.', '!', '?', '。', '！', '？'])
            .to_lowercase()
    };
    let detail_clean = normalize(detail);
    if detail_clean.is_empty() || detail_clean == normalize(base) {
        return true;
    }
    let detail_tokens = content_tokens(detail);
    if detail_tokens.is_empty() {
        return true;
    }
    let base_tokens = content_tokens(base);
    let overlap = detail_tokens
        .iter()
        .filter(|token| base_tokens.contains(token))
        .count();
    overlap == detail_tokens.len()
        || (detail_tokens.len() >= 4 && overlap * 4 >= detail_tokens.len() * 3)
}

/// Normalized content words of `text`, with image tags and English function words removed and
/// simple English inflections folded so near-duplicate paraphrases match.
fn content_tokens(text: &str) -> Vec<String> {
    const STOP_WORDS: &[&str] = &[
        "a", "an", "the", "is", "are", "was", "were", "be", "been", "being", "am", "of", "in",
        "on", "at", "to", "for", "with", "by", "from", "as", "into", "onto", "that", "this",
        "these", "those", "it", "its", "he", "him", "his", "she", "her", "hers", "they", "them",
        "their", "and", "or", "but", "then", "also", "very", "just", "now", "here", "there", "has",
        "have", "had", "does", "do", "did", "show", "shows", "shown", "picture", "image",
    ];
    let mut stripped = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        if let Some(tag) = crate::tags::at(rest) {
            stripped.push(' ');
            rest = &rest[tag.len()..];
        } else {
            stripped.push(letter);
            rest = &rest[letter.len_utf8()..];
        }
    }
    let mut tokens = Vec::new();
    let mut word = String::new();
    let flush = |word: &mut String, tokens: &mut Vec<String>| {
        if word.is_empty() {
            return;
        }
        let lower = word.to_lowercase();
        word.clear();
        let trimmed = lower.strip_suffix("'s").unwrap_or(&lower);
        if trimmed.is_empty() || STOP_WORDS.contains(&trimmed) {
            return;
        }
        let stemmed = stem_ascii(trimmed);
        if !stemmed.is_empty() && !STOP_WORDS.contains(&stemmed) {
            tokens.push(stemmed.to_owned());
        }
    };
    for letter in stripped.chars() {
        if letter.is_alphanumeric() || letter == '\'' {
            word.push(letter);
        } else {
            flush(&mut word, &mut tokens);
        }
    }
    flush(&mut word, &mut tokens);
    tokens
}

/// Folds regular ASCII English inflections without collapsing short stems.
fn stem_ascii(word: &str) -> &str {
    if !word.is_ascii() || word.len() < 4 {
        return word;
    }
    let stem = if word.len() >= 6 && word.ends_with("ing") {
        &word[..word.len() - 3]
    } else if word.len() >= 5 && word.ends_with("ed") {
        &word[..word.len() - 2]
    } else if word.len() == 4 && word.ends_with("ed") {
        &word[..word.len() - 1]
    } else if word.len() >= 5 && word.ends_with("es") {
        &word[..word.len() - 2]
    } else if word.ends_with('s') && !word.ends_with("ss") {
        &word[..word.len() - 1]
    } else {
        word
    };
    if stem.len() >= 4 && stem.ends_with('e') {
        &stem[..stem.len() - 1]
    } else {
        stem
    }
}

/// The user's words an answer copied, trimmed, without the empty ones.
fn copies<'a>(words: impl Iterator<Item = &'a str>) -> Vec<String> {
    words
        .map(str::trim)
        .filter(|words| !words.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Reads a reply. A reply without a step is refused: it would make a video in which nothing
/// the user asked for happens.
pub fn read(reply: &Value) -> Result<Written, String> {
    let (data, text) = answer(reply)?;
    let text = text.as_str();
    let told: Vec<(String, Step)> = data["steps"]
        .as_array()
        .map(|steps| steps.iter().filter_map(step).collect())
        .unwrap_or_default();
    if told.is_empty() {
        return Err(brief("no steps in", text));
    }
    let setting = data["setting"].as_array().into_iter().flatten();
    let setting = copies(setting.filter_map(Value::as_str));
    let quoted = copies(told.iter().map(|(words, _)| words.as_str()));
    let recommended_seconds = data["recommended_seconds"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&v| v > 0);
    Ok(Written {
        scene: data["scene"].as_str().unwrap_or("").trim().to_owned(),
        steps: told.into_iter().map(|(_, step)| step).collect(),
        camera: english(data["camera"].as_str()),
        keeps: english(data["keeps"].as_str()),
        sounds: english(data["sounds"].as_str()),
        shows: shows(&data["pictures"], Tags::Picture),
        setting,
        quoted,
        recommended_seconds,
    })
}

/// The JSON object of a reply, and the reply's text for a message about it.
pub(crate) fn answer(reply: &Value) -> Result<(Value, String), String> {
    let choice = &reply["choices"][0];
    let finish = choice["finish_reason"].as_str().unwrap_or("");
    let text = choice["message"]["content"].as_str().unwrap_or("").trim();
    if text.is_empty() {
        return Err(format!(
            "the LLM returned no text (finish_reason: {})",
            choice["finish_reason"]
        ));
    }
    let truncated = || {
        let head: String = text.chars().take(200).collect();
        format!(
            "the LLM reply was cut off before finishing JSON (finish_reason: length, {} chars): {head}",
            text.chars().count()
        )
    };
    let Some(start) = text.find('{') else {
        return Err(if finish == "length" {
            truncated()
        } else {
            brief("no JSON in", text)
        });
    };
    let Some(end) = text.rfind('}') else {
        return Err(if finish == "length" {
            truncated()
        } else {
            brief("no JSON in", text)
        });
    };
    let data = serde_json::from_str(text.get(start..=end).unwrap_or("")).map_err(|e| {
        if finish == "length" {
            truncated()
        } else {
            brief(&format!("unreadable JSON ({e}) in"), text)
        }
    })?;
    Ok((data, text.to_owned()))
}

/// What each picture shows, in the pictures' order, up to the first one that is not named.
/// The pictures are named under their tags, in the form the LLM was asked for.
pub(crate) fn shows(pictures: &Value, tags: Tags) -> Vec<String> {
    (1..)
        .map_while(|n| pictures.get(tags.tag(n)))
        .map(|entry| shown(entry, tags))
        .collect()
}

/// A step of the reply with the user's words it carries, unless it says nothing.
fn step(entry: &Value) -> Option<(String, Step)> {
    let does = english(entry["does"].as_str());
    (!does.is_empty()).then(|| {
        let step = Step {
            does,
            how: english(entry["how"].as_str()),
            seconds: entry["seconds"].as_f64().unwrap_or(0.0),
        };
        (entry["words"].as_str().unwrap_or("").to_owned(), step)
    })
}

/// What a reference picture shows, without the tag the LLM sometimes repeats after it.
fn shown(entry: &Value, tags: Tags) -> String {
    // a tag the LLM repeats is cut off whichever form it wrote it in
    let text = tags.rewritten(entry.as_str().unwrap_or(""));
    let name = text.split(tags.begins()).next().unwrap_or("").trim();
    ["as shown in", "shown in", "in"]
        .iter()
        .find_map(|tail| name.strip_suffix(tail))
        .unwrap_or(name)
        .trim()
        .to_owned()
}

pub(crate) fn brief(what: &str, text: &str) -> String {
    let head: String = text.chars().take(200).collect();
    format!("{what} the LLM's reply: {head}")
}

/// Makes sure the prompt names every reference picture: one that is never named is ignored by
/// the video model. A missing tag is introduced in a sentence at the top, by what the LLM said
/// its picture shows (`shows`, in the pictures' order).
#[must_use]
pub fn with_tags(prompt: &str, refs: usize, shows: &[String]) -> String {
    let lines: Vec<String> = (1..=refs)
        .filter(|&n| !prompt.contains(tag(n).as_str()))
        .map(|n| match shows.get(n - 1).filter(|name| !name.is_empty()) {
            Some(name) => format!("{} looks as shown in {}.", capitalized(name), tag(n)),
            None => format!("The look of the subject follows {}.", tag(n)),
        })
        .collect();
    if lines.is_empty() {
        return prompt.to_owned();
    }
    format!("{}\n\n{prompt}", lines.join(" "))
}

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// Checks that `keys` are named, as keys of a JSON object, in this order in `json`.
#[cfg(test)]
pub(crate) fn named_in_order(json: &str, keys: &[&str]) {
    let at = |key: &str| {
        let named = format!("\"{key}\":");
        json.find(&named)
            .unwrap_or_else(|| panic!("{key} is named in {json}"))
    };
    assert!(
        keys.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
        "{keys:?} are named in this order in {json}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(sights: &[Sight]) -> Ask<'_> {
        Ask {
            setting: "",
            instruction: "猫が振り向く",
            seconds: 5,
            allowed_seconds: &[],
            shape: Shape::Wide,
            background: Background::Scene,
            sights,
            seed: 11,
            missed: &[],
            refmod_hints: &[],
            control_video: false,
            ref_video_count: 0,
            speech_hint: None,
        }
    }

    /// The body as it is sent, read back.
    fn sent(model: Option<&str>, ask: &Ask) -> Value {
        serde_json::to_value(body(model, ask)).expect("a body is JSON")
    }

    fn reply(content: &str) -> Value {
        json!({"choices": [{"message": {"content": content}, "finish_reason": "stop"}]})
    }

    /// A reply with one step, and `more` in place of or next to its other keys.
    fn parts(more: &Value) -> Value {
        let mut parts = json!({
            "pictures": {},
            "scene": "A cat on a sofa.",
            "setting": ["ソファの上で"],
            "steps": [{
                "words": "猫が振り向く", "does": "The cat turns its head.",
                "how": "Its ears follow.", "seconds": 5, "back": "猫が振り向きます。",
            }],
            "camera": "A static camera.",
            "keeps": "The sofa.",
            "sounds": "A soft purr. No speech.",
        });
        for (key, value) in more.as_object().expect("an object") {
            parts[key] = value.clone();
        }
        reply(&parts.to_string())
    }

    fn step(does: &str, how: &str, seconds: f64) -> Step {
        Step {
            does: does.into(),
            how: how.into(),
            seconds,
        }
    }

    fn written(steps: Vec<Step>) -> Written {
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

    fn strings(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|&text| text.to_owned()).collect()
    }

    #[test]
    fn the_request_states_the_length_and_the_frame_before_the_users_words() {
        let body = sent(None, &ask(&[]));
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][0]["content"], SYSTEM);
        let content = body["messages"][1]["content"].as_array().expect("parts");
        assert_eq!(
            content[0]["text"],
            "Length of the video: 5 seconds. Frame: 16:9, landscape."
        );
        assert_eq!(content[1]["text"], "Timeline:\n猫が振り向く");
        assert_eq!(content.len(), 2, "no picture");
        assert_eq!(body["seed"], 11);
        assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
        let schema = &body["response_format"]["json_schema"]["schema"];
        assert_eq!(
            schema["required"],
            json!([
                "pictures", "setting", "scene", "steps", "camera", "keeps", "sounds"
            ]),
            "the parts of a prompt, not a prompt"
        );
        assert_eq!(schema["properties"]["pictures"]["required"], json!([]));
        let steps = &schema["properties"]["steps"];
        assert_eq!(
            steps["minItems"], 1,
            "a video in which nothing happens is refused"
        );
        assert_eq!(
            steps["items"]["required"],
            json!(["words", "does", "how", "seconds"]),
            "the user's own words first, then their translation (no redundant back-translation)"
        );
        assert!(
            steps["items"]["properties"].get("back").is_none(),
            "back field must not be requested from LLM"
        );
        assert!(body.get("model").is_none(), "no model unless one is set");
    }

    #[test]
    fn the_answer_is_asked_for_in_the_order_the_llm_has_to_think_in() {
        // the LLM writes its keys in the order the schema names them: the user's own words
        // before their translation
        let sights = [
            Sight {
                role: Role::Reference(1),
                data_url: "data:a".into(),
            },
            Sight {
                role: Role::Reference(2),
                data_url: "data:b".into(),
            },
        ];
        let sent = serde_json::to_string(&body(None, &ask(&sights))).expect("a body is JSON");
        let schema = &sent[sent.find("\"schema\":").expect("a schema is sent")..];
        named_in_order(
            schema,
            &[
                "pictures",
                "<Picture 1>",
                "<Picture 2>",
                "setting",
                "scene",
                "steps",
                "words",
                "does",
                "how",
                "seconds",
                "camera",
                "keeps",
                "sounds",
            ],
        );
    }

    #[test]
    fn words_the_last_answer_left_out_are_named_when_asking_again() {
        let missed = strings(&["こちらを見ながら", "ゆっくり"]);
        let again = Ask {
            missed: &missed,
            ..ask(&[])
        };
        let content = sent(None, &again)["messages"][1]["content"].clone();
        let texts: Vec<&str> = content
            .as_array()
            .expect("parts")
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect();
        assert_eq!(texts[1], "Timeline:\n猫が振り向く");
        assert_eq!(
            texts[2],
            "Your last answer left these parts of the request out of \"setting\" and of every \
             step's \"words\": 「こちらを見ながら」「ゆっくり」. Hand them out too."
        );
        assert_eq!(texts.len(), 3);
    }

    #[test]
    fn the_setting_and_the_timeline_are_sent_apart() {
        let both = Ask {
            setting: "夕方の海辺。カメラは引きで固定。",
            ..ask(&[])
        };
        let content = sent(None, &both)["messages"][1]["content"].clone();
        let texts: Vec<&str> = content
            .as_array()
            .expect("parts")
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect();
        assert_eq!(
            texts[1..],
            [
                "Setting:\n夕方の海辺。カメラは引きで固定。",
                "Timeline:\n猫が振り向く"
            ]
        );
        let alone = Ask {
            setting: "夕方の海辺。",
            instruction: "",
            ..ask(&[])
        };
        let content = sent(None, &alone)["messages"][1]["content"].clone();
        let texts: Vec<&str> = content
            .as_array()
            .expect("parts")
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect();
        assert_eq!(texts[1..], ["Setting:\n夕方の海辺。"], "no timeline");
    }

    #[test]
    fn what_either_the_setting_or_the_timeline_left_out_is_found() {
        let mut written = written(vec![step("The cat turns.", "", 1.0)]);
        written.setting = strings(&["夕方の海辺。"]);
        written.quoted = strings(&["猫が振り向いて、"]);
        assert_eq!(
            written.left_out(
                "夕方の海辺。カメラは引きで固定。",
                "猫が振り向いて、一度だけ鳴く"
            ),
            ["カメラは引きで固定", "一度だけ鳴く"],
            "each part is looked at"
        );
        // the setting is carried by "setting": copied into a step, it became a step
        written.setting.clear();
        written.quoted = strings(&["夕方の海辺。", "猫が振り向いて、"]);
        assert_eq!(
            written.left_out("夕方の海辺。", "猫が振り向いて、"),
            ["夕方の海辺"]
        );
        // a sentence of the timeline about the camera is carried by "setting"
        written.setting = strings(&["カメラが寄る。"]);
        written.quoted = strings(&["猫が振り向く。"]);
        assert!(
            written
                .left_out("", "猫が振り向く。カメラが寄る。")
                .is_empty()
        );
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
        let body = sent(Some("qwen4"), &ask(&sights));
        assert_eq!(body["model"], "qwen4");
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
        assert_eq!(content[9]["text"], "Timeline:\n猫が振り向く", "last");
        let pictures = &body["response_format"]["json_schema"]["schema"]["properties"]["pictures"];
        assert_eq!(
            pictures["required"],
            json!(["<Picture 1>", "<Picture 2>"]),
            "each reference is named under its own tag"
        );
        assert_eq!(pictures["additionalProperties"], false);
    }

    #[test]
    fn what_each_reference_shows_is_read_without_its_tag() {
        let written = read(&parts(&json!({
            "pictures": {
                "<Picture 2>": " the office shown in <Picture 2> ", "<Picture 1>": "the girl",
                "<Picture 3>": "the taxi in <Picture 3>", "<Picture 4>": "<Picture 4>", "<Picture 5>": 5,
                "<Picture 7>": "the one after a gap",
            }
        })))
        .expect("readable");
        assert_eq!(
            written.shows,
            ["the girl", "the office", "the taxi", "", ""],
            "in the pictures' order, up to the first one that is not named"
        );
        let mut none = json!({"steps": [{"does": "It rains."}]});
        assert!(
            read(&reply(&none.to_string()))
                .expect("readable")
                .shows
                .is_empty(),
            "none given"
        );
        none["pictures"] = json!(["the girl"]);
        assert!(
            read(&reply(&none.to_string()))
                .expect("readable")
                .shows
                .is_empty(),
            "not under a tag"
        );
    }

    #[test]
    fn the_parts_are_read_from_the_reply() {
        let written = read(&parts(&json!({
            "scene": " A cat on\na sofa. ",
            "steps": [
                {"words": "猫が振り向き、", "does": " The cat\nturns its head. ", "how": " Its ears follow. ",
                 "seconds": 2, "back": " 猫が振り向きます。 "},
                {"words": "", "does": "", "how": "Nothing to do.", "seconds": 1, "back": "何もしません。"},
                {"words": "「にゃあ」と鳴く", "does": "It says \"にゃあ」", "seconds": "soon"},
            ],
        })))
        .expect("readable");
        assert_eq!(
            written.scene, "A cat on\na sofa.",
            "the paragraph as written"
        );
        assert_eq!(
            written.steps,
            [
                step("The cat turns its head.", "Its ears follow.", 2.0),
                step("It says \"にゃあ\"", "", 0.0),
            ],
            "on one line each, in English quotes; a step that says nothing is left out"
        );
        assert_eq!(written.camera, "A static camera.");
        assert_eq!(written.keeps, "The sofa.");
        assert_eq!(written.sounds, "A soft purr. No speech.");
        assert_eq!(
            written.setting,
            ["ソファの上で"],
            "the user's words the LLM copied into the setting"
        );
        assert_eq!(
            written.quoted,
            ["猫が振り向き、", "「にゃあ」と鳴く"],
            "and into the steps, as it copied them"
        );
    }

    #[test]
    fn text_around_the_json_is_ignored_and_missing_parts_are_empty() {
        let written = read(&reply(
            "```json\n{\"steps\": [{\"does\": \"It rains.\"}]}\n```",
        ))
        .expect("readable");
        assert_eq!(written, self::written(vec![step("It rains.", "", 0.0)]));
    }

    #[test]
    fn a_reply_without_a_step_is_refused() {
        for content in [
            "",
            "   ",
            "I cannot help",
            "{\"scene\": \"A cat.\"}",
            "{\"scene\": \"A cat.\", \"steps\": []}",
            "{\"scene\": \"A cat.\", \"steps\": [{\"does\": \" \", \"how\": \"Slowly.\"}]}",
            "{\"prompt\": \"A cat turns.\"}",
            "{broken",
        ] {
            assert!(read(&reply(content)).is_err(), "accepted {content:?}");
        }
        let error =
            read(&json!({"choices": [{"message": {"content": null}, "finish_reason": "length"}]}))
                .expect_err("no text");
        assert!(error.contains("length"), "{error}");

        let truncated = read(&json!({
            "choices": [{
                "message": {"content": "{\"pictures\":{},\"steps\":[{\"words\":\"猫\",\"does\":\"A cat"},
                "finish_reason": "length"
            }]
        }))
        .expect_err("truncated JSON");
        assert!(
            truncated.contains("finish_reason: length"),
            "truncated JSON should report length limit: {truncated}"
        );
    }

    #[test]
    fn output_token_budget_scales_with_prompt_length() {
        let short = sent(None, &ask(&[]));
        assert_eq!(short["max_tokens"], 4096);

        let long_setting = "あ".repeat(500);
        let long_instruction = "あ".repeat(2000);
        let huge = sent(
            None,
            &Ask {
                setting: &long_setting,
                instruction: &long_instruction,
                seconds: 8,
                ..ask(&[])
            },
        );
        let budget = huge["max_tokens"].as_u64().expect("max_tokens");
        assert!((12288..=16384).contains(&budget), "got {budget}");
    }

    #[test]
    fn words_of_the_request_that_were_handed_to_no_step_are_found() {
        let request = "こちらを見ながら右手を上げつつ、門に向かって5歩走る。\n立ち止まって「また明日」と言う。";
        let all = strings(&[
            "こちらを見ながら右手を上げつつ、",
            "門に向かって5歩走る。",
            "立ち止まって「また明日」と言う。",
        ]);
        assert!(left_out(request, &all).is_empty(), "everything handed out");
        assert_eq!(
            left_out(request, &all[1..]),
            ["こちらを見ながら右手を上げつつ"],
            "as the user wrote it, without the mark that follows"
        );
        assert_eq!(
            left_out(
                request,
                &strings(&["右手を上げつつ、門に向かって5歩走る", "立ち止まって"])
            ),
            ["こちらを見ながら", "「また明日」と言う"],
            "at the start, and at the end"
        );
        assert!(
            left_out(
                request,
                &strings(&[
                    "こちらを見ながら 右手を上げつつ 門に向かって5歩走る",
                    "立ち止まって、また明日、と言う"
                ])
            )
            .is_empty(),
            "marks and spaces do not count"
        );
        assert!(
            left_out(
                "猫が、ゆっくり振り向いてから鳴く",
                &strings(&["猫が、ゆっくり振り向い", "鳴く"])
            )
            .is_empty(),
            "a few letters between two parts are not a part"
        );
        assert_eq!(
            left_out(
                "Walk to the door. Wave twice.",
                &strings(&["Walk to the door."])
            ),
            ["Wave twice"]
        );
        assert_eq!(
            left_out("猫が振り向く", &strings(&["The cat turns", "猫", ""])),
            ["猫が振り向く"],
            "words that are not the request's, and single letters, cover nothing"
        );
        assert!(left_out("", &all).is_empty());
    }

    #[test]
    fn a_tiny_copy_typo_or_ascii_case_in_a_long_quote_does_not_fail_the_whole_block() {
        let setting = "3Dアニメ調のセルシェーディング表現。衣装は濃いグレーの袖口と縁取りがある白いクロップド丈のジップアップパーカー。室内に大音量で鳴る140 BPMのJ-POPダンスミュージック。";
        // Two-character kanji typo ("縁取り" -> "縁立ち") and ASCII case change ("J-POP" -> "J-Pop")
        let copied = "3Dアニメ調のセルシェーディング表現。衣装は濃いグレーの袖口と縁立ちがある白いクロップド丈のジップアップパーカー。室内に大音量で鳴る140 BPMのJ-Popダンスミュージック。";
        assert!(
            left_out(setting, &strings(&[copied])).is_empty(),
            "tiny copy slip in a long quote should not invalidate the whole block"
        );
        // Genuine omission of a clause inside a multi-sentence quote is still caught
        let skipped = "3Dアニメ調のセルシェーディング表現。室内に大音量で鳴る140 BPMのJ-POPダンスミュージック。";
        assert_eq!(
            left_out(setting, &strings(&[skipped])),
            ["衣装は濃いグレーの袖口と縁取りがある白いクロップド丈のジップアップパーカー"],
            "a genuinely omitted sentence is still reported"
        );
        // Dropping a 6+ char phrase from the middle of a single clause is still caught
        let clause = "左足を軸に踏み込みながら右脚を大きく振り上げてハイキックを決める。";
        let truncated_mid = "左足を軸に踏み込みながらハイキックを決める。";
        let missed = left_out(clause, &strings(&[truncated_mid]));
        assert!(
            missed
                .iter()
                .any(|part| part.contains("右脚を大きく振り上げて")),
            "omitted middle phrase inside a clause must still be reported: {missed:?}"
        );
    }

    #[test]
    fn an_answer_that_leaves_parts_out_is_turned_down_with_them() {
        assert_eq!(
            unfinished(&strings(&["ゆっくりと", "一度だけ鳴く"])),
            "prompt に入らなかった部分: 「ゆっくりと」「一度だけ鳴く」"
        );
    }

    #[test]
    fn the_prompt_is_put_together_from_the_parts_and_rules_music_out() {
        let written = Written {
            scene: "Anime style. A girl stands in an office.".into(),
            camera: "One continuous shot.".into(),
            keeps: "Her face and outfit.".into(),
            sounds: "Footsteps.".into(),
            quoted: vec!["「またね」と言う".into()],
            ..written(vec![
                step(
                    "She walks three steps toward the camera.",
                    "Her arms swing.",
                    3.0,
                ),
                step("She says \"またね\"", "", 1.0),
                step(
                    "She waves until the door has closed",
                    "Her hand swings.",
                    4.0,
                ),
            ])
        };
        assert_eq!(
            written.prompt(8),
            "integrated_multimodal_description: [Shot 1] Anime style. A girl stands in an office. \
             One continuous shot. She walks three steps toward the camera. Her arms swing. \
             She (S1) says: <d>[Japanese] またね</d> She waves until the door has closed. \
             Her hand swings. Preserving her face and outfit.\n\
             \n\
             overall_soundscape: Footsteps.\n\
             \n\
             non_diegetic_music: N/A",
            "official base-en 3-section prompt in the user's order, with <d> dialogue and N/A music"
        );
    }

    #[test]
    fn a_video_of_one_second_is_announced_as_one_second() {
        let short = Ask {
            seconds: 1,
            ..ask(&[])
        };
        assert_eq!(
            sent(None, &short)["messages"][1]["content"][0]["text"],
            "Length of the video: 1 second. Frame: 16:9, landscape."
        );
    }

    #[test]
    fn the_steps_of_one_second_each_keep_a_line_with_a_length() {
        assert_eq!(spans(&[1.0], 1), [(0, 10)]);
        assert_eq!(
            spans(&[0.5, 0.5, 0.5, 0.5], 1),
            [(0, 3), (3, 5), (5, 8), (8, 10)],
            "squeezed"
        );
        let many = spans(&[3.0, 0.0, 1.0, 1.0, 0.5, 2.0, 0.5, 0.5, 1.0, 1.0], 1);
        assert_eq!(many.len(), 10);
        assert!(
            many.iter().all(|(start, end)| end - start == 1),
            "ten steps: a tenth of a second each: {many:?}"
        );
        assert_eq!(
            written(vec![
                step("It blinks.", "", 0.4),
                step("It looks up.", "", 0.6)
            ])
            .prompt(1),
            "integrated_multimodal_description: [Shot 1] The camera holds a static shot. It blinks. It looks up.\n\
             \n\
             overall_soundscape: N/A\n\
             \n\
             non_diegetic_music: N/A"
        );
    }

    #[test]
    fn parts_the_llm_left_empty_do_not_leave_empty_lines() {
        assert_eq!(
            written(vec![step("It rains.", "", 0.0)]).prompt(5),
            "integrated_multimodal_description: [Shot 1] The camera holds a static shot. It rains.\n\
             \n\
             overall_soundscape: N/A\n\
             \n\
             non_diegetic_music: N/A"
        );
    }

    #[test]
    fn the_steps_share_the_whole_length_of_the_video() {
        // tenths of a second
        assert_eq!(spans(&[5.0], 5), [(0, 50)]);
        assert_eq!(spans(&[3.0, 1.0, 4.0], 8), [(0, 30), (30, 40), (40, 80)]);
        assert_eq!(
            spans(&[1.0, 1.0, 2.0], 8),
            [(0, 20), (20, 40), (40, 80)],
            "stretched: the LLM's seconds ended before the video"
        );
        assert_eq!(
            spans(&[6.0, 6.0], 3),
            [(0, 15), (15, 30)],
            "squeezed: they ran past its end"
        );
        assert_eq!(spans(&[1.0, 1.0, 1.0], 5), [(0, 17), (17, 33), (33, 50)]);
        assert!(spans(&[], 5).is_empty());
    }

    #[test]
    fn a_step_the_llm_gave_no_time_still_gets_some() {
        assert_eq!(
            spans(&[2.5, 2.5, 1.5, 1.5, 0.0], 8),
            [(0, 24), (24, 47), (47, 61), (61, 75), (75, 80)],
            "half a second of the LLM's time"
        );
        assert_eq!(
            spans(&[0.0, -3.0, f64::NAN], 6),
            [(0, 20), (20, 40), (40, 60)],
            "no usable time at all: equal shares"
        );
        let crowded = spans(&[1000.0, 0.0, 0.0], 3);
        assert_eq!(crowded.last(), Some(&(29, 30)), "{crowded:?}");
        assert!(
            crowded.iter().all(|(start, end)| start < end),
            "no line of no length: {crowded:?}"
        );
    }

    #[test]
    fn reference_pictures_the_prompt_forgot_are_introduced_at_the_top() {
        let shows = ["the girl".to_owned(), "the office".to_owned()];
        assert_eq!(with_tags("A cat.", 0, &[]), "A cat.");
        let named = "The girl is the character shown in <Picture 1>.";
        assert_eq!(with_tags(named, 1, &shows), named, "already named");
        assert_eq!(
            with_tags(named, 2, &shows),
            format!("The office looks as shown in <Picture 2>.\n\n{named}"),
            "by what the picture shows"
        );
        assert_eq!(
            with_tags("A cat.", 3, &["the girl".to_owned(), String::new()]),
            "The girl looks as shown in <Picture 1>. The look of the subject follows <Picture 2>. \
             The look of the subject follows <Picture 3>.\n\nA cat.",
            "a picture the LLM did not describe"
        );
    }

    #[test]
    fn redundant_how_paraphrases_are_omitted_while_new_physical_details_stay() {
        assert!(is_redundant_detail(
            "The cat turns its head.",
            "The cat turns its head."
        ));
        assert!(is_redundant_detail(
            "The white cat turns its head to look at the camera.",
            "The white cat turns its head toward the camera."
        ));
        assert!(is_redundant_detail(
            "A boy stands up from the chair, raises his right hand, and says \"おはよう\".",
            "He stands up from the chair and raises his right hand."
        ));
        assert!(!is_redundant_detail(
            "The cat turns its head.",
            "Its ears follow."
        ));
        assert!(!is_redundant_detail(
            "She walks three steps toward the camera.",
            "Her arms swing."
        ));

        let prompt = written(vec![
            step(
                "The white cat turns its head to look at the camera.",
                "The white cat turns its head toward the camera.",
                2.5,
            ),
            step("It steps forward.", "Its tail stays upright.", 2.5),
        ])
        .prompt(5);
        assert!(
            prompt
                .contains("The white cat turns its head to look at the camera. It steps forward."),
            "redundant paraphrase should be dropped:\n{prompt}"
        );
        assert!(
            prompt.contains("It steps forward. Its tail stays upright."),
            "distinct physical detail should stay:\n{prompt}"
        );
    }

    #[test]
    fn refmod_hints_inject_visual_context_without_affecting_left_out() {
        let hints = vec![
            (
                "miyamai_moka".to_owned(),
                "2D anime girl with white hair, twin-cat choker, and dark jacket.".to_owned(),
            ),
            ("empty_desc".to_owned(), "   ".to_owned()),
        ];
        let req = Ask {
            refmod_hints: &hints,
            ..ask(&[])
        };
        let body = sent(None, &req);
        let texts: Vec<&str> = body["messages"][1]["content"]
            .as_array()
            .expect("parts")
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect();
        assert!(
            texts.iter().any(|t| t.contains("Active RefMod")
                && t.contains("miyamai_moka")
                && t.contains("twin-cat choker")
                && !t.contains("empty_desc")),
            "expected non-empty refmod hint block, got {texts:?}"
        );
        let sights = vec![Sight {
            role: Role::Reference(1),
            data_url: "data:image/jpeg;base64,abc".into(),
        }];
        let desc_body =
            serde_json::to_value(describe_refmod_body(Some("qwen4"), "miyamai_moka", &sights))
                .expect("json");
        assert_eq!(
            desc_body["response_format"]["json_schema"]["name"],
            "refmod_description"
        );
        let reply = json!({
            "choices": [{"message": {"content": r#"{"description": "Anime girl with dark jacket and twin-cat choker."}"#}}]
        });
        assert_eq!(
            read_refmod_description(&reply).expect("desc"),
            "Anime girl with dark jacket and twin-cat choker."
        );
        let tr_body = serde_json::to_value(translate_refmod_description_body(
            Some("qwen4"),
            "銀髪ボブ、青い目、黒いジャケット",
            None,
            Some("miyamai_moka"),
        ))
        .expect("json");
        assert_eq!(
            tr_body["response_format"]["json_schema"]["name"],
            "refmod_translation"
        );
        let tr_text = tr_body["messages"][1]["content"].as_str().expect("text");
        assert!(tr_text.contains("銀髪ボブ、青い目、黒いジャケット"));
        assert!(tr_text.contains("miyamai_moka"));

        // Iterative refinement includes both current English summary and Japanese revision note.
        let refine_body = serde_json::to_value(translate_refmod_description_body(
            Some("qwen4"),
            "背景の描写を消して、銀髪ボブに統一して",
            Some("2D anime girl with white hair standing in a forest."),
            Some("miyamai_moka"),
        ))
        .expect("json");
        let refine_text = refine_body["messages"][1]["content"]
            .as_str()
            .expect("refine text");
        assert!(refine_text.contains("2D anime girl with white hair standing in a forest."));
        assert!(refine_text.contains("背景の描写を消して、銀髪ボブに統一して"));

        // Summary reader returns both English description and optional Japanese confirmation.
        let reply_with_ja = json!({
            "choices": [{"message": {"content": r#"{"description": "2D anime girl with silver bob hair.", "ja": "銀髪ボブの2Dアニメ調の少女。"}"#}}]
        });
        let summary = read_refmod_summary(&reply_with_ja).expect("summary");
        assert_eq!(summary.description, "2D anime girl with silver bob hair.");
        assert_eq!(summary.ja, "銀髪ボブの2Dアニメ調の少女。");
        let fallback_summary = read_refmod_summary(&reply).expect("fallback summary");
        assert_eq!(fallback_summary.ja, "");
    }

    #[test]
    fn auto_seconds_adds_enum_schema_and_picks_without_cutting_motion_short() {
        let allowed = [1, 3, 5, 8, 15];
        let req = Ask {
            allowed_seconds: &allowed,
            ..ask(&[])
        };
        let raw = serde_json::to_string(&body(Some("qwen4"), &req)).expect("json");
        let val: Value = serde_json::from_str(&raw).expect("value");
        assert!(
            val["messages"][1]["content"][0]["text"]
                .as_str()
                .expect("header")
                .contains("[1, 3, 5, 8, 15]")
        );
        assert_eq!(
            val["response_format"]["json_schema"]["schema"]["properties"]["recommended_seconds"]["enum"],
            json!([1, 3, 5, 8, 15])
        );
        named_in_order(
            &raw[raw.find("\"schema\":").expect("schema")..],
            &["steps", "recommended_seconds", "camera", "keeps", "sounds"],
        );

        let reply = json!({
            "choices": [{"message": {"content": json!({
                "pictures": {},
                "setting": [],
                "scene": "A cat turns.",
                "steps": [
                    {"words": "猫が振り向く", "does": "The cat turns.", "how": "Slowly.", "seconds": 2.4, "back": "猫が振り向く"}
                ],
                "recommended_seconds": 3,
                "camera": "Static.",
                "keeps": "Same cat.",
                "sounds": "None."
            }).to_string()}}]
        });
        let parsed = read(&reply).expect("read");
        assert_eq!(parsed.recommended_seconds, Some(3));
        assert_eq!(
            pick_auto_seconds(parsed.recommended_seconds, &parsed.steps, &allowed, 5),
            3
        );
        // Falls back to snapping step sum up when recommended_seconds is absent or out of allowed.
        let long_steps = vec![step("A", "", 2.5), step("B", "", 3.5)];
        assert_eq!(pick_auto_seconds(None, &long_steps, &allowed, 5), 8);
        assert_eq!(pick_auto_seconds(Some(99), &long_steps, &allowed, 5), 8);
        // Slight 0.1s overrun fits within 5s without jumping unnecessarily to 8s.
        let snug_steps = vec![step("A", "", 5.1)];
        assert_eq!(pick_auto_seconds(None, &snug_steps, &allowed, 5), 5);
        // Very long actions clamp to max allowed option.
        let huge_steps = vec![step("A", "", 30.0)];
        assert_eq!(pick_auto_seconds(None, &huge_steps, &allowed, 5), 15);
    }

    #[test]
    fn translate_cue_builds_strict_schema_and_normalizes_reply() {
        let with_ctx = serde_json::to_value(translate_cue_body(
            None,
            "カメラを見てニコッと微笑む",
            Some("A silver-haired girl dances on stage."),
        ))
        .expect("JSON");
        assert_eq!(
            with_ctx["response_format"]["json_schema"]["name"],
            "timeline_cue"
        );
        assert_eq!(
            with_ctx["response_format"]["json_schema"]["schema"]["required"],
            json!(["cue"])
        );
        assert_eq!(with_ctx["chat_template_kwargs"]["enable_thinking"], false);
        let user_msg = with_ctx["messages"][1]["content"].as_str().expect("str");
        assert!(user_msg.contains("A silver-haired girl dances on stage."));
        assert!(user_msg.contains("カメラを見てニコッと微笑む"));

        let no_ctx =
            serde_json::to_value(translate_cue_body(Some("qwen4"), "右手を振る", Some("   ")))
                .expect("JSON");
        assert_eq!(no_ctx["model"], "qwen4");
        let user_no_ctx = no_ctx["messages"][1]["content"].as_str().expect("str");
        assert!(!user_no_ctx.contains("Context:"));
        assert!(user_no_ctx.contains("右手を振る"));

        let ok = read_translated_cue(&reply(
            &json!({"cue": " She smiles at the camera\nand says 「ありがとう！」 "}).to_string(),
        ))
        .expect("cue");
        assert_eq!(ok, "She smiles at the camera and says \"ありがとう！\"");

        assert!(
            read_translated_cue(&reply(&json!({"cue": "   "}).to_string())).is_err(),
            "empty cue is refused"
        );
    }

    #[test]
    fn speech_hint_formats_timing_speaker_and_line_and_injects_into_body() {
        let hint = format_speech_hint(Some("Aoi"), Some("こんにちは！"), 0.5, 3.2);
        assert!(hint.contains("0.50s to 3.70s"));
        assert!(hint.contains("Speaker voice: Aoi."));
        assert!(hint.contains("Spoken words: \"こんにちは！\"."));
        let mut ask = ask(&[]);
        ask.speech_hint = Some(&hint);
        let built = serde_json::to_value(body(None, &ask)).expect("JSON");
        let parts = built["messages"][1]["content"].as_array().expect("parts");
        assert!(
            parts
                .iter()
                .any(|p| p["text"].as_str().is_some_and(|t| t.contains("lip-sync")))
        );
    }

    #[test]
    fn window_prompts_slice_multi_step_timeline_across_context_windows() {
        let written = Written {
            scene: "A sunlit cafe.".into(),
            steps: vec![
                Step {
                    does: "She picks up a steaming coffee mug.".into(),
                    how: "With both hands gently.".into(),
                    seconds: 4.0,
                },
                Step {
                    does: "She takes a slow sip by the window.".into(),
                    how: "Closing her eyes warmly.".into(),
                    seconds: 4.0,
                },
                Step {
                    does: "She sets the mug down and waves outside.".into(),
                    how: "Turning toward the street.".into(),
                    seconds: 4.0,
                },
                Step {
                    does: "She leans back and laughs softly.".into(),
                    how: "Sunlight catches her hair.".into(),
                    seconds: 3.0,
                },
            ],
            camera: "Smooth tracking shot.".into(),
            keeps: "Consistent warm morning light.".into(),
            sounds: "Soft cafe murmur.".into(),
            shows: Vec::new(),
            setting: Vec::new(),
            quoted: Vec::new(),
            recommended_seconds: None,
        };
        let spec = PromptSpec::default();
        assert!(written.window_prompts_for(15.0, &spec, 1).is_empty());

        let windows = written.window_prompts_for(15.0, &spec, 4);
        assert_eq!(windows.len(), 4);
        assert!(windows[0].contains("picks up a steaming coffee mug"));
        assert!(!windows[0].contains("laughs softly"));
        assert!(windows[1].contains("takes a slow sip"));
        assert!(windows[2].contains("waves outside"));
        assert!(windows[3].contains("laughs softly"));
        assert!(!windows[3].contains("picks up a steaming coffee mug"));

        // Single-step timelines do not split into redundant identical conditionings
        let single_step = Written {
            steps: vec![written.steps[0].clone()],
            ..written
        };
        assert!(single_step.window_prompts_for(15.0, &spec, 4).is_empty());
    }

    #[test]
    fn all_llm_request_bodies_disable_thinking_without_conflicting_reasoning_effort() {
        let sights = [Sight {
            role: Role::Reference(1),
            data_url: "data:image/jpeg;base64,abc".into(),
        }];
        let setting_req = SettingAsk {
            setting: "明るいスタジオ。",
            opening: "少女が立つ。",
            seconds: 5,
            auto_seconds: false,
            shape: Shape::Wide,
            background: Background::Scene,
            sights: &sights,
            prior: None,
            seed: 1,
            missed: &[],
            refmod_hints: &[],
        };
        let section_ctx = SectionContext::default();
        let section_req = SectionAsk {
            instruction: "少女が手を振る。",
            section_index: 1,
            section_total: 1,
            section_timing: SectionTiming {
                seconds: 5,
                explicit: false,
            },
            total_seconds: 5,
            auto_seconds: false,
            shape: Shape::Wide,
            background: Background::Scene,
            last_frame: None,
            context: &section_ctx,
            seed: 1,
            missed: &[],
        };
        let bodies = [
            ("video_prompt", body(Some("qwen4"), &ask(&sights))),
            ("video_setting", setting_body(Some("qwen4"), &setting_req)),
            ("video_section", section_body(Some("qwen4"), &section_req)),
            (
                "refmod_description",
                describe_refmod_body(Some("qwen4"), "moka", &sights),
            ),
            (
                "refmod_translation",
                translate_refmod_description_body(Some("qwen4"), "銀髪ボブ", None, Some("moka")),
            ),
            (
                "timeline_cue",
                translate_cue_body(Some("qwen4"), "右手を振る", None),
            ),
        ];
        for (name, req) in bodies {
            let val = serde_json::to_value(req).expect("JSON");
            assert_eq!(
                val["chat_template_kwargs"]["enable_thinking"],
                json!(false),
                "{name} must disable thinking via chat_template_kwargs"
            );
            assert!(
                val.get("reasoning_effort").is_none(),
                "{name} must not emit reasoning_effort alongside enable_thinking"
            );
            assert!(
                val["chat_template_kwargs"]
                    .get("reasoning_effort")
                    .is_none(),
                "{name} must not mix reasoning_effort into chat_template_kwargs"
            );
        }
    }
}
