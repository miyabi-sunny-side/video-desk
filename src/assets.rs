//! Local reusable reference image library kept under `<state_dir>/assets/`.
//!
//! Images are content-addressed by a 16-hex SHA-256 prefix so uploading or reusing the same
//! reference picture across orders stores it once while tagging every label it appeared under.
use crate::job;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

/// Directory under `state_dir` where assets and `index.json` live.
pub const DIR: &str = "assets";
/// Index file inside [`DIR`].
pub const INDEX: &str = "index.json";

/// One reusable image kept in the local asset library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asset {
    /// 16-hex SHA-256 prefix identifying the image bytes.
    pub id: String,
    /// File name inside `<state_dir>/assets/` (e.g. `0123456789abcdef.png`).
    pub file: String,
    /// Human-readable display name (original upload filename when known).
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Label IDs this asset has been used or uploaded under.
    #[serde(default)]
    pub labels: Vec<String>,
    /// Optional catalog category (`motion`, `dance`, `pose`, `composition`, `camera`, `other`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    /// Optional catalog tags for search/filtering.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Optional short memo (framing, usage tips).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub created_unix: u64,
}

impl Asset {
    /// Thumbnail file name inside `<state_dir>/assets/`.
    #[must_use]
    pub fn thumb(&self) -> String {
        job::thumb(&self.file)
    }
}

/// Content-addressed asset ID: first 8 bytes of SHA-256 as 16 lowercase hex digits.
#[must_use]
pub fn id_of(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(16);
    for byte in Sha256::digest(bytes).iter().take(8) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Whether `id` is a valid content-addressed asset identifier (16 lowercase hex chars).
#[must_use]
pub fn is_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_file_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}

/// Cleans a user-supplied filename into a short single-line display name.
#[must_use]
pub fn clean_name(raw: Option<&str>, fallback: &str) -> String {
    let base = raw
        .and_then(|s| s.rsplit(['/', '\\']).next())
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    let trimmed = base.trim();
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.chars().take(120).collect()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    assets: Vec<Asset>,
}

/// In-memory index of local assets, persisted to `<state_dir>/assets/index.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library(Vec<Asset>);

impl Library {
    #[must_use]
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let kept: Kept = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut lib = Self::new();
        for mut asset in kept.assets {
            if !is_id(&asset.id) || lib.get(&asset.id).is_some() {
                continue;
            }
            if !is_file_name(&asset.file) {
                continue;
            }
            asset.labels.sort();
            asset.labels.dedup();
            asset.category = crate::catalog::clean_category(&asset.category).unwrap_or_default();
            asset.tags = crate::catalog::clean_tags(&asset.tags);
            asset.note = crate::catalog::clean_note(&asset.note);
            lib.0.push(asset);
        }
        Ok(lib)
    }

    #[must_use]
    pub fn json(&self) -> String {
        serde_json::to_string(&Kept {
            assets: self.0.clone(),
        })
        .expect("asset library serializes")
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Asset> {
        self.0.iter().find(|asset| asset.id == id)
    }

    /// Lists assets newest-first, optionally filtered to those tagged with `label`.
    #[must_use]
    pub fn list(&self, label: Option<&str>) -> Vec<Asset> {
        self.list_filtered(label, None, None, None)
    }

    /// Lists assets newest-first with optional label, category, tag, and keyword filters.
    #[must_use]
    pub fn list_filtered(
        &self,
        label: Option<&str>,
        category: Option<&str>,
        tag: Option<&str>,
        query: Option<&str>,
    ) -> Vec<Asset> {
        let mut items: Vec<Asset> = self
            .0
            .iter()
            .filter(|asset| label.is_none_or(|id| asset.labels.iter().any(|l| l == id)))
            .filter(|asset| {
                crate::catalog::matches_metadata(
                    &asset.name,
                    &asset.category,
                    &asset.tags,
                    &asset.note,
                    category,
                    tag,
                    query,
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

    /// Updates editable catalog metadata on an existing asset.
    pub fn patch(
        &mut self,
        id: &str,
        name: Option<String>,
        category: Option<String>,
        tags: Option<Vec<String>>,
        note: Option<String>,
    ) -> Option<Asset> {
        let asset = self.0.iter_mut().find(|a| a.id == id)?;
        if let Some(name) = name {
            asset.name = clean_name(Some(&name), &asset.name);
        }
        if let Some(category) = category {
            asset.category = category;
        }
        if let Some(tags) = tags {
            asset.tags = crate::catalog::clean_tags(&tags);
        }
        if let Some(note) = note {
            asset.note = crate::catalog::clean_note(&note);
        }
        Some(asset.clone())
    }

    /// Registers an asset or adds `label` to an existing asset with the same `id`.
    /// Returns `(asset, is_new_file, index_changed)`.
    #[allow(clippy::too_many_arguments)]
    pub fn upsert(
        &mut self,
        id: String,
        file: String,
        name: String,
        width: u32,
        height: u32,
        label: Option<&str>,
        created_unix: u64,
    ) -> (Asset, bool, bool) {
        if let Some(existing) = self.0.iter_mut().find(|asset| asset.id == id) {
            let mut changed = false;
            if let Some(label) = label
                && !existing.labels.iter().any(|l| l == label)
            {
                existing.labels.push(label.to_owned());
                changed = true;
            }
            return (existing.clone(), false, changed);
        }
        let labels = label.map(|l| vec![l.to_owned()]).unwrap_or_default();
        let asset = Asset {
            id,
            file,
            name,
            width,
            height,
            labels,
            category: String::new(),
            tags: Vec::new(),
            note: String::new(),
            created_unix,
        };
        self.0.push(asset.clone());
        (asset, true, true)
    }

    /// Removes an asset from the index and returns it if it existed.
    pub fn remove(&mut self, id: &str) -> Option<Asset> {
        let at = self.0.iter().position(|asset| asset.id == id)?;
        Some(self.0.remove(at))
    }

    /// Strips a deleted `label` from every asset's label list (keeping the assets themselves).
    /// Returns whether anything changed.
    pub fn drop_label(&mut self, label: &str) -> bool {
        let mut changed = false;
        for asset in &mut self.0 {
            let before = asset.labels.len();
            asset.labels.retain(|l| l != label);
            changed |= asset.labels.len() != before;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_is_deterministic_16_hex_chars_from_content() {
        let a = id_of(b"picture-a");
        let b = id_of(b"picture-b");
        assert!(is_id(&a), "valid hex id: {a}");
        assert_eq!(a, id_of(b"picture-a"), "same bytes yield same id");
        assert_ne!(a, b, "different bytes yield different ids");
        assert!(!is_id("short"), "too short");
        assert!(!is_id("0123456789ABCDEF"), "uppercase rejected");
        assert!(!is_id("../0123456789abc"), "path traversal rejected");
    }

    #[test]
    fn clean_name_strips_paths_controls_and_falls_back() {
        assert_eq!(
            clean_name(Some("C:\\Users\\a\\hero.png"), "fallback.png"),
            "hero.png",
            "strips Windows path"
        );
        assert_eq!(
            clean_name(Some("/tmp/dir/moca\n.webp"), "fallback.webp"),
            "moca.webp",
            "strips Unix path and control chars"
        );
        assert_eq!(
            clean_name(Some("   "), "abc.png"),
            "abc.png",
            "blank falls back"
        );
        assert_eq!(clean_name(None, "abc.png"), "abc.png", "None falls back");
    }

    #[test]
    fn library_deduplicates_merges_labels_lists_newest_first_and_roundtrips() {
        let mut lib = Library::new();
        let id1 = id_of(b"one");
        let id2 = id_of(b"two");

        let (a1, created, changed) = lib.upsert(
            id1.clone(),
            format!("{id1}.png"),
            "hero.png".into(),
            640,
            480,
            Some("default"),
            100,
        );
        assert!(created && changed, "first insert is new");
        assert_eq!(a1.labels, ["default"]);

        // Same content under another label adds the label without creating a duplicate.
        let (a1_again, created, changed) = lib.upsert(
            id1.clone(),
            format!("{id1}.png"),
            "renamed.png".into(),
            640,
            480,
            Some("scene-a"),
            200,
        );
        assert!(!created && changed, "existing asset updated with new label");
        assert_eq!(a1_again.labels, ["default", "scene-a"]);
        assert_eq!(a1_again.name, "hero.png", "keeps original display name");

        // Same content + same label is a no-op.
        let (_, created, changed) = lib.upsert(
            id1.clone(),
            format!("{id1}.png"),
            "hero.png".into(),
            640,
            480,
            Some("scene-a"),
            300,
        );
        assert!(!created && !changed, "idempotent upsert");

        lib.upsert(
            id2.clone(),
            format!("{id2}.jpg"),
            "bg.jpg".into(),
            1280,
            720,
            Some("scene-a"),
            250,
        );

        let all = lib.list(None);
        assert_eq!(all.len(), 2, "two unique assets");
        assert_eq!(all[0].id, id2, "newest first");
        assert_eq!(all[1].id, id1, "older second");

        let default_only = lib.list(Some("default"));
        assert_eq!(default_only.len(), 1, "filtered by default label");
        assert_eq!(default_only[0].id, id1);

        let reloaded = Library::read(&lib.json()).expect("roundtrip");
        assert_eq!(reloaded.list(None), all, "persisted index matches");

        assert!(lib.drop_label("default"), "dropping label removes tag");
        assert!(
            lib.list(Some("default")).is_empty(),
            "no assets left in dropped label"
        );
        assert_eq!(lib.list(None).len(), 2, "asset itself remains in library");

        let removed = lib.remove(&id1).expect("removed");
        assert_eq!(removed.id, id1);
        assert_eq!(lib.list(None).len(), 1, "one asset remains");
    }
}
