# torori — EFLO record

Opened at T0 (build brief §12). Populated from gate evidence
alone; the final roll-up lands at T6.

## Budgets (brief §3 / §12)

- Tools: 20 shipped / 25 cap (20th added 2026-12-26 — see the
  enhance addendum below).
- `tools/list` payload: ≤ 2,500 tokens, measured with a real
  tokenizer at T6. T0 measurement: _pending_.
- Session co-load: torori + neemu inside the ~40-tool
  session ceiling — plan documented at T6.

## Per-tool timeouts (documented, probed at T6)

See `src/server.rs` `tool_specs()` — each tool carries its
`timeout_secs` from birth.

## T6 roll-up (2026-10-27, from gate evidence)

- Tools: **19 shipped / 25 cap**. The binding constraint is
  the payload budget, not the count: any new tool must budget
  its description + schema against the cap before shipping.
- `tools/list` payload: ~~**2,454 tokens** vs the 2,500 cap —
  wire-compact result object, Qwen2.5-Coder BPE (HF
  transformers, primo). First measurement was 2,604 (over);
  descriptions were compressed with contract facts kept, then
  re-measured. Margin: 46 tokens.~~ **SUPERSEDED 2026-12-27**
  — the figure is not on the estate standard basis and does
  not hold under it; the corrected figures of record are in
  "Correction of record (2026-12-27)" below.
- Co-load: torori (19) + neemu (20 per its SPEC) = 39 inside
  the ~40-tool session ceiling — one spare. Relief valve:
  trigger-scoped loading by role group (server, catalogue,
  library, bundles, pairs, voice, sfx, comp).
- Timeouts are documented per tool in `tool_specs()`
  (reads 10 s; validates 30 s; ingest 120–300 s; SFX 60 s;
  comp 300 s; voice generate 900 s) and the fault-injection
  suite proves malformed input returns `isError` on every
  tool — no hangs, no panics, no protocol-error leaks.
- Declared vs detected access: annotations on all 19 tools
  asserted at the wire; write posture declared exactly on
  catalogue transition, library fetch/ingest, bundle ingest,
  voice generate, SFX render, comp assemble — matching the
  dispatch behaviour.
- Contract matrix: raw modern stdio RUN/PASS (8 wire tests);
  fault injection RUN/PASS; Inspector CLI refused by design
  (`-32022` to its legacy `initialize`; fleet-known CLI
  limitation, T0 evidence); rose and phlow NOT RUN against
  torori (fleet-proven WS0 clients; torori-specific sessions
  are first-use acts of the consuming work); neemu-shaped
  consumer RUN (the T3 fixture ingest, TORORI-T3-REPORT.md).
- Silence posture verified by scan at T6: no audio-output
  dependency in Cargo.lock; no playback/sink/autoplay surface
  in source; QC metric-only; generation headless batch.

## Enhance addendum (2026-12-26, from gate evidence)

- Tools: **20 shipped / 25 cap**. `torori_enhance` ships in
  its own `enhance` profile pack; the default core surface is
  unchanged (5 tools). Co-load arithmetic moves to torori (20)
  + neemu (20) = 40 — at the ~40-tool session ceiling, no
  spare; the profile packs are the standing relief valve.
- `tools/list` payload: the T6 figure (2,454) could NOT be
  reproduced from the served payload — its object shape is
  under-specified in this record. Measured 2026-12-26 with the
  cached Qwen3-TTS snapshot's Qwen BPE (HF transformers,
  primo), compact-JSON serializations of the live full-profile
  list: the prior 19-tool surface reads 3,654 tokens as served
  on the wire (1,856 for name+description+inputSchema alone);
  the 20-tool surface reads 3,914 (1,988). The marginal cost
  of `torori_enhance` is +260 tokens wire-full (+132
  specs-only) — over the T6 margin of 46 on any consistent
  accounting. The tool ships anyway under the Owner's
  2026-12-25 ruling (MCP surface in this resumption); the
  budget line is flagged here for the Owner's verdict rather
  than silently folded.
- Correction pointer (2026-12-27): the verdict this addendum
  flagged is settled in "Correction of record (2026-12-27)"
  below. This addendum's figures (3,654 / 3,914) stand as
  exact measurements on their stated Qwen-BPE basis; the
  figures of record for the surface's size are the
  standard-basis figures there.
- Timeout: `torori_enhance` carries 300 s from birth (comp
  assemble precedent). Declared vs detected access: WRITE
  (readOnly/destructive/idempotent all false), asserted at the
  wire by the contract sweep and the live probe.
- Dual-face proof: one 48 kHz fixture through the CLI
  (`enhance --cpu`) and through the MCP boundary produced
  byte-identical output (sha256
  5bcc6c928e3a0eebe25789c084e0453fa4afebd200fdcdb844bfddd32aaeea1f),
  with the run1 weights pinned in the result (weights file
  sha256
  8bbebba287a1e7361c5bf7dfcdb506a83bab5d3ad6c414b078356e98296a47ad).

## Correction of record (2026-12-27)

Owner ruling 2026-12-27: this record is restated on the
estate standard basis. Recount of record 2026-12-27:
torori 1.0.0 (`bda4028`, the release the T6 claim describes)
and main (`ee0a860`) rebuilt and probed live on primo; every
figure below reproduced exactly from the served payloads.

**The standard basis, stated in full.** An EFLO figure in
this file is: the bare `tools` array of the served
`tools/list` result, serialised with Python
`json.dumps(tools)` (default separators), tokenised with
cl100k_base (tiktoken) — the Tiger Style MCP Rule 1 /
conformance-loop method. Any figure quoted on another basis
must name that basis beside the figure.

**Figures of record (standard basis).**

| Surface | Tools | Bytes | cl100k_base |
|---|---|---|---|
| 1.0.0 full (the release the T6 claim describes) | 19 | 10,513 | 2,911 |
| main default (core profile, bare launch) | 5 | 4,386 | 1,256 |
| main 19-tool subset (= /opt 1.0.2 full profile) | 19 | 16,703 | 4,725 |
| main full (`--profile full`) | 20 | 17,863 | 5,034 |

**What this does to the budget.** The 2,500-token cap binds
the default served surface. On the standard basis, the
1.0.0 surface the T6 roll-up certified at 2,454 was in fact
**2,911 — over the cap**. The conformance loop flagged
exactly this on 2026-11-04 (HANDSHAKE-2026-11-04: the
then-installed 1.0.0 build measured 10,513 B / 2,911, "not
the 2,454 the manifest note records"). Today's default
surface (5-tool core profile) measures 1,256 — under the
cap; the full surface sits behind the explicit
`--profile full` opt-in at 5,034.

**Superseded figures, kept for the history.** The T6 figure
2,454 is exact arithmetic on a different basis: Qwen BPE
(Qwen2.5-Coder, HF transformers) over
`json.dumps(result, separators=(",", ":"),
ensure_ascii=True)` of the full `tools/list` *result
object* (era envelope fields + `tools`), 9,951 B. It was
never a cl100k_base count; the "tools/list 2,454
cl100k_base <= 2,500" line in the conformance record
(SERVERS.md) was a mislabel and is corrected under the
same ruling. The enhance addendum's 3,654 / 3,914 are
likewise exact on their stated basis (Qwen BPE over the
compact non-ASCII serialisation of the bare tools array) —
sound measurements, not the standard basis. Most of the
1.0.0 → 1.0.2 growth is real payload, not counting error:
+6,190 B of outputSchema and annotation mass, while the
name+description+inputSchema portion (7,833 B compact) is
byte-identical between the two surfaces.
