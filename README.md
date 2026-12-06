# Tessera Benchmark

Cross-platform, pure-CPU headless benchmark suite for [Tessera UI](https://github.com/tessera-ui/tessera).

## Design

- **Single primary metric**: median CPU frame time (`us/frame`), driven through `tessera_ui::testing::UiTest` on a fixed 60 Hz virtual clock.
- **No VSync cap, no GPU driver noise**: runs entirely on the CPU without opening a window or initializing a GPU backend, so results are deterministic across Linux, macOS, and Windows.
- **Driver-free heap diagnostics**: installs a lock-free counting `#[global_allocator]` wrapping `std::alloc::System` to measure per-frame Rust heap allocations (`allocs/frame`, `alloc KiB/frame`) and steady-state `live heap KiB` without OS shared-page or GPU driver memory pollution.

## Scenarios

| Scenario | Workload | Primary hot paths exercised |
| --- | --- | --- |
| `scroll_list` | 6,000-row `lazy_column` scrolling at 72 px/s (`1280x800`, 24 px rows) | Virtualized list slot planning, incremental rebuilds, text layout |
| `staggered_grid` | 2,000-item 3-column `lazy_vertical_staggered_grid` with variable-height cards | Staggered grid cache, pointer scroll physics, nested `surface` + `column` |
| `dense_layout` | 96-card (`12x8`) nested dashboard with 1 row (8 cards) updated per frame | Deep component tree build, dirty layout propagation, flex layout |
| `text_editing` | 32-line `text_input` document mutated every frame | Text editor buffer updates, shaping, line layout |
| `idle` | Static full-screen `spacer` with zero mutations | No-op frame floor and replay fast path |

## Usage

Run all scenarios in release mode:

```bash
cargo run --release
```

Run a single scenario or customize sampling:

```bash
cargo run --release -- --scenario scroll-list --warmup-frames 60 --samples 20 --frames-per-sample 60
```

Save a JSON baseline and compare another Tessera revision against it:

```bash
cargo run --release -- --label before --json results/before.json
# switch Tessera revision in Cargo.toml
cargo run --release -- --label after --json results/after.json --compare results/before.json
```

## Latest Results (`pre-perf@d3d8c7c2` -> `main@124e9313`)

Measured on `linux/x86_64`, `1280x800`, 60 warmup frames, 15 samples x 60 frames (900 measured frames per scenario):

| Scenario | Base Median (`us/f`) | Main Median (`us/f`) | Speedup | Base Allocs/f | Main Allocs/f | Main Alloc KiB/f | Main Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `scroll_list` | 131.80 | 122.23 | 1.08x | 743.8 | 596.0 | 137.71 | 1752.0 |
| `staggered_grid` | 188.93 | 189.37 | 1.00x | 599.1 | 535.7 | 133.73 | 2487.8 |
| `dense_layout` | 1150.80 | 1164.95 | 0.99x | 3915.8 | 3854.8 | 600.34 | 6937.3 |
| `text_editing` | 882.48 | 790.62 | 1.12x | 1966.0 | 1419.0 | 615.80 | 1847.5 |
| `idle` | 0.80 | 0.84 | 0.95x | 3.0 | 5.0 | 0.35 | 62.5 |

Raw JSON reports are stored in `results/baseline-d3d8c7c2.json` and `results/main-124e9313.json`.
