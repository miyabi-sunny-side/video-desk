//! Pose / motion / composition catalog storage and 24 fps reference video handling for [`Desk`].
use super::{Desk, MediaSource, Ran, Refusal, export, keep_file, now};
use crate::{
    assets::{self, Asset},
    catalog::{self, CatalogVideo, Filter, VideoLibrary, VideoPatch, VideoRole},
    job::{self, Job},
    shot,
};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::Duration,
};

/// One 24 fps reference video requested on a video order (`MiniMaxH3ReferenceToVideo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefVideoOrder {
    pub source: MediaSource,
    /// Wire the clip's soundtrack to `ref_video_audio_N` (`<Audio j>`).
    pub use_audio: bool,
}

/// Request payload for registering a video clip in the local motion/pose/composition catalog.
#[derive(Debug, Clone)]
pub struct NewCatalogVideo {
    pub source: MediaSource,
    pub name: Option<String>,
    pub role: VideoRole,
    pub category: String,
    pub tags: Vec<String>,
    pub note: String,
    pub recommended_strength: Option<f64>,
    pub avoid_models: Vec<String>,
}

impl Desk {
    pub(super) fn catalog_lock(&self) -> MutexGuard<'_, VideoLibrary> {
        self.catalog
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn keep_catalog(&self, lib: &VideoLibrary) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.catalog_dir)?;
        keep_file(
            &self.catalog_dir.join(catalog::INDEX),
            lib.json().as_bytes(),
        )
    }

    /// Lists cataloged 24 fps reference/control videos newest-first, applying optional filters.
    #[must_use]
    pub fn catalog_videos(&self, filter: &Filter<'_>) -> Vec<CatalogVideo> {
        self.catalog_lock().list(filter)
    }

    /// Returns the filesystem path of a catalog video MP4 or its JPEG thumbnail.
    #[must_use]
    pub fn catalog_video_file(&self, id: &str, thumb: bool) -> Option<PathBuf> {
        if !assets::is_id(id) {
            return None;
        }
        let lib = self.catalog_lock();
        let video = lib.get(id)?;
        let file = if thumb { &video.thumb } else { &video.file };
        Some(self.catalog_dir.join(file))
    }

    /// Lists local picture assets with optional label, category, tag, and keyword filters.
    #[must_use]
    pub fn assets_filtered(
        &self,
        label: Option<&str>,
        category: Option<&str>,
        tag: Option<&str>,
        query: Option<&str>,
    ) -> Vec<Asset> {
        self.assets_lock()
            .list_filtered(label, category, tag, query)
    }

    /// Updates editable catalog metadata (name, category, tags, note) of a local picture asset.
    pub fn patch_asset(
        &self,
        id: &str,
        name: Option<String>,
        category: Option<String>,
        tags: Option<Vec<String>>,
        note: Option<String>,
    ) -> Result<Option<Asset>, String> {
        if !assets::is_id(id) {
            return Ok(None);
        }
        let mut lib = self.assets_lock();
        let Some(updated) = lib.patch(id, name, category, tags, note) else {
            return Ok(None);
        };
        self.keep_assets(&lib).map_err(|e| e.to_string())?;
        Ok(Some(updated))
    }

    /// Downloads/reads a video source (upload, URL with depot auto-resolution, job, or catalog)
    /// and returns `(bytes, display_name, catalog_id)`.
    async fn resolve_video_source(
        &self,
        source: MediaSource,
    ) -> Result<(Vec<u8>, Option<String>, Option<String>), String> {
        match source {
            MediaSource::Upload { bytes, name } => {
                if bytes.is_empty() {
                    return Err("video file is empty".into());
                }
                Ok((bytes, name, None))
            }
            MediaSource::Url(url) => {
                let (resolved, fallback) = export::resolve_picture_url(&url)?;
                match export::fetch_remote_bytes(&self.http, &resolved).await {
                    Ok((bytes, name)) => Ok((bytes, name, None)),
                    Err(first_err) => {
                        if let Some(fb) = fallback {
                            let (bytes, name) = export::fetch_remote_bytes(&self.http, &fb)
                                .await
                                .map_err(|_| first_err)?;
                            Ok((bytes, name, None))
                        } else {
                            Err(first_err)
                        }
                    }
                }
            }
            MediaSource::Job { id, file } => {
                let src = self
                    .media_from_job(&id, &file)
                    .ok_or_else(|| "source video is gone".to_owned())?;
                let bytes = std::fs::read(&src).map_err(|e| format!("{}: {e}", src.display()))?;
                Ok((bytes, Some(file), None))
            }
            MediaSource::Catalog(id) => {
                let (path, name) = {
                    let lib = self.catalog_lock();
                    let item = lib
                        .get(&id)
                        .ok_or_else(|| "catalog video is gone".to_owned())?;
                    (self.catalog_dir.join(&item.file), item.name.clone())
                };
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                Ok((bytes, Some(name), Some(id)))
            }
        }
    }

    /// Normalizes raw video bytes in a temporary scratch directory into a 24 fps H.264 MP4
    /// (max `max_frames`), probes its dimensions/frames/audio, and optionally extracts a JPEG
    /// thumbnail.
    async fn normalize_video_clip(
        &self,
        raw_bytes: &[u8],
        max_frames: u32,
        make_thumb: bool,
    ) -> Result<(Vec<u8>, Option<Vec<u8>>, VideoFacts), String> {
        if !self.ffmpeg {
            return Err(
                "ffmpeg and ffprobe are required to process 24 fps reference videos".into(),
            );
        }
        let tmp_dir = self.state_dir.join(format!(
            ".refvid-tmp-{}-{}",
            std::process::id(),
            super::now_nanos()
        ));
        std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
        let res = async {
            let raw_path = tmp_dir.join("input.bin");
            let norm_path = tmp_dir.join("norm.mp4");
            let thumb_path = tmp_dir.join("thumb.jpg");
            keep_file(&raw_path, raw_bytes).map_err(|e| e.to_string())?;
            let initial = export::probe(&raw_path)
                .await
                .map_err(|e| format!("invalid video file: {e}"))?;
            let keep_audio = initial.sound.is_some();
            export::normalize_ref_video(&raw_path, max_frames, keep_audio, &norm_path).await?;
            let facts = export::probe(&norm_path)
                .await
                .map_err(|e| format!("normalized video probe failed: {e}"))?;
            let frame_count = facts.frame_count();
            if frame_count < catalog::MIN_REF_VIDEO_FRAMES {
                return Err(format!(
                    "reference video must be at least {} frames at 24 fps",
                    catalog::MIN_REF_VIDEO_FRAMES
                ));
            }
            let thumb_bytes = if make_thumb {
                export::make_video_thumb(&norm_path, &thumb_path).await?;
                Some(std::fs::read(&thumb_path).map_err(|e| e.to_string())?)
            } else {
                None
            };
            let mp4_bytes = std::fs::read(&norm_path).map_err(|e| e.to_string())?;
            let duration_ms = Duration::try_from_secs_f64(facts.seconds.max(0.001))
                .ok()
                .and_then(|d| u64::try_from(d.as_millis()).ok())
                .unwrap_or(1)
                .max(1);
            Ok((
                mp4_bytes,
                thumb_bytes,
                VideoFacts {
                    width: facts.frames.width,
                    height: facts.frames.height,
                    frame_count,
                    duration_ms,
                    has_audio: facts.sound.is_some(),
                },
            ))
        }
        .await;
        let _ = std::fs::remove_dir_all(&tmp_dir);
        res
    }

    /// Adds a video clip to the local motion/pose/composition catalog, normalizing it to 24 fps
    /// H.264 MP4 and generating a JPEG thumbnail.
    pub async fn add_catalog_video(&self, req: NewCatalogVideo) -> Result<CatalogVideo, Refusal> {
        let category = catalog::clean_category(&req.category).ok_or_else(|| {
            Refusal::RefVideoUnusable(format!("unknown category: {:?}", req.category))
        })?;
        let recommended_strength = catalog::validate_strength(req.recommended_strength)
            .map_err(Refusal::RefVideoUnusable)?;
        let (raw_bytes, src_name, _) = self
            .resolve_video_source(req.source)
            .await
            .map_err(Refusal::RefVideoUnusable)?;
        // Depth/Pose control clips may span chained lengths; native reference clips cap at 15s.
        let max_frames = match req.role {
            VideoRole::Reference => catalog::MAX_REF_VIDEO_FRAMES,
            VideoRole::Depth | VideoRole::Pose => {
                shot::effective_chain_frames(shot::MAX_CHAIN_CLIPS, false)
            }
        };
        let (mp4_bytes, thumb_bytes, facts) = self
            .normalize_video_clip(&raw_bytes, max_frames, true)
            .await
            .map_err(Refusal::RefVideoUnusable)?;
        let id = assets::id_of(&mp4_bytes);
        let file = format!("{id}.mp4");
        let thumb = format!("{id}.thumb.jpg");
        let display_name = assets::clean_name(req.name.as_deref().or(src_name.as_deref()), &file);
        let entry = CatalogVideo {
            id: id.clone(),
            file: file.clone(),
            thumb: thumb.clone(),
            name: display_name,
            role: req.role,
            category,
            tags: req.tags,
            note: req.note,
            recommended_strength,
            avoid_models: req.avoid_models,
            width: facts.width,
            height: facts.height,
            frame_count: facts.frame_count,
            duration_ms: facts.duration_ms,
            has_audio: facts.has_audio,
            created_unix: now(),
        };
        let (stored, is_new, changed) = {
            let mut lib = self.catalog_lock();
            lib.upsert(entry)
        };
        if is_new {
            std::fs::create_dir_all(&self.catalog_dir)
                .map_err(|e| Refusal::Storage(e.to_string()))?;
            keep_file(&self.catalog_dir.join(&file), &mp4_bytes)
                .map_err(|e| Refusal::Storage(e.to_string()))?;
            if let Some(thumb_bytes) = thumb_bytes {
                keep_file(&self.catalog_dir.join(&thumb), &thumb_bytes)
                    .map_err(|e| Refusal::Storage(e.to_string()))?;
            }
        }
        if changed {
            let lib = self.catalog_lock();
            self.keep_catalog(&lib)
                .map_err(|e| Refusal::Storage(e.to_string()))?;
        }
        Ok(stored)
    }

    /// Updates editable metadata of an existing catalog video.
    pub fn patch_catalog_video(
        &self,
        id: &str,
        patch: VideoPatch,
    ) -> Result<Option<CatalogVideo>, String> {
        if !assets::is_id(id) {
            return Ok(None);
        }
        let mut lib = self.catalog_lock();
        let Some(updated) = lib.patch(id, patch) else {
            return Ok(None);
        };
        self.keep_catalog(&lib).map_err(|e| e.to_string())?;
        Ok(Some(updated))
    }

    /// Removes a catalog video from the index and deletes its files from disk.
    pub fn delete_catalog_video(&self, id: &str) -> Result<bool, String> {
        if !assets::is_id(id) {
            return Ok(false);
        }
        let removed = {
            let mut lib = self.catalog_lock();
            let Some(item) = lib.remove(id) else {
                return Ok(false);
            };
            self.keep_catalog(&lib).map_err(|e| e.to_string())?;
            item
        };
        let _ = std::fs::remove_file(self.catalog_dir.join(&removed.file));
        let _ = std::fs::remove_file(self.catalog_dir.join(&removed.thumb));
        Ok(true)
    }

    /// Keeps up to [`shot::MAX_REF_VIDEOS`] 24 fps reference videos inside the job directory as
    /// `ref_video_1.mp4`..`ref_video_3.mp4`.
    pub(super) async fn keep_ref_videos(
        &self,
        dir: &Path,
        items: Vec<RefVideoOrder>,
    ) -> Result<Vec<job::RefVideo>, Refusal> {
        let mut out = Vec::with_capacity(items.len());
        for (idx, item) in items.into_iter().enumerate() {
            let slot = idx + 1;
            let (raw_bytes, name, catalog_id) = self
                .resolve_video_source(item.source)
                .await
                .map_err(Refusal::RefVideoUnusable)?;
            let (mp4_bytes, _, facts) = self
                .normalize_video_clip(&raw_bytes, catalog::MAX_REF_VIDEO_FRAMES, false)
                .await
                .map_err(Refusal::RefVideoUnusable)?;
            let file = format!("ref_video_{slot}.mp4");
            keep_file(&dir.join(&file), &mp4_bytes).map_err(|e| Refusal::Storage(e.to_string()))?;
            out.push(job::RefVideo {
                file,
                name,
                catalog_id,
                width: facts.width,
                height: facts.height,
                frames: facts.frame_count,
                duration_ms: facts.duration_ms,
                has_audio: facts.has_audio,
                use_audio: item.use_audio && facts.has_audio,
            });
        }
        Ok(out)
    }

    /// Returns the filesystem path of a job's 1-based reference video slot.
    #[must_use]
    pub fn ref_video_file(&self, job_id: &str, index: usize) -> Option<PathBuf> {
        if !job::is_id(job_id) || index == 0 {
            return None;
        }
        let book = self.lock();
        let job = book.jobs.iter().find(|j| j.id == job_id)?;
        let rv = job.ref_videos.get(index - 1)?;
        Some(self.jobs_dir.join(&job.id).join(&rv.file))
    }

    /// Uploads a job's 24 fps reference videos to ComfyUI's `input/` directory for one take.
    pub(super) async fn hand_over_ref_videos(
        &self,
        job: &Job,
        take_n: u32,
        ran: &Mutex<Ran>,
    ) -> Result<Vec<shot::RefVideoInput>, String> {
        if job.ref_videos.is_empty() {
            return Ok(Vec::new());
        }
        let dir = self.jobs_dir.join(&job.id);
        let mut out = Vec::with_capacity(job.ref_videos.len());
        for (idx, rv) in job.ref_videos.iter().take(shot::MAX_REF_VIDEOS).enumerate() {
            let slot = idx + 1;
            let bytes =
                std::fs::read(dir.join(&rv.file)).map_err(|e| format!("{}: {e}", rv.file))?;
            let upload_name = shot::ref_video_upload_name(&job.id, take_n, slot);
            {
                let mut guard = ran
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.began = true;
                if !guard.uploads.contains(&upload_name) {
                    guard.uploads.push(upload_name.clone());
                }
            }
            let uploaded = self.comfy.upload(&upload_name, bytes).await?;
            out.push(shot::RefVideoInput {
                video: uploaded,
                with_audio: rv.use_audio && rv.has_audio,
            });
        }
        Ok(out)
    }
}

struct VideoFacts {
    width: u32,
    height: u32,
    frame_count: u32,
    duration_ms: u64,
    has_audio: bool,
}
