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
    "says", "say", "shouts", "shout", "whispers", "whisper", "asks", "ask", "replies", "reply",
    "exclaims", "exclaim", "murmurs", "murmur", "mutters", "mutter", "sings", "sing", "yells",
    "yell", "screams", "scream", "calls", "cries", "speaks", "speak",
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

fn has_speaker_id(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes
        .windows(3)
        .any(|w| w[0] == b'(' && w[1] == b'S' && w[2].is_ascii_digit() && w[2] != b'0')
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

/// Finds the byte span `(start, end)` of the last whole-word speech verb in `prefix` within the
/// current sentence.
fn find_speech_verb(prefix: &str) -> Option<(usize, usize)> {
    let sentence_start = prefix.rfind(['.', '!', '?']).map_or(0, |pos| pos + 1);
    let clause = &prefix[sentence_start..];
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
    best.map(|(s, e)| (sentence_start + s, sentence_start + e))
}

fn contains_surface_noun(prefix: &str) -> bool {
    let sentence_start = prefix.rfind(['.', '!', '?']).map_or(0, |pos| pos + 1);
    let lower = prefix[sentence_start..].to_ascii_lowercase();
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

/// Inserts `(S1)` right before `verb_start` in `prefix` when no speaker ID is present yet.
fn ensure_speaker_id(prefix: &str, verb_start: usize) -> String {
    if has_speaker_id(prefix) {
        return prefix.to_owned();
    }
    let before = prefix[..verb_start].trim_end();
    let after = &prefix[verb_start..];
    if before.is_empty() {
        prefix.to_owned()
    } else {
        format!("{before} (S1) {after}")
    }
}

/// Normalizes all existing `<d>...</d>` tags inside `text` and ensures a speaker ID `(S1)`.
fn normalize_existing_d_tags(text: &str, prefer_japanese_cjk: bool) -> String {
    let mut out = String::with_capacity(text.len() + 24);
    let mut rest = text;
    let mut first_d = true;
    while let Some(open) = rest.find("<d>") {
        let before = &rest[..open];
        let after_open = &rest[open + 3..];
        let Some(close) = after_open.find("</d>") else {
            out.push_str(rest);
            return out;
        };
        if first_d {
            if !has_speaker_id(before)
                && let Some((verb_start, _)) = find_speech_verb(before)
            {
                out.push_str(&ensure_speaker_id(before, verb_start));
            } else {
                out.push_str(before);
            }
            first_d = false;
        } else {
            out.push_str(before);
        }
        let cleaned = clean_d_inner(&after_open[..close], prefer_japanese_cjk);
        let _ = write!(out, "<d>{cleaned}</d>");
        rest = &after_open[close + 4..];
    }
    out.push_str(rest);
    out
}

/// Normalizes spoken dialogue in one step sentence into `MiniMax` H3 `<d>[Language] ...</d>`
/// tokens with a speaker ID `(S1)` while leaving visible on-screen text in double quotes intact.
#[must_use]
pub(crate) fn normalize_dialogue(text: &str, prefer_japanese_cjk: bool) -> String {
    if text.contains("<d>") {
        return normalize_existing_d_tags(text, prefer_japanese_cjk);
    }
    let Some(open_quote) = text.find('"') else {
        return text.to_owned();
    };
    let after_open = &text[open_quote + 1..];
    let Some(rel_close) = after_open.find('"') else {
        return text.to_owned();
    };
    let prefix = &text[..open_quote];
    let quoted_text = after_open[..rel_close].trim();
    let tail = &after_open[rel_close + 1..];
    if quoted_text.is_empty() || contains_surface_noun(prefix) {
        return text.to_owned();
    }
    let Some((verb_start, verb_end)) = find_speech_verb(prefix) else {
        return text.to_owned();
    };
    // Guard against linking an unrelated verb far earlier in the sentence.
    let between = prefix[verb_end..].trim();
    if between.chars().count() > 64 || between.contains(['.', '!', '?']) {
        return text.to_owned();
    }
    let lang = detect_dialogue_language(quoted_text, prefer_japanese_cjk);
    let prefix_with_speaker = ensure_speaker_id(prefix, verb_start);
    let trimmed_prefix = prefix_with_speaker.trim_end();
    let has_punct_sep = trimmed_prefix.ends_with([':', ',']);
    let tail_trimmed = tail.trim_start();
    let ends_sentence = tail_trimmed.is_empty() || tail_trimmed == ".";
    let mut out = String::with_capacity(text.len() + 32);
    out.push_str(trimmed_prefix);
    if has_punct_sep {
        out.push(' ');
    } else if ends_sentence {
        out.push_str(": ");
    } else {
        out.push(' ');
    }
    let _ = write!(out, "<d>[{lang}] {quoted_text}</d>");
    if !ends_sentence {
        out.push_str(tail);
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

fn format_step_text(step: &Step, prefer_japanese_cjk: bool) -> String {
    let does = normalize_dialogue(&step.does, prefer_japanese_cjk);
    let base = sentence(&does);
    if step.how.is_empty() || is_redundant_detail(&step.does, &step.how) {
        base
    } else {
        let how = normalize_dialogue(&step.how, prefer_japanese_cjk);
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

fn strip_no_speech(sounds: &str) -> String {
    let mut kept = Vec::new();
    for raw in sounds.split('.') {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("no speech") {
            continue;
        }
        kept.push(sentence(trimmed));
    }
    kept.join(" ")
}

fn build_soundscape(raw_sounds: &str, has_dialogue: bool, ref_audio_count: usize) -> String {
    let base = if has_dialogue {
        strip_no_speech(raw_sounds)
    } else {
        raw_sounds.trim().to_owned()
    };
    let mut parts = Vec::new();
    let is_na = base.trim_end_matches('.').eq_ignore_ascii_case("n/a");
    if !base.is_empty() && !is_na {
        parts.push(sentence(&base));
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

/// Builds the chronological `[Shot 1] ... [Shot N] ...` step sentences and returns
/// `(shots_vec, has_dialogue)`. `shots_vec[0]` holds sentences for `[Shot 1]` (not prefixed by
/// `[Shot 1]`); subsequent entries are complete `[Shot K] At MM:SS.mmm, ...` strings.
fn build_shots(steps: &[(&Step, u32, u32)], prefer_japanese_cjk: bool) -> (Vec<String>, bool) {
    let mut shots: Vec<Vec<String>> = vec![Vec::new()];
    let mut has_dialogue = false;
    for (idx, &(step, start, _end)) in steps.iter().enumerate() {
        let text = format_step_text(step, prefer_japanese_cjk);
        if text.contains("<d>") {
            has_dialogue = true;
        }
        if idx > 0 && is_shot_cut(&step.does) {
            let shot_num = shots.len() + 1;
            let ts = shot_timestamp(start);
            let cut_line = format!("[Shot {shot_num}] At {ts}, {}", lower_first(&text));
            shots.push(vec![cut_line]);
        } else if let Some(current) = shots.last_mut() {
            current.push(text);
        }
    }
    let joined = shots.into_iter().map(|parts| parts.join(" ")).collect();
    (joined, has_dialogue)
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
    let (mut shots, has_dialogue) = build_shots(steps, prefer_japanese_cjk);
    let shot_count = shots.len().max(1);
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

    // Add landing anchor to the final shot for FL2VA / L2VA when not already mentioned.
    let all_steps_text = shots.join(" ");
    match (spec.has_first, spec.has_last) {
        (true, true) if !all_steps_text.contains("Picture 2") => {
            if let Some(last) = shots.last_mut() {
                last.push_str(" By the end of the shot, the subject and framing settle into the pose, spacing, and composition established by Picture 2.");
            }
        }
        (false, true) if !all_steps_text.contains("<Picture 1>") => {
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
        build_soundscape(&written.sounds, has_dialogue, 0)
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
    let (mut shots, has_dialogue) = build_shots(steps, prefer_japanese_cjk);
    for shot in &mut shots {
        *shot = rewrite_picture_tags(shot, &subjects);
    }
    let shot_count = shots.len().max(1);
    let rewritten_scene = rewrite_picture_tags(scene.trim(), &subjects);
    let soundscape = format!(
        "overall_soundscape: {}",
        build_soundscape(
            &written.sounds,
            has_dialogue,
            spec.ref_video_audio_sources.len(),
        )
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
    fn chain_prompts_for_base_mode_assigns_i2va_t2va_l2va_per_clip() {
        let written = Written {
            scene: "Anime style. A girl stands on a stage.".into(),
            camera: "The camera holds a static shot.".into(),
            keeps: "Her face and stage outfit remain unchanged.".into(),
            sounds: "Crisp footsteps.".into(),
            ..sample_written(vec![
                step("She waves at the camera.", "", 5.0),
                step("She spins around quickly.", "", 5.0),
                step("She strikes a finishing pose.", "", 5.0),
            ])
        };
        let clips = written.chain_prompts_for(
            3,
            15,
            &PromptSpec {
                has_first: true,
                has_last: true,
                ..Default::default()
            },
        );
        assert_eq!(clips.len(), 3);
        assert!(
            clips[0].starts_with("For the target video, at 0.00 seconds into the target video, <Picture 1> (from [Shot 1]) is fully referenced."),
            "clip 1 is I2VA:\n{}",
            clips[0]
        );
        assert!(
            clips[1].starts_with("integrated_multimodal_description: [Shot 1] "),
            "clip 2 is T2VA (no alignment header):\n{}",
            clips[1]
        );
        assert!(
            clips[1].contains("Continuing seamlessly in the same shot from the previous motion.")
        );
        assert!(
            clips[2].starts_with("How the reference pictures align with the target video — <Picture 1> (from [Shot 1]) aligns with the 5.88-second mark of the target video."),
            "clip 3 is L2VA at 5.88s:\n{}",
            clips[2]
        );
        assert!(
            clips[2].contains("Continuing seamlessly in the same shot from the previous motion.")
        );
    }

    #[test]
    fn ref2va_chain_prompts_keeps_six_section_format_on_every_clip() {
        let written = Written {
            scene: "Anime style. The girl shown in <Picture 1> stands on a stage.".into(),
            keeps: "Her face and outfit remain unchanged.".into(),
            sounds: "Crisp footsteps.".into(),
            shows: vec!["the girl".into()],
            ..sample_written(vec![
                step("She waves.", "", 5.0),
                step("She spins.", "", 5.0),
                step("She bows.", "", 5.0),
            ])
        };
        let clips = written.chain_prompts_for(
            3,
            15,
            &PromptSpec {
                has_first: true,
                has_last: true,
                ref_images: 1,
                ref_videos: 0,
                ref_video_audio_sources: Vec::new(),
            },
        );
        assert_eq!(clips.len(), 3);
        for (i, clip) in clips.iter().enumerate() {
            assert!(
                clip.starts_with("subject_definitions:\n<Subject 1> is the girl in <Picture 1>."),
                "clip {} stays in ref-en format:\n{clip}",
                i + 1
            );
            assert!(
                !clip.contains("How the reference pictures align"),
                "clip {} must not emit FL2VA/L2VA alignment header:\n{clip}",
                i + 1
            );
        }
        assert!(clips[1].contains("Continuing seamlessly"));
        assert!(clips[2].contains("Continuing seamlessly"));
    }
}
