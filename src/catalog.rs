//! Pose / motion / composition catalog for reusable 24 fps reference videos and shared tag/category
//! helpers used across reference videos, local picture assets, and `RefMod` entries.
//!
//! Reference videos are content-addressed under `<state_dir>/catalog/` (16-hex SHA-256 prefix)
//! with `index.json`, `<id>.mp4` (24 fps H.264), and `<id>.thumb.jpg`.
use crate::assets;
use serde::{Deserialize, Serialize};

/// Directory under `state_dir` where catalog videos and `index.json` live.
pub const DIR: &str = "catalog";
/// Index file inside [`DIR`].
pub const INDEX: &str = "index.json";
/// Maximum frames kept when normalizing a reference video for `MiniMaxH3ReferenceToVideo` (~15s at 24 fps).
pub const MAX_REF_VIDEO_FRAMES: u32 = 362;
/// Minimum frames accepted by `MiniMaxH3ReferenceToVideo` (~0.2s at 24 fps).
pub const MIN_REF_VIDEO_FRAMES: u32 = 5;

/// Standard catalog categories shared by reference videos, pictures, and `RefMod` entries.
pub const CATEGORIES: [&str; 6] = ["motion", "dance", "pose", "composition", "camera", "other"];

/// Intended use of a cataloged video clip.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoRole {
    /// Standard RGB clip for `MiniMaxH3ReferenceToVideo` (`<Video 1>`..`<Video 3>`).
    #[default]
    Reference,
    /// Grayscale depth sequence for `MiniMax-H3-Fun-Controlnet`.
    Depth,
    /// `DWPose` / skeleton sequence for `MiniMax-H3-Fun-Controlnet`.
    Pose,
}

impl VideoRole {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "reference" | "ref" => Some(Self::Reference),
            "depth" => Some(Self::Depth),
            "pose" | "dwpose" => Some(Self::Pose),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reference => "reference",
            Self::Depth => "depth",
            Self::Pose => "pose",
        }
    }
}

/// Normalizes a catalog category string to one of [`CATEGORIES`] (or empty string when unset).
#[must_use]
pub fn clean_category(raw: &str) -> Option<String> {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return Some(String::new());
    }
    CATEGORIES.contains(&lower.as_str()).then_some(lower)
}

/// Normalizes a list of free-form tags: trims whitespace, drops empties/controls, caps count and
/// length, and deduplicates while preserving order.
#[must_use]
pub fn clean_tags(tags: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in tags {
        for part in raw.split([',', '、']) {
            let cleaned: String = part
                .chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
                .trim()
                .chars()
                .take(40)
                .collect();
            if cleaned.is_empty() {
                continue;
            }
            if !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(&cleaned))
            {
                out.push(cleaned);
                if out.len() >= 24 {
                    return out;
                }
            }
        }
    }
    out
}

/// Normalizes a single-line or short multi-line catalog note.
#[must_use]
pub fn clean_note(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(400)
        .collect()
}

/// Normalizes a list of model names to warn about (e.g. `Singularity V2` for `ControlNet`).
#[must_use]
pub fn clean_avoid_models(models: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in models {
        let cleaned: String = raw
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .chars()
            .take(80)
            .collect();
        if !cleaned.is_empty() && !out.contains(&cleaned) {
            out.push(cleaned);
            if out.len() >= 12 {
                break;
            }
        }
    }
    out
}

/// Validates an optional `ControlNet` recommended strength (`0.0..=2.0`).
pub fn validate_strength(strength: Option<f64>) -> Result<Option<f64>, String> {
    match strength {
        None => Ok(None),
        Some(v) if v.is_finite() && (0.0..=2.0).contains(&v) => Ok(Some(v)),
        Some(v) => Err(format!("recommended_strength: {v} is outside 0.0 to 2.0")),
    }
}

/// One reusable 24 fps video clip kept in the catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogVideo {
    pub id: String,
    pub file: String,
    pub thumb: String,
    pub name: String,
    #[serde(default)]
    pub role: VideoRole,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_strength: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avoid_models: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub frame_count: u32,
    pub duration_ms: u64,
    #[serde(default)]
    pub has_audio: bool,
    pub created_unix: u64,
}

/// Filter parameters for listing catalog videos.
#[derive(Debug, Clone, Default)]
pub struct Filter<'a> {
    pub role: Option<VideoRole>,
    pub category: Option<&'a str>,
    pub tag: Option<&'a str>,
    pub query: Option<&'a str>,
}

/// Three-state update for an optional `ControlNet` recommended strength field.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum StrengthPatch {
    #[default]
    Unchanged,
    Clear,
    Set(f64),
}

/// Partial metadata update for an existing catalog video.
#[derive(Debug, Clone, Default)]
pub struct VideoPatch {
    pub name: Option<String>,
    pub role: Option<VideoRole>,
    pub category: Option<String>,
    pub tags: Option<Vec<String>>,
    pub note: Option<String>,
    pub recommended_strength: StrengthPatch,
    pub avoid_models: Option<Vec<String>>,
}

/// Returns whether a catalog entry matches `category`, `tag`, and keyword `query`.
#[must_use]
pub fn matches_metadata(
    name: &str,
    entry_category: &str,
    entry_tags: &[String],
    note: &str,
    category: Option<&str>,
    tag: Option<&str>,
    query: Option<&str>,
) -> bool {
    if let Some(cat) = category.map(str::trim).filter(|s| !s.is_empty())
        && !entry_category.eq_ignore_ascii_case(cat)
    {
        return false;
    }
    if let Some(t) = tag.map(str::trim).filter(|s| !s.is_empty())
        && !entry_tags.iter().any(|item| item.eq_ignore_ascii_case(t))
    {
        return false;
    }
    if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        let needle = q.to_lowercase();
        let hit = name.to_lowercase().contains(&needle)
            || entry_category.to_lowercase().contains(&needle)
            || note.to_lowercase().contains(&needle)
            || entry_tags
                .iter()
                .any(|item| item.to_lowercase().contains(&needle));
        if !hit {
            return false;
        }
    }
    true
}

fn is_safe_file(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    videos: Vec<CatalogVideo>,
}

/// In-memory index of catalog videos, persisted to `<state_dir>/catalog/index.json`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VideoLibrary(Vec<CatalogVideo>);

impl VideoLibrary {
    #[must_use]
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let kept: Kept = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut lib = Self::new();
        for mut video in kept.videos {
            if !assets::is_id(&video.id) || lib.get(&video.id).is_some() {
                continue;
            }
            if !is_safe_file(&video.file) || !is_safe_file(&video.thumb) {
                continue;
            }
            video.category = clean_category(&video.category).unwrap_or_default();
            video.tags = clean_tags(&video.tags);
            video.note = clean_note(&video.note);
            video.avoid_models = clean_avoid_models(&video.avoid_models);
            video.recommended_strength =
                validate_strength(video.recommended_strength).ok().flatten();
            lib.0.push(video);
        }
        Ok(lib)
    }

    #[must_use]
    pub fn json(&self) -> String {
        serde_json::to_string_pretty(&Kept {
            videos: self.0.clone(),
        })
        .expect("video catalog serializes")
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&CatalogVideo> {
        self.0.iter().find(|v| v.id == id)
    }

    /// Lists catalog videos newest-first, applying optional role/category/tag/query filters.
    #[must_use]
    pub fn list(&self, filter: &Filter<'_>) -> Vec<CatalogVideo> {
        let mut items: Vec<CatalogVideo> = self
            .0
            .iter()
            .filter(|v| filter.role.is_none_or(|r| v.role == r))
            .filter(|v| {
                matches_metadata(
                    &v.name,
                    &v.category,
                    &v.tags,
                    &v.note,
                    filter.category,
                    filter.tag,
                    filter.query,
                )
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| {
            b.created_unix
                .cmp(&a.created_unix)
                .then_with(|| a.id.cmp(&b.id))
        });
        items
    }

    /// Inserts a new catalog video or updates tags/category/note on an existing entry with the same
    /// content `id`. Returns `(video, is_new_file, index_changed)`.
    pub fn upsert(&mut self, mut video: CatalogVideo) -> (CatalogVideo, bool, bool) {
        video.tags = clean_tags(&video.tags);
        video.note = clean_note(&video.note);
        video.avoid_models = clean_avoid_models(&video.avoid_models);
        if let Some(existing) = self.0.iter_mut().find(|v| v.id == video.id) {
            let mut changed = false;
            if existing.category.is_empty() && !video.category.is_empty() {
                existing.category = video.category;
                changed = true;
            }
            for tag in video.tags {
                if !existing.tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
                    existing.tags.push(tag);
                    changed = true;
                }
            }
            if existing.note.is_empty() && !video.note.is_empty() {
                existing.note = video.note;
                changed = true;
            }
            if existing.recommended_strength.is_none() && video.recommended_strength.is_some() {
                existing.recommended_strength = video.recommended_strength;
                changed = true;
            }
            for model in video.avoid_models {
                if !existing.avoid_models.contains(&model) {
                    existing.avoid_models.push(model);
                    changed = true;
                }
            }
            return (existing.clone(), false, changed);
        }
        self.0.push(video.clone());
        (video, true, true)
    }

    /// Updates editable metadata of an existing catalog video.
    pub fn patch(&mut self, id: &str, patch: VideoPatch) -> Option<CatalogVideo> {
        let video = self.0.iter_mut().find(|v| v.id == id)?;
        if let Some(name) = patch.name {
            let cleaned = assets::clean_name(Some(&name), &video.name);
            video.name = cleaned;
        }
        if let Some(role) = patch.role {
            video.role = role;
        }
        if let Some(category) = patch.category {
            video.category = category;
        }
        if let Some(tags) = patch.tags {
            video.tags = clean_tags(&tags);
        }
        if let Some(note) = patch.note {
            video.note = clean_note(&note);
        }
        match patch.recommended_strength {
            StrengthPatch::Unchanged => {}
            StrengthPatch::Clear => video.recommended_strength = None,
            StrengthPatch::Set(v) => video.recommended_strength = Some(v),
        }
        if let Some(avoid) = patch.avoid_models {
            video.avoid_models = clean_avoid_models(&avoid);
        }
        Some(video.clone())
    }

    /// Removes a catalog video from the index and returns it if present.
    pub fn remove(&mut self, id: &str) -> Option<CatalogVideo> {
        let at = self.0.iter().position(|v| v.id == id)?;
        Some(self.0.remove(at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_video(
        id: &str,
        name: &str,
        role: VideoRole,
        category: &str,
        tags: &[&str],
        created_unix: u64,
    ) -> CatalogVideo {
        CatalogVideo {
            id: id.to_owned(),
            file: format!("{id}.mp4"),
            thumb: format!("{id}.thumb.jpg"),
            name: name.to_owned(),
            role,
            category: category.to_owned(),
            tags: tags.iter().map(|s| (*s).to_owned()).collect(),
            note: String::new(),
            recommended_strength: None,
            avoid_models: Vec::new(),
            width: 864,
            height: 480,
            frame_count: 124,
            duration_ms: 5167,
            has_audio: false,
            created_unix,
        }
    }

    #[test]
    fn clean_helpers_normalize_categories_tags_and_strengths() {
        assert_eq!(
            clean_category(" Dance "),
            Some("dance".into()),
            "known category"
        );
        assert_eq!(clean_category(""), Some(String::new()), "empty allowed");
        assert_eq!(clean_category("unknown"), None, "unknown category rejected");

        assert_eq!(
            clean_tags(&[
                "ターン, ジャンプ".into(),
                "ターン".into(),
                "  ".into(),
                "歩\nき".into()
            ]),
            vec!["ターン", "ジャンプ", "歩き"],
            "tags split, deduplicated, and cleaned"
        );
        assert!(validate_strength(Some(0.9)).is_ok(), "valid strength");
        assert!(
            validate_strength(Some(2.5)).is_err(),
            "out-of-range strength rejected"
        );
        assert_eq!(
            VideoRole::parse("dwpose"),
            Some(VideoRole::Pose),
            "dwpose alias"
        );
        assert_eq!(VideoRole::parse("bad"), None, "unknown role rejected");
    }

    #[test]
    fn video_library_filters_patches_dedups_and_roundtrips() {
        let mut lib = VideoLibrary::new();
        let id1 = assets::id_of(b"vid-1");
        let id2 = assets::id_of(b"vid-2");

        let (v1, is_new, changed) = lib.upsert(sample_video(
            &id1,
            "spin_dance.mp4",
            VideoRole::Reference,
            "dance",
            &["ターン", "全身"],
            100,
        ));
        assert!(is_new && changed, "first insert");
        assert_eq!(v1.tags, vec!["ターン", "全身"], "tags stored");

        // Duplicate content merges tags without creating a duplicate row
        let (v1_dup, is_new, changed) = lib.upsert(sample_video(
            &id1,
            "other_name.mp4",
            VideoRole::Reference,
            "motion",
            &["全身", "360度"],
            200,
        ));
        assert!(!is_new && changed, "duplicate merges tags");
        assert_eq!(v1_dup.name, "spin_dance.mp4", "original name kept");
        assert_eq!(v1_dup.tags, vec!["ターン", "全身", "360度"], "merged tags");

        let mut v2 = sample_video(
            &id2,
            "depth_walk.mp4",
            VideoRole::Depth,
            "motion",
            &["歩き"],
            300,
        );
        v2.recommended_strength = Some(0.9);
        v2.avoid_models = vec!["Singularity V2".into()];
        lib.upsert(v2);

        let all = lib.list(&Filter::default());
        assert_eq!(all.len(), 2, "two unique videos");
        assert_eq!(all[0].id, id2, "newest first");

        let depth_only = lib.list(&Filter {
            role: Some(VideoRole::Depth),
            ..Filter::default()
        });
        assert_eq!(depth_only.len(), 1, "filtered by role");
        assert_eq!(depth_only[0].id, id2, "depth match");

        let tag_match = lib.list(&Filter {
            tag: Some("360度"),
            ..Filter::default()
        });
        assert_eq!(tag_match.len(), 1, "filtered by tag");
        assert_eq!(tag_match[0].id, id1, "tag match");

        let query_match = lib.list(&Filter {
            query: Some("spin"),
            ..Filter::default()
        });
        assert_eq!(query_match.len(), 1, "filtered by query");

        let patched = lib
            .patch(
                &id1,
                VideoPatch {
                    name: Some("スピンダンス".into()),
                    note: Some("全身画角推奨".into()),
                    ..VideoPatch::default()
                },
            )
            .expect("patched");
        assert_eq!(patched.name, "スピンダンス", "patched name");
        assert_eq!(patched.note, "全身画角推奨", "patched note");

        let reloaded = VideoLibrary::read(&lib.json()).expect("roundtrip");
        assert_eq!(reloaded, lib, "json roundtrip preserves catalog");

        assert!(lib.remove(&id1).is_some(), "removed");
        assert_eq!(lib.list(&Filter::default()).len(), 1, "one left");
    }
}
