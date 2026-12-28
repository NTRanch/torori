//! VC lane gate (grill item 6): planted controls for the
//! streaming core — half validation (chunk arithmetic, SOLA on
//! planted signals, blend math on planted vectors, registration
//! round-trip, assembly stitch) and half adversarial (consent
//! refusals, pin drift, malformed artefacts, driver-contract
//! violations — typed refusals, no panics). The real-model run
//! on primo is reported separately in the item account, in the
//! shape of the voice lane's T4 gate.

use serde_json::json;
use torori::TororiState;
use torori::state::Paths;
use torori::util::sha256_file;
use torori::vc::{
    BlendParams, FEATURE_DIM, SegmentOutput, assemble_and_blend, blend_frame, f0_coarse, knn,
    plan_chunks, register_voice, retrieval_blend, sola_join,
};

fn params(index_ratio: f32, protect: f32) -> BlendParams {
    BlendParams {
        index_ratio,
        protect,
        semitones: 0.0,
    }
}

fn fixture_state(tag: &str) -> (std::path::PathBuf, TororiState) {
    let base = std::env::temp_dir().join(format!("torori-vc-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let data = base.join("data");
    std::fs::create_dir_all(data.join("voices")).unwrap();
    std::fs::create_dir_all(data.join("pairs")).unwrap();
    std::fs::create_dir_all(data.join("catalogue")).unwrap();
    std::fs::write(
        data.join("voices/identities.ron"),
        r#"(identities: [
    (identity_ref: "voice.fixture.motte", construction: VoiceDesign(record_ref: "design.fixture.1", seed_manifest_ref: "seedman.fixture.1"),
     locked_reference: None, accent_profile_ref: None, lock_state: Designed),
])"#,
    )
    .unwrap();
    let paths = Paths::resolve(Some(data), Some(base.join("state")));
    let state = TororiState::load(paths).expect("load");
    (base, state)
}

fn write_index(path: &std::path::Path, frames: usize, fill: f32) {
    let values = vec![fill; frames * FEATURE_DIM];
    let bytes: Vec<u8> = values.iter().flat_map(|f| f.to_le_bytes()).collect();
    std::fs::write(path, bytes).unwrap();
}

// ── Validation ────────────────────────────────────────────────

#[test]
fn validation_sola_reconstructs_a_planted_signal() {
    // A two-tone signal with incommensurate periods, so the
    // correlation peak is unique. b starts 500 samples before a
    // ends: the true duplication is 500.
    let sine: Vec<f32> = (0..4000)
        .map(|i| {
            let t = i as f64 / 16_000.0;
            (2.0 * std::f64::consts::PI * 200.0 * t).sin() as f32
                + 0.5 * (2.0 * std::f64::consts::PI * 523.25 * t).sin() as f32
        })
        .collect();
    let a = &sine[0..2000];
    let b = &sine[1500..3500];
    let joined = sola_join(a, b, 480, 100).expect("join");
    assert_eq!(joined.len(), 3500);
    let max_err = joined
        .iter()
        .zip(sine[0..3500].iter())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0f32, f32::max);
    assert!(max_err < 1e-5, "max reconstruction error {max_err}");
}

#[test]
fn validation_blend_math_on_planted_vectors() {
    // Index of 8 constant vectors (frame j is all-j). A query at
    // exactly 3.0 is an exact hit; at 3.4 the blend is the
    // inverse-square-weighted mean of the constants.
    let mut index = Vec::new();
    for j in 0..8 {
        index.extend(std::iter::repeat_n(j as f32, FEATURE_DIM));
    }
    let query = vec![3.0f32; FEATURE_DIM];
    let neighbours = knn(&index, 8, &query, 8);
    assert_eq!(neighbours[0], (3, 0.0));
    let blended = retrieval_blend(&index, &neighbours);
    assert!(blended.iter().all(|v| *v == 3.0));

    let query = vec![3.4f32; FEATURE_DIM];
    let neighbours = knn(&index, 8, &query, 8);
    let blended = retrieval_blend(&index, &neighbours);
    let mut num = 0.0f64;
    let mut den = 0.0f64;
    for j in 0..8 {
        let w = 1.0 / (3.4 - j as f64).powi(2);
        num += w * j as f64;
        den += w;
    }
    let expected = (num / den) as f32;
    assert!(
        blended.iter().all(|v| (v - expected).abs() < 1e-4),
        "expected constant {expected}, got {}",
        blended[0]
    );

    // Frame-level mix + protect, exact arithmetic on small slices.
    let src = [2.0f32, 4.0];
    let retrieved = [6.0f32, 8.0];
    assert_eq!(
        blend_frame(&src, &retrieved, true, 0.25, 0.5),
        vec![3.0, 5.0]
    );
    assert_eq!(
        blend_frame(&src, &retrieved, false, 0.25, 0.5),
        vec![2.5, 4.5]
    );
    assert_eq!(
        blend_frame(&src, &retrieved, false, 0.25, 1.0),
        vec![2.0, 4.0]
    );
    assert_eq!(
        blend_frame(&src, &retrieved, true, 0.0, 0.5),
        vec![2.0, 4.0]
    );
}

#[test]
fn validation_registration_round_trip() {
    let (base, state) = fixture_state("reg");
    let index_path = base.join("voice-index.f32");
    write_index(&index_path, 16, 0.25);
    let out = register_voice(
        &state,
        &json!({
            "voice_ref": "vc.fixture.alto",
            "consent_basis": "own_voice",
            "attestation": "the operator's own voice, recorded by the operator",
            "index_file": index_path.display().to_string(),
        }),
    )
    .expect("register");
    assert_eq!(out["index_frames"], 16);
    assert_eq!(
        out["index_sha256"],
        sha256_file(&index_path).unwrap().as_str()
    );
    let listed = torori::vc::list_voices(&state, &json!({})).expect("list");
    assert_eq!(listed["total"], 1);
    // The registry persists across a reload.
    let paths = Paths::resolve(Some(base.join("data")), Some(base.join("state")));
    let state2 = TororiState::load(paths).expect("reload");
    let listed2 = torori::vc::list_voices(&state2, &json!({})).expect("list after reload");
    assert_eq!(listed2["total"], 1);
}

#[test]
fn validation_assembly_stitch_and_blend() {
    // Planted segment outputs for a 1 s input: feature frame j of
    // segment i carries j in dim 0, zeros elsewhere; pitch is a
    // steady 220 Hz. The stitch must reproduce the plan's core
    // frames in order.
    let total = 16_000usize;
    let chunks = plan_chunks(total);
    let segments: Vec<SegmentOutput> = chunks
        .iter()
        .map(|c| {
            let seg_len = c.seg_end - c.seg_start;
            let nf = torori::vc::hubert_frame_count(seg_len);
            let mut features = vec![0.0f32; nf * FEATURE_DIM];
            for j in 0..nf {
                features[j * FEATURE_DIM] = j as f32;
            }
            SegmentOutput {
                features,
                feature_frames: nf,
                f0: vec![220.0; torori::vc::rmvpe_frame_count(seg_len)],
            }
        })
        .collect();
    // Index: 16 constant-0.5 frames; retrieval always returns 0.5.
    let mut index = Vec::new();
    for _ in 0..16 {
        index.extend(std::iter::repeat_n(0.5f32, FEATURE_DIM));
    }

    // Ratio 0: output is the untouched stitch.
    let (out, f0, coarse) =
        assemble_and_blend(&segments, &chunks, total, &index, 16, params(0.0, 0.5))
            .expect("assemble");
    assert_eq!(out.len(), 49 * FEATURE_DIM);
    assert_eq!(f0.len(), 94);
    assert!(f0.iter().all(|f| *f == 220.0));
    assert!(coarse.iter().all(|c| *c == f0_coarse(220.0)));
    let dim0: Vec<f32> = (0..49).map(|g| out[g * FEATURE_DIM]).collect();
    assert_eq!(&dim0[0..4], &[0.0, 1.0, 2.0, 3.0]); // chunk 0, ctx 0
    assert_eq!(&dim0[4..8], &[4.0, 5.0, 6.0, 7.0]); // chunk 1, ctx 4
    assert_eq!(&dim0[20..24], &[20.0, 21.0, 22.0, 23.0]); // chunk 5, ctx 20
    assert_eq!(&dim0[24..28], &[20.0, 21.0, 22.0, 23.0]); // chunk 6, seg starts 1280
    assert_eq!(dim0[48], 20.0); // final chunk: ctx 20, one core frame

    // Ratio 1 on voiced frames: output is the retrieved constant
    // (to weighted-mean float tolerance).
    let (out, _, _) =
        assemble_and_blend(&segments, &chunks, total, &index, 16, params(1.0, 0.5)).expect("blend");
    assert!(out.iter().all(|v| (v - 0.5).abs() < 1e-6));

    // Unvoiced + protect 1: the source stitch is fully restored.
    let silent: Vec<SegmentOutput> = chunks
        .iter()
        .map(|c| {
            let seg_len = c.seg_end - c.seg_start;
            let nf = torori::vc::hubert_frame_count(seg_len);
            let mut features = vec![0.0f32; nf * FEATURE_DIM];
            for j in 0..nf {
                features[j * FEATURE_DIM] = j as f32;
            }
            SegmentOutput {
                features,
                feature_frames: nf,
                f0: vec![0.0; torori::vc::rmvpe_frame_count(seg_len)],
            }
        })
        .collect();
    let (out, f0, _) =
        assemble_and_blend(&silent, &chunks, total, &index, 16, params(1.0, 1.0)).expect("protect");
    assert!(f0.iter().all(|f| *f == 0.0));
    let dim0: Vec<f32> = (0..49).map(|g| out[g * FEATURE_DIM]).collect();
    assert_eq!(&dim0[0..4], &[0.0, 1.0, 2.0, 3.0]);
    assert_eq!(&dim0[24..28], &[20.0, 21.0, 22.0, 23.0]);
}

// ── Adversarial ───────────────────────────────────────────────

#[test]
fn adversarial_sola_refusals() {
    assert!(sola_join(&[], &[1.0], 1, 0).is_err());
    assert!(sola_join(&[1.0, 2.0], &[1.0, 2.0], 0, 0).is_err());
    assert!(sola_join(&[1.0, 2.0], &[1.0, 2.0], 2, 0).is_err());
    assert!(sola_join(&[1.0; 16], &[1.0; 16], 8, 8).is_err());
}

#[test]
fn adversarial_registration_refusals() {
    let (base, state) = fixture_state("adv-reg");
    let index_path = base.join("voice-index.f32");
    write_index(&index_path, 16, 0.25);
    let good = json!({
        "voice_ref": "vc.fixture.alto",
        "consent_basis": "own_voice",
        "attestation": "the operator's own voice",
        "index_file": index_path.display().to_string(),
    });

    // No consent basis at all.
    let mut args = good.clone();
    args.as_object_mut().unwrap().remove("consent_basis");
    let err = register_voice(&state, &args).unwrap_err();
    assert_eq!(err.code, "invalid_input");
    // An unknown consent basis.
    let mut args = good.clone();
    args["consent_basis"] = json!("scraped");
    let err = register_voice(&state, &args).unwrap_err();
    assert_eq!(err.code, "invalid_input");
    // An empty attestation.
    let mut args = good.clone();
    args["attestation"] = json!("   ");
    let err = register_voice(&state, &args).unwrap_err();
    assert_eq!(err.code, "invalid_input");
    // A missing index file.
    let mut args = good.clone();
    args["index_file"] = json!(base.join("nope.f32").display().to_string());
    let err = register_voice(&state, &args).unwrap_err();
    assert_eq!(err.code, "not_found");
    // An index file that does not hold whole frames.
    let bad_path = base.join("bad-index.f32");
    std::fs::write(&bad_path, vec![0u8; 100]).unwrap();
    let mut args = good.clone();
    args["index_file"] = json!(bad_path.display().to_string());
    let err = register_voice(&state, &args).unwrap_err();
    assert_eq!(err.code, "invalid_input");
    // Duplicate registration.
    register_voice(&state, &good).expect("first registration");
    let err = register_voice(&state, &good).unwrap_err();
    assert_eq!(err.code, "vc_voice_exists");
}

#[test]
fn adversarial_convert_refusals_and_pin_drift() {
    let (base, state) = fixture_state("adv-conv");
    let index_path = base.join("voice-index.f32");
    write_index(&index_path, 16, 0.25);
    register_voice(
        &state,
        &json!({
            "voice_ref": "vc.fixture.alto",
            "consent_basis": "synthetic",
            "attestation": "a synthetic voice constructed by the operator",
            "index_file": index_path.display().to_string(),
        }),
    )
    .expect("register");

    // Out-of-range parameters refuse before anything else.
    let err = torori::vc::convert(
        &state,
        &json!({"input_wav": "x.wav", "voice_ref": "vc.fixture.alto", "semitones": 99.0}),
    )
    .unwrap_err();
    assert_eq!(err.code, "invalid_input");
    // Unknown voice.
    let err = torori::vc::convert(
        &state,
        &json!({"input_wav": "x.wav", "voice_ref": "vc.fixture.nope"}),
    )
    .unwrap_err();
    assert_eq!(err.code, "not_found");
    // No driver configured (this test process sets no TORORI_VC_*
    // variables; the unconfigured refusal must fire).
    let err = torori::vc::convert(
        &state,
        &json!({"input_wav": "x.wav", "voice_ref": "vc.fixture.alto"}),
    )
    .unwrap_err();
    assert_eq!(err.code, "lane_unconfigured");
    // Pin drift: the registered artefact changes under the pin.
    write_index(&index_path, 16, 0.75);
    let err = torori::vc::convert(
        &state,
        &json!({"input_wav": "x.wav", "voice_ref": "vc.fixture.alto"}),
    )
    .unwrap_err();
    assert_eq!(err.code, "vc_pin_mismatch");
}

#[test]
fn adversarial_assembly_refusals() {
    let total = 16_000usize;
    let chunks = plan_chunks(total);
    let index = vec![0.5f32; 16 * FEATURE_DIM];
    // Wrong segment count.
    let err = assemble_and_blend(&[], &chunks, total, &index, 16, params(0.5, 0.5)).unwrap_err();
    assert_eq!(err.code, "driver_contract");
    // A segment whose feature buffer disagrees with its frame count.
    let mut segments: Vec<SegmentOutput> = chunks
        .iter()
        .map(|c| {
            let seg_len = c.seg_end - c.seg_start;
            SegmentOutput {
                features: vec![0.0; torori::vc::hubert_frame_count(seg_len) * FEATURE_DIM],
                feature_frames: torori::vc::hubert_frame_count(seg_len),
                f0: vec![220.0; torori::vc::rmvpe_frame_count(seg_len)],
            }
        })
        .collect();
    segments[3].feature_frames += 1;
    let err =
        assemble_and_blend(&segments, &chunks, total, &index, 16, params(0.5, 0.5)).unwrap_err();
    assert_eq!(err.code, "driver_contract");
    // A segment returning too few pitch frames for its core range.
    let mut segments: Vec<SegmentOutput> = chunks
        .iter()
        .map(|c| {
            let seg_len = c.seg_end - c.seg_start;
            SegmentOutput {
                features: vec![0.0; torori::vc::hubert_frame_count(seg_len) * FEATURE_DIM],
                feature_frames: torori::vc::hubert_frame_count(seg_len),
                f0: vec![220.0; torori::vc::rmvpe_frame_count(seg_len)],
            }
        })
        .collect();
    segments[5].f0.truncate(10);
    let err =
        assemble_and_blend(&segments, &chunks, total, &index, 16, params(0.5, 0.5)).unwrap_err();
    assert_eq!(err.code, "driver_contract");
}
