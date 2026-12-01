//! D3 gate: `voice-record/1` ingestion populates the
//! VoiceIdentity registry under the admission law — admitted
//! voices earn EarAdmitted, candidates stay Designed, forged
//! admissions and tampered hashes refuse, and the ingest is
//! deterministic (twin-run byte-identical).
//!
//! Half validation, half adversarial, per the house test rule.

use std::path::{Path, PathBuf};

use torori::conditioning::{LockState, VoiceRegistry};
use torori::state::Paths;
use torori::util::sha256_hex;
use torori::voice_record::ingest;

fn base(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("torori-voice-record-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[allow(clippy::too_many_arguments)]
/// A canonical record citing `packs/<file>` whose sha256 is
/// computed from the bytes actually written there.
fn record(
    packs: &Path,
    heroine: &str,
    file: &str,
    bytes: &[u8],
    admission: &str,
    admission_evidence: serde_json::Value,
    direction: &str,
    direction_evidence: serde_json::Value,
    reference_state: &str,
) -> String {
    write(&packs.join(file), bytes);
    let record = serde_json::json!({
        "format": "voice-record/1",
        "heroine": heroine,
        "identity_ref": format!("voice.{}", heroine.to_lowercase()),
        "spec": {
            "class": "AUTHORED",
            "sha256": "a".repeat(64),
            "source": format!("fixture/VOICE-SPECS.md#{heroine}"),
        },
        "direction": {"state": direction, "evidence": direction_evidence},
        "reference": {
            "class": "MEASURED",
            "state": reference_state,
            "file": file,
            "sha256": sha256_hex(bytes),
            "engine": "Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign",
            "engine_snapshot": null,
            "seed": null,
        },
        "second_engine": null,
        "admission": {"state": admission, "evidence": admission_evidence},
        "provenance": {
            "census": "fixture census",
            "lane": "voice_record_gate",
            "source_records": ["fixture/MANIFEST.md"],
        },
    });
    serde_json::to_string(&record).unwrap()
}

fn decision_evidence() -> serde_json::Value {
    serde_json::json!({"kind": "decision-id", "id": "D-0000-fixture", "date": "2026-01-01"})
}

fn fixture(tag: &str) -> (PathBuf, PathBuf) {
    let root = base(tag);
    let records = root.join("records");
    let packs = root.join("packs");
    std::fs::create_dir_all(&records).unwrap();
    let admitted = record(
        &packs,
        "Admitted",
        "packs/admitted/ref.wav",
        b"admitted reference bytes",
        "EarAdmitted",
        decision_evidence(),
        "admitted",
        decision_evidence(),
        "admitted",
    );
    write(&records.join("admitted.json"), admitted.as_bytes());
    let candidate = record(
        &packs,
        "Candidate",
        "packs/candidate/ref.wav",
        b"candidate reference bytes",
        "Designed",
        serde_json::Value::Null,
        "candidate",
        serde_json::Value::Null,
        "candidate",
    );
    write(&records.join("candidate.json"), candidate.as_bytes());
    (records, packs)
}

#[test]
fn ingest_populates_registry_under_the_admission_law() {
    let (records, packs) = fixture("populate");
    let outcome = ingest(&records, Some(&packs)).unwrap();
    assert_eq!(outcome.records.len(), 2);

    // The emitted registry loads through the crate's own
    // loader and carries the earned states.
    let root = records.parent().unwrap().to_path_buf();
    let data = root.join("data");
    write(
        &data.join("voices/identities.ron"),
        outcome.registry.to_ron().unwrap().as_bytes(),
    );
    let paths = Paths {
        data_dir: data,
        state_dir: root.join("state"),
    };
    let registry = VoiceRegistry::load(&paths).unwrap();
    assert_eq!(
        registry.get("voice.admitted").unwrap().lock_state,
        LockState::EarAdmitted
    );
    assert_eq!(
        registry.get("voice.candidate").unwrap().lock_state,
        LockState::Designed
    );
    // The seam snapshot speaks torogao-author's dialect.
    assert!(
        outcome
            .snapshot_ron
            .contains("identity: \"voice.admitted\",\n            lock_state: EarAdmitted,")
    );
    assert!(
        outcome
            .snapshot_ron
            .contains("identity: \"voice.candidate\",\n            lock_state: Designed,")
    );
    // The index is canonical and names both records.
    let index: serde_json::Value = serde_json::from_str(&outcome.index_json).unwrap();
    assert_eq!(index["format"], "voice-records-index/1");
    assert_eq!(index["records"].as_array().unwrap().len(), 2);
}

#[test]
fn twin_run_is_byte_identical() {
    let (records, packs) = fixture("twin");
    let first = ingest(&records, Some(&packs)).unwrap();
    let second = ingest(&records, Some(&packs)).unwrap();
    assert_eq!(
        first.registry.to_ron().unwrap(),
        second.registry.to_ron().unwrap()
    );
    assert_eq!(first.snapshot_ron, second.snapshot_ron);
    assert_eq!(first.index_json, second.index_json);
}

#[test]
fn forged_admission_refuses() {
    let root = base("forged");
    let records = root.join("records");
    let packs = root.join("packs");
    std::fs::create_dir_all(&records).unwrap();
    // A candidate pack wearing an EarAdmitted claim with no
    // evidence: the registry must not launder it.
    let forged = record(
        &packs,
        "Forged",
        "packs/forged/ref.wav",
        b"forged reference bytes",
        "EarAdmitted",
        serde_json::Value::Null,
        "admitted",
        decision_evidence(),
        "admitted",
    );
    write(&records.join("forged.json"), forged.as_bytes());
    let err = ingest(&records, Some(&packs)).unwrap_err();
    assert_eq!(err.code, "voice_record_invalid");
}

#[test]
fn tampered_reference_hash_refuses() {
    let root = base("tampered");
    let records = root.join("records");
    let packs = root.join("packs");
    std::fs::create_dir_all(&records).unwrap();
    let honest = record(
        &packs,
        "Honest",
        "packs/honest/ref.wav",
        b"honest reference bytes",
        "Designed",
        serde_json::Value::Null,
        "candidate",
        serde_json::Value::Null,
        "candidate",
    );
    write(&records.join("honest.json"), honest.as_bytes());
    // Tamper after the record was written: the file no longer
    // hashes to the record's citation.
    write(&packs.join("packs/honest/ref.wav"), b"swapped bytes");
    let err = ingest(&records, Some(&packs)).unwrap_err();
    assert_eq!(err.code, "voice_record_verify");
}
