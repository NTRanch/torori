# Capability doc — torori

- **Server:** torori 1.0.2 (`io.github.NTRanch/torori`)
- **Implementation:** rmcp
- **Protocol era:** 2026-07-28
- **Transport:** stdio
- **Profile:** full — this doc rests on the card invocation `/opt/torori/bin/torori --profile full` (19 tools)
  - A bare launch (no `--profile`) serves only the 5 core/catalogue tools; see §6 gap 5.
- **Surface of record:**
  - The installed server at `/opt/torori/bin/torori` (bespoke specs generated from source commit `9e9cc62`)
  - Source at that commit in this repo's history (`src/server.rs`, `src/voice.rs`, `src/bundles.rs`, `src/app.rs`)
- **Evidence rule:** every claim below traces to a live probe of the installed server (2026-12-11) or to source at `9e9cc62` — file named where it matters.
- **Scope:** this doc is descriptive and prescriptive only; it changes no code.
- **Divergence warning:** `9e9cc62` is on `origin/main` and `pax/landing-torori-live4-final`, NOT on local `main` (`cdafbbc`) — see §6 gap 4.

---

## Format spec — the fixed section set for every fleet capability doc

- Every fleet MCP server carries one capability doc in its repo's docs, following this exact section set, in this order:
  - **0. Header**
    - Server name, version, registry name, implementation, protocol era, transport
    - The surface of record (installed binary / card / specs) and the date of the probe the doc rests on
    - Example:
    ```markdown
    # Capability doc — torori

    - **Server:** torori 1.0.2 (`io.github.NTRanch/torori`)
    - **Implementation:** rmcp
    - **Protocol era:** 2026-07-28
    - **Transport:** stdio
    - **Profile:** full — `/opt/torori/bin/torori --profile full` (19 tools)
    - **Surface of record:** the installed server at `/opt/torori/bin/torori` (probe date 2026-12-11)
    ```
  - **1. Instructions**
    - The server's `instructions` string, drafted to the surveyed pattern (see the fleet instructions survey)
    - First line ≤ 250 chars carrying the key rule (some clients show only the first 250 chars of a deferred server's first line)
    - Call rules paired with skip rules
    - Failure behaviour stated
    - Total ≤ 2,048 chars (the known client truncation ceiling)
    - The doc prints the string verbatim and its two counts
    - Example (excerpt — the string as entered, first and last lines shown):
    ```json
    "instructions": "Start with torori_status, then search before you act: torori_catalogue_search / torori_library_search / torori_voice_list first — never fetch, ingest, generate, or render for something the catalogue already holds.\n…\nUse slugs, (pack, file) pairs, bundle ids, and asset_ids exactly as search/list tools return them. If one does not resolve, search again; never invent or approximate an id."
    ```
  - **2. Capability declarations**
    - Field by field, alphabetical (completions, experimental, extensions, logging, prompts, resources, tools)
    - Current declaration (from a live discover/probe or the code)
    - Recommended declaration
    - The behaviour that backs it — or why it stays undeclared
    - No recommended declaration without the behaviour that backs it
    - Example (one field, entered as torori enters it):
    ```json
    "resources": {}
    ```
    - Example (the field's doc entry):
    ```markdown
    - **Current:** declared `{}`
    - **Recommended:** keep `{}`
    - **Why:** `list_resources` returns exactly one resource and `read_resource` renders it from live state; no `subscribe` (no update notifications exist) and no `listChanged` (the list is static per build).
    ```
  - **3. Per-tool annotations**
    - A table over *every* tool from a live `tools/list`
    - The four hints (readOnly, destructive, idempotent, openWorld)
    - Current value (or "unset → spec default") and recommended value
    - Each justified by what the tool does in code
    - The meaning of each hint, with its spec citation
    - Example (one tool's row, and the profile it comes from):
    ```markdown
    | torori_catalogue_search | T | F | T | F | Search catalogue entries by text, kind, and status; server-computed total. |
    ```
    ```json
    "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
    ```
  - **4. Completions candidates**
    - Which prompt arguments / resource-template variables should complete, and from which server-held set
    - If no surface exists where completions apply, the doc says so plainly, with the evidence
    - Example (the exchange a candidate would serve):
    ```json
    → { "method": "completion/complete",
        "params": {
          "ref": { "type": "ref/prompt", "name": "recall" },
          "argument": { "name": "note", "value": "dec" } } }

    ← { "result": { "completion": {
          "values": ["decisions.md", "december-walk.md"],
          "total": 2, "hasMore": false } } }
    ```
    - Example (the no-surface verdict, as torori's doc states it):
    ```markdown
    - **Verdict: none.** Live probes return `-32601` for `prompts/list` and `resources/templates/list`, and the single resource is a fixed URI with no template variables — there is no argument surface a `completion/complete` handler could serve.
    ```
  - **5. Structured-output candidates**
    - Which tools should declare `outputSchema` and return `structuredContent` (schema shape sketched for the top candidates)
    - Which stay text, and why
    - Example (one candidate's declaration):
    ```json
    "outputSchema": { "type": "object", "properties": { "bundle_id": { "type": "string" }, "valid": { "type": "boolean" }, "content_hash": { "type": "string" } }, "required": ["bundle_id", "valid", "content_hash"] }
    ```
  - **6. Gaps summary**
    - The delta between current and recommended, ordered by value
    - The implementation backlog this doc creates
    - Example (one gap entry):
    ```markdown
    - **1. No `instructions`.**
      - The highest-leverage gap: every client session currently meets torori as a bare tool list.
      - Fix: set the §1 string in `get_info`. One string, no surface change.
    ```

---

## 1. Instructions

- **Current state: WIRED on branch `pax/torori-mcp-features-20261211` (2026-12-11).**
  - The §1 draft below is entered verbatim as `INSTRUCTIONS` in `src/server.rs` and set in `get_info`; a live probe of the branch build (full profile) returns it in `server/discover` — 1,619 chars, first line 213 chars, verified.
  - At the installed server of record (`9e9cc62`) there were none: a live `server/discover` returned `supportedVersions`, `capabilities`, and `serverInfo` — no `instructions`, and `get_info` set none.
- **Counts:** 1,619 chars total; first line 213 chars.
- **Cite:** [MCP schema — `instructions` on the discover/initialize result](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter:**

```json
"instructions": "Start with torori_status, then search before you act: torori_catalogue_search / torori_library_search / torori_voice_list first — never fetch, ingest, generate, or render for something the catalogue already holds.\nTorori is the NTRanch sound MCP (full profile, 19 tools): the sound catalogue, the OpenNSFW library lane, cue bundles and TriggerPair validation, the VoiceIdentity registry, deterministic DSP SFX, and Route C composition assembly. It returns file refs and QC metrics only — nothing is ever played (the silence rule); the Owner's ear is the only admission gate.\nFetch only CLEARED library rows with torori_library_fetch (one file, attribution appended in the same call). UNDETERMINED is never rounded up to CLEARED, and NOT CLEARED always refuses — do not route around a licence refusal.\nValidate before you ingest: torori_bundle_validate before torori_bundle_ingest, torori_pair_validate before shipping a pair. Unvalidated bundles are invisible to generation tools.\nLeave GENERATED only with an ear_verdict {verdict, admitted_by}; generated voice takes stay UNGRADED until the Owner's ear admits them. Provenance class is never overwritten.\nIf the task is not about sounds, voices, cues, or this catalogue, do not call torori at all.\nRead every refusal by its code in the {\"error\":{\"code\",\"message\"}} payload and stop: a refusal is the gate working, not an error to retry around. A timeout arrives the same way with code \"timeout\".\nUse slugs, (pack, file) pairs, bundle ids, and asset_ids exactly as search/list tools return them. If one does not resolve, search again; never invent or approximate an id."
```

- **Drafting notes** — each rule forced by the live surface or the tool definitions:
  - The search-first order is the surface's own shape: every lane has a search/list read (`torori_catalogue_search`, `torori_library_search`, `torori_voice_list`, `torori_bundle_list`, `torori_pair_list`) beside its writes.
  - The licence wording is `torori_library_fetch`'s and `torori_library_ingest`'s own contract: CLEARED only, UNDETERMINED never rounded up, NC/ND → NOT CLEARED.
  - The ear-verdict rule is `torori_catalogue_transition`'s schema: leaving GENERATED requires `ear_verdict {verdict, admitted_by}`.
  - The silence rule is `torori_voice_generate`'s contract ("nothing is played") and `torori_status`'s reported posture.
  - The refusal shape is `src/server.rs`'s module contract: domain failures return as `isError` results carrying `{"error":{"code","message"}}`; a per-tool timeout is an `isError` result with code `timeout`.
- **DRAFT ONLY:** the string above is a draft for an Owner-approved code change; this doc does not set it.

## 2. Capability declarations

- **Source:** the live `server/discover` result (installed server, full profile, 2026-12-11).
- **Current declarations, as returned:**

```json
"capabilities": {
  "extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } },
  "resources": {},
  "tools": {}
}
```

- **Net:**
  - The declared set is already honest.
  - The only capability-class gaps are the missing `instructions` (§1) and the `-32601` answers to `prompts/list` / `resources/templates/list` (§6 gap 3) — neither lives inside this object.

### completions

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - No surface exists for completions to attach to: live `prompts/list` and `resources/templates/list` return `-32601` (see §4).
  - Declaring it would promise a handler with nothing to complete.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (only if a surface existed — torori enters nothing):

```json
"completions": {}
```

### experimental

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server offers no experimental, non-standard capability.
  - Everything it does is in the era's core surface or the one declared extension.
- **Cite:** [MCP schema — `experimental` capability map](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter** (torori enters nothing):

```json
"experimental": {}
```

### extensions

- **Current:** `io.modelcontextprotocol/ui` with `mimeTypes: ["text/html;profile=mcp-app"]`
- **Recommended:** keep, unchanged
- **Why:**
  - Backed in code: `src/app.rs` serves the sound-catalogue board as the `ui://torori/sound-catalogue` resource.
  - `torori_catalogue_stats`' tool definition carries the `_meta.ui.resourceUri` link — verified live in `tools/list`.
  - Verified live: the resource is in `resources/list` with an empty-domain CSP `_meta.ui` block.
- **Cite:** [MCP — Extensions overview](https://modelcontextprotocol.io/extensions/overview)
- **What you enter:**

```json
"extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } }
```

### logging

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server emits no `notifications/message`; the probe captured no stderr output at all.
  - Logging is also deprecated in the 2026-07-28 era.
  - Nothing to declare.
- **Cite:** [MCP — Logging](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/logging)
- **What you enter** (torori enters nothing):

```json
"logging": {}
```

### prompts

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server defines no prompts, and its handler does not implement `list_prompts` — live `prompts/list` returns `-32601 method not found` rather than an empty list (see §6 gap 3 for the answer-shape fix, which is separate from declaring the capability).
  - Its guidance to callers belongs in `instructions` (§1), not in prompt templates it does not have.
- **Cite:** [MCP — Prompts](https://modelcontextprotocol.io/specification/2026-07-28/server/prompts)
- **What you enter** (torori enters nothing):

```json
"prompts": { "listChanged": false }
```

### resources

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: `list_resources` returns exactly one resource (the Apps board, `ui://torori/sound-catalogue`) and `read_resource` renders it from live state at read time (`src/server.rs`); any other URI is an `invalid_params` refusal.
  - No `subscribe` — no resource-update notifications exist.
  - No `listChanged` — the list is one static entry per build; both flags correctly absent.
- **Cite:** [MCP — Resources](https://modelcontextprotocol.io/specification/2026-07-28/server/resources)
- **What you enter:**

```json
"resources": {}
```

### tools

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: 19 tools served under `--profile full` from compiled-in definitions (`tool_specs()` / `served_specs(profile)` in `src/server.rs`); the served subset is profile-scoped per launch (D-934), so the declaration is per-process accurate.
  - No `listChanged` — the tool list cannot change within a process, so the flag's absence is accurate.
- **Cite:** [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter:**

```json
"tools": {}
```

## 3. Per-tool annotations

- **Source:** live `tools/list` against the installed server, full profile — **19 tools**, and every one carries all four hints explicitly; torori sets annotations from birth.
- **In source:** three profiles in `src/server.rs` (`ToolSpec` access fields), applied via `tool_definitions()`:
  - `READ` = readOnly T / destructive F / idempotent T
  - `WRITE` = F / F / F
  - `WRITE_IDEMPOTENT` = F / F / T
  - `openWorldHint` is hardcoded `false` for every tool in `tool_definitions()`.
- **Defaults:** "spec default" never applies, because nothing is unset.
- **Cite:** [MCP — Tools (annotations)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter — the read profile:**

```json
"annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What you enter — the write profile:**

```json
"annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false }
```

- **What you enter — the idempotent-write profile:**

```json
"annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What each hint means** (spec wording, [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)):
  - **`readOnlyHint`** — if true, the tool does not modify its environment.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`destructiveHint`** — if true, the tool may perform destructive updates to its environment; if false, the tool performs only additive updates.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`idempotentHint`** — if true, calling the tool repeatedly with the same arguments will have no additional effect on its environment.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`openWorldHint`** — if true, the tool may interact with an "open world" of external entities; if false, the tool's domain of interaction is closed.
    - The schema's own example: the world of a web search tool is open, whereas that of a memory tool is not.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **Standing caveat (the schema's own note):** all annotation properties are *hints* — they are not guaranteed to faithfully describe tool behaviour, and clients should never make tool-use decisions based on annotations received from untrusted servers.
    - Cite: [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

### Reads

- **Verdict:** the current profile is correct for all twelve; no change recommended.
- **Why:** each is a pure read or a pure recompute over server-held state, with no side effects — so readOnly T, destructive F, idempotent T, openWorld F is exact.
  - The two that look like writes are verified pure in source:
    - `torori_bundle_validate` runs the ingest battery "without ingesting" and returns a verdict value (`src/bundles.rs` `validate_tool`).
    - `torori_voice_qc` recomputes the QC record in memory from the stored WAV and manifest and returns it; it writes nothing back (`src/voice.rs` `voice_qc`).

| Tool | readOnly | destructive | idempotent | openWorld | Justification (from the tool definitions) |
|---|---|---|---|---|---|
| torori_status | T | F | T | F | Server version, server-computed counts, lane states, silence-rule posture. |
| torori_catalogue_search | T | F | T | F | Search catalogue entries by text, kind, and status; bounded, paginated, server-computed total. |
| torori_catalogue_get | T | F | T | F | One catalogue entry by slug, in full. |
| torori_catalogue_stats | T | F | T | F | Server-computed catalogue counts; also the Apps board's backing tool (the `_meta.ui` link is not an annotation concern). |
| torori_library_search | T | F | T | F | Search the library INDEX by text, pack, and licence state; bounded, paginated. |
| torori_library_manifest | T | F | T | F | One project's attribution manifest; bounded, paginated. |
| torori_bundle_validate | T | F | T | F | Full ingest battery over a bundle directory without ingesting; first failure refuses. |
| torori_bundle_list | T | F | T | F | Ingested bundles with ids, hashes, counts; bounded, paginated. |
| torori_pair_validate | T | F | T | F | GAP5 V1–V8 battery over one caller-supplied TriggerPair; returns armed_grade + violations, stores nothing. |
| torori_pair_list | T | F | T | F | Every pair visible to the server; bounded, paginated. |
| torori_voice_list | T | F | T | F | VoiceIdentity registry records and lock states; bounded, paginated. |
| torori_voice_qc | T | F | T | F | Recomputes a stored asset's QC record and manifest completeness in memory; verified pure in `src/voice.rs`. |

### Writes

- **Verdict:** the current profiles are correct for all seven; no change recommended.
- **Why:** every write is additive or governed-state-changing without deleting or overwriting stored data — no tool on this surface deletes or overwrites an existing record, so destructive F is exact throughout (contrast servers whose remove/replace tools need T).

| Tool | readOnly | destructive | idempotent | openWorld | Justification |
|---|---|---|---|---|---|
| torori_catalogue_transition | F | F | F | F | Governed status change on one entry plus overlay save; provenance class is never overwritten and no content is deleted. Not idempotent as annotated — the transition's preconditions (GENERATED exit requires an ear verdict) make a blind repeat a different, refusing call. Keep current. |
| torori_library_fetch | F | F | F | F | Additive: copies ONE CLEARED file into project staging and appends its attribution entry in the same operation. Keep current. |
| torori_library_ingest | F | F | **T** | F | Indexes a capture tree; idempotent per (pack, file) by its own contract. Keep current. |
| torori_bundle_ingest | F | F | **T** | F | Quarantine-copy, validate, promote; idempotent on content hash, partial ingest never happens. Keep current. |
| torori_voice_generate | F | F | F | F | Creates new voice takes with per-take §5.2 manifests; each call is a new generation, never a repeat of the last. Keep current. |
| torori_sfx_render | F | F | F | F | Renders one deterministic DSP instrument to a new 48 kHz master WAV with manifest. Keep current. |
| torori_comp_assemble | F | F | F | F | Route C assembly producing a new comp; a NO-SHIP verdict returns the untreated comp rather than modifying inputs. Keep current. |

- **openWorld F is correct for all 19:** torori interacts only with its own catalogue, library index, bundle store, voice registry, and project staging — never with an external or open set of entities. The one network-adjacent lane (Qwen3-TTS voice generation) is a pinned local weights route, not an open world.

## 4. Completions candidates

- **Verdict: none — plainly, with the evidence.**
- **Why:**
  - Completions attach to prompt arguments and resource-template variables.
  - Live probes of the installed server return `-32601 method not found` for both `prompts/list` and `resources/templates/list`.
  - The single resource is a fixed URI (`ui://torori/sound-catalogue`) with no template variables.
  - There is no argument surface a `completion/complete` handler could serve, so the `completions` capability stays undeclared (§2).
- **The near-misses worth recording:**
  - `torori_catalogue_get`'s `slug` and `torori_library_fetch`'s `(pack, file)` are chosen from server-held sets (returned by `torori_catalogue_search` / `torori_library_search`), which *look* like completions candidates.
  - But completions do not apply to tool arguments — only to prompt arguments and resource-template variables.
  - If torori ever grows prompts (e.g. a "find a sound" prompt taking a query argument), that argument becomes the first real candidate, completing from the catalogue index.
  - Until then: nothing to build.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (the exchange shape, for when a surface exists — torori serves none today):

```json
→ { "method": "completion/complete",
    "params": {
      "ref": { "type": "ref/prompt", "name": "find-sound" },
      "argument": { "name": "query", "value": "ind" } } }

← { "result": { "completion": {
      "values": ["induction-deep", "induction-light"],
      "total": 2, "hasMore": false } } }
```

## 5. Structured-output candidates

- **Status: WIRED on branch `pax/torori-mcp-features-20261211` (2026-12-11)** — `text_result()` now sets `structured_content` on success results (error results stay text-only, per below), `output_schema()` in `src/server.rs` declares a per-tool `outputSchema` pinned from each handler's actual return, and a live probe verifies 19/19 tools declaring `outputSchema` and calls returning `structuredContent` equal to the text payload. One pin corrected against source: `torori_pair_validate`'s `armed_grade` is a **boolean** (`pairs::violations_json`: `violations.is_empty()`), not the string sketched in Candidate 4 below.
- **The finding was the plain form of the gap (at `9e9cc62`):**
  - No tool returned `structuredContent`, and none declared an `outputSchema`.
  - Every handler already produces a structured `serde_json::Value` — `dispatch()` in `src/server.rs` returns `Result<Value, TororiError>` for all 19 tools.
  - The wrapper then discards the shape: `text_result()` serializes the Value into a single text content block (`CallToolResult::success(vec![ContentBlock::text(value.to_string())])`), with no `structured_content` set.
  - Failures are `isError` results carrying the typed `{"error":{"code","message"}}` payload as text — by design, and correctly so.
- **Recommendation:** set `structured_content = Some(value)` alongside the text in `text_result()`/`ok()`, and declare `outputSchema` per tool — the payload discipline already exists; only the emission and declaration are missing.
- **Cite:** [MCP — Tools (`outputSchema` / `structuredContent`)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

- **Candidate 1 — torori_status** (the first call every session should make; §1)
  - Leading fields per the tool definition; full set to be pinned from `TororiState::status()` at implementation time.
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "version": { "type": "string" }, "catalogue": { "type": "object" }, "library": { "type": "object" }, "bundles": { "type": "object" }, "voices": { "type": "object" } } }
```

- **Candidate 2 — torori_catalogue_search / torori_library_search** (the query surfaces every caller uses before any write)
  - Bounded, paginated envelopes with server-computed totals, per the tool definitions.
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "total": { "type": "integer" }, "offset": { "type": "integer" }, "results": { "type": "array", "items": { "type": "object" } } }, "required": ["total", "results"] }
```

- **Candidate 3 — torori_bundle_validate** (the verdict shape is observed in source, `src/bundles.rs` `validate_tool`)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "bundle_id": { "type": "string" }, "valid": { "type": "boolean" }, "content_hash": { "type": "string" }, "cues": { "type": "integer" } }, "required": ["bundle_id", "valid", "content_hash"] }
```

- **Candidate 4 — torori_pair_validate** (the verdict is the caller's ship gate)
  - Shape per the tool definition's contract (`armed_grade` + `violations`).
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "armed_grade": { "type": "string" }, "violations": { "type": "array", "items": { "type": "object" } } }, "required": ["armed_grade", "violations"] }
```

- **Candidate 5 — torori_voice_generate / torori_sfx_render** (the receipts are file refs + manifest + QC metrics)
  - Shape per the tool definitions: file refs and §5.3 QC metrics only, each take/render with a complete §5.2 manifest.
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "asset_id": { "type": "string" }, "file": { "type": "string" }, "manifest": { "type": "object" }, "qc": { "type": "object" } } }
```

- **The remaining tools** (catalogue_get/stats/transition, library_fetch/manifest/ingest, bundle_ingest/list, pair_list, voice_list/qc, comp_assemble):
  - Follow the same pattern at lower urgency — declare once each shape is pinned from its handler's return value.
- **What stays text: error results, deliberately.**
  - A refusal is a typed payload with a code (`{"error":{"code","message"}}`) that callers already parse by name.
  - Forcing it into a schema would spend the fleet's schema budget where no client needs machine shape beyond the code.
  - The `isError` flag already carries the machine-readable part.

## 6. Gaps summary — the backlog this doc creates, ordered by value

- **1. No `instructions`. — RESOLVED on `pax/torori-mcp-features-20261211` (2026-12-11).**
  - The highest-leverage gap: every client session met torori as a bare tool list, and its non-obvious rules (search-first, CLEARED-only fetch, validate-before-ingest, the ear-verdict gate, the silence rule, refusal semantics) are exactly what the field exists to carry.
  - Fix applied: the §1 string is set in `get_info` (verified live, §1).
- **2. `structuredContent` on 0 of 19 tools and `outputSchema` declared on 0 of 19, while every handler already returns a structured `Value`. — RESOLVED on the same branch.**
  - The shape existed at `dispatch()` and was thrown away by `text_result()`, so every client had to re-parse text to consume counts, verdicts, and receipts as data.
  - Fix applied: `structured_content` emitted in the one wrapper (success only) and per-tool schemas pinned from handler returns and declared (§5).
- **3. `prompts/list` and `resources/templates/list` answer `-32601 method not found` instead of empty lists. — RESOLVED on the same branch.**
  - The capabilities are correctly undeclared, but a client that probed anyway got a protocol error where peer servers (e.g. bloch) return `[]` — enough to make a strict client treat the server as malformed rather than prompt-less.
  - Fix applied: the era guard forwards both methods and the handler returns empty lists (the -32601 came from the guard's allowlist, not the SDK, whose defaults already answer empty); verified live.
- **4. DIVERGENCE — the installed surface does not exist on local `main`.**
  - The installed 1.0.2 was generated from `9e9cc62`, which sits on `origin/main` and `pax/landing-torori-live4-final` but is NOT an ancestor of local `main` (`cdafbbc`).
  - Local `main` lacks `src/app.rs` entirely: a rebuild from it silently drops the extensions declaration, the board resource, and the `torori_catalogue_stats` `_meta.ui` link while the card and specs keep advertising them.
  - Fix: land the `9e9cc62` lineage on `main` (an Owner act), then re-verify this doc against the rebuilt binary.
- **5. The full surface exists only under the card's exact launch — a bare launch silently serves 5 of 19 tools.**
  - Verified live: no `--profile` → the core profile's 5 catalogue tools only; `--profile full` → all 19. Nothing in discover or the tool list tells a bare-launched client that 14 tools are missing.
  - The card invocation is correct, so this bites only hand-rolled client configs — but when it bites, it bites silently.
  - Fix: none in the server (profile scoping is deliberate, D-934); the mitigation is documentary — §1's string names the full profile, and client configs must copy the card invocation exactly.
- **Everything else probed needs no work:**
  - The capability declarations
  - The extensions declaration and its board resource
  - All 19 tools' annotations (the fleet's cleanest annotation surface probed in this rollout alongside bloch's)
  - The absence of completions and prompts as capabilities
