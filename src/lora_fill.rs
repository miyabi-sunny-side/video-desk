//! Mechanical `video.loras` description filler.
//!
//! Resolves `LoRA` metadata from Hugging Face, Civitai (by SHA-256 hash or URL), or local
//! `.safetensors` header metadata, summarizes it into a short Japanese UI tooltip via the
//! configured local LLM, and patches only the affected YAML entries while preserving comments
//! and unrelated sections.

use crate::config::{self, Config, VideoLora};
use reqwest::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

/// Chrome User-Agent used for external metadata lookups to avoid CDN 403s.
const CHROME_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";
/// Default Hugging Face base URL.
pub const DEFAULT_HF_BASE: &str = "https://huggingface.co";
/// Default Civitai base URL.
pub const DEFAULT_CIVITAI_BASE: &str = "https://civitai.com";
/// Hard cap on `.safetensors` header reads (16 MiB).
const MAX_HEADER_BYTES: usize = 16 * 1024 * 1024;
/// Maximum excerpt characters passed to the local LLM.
const MAX_EXCERPT_CHARS: usize = 4000;
/// Timeout for external metadata HTTP requests.
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
/// Timeout for local LLM summarization requests.
const LLM_TIMEOUT: Duration = Duration::from_secs(90);

const SYSTEM_PROMPT: &str = "\
動画生成 UI の LoRA ボタンにカーソルを合わせたときに出る日本語のツールチップ文を 1 つだけ作成してください。\n\
条件:\n\
- 1〜2 文、30〜80 文字程度で簡潔にまとめる。\n\
- どんな効果があり、いつ使うとよいかがひと目で分かる平易な一般用語で書く。\n\
- 「このLoRAは」「説明：」などの前置き、箇条書き、Markdown 記法、引用符は付けない。\n\
- 入力の英語・設定情報から分かる範囲だけを使い、根拠のない効能を創作しない。\n\
JSON で {\"description\": \"...\"} のみを返す。";

/// Parsed external source reference for a `VideoLora`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    HuggingFace(String),
    CivitaiModel(u64),
}

/// Fields to update on a single `VideoLora` entry in YAML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoraPatch {
    pub index: usize,
    pub description: Option<String>,
    pub source: Option<String>,
}

/// Options for running `--fill-loras`.
#[derive(Debug, Clone)]
pub struct Options {
    pub config_path: PathBuf,
    pub loras_path: Option<PathBuf>,
    pub loras_dir: Option<PathBuf>,
    pub force: bool,
    pub dry_run: bool,
}

/// External HTTP endpoints used during metadata lookup (overridable in tests).
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub hf_base: String,
    pub civitai_base: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            hf_base: DEFAULT_HF_BASE.to_owned(),
            civitai_base: DEFAULT_CIVITAI_BASE.to_owned(),
        }
    }
}

/// Where metadata for a `LoRA` was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataOrigin {
    HuggingFace,
    Civitai,
    SafetensorsHeader,
}

impl MetadataOrigin {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HuggingFace => "Hugging Face",
            Self::Civitai => "Civitai",
            Self::SafetensorsHeader => "safetensors metadata",
        }
    }
}

/// Outcome for a single `VideoLora` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemStatus {
    Skipped,
    Updated {
        description: String,
        source: Option<String>,
        origin: MetadataOrigin,
    },
    NoMetadata,
    Failed(String),
}

/// Per-item entry in [`FillReport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemOutcome {
    pub name: String,
    pub status: ItemStatus,
}

/// Summary returned after running [`fill_loras`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillReport {
    pub target_path: PathBuf,
    pub wrote: bool,
    pub items: Vec<ItemOutcome>,
}

/// Parses a `source` value (Hugging Face `owner/repo` or URL, or Civitai model URL).
#[must_use]
pub fn parse_source(raw: &str) -> Option<Source> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"));
    if let Some(rest) = without_scheme {
        let rest = rest.split(['?', '#']).next().unwrap_or(rest);
        let (host, path) = rest.split_once('/')?;
        let host = host.to_ascii_lowercase();
        if host == "huggingface.co" || host == "www.huggingface.co" || host == "hf.co" {
            let mut segs = path.split('/').filter(|s| !s.is_empty());
            let first = segs.next()?;
            let (owner, repo) = if first == "models" {
                (segs.next()?, segs.next()?)
            } else {
                (first, segs.next()?)
            };
            return valid_hf_repo(owner, repo)
                .then(|| Source::HuggingFace(format!("{owner}/{repo}")));
        }
        if host == "civitai.com" || host == "www.civitai.com" {
            let mut segs = path.split('/').filter(|s| !s.is_empty());
            if segs.next()? == "models" {
                let id = segs.next()?.parse::<u64>().ok()?;
                return Some(Source::CivitaiModel(id));
            }
        }
        return None;
    }
    if trimmed.contains("://") {
        return None;
    }
    let clean = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let mut segs = clean.split('/');
    let owner = segs.next()?;
    let repo = segs.next()?;
    if segs.next().is_some() {
        return None;
    }
    valid_hf_repo(owner, repo).then(|| Source::HuggingFace(format!("{owner}/{repo}")))
}

fn valid_hf_repo(owner: &str, repo: &str) -> bool {
    let valid_part = |s: &str| {
        !s.is_empty()
            && !matches!(s, "." | "..")
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    valid_part(owner) && valid_part(repo)
}

fn file_basename(file: &str) -> &str {
    file.rsplit(['/', '\\']).next().unwrap_or(file)
}

fn strip_weight_ext(name: &str) -> &str {
    for ext in [".safetensors", ".ckpt", ".pt", ".pth", ".bin"] {
        if let Some(stem) = name.strip_suffix(ext) {
            return stem;
        }
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(ext) {
            return &name[..name.len() - ext.len()];
        }
    }
    name
}

fn is_trailing_variant_token(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "lora"
            | "bf16"
            | "fp16"
            | "fp32"
            | "fp8"
            | "int8"
            | "pruned"
            | "ema"
            | "final"
            | "latest"
            | "weights"
            | "model"
            | "comfy"
            | "comfyui"
    ) {
        return true;
    }
    if let Some(rest) = lower
        .strip_prefix('e')
        .or_else(|| lower.strip_prefix("epoch"))
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_digit())
    {
        return true;
    }
    if let Some(rest) = lower.strip_prefix('v')
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        return true;
    }
    if let Some(rest) = lower
        .strip_prefix('r')
        .or_else(|| lower.strip_prefix("rank"))
        .or_else(|| lower.strip_prefix("step"))
        .or_else(|| lower.strip_prefix("steps"))
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_digit())
    {
        return true;
    }
    false
}

/// Generates candidate Hugging Face repo search queries from a `LoRA` filename.
#[must_use]
pub fn hf_search_queries(file: &str) -> Vec<String> {
    let base = file_basename(file).trim();
    let stem = strip_weight_ext(base).trim();
    if stem.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut push_unique = |s: String| {
        let trimmed = s.trim();
        if trimmed.len() >= 3 && !out.iter().any(|existing: &String| existing == trimmed) {
            out.push(trimmed.to_owned());
        }
    };

    // Strip trailing epoch / version / precision / lora tokens iteratively.
    let mut stripped = stem.to_owned();
    while let Some(pos) = stripped.rfind(['_', '-', ' ']) {
        let tail = &stripped[pos + 1..];
        if is_trailing_variant_token(tail) && pos >= 3 {
            stripped.truncate(pos);
        } else {
            break;
        }
    }
    if stripped != stem {
        push_unique(stripped.clone());
    }
    push_unique(stem.to_owned());

    // Space-separated fallback using the leading tokens.
    let tokens: Vec<&str> = stripped
        .split(['_', '-'])
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.len() >= 2 {
        push_unique(tokens.join(" "));
    }
    out
}

/// Finds the first Hugging Face model in `models` whose `siblings` list contains `file`'s basename.
#[must_use]
pub fn match_hf_sibling(models: &[Value], file: &str) -> Option<String> {
    let target = file_basename(file).trim().to_ascii_lowercase();
    if target.is_empty() {
        return None;
    }
    for model in models {
        let Some(id) = model.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(siblings) = model.get("siblings").and_then(Value::as_array) else {
            continue;
        };
        let matched = siblings.iter().any(|sib| {
            sib.get("rfilename")
                .and_then(Value::as_str)
                .is_some_and(|r| file_basename(r).to_ascii_lowercase() == target)
        });
        if matched {
            return Some(id.to_owned());
        }
    }
    None
}

/// Extracts readable metadata text from a `.safetensors` header without loading tensor data.
#[must_use]
pub fn parse_lora_safetensors_meta(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 8 {
        return None;
    }
    let header_len = usize::try_from(u64::from_le_bytes(bytes[..8].try_into().ok()?)).ok()?;
    if header_len == 0 || header_len > MAX_HEADER_BYTES || bytes.len() < 8 + header_len {
        return None;
    }
    let header: Value = serde_json::from_slice(&bytes[8..8 + header_len]).ok()?;
    let meta = header.get("__metadata__")?.as_object()?;

    let mut lines = Vec::new();
    let mut push_field = |label: &str, keys: &[&str]| {
        for key in keys {
            if let Some(val) = meta.get(*key).and_then(Value::as_str) {
                let trimmed = val.trim();
                if !trimmed.is_empty()
                    && !trimmed.starts_with("data:image/")
                    && trimmed.chars().count() <= 1000
                {
                    lines.push(format!("{label}: {trimmed}"));
                    return;
                }
            }
        }
    };

    push_field("Title", &["modelspec.title", "ss_output_name", "name"]);
    push_field(
        "Architecture",
        &["modelspec.architecture", "ss_base_model_version"],
    );
    push_field("Description", &["modelspec.description", "description"]);

    if let Some(raw_tags) = meta.get("ss_tag_frequency").and_then(Value::as_str)
        && let Ok(Value::Object(datasets)) = serde_json::from_str::<Value>(raw_tags)
    {
        let mut counts: HashMap<String, u64> = HashMap::new();
        for group in datasets.values() {
            if let Some(tags) = group.as_object() {
                for (tag, count) in tags {
                    let t = tag.trim();
                    if !t.is_empty() {
                        *counts.entry(t.to_owned()).or_insert(0) += count.as_u64().unwrap_or(1);
                    }
                }
            }
        }
        let mut sorted: Vec<(String, u64)> = counts.into_iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        if !sorted.is_empty() {
            lines.push("Training captions/tags:".to_owned());
            for (tag, _) in sorted.into_iter().take(8) {
                let short: String = tag.chars().take(300).collect();
                lines.push(format!("- {short}"));
            }
        }
    }

    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Reads only the JSON header of a `.safetensors` file on disk and parses its `LoRA` metadata.
#[must_use]
pub fn read_lora_safetensors_meta_file(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut len_buf = [0u8; 8];
    file.read_exact(&mut len_buf).ok()?;
    let header_len = usize::try_from(u64::from_le_bytes(len_buf)).ok()?;
    if header_len == 0 || header_len > MAX_HEADER_BYTES {
        return None;
    }
    let mut buf = vec![0u8; 8 + header_len];
    buf[..8].copy_from_slice(&len_buf);
    file.read_exact(&mut buf[8..]).ok()?;
    parse_lora_safetensors_meta(&buf)
}

/// Strips YAML frontmatter, images, and noise from a README and caps its character count.
#[must_use]
pub fn prepare_readme_excerpt(markdown: &str, max_chars: usize) -> String {
    let body = strip_yaml_frontmatter(markdown);
    let no_images = strip_markdown_images(body);
    let plain = strip_html(&no_images);
    let mut cleaned = Vec::new();
    let mut prev_blank = false;
    for raw_line in plain.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            if !prev_blank && !cleaned.is_empty() {
                cleaned.push(String::new());
            }
            prev_blank = true;
            continue;
        }
        prev_blank = false;
        cleaned.push(line.to_owned());
    }
    let joined = cleaned.join("\n");
    truncate_chars(joined.trim(), max_chars)
}

fn strip_yaml_frontmatter(markdown: &str) -> &str {
    let normalized = markdown.trim_start_matches('\u{feff}');
    let Some(rest) = normalized
        .strip_prefix("---\n")
        .or_else(|| normalized.strip_prefix("---\r\n"))
    else {
        return normalized;
    };
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        offset += line.len();
        let trimmed = line.trim();
        if trimmed == "---" || trimmed == "..." {
            let after = &rest[offset..];
            return if after.trim().is_empty() {
                normalized
            } else {
                after
            };
        }
    }
    normalized
}

fn strip_markdown_images(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'!'
            && i + 1 < bytes.len()
            && bytes[i + 1] == b'['
            && let Some(close_bracket) = text[i + 2..].find(']')
        {
            let after_bracket = i + 2 + close_bracket + 1;
            if text.as_bytes().get(after_bracket) == Some(&b'(')
                && let Some(close_paren) = text[after_bracket + 1..].find(')')
            {
                i = after_bracket + 1 + close_paren + 1;
                continue;
            }
        }
        let ch = text[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Strips HTML tags and decodes common HTML entities into plain text.
#[must_use]
pub fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut chars = html.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut tag = String::new();
            let mut closed = false;
            for tc in chars.by_ref() {
                if tc == '>' {
                    closed = true;
                    break;
                }
                if tag.len() < 32 {
                    tag.push(tc);
                }
            }
            if !closed {
                out.push('<');
                out.push_str(&tag);
                continue;
            }
            let name = tag
                .trim_start_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches('/')
                .to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "p" | "br" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
            ) {
                out.push('\n');
            }
        } else {
            out.push(ch);
        }
    }
    decode_html_entities(&out)
}

fn decode_html_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    text.chars().take(max_chars).collect()
}

/// Cleans an LLM summary into a single tooltip-ready line.
#[must_use]
pub fn clean_summary(raw: &str) -> Option<String> {
    let without_think = strip_think_blocks(raw);
    let mut parts = Vec::new();
    for line in without_think.lines() {
        let trimmed = line
            .trim()
            .trim_start_matches("- ")
            .trim_start_matches("* ")
            .trim_start_matches("・")
            .trim_start_matches("> ")
            .trim();
        if !trimmed.is_empty() {
            parts.push(trimmed);
        }
    }
    let joined = parts.join(" ");
    let collapsed = joined.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s = collapsed.as_str();
    loop {
        let next = s
            .strip_prefix('「')
            .and_then(|v| v.strip_suffix('」'))
            .or_else(|| s.strip_prefix('『').and_then(|v| v.strip_suffix('』')))
            .or_else(|| s.strip_prefix('"').and_then(|v| v.strip_suffix('"')))
            .or_else(|| s.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .or_else(|| s.strip_prefix('`').and_then(|v| v.strip_suffix('`')));
        match next {
            Some(inner) => s = inner.trim(),
            None => break,
        }
    }
    (!s.is_empty()).then(|| s.to_owned())
}

fn strip_think_blocks(raw: &str) -> String {
    let mut remaining = raw;
    let mut out = String::with_capacity(raw.len());
    loop {
        let lower = remaining.to_ascii_lowercase();
        let Some(start) = lower.find("<think>") else {
            out.push_str(remaining);
            break;
        };
        out.push_str(&remaining[..start]);
        let after_open = &remaining[start + "<think>".len()..];
        let after_lower = after_open.to_ascii_lowercase();
        if let Some(end) = after_lower.find("</think>") {
            remaining = &after_open[end + "</think>".len()..];
        } else {
            break;
        }
    }
    out
}

/// Infers the ComfyUI `models/loras` directory from an explicit flag or `video.refmods_dir`.
#[must_use]
pub fn infer_loras_dir(config: &Config, explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        return Some(dir.to_path_buf());
    }
    let refmods = config.video.refmods_dir.as_ref()?;
    let parent = refmods.parent()?;
    Some(parent.join("loras"))
}

fn yaml_quote_scalar(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn line_indent(line: &str) -> usize {
    line.bytes().take_while(|&b| b == b' ').count()
}

fn is_blank_or_comment(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

fn is_mapping_key(line: &str, key: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.strip_prefix(key).is_some_and(|rest| {
        rest.starts_with(':') && rest[1..].chars().next().is_none_or(char::is_whitespace)
    })
}

fn find_loras_block_range(
    lines: &[String],
    standalone: bool,
) -> Result<(usize, usize, usize), String> {
    if standalone {
        let first_item = lines
            .iter()
            .enumerate()
            .find(|(_, l)| !is_blank_or_comment(l))
            .ok_or_else(|| "standalone LoRA YAML has no entries".to_owned())?;
        let trimmed = first_item.1.trim_start();
        if !(trimmed == "-" || trimmed.starts_with("- ")) {
            return Err("standalone LoRA YAML must be a block sequence".into());
        }
        return Ok((first_item.0, lines.len(), line_indent(first_item.1)));
    }

    // Locate top-level `video:` section.
    let mut video_start = None;
    for (idx, line) in lines.iter().enumerate() {
        if !is_blank_or_comment(line) && line_indent(line) == 0 && is_mapping_key(line, "video") {
            video_start = Some(idx);
            break;
        }
    }
    let video_idx = video_start.ok_or_else(|| "no top-level `video:` section found".to_owned())?;
    let mut video_end = lines.len();
    for (idx, line) in lines.iter().enumerate().skip(video_idx + 1) {
        if !is_blank_or_comment(line) && line_indent(line) == 0 {
            video_end = idx;
            break;
        }
    }

    // Locate `loras:` inside `video:`.
    let mut loras_key = None;
    for (idx, line) in lines.iter().enumerate().take(video_end).skip(video_idx + 1) {
        if !is_blank_or_comment(line) && is_mapping_key(line, "loras") {
            loras_key = Some((idx, line_indent(line)));
            break;
        }
    }
    let (loras_idx, loras_indent) =
        loras_key.ok_or_else(|| "no `video.loras:` section found".to_owned())?;

    let mut first_item = None;
    let mut block_end = video_end;
    for (idx, line) in lines.iter().enumerate().take(video_end).skip(loras_idx + 1) {
        if is_blank_or_comment(line) {
            continue;
        }
        let ind = line_indent(line);
        let trimmed = line.trim_start();
        if first_item.is_none() {
            if ind < loras_indent
                || (ind == loras_indent && !(trimmed == "-" || trimmed.starts_with("- ")))
            {
                return Err("`video.loras` has no block-sequence items".into());
            }
            if !(trimmed == "-" || trimmed.starts_with("- ")) {
                return Err("`video.loras` must be a block sequence to patch in place".into());
            }
            first_item = Some((idx, ind));
        } else if let Some((_, item_indent)) = first_item
            && (ind < item_indent
                || (ind == item_indent && !(trimmed == "-" || trimmed.starts_with("- "))))
        {
            block_end = idx;
            break;
        }
    }
    let (start, item_indent) =
        first_item.ok_or_else(|| "`video.loras` has no entries".to_owned())?;
    Ok((start, block_end, item_indent))
}

fn find_item_ranges(
    lines: &[String],
    start: usize,
    end: usize,
    item_indent: usize,
) -> Vec<(usize, usize)> {
    let mut starts = Vec::new();
    for (idx, line) in lines.iter().enumerate().take(end).skip(start) {
        if is_blank_or_comment(line) {
            continue;
        }
        let trimmed = line.trim_start();
        if line_indent(line) == item_indent && (trimmed == "-" || trimmed.starts_with("- ")) {
            starts.push(idx);
        }
    }
    let mut ranges = Vec::with_capacity(starts.len());
    for (pos, &s) in starts.iter().enumerate() {
        let e = starts.get(pos + 1).copied().unwrap_or(end);
        ranges.push((s, e));
    }
    ranges
}

fn apply_field_patch(item_lines: &mut Vec<String>, item_indent: usize, key: &str, value: &str) {
    let formatted = yaml_quote_scalar(value);
    let field_indent = item_lines
        .iter()
        .skip(1)
        .find(|l| !is_blank_or_comment(l))
        .map_or(item_indent + 2, |l| line_indent(l));
    let indent_str = " ".repeat(field_indent);

    // Check if the first line itself holds `- <key>: ...`.
    if let Some(first) = item_lines.first() {
        let after_dash = first[item_indent..].trim_start_matches('-').trim_start();
        if is_mapping_key(after_dash, key) {
            let prefix = format!("{}- ", " ".repeat(item_indent));
            item_lines[0] = format!("{prefix}{key}: {formatted}");
            // Remove any continuation lines that belonged to a multi-line scalar under the first line.
            let mut remove_end = 1;
            while remove_end < item_lines.len() {
                let l = &item_lines[remove_end];
                if is_blank_or_comment(l) || line_indent(l) > field_indent {
                    remove_end += 1;
                } else {
                    break;
                }
            }
            while remove_end > 1 && is_blank_or_comment(&item_lines[remove_end - 1]) {
                remove_end -= 1;
            }
            if remove_end > 1 {
                item_lines.drain(1..remove_end);
            }
            return;
        }
    }

    // Check subsequent lines in this item for an existing `<key>:` entry.
    for idx in 1..item_lines.len() {
        let line = &item_lines[idx];
        if !is_blank_or_comment(line)
            && line_indent(line) == field_indent
            && is_mapping_key(line, key)
        {
            let mut end = idx + 1;
            while end < item_lines.len() {
                let l = &item_lines[end];
                if is_blank_or_comment(l) || line_indent(l) > field_indent {
                    end += 1;
                } else {
                    break;
                }
            }
            while end > idx + 1 && is_blank_or_comment(&item_lines[end - 1]) {
                end -= 1;
            }
            item_lines[idx] = format!("{indent_str}{key}: {formatted}");
            if end > idx + 1 {
                item_lines.drain(idx + 1..end);
            }
            return;
        }
    }

    // Insert right after the last non-blank/non-comment line of this item.
    let insert_at = item_lines
        .iter()
        .rposition(|l| !is_blank_or_comment(l))
        .map_or(item_lines.len(), |last| last + 1);
    item_lines.insert(insert_at, format!("{indent_str}{key}: {formatted}"));
}

/// Surgically updates `description` and/or `source` on matching `VideoLora` entries in YAML,
/// preserving comments and formatting, and round-trip validates the result.
pub fn patch_loras_yaml(
    yaml: &str,
    updates: &[LoraPatch],
    standalone: bool,
) -> Result<String, String> {
    let active: BTreeMap<usize, &LoraPatch> = updates
        .iter()
        .filter(|u| u.description.is_some() || u.source.is_some())
        .map(|u| (u.index, u))
        .collect();
    if active.is_empty() {
        return Ok(yaml.to_owned());
    }

    let line_ending = if yaml.contains("\r\n") { "\r\n" } else { "\n" };
    let trailing_newline = yaml.ends_with('\n');
    let mut lines: Vec<String> = yaml
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned())
        .collect();

    let (block_start, block_end, item_indent) = find_loras_block_range(&lines, standalone)?;
    let ranges = find_item_ranges(&lines, block_start, block_end, item_indent);

    for (&index, patch) in active.iter().rev() {
        let (start, end) = *ranges.get(index).ok_or_else(|| {
            format!(
                "LoRA index {index} out of range (found {} YAML items)",
                ranges.len()
            )
        })?;
        let mut item_lines = lines[start..end].to_vec();
        if let Some(desc) = &patch.description {
            apply_field_patch(&mut item_lines, item_indent, "description", desc);
        }
        if let Some(src) = &patch.source {
            apply_field_patch(&mut item_lines, item_indent, "source", src);
        }
        lines.splice(start..end, item_lines);
    }

    let mut patched = lines.join(line_ending);
    if trailing_newline {
        patched.push_str(line_ending);
    }

    verify_patched_yaml(&patched, &active, standalone)?;
    Ok(patched)
}

fn verify_patched_yaml(
    patched: &str,
    active: &BTreeMap<usize, &LoraPatch>,
    standalone: bool,
) -> Result<(), String> {
    let loras: Vec<VideoLora> = if standalone {
        serde_norway::from_str::<Option<Vec<VideoLora>>>(patched)
            .map_err(|e| format!("patched standalone YAML failed to parse: {e}"))?
            .unwrap_or_default()
    } else {
        config::parse(patched)
            .map_err(|e| format!("patched desk.yaml failed validation: {e}"))?
            .video
            .loras
    };
    for (&index, patch) in active {
        let lora = loras
            .get(index)
            .ok_or_else(|| format!("patched YAML missing LoRA entry {index}"))?;
        if let Some(desc) = &patch.description
            && lora.description.as_deref().map(str::trim) != Some(desc.trim())
        {
            return Err(format!(
                "patched YAML description mismatch at index {index}"
            ));
        }
        if let Some(src) = &patch.source
            && lora.source.as_deref().map(str::trim) != Some(src.trim())
        {
            return Err(format!("patched YAML source mismatch at index {index}"));
        }
    }
    Ok(())
}

/// Runs the mechanical `LoRA` description filler against default Hugging Face / Civitai endpoints.
pub async fn fill_loras(options: &Options) -> Result<FillReport, String> {
    fill_loras_with_endpoints(options, &Endpoints::default()).await
}

/// Runs the mechanical `LoRA` description filler against configurable external endpoints.
pub async fn fill_loras_with_endpoints(
    options: &Options,
    endpoints: &Endpoints,
) -> Result<FillReport, String> {
    let desk_yaml = std::fs::read_to_string(&options.config_path)
        .map_err(|e| format!("{}: {e}", options.config_path.display()))?;
    let desk_cfg =
        config::parse(&desk_yaml).map_err(|e| format!("{}: {e}", options.config_path.display()))?;

    let (target_path, target_yaml, loras, standalone) =
        if let Some(extra_path) = &options.loras_path {
            let raw = std::fs::read_to_string(extra_path)
                .map_err(|e| format!("{}: {e}", extra_path.display()))?;
            let mut check_cfg = desk_cfg.clone();
            check_cfg.video.loras.clear();
            config::merge_video_loras_yaml(&mut check_cfg, &raw)
                .map_err(|e| format!("{}: {e}", extra_path.display()))?;
            (extra_path.clone(), raw, check_cfg.video.loras, true)
        } else {
            (
                options.config_path.clone(),
                desk_yaml,
                desk_cfg.video.loras.clone(),
                false,
            )
        };

    let loras_dir = infer_loras_dir(&desk_cfg, options.loras_dir.as_deref());
    let http = Client::builder()
        .user_agent(CHROME_UA)
        .timeout(HTTP_TIMEOUT)
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))?;

    let mut patches = Vec::new();
    let mut items = Vec::with_capacity(loras.len());

    for (index, lora) in loras.iter().enumerate() {
        if !options.force && lora.description.is_some() {
            items.push(ItemOutcome {
                name: lora.name.clone(),
                status: ItemStatus::Skipped,
            });
            continue;
        }
        let resolved = resolve_metadata(&http, endpoints, lora, loras_dir.as_deref()).await;
        let Some((context, origin, discovered_source)) = resolved else {
            items.push(ItemOutcome {
                name: lora.name.clone(),
                status: ItemStatus::NoMetadata,
            });
            continue;
        };
        match summarize_with_llm(
            &http,
            &desk_cfg.llm.url,
            desk_cfg.llm.model.as_deref(),
            lora,
            &context,
        )
        .await
        {
            Ok(description) => {
                let source_update = if lora.source.is_none() {
                    discovered_source.clone()
                } else {
                    None
                };
                patches.push(LoraPatch {
                    index,
                    description: Some(description.clone()),
                    source: source_update.clone(),
                });
                items.push(ItemOutcome {
                    name: lora.name.clone(),
                    status: ItemStatus::Updated {
                        description,
                        source: source_update,
                        origin,
                    },
                });
            }
            Err(err) => {
                items.push(ItemOutcome {
                    name: lora.name.clone(),
                    status: ItemStatus::Failed(err),
                });
            }
        }
    }

    let wrote = if !options.dry_run && !patches.is_empty() {
        let updated_yaml = patch_loras_yaml(&target_yaml, &patches, standalone)?;
        write_atomic(&target_path, updated_yaml.as_bytes())?;
        true
    } else {
        false
    };

    Ok(FillReport {
        target_path,
        wrote,
        items,
    })
}

async fn resolve_metadata(
    http: &Client,
    endpoints: &Endpoints,
    lora: &VideoLora,
    loras_dir: Option<&Path>,
) -> Option<(String, MetadataOrigin, Option<String>)> {
    // Tier 1: explicit `source` in YAML.
    if let Some(raw_source) = &lora.source {
        match parse_source(raw_source) {
            Some(Source::HuggingFace(repo)) => {
                if let Some(text) = fetch_hf_repo_text(http, &endpoints.hf_base, &repo).await {
                    return Some((text, MetadataOrigin::HuggingFace, None));
                }
            }
            Some(Source::CivitaiModel(model_id)) => {
                if let Some(text) =
                    fetch_civitai_model_text(http, &endpoints.civitai_base, model_id).await
                {
                    return Some((text, MetadataOrigin::Civitai, None));
                }
            }
            None => {}
        }
    }

    // Tier 2a: search Hugging Face by filename stem and verify exact filename in `siblings`.
    if lora.source.is_none()
        && let Some(repo) = search_hf_repo_for_file(http, &endpoints.hf_base, &lora.file).await
        && let Some(text) = fetch_hf_repo_text(http, &endpoints.hf_base, &repo).await
    {
        return Some((text, MetadataOrigin::HuggingFace, Some(repo)));
    }

    let local_file = loras_dir
        .map(|dir| dir.join(&lora.file))
        .filter(|p| p.is_file());

    // Tier 2b: Civitai SHA-256 hash lookup when local file exists.
    if lora.source.is_none()
        && let Some(path) = &local_file
        && let Ok(hash) = hash_file_sha256(path.clone()).await
        && let Some((text, source_url)) =
            fetch_civitai_by_hash(http, &endpoints.civitai_base, &hash).await
    {
        return Some((text, MetadataOrigin::Civitai, source_url));
    }

    // Tier 3: local `.safetensors` header metadata fallback.
    if let Some(path) = local_file
        && let Ok(Some(meta)) =
            tokio::task::spawn_blocking(move || read_lora_safetensors_meta_file(&path)).await
    {
        return Some((meta, MetadataOrigin::SafetensorsHeader, None));
    }

    None
}

async fn search_hf_repo_for_file(http: &Client, hf_base: &str, file: &str) -> Option<String> {
    let base = hf_base.trim_end_matches('/');
    for query in hf_search_queries(file) {
        let resp = http
            .get(format!("{base}/api/models"))
            .query(&[
                ("search", query.as_str()),
                ("limit", "10"),
                ("full", "true"),
            ])
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            continue;
        }
        let Ok(models) = resp.json::<Vec<Value>>().await else {
            continue;
        };
        if let Some(repo) = match_hf_sibling(&models, file) {
            return Some(repo);
        }
    }
    None
}

async fn fetch_hf_repo_text(http: &Client, hf_base: &str, repo: &str) -> Option<String> {
    let base = hf_base.trim_end_matches('/');
    if let Ok(resp) = http
        .get(format!("{base}/{repo}/raw/main/README.md"))
        .send()
        .await
        && resp.status().is_success()
        && let Ok(body) = resp.text().await
    {
        let excerpt = prepare_readme_excerpt(&body, MAX_EXCERPT_CHARS);
        if !excerpt.is_empty() {
            return Some(format!("Repository: {repo}\n\n{excerpt}"));
        }
    }
    // Fallback to HF model API metadata if README is absent.
    let resp = http
        .get(format!("{base}/api/models/{repo}"))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let meta: Value = resp.json().await.ok()?;
    let tags: Vec<&str> = meta
        .get("tags")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).take(20).collect())
        .unwrap_or_default();
    let card_desc = meta
        .pointer("/cardData/description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let mut parts = vec![format!("Repository: {repo}")];
    if !card_desc.is_empty() {
        parts.push(card_desc.to_owned());
    }
    if !tags.is_empty() {
        parts.push(format!("Tags: {}", tags.join(", ")));
    }
    (parts.len() > 1).then(|| truncate_chars(&parts.join("\n"), MAX_EXCERPT_CHARS))
}

async fn fetch_civitai_by_hash(
    http: &Client,
    civitai_base: &str,
    sha256_hex: &str,
) -> Option<(String, Option<String>)> {
    let base = civitai_base.trim_end_matches('/');
    let resp = http
        .get(format!("{base}/api/v1/model-versions/by-hash/{sha256_hex}"))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let ver: Value = resp.json().await.ok()?;
    let model_id = ver.get("modelId").and_then(Value::as_u64);
    let mut parts = Vec::new();
    if let Some(model_name) = ver.pointer("/model/name").and_then(Value::as_str) {
        parts.push(format!("Model: {}", model_name.trim()));
    }
    if let Some(ver_name) = ver.get("name").and_then(Value::as_str) {
        parts.push(format!("Version: {}", ver_name.trim()));
    }
    if let Some(words) = ver.get("trainedWords").and_then(Value::as_array) {
        let list: Vec<&str> = words
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(10)
            .collect();
        if !list.is_empty() {
            parts.push(format!("Trigger words: {}", list.join(", ")));
        }
    }
    if let Some(desc) = ver.get("description").and_then(Value::as_str) {
        let plain = strip_html(desc);
        if !plain.trim().is_empty() {
            parts.push(plain.trim().to_owned());
        }
    }
    if let Some(id) = model_id
        && let Some(model_text) = fetch_civitai_model_text(http, civitai_base, id).await
    {
        parts.push(model_text);
    }
    let combined = truncate_chars(parts.join("\n\n").trim(), MAX_EXCERPT_CHARS);
    let source_url = model_id.map(|id| format!("https://civitai.com/models/{id}"));
    (!combined.is_empty()).then_some((combined, source_url))
}

async fn fetch_civitai_model_text(
    http: &Client,
    civitai_base: &str,
    model_id: u64,
) -> Option<String> {
    let base = civitai_base.trim_end_matches('/');
    let resp = http
        .get(format!("{base}/api/v1/models/{model_id}"))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let model: Value = resp.json().await.ok()?;
    let mut parts = Vec::new();
    if let Some(name) = model.get("name").and_then(Value::as_str) {
        parts.push(format!("Model: {}", name.trim()));
    }
    if let Some(tags) = model.get("tags").and_then(Value::as_array) {
        let list: Vec<&str> = tags.iter().filter_map(Value::as_str).take(15).collect();
        if !list.is_empty() {
            parts.push(format!("Tags: {}", list.join(", ")));
        }
    }
    if let Some(desc) = model.get("description").and_then(Value::as_str) {
        let plain = strip_html(desc);
        if !plain.trim().is_empty() {
            parts.push(plain.trim().to_owned());
        }
    }
    let combined = truncate_chars(parts.join("\n\n").trim(), MAX_EXCERPT_CHARS);
    (!combined.is_empty()).then_some(combined)
}

async fn hash_file_sha256(path: PathBuf) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        use std::fmt::Write as _;

        let mut file = File::open(&path).map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = file.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        let digest = hasher.finalize();
        let mut hex = String::with_capacity(digest.len() * 2);
        for b in digest {
            let _ = write!(&mut hex, "{b:02x}");
        }
        Ok(hex)
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn summarize_with_llm(
    http: &Client,
    llm_url: &str,
    model: Option<&str>,
    lora: &VideoLora,
    context: &str,
) -> Result<String, String> {
    let user_msg = format!(
        "表示名: {}\nファイル名: {}\n強度: {}\n\n--- 元情報 ---\n{}",
        lora.name, lora.file, lora.strength, context
    );
    let messages = json!([
        { "role": "system", "content": SYSTEM_PROMPT },
        { "role": "user", "content": user_msg }
    ]);
    let schema = serde_json::value::RawValue::from_string(crate::rewrite::object(&[(
        "description",
        r#"{"type":"string"}"#.to_owned(),
    )]))
    .map_err(|e| format!("failed to build JSON schema: {e}"))?;
    let body = crate::rewrite::Body::new(model, messages, 0.2, 1, "lora_description", schema, 512);
    let url = format!("{}/chat/completions", llm_url.trim_end_matches('/'));
    let resp = http
        .post(&url)
        .json(&body)
        .timeout(LLM_TIMEOUT)
        .send()
        .await
        .map_err(|e| format!("LLM request failed ({url}): {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let snippet: String = resp
            .text()
            .await
            .unwrap_or_default()
            .chars()
            .take(200)
            .collect();
        return Err(format!("LLM returned HTTP {status}: {snippet}"));
    }
    let reply: Value = resp
        .json()
        .await
        .map_err(|e| format!("invalid LLM JSON reply: {e}"))?;
    let raw = reply
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .ok_or_else(|| "LLM reply missing choices[0].message.content".to_owned())?;
    if let Ok(parsed) = serde_json::from_str::<Value>(raw)
        && let Some(desc) = parsed.get("description").and_then(Value::as_str)
        && let Some(clean) = clean_summary(desc)
    {
        return Ok(clean);
    }
    clean_summary(raw).ok_or_else(|| "LLM returned an empty summary".to_owned())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("loras.yaml");
    let tmp = parent.join(format!(".{file_name}.tmp.{}", std::process::id()));
    let mut f = File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    f.write_all(bytes)
        .and_then(|()| f.sync_all())
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", tmp.display())
        })?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("rename {} -> {}: {e}", tmp.display(), path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        extract::Query,
        routing::{get, post},
    };
    use serde_json::json;
    use tokio::net::TcpListener;

    fn fake_safetensors(meta: &Value) -> Vec<u8> {
        let header = json!({ "__metadata__": meta }).to_string();
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(header.as_bytes());
        bytes
    }

    #[test]
    fn parses_hf_and_civitai_sources() {
        assert_eq!(
            parse_source("banyenbkk/H3_Image_Reference_Fidelity"),
            Some(Source::HuggingFace(
                "banyenbkk/H3_Image_Reference_Fidelity".into()
            ))
        );
        assert_eq!(
            parse_source(
                "https://huggingface.co/banyenbkk/H3_Image_Reference_Fidelity/blob/main/H3_Image_Fidelity_E10.safetensors?download=true"
            ),
            Some(Source::HuggingFace(
                "banyenbkk/H3_Image_Reference_Fidelity".into()
            ))
        );
        assert_eq!(
            parse_source("https://hf.co/user/my-lora#section"),
            Some(Source::HuggingFace("user/my-lora".into()))
        );
        assert_eq!(
            parse_source("https://civitai.com/models/123456/cool-style?modelVersionId=789"),
            Some(Source::CivitaiModel(123_456))
        );
        assert_eq!(parse_source("not-a-source"), None);
        assert_eq!(parse_source("https://example.com/a/b"), None);
    }

    #[test]
    fn derives_hf_search_queries_from_filename() {
        let queries = hf_search_queries("H3/H3_Image_Fidelity_E10.safetensors");
        assert!(
            queries.iter().any(|q| q == "H3_Image_Fidelity"),
            "expected stripped stem in {queries:?}"
        );
        assert!(
            queries.iter().any(|q| q == "H3_Image_Fidelity_E10"),
            "expected full stem in {queries:?}"
        );

        let v_queries = hf_search_queries("minimax_h3_camera_orbit_v1_bf16.safetensors");
        assert!(
            v_queries.iter().any(|q| q == "minimax_h3_camera_orbit"),
            "expected version/dtype stripped in {v_queries:?}"
        );
    }

    #[test]
    fn matches_hf_model_only_when_exact_filename_is_in_siblings() {
        let models = vec![
            json!({
                "id": "other/wrong-repo",
                "siblings": [{"rfilename": "other.safetensors"}]
            }),
            json!({
                "id": "banyenbkk/H3_Image_Reference_Fidelity",
                "siblings": [
                    {"rfilename": "README.md"},
                    {"rfilename": "weights/H3_Image_Fidelity_E10.safetensors"}
                ]
            }),
        ];
        assert_eq!(
            match_hf_sibling(&models, "H3/H3_Image_Fidelity_E10.safetensors"),
            Some("banyenbkk/H3_Image_Reference_Fidelity".into())
        );
        assert_eq!(match_hf_sibling(&models, "missing.safetensors"), None);
    }

    #[test]
    fn extracts_safetensors_meta_skipping_base64_thumbnails() {
        let bytes = fake_safetensors(&json!({
            "modelspec.title": "orbit_lora",
            "modelspec.architecture": "MiniMax-H3",
            "modelspec.thumbnail": "data:image/jpeg;base64,/9j/4AAQSkZJRg==",
            "ss_tag_frequency": "{\"1_dataset\": {\"One frozen instant. Only the camera moves in a 360 orbit.\": 12}}"
        }));
        let text = parse_lora_safetensors_meta(&bytes).expect("meta extracted");
        assert!(text.contains("orbit_lora"), "{text}");
        assert!(text.contains("360 orbit"), "{text}");
        assert!(!text.contains("data:image/jpeg"), "{text}");
    }

    #[test]
    fn cleans_readme_html_and_llm_summary() {
        let readme = "---\nlicense: mit\ntags:\n- lora\n---\n# Title\n\n![img](a.png)\nPreserve face and skin tone.\n";
        let excerpt = prepare_readme_excerpt(readme, 200);
        assert!(!excerpt.contains("license: mit"), "{excerpt}");
        assert!(!excerpt.contains("![img]"), "{excerpt}");
        assert!(
            excerpt.contains("Preserve face and skin tone."),
            "{excerpt}"
        );

        let plain = strip_html("<p>Keeps <b>face</b> &amp; colors.<br/>Works with H3.</p>");
        assert!(plain.contains("Keeps face & colors."), "{plain}");
        assert!(plain.contains("Works with H3."), "{plain}");

        assert_eq!(
            clean_summary("<think>reasoning...</think>\n「設定画の肌色や顔立ちを保ちます」\n"),
            Some("設定画の肌色や顔立ちを保ちます".into())
        );
        assert_eq!(clean_summary("   \n  "), None);
    }

    #[test]
    fn patches_desk_yaml_preserving_comments_and_other_sections() {
        let yaml = "\
# Main desk settings
comfyui: http://127.0.0.1:8188
llm:
  url: http://127.0.0.1:8000/v1
model:
  unet: tri.safetensors
  text_encoder: te.safetensors
  video_vae: vae.safetensors
  audio_vae: audio.safetensors
  sampler: euler
  steps: 8
  scheduler: simple
video:
  # Keep this comment
  loras:
    - name: 360° 回転 LoRA
      file: minimax_h3_flf2v_lora_v1.safetensors
      strength: 1.0
      orbit: true
    - name: 参照忠実度 LoRA
      file: H3/H3_Image_Fidelity_E10.safetensors
      strength: 1.0
      description: 古い説明
";
        let patched = patch_loras_yaml(
            yaml,
            &[
                LoraPatch {
                    index: 0,
                    description: Some("被写体を静止させたままカメラだけ360°回す".into()),
                    source: None,
                },
                LoraPatch {
                    index: 1,
                    description: Some("照明変化でも設定画の肌色・顔立ちを保つ".into()),
                    source: Some("banyenbkk/H3_Image_Reference_Fidelity".into()),
                },
            ],
            false,
        )
        .expect("patch desk.yaml");

        assert!(patched.contains("# Main desk settings"), "{patched}");
        assert!(patched.contains("# Keep this comment"), "{patched}");
        let cfg = config::parse(&patched).expect("round-trip valid config");
        assert_eq!(
            cfg.video.loras[0].description.as_deref(),
            Some("被写体を静止させたままカメラだけ360°回す")
        );
        assert_eq!(
            cfg.video.loras[1].description.as_deref(),
            Some("照明変化でも設定画の肌色・顔立ちを保つ")
        );
        assert_eq!(
            cfg.video.loras[1].source.as_deref(),
            Some("banyenbkk/H3_Image_Reference_Fidelity")
        );
    }

    #[test]
    fn patches_standalone_loras_yaml_preserving_comments() {
        let yaml = "\
# Instance-specific LoRAs
- name: Style A
  file: style_a.safetensors
  strength: 0.8
- name: Motion B
  file: motion_b.safetensors
";
        let patched = patch_loras_yaml(
            yaml,
            &[LoraPatch {
                index: 1,
                description: Some("カメラの動きを滑らかにする: テスト用".into()),
                source: Some("owner/motion-b".into()),
            }],
            true,
        )
        .expect("patch standalone loras yaml");

        assert!(patched.contains("# Instance-specific LoRAs"), "{patched}");
        let parsed: Vec<VideoLora> =
            serde_norway::from_str(&patched).expect("round-trip valid standalone yaml");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].description, None);
        assert_eq!(
            parsed[1].description.as_deref(),
            Some("カメラの動きを滑らかにする: テスト用")
        );
        assert_eq!(parsed[1].source.as_deref(), Some("owner/motion-b"));
    }

    async fn spawn_mock_fill_server(civitai_hash: String) -> (String, tokio::task::JoinHandle<()>) {
        let app = Router::new()
            .route(
                "/api/models",
                get(|Query(params): Query<HashMap<String, String>>| async move {
                    let q = params.get("search").map_or("", String::as_str);
                    if q == "H3_Image_Fidelity" {
                        axum::Json(json!([{
                            "id": "banyenbkk/H3_Image_Reference_Fidelity",
                            "siblings": [{"rfilename": "H3_Image_Fidelity_E10.safetensors"}]
                        }]))
                    } else {
                        axum::Json(json!([]))
                    }
                }),
            )
            .route(
                "/banyenbkk/H3_Image_Reference_Fidelity/raw/main/README.md",
                get(|| async {
                    "# Reference Fidelity\nPreserves face and colors across lighting changes."
                }),
            )
            .route(
                "/api/v1/model-versions/by-hash/{hash}",
                get(move |axum::extract::Path(h): axum::extract::Path<String>| {
                    let expected = civitai_hash.clone();
                    async move {
                        if h == expected {
                            (
                                axum::http::StatusCode::OK,
                                axum::Json(json!({
                                    "modelId": 4242,
                                    "name": "v1",
                                    "model": { "name": "Cinematic Lighting" },
                                    "description": "<p>Adds dramatic rim lighting.</p>"
                                })),
                            )
                        } else {
                            (axum::http::StatusCode::NOT_FOUND, axum::Json(json!({})))
                        }
                    }
                }),
            )
            .route(
                "/api/v1/models/4242",
                get(|| async {
                    axum::Json(json!({
                        "name": "Cinematic Lighting",
                        "description": "<p>Dramatic cinema lighting for video.</p>"
                    }))
                }),
            )
            .route(
                "/v1/chat/completions",
                post(|axum::Json(body): axum::Json<Value>| async move {
                    assert_eq!(
                        body["chat_template_kwargs"]["enable_thinking"],
                        json!(false),
                        "thinking must be disabled for local-llm"
                    );
                    assert!(
                        body.get("reasoning_effort").is_none(),
                        "reasoning_effort must not be mixed with enable_thinking"
                    );
                    let prompt = body["messages"][1]["content"].as_str().unwrap_or("");
                    let reply = if prompt.contains("Preserves face and colors") {
                        "照明変化でも設定画の肌色と顔立ちを崩れにくくする"
                    } else if prompt.contains("Dramatic cinema lighting") {
                        "映画のような立体感のある逆光・リムライトを加える"
                    } else if prompt.contains("360 camera orbit") {
                        "被写体を止めたままカメラだけ360度回り込む"
                    } else {
                        "不明なLoRA"
                    };
                    axum::Json(json!({
                        "choices": [{
                            "message": {
                                "content": json!({ "description": reply }).to_string()
                            }
                        }]
                    }))
                }),
            );

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (format!("http://{addr}"), server)
    }

    #[tokio::test]
    async fn fills_standalone_loras_via_hf_civitai_and_safetensors_end_to_end() {
        let dir = tempfile::tempdir().expect("tempdir");
        let loras_dir = dir.path().join("loras");
        std::fs::create_dir_all(loras_dir.join("H3")).expect("mkdir");

        // Local safetensors #1: matched via Civitai SHA-256 hash.
        let civitai_bytes = fake_safetensors(&json!({"name": "civitai_style"}));
        let civitai_path = loras_dir.join("civitai_style.safetensors");
        std::fs::write(&civitai_path, &civitai_bytes).expect("write civitai lora");
        let civitai_hash = hash_file_sha256(civitai_path).await.expect("hash");

        // Local safetensors #2: only available via header metadata fallback.
        let local_bytes = fake_safetensors(&json!({
            "ss_tag_frequency": "{\"1\": {\"One frozen instant. 360 camera orbit.\": 5}}"
        }));
        std::fs::write(loras_dir.join("local_orbit.safetensors"), &local_bytes)
            .expect("write local lora");

        let (base, server) = spawn_mock_fill_server(civitai_hash).await;
        let desk_path = dir.path().join("desk.yaml");
        let desk_yaml = SAMPLE.replace("http://127.0.0.1:8000/v1", &format!("{base}/v1"));
        std::fs::write(&desk_path, desk_yaml).expect("write desk.yaml");

        let extra_path = dir.path().join("extra-loras.yaml");
        std::fs::write(
            &extra_path,
            "# Standalone LoRA list\n\
- name: 既存の LoRA\n  file: keep.safetensors\n  description: 手書きの説明を維持する\n\
- name: 参照忠実度 LoRA\n  file: H3/H3_Image_Fidelity_E10.safetensors\n\
- name: シネマ照明 LoRA\n  file: civitai_style.safetensors\n\
- name: 360° 回転 LoRA\n  file: local_orbit.safetensors\n",
        )
        .expect("write extra-loras.yaml");

        let report = fill_loras_with_endpoints(
            &Options {
                config_path: desk_path,
                loras_path: Some(extra_path.clone()),
                loras_dir: Some(loras_dir),
                force: false,
                dry_run: false,
            },
            &Endpoints {
                hf_base: base.clone(),
                civitai_base: base,
            },
        )
        .await
        .expect("fill_loras succeeds");

        server.abort();
        assert!(report.wrote, "should write updated YAML");
        assert_eq!(report.items[0].status, ItemStatus::Skipped);
        assert!(matches!(
            report.items[1].status,
            ItemStatus::Updated {
                origin: MetadataOrigin::HuggingFace,
                ..
            }
        ));
        assert!(matches!(
            report.items[2].status,
            ItemStatus::Updated {
                origin: MetadataOrigin::Civitai,
                ..
            }
        ));
        assert!(matches!(
            report.items[3].status,
            ItemStatus::Updated {
                origin: MetadataOrigin::SafetensorsHeader,
                ..
            }
        ));

        let updated_raw = std::fs::read_to_string(&extra_path).expect("read updated");
        assert!(
            updated_raw.contains("# Standalone LoRA list"),
            "{updated_raw}"
        );
        let parsed: Vec<VideoLora> =
            serde_norway::from_str(&updated_raw).expect("valid updated standalone yaml");
        assert_eq!(
            parsed[0].description.as_deref(),
            Some("手書きの説明を維持する")
        );
        assert_eq!(
            parsed[1].description.as_deref(),
            Some("照明変化でも設定画の肌色と顔立ちを崩れにくくする")
        );
        assert_eq!(
            parsed[1].source.as_deref(),
            Some("banyenbkk/H3_Image_Reference_Fidelity")
        );
        assert_eq!(
            parsed[2].source.as_deref(),
            Some("https://civitai.com/models/4242")
        );
        assert_eq!(
            parsed[3].description.as_deref(),
            Some("被写体を止めたままカメラだけ360度回り込む")
        );
    }

    #[test]
    fn infers_loras_dir_from_explicit_flag_or_refmods_sibling() {
        let yaml = format!("{SAMPLE}video:\n  refmods_dir: /srv/comfy/models/refmods\n");
        let cfg = config::parse(&yaml).expect("valid config");
        assert_eq!(
            infer_loras_dir(&cfg, None),
            Some(PathBuf::from("/srv/comfy/models/loras"))
        );
        assert_eq!(
            infer_loras_dir(&cfg, Some(Path::new("/custom/loras"))),
            Some(PathBuf::from("/custom/loras"))
        );
    }

    const SAMPLE: &str = "\
comfyui: http://127.0.0.1:8188
llm:
  url: http://127.0.0.1:8000/v1
model:
  unet: u.safetensors
  text_encoder: te.safetensors
  video_vae: v.safetensors
  audio_vae: a.safetensors
  steps: 8
  sampler: euler
  scheduler: simple
";
}
