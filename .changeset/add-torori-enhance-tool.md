---
'torori': minor
---

Adds the `torori_enhance` MCP tool: the torori-enhance crate's enhance operation served over the MCP boundary — the same operation the crate's CLI `enhance` verb drives, on the deterministic CPU path, so one input through either face gives byte-identical output. The tool ships in its own `enhance` profile pack, takes `input`/`output` WAV paths plus an optional `weights` directory (resolved: argument, then `TORORI_ENHANCE_WEIGHTS`, then torori.toml `enhance_weights`; unconfigured refuses `lane_unconfigured`), and returns the weights file's sha256 beside the input/output hashes so a delivery manifest can pin the enhance pass next to the synthesis pass.
