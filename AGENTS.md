# Torori — agent instructions

Torori is the NTRanch estate sound MCP server (Rust, rmcp, modern MCP era only — 2026-07-28). MCP name: `io.github.NTRanch/torori` (see `server.json`); crate version 1.0.1 / server.json 1.0.2 at the evidence snapshot. It has four functions:

- **Catalogue** — serving over the 114-entry TORORI catalogue (kinks, acts, reactions) with its status state machine.
- **Library** — the OpenNSFW library lane: per-file licence states, an ingest-time capture discipline, and a fetch that copies one cleared file out with its attribution manifest entry in the same operation. **No bulk export exists, by design.**
- **Pairs + bundles** — GAP5 TriggerPair validation (rules R1–R7, battery V1–V8) and file-bundle cue ingest. Bundles are the only torori↔neemu transport; there is no server coupling.
- **Generation** — the Qwen3-TTS voice lane behind the VoiceIdentity registry, deterministic DSP SFX instruments, and the Route C comp lane under the §4.3 numeric ship gate.

Torori is also the home of the **VoiceIdentity registry**: voice identities are ingested as field-strict `voice-record/1` records under admission law (Designed < Anchored < EarAdmitted). The registry carries 21 identities, all EarAdmitted (one provisional) at the evidence snapshot. An identity's admission tier is a record, not an opinion — do not describe or use an identity above its tier.

## Standing law — enforced in code

- **Audio silence rule:** this codebase contains no audio playback path. Generation and QC are file metrics only; every output is a file plus its metrics. Ear gates are the Owner's acts on delivered files, recorded as verdict records. Never add a playback path or claim an ear verdict an agent cannot make.
- **Rights law:** no real-person voice likeness, ever. OpenNSFW pack clips are comping material only — never a prompt, prefix, reference, fine-tune set, or conversion source/target for any AI lane. Generated material is never comped into a pack-derived asset. Every asset carries its §5.2 manifest, which is its rights record.
- **Determinism contract:** every asset declares BIT-EXACT, SEED-REPRODUCIBLE, or OUTPUT-UNIQUE and is never described above its class.

## Running and layout

```sh
torori [--data <dir>] [--root <dir>]   # stdio
```

`--data` is the shipped data tree (`data/` in this repo); `--root` is the writable state tree (default `~/.local/share/torori`). Keep shipped data and writable state separate — never write runtime state into `data/`.

- Workspace: root crate plus `crates/torori-tui` (resolver 2, edition 2024, toolchain pinned in `rust-toolchain.toml`, release profile uses LTO).
- Fleet pin (D-113): `rmcp =3.8.0`, one version across every estate server; bumps are single fleet events. Modern era only — legacy `initialize` contact is refused at the stdio era guard with `-32022` and the supported versions named (see `src/guard.rs`).
- Tool surface is contracted: every tool has a complete schema and annotations from birth, and the count stays within the declared budget (≤ 25 tools, roadmap R-202, test-enforced).
- `EFLO.md` — the tool-surface EFLO record. Torori's trigger-scoped group loading is the estate pattern ardor's EFLO disposition points at.
- `UTILIZATION.md`, `COMPLIANCE.md`, `CHANGELOG.md` — utilization, compliance, and change records. `tools/` — repo tooling. `tests/` — the test suite, including the GAP5 battery.
- `server.json` and `.well-known/agent-card.json` — registry/discovery metadata; keep them in agreement with the served surface.
- `.ai/roadmap.md` — the v0.0 → v1.0 roadmap (bloch). Sound gates are Owner-deferred (D-314) — they are not build items; do not schedule or simulate them.

## Build and test

```sh
cargo build
cargo test
```

The root flake provides a pinned dev shell (`nix develop`: pkg-config, cargo, rustc, rustfmt, clippy) and a flake check on that shell; Cargo on the host is the build/test path. Roadmap work runs through bloch: `bloch task start R-xxx --agent <you>`, `bloch task done R-xxx` (runs every `verify:` command; no override), `bloch task fail R-xxx --error "..."`. Lessons land in `.ai/memory/lessons.md` via the inbox/promote flow.

## Working rules

- A library fetch is one cleared file plus its attribution manifest entry, atomically — never split the pair, never widen it into a batch path.
- Cue bundles from neemu are ingested as files; if a task seems to need a live neemu connection, the design answer is a bundle, not coupling.
- Route C comp work ships only under the §4.3 numeric gate; a comp that hasn't met the number hasn't shipped, whatever it sounds like in description.
- When the catalogue's status state machine and a caller's expectation disagree, the state machine wins — transitions happen through the tools, not by editing state files.
