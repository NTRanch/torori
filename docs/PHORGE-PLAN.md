# torori — the estate sound server — evaluation and modular plan (D-1261)

**Status: DRAFT for the Owner's gate. Nothing here is built, and
nothing in this repository was changed except this file.** Written
2026-11-10. Gate numbers are proposals; a plan never declares a
keeper.

**Evidence basis.** Read at `0b45d07` (2026-11-04; 6 commits,
54 tracked files). **Read, not run**: no build, test or
playthrough was executed for this plan, so every state claim below
is the repository's own statement unless marked *seen* (a file was
opened and the fact is in it).

**The template referred to** is the studio template, `phorge`
repo, `docs/STUDIO-TEMPLATE.md` (stages T0–T9; a ❄ freeze point is
where a proposal becomes hashed data). The quality target is the
estate's bar library — all seven families — measured, when the
instrument exists, by the motion-study instrument (fathom plan
§6). No title is claimed to be at the bar by this document.

## What it is

The sound MCP: a catalogue (kinks, acts, reactions) with a status
state machine, a licensed library lane with per-file licence state
and no bulk export, and generation lanes. Silence is enforced in
code: there is no playback path.

## Where it stands

| Fact | Basis |
|---|---|
| Roadmap boxes: 22 done / 2 open — the open two are Owner ear-grading of voice takes and the voice-identity registry | seen |
| README states a 114-entry catalogue; the **deployed** server's status probe this session reported 0 catalogue entries and 0 voice identities | seen vs session. **Ruled: the README and data are right** — `data/catalogue/entries.ron` holds 114 entries (counted at the gate); the deployed server returning 0 is a catalogue-loading defect |
| Lanes at probe: DSP effects available; composition route available; TTS lane `qwen_tts` unconfigured | session |

## How the studio template applies

It owns the audio row of T4 (drafts) and T5 (accepted file + cue
table + metrics). The template needs: a ruled voice engine (the
commission named two engines; the server exposes a third lane), a
cue-table output with frame-accurate timing, and intake of the
instrument's audio-timing track.

## Extraction lessons it consumes

Motion-to-sound timing from the bar library (instrument S12);
audio structure from the originals (banks, cue timing) once
fathom's audio tools are on the deployed server.

## Modules

- **T1 — Fix: catalogue loading on the deployed server.** Data and
  README stand (114 entries); the server reports 0. Reproduce, find
  where the load fails (path, embed, or parse), fix curatively. Gate:
  the status probe reports 114 and a test fails if the count and the
  data file ever disagree.
- **T2 — Voice route ruling request**, with licence posture per engine.
- **T3 — Cue-table format**, gate: event-to-frame error ≤ 1 frame
  at 60 Hz, measured from files.
- **T4 — Audio-timing intake** from motion records.
- **T5 — The two open roadmap items** stay with the Owner's ear.

**Pick-up order.** T1, T2 (a question), T3, T4.
