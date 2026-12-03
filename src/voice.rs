//! HTTP client and pure audio utilities for the decoupled voice studio (`irodori-server`).
//!
//! Communication stays strictly over HTTP + WAV bytes (no shared database).
use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

const QUICK: Duration = Duration::from_secs(10);
const GENERATE: Duration = Duration::from_mins(3);

/// One registered speaker from `GET /api/voices` on `irodori-server`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceItem {
    pub id: u64,
    pub name: String,
    pub model: String,
    pub caption: String,
    pub created_at: String,
}

/// One saved generation entry from `GET /api/generations` on `irodori-server`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceGeneration {
    pub id: u64,
    pub created_at: String,
    pub text: String,
    pub character: Option<String>,
    pub voice_id: Option<u64>,
    pub favorite: bool,
    pub saved: bool,
    pub seed: String,
    pub speed: f64,
    pub model: String,
}

/// Request payload forwarded to `POST /api/speech` on `irodori-server`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeechRequest {
    pub voice_id: u64,
    pub text: String,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default)]
    pub seed: String,
}

const fn default_speed() -> f64 {
    1.0
}

/// Result returned by `POST /api/speech` on `irodori-server`.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechGenerated {
    pub wav: Vec<u8>,
    pub generation_id: Option<u64>,
    pub seed: Option<String>,
    pub duration_secs: Option<f64>,
}

/// Parses `GET /api/voices` JSON into typed speaker entries.
#[must_use]
pub fn parse_voices(body: &Value) -> Vec<VoiceItem> {
    let Some(list) = body.get("voices").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_u64().filter(|&id| id > 0)?;
            let name = item.get("name")?.as_str()?.trim();
            if name.is_empty() {
                return None;
            }
            Some(VoiceItem {
                id,
                name: name.to_owned(),
                model: item
                    .get("model")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned(),
                caption: item
                    .get("caption")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned(),
                created_at: item
                    .get("created_at")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned(),
            })
        })
        .collect()
}

/// Parses a single `GET /api/generations/{id}` JSON entry.
#[must_use]
pub fn parse_generation(item: &Value) -> Option<VoiceGeneration> {
    let id = item.get("id")?.as_u64().filter(|&id| id > 0)?;
    Some(VoiceGeneration {
        id,
        created_at: item
            .get("created_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned(),
        text: item
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        character: item
            .get("character")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        voice_id: item.get("voice_id").and_then(Value::as_u64),
        favorite: item
            .get("favorite")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        saved: item.get("saved").and_then(Value::as_bool).unwrap_or(false),
        seed: item
            .get("seed")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned(),
        speed: item.get("speed").and_then(Value::as_f64).unwrap_or(1.0),
        model: item
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned(),
    })
}

/// Parses `GET /api/generations` JSON into typed history entries.
#[must_use]
pub fn parse_generations(body: &Value) -> Vec<VoiceGeneration> {
    let Some(list) = body.get("generations").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter().filter_map(parse_generation).collect()
}

/// Extracts `(X-Generation-Id, X-Seed)` from a `POST /api/speech` response.
#[must_use]
pub fn extract_speech_meta(headers: &HeaderMap) -> (Option<u64>, Option<String>) {
    let generation_id = headers
        .get("x-generation-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&id| id > 0);
    let seed = headers
        .get("x-seed")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    (generation_id, seed)
}

/// Computes duration in seconds from a RIFF/WAVE header without calling `ffprobe`.
#[must_use]
pub fn parse_wav_duration(bytes: &[u8]) -> Option<f64> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut offset = 12_usize;
    let mut byte_rate: Option<u32> = None;
    let mut data_bytes: Option<u32> = None;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().ok()?);
        let body_start = offset + 8;
        let body_end = body_start.saturating_add(size as usize);
        if id == b"fmt " && body_start + 16 <= bytes.len() && size >= 16 {
            let channels =
                u16::from_le_bytes(bytes[body_start + 2..body_start + 4].try_into().ok()?);
            let sample_rate =
                u32::from_le_bytes(bytes[body_start + 4..body_start + 8].try_into().ok()?);
            let declared_rate =
                u32::from_le_bytes(bytes[body_start + 8..body_start + 12].try_into().ok()?);
            let bits = u16::from_le_bytes(bytes[body_start + 14..body_start + 16].try_into().ok()?);
            let computed = sample_rate
                .saturating_mul(u32::from(channels))
                .saturating_mul(u32::from(bits / 8));
            byte_rate = if declared_rate > 0 {
                Some(declared_rate)
            } else if computed > 0 {
                Some(computed)
            } else {
                None
            };
        } else if id == b"data" {
            let available = bytes.len().saturating_sub(body_start);
            let actual = (size as usize).min(available);
            if let Ok(len) = u32::try_from(actual) {
                data_bytes = Some(len);
            }
            if byte_rate.is_some() {
                break;
            }
        }
        // RIFF chunks are word-aligned (padded to even byte boundary)
        let padded = (size as usize).saturating_add(size as usize & 1);
        offset = body_start.saturating_add(padded);
        if offset <= body_start && body_end > bytes.len() {
            break;
        }
    }
    let rate = byte_rate.filter(|&r| r > 0)?;
    let data = data_bytes.filter(|&d| d > 0)?;
    Some(f64::from(data) / f64::from(rate))
}

const ALLOWED_AUDIO_EXTS: [&str; 8] = ["wav", "mp3", "flac", "ogg", "m4a", "aac", "opus", "webm"];

/// Validates an uploaded speech audio file and chooses its stored extension.
pub fn valid_audio_ext(filename: Option<&str>, bytes: &[u8]) -> Result<&'static str, String> {
    if bytes.is_empty() {
        return Err("speech audio file is empty".into());
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        return Ok("wav");
    }
    if bytes.len() >= 4 && &bytes[0..4] == b"fLaC" {
        return Ok("flac");
    }
    if bytes.len() >= 4 && &bytes[0..4] == b"OggS" {
        return Ok("ogg");
    }
    if let Some(ext) = filename
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| ext.trim().to_ascii_lowercase())
        && let Some(&matched) = ALLOWED_AUDIO_EXTS.iter().find(|&&e| e == ext)
    {
        return Ok(matched);
    }
    Err("unsupported speech audio format (use wav, mp3, flac, ogg, m4a, aac, opus, or webm)".into())
}

/// Computes `(src_trim_start, src_trim_dur, pad_lead_secs)` for slicing a speech track onto one
/// clip window `[clip_start_secs, clip_start_secs + clip_dur_secs)`, or `None` when disjoint.
#[must_use]
pub fn speech_clip_window(
    clip_start_secs: f64,
    clip_dur_secs: f64,
    speech_start_secs: f64,
    speech_dur_secs: f64,
) -> Option<(f64, f64, f64)> {
    if !(clip_start_secs.is_finite()
        && clip_dur_secs.is_finite()
        && speech_start_secs.is_finite()
        && speech_dur_secs.is_finite())
        || clip_dur_secs <= 0.0
        || speech_dur_secs <= 0.0
    {
        return None;
    }
    let clip_end = clip_start_secs + clip_dur_secs;
    let speech_end = speech_start_secs + speech_dur_secs;
    let overlap_start = clip_start_secs.max(speech_start_secs);
    let overlap_end = clip_end.min(speech_end);
    let overlap_dur = overlap_end - overlap_start;
    if overlap_dur <= 1e-3 {
        return None;
    }
    let src_trim_start = (overlap_start - speech_start_secs).max(0.0);
    let pad_lead = (overlap_start - clip_start_secs).max(0.0);
    Some((src_trim_start, overlap_dur, pad_lead))
}

/// Minimal valid silent RIFF/WAVE file used to overwrite uploaded ComfyUI audio inputs when
/// `clean_comfyui` is enabled.
#[must_use]
pub fn silent_wav() -> Vec<u8> {
    let sample_rate: u32 = 8_000;
    let channels: u16 = 1;
    let bits: u16 = 16;
    let frames: u32 = 400; // 50 ms
    let data_len = frames * u32::from(channels) * u32::from(bits / 8);
    let byte_rate = sample_rate * u32::from(channels) * u32::from(bits / 8);
    let block_align = channels * (bits / 8);
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.resize(out.len() + data_len as usize, 0);
    out
}

#[derive(Clone)]
pub struct VoiceClient {
    http: reqwest::Client,
    base: String,
}

impl VoiceClient {
    #[must_use]
    pub fn new(http: reqwest::Client, base: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
        }
    }

    /// Lists registered voices from `GET /api/voices`.
    pub async fn voices(&self) -> Result<Vec<VoiceItem>, String> {
        let resp = self
            .http
            .get(format!("{}/api/voices", self.base))
            .timeout(QUICK)
            .send()
            .await
            .map_err(|e| format!("voice studio unreachable: {e}"))?;
        if !resp.status().is_success() {
            return Err(extract_error(resp).await);
        }
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        Ok(parse_voices(&body))
    }

    /// Lists saved speech generations from `GET /api/generations`.
    pub async fn generations(&self) -> Result<Vec<VoiceGeneration>, String> {
        let resp = self
            .http
            .get(format!("{}/api/generations", self.base))
            .timeout(QUICK)
            .send()
            .await
            .map_err(|e| format!("voice studio unreachable: {e}"))?;
        if !resp.status().is_success() {
            return Err(extract_error(resp).await);
        }
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        Ok(parse_generations(&body))
    }

    /// Reads metadata for one generation (`GET /api/generations/{id}`).
    pub async fn generation(&self, id: u64) -> Result<VoiceGeneration, String> {
        let resp = self
            .http
            .get(format!("{}/api/generations/{id}", self.base))
            .timeout(QUICK)
            .send()
            .await
            .map_err(|e| format!("voice studio unreachable: {e}"))?;
        if !resp.status().is_success() {
            return Err(extract_error(resp).await);
        }
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        parse_generation(&body).ok_or_else(|| format!("invalid generation {id} response"))
    }

    /// Downloads a generation's WAV bytes (`GET /api/generations/{id}/audio`).
    pub async fn generation_audio(&self, id: u64) -> Result<Vec<u8>, String> {
        let resp = self
            .http
            .get(format!("{}/api/generations/{id}/audio", self.base))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| format!("voice studio unreachable: {e}"))?;
        if !resp.status().is_success() {
            return Err(extract_error(resp).await);
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("reading voice audio failed: {e}"))
    }

    /// Downloads a speaker's reference WAV bytes (`GET /api/voices/{id}/audio`).
    pub async fn voice_audio(&self, id: u64) -> Result<Vec<u8>, String> {
        let resp = self
            .http
            .get(format!("{}/api/voices/{id}/audio", self.base))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| format!("voice studio unreachable: {e}"))?;
        if !resp.status().is_success() {
            return Err(extract_error(resp).await);
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("reading voice sample failed: {e}"))
    }

    /// Synthesizes one speech WAV using a registered voice (`POST /api/speech`).
    pub async fn speech(&self, req: &SpeechRequest) -> Result<SpeechGenerated, String> {
        let payload = json!({
            "voice_id": req.voice_id,
            "text": req.text,
            "speed": req.speed,
            "seed": req.seed,
        });
        let resp = self
            .http
            .post(format!("{}/api/speech", self.base))
            .json(&payload)
            .timeout(GENERATE)
            .send()
            .await
            .map_err(|e| format!("voice studio speech request failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(extract_error(resp).await);
        }
        let (generation_id, seed) = extract_speech_meta(resp.headers());
        let wav = resp
            .bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("reading speech WAV failed: {e}"))?;
        let duration_secs = parse_wav_duration(&wav);
        Ok(SpeechGenerated {
            wav,
            generation_id,
            seed,
            duration_secs,
        })
    }
}

async fn extract_error(resp: reqwest::Response) -> String {
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if let Ok(val) = serde_json::from_str::<Value>(&text)
        && let Some(msg) = val.get("error").and_then(Value::as_str)
        && !msg.trim().is_empty()
    {
        return msg.trim().to_owned();
    }
    format!("voice studio returned HTTP {status}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    fn make_pcm_wav(sample_rate: u32, channels: u16, bits: u16, frames: u32) -> Vec<u8> {
        let data_len = frames * u32::from(channels) * u32::from(bits / 8);
        let byte_rate = sample_rate * u32::from(channels) * u32::from(bits / 8);
        let block_align = channels * (bits / 8);
        let mut out = Vec::with_capacity(44 + data_len as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16_u32.to_le_bytes());
        out.extend_from_slice(&1_u16.to_le_bytes()); // PCM
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        out.resize(out.len() + data_len as usize, 0);
        out
    }

    #[test]
    fn parses_voices_and_generations_from_irodori_payloads() {
        let voices = parse_voices(&json!({
            "voices": [
                {"id": 3, "created_at": "2026-10-15T03:00:00Z", "name": "Aoi", "model": "Aratako/Irodori-TTS-v4.1-Small-MF", "caption": "bright", "audio_url": "/api/voices/3/audio"},
                {"id": 0, "name": ""}
            ]
        }));
        assert_eq!(voices.len(), 1);
        assert_eq!(voices[0].id, 3);
        assert_eq!(voices[0].name, "Aoi");
        assert_eq!(voices[0].caption, "bright");

        let gens = parse_generations(&json!({
            "generations": [
                {"id": 12, "created_at": "2026-10-15T04:00:00Z", "text": "Hello.", "character": "Aoi", "voice_id": 3, "favorite": true, "saved": false, "seed": "42", "speed": 1.0, "model": "Aratako/Irodori-TTS-v4.1-Small-MF"}
            ],
            "file_errors": []
        }));
        assert_eq!(gens.len(), 1);
        assert_eq!(gens[0].id, 12);
        assert_eq!(gens[0].character.as_deref(), Some("Aoi"));
        assert_eq!(gens[0].voice_id, Some(3));
        assert!(gens[0].favorite);
    }

    #[test]
    fn extracts_generation_id_and_seed_headers() {
        let mut headers = HeaderMap::new();
        headers.insert("x-generation-id", HeaderValue::from_static("42"));
        headers.insert("x-seed", HeaderValue::from_static("123456"));
        assert_eq!(
            extract_speech_meta(&headers),
            (Some(42), Some("123456".to_owned()))
        );
    }

    #[test]
    fn computes_wav_duration_including_extra_chunks_and_silent_wav() {
        let wav = make_pcm_wav(48_000, 1, 16, 48_000 * 3);
        let dur = parse_wav_duration(&wav).expect("duration");
        assert!((dur - 3.0).abs() < 1e-6, "dur={dur}");

        // Extra JUNK chunk before data chunk must be skipped cleanly
        let mut with_junk = wav[..36].to_vec();
        with_junk.extend_from_slice(b"JUNK");
        with_junk.extend_from_slice(&4_u32.to_le_bytes());
        with_junk.extend_from_slice(&[0, 0, 0, 0]);
        with_junk.extend_from_slice(&wav[36..]);
        let dur_junk = parse_wav_duration(&with_junk).expect("junk duration");
        assert!((dur_junk - 3.0).abs() < 1e-6);

        assert!(parse_wav_duration(b"not a wav").is_none());

        let silent = silent_wav();
        let silent_dur = parse_wav_duration(&silent).expect("silent wav valid");
        assert!(silent_dur > 0.0 && silent_dur < 0.2);
    }

    #[test]
    fn validates_audio_extensions_and_rejects_empty_or_unknown() {
        let wav = make_pcm_wav(32_000, 2, 16, 3200);
        assert_eq!(valid_audio_ext(Some("line.WAV"), &wav).unwrap(), "wav");
        assert_eq!(valid_audio_ext(None, &wav).unwrap(), "wav");
        assert!(valid_audio_ext(Some("empty.wav"), &[]).is_err());
        assert!(valid_audio_ext(Some("bad.txt"), b"hello world").is_err());
    }

    #[test]
    fn computes_clip_window_overlap_for_chained_videos() {
        // Clip 1: [0.0, 5.875), speech: [1.0, 4.0) -> trim_start=0.0, dur=3.0, lead_pad=1.0
        assert_eq!(
            speech_clip_window(0.0, 5.875, 1.0, 3.0),
            Some((0.0, 3.0, 1.0))
        );
        // Clip 2: [4.25, 10.125), speech: [1.0, 7.0) -> overlap [4.25, 7.0) => src_start=3.25, dur=2.75, pad=0.0
        let (s, d, p) = speech_clip_window(4.25, 5.875, 1.0, 6.0).expect("overlap");
        assert!((s - 3.25).abs() < 1e-6 && (d - 2.75).abs() < 1e-6 && p.abs() < 1e-6);
        // Disjoint: Clip 2 starts after speech ends
        assert_eq!(speech_clip_window(4.25, 5.875, 0.0, 3.0), None);
    }
}
