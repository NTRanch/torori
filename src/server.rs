//! The rmcp server: tool surface and handler dispatch.
//!
//! The surface is built stage by stage (brief §7); every tool
//! ships in its first stage with full schema + behaviour
//! annotations (tiger-style-mcp Rule 5: annotations from birth,
//! declared access matching detected access). Domain failures
//! return as `isError` results carrying the typed refusal payload
//! (`{"error":{"code","message"}}`); protocol faults (unknown
//! tool) are `-32602`. Dispatch runs on blocking threads behind a
//! per-tool timeout — a timeout is an `isError` result with code
//! `timeout`, never a protocol error and never a hang.
//!
//! Modern-only posture lives in two places: the era guard
//! refuses `initialize` before the SDK sees it, and
//! [`ServerHandler::supported_protocol_versions`] pins this
//! handler to 2026-07-28, so `server/discover` advertises
//! exactly one version and the SDK validates every request's
//! `_meta` against it.
//!
//! The served surface is scoped by the launch tool profile
//! (D-934, [`crate::profile`]): `tool_specs()` is the complete
//! registry, and each process serves the profile's retained
//! subset of it — the launched profile's catalog is what
//! `tools/list` lists and what `tools/call` can resolve.

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use mcp_derive::ToolDefinitions;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ExtensionCapabilities,
    Implementation, InitializeResult, ListPromptsResult, ListResourceTemplatesResult,
    ListResourcesResult, ListToolsResult, PaginatedRequestParams, ProtocolVersion,
    ReadResourceRequestParams, ReadResourceResult, ResourceContents, ServerCapabilities, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Value, json};

use crate::TororiState;
use crate::app;
use crate::error::TororiError;
use crate::profile::ToolProfile;

/// One tool's static contract.
pub struct ToolSpec {
    pub name: &'static str,
    /// Trigger-scoped loading group (brief §3 groupings).
    pub group: &'static str,
    pub description: &'static str,
    pub schema: Value,
    pub read_only: bool,
    pub destructive: bool,
    pub idempotent: bool,
    /// Documented per-tool execution timeout, seconds.
    pub timeout_secs: u64,
}

/// Access hints: (readOnlyHint, destructiveHint, idempotentHint).
pub const READ: (bool, bool, bool) = (true, false, true);
pub const WRITE: (bool, bool, bool) = (false, false, false);
pub const WRITE_IDEMPOTENT: (bool, bool, bool) = (false, false, true);

fn spec(
    name: &'static str,
    group: &'static str,
    description: &'static str,
    schema: Value,
    (read_only, destructive, idempotent): (bool, bool, bool),
    timeout_secs: u64,
) -> ToolSpec {
    ToolSpec {
        name,
        group,
        description,
        schema,
        read_only,
        destructive,
        idempotent,
        timeout_secs,
    }
}

/// Server instructions (capability doc §1, wired 2026-12-11;
/// tool count and capability list updated 2026-12-26 for the
/// enhance lane): 1,870 chars total, first line 213 chars. The
/// doc is the drafting record; this string is the entered text,
/// verbatim.

pub const INSTRUCTIONS: &str = "Start with torori_status, then search before you act: torori_catalogue_search / torori_library_search / torori_voice_list first — never fetch, ingest, generate, or render for something the catalogue already holds.\nTorori is the NTRanch sound MCP (full profile, 25 tools): the sound catalogue, the OpenNSFW library lane, cue bundles and TriggerPair validation, the VoiceIdentity registry, deterministic DSP SFX, Route C composition assembly, and the torori-enhance speech-enhancement pass (torori_enhance), and the VC voice-changer lane (torori_vc_convert: streaming conversion over pinned converted artefacts; target voices register only with a recorded consent basis, torori_vc_register_voice). It returns file refs and QC metrics only — nothing is ever played (the silence rule); the Owner's ear is the only admission gate.\nFetch only CLEARED library rows with torori_library_fetch (one file, attribution appended in the same call). UNDETERMINED is never rounded up to CLEARED, and NOT CLEARED always refuses — do not route around a licence refusal.\nValidate before you ingest: torori_bundle_validate before torori_bundle_ingest, torori_pair_validate before shipping a pair. Unvalidated bundles are invisible to generation tools.\nLeave GENERATED only with an ear_verdict {verdict, admitted_by}; generated voice takes stay UNGRADED until the Owner's ear admits them. Provenance class is never overwritten.\nIf the task is not about sounds, voices, cues, or this catalogue, do not call torori at all.\nRead every refusal by its code in the {\"error\":{\"code\",\"message\"}} payload and stop: a refusal is the gate working, not an error to retry around. A timeout arrives the same way with code \"timeout\".\nUse slugs, (pack, file) pairs, bundle ids, and asset_ids exactly as search/list tools return them. If one does not resolve, search again; never invent or approximate an id.";

/// The paginated envelope every list/search handler returns
/// (`crate::util::Page::apply`): pinned from that one site.
fn page_output_schema() -> Value {
    json!({"type": "object", "properties": {
        "items": {"type": "array", "items": {"type": "object"}},
        "total": {"type": "integer"}, "offset": {"type": "integer"},
        "limit": {"type": "integer"}, "returned": {"type": "integer"},
        "truncated": {"type": "boolean"}
    }, "required": ["items", "total", "offset", "limit", "returned", "truncated"]})
}

/// The catalogue-entry shape (`Catalogue::entry_json`), returned
/// by torori_catalogue_get and torori_catalogue_transition.
fn entry_output_schema() -> Value {
    json!({"type": "object", "properties": {
        "slug": {"type": "string"}, "title": {"type": "string"},
        "kind": {"type": "string"}, "brief": {"type": "string"},
        "description": {"type": "string"},
        "assets": {}, "coupling": {}, "source": {},
        "status": {"type": "string"}, "status_note": {},
        "pair": {}, "form": {}, "origin_status": {},
        "generated": {}, "ear_admission": {}
    }, "required": ["slug", "title", "kind", "status"]})
}

/// Per-tool `outputSchema`, pinned from each handler's actual
/// return value (capability doc §5, wired 2026-12-11). Every
/// handler returns an object, so every schema is an object
/// schema; fields typed only where the return site fixes them.
fn output_schema(name: &str) -> Value {
    match name {
        "torori_status" => json!({"type": "object", "properties": {
            "name": {"type": "string"}, "version": {"type": "string"},
            "protocol": {"type": "string"}, "tool_profile": {"type": "string"},
            "counts": {"type": "object"}, "lanes": {"type": "object"},
            "silence_rule": {"type": "string"}
        }, "required": ["name", "version", "protocol", "tool_profile", "counts", "lanes", "silence_rule"]}),
        "torori_catalogue_search"
        | "torori_library_search"
        | "torori_library_manifest"
        | "torori_bundle_list"
        | "torori_pair_list"
        | "torori_voice_list" => page_output_schema(),
        "torori_catalogue_get" | "torori_catalogue_transition" => entry_output_schema(),
        "torori_catalogue_stats" => json!({"type": "object", "properties": {
            "total": {"type": "integer"}, "by_kind": {"type": "object"},
            "by_status": {"type": "object"}, "with_pair": {"type": "integer"},
            "with_form": {"type": "integer"}
        }, "required": ["total", "by_kind", "by_status", "with_pair", "with_form"]}),
        "torori_library_fetch" => json!({"type": "object", "properties": {
            "project_file": {"type": "string"}, "sha256": {"type": "string"},
            "attribution": {"type": "object"}
        }, "required": ["project_file", "sha256", "attribution"]}),
        "torori_library_ingest" => json!({"type": "object", "properties": {
            "pack": {"type": "string"}, "added": {"type": "integer"},
            "states": {"type": "object"}, "total_rows": {"type": "integer"}
        }, "required": ["pack", "added", "states", "total_rows"]}),
        "torori_bundle_validate" => json!({"type": "object", "properties": {
            "bundle_id": {"type": "string"}, "valid": {"type": "boolean"},
            "content_hash": {"type": "string"}, "cues": {"type": "integer"},
            "pairs": {"type": "integer"}, "assets": {"type": "integer"}
        }, "required": ["bundle_id", "valid", "content_hash", "cues", "pairs", "assets"]}),
        "torori_bundle_ingest" => json!({"type": "object", "properties": {
            "bundle_id": {"type": "string"}, "content_hash": {"type": "string"},
            "idempotent": {"type": "boolean"}, "cues": {"type": "integer"},
            "pairs": {"type": "integer"}, "stored_dir": {"type": "string"}
        }, "required": ["bundle_id", "content_hash", "idempotent", "cues", "pairs", "stored_dir"]}),
        // Actual return (pairs::violations_json): armed_grade is a
        // boolean (violations.is_empty()), not the string the
        // capability doc's §5 sketch guessed — pinned as boolean.
        "torori_pair_validate" => json!({"type": "object", "properties": {
            "armed_grade": {"type": "boolean"},
            "violations": {"type": "array", "items": {"type": "object"}}
        }, "required": ["armed_grade", "violations"]}),
        "torori_voice_generate" => json!({"type": "object", "properties": {
            "identity_ref": {"type": "string"}, "lock_state": {"type": "string"},
            "slot_class": {"type": "string"}, "model": {}, "weights_sha256": {},
            "driver_sample_rate": {},
            "assets": {"type": "array", "items": {"type": "object"}},
            "grading": {"type": "string"}
        }, "required": ["identity_ref", "slot_class", "assets", "grading"]}),
        "torori_voice_qc" => json!({"type": "object", "properties": {
            "asset_id": {"type": "string"}, "manifest_complete": {"type": "boolean"},
            "manifest_problems": {"type": "array"}, "grading": {"type": "string"},
            "qc": {"type": "object"}, "golden_delta": {}
        }, "required": ["asset_id", "manifest_complete", "manifest_problems", "qc"]}),
        "torori_sfx_render" => json!({"type": "object", "properties": {
            "asset_id": {"type": "string"}, "file": {"type": "string"},
            "sha256": {"type": "string"}, "determinism_class": {"type": "string"},
            "qc": {"type": "object"}
        }, "required": ["asset_id", "file", "sha256", "determinism_class", "qc"]}),
        "torori_comp_assemble" => json!({"type": "object", "properties": {
            "asset_id": {"type": "string"}, "file": {"type": "string"},
            "sha256": {"type": "string"}, "shipped_form": {},
            "gate": {"type": "object"}, "qc": {"type": "object"},
            "note": {"type": "string"}
        }, "required": ["asset_id", "file", "sha256", "gate", "qc"]}),
        "torori_lipsync_timeline" => json!({"type": "object", "properties": {
            "format": {"type": "string"}, "timing_source": {"type": "string"},
            "events": {"type": "array", "items": {"type": "object"}},
            "word_totals": {"type": "array", "items": {"type": "number"}}
        }, "required": ["format", "timing_source", "events", "word_totals"]}),
        "torori_enhance" => json!({"type": "object", "properties": {
            "input": {"type": "string"}, "output": {"type": "string"},
            "weights": {"type": "string"}, "weights_sha256": {"type": "string"},
            "input_sha256": {"type": "string"}, "output_sha256": {"type": "string"},
            "samples": {"type": "integer"}, "sample_rate": {"type": "integer"}
        }, "required": ["input", "output", "weights", "weights_sha256", "input_sha256", "output_sha256", "samples", "sample_rate"]}),
        "torori_vc_status" => json!({"type": "object", "properties": {
            "driver_configured": {"type": "boolean"}, "driver": {},
            "models_dir": {}, "artefacts": {"type": "array", "items": {"type": "object"}},
            "voices_registered": {"type": "integer"}, "sample_rate": {"type": "integer"},
            "chunk_samples": {"type": "integer"}, "context_samples": {"type": "integer"},
            "feature_dim": {"type": "integer"}, "retrieval_k": {"type": "integer"}
        }, "required": ["driver_configured", "artefacts", "voices_registered"]}),
        "torori_vc_register_voice" => json!({"type": "object", "properties": {
            "voice_ref": {"type": "string"}, "consent_basis": {"type": "string"},
            "attestation": {"type": "string"}, "index_file": {"type": "string"},
            "index_sha256": {"type": "string"}, "index_frames": {"type": "integer"}
        }, "required": ["voice_ref", "consent_basis", "index_sha256", "index_frames"]}),
        "torori_vc_list_voices" => page_output_schema(),
        "torori_vc_convert" => json!({"type": "object", "properties": {
            "asset_id": {"type": "string"}, "dir": {"type": "string"},
            "features_file": {"type": "string"}, "features_sha256": {"type": "string"},
            "f0_file": {"type": "string"}, "feature_frames": {"type": "integer"},
            "f0_frames": {"type": "integer"}, "voiced_fraction": {"type": "number"},
            "f0_median_hz": {"type": "number"}, "semitones": {"type": "number"},
            "index_ratio": {"type": "number"}, "protect": {"type": "number"}
        }, "required": ["asset_id", "features_sha256", "feature_frames", "f0_frames"]}),
        _ => json!({"type": "object"}),
    }
}

/// The full surface, in brief §3 order. A tool appears here only
/// when its stage has landed — the surface never advertises a
/// stub.
pub fn tool_specs() -> Vec<ToolSpec> {
    ToolContract::definitions()
}

fn page_props() -> Value {
    json!({
        "offset": {"type": "integer", "minimum": 0},
        "limit": {"type": "integer", "minimum": 1, "maximum": 200}
    })
}

#[derive(ToolDefinitions)]
#[tool(spec)]
#[allow(dead_code)]
enum ToolContract {
    // ── Server group ──────────────────────────────────────
    #[doc = "Server version, server-computed catalogue/library/bundle/voice counts, lane states, silence-rule posture."]
    #[tool(name = "torori_status", group = "server", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {}}))]
    Status,
    // ── Catalogue group ───────────────────────────────────
    #[doc = "Search catalogue entries by text, kind, and status. Bounded, paginated; total is server-computed."]
    #[tool(name = "torori_catalogue_search", group = "catalogue", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "query": {"type": "string"},
                "kind": {"type": "string", "enum": ["KINK", "ACT", "REACTION"]},
                "status": {"type": "string", "enum": ["HAVE-LIBRARY", "MEASURED-ONLY", "PLANNED", "GAP", "GENERATED"]},
                "offset": page_props()["offset"], "limit": page_props()["limit"]
            }}))]
    CatalogueSearch,
    #[doc = "One catalogue entry by slug, in full."]
    #[tool(name = "torori_catalogue_get", group = "catalogue", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "slug": {"type": "string"}
            }, "required": ["slug"]}))]
    CatalogueGet,
    #[doc = "Server-computed catalogue counts: total, by kind, by status, pair/form coverage."]
    #[tool(name = "torori_catalogue_stats", group = "catalogue", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {}}))]
    CatalogueStats,
    #[doc = "Governed status transition. GENERATED requires asset_refs + §5.2 manifest_refs; leaving GENERATED requires an ear_verdict {verdict, admitted_by} — the Owner's gate event. Provenance class is never overwritten."]
    #[tool(name = "torori_catalogue_transition", group = "catalogue", timeout = 10, annotations = WRITE,
        schema = json!({"type": "object", "properties": {
                "slug": {"type": "string"},
                "to_status": {"type": "string", "enum": ["HAVE-LIBRARY", "MEASURED-ONLY", "PLANNED", "GAP", "GENERATED"]},
                "asset_refs": {"type": "array", "items": {"type": "string"}},
                "manifest_refs": {"type": "array", "items": {"type": "string"}},
                "ear_verdict": {"type": "object", "properties": {
                    "verdict": {"type": "string"},
                    "admitted_by": {"type": "string"},
                    "note": {"type": "string"}
                }, "required": ["verdict", "admitted_by"]}
            }, "required": ["slug", "to_status"]}))]
    CatalogueTransition,
    // ── Library group ─────────────────────────────────────
    #[doc = "Search the OpenNSFW library INDEX by text, pack, and licence state (CLEARED|NOT CLEARED|UNDETERMINED). Bounded, paginated; counts are server-computed."]
    #[tool(name = "torori_library_search", group = "library", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "query": {"type": "string"},
                "pack": {"type": "string"},
                "license_state": {"type": "string", "enum": ["CLEARED", "NOT CLEARED", "UNDETERMINED"]},
                "offset": page_props()["offset"], "limit": page_props()["limit"]
            }}))]
    LibrarySearch,
    #[doc = "Copy ONE CLEARED library file into a project's staging and append its attribution entry in the same operation. UNDETERMINED / NOT CLEARED rows refuse; a drifted file (sha256 mismatch) refuses. No bulk export exists."]
    #[tool(name = "torori_library_fetch", group = "library", timeout = 30, annotations = WRITE,
        schema = json!({"type": "object", "properties": {
                "pack": {"type": "string"},
                "file": {"type": "string"},
                "project": {"type": "string"}
            }, "required": ["pack", "file", "project"]}))]
    LibraryFetch,
    #[doc = "A project's attribution manifest: every fetched file with its attribution line, licence, and hashes. Bounded, paginated."]
    #[tool(name = "torori_library_manifest", group = "library", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "project": {"type": "string"},
                "offset": page_props()["offset"], "limit": page_props()["limit"]
            }, "required": ["project"]}))]
    LibraryManifest,
    #[doc = "Ingest a per-file-capture tree into the INDEX: licence state comes from each file's <file>.meta.json sidecar. No capture → UNDETERMINED, never rounded up; NC/ND → NOT CLEARED. Idempotent per (pack, file)."]
    #[tool(name = "torori_library_ingest", group = "library", timeout = 300, annotations = WRITE_IDEMPOTENT,
        schema = json!({"type": "object", "properties": {
                "pack_dir": {"type": "string"},
                "pack": {"type": "string"}
            }, "required": ["pack_dir", "pack"]}))]
    LibraryIngest,
    // ── Bundle + pair group ───────────────────────────────
    #[doc = "Validate a cue-bundle directory (bundle.ron + assets) through the full ingest battery — schema, hashes, provenance, tier stamps, target_voice, pairs V1–V8 — without ingesting. First failure in §8 order refuses."]
    #[tool(name = "torori_bundle_validate", group = "bundles", timeout = 30, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "bundle_dir": {"type": "string"},
                "disclosures": {"type": "array", "items": {"type": "string"}}
            }, "required": ["bundle_dir"]}))]
    BundleValidate,
    #[doc = "Ingest a cue bundle: quarantine-copy, validate (the torori_bundle_validate battery), promote. Idempotent on content hash; partial ingest never happens; unvalidated bundles are never visible to generation tools."]
    #[tool(name = "torori_bundle_ingest", group = "bundles", timeout = 60, annotations = WRITE_IDEMPOTENT,
        schema = json!({"type": "object", "properties": {
                "bundle_dir": {"type": "string"},
                "disclosures": {"type": "array", "items": {"type": "string"}}
            }, "required": ["bundle_dir"]}))]
    BundleIngest,
    #[doc = "Ingested bundles (id, content hash, producer, cue/pair counts, stored dir). Bounded, paginated."]
    #[tool(name = "torori_bundle_list", group = "bundles", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "offset": page_props()["offset"], "limit": page_props()["limit"]
            }}))]
    BundleList,
    #[doc = "Run the GAP5 V1–V8 battery over one TriggerPair: completeness, release reachability, precedence + safeword coverage, cue collision, scope, disclosure, ship order. Returns armed_grade + violations."]
    #[tool(name = "torori_pair_validate", group = "pairs", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "pair": {"type": "object"},
                "shared_releases": {"type": "array", "items": {"type": "object"}},
                "asset_index": {"type": "array", "items": {"type": "object", "properties": {
                    "asset_ref": {"type": "string"}, "sha256": {"type": "string"}
                }, "required": ["asset_ref", "sha256"]}},
                "disclosures": {"type": "array", "items": {"type": "string"}}
            }, "required": ["pair"]}))]
    PairValidate,
    #[doc = "Every pair visible to the server: data/pairs program docs plus ingested bundles. Bounded, paginated."]
    #[tool(name = "torori_pair_list", group = "pairs", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "offset": page_props()["offset"], "limit": page_props()["limit"]
            }}))]
    PairList,
    // ── Voice group ───────────────────────────────────────
    #[doc = "The VoiceIdentity registry: construction records, locked references, lock states (designed|anchored|ear-admitted). Bounded, paginated."]
    #[tool(name = "torori_voice_list", group = "voice", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "offset": page_props()["offset"], "limit": page_props()["limit"]
            }}))]
    VoiceList,
    #[doc = "Generate voice takes for one conditioning-v1 record via Qwen3-TTS (v1 slots: induction, fragment, whisper, affirmation). File refs + §5.3 QC metrics only — nothing is played. Each take ships a complete §5.2 manifest (weights sha256 pinned), UNGRADED until the Owner's ear admits it. Unrepresentable conditioning and blocklisted text refuse."]
    #[tool(name = "torori_voice_generate", group = "voice", timeout = 900, annotations = WRITE,
        schema = json!({"type": "object", "properties": {
                "conditioning": {"type": "object"},
                "slot_class": {"type": "string", "enum": ["induction", "fragment", "whisper", "affirmation"]},
                "takes": {"type": "integer", "minimum": 1, "maximum": 8}
            }, "required": ["conditioning", "slot_class"]}))]
    VoiceGenerate,
    #[doc = "Render one deterministic DSP instrument (impact | wet_layer | friction | bed | room_tone) to a 48 kHz master WAV with §5.2 manifest. BIT-EXACT only: any other class refuses rather than substituting a lane."]
    #[tool(name = "torori_sfx_render", group = "sfx", timeout = 60, annotations = WRITE,
        schema = json!({"type": "object", "properties": {
                "instrument": {"type": "string", "enum": ["impact", "wet_layer", "friction", "bed", "room_tone"]},
                "params": {"type": "object"},
                "seed": {"type": "integer"},
                "duration_sec": {"type": "number"},
                "determinism_class": {"type": "string", "enum": ["BIT-EXACT", "SEED-REPRODUCIBLE", "OUTPUT-UNIQUE"]}
            }, "required": ["instrument"]}))]
    SfxRender,
    #[doc = "Route C assembly: base + gained/offset layers (file|generated|library|sfx), deterministic 48 kHz mix, §4 cleanup, §4.3 ship gate. NO-SHIP returns the untreated comp with failing numbers — never silently cleaned. Generated layers into a library base refuse (laundering)."]
    #[tool(name = "torori_comp_assemble", group = "comp", timeout = 300, annotations = WRITE,
        schema = json!({"type": "object", "properties": {
                "asset_id": {"type": "string"},
                "base": {"type": "object"},
                "layers": {"type": "array", "items": {"type": "object"}},
                "cleanup": {"type": "boolean"}
            }, "required": ["asset_id", "base"]}))]
    CompAssemble,
    #[doc = "Recompute a stored asset's §5.3 QC record, verify §5.2 manifest completeness, report golden deltas when a golden exists. Adds Tier 2 drift alarm (alarm-only, unverified) and, with source_text, Tier 1 ASR WER (provisional bars)."]
    #[tool(name = "torori_voice_qc", group = "voice", timeout = 180, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "asset_id": {"type": "string"},
                "source_text": {"type": "string"}
            }, "required": ["asset_id"]}))]
    VoiceQc,
    #[doc = "Convert text to a viseme-track/1 parameter track (TalkingHead LipsyncEn port: NRL 7948 letter-to-sound rules to the 15 Oculus viseme codes, relative timeline scaled onto real word timing). Timing is explicit: word_times (engine) or total_duration_ms (estimated allocation); untimed text refuses by name (GAP-TS: the Qwen3-TTS driver reports no word timestamps). Language 'en' only; other codes refuse by name."]
    #[tool(name = "torori_lipsync_timeline", group = "voice", timeout = 10, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "text": {"type": "string"},
                "language": {"type": "string"},
                "word_times": {"type": "array", "items": {"type": "object", "properties": {
                    "word": {"type": "string"}, "start_ms": {"type": "number"},
                    "duration_ms": {"type": "number"}
                }, "required": ["word", "start_ms", "duration_ms"]}},
                "total_duration_ms": {"type": "number"}
            }, "required": ["text"]}))]
    LipsyncTimeline,
    // ── Enhance group ─────────────────────────────────────
    #[doc = "Enhance one 48 kHz WAV with the torori-enhance model — the CLI enhance verb's operation on the deterministic CPU path, byte-identical through either face. Files + hashes only. Weights resolve: argument, else TORORI_ENHANCE_WEIGHTS, else torori.toml enhance_weights; unconfigured refuses. The result pins the weights sha256 beside the input/output hashes for delivery manifests."]
    #[tool(name = "torori_enhance", group = "enhance", timeout = 300, annotations = WRITE,
        schema = json!({"type": "object", "properties": {
                "input": {"type": "string"},
                "output": {"type": "string"},
                "weights": {"type": "string"}
            }, "required": ["input", "output"]}))]
    Enhance,
    // ── VC group ──────────────────────────────────────────
    #[doc = "VC lane posture: driver + converted-artefact configuration, the four pinned artefacts with presence/pin state, registered voice count, and the streaming constants. The lane loads only the pinned converted ONNX graphs; the quarantined originals are never a fallback."]
    #[tool(name = "torori_vc_status", group = "vc", timeout = 30, annotations = READ,
        schema = json!({"type": "object", "properties": {}}))]
    VcStatus,
    #[doc = "Register a target voice for the VC lane. consent_basis (own_voice | consented_third_party | synthetic) and a written attestation are REQUIRED — no basis, no registration. The feature-index artefact (float32 frames of 768 dims, e.g. produced by tools/vc_driver.py tooling over reference audio) is sha256-pinned at registration and re-verified on every conversion."]
    #[tool(name = "torori_vc_register_voice", group = "vc", timeout = 60, annotations = WRITE,
        schema = json!({"type": "object", "properties": {
                "voice_ref": {"type": "string"},
                "consent_basis": {"type": "string", "enum": ["own_voice", "consented_third_party", "synthetic"]},
                "attestation": {"type": "string"},
                "index_file": {"type": "string"}
            }, "required": ["voice_ref", "consent_basis", "attestation", "index_file"]}))]
    VcRegisterVoice,
    #[doc = "Registered VC target voices: identity, consent basis + attestation, index artefact pin and frame count. Bounded, paginated."]
    #[tool(name = "torori_vc_list_voices", group = "vc", timeout = 30, annotations = READ,
        schema = json!({"type": "object", "properties": {
                "offset": page_props()["offset"], "limit": page_props()["limit"]
            }}))]
    VcListVoices,
    #[doc = "Convert one WAV into a registered voice's feature space: 0.08 s chunks with 0.40 s context, HuBERT content + RMVPE pitch via the pinned converted graphs, k=8 retrieval blend with protect on unvoiced frames, semitone F0 shift. Output is the vocoder-ready stream (features.f32 + f0.json) with a conversion record — synthesis from a voice model is a separate future intake, not this tool."]
    #[tool(name = "torori_vc_convert", group = "vc", timeout = 900, annotations = WRITE,
        schema = json!({"type": "object", "properties": {
                "input_wav": {"type": "string"},
                "voice_ref": {"type": "string"},
                "semitones": {"type": "number", "minimum": -24, "maximum": 24},
                "index_ratio": {"type": "number", "minimum": 0, "maximum": 1},
                "protect": {"type": "number", "minimum": 0, "maximum": 1}
            }, "required": ["input_wav", "voice_ref"]}))]
    VcConvert,
}

/// The specs one launch serves under `profile`: the complete
/// registry (`tool_specs()`, never itself filtered) retained by
/// descriptor group (D-934). The full profile retains every
/// spec, so its served surface is the registry by construction.
pub fn served_specs(profile: &ToolProfile) -> Vec<ToolSpec> {
    tool_specs()
        .into_iter()
        .filter(|s| profile.serves_group(s.group))
        .collect()
}

fn tool_definitions(profile: &ToolProfile) -> Vec<Tool> {
    served_specs(profile)
        .into_iter()
        .map(|s| {
            let Value::Object(map) = s.schema else {
                unreachable!("tool schemas are objects");
            };
            let annotations = ToolAnnotations::from_raw(
                None,
                Some(s.read_only),
                Some(s.destructive),
                Some(s.idempotent),
                Some(false),
            );
            let mut tool = Tool::new(s.name, s.description, map).with_annotations(annotations);
            if let Value::Object(output_map) = output_schema(s.name) {
                tool = tool.with_raw_output_schema(Arc::new(output_map));
            }
            // The Apps board's discovery link (SEP-1865) rides the
            // primary backing tool's DEFINITION, where hosts read
            // it from tools/list. Nothing about the tool's results
            // changes — degradation is structural.
            if s.name == "torori_catalogue_stats" {
                tool.meta = Some(app::tool_ui_meta());
            }
            tool
        })
        .collect()
}

fn text_result(value: &Value, is_error: bool) -> CallToolResult {
    let content = vec![ContentBlock::text(value.to_string())];
    if is_error {
        CallToolResult::error(content)
    } else {
        // structuredContent alongside the text (capability doc
        // §5): the handler's Value is the payload, emitted as
        // data as well as text. Error results stay text-only —
        // the typed {error:{code,message}} payload is parsed by
        // code, per the doc.
        let mut result = CallToolResult::success(content);
        result.structured_content = Some(value.clone());
        result
    }
}

fn ok(value: Value) -> CallToolResult {
    text_result(&value, false)
}

fn err(error: &TororiError) -> CallToolResult {
    let content = vec![ContentBlock::text(error.to_payload())];
    CallToolResult::error(content)
}

/// Dispatch one call to its domain implementation. Returns the
/// success payload, or the typed domain refusal. (Unknown names
/// never reach here from the wire — `call_tool` refuses them as a
/// protocol error first; a direct caller gets `unknown_tool`.)
pub fn dispatch(state: &mut TororiState, name: &str, args: &Value) -> Result<Value, TororiError> {
    match name {
        "torori_status" => Ok(state.status()),
        "torori_catalogue_search" => state.catalogue.search(args),
        "torori_catalogue_get" => state.catalogue.get_tool(args),
        "torori_catalogue_stats" => Ok(state.catalogue.stats()),
        "torori_catalogue_transition" => {
            let out = state.catalogue.transition(args)?;
            state.catalogue.save_overlay(&state.paths)?;
            Ok(out)
        }
        "torori_library_search" => state.library.search(args),
        "torori_library_fetch" => state.library.fetch(&state.paths, args),
        "torori_library_manifest" => state.library.manifest(&state.paths, args),
        "torori_library_ingest" => state.library.ingest(&state.paths, args),
        "torori_bundle_validate" => state
            .bundles
            .validate_tool(&state.paths, &state.voices, args),
        "torori_bundle_ingest" => state.bundles.ingest(&state.paths, &state.voices, args),
        "torori_bundle_list" => state.bundles.list_bundles(args),
        "torori_pair_validate" => state.bundles.pair_validate(args),
        "torori_pair_list" => state.bundles.pair_list(args),
        "torori_voice_list" => state.voices.list(args),
        "torori_voice_generate" => crate::voice::generate(&state.paths, &state.voices, args),
        "torori_voice_qc" => crate::voice::voice_qc(&state.paths, &state.voices, args),
        "torori_lipsync_timeline" => crate::lipsync::lipsync_timeline(args),
        "torori_sfx_render" => crate::sfx::render(&state.paths, args),
        "torori_comp_assemble" => crate::comp::assemble(&state.paths, &state.library, args),
        "torori_enhance" => crate::enhance::enhance(args),
        "torori_vc_status" => crate::vc::status(state, args),
        "torori_vc_register_voice" => crate::vc::register_voice(state, args),
        "torori_vc_list_voices" => crate::vc::list_voices(state, args),
        "torori_vc_convert" => crate::vc::convert(state, args),
        _ => Err(TororiError::new(
            "unknown_tool",
            format!("unknown tool: {name}"),
        )),
    }
}

fn render(result: Result<Value, TororiError>) -> CallToolResult {
    match result {
        Ok(value) => ok(value),
        Err(e) => err(&e),
    }
}

pub struct TororiServer {
    state: Arc<Mutex<TororiState>>,
    /// The launch profile scoping this process's served catalog
    /// (D-934): `list_tools` serves it and `call_tool` resolves
    /// names against it, so a non-profile tool is unknown to
    /// this process.
    profile: ToolProfile,
}

impl TororiServer {
    pub fn new(state: TororiState, profile: ToolProfile) -> Self {
        TororiServer {
            state: Arc::new(Mutex::new(state)),
            profile,
        }
    }
}

impl ServerHandler for TororiServer {
    fn get_info(&self) -> InitializeResult {
        let mut server_info = Implementation::default();
        server_info.name = "torori".to_string();
        server_info.version = env!("CARGO_PKG_VERSION").to_string();
        let mut info = InitializeResult::default();
        info.protocol_version = ProtocolVersion::V_2026_07_28;
        let mut capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .build();
        let mut extensions = ExtensionCapabilities::new();
        extensions.insert(app::UI_EXTENSION_ID.to_string(), app::extension_settings());
        capabilities.extensions = Some(extensions);
        info.capabilities = capabilities;
        info.server_info = server_info;
        info.instructions = Some(INSTRUCTIONS.to_string());
        info
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult {
            tools: tool_definitions(&self.profile),
            ..Default::default()
        })
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        // No prompts are defined (capability doc §2): answer an
        // empty list, never -32601 (doc §6 gap 3).
        Ok(ListPromptsResult::default())
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        // The one resource is a fixed URI with no template
        // variables (capability doc §4): empty list, as above.
        Ok(ListResourceTemplatesResult::default())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult {
            resources: vec![app::board_resource()],
            ..Default::default()
        })
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::ReadResourceResponse, ErrorData> {
        if request.uri != app::BOARD_URI {
            return Err(ErrorData::invalid_params(
                format!("unknown resource: {}", request.uri),
                None,
            ));
        }
        // Render at read time from the live in-memory stores; the
        // render is pure over already-loaded state, so it runs
        // under the state lock with no blocking hop.
        let html = {
            let guard = self.state.lock().expect("state lock poisoned");
            app::render_board(&guard)
        };
        Ok(
            ReadResourceResult::new(vec![ResourceContents::TextResourceContents {
                uri: app::BOARD_URI.to_string(),
                mime_type: Some(app::APP_MIME_TYPE.to_string()),
                text: html,
                meta: Some(app::resource_ui_meta()),
            }])
            .into(),
        )
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.to_string();
        let Some(spec) = served_specs(&self.profile)
            .into_iter()
            .find(|s| s.name == name)
        else {
            return Err(ErrorData::invalid_params(
                format!("unknown tool: {name}"),
                None,
            ));
        };
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let state = Arc::clone(&self.state);
        let call_name = name.clone();
        let work = tokio::task::spawn_blocking(move || {
            let mut guard = state.lock().expect("state lock poisoned");
            render(dispatch(&mut guard, &call_name, &arguments))
        });
        match tokio::time::timeout(std::time::Duration::from_secs(spec.timeout_secs), work).await {
            Ok(Ok(result)) => Ok(result.into()),
            Ok(Err(join)) => Err(ErrorData::internal_error(
                format!("tool task failed: {join}"),
                None,
            )),
            Err(_elapsed) => Ok(CallToolResult::error(vec![ContentBlock::text(
                TororiError::new(
                    "timeout",
                    format!(
                        "tool {name} exceeded its documented {}s timeout",
                        spec.timeout_secs
                    ),
                )
                .to_payload(),
            )])
            .into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::profile::CORE_GROUPS;

    fn served_names(profile: &ToolProfile) -> Vec<&'static str> {
        served_specs(profile).iter().map(|s| s.name).collect()
    }

    #[test]
    fn validation_default_serves_exactly_the_core_surface() {
        assert_eq!(
            served_names(&ToolProfile::default()),
            vec![
                "torori_status",
                "torori_catalogue_search",
                "torori_catalogue_get",
                "torori_catalogue_stats",
                "torori_catalogue_transition",
            ]
        );
    }

    #[test]
    fn validation_full_serves_the_registry_identically() {
        let registry: Vec<&str> = tool_specs().iter().map(|s| s.name).collect();

        assert_eq!(registry.len(), 25);

        assert_eq!(served_names(&ToolProfile::full()), registry);
    }

    #[test]
    fn validation_each_pack_adds_exactly_its_family() {
        let cases: [(&str, usize); 7] = [
            ("bundles", 10),
            ("comp", 6),
            ("enhance", 6),
            ("library", 9),
            ("sfx", 6),
            ("vc", 9),
            ("voice", 9),
        ];
        for (pack, total) in cases {
            let profile = ToolProfile::parse(pack).unwrap();
            assert_eq!(served_names(&profile).len(), total, "pack {pack}");
        }
        let bundles = ToolProfile::parse("bundles").unwrap();
        let names = served_names(&bundles);
        assert!(names.contains(&"torori_pair_validate"), "{names:?}");
        assert!(names.contains(&"torori_bundle_ingest"), "{names:?}");
        assert!(!names.contains(&"torori_voice_generate"), "{names:?}");
    }

    #[test]
    fn validation_coverage_law_every_group_has_exactly_one_home() {
        // Every group in the real registry is core or belongs to
        // exactly one pack, and every core/pack group is carried
        // by at least one registered tool — the profile table
        // cannot silently drift from the surface.
        let registry_groups: BTreeSet<&str> = tool_specs().iter().map(|s| s.group).collect();
        assert_eq!(registry_groups.len(), 10, "{registry_groups:?}");
        for group in &registry_groups {
            let pack_homes = ToolProfile::pack_names()
                .iter()
                .filter(|name| ToolProfile::pack_groups(name).unwrap().contains(group))
                .count();
            let homes = usize::from(CORE_GROUPS.contains(group)) + pack_homes;
            assert_eq!(homes, 1, "group {group} has {homes} homes");
        }
        for group in CORE_GROUPS {
            assert!(registry_groups.contains(group), "core group {group}");
        }
        for name in ToolProfile::pack_names() {
            for group in ToolProfile::pack_groups(name).unwrap() {
                assert!(registry_groups.contains(group), "pack {name} group {group}");
            }
        }
    }

    #[test]
    fn adversarial_no_pack_serves_another_packs_tools() {
        for name in ToolProfile::pack_names() {
            let profile = ToolProfile::parse(name).unwrap();
            for spec in tool_specs() {
                let in_this_pack = ToolProfile::pack_groups(name)
                    .unwrap()
                    .contains(&spec.group);
                let expected = CORE_GROUPS.contains(&spec.group) || in_this_pack;
                assert_eq!(
                    profile.serves_group(spec.group),
                    expected,
                    "pack {name}, tool {}",
                    spec.name
                );
                assert_eq!(
                    served_names(&profile).contains(&spec.name),
                    expected,
                    "pack {name}, tool {}",
                    spec.name
                );
            }
        }
    }
}
