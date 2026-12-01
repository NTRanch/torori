//! `voice-record/1` — the spec of record for one heroine's
//! voice (asset-builder plan §4.3, ruling D3).
//!
//! One canonical-JSON record per heroine joins what used to be
//! scattered across pack MANIFEST status lines, a stale verdict
//! queue, and prose: spec (freeze-hashed) → direction (admitted
//! or candidate, with evidence) → reference (file + sha256 +
//! engine, MEASURED) → admission state in this crate's existing
//! `Designed < Anchored < EarAdmitted` vocabulary.
//!
//! Admission law, enforced at ingest:
//! - The Owner's ear is the only admission instrument. A record
//!   may claim `EarAdmitted` only with admission evidence the
//!   lane cannot mint: a decision id, or a citation of an
//!   Owner-ear record. A claim without evidence refuses.
//! - A reference is `admitted` exactly when the identity is
//!   `EarAdmitted`; an admitted direction with a candidate
//!   reference is `Anchored`; anything else with a reference is
//!   `Designed`. Inconsistent combinations refuse rather than
//!   silently re-classing a voice — the registry must not
//!   launder ear verdicts.
//! - A record file must be canonical JSON (sorted keys, compact
//!   separators): its freeze hash is the sha256 of those exact
//!   bytes, and a non-canonical file refuses.
//! - When a packs root is supplied, every cited audio file and
//!   embedding is re-hashed and must match the record; a
//!   mismatch or a missing file refuses (fail-closed).

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::conditioning::{Construction, LockState, VoiceIdentity, VoiceRegistry};
use crate::error::{TororiError, TororiResult};
use crate::util::sha256_hex;

pub const VOICE_RECORD_FORMAT: &str = "voice-record/1";
pub const VOICE_RECORDS_INDEX_FORMAT: &str = "voice-records-index/1";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecBlock {
    pub class: String,
    pub sha256: String,
    pub source: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub kind: String,
    pub id: Option<String>,
    pub citation: Option<String>,
    pub quote: Option<String>,
    pub date: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectionBlock {
    pub state: String,
    pub evidence: Option<Evidence>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceBlock {
    pub class: String,
    pub state: String,
    pub file: String,
    pub sha256: String,
    pub engine: String,
    pub engine_snapshot: Option<String>,
    pub seed: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecondEngineBlock {
    pub engine: String,
    pub file: String,
    pub sha256: String,
    pub embedding_file: String,
    pub embedding_sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdmissionBlock {
    pub state: String,
    pub evidence: Option<Evidence>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvenanceBlock {
    pub census: String,
    pub lane: String,
    pub source_records: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceRecord {
    pub format: String,
    pub heroine: String,
    pub identity_ref: String,
    pub spec: SpecBlock,
    pub direction: DirectionBlock,
    pub reference: Option<ReferenceBlock>,
    pub second_engine: Option<SecondEngineBlock>,
    pub admission: AdmissionBlock,
    pub provenance: ProvenanceBlock,
}

fn refuse(message: impl Into<String>) -> TororiError {
    TororiError::new("voice_record_invalid", message)
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn check_hash(field: &str, value: &str, who: &str) -> TororiResult<()> {
    if is_sha256(value) {
        Ok(())
    } else {
        Err(refuse(format!(
            "{who}: {field} is not a lowercase sha256 hex string"
        )))
    }
}

/// Evidence is valid only in the two forms the lane cannot
/// mint: a decision id, or a citation of an Owner-ear record.
fn check_evidence(evidence: &Evidence, who: &str, what: &str) -> TororiResult<()> {
    match evidence.kind.as_str() {
        "decision-id" => {
            if evidence.id.as_deref().is_some_and(|id| !id.is_empty()) {
                Ok(())
            } else {
                Err(refuse(format!(
                    "{who}: {what} cites a decision-id with no id"
                )))
            }
        }
        "owner-ear-record" => {
            if evidence.citation.as_deref().is_some_and(|c| !c.is_empty()) {
                Ok(())
            } else {
                Err(refuse(format!(
                    "{who}: {what} cites an owner-ear-record with no citation"
                )))
            }
        }
        other => Err(refuse(format!(
            "{who}: {what} evidence kind '{other}' is not a recognised admission evidence form"
        ))),
    }
}

/// The state law. Returns the registry lock state the record
/// earns, or refuses an inconsistent / unevidenced claim.
pub fn lock_state_of(record: &VoiceRecord) -> TororiResult<LockState> {
    let who = &record.identity_ref;
    if record.format != VOICE_RECORD_FORMAT {
        return Err(refuse(format!(
            "{who}: format '{}' is not {VOICE_RECORD_FORMAT}",
            record.format
        )));
    }
    if who.is_empty() || who.chars().any(char::is_whitespace) {
        return Err(refuse("identity_ref must be non-empty and whitespace-free"));
    }
    check_hash("spec.sha256", &record.spec.sha256, who)?;
    if let Some(reference) = &record.reference {
        check_hash("reference.sha256", &reference.sha256, who)?;
    }
    if let Some(second) = &record.second_engine {
        check_hash("second_engine.sha256", &second.sha256, who)?;
        check_hash(
            "second_engine.embedding_sha256",
            &second.embedding_sha256,
            who,
        )?;
    }
    let direction_admitted = match record.direction.state.as_str() {
        "admitted" => {
            let evidence = record.direction.evidence.as_ref().ok_or_else(|| {
                refuse(format!(
                    "{who}: direction claims admitted with no evidence — admission is the Owner's ear, evidenced or refused"
                ))
            })?;
            check_evidence(evidence, who, "direction")?;
            true
        }
        "candidate" => false,
        other => {
            return Err(refuse(format!(
                "{who}: direction.state '{other}' is not admitted|candidate"
            )));
        }
    };
    if let Some(reference) = &record.reference {
        match reference.state.as_str() {
            "admitted" | "candidate" => {}
            other => {
                return Err(refuse(format!(
                    "{who}: reference.state '{other}' is not admitted|candidate"
                )));
            }
        }
    }
    let reference_admitted = record
        .reference
        .as_ref()
        .is_some_and(|r| r.state == "admitted");
    match record.admission.state.as_str() {
        "EarAdmitted" => {
            let evidence = record.admission.evidence.as_ref().ok_or_else(|| {
                refuse(format!(
                    "{who}: EarAdmitted claimed with no admission evidence — the lane cannot mint an ear verdict"
                ))
            })?;
            check_evidence(evidence, who, "admission")?;
            if !direction_admitted {
                return Err(refuse(format!(
                    "{who}: EarAdmitted with an unadmitted direction is inconsistent"
                )));
            }
            if !reference_admitted {
                return Err(refuse(format!(
                    "{who}: EarAdmitted requires an admitted reference"
                )));
            }
            Ok(LockState::EarAdmitted)
        }
        "Anchored" => {
            if record.reference.is_none() {
                return Err(refuse(format!(
                    "{who}: Anchored without a locked reference performance"
                )));
            }
            if reference_admitted {
                return Err(refuse(format!(
                    "{who}: an admitted reference is EarAdmitted, not Anchored"
                )));
            }
            if !direction_admitted {
                return Err(refuse(format!(
                    "{who}: Anchored requires an admitted direction (an unadmitted pack is Designed)"
                )));
            }
            Ok(LockState::Anchored)
        }
        "Designed" => {
            if record.admission.evidence.is_some() {
                return Err(refuse(format!(
                    "{who}: Designed with admission evidence is inconsistent"
                )));
            }
            if reference_admitted {
                return Err(refuse(format!(
                    "{who}: an admitted reference cannot sit at Designed"
                )));
            }
            if direction_admitted && record.reference.is_some() {
                return Err(refuse(format!(
                    "{who}: admitted direction + reference present is Anchored, not Designed"
                )));
            }
            Ok(LockState::Designed)
        }
        other => Err(refuse(format!(
            "{who}: admission.state '{other}' is not Designed|Anchored|EarAdmitted"
        ))),
    }
}

/// Parse one record file, enforcing canonical-JSON bytes.
/// Returns the record and its freeze hash (sha256 of the
/// canonical bytes).
pub fn parse_record(bytes: &[u8], name: &str) -> TororiResult<(VoiceRecord, String)> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| refuse(format!("{name}: record is not UTF-8")))?;
    let trimmed = text.strip_suffix('\n').unwrap_or(text);
    let value: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| refuse(format!("{name}: record does not parse: {e}")))?;
    let canonical = serde_json::to_string(&value)
        .map_err(|e| refuse(format!("{name}: record does not canonicalise: {e}")))?;
    if canonical != trimmed {
        return Err(refuse(format!(
            "{name}: record is not canonical JSON (sorted keys, compact separators) — its freeze hash would not be its identity"
        )));
    }
    let record: VoiceRecord = serde_json::from_value(value)
        .map_err(|e| refuse(format!("{name}: record shape refused: {e}")))?;
    Ok((record, sha256_hex(canonical.as_bytes())))
}

fn verify_file(packs_root: &Path, rel: &str, expected: &str, who: &str) -> TororiResult<()> {
    let path = packs_root.join(rel);
    let bytes = std::fs::read(&path).map_err(|e| {
        refuse(format!(
            "{who}: cited file {rel} unreadable under the packs root: {e}"
        ))
    })?;
    let actual = sha256_hex(&bytes);
    if actual != expected {
        return Err(TororiError::new(
            "voice_record_verify",
            format!(
                "{who}: sha256 mismatch for {rel}: record cites {expected}, file hashes {actual}"
            ),
        ));
    }
    Ok(())
}

/// Re-hash every audio artefact a record cites, under
/// `packs_root`. Fail-closed: a missing file refuses.
pub fn verify_against_packs(record: &VoiceRecord, packs_root: &Path) -> TororiResult<()> {
    let who = &record.identity_ref;
    if let Some(reference) = &record.reference {
        verify_file(packs_root, &reference.file, &reference.sha256, who)?;
    }
    if let Some(second) = &record.second_engine {
        verify_file(packs_root, &second.file, &second.sha256, who)?;
        verify_file(
            packs_root,
            &second.embedding_file,
            &second.embedding_sha256,
            who,
        )?;
    }
    Ok(())
}

/// The registry identity a record earns.
pub fn identity_of(record: &VoiceRecord, record_rel: &str) -> TororiResult<VoiceIdentity> {
    let lock_state = lock_state_of(record)?;
    // The generation manifest sits beside the reference WAV in
    // every pack of record (audio/qwen/manifest.json; the pack
    // manifest for Wrenna's lock-root reference).
    let seed_manifest_ref =
        record
            .reference
            .as_ref()
            .map_or_else(String::new, |r| match r.file.rsplit_once('/') {
                Some((dir, _)) => format!("{dir}/manifest.json"),
                None => "manifest.json".to_string(),
            });
    Ok(VoiceIdentity {
        identity_ref: record.identity_ref.clone(),
        construction: Construction::VoiceDesign {
            record_ref: record_rel.to_string(),
            seed_manifest_ref,
        },
        locked_reference: match lock_state {
            LockState::Designed => None,
            _ => record
                .reference
                .as_ref()
                .map(|r| format!("{}#sha256={}", r.file, r.sha256)),
        },
        accent_profile_ref: None,
        lock_state,
    })
}

/// The torogao-author seam dialect (voice plan §3): a
/// `VoiceRegistrySnapshot` RON document over the ingested
/// identities, sorted by identity ref.
pub fn snapshot_ron(identities: &[VoiceIdentity]) -> String {
    let mut sorted: Vec<&VoiceIdentity> = identities.iter().collect();
    sorted.sort_by(|a, b| a.identity_ref.cmp(&b.identity_ref));
    let mut out = String::from("VoiceRegistrySnapshot(\n    identities: [\n");
    for id in sorted {
        out.push_str(&format!(
            "        VoiceIdentityState(\n            identity: \"{}\",\n            lock_state: {},\n        ),\n",
            id.identity_ref,
            match id.lock_state {
                LockState::Designed => "Designed",
                LockState::Anchored => "Anchored",
                LockState::EarAdmitted => "EarAdmitted",
            }
        ));
    }
    out.push_str("    ],\n)\n");
    out
}

/// One ingested record's index row.
#[derive(Debug)]
pub struct IngestedRecord {
    pub identity_ref: String,
    pub record_file: String,
    pub freeze_sha256: String,
    pub reference_sha256: Option<String>,
    pub lock_state: LockState,
}

#[derive(Debug)]
pub struct IngestOutcome {
    pub registry: VoiceRegistry,
    pub records: Vec<IngestedRecord>,
    pub snapshot_ron: String,
    pub index_json: String,
}

/// Ingest a directory of `voice-record/1` files. When
/// `packs_root` is given, every cited artefact is re-hashed
/// first. Refuses the whole ingest on the first bad record:
/// a half-ingested registry is worse than none.
pub fn ingest(records_dir: &Path, packs_root: Option<&Path>) -> TororiResult<IngestOutcome> {
    let mut entries: Vec<PathBuf> = Vec::new();
    let read = std::fs::read_dir(records_dir).map_err(|e| {
        TororiError::new("io", format!("cannot read {}: {e}", records_dir.display()))
    })?;
    for entry in read {
        let path = entry
            .map_err(|e| TororiError::new("io", format!("records dir entry: {e}")))?
            .path();
        if path.extension().is_some_and(|x| x == "json") {
            entries.push(path);
        }
    }
    entries.sort();
    if entries.is_empty() {
        return Err(refuse(format!(
            "no voice-record/1 files under {}",
            records_dir.display()
        )));
    }
    let mut identities: Vec<VoiceIdentity> = Vec::new();
    let mut records: Vec<IngestedRecord> = Vec::new();
    for path in &entries {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bytes = std::fs::read(path)
            .map_err(|e| TororiError::new("io", format!("cannot read {}: {e}", path.display())))?;
        let (record, freeze) = parse_record(&bytes, &name)?;
        let lock_state = lock_state_of(&record)?;
        if let Some(root) = packs_root {
            verify_against_packs(&record, root)?;
        }
        if identities
            .iter()
            .any(|i: &VoiceIdentity| i.identity_ref == record.identity_ref)
        {
            return Err(refuse(format!(
                "duplicate identity_ref {} across records",
                record.identity_ref
            )));
        }
        let record_rel = format!("data/voices/records/{name}");
        identities.push(identity_of(&record, &record_rel)?);
        records.push(IngestedRecord {
            identity_ref: record.identity_ref.clone(),
            record_file: name,
            freeze_sha256: freeze,
            reference_sha256: record.reference.as_ref().map(|r| r.sha256.clone()),
            lock_state,
        });
    }
    identities.sort_by(|a, b| a.identity_ref.cmp(&b.identity_ref));
    records.sort_by(|a, b| a.identity_ref.cmp(&b.identity_ref));
    let registry = VoiceRegistry { identities };
    registry.validate()?;
    let snapshot = snapshot_ron(&registry.identities);
    let index = serde_json::json!({
        "format": VOICE_RECORDS_INDEX_FORMAT,
        "records": records.iter().map(|r| serde_json::json!({
            "freeze_sha256": r.freeze_sha256,
            "identity_ref": r.identity_ref,
            "lock_state": r.lock_state.as_str(),
            "record_file": r.record_file,
            "reference_sha256": r.reference_sha256,
        })).collect::<Vec<_>>(),
    });
    let index_json = serde_json::to_string(&index)
        .map_err(|e| TororiError::new("io", format!("index serialize: {e}")))?;
    Ok(IngestOutcome {
        registry,
        records,
        snapshot_ron: snapshot,
        index_json,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record_json(admission: &str, evidence: &str, direction: &str, reference: &str) -> String {
        format!(
            r#"{{"admission":{{"evidence":{evidence},"state":"{admission}"}},"direction":{{"evidence":{evidence},"state":"{direction}"}},"format":"voice-record/1","heroine":"Fixture","identity_ref":"voice.fixture","provenance":{{"census":"test","lane":"test","source_records":["fixture/MANIFEST.md"]}},"reference":{reference},"second_engine":null,"spec":{{"class":"AUTHORED","sha256":"{}","source":"fixture/VOICE-SPECS.md#Fixture"}}}}"#,
            "a".repeat(64)
        )
    }

    fn reference(state: &str) -> String {
        format!(
            r#"{{"class":"MEASURED","engine":"Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign","engine_snapshot":null,"file":"fixture/ref.wav","seed":null,"sha256":"{}","state":"{state}"}}"#,
            "b".repeat(64)
        )
    }

    #[test]
    fn admitted_record_parses_and_earns_ear_admitted() {
        let text = record_json(
            "EarAdmitted",
            r#"{"date":"2026-01-01","id":"D-0000-fixture","kind":"decision-id"}"#,
            "admitted",
            &reference("admitted"),
        );
        let (record, _) = parse_record(text.as_bytes(), "fixture.json").unwrap();
        assert_eq!(lock_state_of(&record).unwrap(), LockState::EarAdmitted);
    }

    #[test]
    fn ear_admitted_without_evidence_refuses() {
        let text = record_json("EarAdmitted", "null", "admitted", &reference("admitted"));
        let (record, _) = parse_record(text.as_bytes(), "fixture.json").unwrap();
        assert!(
            lock_state_of(&record).is_err(),
            "unevidenced admission must refuse"
        );
    }

    #[test]
    fn candidate_cannot_wear_admitted_reference() {
        let text = record_json("Designed", "null", "candidate", &reference("admitted"));
        let (record, _) = parse_record(text.as_bytes(), "fixture.json").unwrap();
        assert!(lock_state_of(&record).is_err());
    }

    #[test]
    fn noncanonical_bytes_refuse() {
        let text = record_json("Designed", "null", "candidate", &reference("candidate"));
        let pretty = serde_json::to_string_pretty(
            &serde_json::from_str::<serde_json::Value>(&text).unwrap(),
        )
        .unwrap();
        assert!(parse_record(pretty.as_bytes(), "fixture.json").is_err());
    }
}
