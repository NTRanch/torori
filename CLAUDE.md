# CLAUDE.md — torori

Read `AGENTS.md` first — it is the primary instruction file for this repo.
Do not assume another instruction file was auto-loaded. If anything here
conflicts with `AGENTS.md`, surface the conflict instead of silently
weakening the repo rules in `AGENTS.md`.

## Claude Code notes

- Skills: no `skills/` directory or `.claude/skills/` slot is evidenced
  in this repo's root listing. Do not assume one exists.
- Roadmap and memory: the bloch roadmap is `.ai/roadmap.md`; lessons
  land in `.ai/memory/lessons.md` via the inbox/promote flow described
  there.
- Preferred verification: `cargo build` and `cargo test`, the verify
  commands named in `.ai/roadmap.md`.
- Hard rule carried from `AGENTS.md`: never add an audio playback path
  or play audio — generation and QC are file metrics only.
