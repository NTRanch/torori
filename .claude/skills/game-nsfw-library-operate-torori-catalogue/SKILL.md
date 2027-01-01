---
name: game-nsfw-library-operate-torori-catalogue
description: >-
  Operate torori's catalogue, trigger pair, cue-bundle, DSP SFX and Route C
  comp workflows: 114-entry catalogue, governed status state machine
  GAP5 trigger pair
  validation against rules R1–R7 and battery V1–V8 with torori_pair_validate,
  cue-bundle ingest from neemu (torori_bundle_validate / _ingest / _list —
  quarantine-copy, validate, promote, idempotent on hash), deterministic DSP
  SFX rendering (torori_sfx_render, BIT-EXACT instruments), and Route C comp
  assembly under §4.3 ship gate (torori_comp_assemble, NO-SHIP semantics). Use
  when validating a trigger pair, ingesting a cue bundle, moving a catalogue
  entry through statuses, rendering an SFX cue, or assembling a comp. Trigger keywords: torori catalogue, trigger pair validation, cue bundle, torori_sfx_render, torori_comp_assemble, Route C comp. Do not use for the OpenNSFW pack-terms lane or the voice pipeline — those are the govern-opennsfw and voice-build skills; this skill operates the catalogue, pair, bundle, SFX, and comp lanes only.
compatibility: Requires the torori install of record on primo — the /opt torori binary with its data tree and specs pair, or the primo mirror repo for source reads; the launched tool profile (core by default, full on request) governs the surface.
metadata:
  evidence:
    strength: self-reported
    supporting-families: 0
    maturity: unrated
  origin_lane: ntranch
  content_label: nsfw
---

# Torori Catalogue — catalogue, pairs, bundles, SFX, comp

Torori is NTRanch's estate sound MCP (repo `NTRanch/torori`,
server name `torori`, Registry name `io.github.NTRanch/torori`,
Apache-2.0): one rmcp stdio server, modern MCP era only
(`2026-07-28`; a legacy `initialize` is refused with `-32022` and
the process stays up). This skill is the **operating** skill for
four of its lanes — catalogue, pairs + bundles, DSP SFX, and
Route C comp. The neighbouring lanes have their own skills and
this one does not replace them: the OpenNSFW library lane
(pack terms, staged trees, per-file licence states) is
`game-nsfw-library-govern-opennsfw`; the Qwen3-TTS voice lane and the
VoiceIdentity registry workflow is `game-nsfw-voice-build-voice-pipeline`.
Primary sources: the repo's `README.md`, `UTILIZATION.md` (two
verbatim wire sessions at 1.0.0), `COMPLIANCE.md`, and
`src/{catalogue,pairs,bundles,sfx,comp,server}.rs` with their
gate tests, read in the primo mirror `~/.GH/NTRanch/torori`.

## Standing law (enforced in code, not guidelines)

1. **Audio silence.** This codebase contains no audio playback
   path. Generation and QC are file metrics only; every output
   is a file plus its metrics. Ear gates are the Owner's acts on
   delivered files, recorded as verdict records — never yours.
2. **Rights law.** No real-person voice likeness, ever. OpenNSFW
   pack clips are comping material only — never a prompt,
   prefix, reference, fine-tune set, or conversion source/target
   for any AI lane. Generated material is never comped into a
   pack-derived asset (the comp lane refuses this in code, §5).
   Every asset carries its §5.2 manifest, which is its rights
   record.
3. **Determinism contract.** Every asset declares BIT-EXACT,
   SEED-REPRODUCIBLE, or OUTPUT-UNIQUE and is never described
   above its class.
4. **Typed failures.** Domain failures return as `isError`
   results carrying the typed refusal payload; unknown tools are
   protocol errors (`-32602`). Per-tool timeouts are documented
   in `src/server.rs` (reads 10 s; validates 30 s; ingest
   120–300 s; SFX 60 s; comp 300 s; voice generate 900 s) and a
   timeout is an `isError` result with code `timeout` — never a
   hang, never a protocol error.

## Launch — core vs full profile (D-934)

`torori [--data <dir>] [--root <dir>]` over stdio. `--data` is
the shipped data tree (`data/` in the repo); `--root` is the
writable state tree (default `~/.local/share/torori`).

The served surface is scoped by the launch tool profile. No tool
is deleted, renamed, or schema-changed by a profile — a tool
outside the launched profile is simply unknown to that process,
and `torori_status` reports the active `tool_profile` in-band.

- **Core profile (default, 5 tools):** the server + catalogue
  groups — `torori_status`, `torori_catalogue_search`,
  `torori_catalogue_get`, `torori_catalogue_stats`,
  `torori_catalogue_transition` (692 tok by the conformance
  method).
- **Full profile (`--profile full`, 19 tools):** every group —
  catalogue, library, bundles, pairs, voice, sfx, comp
  (2,911 tok).
- **Packs** (`bundles`, `comp`, `library`, `sfx`, `voice`)
  combine additively with the core.
- **Precedence:** `--profile` flag, then `TORORI_TOOL_PROFILE`,
  then config `tool_profile`, then core. An unknown pack name
  fails closed with a typed `configuration_invalid` — it never
  silently widens or narrows the surface.

If a call answers "unknown tool" for a tool this skill names,
check the launch profile before suspecting the server.

## Tool surface — 19 tools, as registered

| Group | Tools |
| --- | --- |
| Server | `torori_status` (read) |
| Catalogue | `torori_catalogue_search`, `torori_catalogue_get`, `torori_catalogue_stats` (read); `torori_catalogue_transition` (write) |
| Library | `torori_library_search`, `torori_library_manifest` (read); `torori_library_fetch` (write), `torori_library_ingest` (write, idempotent) — operated via `game-nsfw-library-govern-opennsfw` |
| Bundles + pairs | `torori_bundle_validate`, `torori_bundle_list`, `torori_pair_validate`, `torori_pair_list` (read); `torori_bundle_ingest` (write, idempotent) |
| Voice | `torori_voice_list`, `torori_voice_qc` (read); `torori_voice_generate` (write) — operated via `game-nsfw-voice-build-voice-pipeline` |
| SFX | `torori_sfx_render` (write) |
| Comp | `torori_comp_assemble` (write) |

No other tool exists; do not invent one. `torori_status` is the
first call of any session: it reports catalogue entry count,
pair count, ingested bundle count, `library_rows`, voice
identity count, per-lane availability (`dsp_sfx`, `qwen_tts`,
`route_c_comp`), the silence-rule statement, and the version.

## 1. The catalogue and its status state machine

The catalogue is **114 entries** — kinds KINK 57 / ACT 34 /
REACTION 23 (stats of record, `torori_catalogue_stats`;
reproduce them, do not quote them from memory after the tree
moves). Each entry carries a slug, kind, description, assets /
coupling / source notes, and a **status**.

Statuses split into two kinds, and confusing them corrupts the
record:

- **Provenance classes** — the triage the entry arrived with:
  `GAP`, `PLANNED`, `MEASURED-ONLY`, `HAVE-LIBRARY` (at 1.0.0:
  GAP 63 / PLANNED 40 / MEASURED-ONLY 7 / HAVE-LIBRARY 4). These
  are facts about the entry's origin, not progress bars.
- **`GENERATED`** — a production state, reachable **only**
  through `torori_catalogue_transition`, never an arrival class.

The governed transition (`torori_catalogue_transition`, the
catalogue group's one write):

- **→ `GENERATED`** requires non-empty `asset_refs` **and**
  `manifest_refs` (complete §5.2 manifests); missing either
  refuses `manifest_required`. Transitioning an already
  GENERATED entry refuses `invalid_transition`. On success the
  entry's arrival class is preserved in `origin_status` — **the
  provenance class is never overwritten** — and the produced
  refs are recorded on the entry.
- **GENERATED → a produced form** (any other target status) is
  the Owner's ear admission, recorded as a gate event in the
  transition call itself: it requires an `ear_verdict` record
  `{verdict, admitted_by}` with both fields non-empty, else
  `ear_verdict_required`. Only a GENERATED entry can be
  ear-admitted; attempting it from any other status refuses
  `invalid_transition`. **An agent never supplies an ear
  verdict** — admission is the Owner's act; a lane prepares the
  entry and stops at GENERATED.
- **The §6.1 lint:** a PLANNED entry that names a pair must name
  a pair that exists in a loaded program doc, and that doc must
  pass the pair battery (§2) — a PLANNED entry holding an
  unvalidated pair is a catalogue defect, surfaced by name.

Standard catalogue flow: `torori_catalogue_search` (by `kind`,
`query`, `limit`) to find the entry → `torori_catalogue_get` by
slug for the full record → transition only through the governed
call above, with the refs (or, for admission, the Owner's
recorded verdict) in hand.

## 2. GAP5 TriggerPairs — rules R1–R7, battery V1–V8

A TriggerPair binds an install cue to its **release** half: the
cue that installs a state and the cue that releases it. The
pair record types and the validation battery are code
(`src/pairs.rs`); `torori_pair_validate` runs the battery
read-only, `torori_pair_list` lists the loaded pairs (14 ship
in `data/pairs` at 1.0.0). The seven rules, as law:

- **R1 — completeness is type-level.** `release` is a
  non-optional field of the pair record: a pair without a
  release half cannot be represented in any estate store.
- **R2 — one cue hash = one pair per program;** no install cue
  may equal or truncate the safeword cue.
- **R3 — every release asset resolves** to a shipped bundle
  asset with a matching manifest hash; shared forms are
  validated bidirectionally (the form must list the pair in its
  `covers`).
- **R4 — scope legality:** Player reach ≤ Program; contexts
  non-empty; a Fiction pair with empty contexts needs a site
  list.
- **R5 — a program may not arm** without ≥1 SafewordClass
  release covering every pair.
- **R6 — tombstones, never deletion** (the Player Tandem Purge
  exception is a consumer act, not a record edit).
- **R7 — the precedence graph is acyclic** below the safeword
  root.

The battery, rung by rung — a validation result names the rung
and the pair; report failures by rung, never as a bare "invalid":

| Rung | Checks | Rules |
| --- | --- | --- |
| V1 | Completeness: dyadic subject without `partner_ref` (or a single subject carrying one); install cue hash is a sha256; install cue is the canonical take; shared-form presence; a safeword release may not be budgeted | R1 (+ type-level parts) |
| V2 | Release reachability: every release asset resolves to a shipped asset with matching hash; shared forms bidirectional | R3 |
| V3 | Precedence soundness: covers-graph acyclic below the safeword root; every pair covered by a SafewordClass release; the program arms only with one | R7, R5 |
| V4 | Cue collision: one cue hash per pair per program; install cue never equals/truncates the safeword cue | R2 |
| V5 | Scope legality: player pairs declare scope contexts; Player reach within Program | R4 |
| V6 | Lifecycle replay: replaying the pair lifecycle log reproduces the same end states | R6 (tombstone discipline) |
| V7 | Disclosure completeness: every disclosure ref resolves | — |
| V8 | Ship order: a covering T-RESET ships at or before the pair it covers; template kinds (`install` / `reset` / `cond`) match their refs | R3 ordering |

To validate a trigger pair: load the program doc the pair
belongs to, run `torori_pair_validate`, and read the violations
by rung. A pair that fails any rung does not ship, does not get
ingested inside a bundle (§3 runs this same battery), and is
never repaired by editing the record to skip the rung — fix the
pair or the assets it names.

## Ordinal reaction ladder with count-gated bridge (JinkakuHaisetsu, 2026-12-09)
> A reaction progression may be modelled as an 11-stage ordinal ladder whose stage advances are gated on event counts (not timers), bridged by a stage/profile pair carrying the economy constants in count/chance form. Of record: the source title's gauge economy has NO per-second rate pair — where a rate does not exist in the artefact, the catalogue records the count/chance form and names the absence; a per-second figure is never manufactured. Decay constant of record for the extracted instance: CharacterEventRepeatDecay 0.6 (bit-exact from `3f19999a`). Mechanism only — no extracted code, values beyond the named constants, or assets transfer. Evidence: hatch `~/workspace/extraction-programme-20261209/games/jinkakuhaisetsu.md` §6 (ADAPT item (a)/(b); clean-room brief JINKAKU-1).

## Metered progression with caps and tiers (Hypnosis Master, 2026-12-19)

A progression may be modelled as parallel meters with
per-subject caps, a threshold table gating content, level
tiers selecting content variants, and a buyable skill tree
over the same skill table a second system consumes.
Hypnosis Master forms of record: CMDu caps as UI
denominators 30/50/60 (template 80) — note the G3 recovery
proved the state clamp is a flat 100 for every character
and MaxCMDu is the progress-bar denominator, not a state
cap; HGDu caps 10–12 in config with the recovered mutation
clamping at 100 upper-only; YD thresholds per act are
graph data, with the one code gate at YD level ≥ 5;
completion thresholds are hard-coded (BossGirl 30 /
RenQiGirl 50 / NvFangDongGirl 60). Where per-action deltas
live in graph-node parameters, the catalogue records them
as graph data, not as a manufactured rate table. The
catalogue records the caps, tiers, and thresholds — the
forms the artefact proves — and names any absence; a delta
or rate is never manufactured to complete the shape (the
JinkakuHaisetsu discipline, applied to meters). Mechanism
only — no extracted values beyond the named constants, no
assets transfer. Skill note only; no torori tool change.

## 3. Cue-bundle ingest — the torori↔neemu contract

**Bundles are files — the only torori↔neemu transport.** There
is no server coupling: neemu produces a bundle directory
(`bundle.ron` plus the asset files it names, each cue carrying a
conditioning record and a complete §5.2 manifest), torori
ingests it. The transport contract is frozen at T3 and pinned
by hash — do not edit either schema:

- Conditioning schema v1, `data/schemas/conditioning-v1.json`:
  sha256 `e0df698dd61c9ad36b9832c8d9e2a79d2d86ea19292e5893d9cf621a1e0e6610`
- Cue-bundle schema v1, `data/schemas/bundle-v1.json`:
  sha256 `f423f88305d46b41cc2c1863a5e32049d7f5e62a8ae27270117ac5c737177138`

Each cue names an estate identity ref as `target_voice` —
**required, and never a source performer** — and carries the
producer's honesty tier stamp (`MEASURED` / `AUTHORED` /
`INFERRED`), which torori re-checks before any training-class
use.

Ingest (`torori_bundle_ingest`) runs in a fixed order, and the
**first failure refuses with its typed code — partial ingest
never happens**:

1. **Quarantine-copy** — the source is copied into quarantine
   first; nothing validates in place.
2. **Schema version** (`BUNDLE_SCHEMA_VERSION` 1).
3. **Content hashes** — every named asset against its manifest.
4. **Provenance-chain completeness.**
5. **Tier-stamp consistency.**
6. **`target_voice` resolution** against the voice registry.
7. **Pairs V1–V8** — any pair records in the bundle pass the
   full §2 battery.

Only a fully validated bundle is **promoted** into the ingested
store (`<root>/bundles/ingested/<bundle_id>@<hash-prefix>`);
**unvalidated bundles are never visible to the generation
tools.** Ingest is **idempotent on content hash**: re-ingesting
the same bundle answers `idempotent: true` with the same
content hash and the same stored dir — that is the success
shape for a retry, not an error.

Workflow: `torori_bundle_validate` first (read-only dry run —
returns `valid`, `content_hash`, cue / pair / asset counts) →
`torori_bundle_ingest` → `torori_bundle_list` to confirm the
bundle is in the store. Wire evidence of record (UTILIZATION.md
Session B): the neemu-shaped fixture bundle validated
`valid: true` (content hash `3f3fef9a…`), promoted on ingest,
and answered `idempotent: true` on the second ingest.

## 4. DSP SFX render — bit-exact instruments

`torori_sfx_render` renders one deterministic DSP instrument to
a master WAV with its §5.2 manifest. Every instrument is a pure
function of (parameters, seed): the same call returns the same
asset id and the same sha256, every time.

- **Instruments (closed set):** `impact` (modal impact bank;
  params `preset`, `force`), `wet_layer` (Minnaert bubble
  population; `speed`, `depth`), `friction` (stick-slip;
  `material`, `rate_hz`), `bed` (`kind`, `setting`), `room_tone`
  (filtered noise + slow LFO). An unknown instrument refuses by
  name with the set listed.
- **BIT-EXACT only.** The SFX lane refuses any other
  determinism class with a typed `determinism_class` refusal —
  it never substitutes an ML lane. Do not re-ask in another
  class; if the work needs SEED-REPRODUCIBLE or OUTPUT-UNIQUE,
  it is not an SFX-lane job.
- **Asset identity:** `sfx.<instrument>-<sha256[..8]>-<seed>`;
  the render lands at `<root>/assets/<asset_id>/render.wav`
  with its manifest beside it, and the result carries the full
  QC record (sample rate 48 kHz, true peak, LUFS estimate,
  clipped samples, F0 and envelope metrics — file metrics only,
  per the silence rule). Twin-render check of record: `impact`,
  seed 7, 0.5 s → `sfx.impact-ef234d29-7`, identical sha256 and
  QC across both calls.

## 5. Route C comp assembly — the §4.3 numeric ship gate

`torori_comp_assemble` is Route C: mix a base plus layers
(each layer a `kind` — `file` / `generated` / `library` /
`sfx` — with `gain_db` and `offset_ms`), optionally run the
cleanup chain (spectral-gate denoise), and ship under the
**§4.3 numeric gate**, which decides in code (`measure_gate` in
`src/comp.rs`).

**Generated-layer refusal (provenance law, checked before any
mixing):** if the base resolves to library (pack-derived)
provenance and any layer resolves to generated provenance, the
call refuses `provenance_laundering` — generated material may
not be comped into a pack-derived asset, in either direction of
the conjunction ban. Provenance is resolved honestly: a `file`
layer whose path sits inside the generated assets dir **is**
generated material, whatever the caller declared.

**The §4.3 gate rungs** (untreated vs treated, plus the finished
master). Every rung must pass for SHIP:

| Rung | Bound |
| --- | --- |
| Noise floor | reduction ≥ 6.0 dB, **or** treated floor ≤ −60 dBFS |
| Residual peaks | ≤ 6.0 dB over the treated floor in any 1/3-octave band (50 Hz–16 kHz, quietest 1 s window) |
| Envelope range delta | ≤ ±1.5 dB |
| Crest factor delta | ≤ ±1.0 dB |
| F0 correlation | ≥ 0.95 on frames voiced in both (too few voiced frames fails the rung — unverifiable is not a pass) |
| Master loudness | −16 LUFS ± 0.5 (in-tree estimator, labelled as such) |
| Master true peak | ≤ −1.0 dBTP |
| Removed-signal phonation | ≤ −40 dBFS (the cleanup may not remove voice: frames voiced in the untreated comp are measured in untreated − treated) |

**NO-SHIP semantics — the part lanes must not improvise
around:** a NO-SHIP result returns the **untreated** comp plus
its failing numbers (`failing_rungs`, each named with its
measured value) — never a silently cleaned asset. The shipped
file's form is stated in the result (`cleaned (gate SHIP)` /
`untreated (gate NO-SHIP)` / `untreated (cleanup not
requested)`). A NO-SHIP is a measurement to act on — change the
sources or the mix and re-assemble — not a gate to retry until
it passes, and never a licence to clean the file by another
route and call it the comp. The comp's §5.2 manifest records
the cleanup chain and the gate numbers; the manifest is part of
the shipped artefact.

## Standing caveats — read before quoting state

These are live discrepancies of record (Phase-1 census,
2026-12-02, `~/workspace/ntranch-skill-gaps-20261202/`); carry
them, do not smooth them over:

- **Version is CONTESTED.** `Cargo.toml` says **1.0.1**;
  `server.json` on the checked-out branch says **1.0.2** as an
  uncommitted modification; `server.json` on `main` says
  **1.0.0**. The primo mirror sits on branch
  `pax/torori-tui-20261116` (HEAD `fb01de3`), ~40 files diverged
  from `main` (`4402a7c`), with the `voice_record` work
  uncommitted. The mirror is a workbench, not a clean record of
  the shipped 1.0.1 — quote a version only with its surface
  named, until the Phase-3 reconciliation lands.
  **Postscript (2026-12-02, Phase-3 verification):** the reconciliation
  turned out to already be the remote state of record — on main,
  `Cargo.toml` and `server.json` already agree at **1.0.2**, the
  `voice_record` work and the 21-EarAdmitted voice landing are on main
  byte-identical to the branch copies. The contested state is a
  primo-mirror artefact (stale workbench branch), not a repo state.
  Record: `~/workspace/ntranch-skill-gaps-20261202/build/P1-builds.md`.
- **Library backfill is UNRUN.** The staged OpenNSFW packs and
  the MCP library lane are not yet connected: `torori_status`
  in the repo data dir reports **`library_rows 0`**, so
  `torori_library_fetch` — the only licensed pull route — has
  nothing to fetch until the `torori_library_ingest` backfill
  of the production INDEX has been run once. That procedure is
  deliberately not taught here or in `game-nsfw-library-govern-opennsfw`
  yet: it gets written when it has been run.
- **Voice records: deployed ≠ of record.** The primo data dir
  holds **19** voice records (per `records-index.json`: 15
  `designed`, 2 `anchored`, 2 `ear-admitted`) — the census
  shorthand "19 designed" — against **21 EarAdmitted of
  record** in the admitted record set (see
  `game-nsfw-library-govern-opennsfw` §6 / `game-nsfw-voice-build-voice-pipeline`). The
  admitted landing into the primo data dir is pending; do not
  present the deployed 19 as the admitted registry.
- **The torori-tui console is unlanded** (it exists only on the
  checked-out branch). No workflow here depends on it; this
  skill will note it when the TUI lands on main.
- **The Qwen3-TTS driver may report `driver-unconfigured`** in
  `torori_status` lanes — that is an environment fact to record,
  not a defect to work around inside a catalogue / pair / bundle
  session.

## Skill-trust

Record the outcome at lane close via
`~/workspace/bin/skill-trust.py record` (self-reported unless
independently gated).


## Install of record (/opt) — 2026-12-08

The surface of record is the /opt install on primo:
`/opt/torori/bin/torori` (sha256 `95044330…`), version
1.0.2, built from NTRanch/torori main `7d79ee0`. Torori
opens sessions with `server/discover`, not initialize
(an initialize gets the designed era-guard refusal).
Verified 2026-12-08 from the /opt path: core profile
**5 tools**, `--profile full` **19 tools**. The binary
resolves its `data/` tree relative to its own location
(`/opt/torori/data/`) — keep the install whole. Config:
none shipped (an operator-local torori.toml is not an
estate artefact). Registry pair:
`/opt/torori/specs/server.json` +
`/opt/torori/specs/agent-card.json` (Torori / 1.0.2 /
io.github.NTRanch/torori); the card's invocation was
corrected by the 2026-12-08 documentation pass — it
previously named the retired `~/.cargo/bin/torori`.

## Guardrails

- Preconditions: the torori server is the install of record, the launched profile is named, and any catalogue entry or bundle in play is identified by its id or hash.
- Forbidden: comping generated material into a pack-derived asset; any real-person voice likeness work; describing an asset above its determinism class; bulk export of the library; playing audio aloud — every output is a file plus metrics.
- Stop conditions: a gate refuses (licence state, pair battery, bundle validation, or the §4.3 ship gate) — the operation stops with its typed refusal and NO-SHIP semantics where the comp lane applies.
- Owner escalation: ear verdicts, catalogue status changes the state machine reserves, and any change to the standing rights or determinism law are the Owner's acts.

## Outputs

- Artefacts and homes: catalogue transitions, pair-validation verdicts, ingested cue bundles, rendered SFX, and comp assemblies as files with their metrics and §5.2 manifests, in torori's state tree of record.
- Verification: the typed result and gate figures read back from the server (torori_status and the lane's own validate tools), with the manifest carried on every asset.
- Failure output: a typed isError refusal recorded with its code and payload — the artefact is not promoted and the failure is not retried as a different lane.
