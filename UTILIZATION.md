# Utilization — torori 1.0.0 (D-116 consumer-session evidence)

Two real scripted stdio sessions run against the built 1.0.0
binary on primo (2026-10-28), modern era only (2026-07-28):
sessions open with `server/discover`, every request carries
its protocol version in `_meta`. Both sessions are silent —
files and metrics only; no audio was played anywhere (the
audio silence rule). Full machine transcripts were captured
at session time; the frames below are those transcripts
(tools/list is summarized to names + annotations; every other
frame is verbatim, long text payloads trimmed at 1,200
characters and marked by their length in the raw capture).

## Session A — MCP-Inspector-style (discover, list, representative calls)

Driven the way the MCP Inspector drives a server: open,
discover the surface, call representative tools. The legacy
`initialize` probe is the Inspector CLI's known shape against
a modern-only server — the designed `-32022` refusal is the
expected answer (fleet-known CLI limitation, recorded at T0),
and the same session continues serving modern frames after it.

Verdicts: discover advertises exactly `2026-07-28` and
serverInfo `torori 1.0.0`; tools/list returns the 19 tools;
`torori_status` reports 114 catalogue entries, 14 pairs, 0
voice identities (the registry ships empty by design);
catalogue stats reproduce the build record exactly (Kink 57 /
Act 34 / Reaction 23; GAP 63 / PLANNED 40 / MEASURED-ONLY 7 /
HAVE-LIBRARY 4); an unknown tool is refused as a protocol
error `-32602`.

### server/discover (modern session open)
Request: `{"id": 1, "jsonrpc": "2.0", "method": "server/discover", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "inspector-style", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"resultType": "complete", "supportedVersions": ["2026-07-28"], "capabilities": {"tools": {}}, "ttlMs": 0, "cacheScope": "private", "_meta": {"io.modelcontextprotocol/serverInfo": {"name": "torori", "version": "1.0.0"}}}`

### legacy initialize probe (Inspector CLI shape) — designed refusal
Request: `{"id": 90, "jsonrpc": "2.0", "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "mcp-inspector-cli", "version": "0"}}}`
Response: `{"error":{"code":-32022,"data":{"requested":"2025-06-18","supported":["2026-07-28"]},"message":"Unsupported protocol version"},"id":90,"jsonrpc":"2.0"}`

### tools/list
Request: `{"id": 3, "jsonrpc": "2.0", "method": "tools/list", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "inspector-style", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: 19 tools — torori_status (readOnly=True, idempotent=True), torori_catalogue_search (readOnly=True, idempotent=True), torori_catalogue_get (readOnly=True, idempotent=True), torori_catalogue_stats (readOnly=True, idempotent=True), torori_catalogue_transition (readOnly=False, idempotent=False), torori_library_search (readOnly=True, idempotent=True), torori_library_fetch (readOnly=False, idempotent=False), torori_library_manifest (readOnly=True, idempotent=True), torori_library_ingest (readOnly=False, idempotent=True), torori_bundle_validate (readOnly=True, idempotent=True), torori_bundle_ingest (readOnly=False, idempotent=True), torori_bundle_list (readOnly=True, idempotent=True), torori_pair_validate (readOnly=True, idempotent=True), torori_pair_list (readOnly=True, idempotent=True), torori_voice_list (readOnly=True, idempotent=True), torori_voice_generate (readOnly=False, idempotent=False), torori_sfx_render (readOnly=False, idempotent=False), torori_comp_assemble (readOnly=False, idempotent=False), torori_voice_qc (readOnly=True, idempotent=True). (Full schemas on the wire; payload measured 2,454 tokens at T6 against the 2,500 cap — see EFLO.md.)

### tools/call torori_status
Request: `{"id": 4, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_status", "arguments": {}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "inspector-style", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"counts":{"bundles_ingested":0,"catalogue_entries":114,"library_rows":0,"pairs":14,"voice_identities":0},"lanes":{"dsp_sfx":"available","qwen_tts":"driver-unconfigured","route_c_comp":"available"},"name":"torori","protocol":"2026-07-28","silence_rule":"enforced: no playback path exists in this codebase; outputs are files + metrics only","version":"1.0.0"}`

### tools/call torori_catalogue_stats
Request: `{"id": 5, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_catalogue_stats", "arguments": {}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "inspector-style", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"by_kind":{"ACT":34,"KINK":57,"REACTION":23},"by_status":{"GAP":63,"HAVE-LIBRARY":4,"MEASURED-ONLY":7,"PLANNED":40},"total":114,"with_form":8,"with_pair":8}`

### tools/call torori_catalogue_search kind=REACTION limit=3
Request: `{"id": 6, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_catalogue_search", "arguments": {"kind": "REACTION", "limit": 3}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "inspector-style", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"items":[{"assets":"recovery breath loops at 2–3 decay grades, soft hums, trailing fragments bank.","brief":null,"coupling":"terminal phase of every arc; owned by the phase machine (RUNTIME §4.1).","description":"Post-climax physiological settle: decelerating breath, softening vocal register, graded recovery fragments rather than silence.","ear_admission":null,"form":null,"generated":null,"kind":"REACTION","origin_status":null,"pair":null,"slug":"reaction-afterglow-recovery","source":"PERFORMANCE.md §5.1/§5.3 (recovery graded as distinct states).","status":"PLANNED","status_note":null,"title":"Afterglow / recovery"},{"assets":"the peak vocal register (see Climax / orgasm event) — the face and the peak voice are one coupled state, never shipped separately.","brief":null,"coupling":"fires at threshold crossing; pairs with Eye roll at climax and Trembling.","description":"Peak facial state: half-lidded upturned eyes, open mouth, luminous heart pupils; the estate's named climax-expression standard.","ear_admission":null,"form":null,"generated":null,"kind":"REACTION","origin_status":null,"pair":null,"slug":"reaction-ahegao-torogao-face","source":"STUDY.md (post 9228588 = the named aheg`

### tools/call torori_pair_list limit=3
Request: `{"id": 7, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_pair_list", "arguments": {"limit": 3}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "inspector-style", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"items":[{"consumer_class":"Fiction","cue_kind":"Snap","cue_sha256":"241e25052cba6dded37d22a8058aa20db87b47ed57c6ee1c446b4dcb89e7d616","origin":"data/pairs","pair_id":"pair.torori.kit.drop-snap","program_id":"torori.kit","release":"embedded","subject_form":"Single"},{"consumer_class":"Fiction","cue_kind":"SpokenPhrase","cue_sha256":"3c023bde3be50c8cd835817e3fc7b37fa9a052dd61e337a28dcb6a2221e80815","origin":"data/pairs","pair_id":"pair.torori.kit.hypnosis-frame","program_id":"torori.kit","release":"shared:release.torori.kit.reset","subject_form":"Single"},{"consumer_class":"Fiction","cue_kind":"SpokenWord","cue_sha256":"1c17ae0a5e938cc885953dd5bee5070a4211ebb7702cbd0965731d2f5e6abb11","origin":"data/pairs","pair_id":"pair.torori.kit.countdown","program_id":"torori.kit","release":"shared:release.torori.kit.reset","subject_form":"Single"}],"limit":3,"offset":0,"returned":3,"total":14,"truncated":true}`

### tools/call torori_voice_list (registry ships empty by design)
Request: `{"id": 8, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_voice_list", "arguments": {}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "inspector-style", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"items":[],"limit":50,"offset":0,"returned":0,"total":0,"truncated":false}`

### tools/call unknown tool (typed protocol refusal)
Request: `{"id": 9, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_nope", "arguments": {}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "inspector-style", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"code": -32602, "message": "unknown tool: torori_nope"}`

## Session B — game-shaped production session (cue-bundle flow + SFX)

The flow a game drives at production time: look up the cue
need in the catalogue, take a producer's cue bundle through
validate → ingest → list, and render a deterministic SFX cue.
The bundle is the T3 neemu-shaped fixture shape (one cue,
conditioning-v1 record, one WAV asset with a complete §5.2
manifest), produced for this session with torori's own types;
the server ran against a game-shaped data tree (shipped data
plus one anchored fixture VoiceIdentity).

Verdicts: validate returns `valid: true` (content hash
`3f3fef9a…`); ingest promotes the bundle; a second ingest of
the same bundle answers `idempotent: true` with the same
content hash and stored dir; bundle_list shows the ingested
bundle; two `torori_sfx_render` calls with identical
parameters (impact, seed 7, 0.5 s, BIT-EXACT) return the same
asset id (`sfx.impact-ef234d29-7`) with identical QC metrics —
the determinism contract observed at the wire; closing status
shows `bundles_ingested: 1` and version 1.0.0. The voice lane
reports `driver-unconfigured` in this environment, so no
voice generation was attempted in these sessions — recorded,
not worked around.

### server/discover
Request: `{"id": 1, "jsonrpc": "2.0", "method": "server/discover", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "game-production", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"resultType": "complete", "supportedVersions": ["2026-07-28"], "capabilities": {"tools": {}}, "ttlMs": 0, "cacheScope": "private", "_meta": {"io.modelcontextprotocol/serverInfo": {"name": "torori", "version": "1.0.0"}}}`

### game looks up its cue need: torori_catalogue_search query=breath limit=2
Request: `{"id": 2, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_catalogue_search", "arguments": {"query": "breath", "limit": 2}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "game-production", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"items":[{"assets":"recovery breath loops at 2–3 decay grades, soft hums, trailing fragments bank.","brief":null,"coupling":"terminal phase of every arc; owned by the phase machine (RUNTIME §4.1).","description":"Post-climax physiological settle: decelerating breath, softening vocal register, graded recovery fragments rather than silence.","ear_admission":null,"form":null,"generated":null,"kind":"REACTION","origin_status":null,"pair":null,"slug":"reaction-afterglow-recovery","source":"PERFORMANCE.md §5.1/§5.3 (recovery graded as distinct states).","status":"PLANNED","status_note":null,"title":"Afterglow / recovery"},{"assets":"clean single-cycle breath loops (loopable, noise-free), heavy-breath grades 1–3, breath-rate as a continuous parameter slaved to the reservoir integrator (RUNTIME §9.2.2).","brief":null,"coupling":"underlies every vocal entry; breath brackets are the splice-hiding points for comping (PERFORMANCE AC-3).","description":"The breath layer as a first-class signal: paced cycles under induction, heavy cycles under effort/arousal.","ear_admission":null,"form":null,"generated":null,"kind":"REACTION","origin_status":null,"pair":null,"slug":"reaction-breathing-paced-an`

### torori_bundle_validate on the producer bundle (no ingest)
Request: `{"id": 3, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_bundle_validate", "arguments": {"bundle_dir": "/tmp/game-session/bundle-src"}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "game-production", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"assets":1,"bundle_id":"bundle.fixture.neemu-shaped","content_hash":"3f3fef9af55b6f65987c197cf9f454057f4477f3af12039b5d79fcf92f4156a1","cues":1,"pairs":0,"valid":true}`

### torori_bundle_ingest (quarantine -> validate -> promote)
Request: `{"id": 4, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_bundle_ingest", "arguments": {"bundle_dir": "/tmp/game-session/bundle-src"}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "game-production", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"bundle_id":"bundle.fixture.neemu-shaped","content_hash":"3f3fef9af55b6f65987c197cf9f454057f4477f3af12039b5d79fcf92f4156a1","cues":1,"idempotent":false,"pairs":0,"stored_dir":"/tmp/game-session/state/bundles/ingested/bundle.fixture.neemu-shaped@3f3fef9af55b"}`

### torori_bundle_ingest again (idempotent on content hash)
Request: `{"id": 5, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_bundle_ingest", "arguments": {"bundle_dir": "/tmp/game-session/bundle-src"}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "game-production", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"bundle_id":"bundle.fixture.neemu-shaped","content_hash":"3f3fef9af55b6f65987c197cf9f454057f4477f3af12039b5d79fcf92f4156a1","cues":1,"idempotent":true,"pairs":0,"stored_dir":"/tmp/game-session/state/bundles/ingested/bundle.fixture.neemu-shaped@3f3fef9af55b"}`

### torori_bundle_list
Request: `{"id": 6, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_bundle_list", "arguments": {}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "game-production", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"items":[{"bundle_id":"bundle.fixture.neemu-shaped","content_hash":"3f3fef9af55b6f65987c197cf9f454057f4477f3af12039b5d79fcf92f4156a1","cues":1,"pairs":0,"producer":"neemu-fixture@0.0.0+test","stored_dir":"/tmp/game-session/state/bundles/ingested/bundle.fixture.neemu-shaped@3f3fef9af55b"}],"limit":50,"offset":0,"returned":1,"total":1,"truncated":false}`

### torori_sfx_render impact seed=7 (deterministic DSP, file+metrics only)
Request: `{"id": 7, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_sfx_render", "arguments": {"instrument": "impact", "seed": 7, "duration_sec": 0.5, "determinism_class": "BIT-EXACT"}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "game-production", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"asset_id":"sfx.impact-ef234d29-7","determinism_class":"BIT-EXACT","file":"/tmp/game-session/state/assets/sfx.impact-ef234d29-7/render.wav","qc":{"breath_bracket":null,"channels":1,"clipped_samples":0,"crest_factor_db":14.636,"dc_offset":-0.0,"duration_delta_sec":0.0,"duration_sec":0.5,"envelope_dynamic_range_db":12.318,"f0_median_hz":59.85,"f0_range_semitones":19.346,"f0_track_stability":0.833,"floor_flatness":0.0,"lufs_integrated_est":-20.519,"noise_floor_dbfs":-31.999,"onset_offset_ms":null,"sample_rate":48000,"true_peak_dbtp_est":-4.779,"voiced_fraction":0.625,"zero_run_max_ms":0.0},"sha256":"ef234d29b0b6f5fe926d391d69a1cb6a509f82f6e0c3b1d5b5d72d1e5c32fdc1"}`

### torori_sfx_render impact seed=7 again (bit-exact determinism check)
Request: `{"id": 8, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_sfx_render", "arguments": {"instrument": "impact", "seed": 7, "duration_sec": 0.5, "determinism_class": "BIT-EXACT"}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "game-production", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"asset_id":"sfx.impact-ef234d29-7","determinism_class":"BIT-EXACT","file":"/tmp/game-session/state/assets/sfx.impact-ef234d29-7/render.wav","qc":{"breath_bracket":null,"channels":1,"clipped_samples":0,"crest_factor_db":14.636,"dc_offset":-0.0,"duration_delta_sec":0.0,"duration_sec":0.5,"envelope_dynamic_range_db":12.318,"f0_median_hz":59.85,"f0_range_semitones":19.346,"f0_track_stability":0.833,"floor_flatness":0.0,"lufs_integrated_est":-20.519,"noise_floor_dbfs":-31.999,"onset_offset_ms":null,"sample_rate":48000,"true_peak_dbtp_est":-4.779,"voiced_fraction":0.625,"zero_run_max_ms":0.0},"sha256":"ef234d29b0b6f5fe926d391d69a1cb6a509f82f6e0c3b1d5b5d72d1e5c32fdc1"}`

### torori_status (post-ingest counts)
Request: `{"id": 9, "jsonrpc": "2.0", "method": "tools/call", "params": {"name": "torori_status", "arguments": {}, "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": {"name": "game-production", "version": "1.0.0"}, "io.modelcontextprotocol/clientCapabilities": {}}}}`
Response: `{"counts":{"bundles_ingested":1,"catalogue_entries":114,"library_rows":0,"pairs":14,"voice_identities":1},"lanes":{"dsp_sfx":"available","qwen_tts":"driver-unconfigured","route_c_comp":"available"},"name":"torori","protocol":"2026-07-28","silence_rule":"enforced: no playback path exists in this codebase; outputs are files + metrics only","version":"1.0.0"}`

## Failures and gaps

None in either session: every request was answered, no
request timed out, no refusal was unexpected. The two known
non-session items stand as recorded in COMPLIANCE.md: the
Inspector CLI's legacy-only open (designed refusal above)
and the unconfigured Qwen3-TTS driver in this environment.


## Library ingest — 2026-12-04 (OpenNSFW packs wired into the lane)

Owner commission, 2026-12-04 19:36 PT. Until this act the
library lane was built but empty: `torori_status` reported
`library_rows: 0` and every real pull ran by hand through the
skill + the packs' INDEX.tsv files. The lane's tree-walk
ingest (`torori_library_ingest`) keys licence state to
per-file `<file>.meta.json` sidecars, which the staged packs
do not carry — that route would have landed all 39,630 rows
UNDETERMINED. The missing mechanism was an INDEX importer:
the INDEX.tsv is the §5 catalogue of record and already
carries per-row sha256, duration, licence text and
attribution lines.

**Built:** `library::ingest_index_tsv` + the maintenance verb
`torori ingest-library-index --tree <pack-dir>` (the
backfill-voice-pack pattern: a CLI verb, not a new MCP tool;
the MCP surface is unchanged). The importer validates the
12-column §5 header exactly (a foreign schema is refused,
never guessed), classifies each row's licence text with the
same `classify_license` as the per-file route, and merges
per pack — re-ingest replaces that pack's rows and leaves
every other pack untouched. Three new unit tests cover
classification + attribution carriage, replace-per-pack
merge, and the foreign-header refusal; `cargo test --lib`
49/49, `cargo fmt` clean.

**Ingested** (into the live state root
`~/.local/share/torori`, catalog
`library/catalog.ron`):

- `opennsfw-va-wav/INDEX.tsv` — 7,681 rows read, 7,681
  imported, all CLEARED; 0 malformed, 0 duplicates, 0
  unparseable durations.
- `opennsfw-sfx/INDEX.tsv` — 31,949 rows read, 31,949
  imported, all CLEARED; same zero counts.
- **Total: 39,630 rows — the exact catalogue figure, zero
  delta.** Row classes worth naming: the VA index carries 97
  non-audio rows (.url credit files, .pkf peak files, script
  PDFs) — imported as catalogue rows, since they carry
  performer credit and licence and any pull is still governed
  by fetch's sha256 check; empty optional cells (VA intensity
  on 6,791 rows, tags on 1,223, category on 73, duration on
  the same 97; SFX intensity on all rows) are carried as
  None/empty per the schema, never invented.

**Verification** (scripted stdio sessions, files + metrics
only — the silence rule held; nothing was played):

- `torori_status` on the freshly built binary:
  `library_rows: 39630`. The **deployed** binary
  (`~/.local/bin/torori`, 2026-12-01 build) reads back the
  same 39,630 with no redeploy — the live workflow surface
  sees the rows through the shared state root.
- Search controls: `panting` in the Voice Pack → 57 hits;
  `boingo` in the SFX Pack → 10 hits; sampled rows CLEARED
  with their INDEX attribution lines intact.
- Fetch controls into project `ingest-control-20261204`
  (kept in the state root as the evidence): one VA clip
  (728Kaya [Kaya] panting) fetched with attribution
  `OpenNSFW Voice Pack (@OpenNSFWSP); performer: 728Kaya
  [Kaya]`, one SFX clip (Boingo Boingo - (1).wav) with
  `OpenNSFW SFX Pack (@OpenNSFWSP); contributor:
  LehornySFX3D`; both hash-verified against their INDEX
  sha256 by fetch itself. `torori_library_manifest` for the
  project reports exactly those 2 entries.
- Gate control: a synthetic sidecar-less scratch tree
  ingested via `torori_library_ingest` landed 1 row
  UNDETERMINED; its fetch was refused with
  `license_undetermined`; the control row was then removed
  by restoring the pre-control catalog snapshot, and the
  final read-back is again 39,630 rows with the control
  project's manifest still at 2 entries (a refused fetch
  writes nothing).

No bulk-export capability was added or exercised; the
staged audio trees were read, never copied or mirrored.

## Library ingest — 2026-12-05 (AudioElk Sex Schlop Vol 1)

Owner ruling, 2026-12-05 02:49 PT ("proceed with torori
ingest"), following the clean-room programme's game #20 census
of the pack (record:
`~/workspace/originals-cleanroom-programme-20261204/audioelk-lewd-library-sex-schlop-vol-1/RECORD.md`).

**Licence mechanism gap, closed first:** `classify_license`
recognized CC0/CC-BY/public-domain and the OpenNSFW pack terms
by name, but had no entry for the AudioElk Single User,
Collaborative License — the pack's rows would have landed
UNDETERMINED and fetch would have refused them, despite the
EULA granting royalty-free use in unlimited personal and
commercial projects (sync into games/film expressly included;
the library itself is not distributable — a no-repackaging bar
of the same class as the OpenNSFW terms). Commit `f147dcc`
(branch `pax/torori-audioelk-licence-20261205`) recognizes the
licence instrument by name (`AUDIOELK EULA`), not the brand
alone; NC/ND precedence unchanged; new test
`classification_recognizes_audioelk_eula` (verbatim row text
clears, brand-only mentions stay UNDETERMINED, `-NC` still NOT
CLEARED). Full suite green.

**Index:** the slug's staged INDEX.tsv (2026-11-05, 45 rows)
was verified cell-for-cell against the game #20 census
(per-file sha256 + duration, 45/45) and the staged files
re-hashed clean. For the ingest it was rebuilt as the 44
library tracks: the free sample montage row dropped (it
carries no catalogue metadata), and the census's two
duplicate-payload pairs — Impacts `Balls_Smacks_04`≡`_05` and
`_06`≡`_07`, re-verified by data-chunk hash on the staged
files — are marked `duplicate-payload:<sibling>` in the tags
column, not deduplicated. The 45-row original is preserved
in-slug as `INDEX.tsv.pre-ingest-20261105`; slug
`catalog_stats.json`, slug `EXISTENCE.md`, and the
audio-library root `EXISTENCE.md` carry dated amendments.

**Ingested** (live state root `~/.local/share/torori`):
`audioelk-sex-schlop-vol-1/INDEX.tsv` — 44 rows read, 44
imported, all CLEARED; 0 malformed, 0 duplicates skipped, 0
bad durations. **Total: 39,674 rows** (39,630 + 44, exact).
Read-back from `library/catalog.ron`: 39,674 rows, 44 under
pack `AudioElk — Sex Schlop Vol 1`; spot-read rows carry the
EULA text, the attribution line, the duplicate-payload tags,
and `library_path`s into the staged slug. The staged tree was
read, never copied or mirrored; the audio stays on primo per
the EULA's one-local-drive term. Pre-ingest catalog snapshot
kept at `library/catalog.ron.bak-20261205-audioelk`.

**Not reproduced:** a `torori_status` stdio read-back — the
deployed binary's handshake rejected the protocol versions
tried (it reports support for `2026-07-28` only, then rejects
it too from this driver). The store-level read-back above is
the same catalog the status surface counts. No bulk-export
capability was added or exercised.

## Library ingest — 2026-12-06 (Mahou Arms, game #158 — credit-held extension)

Owner ruling 2026-12-06 09:02 PT: "Extend the credit-held ruling
to #158 — ingest the 1,995 clips with attribution." #158 Mahou
Arms is the 71st member of the SFX third-party-credit class,
determined in its pak-layer re-run (clean-room record
mahou-arms/RECORD.md §11.4): the in-pak credit tables name
**Strikecast Audio LLC** as the SFX provider (the SFX tree ships
under `/Game/Sound/SFX/StrikeCast/`); music composition by Dale
North (ScarletMoon table) and three sound-design contractors
(niu arx, nyate, Cameron O'Neill) are also of record. The
attribution is preserved on every row, in the same shape as the
45-title and 28-title credit-held ingests.

**Staged** (audio-library root
`~/.local/share/ntranch/audio-library/nsfw/`): slug
`mahou-arms/` — the Ogg streams were lifted from the SoundWave
`.uexp` payloads of the extraction of record (fathom
`extract_unreal_pak` through the cured footer45 rung; bytes from
the OggS offset, exactly as the census probed them) in the
credit-held seat (`extract158/`), and every file was re-probed
and reconciled against the census of record before staging:
1,995/1,995 files, 9,293.602 s, zero mismatches. The 1,635
unprobed audio-path assets carry no Ogg stream and were not
staged. AUDIO SILENCE held — files probed by header and hashed,
never played.

**Ingested** (live state root `~/.local/share/torori`):
`mahou-arms/INDEX.tsv` — 1,995 rows read, 1,995 imported, all
CLEARED; 0 malformed, 0 duplicates skipped, 0 bad durations.
**Total: 83,144 rows** (81,149 + 1,995, exact). Pre-ingest
catalog snapshot kept at
`library/catalog.ron.bak-20261206-creditheld-mahou-arms`.
Full suite green after the ingest (default parallelism;
cuetable_gate 2/2 — the parallel race cured at 3a48124 did not
recur). The title's §3 status stands as recorded (CLEARED with
flags, mahou-arms/RECORD.md §11.3) and is unchanged by this
ingest.

## Library ingest — 2026-12-06 (Stop King, game #248 — credit-held extension)

Owner ruling 2026-12-06 16:34 PT: "Run the next batch
(#254–259), and ingest #248's clips." #248 Stop King is a
post-enumeration member of the SFX third-party-credit
class, determined in its clean-room full pass (record
stop-king/RECORD.md): the work's ReadMe credits page
(◆クレジット) names **BGMer** as third-party BGM provider
(three tracks — イビサな気分 / 受け継がれゆく心 /
錬金術師の日記, bgmer.net/music/301, /296, /198), and one
embedded clip carries a commercial SFX-library mark in its
name (`CameraShutter_SFXB.4033`); no other audio credit
exists in the holding. The attribution is preserved on
every row, in the same shape as the prior credit-held
ingests.

**Staged** (audio-library root
`~/.local/share/ntranch/audio-library/nsfw/`): slug
`stop-king/` — the AudioClip samples were extracted with
UnityPy (FSB5 payloads decoded by UnityPy) from the nine
carrier SerializedFiles of the `すと～きんぐ！_Data` tree
in the clean-room seat (`breakdown/tree/`), in the
credit-held seat (`extract/stop-king/`, one directory per
carrier), and every file was re-probed and reconciled
against the census of record before staging: 155/155
files, 1,248.044 s (the census's own sum is 1,248.040 s
over its 3-decimal clip lengths), zero mismatches. AUDIO
SILENCE held — files probed by header and hashed, never
played.

**Ingested** (live state root `~/.local/share/torori`):
`stop-king/INDEX.tsv` — 155 rows read, 155 imported, all
CLEARED; 0 malformed, 0 duplicates skipped, 0 bad
durations. **Total: 83,299 rows** (83,144 + 155, exact;
verified by LibraryRow count in the live catalog).
Pre-ingest catalog snapshot kept at
`library/catalog.ron.bak-20261206-creditheld-stop-king`.
Full suite green after the ingest (default parallelism;
cuetable_gate 2/2). The title's §3 status stands as
recorded (EXCLUDED, stop-king/RECORD.md) and is unchanged
by this ingest — the credit-held doctrine governs the
audio as its own class.

## Library ingest — 2026-12-06 (The Adventures of HILLS, game #266 — credit-held extension)

Owner ruling 2026-12-06 19:07 PT extended the SFX
credit-held class to game #266, *The Adventures of HILLS*
1.1.0 (Panty Parrot Studio; RPG Maker MV / NW.js). The
work's §3 status is CLEARED with flags and its licence
verdict is TERMS-CARRIED — the readme carries the studio's
rights reservation and a prohibition on copying/uploading/
distribution, so the §9 no-licence doctrine does not apply;
the same readme is a full attribution ledger for the
work's materials and audio, which is what places its
audio in the credit-held class (the-adventures-of-hills-1.1.0/RECORD.md).

The HELD set of record is the title's full audio census:
4,948 clips / 34,982.808 s (BGM 71 / 7,644.748 s · BGS 29 /
840.394 s · ME 20 / 166.075 s · SE 404 / 688.752 s · voice
4,424 / 25,642.839 s). The decrypted set already existed
in the #266 seat (fathom `extract_rpgmaker_mv_audio` over
the MV-encrypted `.rpgmvo` set, key in `System.json`;
4,948/4,948 verified at extraction). Staging copied from
that set with every file's sha256 verified against the
extract manifest — 4,948/4,948, zero failures, 958,652,938
bytes total — and every file re-probed (ffprobe, headers
only) and reconciled against the census of record before
ingest: counts exact in all five categories; staged total
34,982.809 s against the census's 34,982.808 s (a 0.001 s
rounding delta over the census's 3-decimal clip lengths);
zero probe failures. AUDIO SILENCE held throughout —
files probed by header and hashed, never played.

Credits were verified firsthand against the work's readme
(`www/readme.txt`, 36,587 B) before anything was ingested.
The audio sources its ledger names include Pocket Sound
(ポケットサウンド, pocket-se.info + its rules page), Maou
Damashii (魔王魂), OtoLogic (otologic.jp/free/license.html),
Soundeffect Lab (効果音ラボ), tigerlily's voice-SE collection
(効果声素材集 by tigerlily, DLsite RJ287092), COCO RECORD,
Amacha Music (甘茶の音楽工房), Youfulca (ユーフルカ, terms
page), and others; no per-file credit mapping exists in
the holding, so attribution rides at collection level on
every row.

Staged pack: `~/.local/share/ntranch/audio-library/nsfw/the-adventures-of-hills/`
(`INDEX.tsv` 4,948 rows, `SOURCE.md`, `EXISTENCE.md`,
`catalog_stats.json`, `contents/audio/{bgm,bgs,me,se,voice}/…`),
pack "The Adventures of HILLS", category
`The_Adventures_of_HILLS`, each row carrying the
THIRD-PARTY-CREDIT / OWNER-DOCTRINE 2026-12-06 licence
text, the ledger evidence, the author credit, and the
attribution line. Pre-ingest snapshot:
`catalog.ron.bak-20261206-creditheld-the-adventures-of-hills`.
Ingested with a torori binary built from this branch
(which carries the credit-held classifier rule):
rows_read 4,948, imported 4,948, malformed 0, duplicates
0, bad durations 0 — CLEARED 4,948 / NOT CLEARED 0 /
UNDETERMINED 0. Independent count check: LibraryRow
entries 83,299 → 88,247, a delta of exactly the staged
4,948; a per-pack diff against the snapshot shows only
"The Adventures of HILLS" changed (0 → 4,948), and the
author-credit marker is present on all 4,948 rows (sample
rows inspected: licence text, `license_state: Cleared`,
`license_source_url`, `author_credit`, `attribution_line`
all populated).

Full suite green after the ingest (lib 48/48;
catalogue_gate 2/2; all gate suites). One environmental
note: in the fresh ingest seat `catalogue_gate` first
failed on a missing sibling file — the test reads
`../adult-audio-research-20261026/TORORI-CATALOGUE.md`
relative to the repo — resolved with a seat-local symlink
to the primo mirror's sibling directory; the failure
predates and is unrelated to this ingest, and the suite
is green with the file reachable. The title's §3 status
stands as recorded (CLEARED with flags,
the-adventures-of-hills-1.1.0/RECORD.md) and is unchanged
by this ingest — the credit-held doctrine governs the
audio as its own class.

## Library ingest — 2026-12-07 (The Lewd Trap Tower, game #273 — credit-held extension)

Owner ruling 2026-12-07 (decision walk item 15) extended
the SFX credit-held class to game #273, *The Lewd Trap
Tower: A Secretly Perverted Rookie Adventurer* v1.0.0
(NMTgames; Unity 6000.3.11f1 IL2CPP). The work's §3 status
is CLEARED with flags and its licence verdict is TERMS IN
HOLDING — the readme carries an express prohibition on
unauthorised reproduction, reprinting or distribution, so
the §9 no-licence doctrine does not apply; the same
readme's music/SE-materials section credits the work's
third-party audio sources, which is what places its audio
in the credit-held class (the-lewd-trap-tower/RECORD.md).

The HELD set of record is the title's full audio census:
261 clips / 3,956.237 s (name families: SE one-shots 156,
H-scene families 84, voice-named 14, artist-named music
tracks 7). The extracted set already existed in the #273
seat (fathom `extract_unity_media_objects` over the
SerializedFiles; all 261 AudioClips as FSB (Vorbis)
payloads, 261/261 verified at extraction). Staging copied
from that set with every file's sha256 verified against
the extract manifest — 261/261, zero failures, 85,730,528
bytes total — and counts and duration sums reconciled
against the census of record before ingest: staged total
3,956.237 s against the census's 3,956.237 s (delta
0.000 s), the census consumed exactly (two clip names
repeat inside one serialized file as exact duplicate
clips — `00_ColiVoiceStart` ×2, `95_Orgasm_After` ×3 —
and census and manifest multisets agree per key). One
route difference from #266, recorded plainly: ffprobe
cannot demux FSB ("Not yet implemented in FFmpeg"), so
this pack has no ffprobe re-probe; durations ride on the
census of record (the clips' own metadata, summed from
the extract manifest), the same source the clean-room
record itself used. AUDIO SILENCE held throughout —
files hashed, never played.

Credits were verified firsthand against the work's readme
(`readme.txt`, music/SE-materials section) before anything
was ingested: Pincree voice materials （音声素材_Pincree;
CVs 鳴宮なる / 此花瑠璃 / 千夜）, ZapSplat
(https://www.zapsplat.com/), and 無料効果音で遊ぼう！ by
Taira Komori (https://taira-komori.jpn.org/index.html);
the seven music tracks carry their artists in the clip
names （翠, NicaNica, Turtle Hamburger, 平野なつき,
Toothpaste, HOTORI, 小泉pat一郎）. No per-file credit
mapping exists in the holding, so attribution rides at
collection level on every row.

Staged pack: `~/.local/share/ntranch/audio-library/nsfw/the-lewd-trap-tower/`
(`INDEX.tsv` 261 rows, `SOURCE.md`, `EXISTENCE.md`,
`catalog_stats.json`, `contents/audio/<serialized-file>/…`),
pack "The Lewd Trap Tower", category `The_Lewd_Trap_Tower`,
each row carrying the THIRD-PARTY-CREDIT / OWNER-DOCTRINE
2026-12-06 licence text (the credit-held class marker of
record — the class doctrine date the classifier keys on —
with the per-set Owner ruling of 2026-12-07 named inside
the text), the ledger evidence, the author credit, and
the attribution line. Pre-ingest snapshot:
`catalog.ron.bak-20261207-creditheld-the-lewd-trap-tower`.
Ingested with a torori binary built from this branch
(which carries the credit-held classifier rule):
rows_read 261, imported 261, malformed 0, duplicates 0,
bad durations 0 — CLEARED 261 / NOT CLEARED 0 /
UNDETERMINED 0. Independent count check: LibraryRow
entries 88,247 → 88,508, a delta of exactly the staged
261; a per-pack diff against the snapshot shows only
"The Lewd Trap Tower" changed (0 → 261), and all 261 new
rows carry populated author_credit, attribution_line,
license_source_url, source_url and sha256 with
`license_state: Cleared`. Twin-run: a second ingest
replaced the pack's rows and left catalog.ron
byte-identical (sha256
8abbfee9a9b457a0efd98d75fef315767b8c70874a6599b60cbbfcec24e69c6d
before and after).

Full suite green after the ingest (71 passed / 0 failed
across the lib and gate suites, catalogue_gate included;
the seat carries the same sibling symlink for
`adult-audio-research-20261026` the #266 seat needed).
The title's §3 status stands as recorded (CLEARED with
flags, the-lewd-trap-tower/RECORD.md) and is unchanged by
this ingest — the credit-held doctrine governs the audio
as its own class.
