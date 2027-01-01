# Touch map — game-nsfw-library-operate-torori-catalogue

What this skill touches across the estate, extracted from the
bundle's own text. Paths use $-variable form wherever a variable
form exists (path-variable convention, 2026-12-20) and are
machine-named (hatch / primo) where a concrete path remains.

mcp_servers:
  - io.github.NTRanch/torori
mcp_tools:
  - partner_ref
  - tool_profile
  - torori_bundle_ingest
  - torori_bundle_list
  - torori_bundle_validate
  - torori_catalogue_get
  - torori_catalogue_search
  - torori_catalogue_stats
  - torori_catalogue_transition
  - torori_comp_assemble
  - torori_library_fetch
  - torori_library_ingest
  - torori_library_manifest
  - torori_library_search
  - torori_pair_list
  - torori_pair_validate
  - torori_sfx_render
  - torori_status
  - torori_voice_generate
  - torori_voice_list
  - torori_voice_qc
binaries:
  - pass
  - torori
paths_read:
  - $HOME/.GH/NTRanch/torori (machine: hatch or primo (mirror trees exist on both))
  - $HOME/.cargo/bin/torori (machine: per-machine binding)
  - $HOME/workspace/ntranch-skill-gaps-20261202/ (machine: hatch or primo (mirror trees exist on both))
  - /opt/torori/bin/torori (machine: primo)
  - /opt/torori/specs/agent-card.json (machine: primo)
  - /opt/torori/specs/server.json (machine: primo)
paths_written:
  - $HOME/workspace/bin/skill-trust.py (machine: hatch or primo (mirror trees exist on both))
  - $HOME/workspace/extraction-programme-20261209/games/jinkakuhaisetsu.md (machine: hatch or primo (mirror trees exist on both))
  - $HOME/workspace/ntranch-skill-gaps-20261202/build/P1-builds.md (machine: hatch or primo (mirror trees exist on both))
  - $XDG_DATA_HOME/torori (machine: per-machine binding)
  - /opt/torori/data/ (machine: primo)
processes_services:
  - none named in the bundle text
sibling_skills:
  - game-nsfw-library-govern-opennsfw (SK-0315)
  - game-nsfw-voice-build-voice-pipeline (SK-0326)
external_services:
  - none named in the bundle text

provenance:
  generated_from: bundle text (text-extracted)
  sources: SKILL.md
  date: 2026-12-20
  verification: pending batch spot-verification

provisioning:
  generated: 2026-12-20, skill-flakes tranche, from this map's binaries field
  flake: flake.nix + flake.lock in the bundle root
  rows:
    - binary: pass
      provisioned_by: flake
      flake_attrs: pass
    - binary: torori
      provisioned_by: mcp-server
