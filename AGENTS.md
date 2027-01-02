# AGENTS.md — torori (torori-diet-wt)

## What this repo is

Torori — the NTRanch estate sound MCP (rmcp, modern MCP era only —
2026-07-28). Package `torori` version 1.0.1, edition 2024,
Apache-2.0, per `Cargo.toml`; `server.json` names it
`io.github.NTRanch/torori`.

Four functions, per the README:

- **catalogue** — serving over the 114-entry TORORI catalogue
  (kinks, acts, reactions) with its status state machine;
- **library** — the OpenNSFW library lane: per-file licence states,
  an ingest-time capture discipline, and a fetch that copies one
  cleared file out with its attribution manifest entry in the same
  operation. No bulk export exists, by design;
- **pairs + bundles** — GAP5 TriggerPair validation (rules R1–R7,
  battery V1–V8) and file-bundle cue ingest (bundles are the only
  torori↔neemu transport; there is no server coupling);
- **generation** — the Qwen3-TTS voice lane behind the VoiceIdentity
  registry, deterministic DSP SFX instruments, and the Route C comp
  lane under the §4.3 numeric ship gate.

## Layout

- `src/` — the server; the era guard is `src/guard.rs` per `Cargo.toml`.
- `data/` — the shipped data tree passed with `--data`.
- `tests/`, `tools/` — tests and tooling.
- `EFLO.md`, `UTILIZATION.md`, `CHANGELOG.md`, `COMPLIANCE.md` —
  repo records.
- `.ai/roadmap.md` — bloch roadmap (kind=mcp).
- `rust-toolchain.toml`, `Cargo.lock` — pinned toolchain and deps.

## Build, test, run

- Build/test verify commands in `.ai/roadmap.md`: `cargo build` and
  `cargo test`.
- Run: `torori [--data <dir>] [--root <dir>]` — stdio. `--data` is
  the shipped data tree (`data/` in this repo); `--root` is the
  writable state tree (default `~/.local/share/torori`).

Fleet pin (D-113, from `Cargo.toml`): rmcp `=3.8.0`, one version
across every estate server; bumps are single fleet events. Legacy
`initialize` contact is refused at the stdio era guard with `-32022`
and the supported versions named.

## Standing law (enforced in code, per the README)

- **Audio silence rule**: this codebase contains no audio playback
  path. Generation and QC are file metrics only; every output is a
  file plus its metrics. Ear gates are the Owner's acts on delivered
  files, recorded as verdict records.
- **Rights law**: no real-person voice likeness, ever; OpenNSFW pack
  clips are comping material only — never a prompt, prefix,
  reference, fine-tune set, or conversion source/target for any AI
  lane; generated material is never comped into a pack-derived asset;
  every asset carries its §5.2 manifest, which is its rights record.
- **Determinism contract**: every asset declares BIT-EXACT,
  SEED-REPRODUCIBLE, or OUTPUT-UNIQUE and is never described above
  its class.

## Roadmap and memory

- Roadmap discipline (`.ai/roadmap.md`): `bloch task start R-xxx
  --agent <you>` before a task, `bloch task done R-xxx` when complete
  (runs every `verify:` command; green only if all pass; no
  override), `bloch task fail R-xxx --error "..."` for failures.
- Memory: lessons learned the hard way land in `.ai/memory/lessons.md`
  via the inbox/promote flow in the roadmap, surfaced in every HANDOFF.
- Skills: no `skills/` directory appears in this repo's root listing;
  see `CLAUDE.md` for the Claude Code slots.
