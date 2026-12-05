//! `RefMod` directory zoning, local metadata persistence (`<state_dir>/refmods.json`),
//! and lightweight `.safetensors` header inspection.
//!
//! `ComfyUI-MiniMaxH3Mod` stores reusable reference bundles under `models/refmods/` (optionally
//! inside relative subfolders). This module keeps the pure path-zoning rules, the side-metadata
//! store (appearance descriptions, source asset IDs, hidden built-in entries), and safe file
//! rename/delete helpers isolated from HTTP and ComfyUI networking.
use crate::shot;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// Metadata store filename inside `state_dir`.
pub const STORE_FILE: &str = "refmods.json";
/// Maximum `.safetensors` header size read into memory (4 MiB is far larger than any metadata header).
const MAX_HEADER_BYTES: usize = 4 * 1024 * 1024;
/// Subdirectory names reserved by `ComfyUI-MiniMaxH3Mod` or filesystem tooling.
const RESERVED_SEGMENTS: &[&str] = &["graph_presets", ".git", "__pycache__"];

/// Normalizes a configured `RefMod` subfolder path (`""` for the root `models/refmods/` directory,
/// or a clean relative path like `"alt"` or `"team/a"` without leading/trailing slashes or `..`).
#[must_use]
pub fn normalize_dir(raw: &str) -> Option<String> {
    let trimmed = raw.trim().replace('\\', "/");
    let trimmed = trimmed.trim_matches('/');
    if trimmed.is_empty() {
        return Some(String::new());
    }
    if trimmed.len() > 100
        || trimmed.contains('\0')
        || trimmed.chars().any(char::is_control)
        || trimmed.contains(':')
    {
        return None;
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty()
            || seg == "."
            || seg == ".."
            || RESERVED_SEGMENTS.contains(&seg)
            || !seg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        {
            return None;
        }
        parts.push(seg);
    }
    Some(parts.join("/"))
}

/// Returns the normalized directory prefix of a `RefMod` name (`""` for `"hero"`, `"sub"` for
/// `"sub/hero"`, `"a/b"` for `"a/b/hero"`).
#[must_use]
pub fn dir_of(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Returns the filename stem (the segment after the final `/`) of a `RefMod` name.
#[must_use]
pub fn stem_of(name: &str) -> &str {
    name.rsplit_once('/').map_or(name, |(_, stem)| stem)
}

/// Joins a normalized save directory (`""` or `"sub"`) with a validated `RefMod` stem.
#[must_use]
pub fn qualified_name(dir: &str, stem: &str) -> String {
    if dir.is_empty() {
        stem.to_owned()
    } else {
        format!("{dir}/{stem}")
    }
}

/// Whether `name` is valid and sits directly inside one of `allowed_dirs`.
///
/// For example, when `allowed_dirs` is `[""]`, `"hero"` is allowed while `"sub/hero"` is denied;
/// when `allowed_dirs` is `["", "sub"]`, both `"hero"` and `"sub/hero"` are allowed while
/// `"other/hero"` is denied.
#[must_use]
pub fn allowed_in_dirs(name: &str, allowed_dirs: &[String]) -> bool {
    if !shot::valid_refmod_name(name) {
        return false;
    }
    let dir = dir_of(name);
    allowed_dirs.iter().any(|allowed| allowed == dir)
}

/// Whether an existing `RefMod` may be overwritten in place by this instance: it must be a
/// managed file on disk inside this instance's configured `refmod_save_dir` (so an isolated
/// instance never overwrites a shared root `RefMod`).
#[must_use]
pub fn can_overwrite(name: &str, can_manage: bool, save_dir: &str) -> bool {
    can_manage && shot::valid_refmod_name(name) && dir_of(name) == save_dir
}

/// Returns the file's last-modified time as Unix seconds, when available.
#[must_use]
pub fn file_modified_unix(path: &Path) -> Option<u64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

/// Parsed metadata from the JSON header of a `ComfyUI-MiniMaxH3Mod` `.safetensors` file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SafetensorsMeta {
    pub kind: Option<String>,
    pub tokens: Option<u64>,
    pub members: Option<usize>,
    pub visual_indices: Vec<usize>,
    pub description: Option<String>,
}

/// Extracts `RefMod` metadata from the start of a `.safetensors` byte stream without allocating
/// any tensor buffers.
#[must_use]
pub fn parse_safetensors_meta(bytes: &[u8]) -> Option<SafetensorsMeta> {
    if bytes.len() < 8 {
        return None;
    }
    let header_len = usize::try_from(u64::from_le_bytes(bytes[..8].try_into().ok()?)).ok()?;
    if header_len == 0 || header_len > MAX_HEADER_BYTES || bytes.len() < 8 + header_len {
        return None;
    }
    let header: Value = serde_json::from_slice(&bytes[8..8 + header_len]).ok()?;
    let raw_meta = header.pointer("/__metadata__/refmod_meta")?.as_str()?;
    let meta: Value = serde_json::from_str(raw_meta).ok()?;
    let kind = meta.get("kind").and_then(Value::as_str).map(str::to_owned);
    if kind.as_deref() == Some("bundle") {
        let members_arr = meta.get("members").and_then(Value::as_array)?;
        let mut total_tokens: u64 = 0;
        let mut visual_indices = Vec::new();
        let mut description = None;
        for (idx, m) in members_arr.iter().enumerate() {
            let t = m.get("latent_t").and_then(Value::as_u64).unwrap_or(0);
            let mkind = m.get("kind").and_then(Value::as_str).unwrap_or("");
            if mkind == "audio" {
                total_tokens = total_tokens.saturating_add(t.saturating_mul(2));
            } else {
                visual_indices.push(idx);
                let h = m.get("latent_h").and_then(Value::as_u64).unwrap_or(0);
                let w = m.get("latent_w").and_then(Value::as_u64).unwrap_or(0);
                total_tokens =
                    total_tokens.saturating_add(t.saturating_mul((h / 2).saturating_mul(w / 2)));
            }
            if description.is_none()
                && let Some(desc) = m.get("description").and_then(Value::as_str)
            {
                let trimmed = desc.trim();
                if !trimmed.is_empty() {
                    description = Some(trimmed.to_owned());
                }
            }
        }
        return Some(SafetensorsMeta {
            kind,
            tokens: (total_tokens > 0).then_some(total_tokens),
            members: Some(members_arr.len()),
            visual_indices,
            description,
        });
    }
    let t = meta.get("latent_t").and_then(Value::as_u64).unwrap_or(0);
    let (tokens, visual_indices) = if kind.as_deref() == Some("audio") {
        (t.saturating_mul(2), Vec::new())
    } else {
        let h = meta.get("latent_h").and_then(Value::as_u64).unwrap_or(0);
        let w = meta.get("latent_w").and_then(Value::as_u64).unwrap_or(0);
        (t.saturating_mul((h / 2).saturating_mul(w / 2)), vec![0])
    };
    let description = meta
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Some(SafetensorsMeta {
        kind,
        tokens: (tokens > 0).then_some(tokens),
        members: Some(1),
        visual_indices,
        description,
    })
}

/// Reads only the header of a `.safetensors` file on disk and parses its `RefMod` metadata.
#[must_use]
pub fn read_safetensors_meta_file(path: &Path) -> Option<SafetensorsMeta> {
    let mut file = File::open(path).ok()?;
    let mut len_buf = [0_u8; 8];
    file.read_exact(&mut len_buf).ok()?;
    let header_len = usize::try_from(u64::from_le_bytes(len_buf)).ok()?;
    if header_len == 0 || header_len > MAX_HEADER_BYTES {
        return None;
    }
    let mut buf = vec![0_u8; 8 + header_len];
    buf[..8].copy_from_slice(&len_buf);
    file.read_exact(&mut buf[8..]).ok()?;
    parse_safetensors_meta(&buf)
}

/// Local metadata stored per `RefMod` under `<state_dir>/refmods.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub assets: Vec<String>,
    #[serde(default)]
    pub resolution: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default)]
    pub created_unix: u64,
    #[serde(default)]
    pub updated_unix: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    entries: Vec<Entry>,
    #[serde(default)]
    hidden: Vec<String>,
}

/// In-memory index of `RefMod` side metadata and hidden built-in items.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Store {
    entries: Vec<Entry>,
    hidden: Vec<String>,
}

impl Store {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let kept: Kept = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut store = Self::new();
        for mut entry in kept.entries {
            if !shot::valid_refmod_name(&entry.name) || store.get(&entry.name).is_some() {
                continue;
            }
            trim_in_place(&mut entry.description);
            entry.assets.retain(|id| crate::assets::is_id(id));
            entry.category = crate::catalog::clean_category(&entry.category).unwrap_or_default();
            entry.tags = crate::catalog::clean_tags(&entry.tags);
            store.entries.push(entry);
        }
        for name in kept.hidden {
            if shot::valid_refmod_name(&name) && !store.hidden.contains(&name) {
                store.hidden.push(name);
            }
        }
        Ok(store)
    }

    #[must_use]
    pub fn json(&self) -> String {
        serde_json::to_string_pretty(&Kept {
            entries: self.entries.clone(),
            hidden: self.hidden.clone(),
        })
        .expect("refmod store serializes")
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    #[must_use]
    pub fn is_hidden(&self, name: &str) -> bool {
        self.hidden.iter().any(|h| h == name)
    }

    pub fn upsert(&mut self, mut entry: Entry) {
        trim_in_place(&mut entry.description);
        self.hidden.retain(|h| h != &entry.name);
        if entry.updated_unix == 0 {
            entry.updated_unix = entry.created_unix;
        }
        if let Some(existing) = self.entries.iter_mut().find(|e| e.name == entry.name) {
            if existing.created_unix > 0 {
                entry.created_unix = existing.created_unix;
            }
            if entry.category.is_empty() && !existing.category.is_empty() {
                entry.category.clone_from(&existing.category);
            }
            if entry.tags.is_empty() && !existing.tags.is_empty() {
                entry.tags.clone_from(&existing.tags);
            }
            *existing = entry;
        } else {
            self.entries.push(entry);
        }
    }

    pub fn set_catalog(
        &mut self,
        name: &str,
        category: Option<String>,
        tags: Option<Vec<String>>,
        updated_unix: u64,
    ) {
        if let Some(existing) = self.entries.iter_mut().find(|e| e.name == name) {
            if let Some(cat) = category {
                existing.category = cat;
            }
            if let Some(t) = tags {
                existing.tags = crate::catalog::clean_tags(&t);
            }
            if updated_unix > 0 {
                existing.updated_unix = updated_unix;
            }
        } else {
            self.entries.push(Entry {
                name: name.to_owned(),
                description: String::new(),
                assets: Vec::new(),
                resolution: None,
                category: category.unwrap_or_default(),
                tags: tags
                    .map(|t| crate::catalog::clean_tags(&t))
                    .unwrap_or_default(),
                created_unix: updated_unix,
                updated_unix,
            });
        }
    }

    pub fn set_description(&mut self, name: &str, description: &str, updated_unix: u64) {
        let trimmed = description.trim().to_owned();
        if let Some(existing) = self.entries.iter_mut().find(|e| e.name == name) {
            existing.description = trimmed;
            if updated_unix > 0 {
                existing.updated_unix = updated_unix;
            }
        } else {
            self.entries.push(Entry {
                name: name.to_owned(),
                description: trimmed,
                assets: Vec::new(),
                resolution: None,
                category: String::new(),
                tags: Vec::new(),
                created_unix: updated_unix,
                updated_unix,
            });
        }
    }

    pub fn set_assets(&mut self, name: &str, assets: Vec<String>, updated_unix: u64) {
        let valid: Vec<String> = assets
            .into_iter()
            .filter(|id| crate::assets::is_id(id))
            .collect();
        self.hidden.retain(|h| h != name);
        if let Some(existing) = self.entries.iter_mut().find(|e| e.name == name) {
            existing.assets = valid;
            if updated_unix > 0 {
                existing.updated_unix = updated_unix;
            }
        } else {
            self.entries.push(Entry {
                name: name.to_owned(),
                description: String::new(),
                assets: valid,
                resolution: None,
                category: String::new(),
                tags: Vec::new(),
                created_unix: updated_unix,
                updated_unix,
            });
        }
    }

    pub fn rename(&mut self, old_name: &str, new_name: &str) {
        self.hidden.retain(|h| h != old_name && h != new_name);
        if let Some(existing) = self.entries.iter_mut().find(|e| e.name == old_name) {
            new_name.clone_into(&mut existing.name);
        }
    }

    pub fn clone_entry(
        &mut self,
        src_name: &str,
        dst_name: &str,
        fallback_description: Option<&str>,
        now_unix: u64,
    ) {
        self.hidden.retain(|h| h != dst_name);
        let cloned = if let Some(src) = self.entries.iter().find(|e| e.name == src_name) {
            Entry {
                name: dst_name.to_owned(),
                description: src.description.clone(),
                assets: src.assets.clone(),
                resolution: src.resolution,
                category: src.category.clone(),
                tags: src.tags.clone(),
                created_unix: now_unix,
                updated_unix: now_unix,
            }
        } else {
            Entry {
                name: dst_name.to_owned(),
                description: fallback_description.unwrap_or("").trim().to_owned(),
                assets: Vec::new(),
                resolution: None,
                category: String::new(),
                tags: Vec::new(),
                created_unix: now_unix,
                updated_unix: now_unix,
            }
        };
        if let Some(existing) = self.entries.iter_mut().find(|e| e.name == dst_name) {
            *existing = cloned;
        } else {
            self.entries.push(cloned);
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.entries.retain(|e| e.name != name);
    }

    pub fn hide(&mut self, name: &str) {
        self.entries.retain(|e| e.name != name);
        if !self.hidden.iter().any(|h| h == name) {
            self.hidden.push(name.to_owned());
        }
    }
}

fn trim_in_place(value: &mut String) {
    let trimmed = value.trim();
    if trimmed.len() != value.len() {
        *value = String::from(trimmed);
    }
}

/// Resolves the `.safetensors` path for `name` inside `root`, rejecting any traversal outside `root`.
#[must_use]
pub fn safe_mod_file(root: &Path, name: &str) -> Option<PathBuf> {
    if !shot::valid_refmod_name(name) {
        return None;
    }
    let mut path = root.to_path_buf();
    for seg in name.split('/') {
        if RESERVED_SEGMENTS.contains(&seg) {
            return None;
        }
        path.push(seg);
    }
    let stem = path.file_name()?.to_str()?;
    path.set_file_name(format!("{stem}.safetensors"));
    Some(path)
}

/// Resolves the optional `.json` sidecar path for `name` inside `root`.
#[must_use]
pub fn safe_sidecar_file(root: &Path, name: &str) -> Option<PathBuf> {
    let mut path = safe_mod_file(root, name)?;
    path.set_extension("json");
    Some(path)
}

/// Renames a `RefMod` `.safetensors` (and optional `.json` sidecar) inside `root`.
pub fn rename_mod_files(root: &Path, old_name: &str, new_name: &str) -> Result<(), String> {
    let src =
        safe_mod_file(root, old_name).ok_or_else(|| "invalid source RefMod name".to_owned())?;
    let dst =
        safe_mod_file(root, new_name).ok_or_else(|| "invalid target RefMod name".to_owned())?;
    if !src.is_file() {
        return Err("RefMod file not found in managed directory".into());
    }
    if dst.exists() {
        return Err("a RefMod with that name already exists".into());
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::rename(&src, &dst).map_err(|e| e.to_string())?;
    if let (Some(src_js), Some(dst_js)) = (
        safe_sidecar_file(root, old_name),
        safe_sidecar_file(root, new_name),
    ) && src_js.is_file()
    {
        let _ = fs::rename(src_js, dst_js);
    }
    Ok(())
}

/// Copies a `RefMod` `.safetensors` (and optional `.json` sidecar) atomically inside `root`.
pub fn clone_mod_files(root: &Path, src_name: &str, dst_name: &str) -> Result<(), String> {
    let src =
        safe_mod_file(root, src_name).ok_or_else(|| "invalid source RefMod name".to_owned())?;
    let dst =
        safe_mod_file(root, dst_name).ok_or_else(|| "invalid target RefMod name".to_owned())?;
    if !src.is_file() {
        return Err("RefMod file not found in managed directory".into());
    }
    if dst.exists() {
        return Err("a RefMod with that name already exists".into());
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = dst.with_file_name(format!(
        ".{}.tmp",
        dst.file_name().and_then(|s| s.to_str()).unwrap_or("refmod")
    ));
    if let Err(err) = fs::copy(&src, &tmp).and_then(|_| fs::rename(&tmp, &dst)) {
        let _ = fs::remove_file(&tmp);
        return Err(err.to_string());
    }
    if let (Some(src_js), Some(dst_js)) = (
        safe_sidecar_file(root, src_name),
        safe_sidecar_file(root, dst_name),
    ) && src_js.is_file()
    {
        let _ = fs::copy(src_js, dst_js);
    }
    Ok(())
}

/// Deletes a `RefMod` `.safetensors` (and optional `.json` sidecar) inside `root`.
/// Returns `Ok(true)` when a file was deleted on disk, or `Ok(false)` when no file existed in `root`
/// (e.g., a built-in example shipped inside the custom node directory).
pub fn delete_mod_files(root: &Path, name: &str) -> Result<bool, String> {
    let file = safe_mod_file(root, name).ok_or_else(|| "invalid RefMod name".to_owned())?;
    if !file.is_file() {
        return Ok(false);
    }
    fs::remove_file(&file).map_err(|e| e.to_string())?;
    if let Some(sidecar) = safe_sidecar_file(root, name)
        && sidecar.is_file()
    {
        let _ = fs::remove_file(sidecar);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_dirs_and_rejects_traversal_and_reserved() {
        assert_eq!(normalize_dir(""), Some(String::new()));
        assert_eq!(normalize_dir(" / "), Some(String::new()));
        assert_eq!(normalize_dir("alt"), Some("alt".into()));
        assert_eq!(normalize_dir("/team/a/"), Some("team/a".into()));
        assert_eq!(normalize_dir("team\\b"), Some("team/b".into()));
        assert_eq!(normalize_dir("../escape"), None);
        assert_eq!(normalize_dir("graph_presets"), None);
        assert_eq!(normalize_dir("bad name"), None);
    }

    #[test]
    fn directory_zoning_enforces_exact_allowed_dirs() {
        let one_dir = vec![String::new()];
        assert!(allowed_in_dirs("miyamai_moka", &one_dir));
        assert!(!allowed_in_dirs("extra/char1", &one_dir));

        let two_dirs = vec![String::new(), "extra".into()];
        assert!(allowed_in_dirs("miyamai_moka", &two_dirs));
        assert!(allowed_in_dirs("extra/char1", &two_dirs));
        assert!(!allowed_in_dirs("other/char2", &two_dirs));
        assert!(!allowed_in_dirs("extra/nested/char3", &two_dirs));
        assert!(!allowed_in_dirs("../escape", &two_dirs));
    }

    #[test]
    fn parses_bundle_and_single_safetensors_headers() {
        let bundle_meta = json!({
            "kind": "bundle",
            "name": "moka",
            "members": [
                {"name": "moka_01", "kind": "image", "latent_t": 1, "latent_h": 62, "latent_w": 102, "description": "Dark bob hair, cyan eyes"},
                {"name": "moka_02", "kind": "image", "latent_t": 1, "latent_h": 62, "latent_w": 102, "description": "Dark bob hair, cyan eyes"}
            ]
        });
        let header = json!({
            "__metadata__": { "refmod_meta": bundle_meta.to_string() }
        })
        .to_string();
        let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(header.as_bytes());
        let parsed = parse_safetensors_meta(&bytes).expect("parsed");
        assert_eq!(parsed.kind.as_deref(), Some("bundle"));
        assert_eq!(parsed.members, Some(2));
        assert_eq!(parsed.tokens, Some(3162));
        assert_eq!(
            parsed.description.as_deref(),
            Some("Dark bob hair, cyan eyes")
        );
        assert_eq!(parsed.visual_indices, vec![0, 1]);

        let mixed_bundle = json!({
            "kind": "bundle",
            "name": "mixed",
            "members": [
                {"name": "m1", "kind": "image", "latent_t": 1, "latent_h": 32, "latent_w": 32},
                {"name": "a1", "kind": "audio", "latent_t": 10},
                {"name": "m2", "kind": "video", "latent_t": 2, "latent_h": 32, "latent_w": 32}
            ]
        });
        let mixed_header =
            json!({"__metadata__": {"refmod_meta": mixed_bundle.to_string()}}).to_string();
        let mut mixed_bytes = (mixed_header.len() as u64).to_le_bytes().to_vec();
        mixed_bytes.extend_from_slice(mixed_header.as_bytes());
        let mixed_parsed = parse_safetensors_meta(&mixed_bytes).expect("mixed parsed");
        assert_eq!(mixed_parsed.members, Some(3));
        assert_eq!(mixed_parsed.visual_indices, vec![0, 2]);
    }

    #[test]
    fn can_overwrite_enforces_managed_and_save_dir_boundary() {
        assert!(can_overwrite("hero", true, ""));
        assert!(!can_overwrite("hero", false, ""));
        assert!(!can_overwrite("hero", true, "desk-2"));
        assert!(can_overwrite("desk-2/hero", true, "desk-2"));
        assert!(!can_overwrite("desk-2/hero", false, "desk-2"));
        assert!(!can_overwrite("other/hero", true, "desk-2"));
    }

    #[test]
    fn store_roundtrips_rename_hide_and_upsert() {
        let mut store = Store::new();
        store.upsert(Entry {
            name: "hero".into(),
            description: "  short dark hair  ".into(),
            assets: vec!["0123456789abcdef".into()],
            resolution: Some(1024),
            category: String::new(),
            tags: Vec::new(),
            created_unix: 100,
            updated_unix: 100,
        });
        store.hide("builtin_sample");
        let reloaded = Store::read(&store.json()).expect("read");
        assert_eq!(
            reloaded.get("hero").expect("hero").description,
            "short dark hair"
        );
        assert!(reloaded.is_hidden("builtin_sample"));

        let mut renamed = reloaded;
        renamed.rename("hero", "hero_v2");
        assert!(renamed.get("hero").is_none());
        assert_eq!(
            renamed.get("hero_v2").expect("renamed").assets,
            vec!["0123456789abcdef"]
        );
        // Upsert preserves created_unix and bumps updated_unix.
        renamed.upsert(Entry {
            name: "hero_v2".into(),
            description: "updated desc".into(),
            assets: vec!["fedcba9876543210".into()],
            resolution: Some(2048),
            category: String::new(),
            tags: Vec::new(),
            created_unix: 200,
            updated_unix: 250,
        });
        let after = renamed.get("hero_v2").expect("updated");
        assert_eq!(after.created_unix, 100);
        assert_eq!(after.updated_unix, 250);
        assert_eq!(after.resolution, Some(2048));
        // set_assets records decoded assets while keeping existing description.
        renamed.set_assets("hero_v2", vec!["aaaaaaaaaaaaaaaa".into()], 300);
        let decoded = renamed.get("hero_v2").expect("decoded");
        assert_eq!(decoded.description, "updated desc");
        assert_eq!(decoded.assets, vec!["aaaaaaaaaaaaaaaa"]);
        assert_eq!(decoded.updated_unix, 300);

        // clone_entry duplicates metadata & assets into a new entry without altering the source.
        renamed.clone_entry("hero_v2", "desk-2/hero_copy", None, 400);
        let cloned = renamed.get("desk-2/hero_copy").expect("cloned");
        assert_eq!(cloned.description, "updated desc");
        assert_eq!(cloned.assets, vec!["aaaaaaaaaaaaaaaa"]);
        assert_eq!(cloned.resolution, Some(2048));
        assert_eq!(cloned.created_unix, 400);
        assert_eq!(cloned.updated_unix, 400);
        assert_eq!(
            renamed.get("hero_v2").expect("source kept").updated_unix,
            300
        );

        // clone_entry with no prior source entry carries fallback description from header.
        renamed.clone_entry("external_only", "external_v2", Some("From header."), 500);
        let ext_clone = renamed.get("external_v2").expect("ext clone");
        assert_eq!(ext_clone.description, "From header.");
        assert!(ext_clone.assets.is_empty());
    }

    #[test]
    fn renames_clones_and_deletes_mod_files_safely_in_tempdir() {
        let dir = tempfile::tempdir().expect("tempdir");
        let src = safe_mod_file(dir.path(), "alpha").expect("path");
        fs::write(&src, b"dummy").expect("write");
        let side = safe_sidecar_file(dir.path(), "alpha").expect("side");
        fs::write(&side, b"{}").expect("write side");

        clone_mod_files(dir.path(), "alpha", "desk-2/alpha_v2").expect("clone");
        assert!(src.is_file());
        let cloned = safe_mod_file(dir.path(), "desk-2/alpha_v2").expect("cloned");
        assert_eq!(fs::read(&cloned).expect("read"), b"dummy");
        assert_eq!(
            fs::read(safe_sidecar_file(dir.path(), "desk-2/alpha_v2").expect("side"))
                .expect("read side"),
            b"{}"
        );
        assert!(clone_mod_files(dir.path(), "alpha", "desk-2/alpha_v2").is_err());

        rename_mod_files(dir.path(), "alpha", "beta").expect("rename");
        assert!(!src.exists());
        assert!(safe_mod_file(dir.path(), "beta").expect("beta").is_file());
        assert!(
            safe_sidecar_file(dir.path(), "beta")
                .expect("beta side")
                .is_file()
        );

        assert!(delete_mod_files(dir.path(), "beta").expect("delete"));
        assert!(!safe_mod_file(dir.path(), "beta").expect("beta").exists());
        assert!(!delete_mod_files(dir.path(), "missing_builtin").expect("missing"));
    }
}
