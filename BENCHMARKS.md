# torori — benchmarks

Measured 2026-11-27 on primo (13th Gen Intel Core i7-13620H, 16 threads,
62 GiB RAM, cargo 1.100.0). Primo was under multi-lane load that night
(load average in the tens), so these are baselines, not peaks.

## Workloads (`benches/hot_paths.rs`, hand-rolled on `std::time`)

Sessions launch exactly as the repo's wire tests launch the server:
`--data <repo>/data --root <throwaway state root>`, profile selectors
isolated from the host environment; the default `core` profile serves
5 tools.

- `cold_start_discover`: spawn the server, send `server/discover`, await
  the response; 10 spawns.
- `tools_list`: `tools/list` over one warm stdio session; 20 warmup +
  200 measured requests.
- `tool_call_torori_status`: `tools/call torori_status {}` over the
  same warm session; 20 warmup (mixed with tools/list) + 200 measured
  requests.

## Results

| Workload | µs/op | ops/s |
|---|---|---|
| cold_start_discover | 7,476.5 | 134 |
| tools_list | 284.6 | 3,514 |
| tool_call_torori_status | 362.1 | 2,762 |

## Example

`examples/stdio_session.rs` drives one modern-era session (discover →
tools/list → `torori_status`): server torori 1.0.2, 5 core-profile
tools, `torori_status` isError=false (114 catalogue entries, 14 pairs).

## Gates (2026-11-27)

- `cargo build --examples` clean; example run green.
- `cargo bench --bench hot_paths` ran to the numbers above.
- `cargo test -p torori --no-fail-fast`: 76 passed / 1 failed. The one
  failure is pre-existing and environmental, unrelated to this change:
  `catalogue_gate::catalogue_reproduces_the_record_exactly` reads the
  catalogue of record from a sibling tree
  (`../adult-audio-research-20261026/TORORI-CATALOGUE.md`, relative to
  the crate root) that exists beside the estate mirror but not beside
  this bench clone, so it fails at file-open before any assertion.
- `cargo clippy` on the added files: clean. rustfmt applied to the
  added files only.
