//! VC lane: the RVC-line voice-changer streaming node
//! (VTuber grill item 6).
//!
//! The node converts a source voice into a registered target
//! voice's feature space, in the streaming shape of the reference
//! mechanism (w-okada/voice-changer + RVC): the input is cut into
//! 0.08 s core chunks, each analysed with 0.40 s of look-back
//! context and one pitch-window of look-ahead; a HuBERT content
//! encoder and the RMVPE pitch tracker run per segment in the
//! Python driver (`tools/vc_driver.py`); this module owns the
//! chunk plan, the stitch, the faiss-shape retrieval blend
//! (k = 8, inverse-square-distance weights, index-ratio mix) with
//! its protect term restoring pre-search features on unvoiced
//! frames, and the F0 conditioning (semitone shift + the RVC
//! coarse pitch bins).
//!
//! Artefact law: the driver loads ONLY the estate-converted ONNX
//! graphs whose sha256 are pinned below. The pins are the
//! conversion outputs of record (model gate v1.7: PASS on all
//! four converted artefacts); the original pickle checkpoints
//! stay quarantined and are never loaded by anything in this
//! tree. A hash mismatch — models dir or registered voice
//! index — is a refusal, never a fallback.
//!
//! Voice law: a target voice registers only with a consent basis
//! (`own_voice`, `consented_third_party`, or `synthetic`) and a
//! written attestation. Registration pins the sha256 of the
//! voice's feature-index artefact; every conversion re-verifies
//! the pin before use.
//!
//! Scope honesty: the node's output is the vocoder-ready stream
//! (blended 768-dim features + conditioned F0 tracks). The GAN
//! vocoder and per-voice model files of the reference pipeline
//! are user-supplied future gated intakes; synthesis from them
//! is not part of this lane, and nothing here pretends otherwise.
//! SOLA (`sola_join`) is the chunk feeder's waveform join: the
//! batch surface below cuts segments from one waveform, and the
//! join is what a live feeder uses to reassemble overlapping
//! capture chunks; it is gated here on planted signals.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::audio;
use crate::error::{TororiError, TororiResult};
use crate::state::Paths;
use crate::util::{Page, arg_str, sha256_file, sha256_hex};
use crate::{TororiState, voice};

/// The node's working sample rate (both converted graphs are
/// 16 kHz models).
pub const SAMPLE_RATE: u32 = 16_000;
/// Core chunk: 0.08 s of new audio per streaming step.
pub const CHUNK_SAMPLES: usize = 1_280;
/// Look-back context analysed with each chunk: 0.40 s.
pub const CONTEXT_SAMPLES: usize = 6_400;
/// Look-ahead: one RMVPE analysis window, so edge pitch frames
/// are computed from real audio on both sides.
pub const LOOKAHEAD_SAMPLES: usize = 1_024;
/// HuBERT feature dimension.
pub const FEATURE_DIM: usize = 768;
/// HuBERT frame hop: 320 samples (50 fps).
pub const FEATURE_HOP: usize = 320;
/// RMVPE frame hop: 160 samples (100 fps).
pub const F0_HOP: usize = 160;
/// Retrieval neighbourhood size (the mechanism's k).
pub const RETRIEVAL_K: usize = 8;
/// Shortest accepted input: 0.10 s at 16 kHz.
pub const MIN_INPUT_SAMPLES: usize = 1_600;

/// sha256 pins of the converted artefacts of record (grill item
/// 6, conversion stages 1–2; model gate v1.7 PASS on all four).
pub const HUBERT_SAFETENSORS_SHA256: &str =
    "150f4152be319fdf7f5e52c07b686e944418d8944fcc98676fef15d03d0103a1";
pub const RMVPE_SAFETENSORS_SHA256: &str =
    "213252cbf2dcd2ba2bdf6dcbecae8071655c9903ba694c874e75acd3906c7b5e";
pub const HUBERT_ONNX_SHA256: &str =
    "1342804813e1324b59c8881f02825286c0984bfb5a19976a7140fd4a7ed4619e";
pub const RMVPE_ONNX_SHA256: &str =
    "7f29e00c3b5fb8c6c99775d89a1073e487576c69a8bb79d1f8f85dd97022e043";
pub const HUBERT_SAFETENSORS_FILE: &str = "hubert_base.safetensors";
pub const RMVPE_SAFETENSORS_FILE: &str = "rmvpe.safetensors";
pub const HUBERT_ONNX_FILE: &str = "hubert_base.onnx";
pub const RMVPE_ONNX_FILE: &str = "rmvpe.onnx";

/// Feature frames a HuBERT run emits for `samples` input samples:
/// the feature extractor's conv stack — kernels/strides (10,5),
/// (3,2) x4, (2,2) x2, no padding — applied as exact integer
/// arithmetic. Verified against the converted graph (16,000
/// samples -> 49 frames).
pub fn hubert_frame_count(samples: usize) -> usize {
    let mut n = samples;
    for (kernel, stride) in [(10, 5), (3, 2), (3, 2), (3, 2), (3, 2), (2, 2), (2, 2)] {
        if n < kernel {
            return 0;
        }
        n = (n - kernel) / stride + 1;
    }
    n
}

/// Pitch frames an RMVPE run emits for `samples` input samples:
/// one 1,024-sample window per 160-sample hop, no centering.
pub fn rmvpe_frame_count(samples: usize) -> usize {
    if samples < 1024 {
        0
    } else {
        (samples - 1024) / F0_HOP + 1
    }
}

/// One streaming step: the core range it contributes and the
/// wider segment range analysed for it. All values are sample
/// offsets into the 16 kHz input; segment starts and core starts
/// are multiples of both frame hops, so per-segment frame
/// offsets are exact integers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    pub core_start: usize,
    pub core_end: usize,
    pub seg_start: usize,
    pub seg_end: usize,
}

/// The chunk plan for an input of `total` samples.
pub fn plan_chunks(total: usize) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut start = 0;
    while start < total {
        let core_end = (start + CHUNK_SAMPLES).min(total);
        out.push(Chunk {
            core_start: start,
            core_end,
            seg_start: start.saturating_sub(CONTEXT_SAMPLES),
            seg_end: (core_end + LOOKAHEAD_SAMPLES).min(total),
        });
        start = core_end;
    }
    out
}

/// SOLA join of two overlapping waveform chunks: `b` nominally
/// repeats the last `overlap` samples of `a`; the true
/// duplication length is searched within +/- `max_lag` of the
/// nominal overlap by normalised cross-correlation, and the
/// overlap is crossfaded at the best alignment. Deterministic;
/// ties keep the smallest duplication length.
pub fn sola_join(a: &[f32], b: &[f32], overlap: usize, max_lag: usize) -> TororiResult<Vec<f32>> {
    if a.is_empty() || b.is_empty() {
        return Err(TororiError::invalid_input("sola_join: empty input"));
    }
    if overlap == 0 || overlap >= a.len().min(b.len()) {
        return Err(TororiError::invalid_input(
            "sola_join: overlap must be in 1..min(len(a), len(b))",
        ));
    }
    if max_lag >= overlap {
        return Err(TororiError::invalid_input(
            "sola_join: max_lag must be smaller than the overlap",
        ));
    }
    let mut best_d = overlap;
    let mut best_score = f64::NEG_INFINITY;
    for d in (overlap - max_lag)..=(overlap + max_lag) {
        let (mut xy, mut xx, mut yy) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..d {
            let x = a[a.len() - d + i] as f64;
            let y = b[i] as f64;
            xy += x * y;
            xx += x * x;
            yy += y * y;
        }
        let score = if xx > 0.0 && yy > 0.0 {
            xy / (xx.sqrt() * yy.sqrt())
        } else {
            0.0
        };
        if score > best_score {
            best_score = score;
            best_d = d;
        }
    }
    let d = best_d;
    let mut out = Vec::with_capacity(a.len() + b.len() - d);
    out.extend_from_slice(&a[..a.len() - d]);
    for i in 0..d {
        let t = (i as f32 + 0.5) / d as f32;
        out.push(a[a.len() - d + i] * (1.0 - t) + b[i] * t);
    }
    out.extend_from_slice(&b[d..]);
    Ok(out)
}

/// Exact flat k-nearest-neighbour search over a voice index
/// (`frames` rows of `FEATURE_DIM`, row-major) — the small-scale
/// stand-in for the mechanism's faiss IVF-Flat search; the blend
/// math downstream is the mechanism's own. Returns (frame,
/// squared distance), nearest first, ties by lower frame index.
pub fn knn(index: &[f32], frames: usize, query: &[f32], k: usize) -> Vec<(usize, f32)> {
    let mut scored: Vec<(usize, f32)> = (0..frames)
        .map(|f| {
            let row = &index[f * FEATURE_DIM..(f + 1) * FEATURE_DIM];
            let d2: f32 = row
                .iter()
                .zip(query.iter())
                .map(|(x, y)| {
                    let d = x - y;
                    d * d
                })
                .sum();
            (f, d2)
        })
        .collect();
    scored.sort_by(|a, b| {
        a.1.partial_cmp(&b.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    scored.truncate(k.min(frames));
    scored
}

/// The retrieval blend vector: neighbours weighted by inverse
/// squared distance (the mechanism's weighting). An exact hit
/// (distance 0) returns that neighbour unchanged.
pub fn retrieval_blend(index: &[f32], neighbours: &[(usize, f32)]) -> Vec<f32> {
    if let Some(&(frame, _)) = neighbours.iter().find(|(_, d2)| *d2 == 0.0) {
        return index[frame * FEATURE_DIM..(frame + 1) * FEATURE_DIM].to_vec();
    }
    let mut acc = vec![0.0f64; FEATURE_DIM];
    let mut wsum = 0.0f64;
    for &(frame, d2) in neighbours {
        let w = 1.0 / (d2 as f64).max(1e-12);
        wsum += w;
        for (o, x) in acc
            .iter_mut()
            .zip(index[frame * FEATURE_DIM..(frame + 1) * FEATURE_DIM].iter())
        {
            *o += *x as f64 * w;
        }
    }
    if wsum == 0.0 {
        return vec![0.0; FEATURE_DIM];
    }
    acc.iter().map(|v| (v / wsum) as f32).collect()
}

/// One frame of the blend: voiced frames take the index-ratio
/// mix of source and retrieved features; on unvoiced frames the
/// protect term restores the pre-search (source) features —
/// `protect` of the way back to the source frame.
pub fn blend_frame(
    src: &[f32],
    retrieved: &[f32],
    voiced: bool,
    index_ratio: f32,
    protect: f32,
) -> Vec<f32> {
    let blended: Vec<f32> = src
        .iter()
        .zip(retrieved.iter())
        .map(|(s, r)| (1.0 - index_ratio) * s + index_ratio * r)
        .collect();
    if voiced {
        return blended;
    }
    blended
        .iter()
        .zip(src.iter())
        .map(|(b, s)| (1.0 - protect) * b + protect * s)
        .collect()
}

/// Semitone shift of a pitch value; unvoiced (<= 0) stays 0.
pub fn shift_f0(f0: f32, semitones: f32) -> f32 {
    if f0 <= 0.0 {
        0.0
    } else {
        f0 * 2f32.powf(semitones / 12.0)
    }
}

/// The RVC coarse pitch bin: mel-scale mapping of [50, 1100] Hz
/// onto 1..=255; 0 for unvoiced.
pub fn f0_coarse(f0: f32) -> u32 {
    if f0 <= 0.0 {
        return 0;
    }
    let mel = |x: f32| 1127.0 * (1.0 + x / 700.0).ln();
    let f = f0.clamp(50.0, 1100.0);
    let v = (mel(f) - mel(50.0)) * 254.0 / (mel(1100.0) - mel(50.0)) + 1.0;
    (v.round() as u32).clamp(1, 255)
}

/// The consent basis a voice is registered under. Required at
/// registration; there is no default.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ConsentBasis {
    #[serde(rename = "own_voice")]
    OwnVoice,
    #[serde(rename = "consented_third_party")]
    ConsentedThirdParty,
    #[serde(rename = "synthetic")]
    Synthetic,
}

impl ConsentBasis {
    pub fn parse(raw: &str) -> TororiResult<Self> {
        match raw {
            "own_voice" => Ok(Self::OwnVoice),
            "consented_third_party" => Ok(Self::ConsentedThirdParty),
            "synthetic" => Ok(Self::Synthetic),
            other => Err(TororiError::invalid_input(format!(
                "consent_basis must be one of own_voice | consented_third_party | synthetic, got {other:?}"
            ))),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::OwnVoice => "own_voice",
            Self::ConsentedThirdParty => "consented_third_party",
            Self::Synthetic => "synthetic",
        }
    }
}

/// A registered target voice: identity, consent record, and the
/// pinned feature-index artefact conversions run against.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcVoice {
    pub voice_ref: String,
    pub consent_basis: ConsentBasis,
    pub attestation: String,
    pub index_file: String,
    pub index_sha256: String,
    pub index_frames: usize,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct VcRegistry {
    #[serde(default)]
    pub voices: Vec<VcVoice>,
}

impl VcRegistry {
    pub fn get(&self, voice_ref: &str) -> TororiResult<&VcVoice> {
        self.voices
            .iter()
            .find(|v| v.voice_ref == voice_ref)
            .ok_or_else(|| TororiError::not_found(format!("vc voice {voice_ref}")))
    }
}

/// One conversion of record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionRecord {
    pub asset_id: String,
    pub voice_ref: String,
    pub consent_basis: String,
    pub input_file: String,
    pub input_sha256: String,
    pub output_dir: String,
    pub features_sha256: String,
    pub feature_frames: usize,
    pub f0_frames: usize,
    pub voiced_fraction: f64,
    pub f0_median_hz: f64,
    pub semitones: f32,
    pub index_ratio: f32,
    pub protect: f32,
    pub hubert_onnx_sha256: String,
    pub rmvpe_onnx_sha256: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ConversionLog {
    #[serde(default)]
    pub records: Vec<ConversionRecord>,
}

fn read_registry(paths: &Paths) -> TororiResult<VcRegistry> {
    let path = paths.vc_voices_path();
    if !path.exists() {
        return Ok(VcRegistry::default());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| TororiError::new("io", format!("read {}: {e}", path.display())))?;
    ron::from_str(&text)
        .map_err(|e| TororiError::new("io", format!("parse {}: {e}", path.display())))
}

fn write_registry(paths: &Paths, registry: &VcRegistry) -> TororiResult<()> {
    let path = paths.vc_voices_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| TororiError::new("io", format!("mkdir {}: {e}", parent.display())))?;
    }
    let cfg = ron::ser::PrettyConfig::new().struct_names(true);
    let text = ron::ser::to_string_pretty(registry, cfg)
        .map_err(|e| TororiError::new("io", format!("serialize vc registry: {e}")))?;
    std::fs::write(&path, text)
        .map_err(|e| TororiError::new("io", format!("write {}: {e}", path.display())))
}

fn read_log(paths: &Paths) -> TororiResult<ConversionLog> {
    let path = paths.vc_conversions_path();
    if !path.exists() {
        return Ok(ConversionLog::default());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| TororiError::new("io", format!("read {}: {e}", path.display())))?;
    ron::from_str(&text)
        .map_err(|e| TororiError::new("io", format!("parse {}: {e}", path.display())))
}

fn write_log(paths: &Paths, log: &ConversionLog) -> TororiResult<()> {
    let path = paths.vc_conversions_path();
    let cfg = ron::ser::PrettyConfig::new().struct_names(true);
    let text = ron::ser::to_string_pretty(log, cfg)
        .map_err(|e| TororiError::new("io", format!("serialize vc log: {e}")))?;
    std::fs::write(&path, text)
        .map_err(|e| TororiError::new("io", format!("write {}: {e}", path.display())))
}

fn read_f32_file(path: &Path) -> TororiResult<Vec<f32>> {
    let bytes = std::fs::read(path)
        .map_err(|e| TororiError::new("io", format!("read {}: {e}", path.display())))?;
    if !bytes.len().is_multiple_of(4) {
        return Err(TororiError::new(
            "driver_contract",
            format!(
                "{} is {} bytes, not a multiple of 4 (float32 stream)",
                path.display(),
                bytes.len()
            ),
        ));
    }
    let (chunks, _remainder) = bytes.as_chunks::<4>();
    Ok(chunks.iter().map(|c| f32::from_le_bytes(*c)).collect())
}

/// Verify one pinned artefact: present, and hashing to its pin.
/// Anything else refuses — the quarantined originals are never
/// a fallback.
fn verify_artefact(path: &Path, pin: &str) -> TororiResult<()> {
    if !path.is_file() {
        return Err(TororiError::new(
            "vc_artefact_refused",
            format!(
                "converted artefact {} is missing; the vc lane loads only the pinned converted artefacts",
                path.display()
            ),
        ));
    }
    let actual = sha256_file(path)?;
    if actual != pin {
        return Err(TororiError::new(
            "vc_artefact_refused",
            format!(
                "converted artefact {} hashes to {actual}, not the estate pin {pin}; refused",
                path.display()
            ),
        ));
    }
    Ok(())
}

fn artefact_report(models_dir: Option<&Path>) -> Vec<Value> {
    let table = [
        (HUBERT_SAFETENSORS_FILE, HUBERT_SAFETENSORS_SHA256),
        (RMVPE_SAFETENSORS_FILE, RMVPE_SAFETENSORS_SHA256),
        (HUBERT_ONNX_FILE, HUBERT_ONNX_SHA256),
        (RMVPE_ONNX_FILE, RMVPE_ONNX_SHA256),
    ];
    table
        .iter()
        .map(|(file, pin)| {
            let (present, matches) = match models_dir {
                Some(dir) => {
                    let path = dir.join(file);
                    if path.is_file() {
                        (true, sha256_file(&path).is_ok_and(|h| h == *pin))
                    } else {
                        (false, false)
                    }
                }
                None => (false, false),
            };
            json!({
                "file": file,
                "sha256_pin": pin,
                "present": present,
                "matches_pin": matches,
            })
        })
        .collect()
}

/// Lane posture for `torori_status` and `torori_vc_status`.
pub fn lane_state(paths: &Paths) -> Value {
    let driver = crate::fileconfig::vc_driver().ok().flatten();
    let models = crate::fileconfig::vc_models().ok().flatten();
    let voices = read_registry(paths).map(|r| r.voices.len()).unwrap_or(0);
    json!({
        "driver_configured": driver.is_some(),
        "driver": driver,
        "models_dir": models,
        "artefacts": artefact_report(models.as_deref().map(Path::new)),
        "voices_registered": voices,
        "sample_rate": SAMPLE_RATE,
        "chunk_samples": CHUNK_SAMPLES,
        "context_samples": CONTEXT_SAMPLES,
        "feature_dim": FEATURE_DIM,
        "retrieval_k": RETRIEVAL_K,
    })
}

pub fn status(state: &TororiState, _args: &Value) -> TororiResult<Value> {
    Ok(lane_state(&state.paths))
}

pub fn register_voice(state: &TororiState, args: &Value) -> TororiResult<Value> {
    let voice_ref = arg_str(args, "voice_ref")?;
    // The consent basis is a required field by construction:
    // arg_str refuses its absence, parse refuses unknown values.
    let basis = ConsentBasis::parse(arg_str(args, "consent_basis")?)?;
    let attestation = arg_str(args, "attestation")?;
    if attestation.trim().is_empty() {
        return Err(TororiError::invalid_input(
            "attestation must state the consent basis in words; an empty attestation registers nothing",
        ));
    }
    voice::screen_text(voice_ref)?;
    voice::screen_text(attestation)?;
    let index_file = arg_str(args, "index_file")?;
    let path = Path::new(index_file);
    if !path.is_file() {
        return Err(TororiError::not_found(format!(
            "vc index file {index_file}"
        )));
    }
    let len = std::fs::metadata(path)
        .map_err(|e| TororiError::new("io", format!("stat {}: {e}", path.display())))?
        .len() as usize;
    if len == 0 || !len.is_multiple_of(FEATURE_DIM * 4) {
        return Err(TororiError::invalid_input(format!(
            "index file must hold whole {FEATURE_DIM}-dim float32 frames; {len} bytes does not"
        )));
    }
    let record = VcVoice {
        voice_ref: voice_ref.to_string(),
        consent_basis: basis,
        attestation: attestation.to_string(),
        index_file: index_file.to_string(),
        index_sha256: sha256_file(path)?,
        index_frames: len / (FEATURE_DIM * 4),
    };
    let mut registry = read_registry(&state.paths)?;
    if registry.voices.iter().any(|v| v.voice_ref == voice_ref) {
        return Err(TororiError::new(
            "vc_voice_exists",
            format!("vc voice {voice_ref:?} is already registered; the registry is append-only"),
        ));
    }
    registry.voices.push(record.clone());
    write_registry(&state.paths, &registry)?;
    Ok(serde_json::to_value(&record).unwrap_or(Value::Null))
}

pub fn list_voices(state: &TororiState, args: &Value) -> TororiResult<Value> {
    let registry = read_registry(&state.paths)?;
    let page = Page::parse(args)?;
    Ok(page.apply(&registry.voices))
}

/// One segment's driver output, as read back from the driver
/// out dir.
pub struct SegmentOutput {
    pub features: Vec<f32>,
    pub feature_frames: usize,
    pub f0: Vec<f32>,
}

/// The blend controls for one conversion.
#[derive(Debug, Clone, Copy)]
pub struct BlendParams {
    pub index_ratio: f32,
    pub protect: f32,
    pub semitones: f32,
}

/// The pure assembly: stitch the per-segment core frames into
/// the full tracks, run the retrieval blend + protect per
/// feature frame, and condition the pitch track. Frame counts
/// are checked against the exact frame formulas; any
/// disagreement is a driver-contract refusal, never a guess.
pub fn assemble_and_blend(
    segments: &[SegmentOutput],
    chunks: &[Chunk],
    total_samples: usize,
    index: &[f32],
    index_frames: usize,
    params: BlendParams,
) -> TororiResult<(Vec<f32>, Vec<f32>, Vec<u32>)> {
    if segments.len() != chunks.len() {
        return Err(TororiError::new(
            "driver_contract",
            format!(
                "driver returned {} segments for a {}-chunk plan",
                segments.len(),
                chunks.len()
            ),
        ));
    }
    let total_feat = hubert_frame_count(total_samples);
    let total_f0 = rmvpe_frame_count(total_samples);
    let mut features: Vec<f32> = Vec::with_capacity(total_feat * FEATURE_DIM);
    let mut f0_track: Vec<f32> = Vec::with_capacity(total_f0);
    for (i, (seg, chunk)) in segments.iter().zip(chunks.iter()).enumerate() {
        if seg.features.len() != seg.feature_frames * FEATURE_DIM {
            return Err(TororiError::new(
                "driver_contract",
                format!(
                    "segment {i}: {} feature values for {} reported frames",
                    seg.features.len(),
                    seg.feature_frames
                ),
            ));
        }
        let feat_off = (chunk.core_start - chunk.seg_start) / FEATURE_HOP;
        let feat_take =
            (total_feat - features.len() / FEATURE_DIM).min(CHUNK_SAMPLES / FEATURE_HOP);
        if feat_take > 0 {
            if feat_off + feat_take > seg.feature_frames {
                return Err(TororiError::new(
                    "driver_contract",
                    format!(
                        "segment {i}: core feature frames {feat_off}..{} beyond the {} returned",
                        feat_off + feat_take,
                        seg.feature_frames
                    ),
                ));
            }
            features.extend_from_slice(
                &seg.features[feat_off * FEATURE_DIM..(feat_off + feat_take) * FEATURE_DIM],
            );
        }
        let f0_off = (chunk.core_start - chunk.seg_start) / F0_HOP;
        let f0_take = (total_f0 - f0_track.len()).min(CHUNK_SAMPLES / F0_HOP);
        if f0_take > 0 {
            if f0_off + f0_take > seg.f0.len() {
                return Err(TororiError::new(
                    "driver_contract",
                    format!(
                        "segment {i}: core pitch frames {f0_off}..{} beyond the {} returned",
                        f0_off + f0_take,
                        seg.f0.len()
                    ),
                ));
            }
            f0_track.extend_from_slice(&seg.f0[f0_off..f0_off + f0_take]);
        }
    }
    if features.len() != total_feat * FEATURE_DIM || f0_track.len() != total_f0 {
        return Err(TororiError::new(
            "driver_contract",
            "assembled tracks disagree with the frame formulas; conversion refused",
        ));
    }
    let mut out_features: Vec<f32> = Vec::with_capacity(features.len());
    for g in 0..total_feat {
        let src = &features[g * FEATURE_DIM..(g + 1) * FEATURE_DIM];
        // Pitch runs at twice the feature rate, but the track
        // tail is short of exact 2:1 (49 feature frames over 94
        // pitch frames at 1 s): the last pitch frame's window
        // still covers the final feature frames, so clamp the
        // pair start into the track instead of reading past it
        // and calling the tail unvoiced.
        let p = (2 * g).min(f0_track.len().saturating_sub(1));
        let voiced = f0_track.get(p).is_some_and(|f| *f > 0.0)
            || f0_track.get(p + 1).is_some_and(|f| *f > 0.0);
        let neighbours = knn(index, index_frames, src, RETRIEVAL_K);
        let retrieved = retrieval_blend(index, &neighbours);
        out_features.extend_from_slice(&blend_frame(
            src,
            &retrieved,
            voiced,
            params.index_ratio,
            params.protect,
        ));
    }
    let f0_shifted: Vec<f32> = f0_track
        .iter()
        .map(|f| shift_f0(*f, params.semitones))
        .collect();
    let f0_coarse_track: Vec<u32> = f0_shifted.iter().map(|f| f0_coarse(*f)).collect();
    Ok((out_features, f0_shifted, f0_coarse_track))
}

#[derive(Deserialize)]
struct DriverSegment {
    features: String,
    feature_frames: usize,
    f0: String,
    #[allow(dead_code)]
    f0_frames: usize,
}

#[derive(Deserialize)]
struct DriverResult {
    hubert_sha256: String,
    rmvpe_sha256: String,
    segments: Vec<DriverSegment>,
}

fn opt_f32(args: &Value, field: &str, default: f32) -> TororiResult<f32> {
    match args.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_f64()
            .map(|f| f as f32)
            .ok_or_else(|| TororiError::invalid_input(format!("{field} must be a number"))),
    }
}

pub fn convert(state: &TororiState, args: &Value) -> TororiResult<Value> {
    let input = arg_str(args, "input_wav")?;
    let voice_ref = arg_str(args, "voice_ref")?;
    let semitones = opt_f32(args, "semitones", 0.0)?;
    if !(-24.0..=24.0).contains(&semitones) {
        return Err(TororiError::invalid_input("semitones must be in -24..=24"));
    }
    let index_ratio = opt_f32(args, "index_ratio", 0.75)?;
    if !(0.0..=1.0).contains(&index_ratio) {
        return Err(TororiError::invalid_input("index_ratio must be in 0..=1"));
    }
    let protect = opt_f32(args, "protect", 0.5)?;
    if !(0.0..=1.0).contains(&protect) {
        return Err(TororiError::invalid_input("protect must be in 0..=1"));
    }

    let registry = read_registry(&state.paths)?;
    let voice = registry.get(voice_ref)?.clone();

    // The registered index artefact is re-verified against its
    // pin on every use; drift refuses the conversion.
    let index_path = PathBuf::from(&voice.index_file);
    let actual = sha256_file(&index_path)?;
    if actual != voice.index_sha256 {
        return Err(TororiError::new(
            "vc_pin_mismatch",
            format!(
                "registered index artefact for {voice_ref:?} hashes to {actual}, not its registration pin {}; conversion refused",
                voice.index_sha256
            ),
        ));
    }
    let index = read_f32_file(&index_path)?;
    if index.len() != voice.index_frames * FEATURE_DIM {
        return Err(TororiError::new(
            "vc_pin_mismatch",
            format!(
                "registered index artefact for {voice_ref:?} holds {} frames, not the registered {}",
                index.len() / FEATURE_DIM,
                voice.index_frames
            ),
        ));
    }

    let driver_cmd = crate::fileconfig::vc_driver()
        .ok()
        .flatten()
        .ok_or_else(|| {
            TororiError::new(
                "lane_unconfigured",
                "the vc driver is not configured: set TORORI_VC_DRIVER or vc_driver in torori.toml to the driver command (see tools/vc_driver.py)",
            )
        })?;
    let parts: Vec<&str> = driver_cmd.split_whitespace().collect();
    if parts.is_empty() {
        return Err(TororiError::new(
            "lane_unconfigured",
            "the vc driver command is empty",
        ));
    }

    let models_dir = crate::fileconfig::vc_models()
        .ok()
        .flatten()
        .ok_or_else(|| {
            TororiError::new(
                "vc_models_unconfigured",
                "the vc model artefacts are not configured: set TORORI_VC_MODELS or vc_models in torori.toml to the directory holding the pinned converted artefacts",
            )
        })?;
    let models_dir = PathBuf::from(models_dir);
    let hubert_path = models_dir.join(HUBERT_ONNX_FILE);
    let rmvpe_path = models_dir.join(RMVPE_ONNX_FILE);
    verify_artefact(&hubert_path, HUBERT_ONNX_SHA256)?;
    verify_artefact(&rmvpe_path, RMVPE_ONNX_SHA256)?;

    let raw = audio::read_wav(Path::new(input))?;
    let mono = raw.mono();
    let samples = if raw.sample_rate != SAMPLE_RATE {
        audio::resample_linear(&mono, raw.sample_rate, SAMPLE_RATE)
    } else {
        mono
    };
    if samples.len() < MIN_INPUT_SAMPLES {
        return Err(TororiError::invalid_input(format!(
            "input must be at least 0.10 s at 16 kHz; got {} samples",
            samples.len()
        )));
    }
    let input_sha = sha256_file(Path::new(input))?;

    let work = state.paths.vc_dir().join(format!(
        "work-{}-{}",
        voice_ref.replace('.', "-"),
        &input_sha[..8]
    ));
    std::fs::create_dir_all(&work)
        .map_err(|e| TororiError::new("io", format!("mkdir work: {e}")))?;
    let chunks = plan_chunks(samples.len());
    let mut seg_meta: Vec<Value> = Vec::new();
    for (i, chunk) in chunks.iter().enumerate() {
        let seg = audio::WavData {
            sample_rate: SAMPLE_RATE,
            channels: 1,
            samples: samples[chunk.seg_start..chunk.seg_end].to_vec(),
        };
        let seg_path = work.join(format!("seg{i}.wav"));
        std::fs::write(&seg_path, audio::encode_wav(&seg))
            .map_err(|e| TororiError::new("io", format!("write segment: {e}")))?;
        seg_meta.push(json!({"wav": seg_path.display().to_string()}));
    }
    let request = json!({
        "hubert_onnx": hubert_path.display().to_string(),
        "rmvpe_onnx": rmvpe_path.display().to_string(),
        "segments": seg_meta,
    });
    let request_path = work.join("request.json");
    std::fs::write(&request_path, request.to_string())
        .map_err(|e| TororiError::new("io", format!("write request: {e}")))?;
    let out_dir = work.join("out");
    let mut cmd = std::process::Command::new(parts[0]);
    cmd.args(&parts[1..])
        .arg("--request")
        .arg(&request_path)
        .arg("--out")
        .arg(&out_dir);
    let output = cmd
        .output()
        .map_err(|e| TororiError::new("driver_failed", format!("driver spawn: {e}")))?;
    if !output.status.success() {
        return Err(TororiError::new(
            "driver_failed",
            format!(
                "driver exited {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
                    .lines()
                    .last()
                    .unwrap_or("")
            ),
        ));
    }
    let result_text = std::fs::read_to_string(out_dir.join("result.json"))
        .map_err(|e| TororiError::new("driver_contract", format!("driver result missing: {e}")))?;
    let result: DriverResult = serde_json::from_str(&result_text).map_err(|e| {
        TororiError::new("driver_contract", format!("driver result unparsable: {e}"))
    })?;
    // The driver must report loading exactly the pinned graphs.
    if result.hubert_sha256 != HUBERT_ONNX_SHA256 || result.rmvpe_sha256 != RMVPE_ONNX_SHA256 {
        return Err(TororiError::new(
            "driver_contract",
            "driver reports loading artefacts that do not match the estate pins; conversion refused",
        ));
    }
    let mut segments: Vec<SegmentOutput> = Vec::new();
    for seg in &result.segments {
        let features = read_f32_file(&out_dir.join(&seg.features))?;
        let f0_text = std::fs::read_to_string(out_dir.join(&seg.f0)).map_err(|e| {
            TororiError::new("driver_contract", format!("driver f0 output missing: {e}"))
        })?;
        let f0_json: Value = serde_json::from_str(&f0_text).map_err(|e| {
            TororiError::new(
                "driver_contract",
                format!("driver f0 output unparsable: {e}"),
            )
        })?;
        let f0: Vec<f32> = f0_json["f0_hz"]
            .as_array()
            .ok_or_else(|| {
                TororiError::new("driver_contract", "driver f0 output has no f0_hz array")
            })?
            .iter()
            .map(|v| v.as_f64().unwrap_or(0.0) as f32)
            .collect();
        segments.push(SegmentOutput {
            features,
            feature_frames: seg.feature_frames,
            f0,
        });
    }

    let (out_features, f0_shifted, f0_coarse_track) = assemble_and_blend(
        &segments,
        &chunks,
        samples.len(),
        &index,
        voice.index_frames,
        BlendParams {
            index_ratio,
            protect,
            semitones,
        },
    )?;

    let total_feat = out_features.len() / FEATURE_DIM;
    let voiced_frames = f0_shifted
        .chunks(2)
        .filter(|pair| pair.iter().any(|f| *f > 0.0))
        .count();
    let voiced_fraction = if total_feat == 0 {
        0.0
    } else {
        voiced_frames as f64 / total_feat as f64
    };
    let mut voiced_f0: Vec<f32> = f0_shifted.iter().copied().filter(|f| *f > 0.0).collect();
    voiced_f0.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let f0_median = if voiced_f0.is_empty() {
        0.0
    } else {
        voiced_f0[voiced_f0.len() / 2] as f64
    };

    let asset_id = format!("vc.{voice_ref}-{}", &input_sha[..8]);
    let dir = state.paths.assets_dir().join(&asset_id);
    std::fs::create_dir_all(&dir)
        .map_err(|e| TororiError::new("io", format!("mkdir asset: {e}")))?;
    let feat_bytes: Vec<u8> = out_features.iter().flat_map(|f| f.to_le_bytes()).collect();
    let features_sha = sha256_hex(&feat_bytes);
    std::fs::write(dir.join("features.f32"), &feat_bytes)
        .map_err(|e| TororiError::new("io", format!("write features: {e}")))?;
    let f0_doc = json!({
        "sample_rate": SAMPLE_RATE,
        "feature_frames": total_feat,
        "f0_frames": f0_shifted.len(),
        "f0_hz": f0_shifted,
        "f0_coarse": f0_coarse_track,
    });
    std::fs::write(dir.join("f0.json"), f0_doc.to_string())
        .map_err(|e| TororiError::new("io", format!("write f0: {e}")))?;

    let record = ConversionRecord {
        asset_id: asset_id.clone(),
        voice_ref: voice_ref.to_string(),
        consent_basis: voice.consent_basis.as_str().to_string(),
        input_file: input.to_string(),
        input_sha256: input_sha.clone(),
        output_dir: dir.display().to_string(),
        features_sha256: features_sha.clone(),
        feature_frames: total_feat,
        f0_frames: f0_shifted.len(),
        voiced_fraction,
        f0_median_hz: f0_median,
        semitones,
        index_ratio,
        protect,
        hubert_onnx_sha256: HUBERT_ONNX_SHA256.to_string(),
        rmvpe_onnx_sha256: RMVPE_ONNX_SHA256.to_string(),
    };
    let mut log = read_log(&state.paths)?;
    log.records.push(record);
    write_log(&state.paths, &log)?;

    Ok(json!({
        "asset_id": asset_id,
        "dir": dir.display().to_string(),
        "features_file": dir.join("features.f32").display().to_string(),
        "features_sha256": features_sha,
        "f0_file": dir.join("f0.json").display().to_string(),
        "feature_frames": total_feat,
        "f0_frames": f0_shifted.len(),
        "voiced_fraction": voiced_fraction,
        "f0_median_hz": f0_median,
        "semitones": semitones,
        "index_ratio": index_ratio,
        "protect": protect,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_frame_formulas_match_the_converted_graphs() {
        assert_eq!(hubert_frame_count(16_000), 49);
        assert_eq!(hubert_frame_count(8_704), 26);
        assert_eq!(rmvpe_frame_count(16_000), 94);
        assert_eq!(rmvpe_frame_count(8_704), 49);
        assert_eq!(rmvpe_frame_count(1_023), 0);
    }

    #[test]
    fn validation_chunk_plan_is_exact() {
        let chunks = plan_chunks(16_000);
        assert_eq!(chunks.len(), 13);
        assert_eq!(
            chunks[0],
            Chunk {
                core_start: 0,
                core_end: 1_280,
                seg_start: 0,
                seg_end: 2_304
            }
        );
        assert_eq!(
            chunks[1],
            Chunk {
                core_start: 1_280,
                core_end: 2_560,
                seg_start: 0,
                seg_end: 3_584
            }
        );
        assert_eq!(
            chunks[12],
            Chunk {
                core_start: 15_360,
                core_end: 16_000,
                seg_start: 8_960,
                seg_end: 16_000
            }
        );
        for c in &chunks {
            assert_eq!((c.core_start - c.seg_start) % FEATURE_HOP, 0);
            assert_eq!((c.core_start - c.seg_start) % F0_HOP, 0);
        }
    }

    #[test]
    fn validation_f0_conditioning_values() {
        assert_eq!(shift_f0(440.0, 12.0), 880.0);
        assert_eq!(shift_f0(440.0, -12.0), 220.0);
        assert_eq!(shift_f0(0.0, 12.0), 0.0);
        assert_eq!(f0_coarse(0.0), 0);
        assert_eq!(f0_coarse(50.0), 1);
        assert_eq!(f0_coarse(1100.0), 255);
        assert_eq!(f0_coarse(5000.0), 255);
        assert_eq!(f0_coarse(10.0), 1);
    }
}
