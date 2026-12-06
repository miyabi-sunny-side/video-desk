//! Splitting long Japanese video requests into manageable sections so the LLM translates one
//! short clip-sized chunk at a time without discarding already-passing parts on retry.
use super::{
    Ask, LEAST_LEFT_OUT, Role, STILL_CAMERA, Sight, Step, Written, answer, brief, copies, english,
    format_refmod_hints, left_out, quoted, says, sentence, shows, step, tag,
};
use crate::{
    depict::{Body, object, token_budget},
    job::Background,
    shot::Shape,
    tags::Tags,
};
use serde_json::{Value, json, value::RawValue};

/// What the LLM is told when translating one chunk of a long Setting.
pub const SETTING_SYSTEM: &str = include_str!("../rewrite_setting_system.txt");
/// What the LLM is told when translating one sequential section of a long Timeline.
pub const SECTION_SYSTEM: &str = include_str!("../rewrite_section_system.txt");

/// Longest setting or timeline (in chars) sent in a single unsplit call.
pub const SECTION_THRESHOLD_CHARS: usize = 280;
/// Target size (in chars) of each section when splitting a long setting or timeline.
pub const SECTION_TARGET_CHARS: usize = 220;
/// Maximum combined setting + first section length before splitting setting into its own call.
pub const COMBINED_INITIAL_MAX_CHARS: usize = SECTION_THRESHOLD_CHARS + 100;
/// Smallest chunk size (in chars) eligible for adaptive bisection after missed-word retries.
pub const SUBSPLIT_MIN_CHARS: usize = 80;
/// Maximum recursive bisection depth for a single section (e.g. 280 -> 140 -> 70 chars).
pub const MAX_SUBSPLIT_DEPTH: usize = 2;

/// Whether a video request fits in a single unsplit LLM call.
#[must_use]
pub fn fits_single_call(ask: &Ask<'_>) -> bool {
    let setting = ask.setting.trim().chars().count();
    let timeline = ask.instruction.trim().chars().count();
    setting <= SECTION_THRESHOLD_CHARS
        && timeline <= SECTION_THRESHOLD_CHARS
        && setting + timeline <= COMBINED_INITIAL_MAX_CHARS
}

/// Plans section slices for `text`: returns empty for blank input, one slice when within
/// [`SECTION_THRESHOLD_CHARS`], or balanced sections around [`SECTION_TARGET_CHARS`].
#[must_use]
pub fn plan_sections(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.chars().count() <= SECTION_THRESHOLD_CHARS {
        return vec![trimmed.to_owned()];
    }
    split_sections(trimmed, SECTION_TARGET_CHARS)
}

/// Splits `text` into sections around `target_chars` on natural paragraph, line, sentence, or
/// clause boundaries without dropping any non-whitespace character.
#[must_use]
pub fn split_sections(text: &str, target_chars: usize) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let target = target_chars.max(1);
    if trimmed.chars().count() <= target {
        return vec![trimmed.to_owned()];
    }
    let atoms = collect_atoms(trimmed, target);
    pack_atoms(trimmed, &atoms, target)
}

/// Splits `text` into two balanced halves on the best natural boundary near the middle, or
/// returns `None` when `text` is shorter than [`SUBSPLIT_MIN_CHARS`] or has no clean split point.
#[must_use]
pub fn bisect_section(text: &str) -> Option<(String, String)> {
    let trimmed = text.trim();
    let total = trimmed.chars().count();
    if total < SUBSPLIT_MIN_CHARS {
        return None;
    }
    let mid = total / 2;
    let end = trimmed.len();
    let levels = [
        split_paragraphs(trimmed),
        split_lines(trimmed, 0, end),
        split_delimited(trimmed, 0, end, &['。', '！', '？', '.', '!', '?'], true),
        split_delimited(trimmed, 0, end, &['、', '，', ','], false),
    ];
    for units in levels {
        if units.len() < 2 {
            continue;
        }
        if let Some(cut) = best_midpoint_cut(trimmed, &units, mid) {
            let left = trimmed[..cut].trim();
            let right = trimmed[cut..].trim();
            if is_valid_half(left) && is_valid_half(right) {
                return Some((left.to_owned(), right.to_owned()));
            }
        }
    }
    None
}

fn is_valid_half(piece: &str) -> bool {
    piece.chars().count() >= 15 && piece.chars().filter(|&ch| says(ch)).count() >= LEAST_LEFT_OUT
}

fn best_midpoint_cut(text: &str, units: &[(usize, usize)], mid: usize) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;
    for pair in units.windows(2) {
        let cut = pair[0].1;
        let left = text[..cut].trim();
        let right = text[cut..].trim();
        if !is_valid_half(left) || !is_valid_half(right) {
            continue;
        }
        let dist = left.chars().count().abs_diff(mid);
        if best.is_none_or(|(best_dist, _)| dist < best_dist) {
            best = Some((dist, cut));
        }
    }
    best.map(|(_, cut)| cut)
}

fn trim_span(text: &str, mut lo: usize, mut hi: usize) -> Option<(usize, usize)> {
    while lo < hi {
        let Some(ch) = text[lo..hi].chars().next() else {
            break;
        };
        if !ch.is_whitespace() {
            break;
        }
        lo += ch.len_utf8();
    }
    while lo < hi {
        let Some(ch) = text[lo..hi].chars().next_back() else {
            break;
        };
        if !ch.is_whitespace() {
            break;
        }
        hi -= ch.len_utf8();
    }
    (lo < hi).then_some((lo, hi))
}

fn is_heading_line(line: &str) -> bool {
    let trimmed = line.trim();
    let len = trimmed.chars().count();
    if len == 0 || len > 48 || trimmed.ends_with(['。', '！', '？', '.', '!', '?']) {
        return false;
    }
    trimmed.ends_with([':', '：', '】', ']', '］', '）', ')'])
        || trimmed.starts_with(['#', '■', '◆', '●', '【', '['])
        || (len <= 32 && explicit_span_seconds(trimmed).is_some())
}

fn attach_headings(text: &str, raw: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let (lo, mut hi) = raw[i];
        while i + 1 < raw.len() && is_heading_line(&text[lo..hi]) {
            i += 1;
            hi = raw[i].1;
        }
        merged.push((lo, hi));
        i += 1;
    }
    merged
}

fn split_paragraphs(text: &str) -> Vec<(usize, usize)> {
    let mut raw = Vec::new();
    let mut start: Option<usize> = None;
    let mut end = 0_usize;
    let mut pos = 0_usize;
    for segment in text.split_inclusive('\n') {
        let seg_end = pos + segment.len();
        if segment.trim().is_empty() {
            if let Some(lo) = start.take()
                && let Some(span) = trim_span(text, lo, end)
            {
                raw.push(span);
            }
        } else {
            if start.is_none() {
                start = Some(pos);
            }
            end = seg_end;
        }
        pos = seg_end;
    }
    if let Some(lo) = start
        && let Some(span) = trim_span(text, lo, end)
    {
        raw.push(span);
    }
    attach_headings(text, &raw)
}

fn split_lines(text: &str, lo: usize, hi: usize) -> Vec<(usize, usize)> {
    let mut raw = Vec::new();
    let mut pos = lo;
    for segment in text[lo..hi].split_inclusive('\n') {
        let seg_end = pos + segment.len();
        if let Some(span) = trim_span(text, pos, seg_end) {
            raw.push(span);
        }
        pos = seg_end;
    }
    attach_headings(text, &raw)
}

fn split_delimited(
    text: &str,
    lo: usize,
    hi: usize,
    delims: &[char],
    check_decimal: bool,
) -> Vec<(usize, usize)> {
    let slice = &text[lo..hi];
    let chars: Vec<(usize, char)> = slice.char_indices().collect();
    let mut out = Vec::new();
    let mut seg_start = 0_usize;
    let mut depth = 0_usize;
    let mut in_ascii_quote = false;
    let mut i = 0_usize;
    while i < chars.len() {
        let (off, ch) = chars[i];
        match ch {
            '「' | '『' | '（' | '(' | '【' | '［' | '[' | '“' => depth += 1,
            '」' | '』' | '）' | ')' | '】' | '］' | ']' | '”' => {
                depth = depth.saturating_sub(1);
            }
            '"' => in_ascii_quote = !in_ascii_quote,
            _ => {}
        }
        if depth == 0 && !in_ascii_quote && delims.contains(&ch) {
            let is_decimal = check_decimal
                && ch == '.'
                && i > 0
                && chars[i - 1].1.is_ascii_digit()
                && chars
                    .get(i + 1)
                    .is_some_and(|(_, next)| next.is_ascii_digit());
            if !is_decimal {
                let mut end_idx = i + 1;
                while let Some(&(_, next)) = chars.get(end_idx) {
                    if delims.contains(&next)
                        || matches!(
                            next,
                            '。' | '！'
                                | '？'
                                | '.'
                                | '!'
                                | '?'
                                | '」'
                                | '』'
                                | '）'
                                | ')'
                                | '】'
                                | '］'
                                | ']'
                                | '”'
                                | '"'
                        )
                    {
                        end_idx += 1;
                    } else {
                        break;
                    }
                }
                let cut_rel = chars.get(end_idx).map_or(slice.len(), |&(rel, _)| rel);
                if let Some(span) = trim_span(text, lo + seg_start, lo + cut_rel) {
                    out.push(span);
                }
                seg_start = cut_rel;
                i = end_idx;
                continue;
            }
        }
        let _ = off;
        i += 1;
    }
    if let Some(span) = trim_span(text, lo + seg_start, hi) {
        out.push(span);
    }
    out
}

fn split_hard(text: &str, lo: usize, hi: usize, target_chars: usize) -> Vec<(usize, usize)> {
    let slice = &text[lo..hi];
    let total = slice.chars().count();
    if total <= target_chars {
        return vec![(lo, hi)];
    }
    let parts = total.div_ceil(target_chars);
    let step_chars = total.div_ceil(parts);
    let mut out = Vec::with_capacity(parts);
    let mut start_rel = 0_usize;
    let mut count = 0_usize;
    for (rel, ch) in slice.char_indices() {
        count += 1;
        if count == step_chars {
            let end_rel = rel + ch.len_utf8();
            if let Some(span) = trim_span(text, lo + start_rel, lo + end_rel) {
                out.push(span);
            }
            start_rel = end_rel;
            count = 0;
        }
    }
    if let Some(span) = trim_span(text, lo + start_rel, hi) {
        out.push(span);
    }
    out
}

fn collect_atoms(text: &str, target_chars: usize) -> Vec<(usize, usize)> {
    let mut atoms = Vec::new();
    for (p_lo, p_hi) in split_paragraphs(text) {
        if text[p_lo..p_hi].chars().count() <= target_chars {
            atoms.push((p_lo, p_hi));
            continue;
        }
        for (l_lo, l_hi) in split_lines(text, p_lo, p_hi) {
            if text[l_lo..l_hi].chars().count() <= target_chars {
                atoms.push((l_lo, l_hi));
                continue;
            }
            for (s_lo, s_hi) in
                split_delimited(text, l_lo, l_hi, &['。', '！', '？', '.', '!', '?'], true)
            {
                if text[s_lo..s_hi].chars().count() <= target_chars {
                    atoms.push((s_lo, s_hi));
                    continue;
                }
                for (c_lo, c_hi) in split_delimited(text, s_lo, s_hi, &['、', '，', ','], false) {
                    if text[c_lo..c_hi].chars().count() <= target_chars {
                        atoms.push((c_lo, c_hi));
                    } else {
                        atoms.extend(split_hard(text, c_lo, c_hi, target_chars));
                    }
                }
            }
        }
    }
    atoms
}

fn is_explicit_section(slice: &str) -> bool {
    let trimmed = slice.trim();
    if trimmed.chars().count() < 60 {
        return false;
    }
    let first_line = trimmed.lines().next().unwrap_or("");
    if is_heading_line(first_line) {
        return true;
    }
    let head: String = trimmed.chars().take(48).collect();
    explicit_span_seconds(&head).is_some()
}

fn pack_atoms(text: &str, atoms: &[(usize, usize)], target_chars: usize) -> Vec<String> {
    if atoms.len() <= 1 {
        return atoms
            .iter()
            .map(|&(lo, hi)| text[lo..hi].trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
    }
    let total = text.chars().count();
    let buckets = total.div_ceil(target_chars).max(2);
    let ideal = total.div_ceil(buckets);
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for &(lo, hi) in atoms {
        if let Some(last) = groups.last_mut() {
            let cur_slice = &text[last.0..last.1];
            let next_slice = &text[lo..hi];
            let separate_explicit =
                is_explicit_section(cur_slice) && is_explicit_section(next_slice);
            let cur_len = cur_slice.chars().count();
            let merged_len = text[last.0..hi].chars().count();
            if !separate_explicit
                && merged_len <= target_chars
                && (merged_len <= ideal
                    || merged_len.saturating_sub(ideal) <= ideal.saturating_sub(cur_len))
            {
                last.1 = hi;
                continue;
            }
        }
        groups.push((lo, hi));
    }
    let min_tail = (target_chars / 5).clamp(1, 40);
    if groups.len() >= 3 {
        let last = groups[groups.len() - 1];
        let prev = groups[groups.len() - 2];
        let tail_len = text[last.0..last.1].chars().count();
        let joined_len = text[prev.0..last.1].chars().count();
        if tail_len < min_tail && joined_len <= target_chars + min_tail {
            groups.pop();
            if let Some(prev_mut) = groups.last_mut() {
                prev_mut.1 = last.1;
            }
        }
    }
    groups
        .into_iter()
        .map(|(lo, hi)| text[lo..hi].trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Target duration hint for one timeline section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionTiming {
    pub seconds: u32,
    pub explicit: bool,
}

fn normalize_digits(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            '０'..='９' => {
                char::from_u32(u32::from(ch) - u32::from('０') + u32::from('0')).unwrap_or(ch)
            }
            '：' => ':',
            '．' => '.',
            _ => ch,
        })
        .collect()
}

fn parse_time_token(token: &str, allow_bare: bool) -> Option<(f64, bool)> {
    let t = token.trim();
    if t.is_empty() {
        return None;
    }
    if let Some((min_s, sec_s)) = t.split_once(':') {
        if min_s.is_empty()
            || sec_s.is_empty()
            || !min_s.chars().all(|c| c.is_ascii_digit())
            || !sec_s.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            return None;
        }
        let mins: f64 = min_s.parse().ok()?;
        let secs: f64 = sec_s.parse().ok()?;
        if secs >= 60.0 {
            return None;
        }
        return Some((mins * 60.0 + secs, true));
    }
    if let Some(num) = t
        .strip_suffix('秒')
        .or_else(|| t.strip_suffix('s'))
        .or_else(|| t.strip_suffix('S'))
    {
        let num = num.trim();
        if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return num.parse::<f64>().ok().map(|v| (v, true));
        }
        return None;
    }
    if allow_bare && t.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return t.parse::<f64>().ok().map(|v| (v, false));
    }
    None
}

fn is_time_char(ch: char) -> bool {
    ch.is_ascii_digit() || matches!(ch, ':' | '.' | '秒' | 's' | 'S')
}

/// Extracts an explicit time span (in whole seconds) from range markers like `0〜6秒`, `0:12-0:20`,
/// or `20s-30s` inside `text`. Returns the span from the earliest start to the latest end.
fn explicit_span_seconds(text: &str) -> Option<u32> {
    let norm = normalize_digits(text);
    let mut min_start: Option<f64> = None;
    let mut max_end: Option<f64> = None;
    for (idx, sep) in norm.char_indices() {
        if !matches!(sep, '〜' | '～' | '~' | '-' | '–' | '—') {
            continue;
        }
        let before = norm[..idx].trim_end();
        let after = norm[idx + sep.len_utf8()..].trim_start();
        let left_len = before
            .chars()
            .rev()
            .take_while(|&c| is_time_char(c))
            .map(char::len_utf8)
            .sum::<usize>();
        let left_tok = &before[before.len() - left_len..];
        let right_len = after
            .chars()
            .take_while(|&c| is_time_char(c))
            .map(char::len_utf8)
            .sum::<usize>();
        let right_tok = &after[..right_len];
        // Guard against matching an English word like "5-step" as "5-s".
        if right_tok.ends_with(['s', 'S'])
            && after[right_len..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
        {
            continue;
        }
        let Some((end_sec, right_unit)) = parse_time_token(right_tok, false) else {
            continue;
        };
        let Some((start_sec, left_unit)) = parse_time_token(left_tok, right_unit) else {
            continue;
        };
        if (left_unit || right_unit) && end_sec > start_sec && end_sec <= 300.0 {
            min_start = Some(min_start.map_or(start_sec, |cur| cur.min(start_sec)));
            max_end = Some(max_end.map_or(end_sec, |cur| cur.max(end_sec)));
        }
    }
    let (Some(lo), Some(hi)) = (min_start, max_end) else {
        return None;
    };
    let span = (hi - lo).round();
    if !(1.0..=300.0).contains(&span) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(span as u32)
}

/// Computes duration hints for each section from explicit time ranges when present, otherwise
/// distributing the remaining video duration proportionally by section length.
#[must_use]
pub fn section_timings(sections: &[String], total_seconds: u32) -> Vec<SectionTiming> {
    if sections.is_empty() {
        return Vec::new();
    }
    let total_cap = total_seconds.max(1);
    let mut parsed: Vec<Option<u32>> = sections
        .iter()
        .map(|s| explicit_span_seconds(s).map(|sec| sec.clamp(1, total_cap)))
        .collect();
    let explicit_sum: u32 = parsed.iter().flatten().copied().sum();
    let implicit_indices: Vec<usize> = parsed
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.is_none().then_some(i))
        .collect();
    if !implicit_indices.is_empty() {
        let pool = if explicit_sum < total_cap {
            total_cap - explicit_sum
        } else {
            total_cap
        };
        let weights: Vec<usize> = implicit_indices
            .iter()
            .map(|&i| sections[i].chars().count().max(1))
            .collect();
        let shares = distribute_seconds(&weights, pool);
        for (idx, share) in implicit_indices.into_iter().zip(shares) {
            parsed[idx] = Some(share);
        }
    }
    sections
        .iter()
        .enumerate()
        .map(|(i, s)| SectionTiming {
            seconds: parsed[i].unwrap_or(1).max(1),
            explicit: explicit_span_seconds(s).is_some(),
        })
        .collect()
}

fn distribute_seconds(weights: &[usize], total: u32) -> Vec<u32> {
    if weights.is_empty() {
        return Vec::new();
    }
    let weight_sum: usize = weights.iter().sum::<usize>().max(1);
    let target = total.max(u32::try_from(weights.len()).unwrap_or(u32::MAX));
    let mut shares: Vec<u32> = Vec::with_capacity(weights.len());
    let mut remainders: Vec<(usize, u64)> = Vec::with_capacity(weights.len());
    let mut assigned = 0_u32;
    for (i, &w) in weights.iter().enumerate() {
        let num = u64::from(target) * (w as u64);
        let denom = weight_sum as u64;
        #[allow(clippy::cast_possible_truncation)]
        let base = (num / denom).max(1) as u32;
        let rem = num % denom;
        shares.push(base);
        remainders.push((i, rem));
        assigned = assigned.saturating_add(base);
    }
    if assigned < target {
        remainders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (i, _) in remainders.into_iter().take((target - assigned) as usize) {
            shares[i] += 1;
        }
    }
    shares
}

/// Splits `timing` proportionally across bisected halves `left` and `right`.
#[must_use]
pub fn split_timing(
    timing: SectionTiming,
    left: &str,
    right: &str,
) -> (SectionTiming, SectionTiming) {
    let lw = left.chars().count().max(1);
    let rw = right.chars().count().max(1);
    let total = timing.seconds.max(2);
    let shares = distribute_seconds(&[lw, rw], total);
    (
        SectionTiming {
            seconds: shares[0].max(1),
            explicit: timing.explicit,
        },
        SectionTiming {
            seconds: shares[1].max(1),
            explicit: timing.explicit,
        },
    )
}

/// Shared scene, camera, consistency, and audio translated from one or more Setting chunks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingPart {
    pub shows: Vec<String>,
    pub scene: String,
    pub camera: String,
    pub keeps: String,
    pub sounds: String,
    pub setting: Vec<String>,
}

impl SettingPart {
    /// Words of `setting_chunk` not covered by this answer's verbatim setting copies.
    #[must_use]
    pub fn left_out(&self, setting_chunk: &str) -> Vec<String> {
        left_out(setting_chunk, &self.setting)
    }

    /// Merges a continuation Setting chunk into this base without duplicating sentences.
    pub fn merge(&mut self, next: Self) {
        if self.shows.is_empty() {
            self.shows = next.shows;
        }
        self.scene = merge_sentences(&self.scene, &next.scene);
        self.camera = merge_camera(&self.camera, &next.camera);
        self.keeps = merge_sentences(&self.keeps, &next.keeps);
        self.sounds = merge_sounds(&self.sounds, &next.sounds);
        self.setting.extend(next.setting);
    }

    /// Builds a [`Written`] initialized with this Setting base and the given `steps` / `quoted`.
    #[must_use]
    pub fn into_written(self, steps: Vec<Step>, quoted: Vec<String>) -> Written {
        Written {
            scene: self.scene,
            steps,
            camera: self.camera,
            keeps: self.keeps,
            sounds: self.sounds,
            shows: self.shows,
            setting: self.setting,
            quoted,
            recommended_seconds: None,
        }
    }

    fn format_context(&self) -> String {
        let mut lines = Vec::new();
        if !self.shows.is_empty() {
            let pairs: Vec<String> = self
                .shows
                .iter()
                .enumerate()
                .filter(|(_, name)| !name.is_empty())
                .map(|(i, name)| format!("{} = {name}", tag(i + 1)))
                .collect();
            if !pairs.is_empty() {
                lines.push(format!("Reference tags: {}", pairs.join(", ")));
            }
        }
        if !self.scene.is_empty() {
            lines.push(format!("Scene: {}", self.scene));
        }
        if !self.camera.is_empty() {
            lines.push(format!("Camera: {}", self.camera));
        }
        if !self.keeps.is_empty() {
            lines.push(format!("Consistency: {}", self.keeps));
        }
        if !self.sounds.is_empty() {
            lines.push(format!("Audio: {}", self.sounds));
        }
        lines.join("\n")
    }
}

/// Request parameters for translating one chunk of a long Setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingAsk<'a> {
    pub setting: &'a str,
    pub opening: &'a str,
    pub seconds: u32,
    pub auto_seconds: bool,
    pub shape: Shape,
    pub background: Background,
    pub sights: &'a [Sight],
    pub prior: Option<&'a SettingPart>,
    pub seed: u64,
    pub missed: &'a [String],
    pub refmod_hints: &'a [(String, String)],
}

fn setting_schema(with_pictures: bool, refs: usize) -> Box<RawValue> {
    const TEXT: &str = r#"{"type":"string"}"#;
    let text = |key| (key, TEXT.to_owned());
    let mut props: Vec<(&str, String)> = Vec::new();
    if with_pictures {
        let tags: Vec<String> = (1..=refs).map(tag).collect();
        let shown: Vec<(&str, String)> =
            tags.iter().map(|t| (t.as_str(), TEXT.to_owned())).collect();
        props.push(("pictures", object(&shown)));
    }
    props.extend([
        ("setting", format!(r#"{{"type":"array","items":{TEXT}}}"#)),
        text("scene"),
        text("camera"),
        text("keeps"),
        text("sounds"),
    ]);
    RawValue::from_string(object(&props)).expect("the schema is JSON")
}

/// Builds the `/chat/completions` body for one Setting chunk (`video_setting`).
#[must_use]
pub fn setting_body(model: Option<&str>, ask: &SettingAsk<'_>) -> Body {
    let mut header = if ask.auto_seconds {
        format!(
            "Length of the video: to be determined from the timeline. Frame: {}.",
            ask.shape.words()
        )
    } else {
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
    };
    if let Some(hint) = ask.background.video_hint() {
        header.push(' ');
        header.push_str(hint);
    }
    let mut content = vec![json!({"type": "text", "text": header})];
    if let Some(prior) = ask.prior {
        let ctx = prior.format_context();
        if !ctx.is_empty() {
            content.push(json!({
                "type": "text",
                "text": format!(
                    "Existing context (already translated — do NOT copy into \"setting\"):\n{ctx}"
                ),
            }));
        }
    } else {
        for sight in ask.sights {
            content.push(json!({"type": "text", "text": sight.role.announce()}));
            content.push(json!({"type": "image_url", "image_url": {"url": sight.data_url}}));
        }
        if let Some(hints) = format_refmod_hints(ask.refmod_hints) {
            content.push(json!({"type": "text", "text": hints}));
        }
    }
    if !ask.opening.trim().is_empty() {
        content.push(json!({
            "type": "text",
            "text": format!(
                "Opening of timeline (for initial pose alignment only — do NOT copy into \"setting\"):\n{}",
                ask.opening.trim()
            ),
        }));
    }
    content.push(json!({
        "type": "text",
        "text": format!("Setting:\n{}", ask.setting),
    }));
    if !ask.missed.is_empty() {
        content.push(json!({
            "type": "text",
            "text": format!(
                "Your last answer left these parts of \"Setting:\" out of \"setting\": {}. \
                 Copy them verbatim into \"setting\" and carry their details into English too.",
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
        {"role": "system", "content": SETTING_SYSTEM},
        {"role": "user", "content": content},
    ]);
    let max_tokens = token_budget(
        2048 + ask.setting.chars().count().saturating_mul(4),
        4096,
        16384,
    );
    Body::new(
        model,
        messages,
        0.3,
        ask.seed,
        "video_setting",
        setting_schema(ask.prior.is_none(), refs),
        max_tokens,
    )
}

/// Reads a `video_setting` reply.
pub fn read_setting(reply: &Value) -> Result<SettingPart, String> {
    let (data, text) = answer(reply)?;
    let setting = data["setting"].as_array().into_iter().flatten();
    let setting = copies(setting.filter_map(Value::as_str));
    let scene = data["scene"].as_str().unwrap_or("").trim().to_owned();
    let camera = english(data["camera"].as_str());
    let keeps = english(data["keeps"].as_str());
    let sounds = english(data["sounds"].as_str());
    if setting.is_empty()
        && scene.is_empty()
        && camera.is_empty()
        && keeps.is_empty()
        && sounds.is_empty()
    {
        return Err(brief("no setting details in", &text));
    }
    Ok(SettingPart {
        shows: shows(&data["pictures"], Tags::Picture),
        scene,
        camera,
        keeps,
        sounds,
        setting,
    })
}

/// Continuity context passed from earlier sections to subsequent timeline sections.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SectionContext {
    pub scene: String,
    pub shows: Vec<String>,
    pub camera: String,
    pub keeps: String,
    pub previous_steps: Vec<String>,
}

impl SectionContext {
    /// Builds continuity context from the accumulated [`Written`] so far.
    #[must_use]
    pub fn from_written(written: &Written) -> Self {
        let start = written.steps.len().saturating_sub(2);
        let previous_steps = written.steps[start..]
            .iter()
            .map(|s| s.does.clone())
            .collect();
        Self {
            scene: written.scene.clone(),
            shows: written.shows.clone(),
            camera: written.camera.clone(),
            keeps: written.keeps.clone(),
            previous_steps,
        }
    }

    /// Builds initial continuity context from a finished [`SettingPart`] before section 1.
    #[must_use]
    pub fn from_setting(base: &SettingPart) -> Self {
        Self {
            scene: base.scene.clone(),
            shows: base.shows.clone(),
            camera: base.camera.clone(),
            keeps: base.keeps.clone(),
            previous_steps: Vec::new(),
        }
    }

    fn format_block(&self) -> String {
        let mut lines = Vec::new();
        if !self.shows.is_empty() {
            let pairs: Vec<String> = self
                .shows
                .iter()
                .enumerate()
                .filter(|(_, name)| !name.is_empty())
                .map(|(i, name)| format!("{} = {name}", tag(i + 1)))
                .collect();
            if !pairs.is_empty() {
                lines.push(format!("Reference tags: {}", pairs.join(", ")));
            }
        }
        if !self.scene.is_empty() {
            lines.push(format!("Scene: {}", self.scene));
        }
        if !self.camera.is_empty() {
            lines.push(format!("Camera: {}", self.camera));
        }
        if !self.keeps.is_empty() {
            lines.push(format!("Consistency: {}", self.keeps));
        }
        if !self.previous_steps.is_empty() {
            lines.push(format!(
                "Previous steps immediately before this section:\n- {}",
                self.previous_steps.join("\n- ")
            ));
        }
        lines.join("\n")
    }
}

/// Request parameters for translating one sequential Timeline section (`video_section`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionAsk<'a> {
    pub instruction: &'a str,
    pub section_index: usize,
    pub section_total: usize,
    pub section_timing: SectionTiming,
    pub total_seconds: u32,
    pub auto_seconds: bool,
    pub shape: Shape,
    pub background: Background,
    pub last_frame: Option<&'a Sight>,
    pub context: &'a SectionContext,
    pub seed: u64,
    pub missed: &'a [String],
}

/// Translated output of one sequential Timeline section.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionWritten {
    pub steps: Vec<Step>,
    pub camera: String,
    pub keeps: String,
    pub sounds: String,
    pub setting: Vec<String>,
    pub quoted: Vec<String>,
}

impl SectionWritten {
    /// Words of `section_text` carried neither in `setting` nor in any step's `words`.
    #[must_use]
    pub fn left_out(&self, section_text: &str) -> Vec<String> {
        let all: Vec<String> = self.setting.iter().chain(&self.quoted).cloned().collect();
        left_out(section_text, &all)
    }
}

fn section_schema() -> Box<RawValue> {
    const TEXT: &str = r#"{"type":"string"}"#;
    let text = |key| (key, TEXT.to_owned());
    let step_obj = object(&[
        text("words"),
        text("does"),
        text("how"),
        ("seconds", r#"{"type":"number"}"#.to_owned()),
    ]);
    let schema = object(&[
        ("setting", format!(r#"{{"type":"array","items":{TEXT}}}"#)),
        (
            "steps",
            format!(r#"{{"type":"array","minItems":1,"items":{step_obj}}}"#),
        ),
        text("camera"),
        text("keeps"),
        text("sounds"),
    ]);
    RawValue::from_string(schema).expect("the schema is JSON")
}

/// Builds the `/chat/completions` body for one Timeline section (`video_section`).
#[must_use]
pub fn section_body(model: Option<&str>, ask: &SectionAsk<'_>) -> Body {
    let unit = if ask.section_timing.seconds == 1 {
        "second"
    } else {
        "seconds"
    };
    let dur = if ask.section_timing.explicit {
        format!(
            "Length of this section: {} {unit}",
            ask.section_timing.seconds
        )
    } else {
        format!(
            "Approximate length of this section: about {} {unit}",
            ask.section_timing.seconds
        )
    };
    let mut header = if ask.auto_seconds && !ask.section_timing.explicit {
        format!(
            "Estimate each step's natural real-time duration in \"seconds\" without rushing or cutting off motion (section {} of {}). Frame: {}.",
            ask.section_index,
            ask.section_total,
            ask.shape.words()
        )
    } else {
        format!(
            "{dur} (section {} of {} in a {} seconds video). Frame: {}.",
            ask.section_index,
            ask.section_total,
            ask.total_seconds,
            ask.shape.words()
        )
    };
    if let Some(hint) = ask.background.video_hint() {
        header.push(' ');
        header.push_str(hint);
    }
    let mut content = vec![json!({"type": "text", "text": header})];
    let ctx_block = ask.context.format_block();
    if !ctx_block.is_empty() {
        content.push(json!({
            "type": "text",
            "text": format!(
                "Context (already handled — do NOT copy into \"setting\" or \"steps\"):\n{ctx_block}"
            ),
        }));
    }
    if let Some(last) = ask.last_frame {
        content.push(json!({"type": "text", "text": last.role.announce()}));
        content.push(json!({"type": "image_url", "image_url": {"url": last.data_url}}));
    }
    content.push(json!({
        "type": "text",
        "text": format!("Timeline:\n{}", ask.instruction),
    }));
    if !ask.missed.is_empty() {
        content.push(json!({
            "type": "text",
            "text": format!(
                "Your last answer left these parts of this section's Timeline out of \"setting\" \
                 and of every step's \"words\": {}. Hand them out too.",
                quoted(ask.missed)
            ),
        }));
    }
    let messages = json!([
        {"role": "system", "content": SECTION_SYSTEM},
        {"role": "user", "content": content},
    ]);
    let max_tokens = token_budget(
        2048 + ask.instruction.chars().count().saturating_mul(4),
        4096,
        16384,
    );
    Body::new(
        model,
        messages,
        0.3,
        ask.seed,
        "video_section",
        section_schema(),
        max_tokens,
    )
}

/// Reads a `video_section` reply.
pub fn read_section(reply: &Value) -> Result<SectionWritten, String> {
    let (data, text) = answer(reply)?;
    let told: Vec<(String, Step)> = data["steps"]
        .as_array()
        .map(|steps| steps.iter().filter_map(step).collect())
        .unwrap_or_default();
    if told.is_empty() {
        return Err(brief("no steps in", &text));
    }
    let setting = data["setting"].as_array().into_iter().flatten();
    let setting = copies(setting.filter_map(Value::as_str));
    let quoted = copies(told.iter().map(|(words, _)| words.as_str()));
    Ok(SectionWritten {
        steps: told.into_iter().map(|(_, s)| s).collect(),
        camera: english(data["camera"].as_str()),
        keeps: english(data["keeps"].as_str()),
        sounds: english(data["sounds"].as_str()),
        setting,
        quoted,
    })
}

impl Written {
    /// Appends one sequential [`SectionWritten`] onto this video prompt, merging camera,
    /// consistency, and audio constraints without contradicting speech/no-speech cues.
    pub fn append_section(&mut self, part: SectionWritten) {
        self.steps.extend(part.steps);
        self.camera = merge_camera(&self.camera, &part.camera);
        self.keeps = merge_sentences(&self.keeps, &part.keeps);
        self.sounds = merge_sounds(&self.sounds, &part.sounds);
        self.setting.extend(part.setting);
        self.quoted.extend(part.quoted);
    }
}

fn split_english_sentences(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    split_delimited(trimmed, 0, trimmed.len(), &['.', '!', '?'], true)
        .into_iter()
        .map(|(lo, hi)| trimmed[lo..hi].trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

fn sentence_key(text: &str) -> String {
    text.trim()
        .trim_end_matches(['.', '!', '?', ' '])
        .to_ascii_lowercase()
}

fn is_static_camera(text: &str) -> bool {
    let key = sentence_key(text);
    key.is_empty()
        || key == sentence_key(STILL_CAMERA)
        || key == "one continuous shot with a static camera"
        || key == "a static camera"
        || key == "static camera"
}

/// Merges two English sentence blocks without repeating already-present sentences.
#[must_use]
pub fn merge_sentences(base: &str, added: &str) -> String {
    let mut keys = Vec::new();
    let mut kept = Vec::new();
    for raw in [base, added] {
        for part in split_english_sentences(raw) {
            let key = sentence_key(&part);
            if key.is_empty() || keys.contains(&key) {
                continue;
            }
            keys.push(key);
            kept.push(sentence(&part));
        }
    }
    kept.join(" ")
}

/// Merges two English camera descriptions, letting an explicit camera move replace static default.
#[must_use]
pub fn merge_camera(base: &str, added: &str) -> String {
    let b = base.trim();
    let a = added.trim();
    if a.is_empty() || is_static_camera(a) {
        return b.to_owned();
    }
    if b.is_empty() || is_static_camera(b) {
        return a.to_owned();
    }
    merge_sentences(b, a)
}

fn has_speech_cue(sentence_text: &str) -> bool {
    if sentence_text.contains('"') || sentence_text.contains("<d>") {
        return true;
    }
    let lower = sentence_text.to_ascii_lowercase();
    [
        " says ",
        " speaks ",
        " shouts ",
        " whispers ",
        " sings ",
        " speech",
        " dialogue",
        " spoken ",
        " voice",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

/// Merges two English audio descriptions while resolving duplicate phrases and `"No speech."`.
#[must_use]
pub fn merge_sounds(base: &str, added: &str) -> String {
    let mut keys = Vec::new();
    let mut kept = Vec::new();
    let mut saw_no_speech = false;
    for raw in [base, added] {
        for part in split_english_sentences(raw) {
            let key = sentence_key(&part);
            if key.is_empty() {
                continue;
            }
            if key == "no speech" {
                saw_no_speech = true;
                continue;
            }
            if keys.contains(&key) {
                continue;
            }
            keys.push(key);
            kept.push(sentence(&part));
        }
    }
    let has_speech = kept.iter().any(|s| has_speech_cue(s));
    if saw_no_speech && !has_speech {
        kept.push("No speech.".to_owned());
    }
    kept.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rewrite::named_in_order;

    fn non_space(text: &str) -> String {
        text.chars().filter(|c| !c.is_whitespace()).collect()
    }

    #[test]
    fn plan_sections_keeps_short_text_single_and_splits_long_paragraphs_losslessly() {
        assert!(
            plan_sections("   \n  ").is_empty(),
            "blank yields no sections"
        );
        let short = "猫がゆっくり振り向いて、一度だけ鳴く。";
        assert_eq!(plan_sections(short), vec![short], "short stays single");

        let long = [
            "【0〜6秒：イントロ】\n白いタイル床の上で彼女が両手を腰に当てて立ち、リズムに合わせて肩を左右に揺らす。右足を一歩前に踏み出してカメラへ笑顔を向ける。",
            "【6〜12秒：Aメロ】\n右手を高く掲げながら左へ3歩サイドステップし、その場で軽くジャンプする。着地と同時に両腕を水平に広げて胸を張る。",
            "【12〜18秒：Bメロ】\n腰を低く落としてから素早く立ち上がり、右回りに1回転ターンを決める。ツインテールが大きく横に広がる。",
            "【18〜24秒：サビ前半】\nカメラへ向かって「行くよ！準備はいい？」と明るく叫びながら2歩駆け寄り、両手でハートを作ってウインクする。",
            "【24〜30秒：サビ後半】\n後ろへ軽やかに1.5秒ほどステップバックし、最後に右手を斜め上に突き上げて決めポーズを保つ。",
        ]
        .join("\n\n");

        let sections = plan_sections(&long);
        assert!(
            sections.len() >= 2,
            "long 30s timeline must split: {sections:?}"
        );
        for s in &sections {
            assert!(
                s.chars().count() <= SECTION_TARGET_CHARS + 80,
                "each section stays compact ({} chars): {s}",
                s.chars().count()
            );
        }
        assert_eq!(
            non_space(&sections.join("")),
            non_space(&long),
            "splitting must preserve every non-whitespace character in order"
        );
        for s in &sections {
            assert!(
                !s.ends_with('】'),
                "section must not end with an orphaned heading: {s}"
            );
        }
    }

    #[test]
    fn split_sections_respects_quotes_decimals_clauses_and_plain_runs() {
        let text = "彼女が「待って！置いていかないで！」と叫びながら走る。1.5秒ほど立ち止まって息を整える。再び前を向いて階段を駆け上がる。扉を両手で勢いよく押し開けて中へ飛び込む。";
        let sections = split_sections(text, 55);
        assert!(
            sections.len() >= 2,
            "must split long paragraph: {sections:?}"
        );
        for s in &sections {
            assert!(
                !s.contains("「待って！") || s.contains("「待って！置いていかないで！」"),
                "must not split inside Japanese quotes: {sections:?}"
            );
            assert!(
                !s.ends_with("1."),
                "must not split on decimal dot: {sections:?}"
            );
        }
        assert_eq!(
            non_space(&sections.join("")),
            non_space(text),
            "all characters preserved"
        );

        let comma_only = "右手を上げて、左足を一歩前に出し、腰をひねりながら、首を右へ傾け、笑顔を見せて、カメラへ近づく";
        let comma_parts = split_sections(comma_only, 25);
        assert!(
            comma_parts.len() >= 2,
            "comma-only text splits on commas: {comma_parts:?}"
        );
        assert_eq!(
            non_space(&comma_parts.join("")),
            non_space(comma_only),
            "comma split preserves all chars"
        );

        let solid = "あ".repeat(120);
        let solid_parts = split_sections(&solid, 50);
        assert!(
            solid_parts.len() >= 3,
            "solid run splits safely: {solid_parts:?}"
        );
        assert_eq!(
            solid_parts.concat(),
            solid,
            "solid split preserves all chars"
        );
    }

    #[test]
    fn bisect_section_halves_long_multi_sentence_blocks_and_refuses_short_single_clauses() {
        assert_eq!(
            bisect_section("猫がゆっくり振り向いて、一度だけ鳴く"),
            None,
            "short single clause must not bisect"
        );
        let block = "右手を高く掲げながら左へ3歩サイドステップし、その場で軽くジャンプする。着地と同時に両腕を水平に広げて胸を張る。腰を低く落としてから素早く立ち上がり、右回りに1回転ターンを決める。";
        let (left, right) = bisect_section(block).expect("long 3-sentence block bisects");
        assert!(
            left.ends_with('。'),
            "prefers sentence boundary: left={left:?}, right={right:?}"
        );
        assert_eq!(
            non_space(&format!("{left}{right}")),
            non_space(block),
            "bisection is lossless"
        );
    }

    #[test]
    fn section_timings_parses_explicit_spans_and_distributes_unspecified_sections() {
        let explicit = vec![
            "【0〜6秒】歩く。\n【6〜12秒】走る。".to_owned(),
            "0:12-0:20 ターンする。".to_owned(),
            "20s-30s ポーズを決める。".to_owned(),
        ];
        assert_eq!(
            section_timings(&explicit, 30),
            vec![
                SectionTiming {
                    seconds: 12,
                    explicit: true
                },
                SectionTiming {
                    seconds: 8,
                    explicit: true
                },
                SectionTiming {
                    seconds: 10,
                    explicit: true
                },
            ],
            "explicit ranges parsed from Japanese, MM:SS, and Ns forms"
        );

        let implicit = vec!["あ".repeat(100), "あ".repeat(200), "あ".repeat(100)];
        assert_eq!(
            section_timings(&implicit, 20),
            vec![
                SectionTiming {
                    seconds: 5,
                    explicit: false
                },
                SectionTiming {
                    seconds: 10,
                    explicit: false
                },
                SectionTiming {
                    seconds: 5,
                    explicit: false
                },
            ],
            "proportional distribution across implicit sections"
        );

        let (left, right) = split_timing(
            SectionTiming {
                seconds: 10,
                explicit: true,
            },
            &"あ".repeat(60),
            &"あ".repeat(40),
        );
        assert_eq!(left.seconds, 6, "left half timing");
        assert_eq!(right.seconds, 4, "right half timing");
    }

    fn llm_reply(content: &Value) -> Value {
        json!({
            "choices": [{
                "finish_reason": "stop",
                "message": {"content": content.to_string()}
            }]
        })
    }

    #[test]
    fn setting_body_and_merge_handle_first_and_continuation_chunks() {
        let sights = [
            Sight {
                role: Role::First,
                data_url: "data:first".into(),
            },
            Sight {
                role: Role::Reference(1),
                data_url: "data:ref1".into(),
            },
        ];
        let first_ask = SettingAsk {
            setting: "明るいスタジオ。彼女は白いパーカーを着ている。",
            opening: "椅子からゆっくり立ち上がる。",
            seconds: 30,
            auto_seconds: false,
            shape: Shape::Wide,
            background: Background::Scene,
            sights: &sights,
            prior: None,
            seed: 42,
            missed: &[],
            refmod_hints: &[],
        };
        let raw = serde_json::to_string(&setting_body(Some("gemma"), &first_ask)).expect("JSON");
        let val: Value = serde_json::from_str(&raw).expect("Value");
        assert_eq!(
            val["response_format"]["json_schema"]["name"],
            "video_setting"
        );
        named_in_order(
            &raw[raw.find("\"schema\":").expect("schema")..],
            &[
                "pictures",
                "<Picture 1>",
                "setting",
                "scene",
                "camera",
                "keeps",
                "sounds",
            ],
        );

        let mut base = read_setting(&llm_reply(&json!({
            "pictures": {"<Picture 1>": "the girl"},
            "setting": ["明るいスタジオ。彼女は白いパーカーを着ている。"],
            "scene": "Anime style. The girl shown in <Picture 1> sits on a chair in a bright studio.",
            "camera": "One continuous shot with a static camera.",
            "keeps": "Her white hoodie and bright studio.",
            "sounds": "Ambient studio hum. No speech."
        })))
        .expect("parse first setting");
        assert!(
            base.left_out(first_ask.setting).is_empty(),
            "setting slice covered"
        );

        let next_ask = SettingAsk {
            setting: "カメラはゆっくり回り込む。大音量のダンス音楽がスピーカーから流れる。",
            opening: "",
            sights: &[],
            prior: Some(&base),
            seed: 43,
            ..first_ask
        };
        let next_raw = serde_json::to_string(&setting_body(None, &next_ask)).expect("JSON");
        let next_schema = &next_raw[next_raw.find("\"schema\":").expect("schema")..];
        assert!(
            !next_schema.contains("\"pictures\":"),
            "continuation omits pictures"
        );
        named_in_order(
            next_schema,
            &["setting", "scene", "camera", "keeps", "sounds"],
        );

        let cont = read_setting(&llm_reply(&json!({
            "setting": ["カメラはゆっくり回り込む。大音量のダンス音楽がスピーカーから流れる。"],
            "scene": "Speakers stand at the back of the studio.",
            "camera": "The camera orbits slowly around her.",
            "keeps": "Her white hoodie and bright studio. Speakers at the back.",
            "sounds": "Loud dance music plays from speakers. No speech."
        })))
        .expect("parse continuation setting");
        base.merge(cont);
        assert_eq!(base.shows, vec!["the girl"]);
        assert!(base.scene.contains("<Picture 1>") && base.scene.contains("Speakers stand"));
        assert_eq!(base.camera, "The camera orbits slowly around her.");
        assert_eq!(
            base.sounds.matches("No speech").count(),
            1,
            "{}",
            base.sounds
        );
    }

    #[test]
    fn section_body_read_and_append_build_consistent_written_prompt() {
        let mut written = Written {
            scene: "Anime style. The girl shown in <Picture 1> stands in a bright studio.".into(),
            steps: vec![Step {
                does: "She steps forward with her right foot.".into(),
                how: String::new(),
                seconds: 5.0,
            }],
            camera: STILL_CAMERA.into(),
            keeps: "Her white hoodie.".into(),
            sounds: "Footsteps. No speech.".into(),
            shows: vec!["the girl".into()],
            setting: vec!["明るいスタジオ。".into()],
            quoted: vec!["右足を一歩前に踏み出す。".into()],
            recommended_seconds: None,
        };
        let ctx = SectionContext::from_written(&written);
        assert_eq!(
            ctx.previous_steps,
            vec!["She steps forward with her right foot."]
        );

        let last = Sight {
            role: Role::Last,
            data_url: "data:last".into(),
        };
        let ask = SectionAsk {
            instruction: "「行くよ！」と叫んでターンする。カメラが寄る。",
            section_index: 2,
            section_total: 2,
            section_timing: SectionTiming {
                seconds: 10,
                explicit: false,
            },
            total_seconds: 15,
            auto_seconds: false,
            shape: Shape::Wide,
            background: Background::Scene,
            last_frame: Some(&last),
            context: &ctx,
            seed: 99,
            missed: &[],
        };
        let raw = serde_json::to_string(&section_body(Some("gemma"), &ask)).expect("JSON");
        let val: Value = serde_json::from_str(&raw).expect("Value");
        assert_eq!(
            val["response_format"]["json_schema"]["name"],
            "video_section"
        );
        named_in_order(
            &raw[raw.find("\"schema\":").expect("schema")..],
            &[
                "setting", "steps", "words", "does", "how", "seconds", "camera", "keeps", "sounds",
            ],
        );
        assert!(
            val["response_format"]["json_schema"]["schema"]["properties"]["steps"]["items"]
                ["properties"]
                .get("back")
                .is_none(),
            "section schema must not request back field"
        );
        let content = val["messages"][1]["content"].as_array().expect("parts");
        assert!(
            content
                .iter()
                .any(|p| p["text"].as_str() == Some("Last frame:"))
        );

        let part = read_section(&llm_reply(&json!({
            "setting": ["カメラが寄る。"],
            "steps": [{
                "words": "「行くよ！」と叫んでターンする。",
                "does": "She shouts \"行くよ！\" and spins around.",
                "how": "",
                "seconds": 10.0
            }],
            "camera": "The camera pushes in slowly.",
            "keeps": "Her white hoodie. Bright tile floor.",
            "sounds": "She shouts \"行くよ！\"."
        })))
        .expect("parse section");
        assert!(
            part.left_out(ask.instruction).is_empty(),
            "section fully covered"
        );

        written.append_section(part);
        assert_eq!(written.steps.len(), 2, "steps concatenated in order");
        assert_eq!(written.camera, "The camera pushes in slowly.");
        assert!(!written.sounds.contains("No speech"), "{}", written.sounds);
        assert!(
            written.sounds.contains("Footsteps.")
                && written.sounds.contains("She shouts \"行くよ！\".")
        );
    }

    #[test]
    fn fits_single_call_respects_individual_and_combined_limits() {
        let base = Ask {
            setting: "",
            instruction: "猫が歩く。",
            seconds: 5,
            allowed_seconds: &[],
            shape: Shape::Wide,
            background: Background::Scene,
            sights: &[],
            seed: 1,
            missed: &[],
            refmod_hints: &[],
            control_video: false,
            ref_video_count: 0,
            speech_hint: None,
        };
        assert!(fits_single_call(&base), "short request stays single-call");
        let med_setting = "あ".repeat(220);
        let med_timeline = "い".repeat(220);
        assert!(
            !fits_single_call(&Ask {
                setting: &med_setting,
                instruction: &med_timeline,
                ..base
            }),
            "combined length > COMBINED_INITIAL_MAX_CHARS triggers sectioned mode"
        );
        let long_timeline = "う".repeat(SECTION_THRESHOLD_CHARS + 1);
        assert!(
            !fits_single_call(&Ask {
                instruction: &long_timeline,
                ..base
            }),
            "timeline > SECTION_THRESHOLD_CHARS triggers sectioned mode"
        );
    }

    #[test]
    fn merge_sounds_deduplicates_and_resolves_no_speech_cleanly() {
        assert_eq!(
            merge_sounds("Footsteps. No speech.", "Clapping. No speech."),
            "Footsteps. Clapping. No speech."
        );
        assert_eq!(
            merge_sounds("Footsteps. No speech.", "She says \"Hello\"."),
            "Footsteps. She says \"Hello\"."
        );
        assert_eq!(
            merge_sounds("She says \"Hello\".", "Footsteps. No speech."),
            "She says \"Hello\". Footsteps."
        );
        assert_eq!(
            merge_sounds("Footsteps. No speech.", "Footsteps. No speech."),
            "Footsteps. No speech."
        );
        assert_eq!(
            merge_sounds("Footsteps. No speech.", ""),
            "Footsteps. No speech."
        );
        assert_eq!(
            merge_sounds("", "Clapping. No speech."),
            "Clapping. No speech."
        );
    }
}
