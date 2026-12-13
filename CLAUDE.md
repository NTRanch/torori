# Torori — Claude Code notes

`AGENTS.md` in this repository root is the primary instruction file. Read it first; it covers torori's four functions, the VoiceIdentity registry, the standing law (audio silence, rights, determinism classes), and the build/test routes. This file adds only Claude-Code-specific notes.

## Claude-specific notes

- The workspace root is the repo root (root crate + `crates/torori-tui`); cargo commands run here. The flake only provides the dev shell and its check — don't report `nix flake check` as a build gate for this repo.
- Never audition or describe audio: torori has no playback path by law, and QC is file metrics. Deliver audio work as files plus metrics and leave ear verdicts to the Owner's recorded verdicts.
- VoiceIdentity work is registry work: check an identity's admission tier (Designed < Anchored < EarAdmitted) in the registry before using it, and treat tier changes as record changes, not code changes.
- If you change the tool surface, check the knock-ons the repo itself enforces: contract completeness, the ≤25 tool budget test, `EFLO.md`, and agreement of `server.json` / `.well-known/agent-card.json`.
- There is no `skills/` directory in this repo; conventions live in `AGENTS.md`, `EFLO.md`, `UTILIZATION.md`, and `COMPLIANCE.md`.
- Owner-deferred sound gates (roadmap Phase 7, D-314) are not backlog to clear: leave them deferred and don't mark roadmap items done on their behalf.
