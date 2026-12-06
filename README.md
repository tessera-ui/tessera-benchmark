# Tessera Benchmark

Cross-platform, pure-CPU Stage 1 + Stage 2 headless benchmark suite comparing **Tessera**, **GPUI**, **GPUI-fast**, **egui**, and **NSH**.

## Methodology

- **Single primary metric**: median CPU frame time (`us/frame`) at `1280x800` on a fixed 60 Hz virtual clock (60 warmup frames, 15 samples x 60 frames = 900 measured frames per scenario).
- **Stage 1 + Stage 2 aligned (zero GPU / zero VSync / zero software rasterization)**: every framework executes build/reconciliation, layout, and CPU draw-command / scene / mesh / mount-batch generation without opening an OS window or touching a GPU driver.
- **Driver-free Rust heap diagnostics**: every adapter links the same lock-free `bench_common::CountingAllocator` (`#[global_allocator]` wrapping `std::alloc::System`), reporting `allocs/frame`, `alloc KiB/frame`, and steady-state `live heap KiB` without OS shared-page or GPU driver memory pollution.
- **Text-shaping transparency**: `tessera` (`cosmic-text`/`harfrust`) and `egui` (`epaint`/`harfrust`) perform real font shaping in headless mode, whereas `gpui` / `gpui-fast` (`TestAppContext` -> `NoopTextSystem`) and headless `nsh-core` (`StubTextEngine`) use stub text metrics. To provide a 100% text-engine-independent comparison, `dense_boxes` and `idle` contain **zero text**.

## Scenarios

| Scenario | Workload | Text |
| --- | --- | --- |
| `scroll_list` | 6,000-row virtualized list (`24 px` rows) scrolling at 72 px/s | Yes |
| `dense_layout` | 96-card (`12x8`) nested dashboard; 1 row (8 cards) updated/frame | Yes |
| `dense_boxes` | 192-box (`12x16`) nested colored grid; 1 row (16 boxes) updated/frame | **No** (100% apples-to-apples) |
| `idle` | Static full-screen white background, zero mutations | **No** (100% apples-to-apples) |

## Usage

Run all 5 frameworks and print the unified comparison tables:

```bash
cargo run --release -- --json results/cross-framework.json
```

Run a subset of frameworks or scenarios:

```bash
cargo run --release -- --framework tessera --framework egui --scenario dense-boxes --scenario scroll-list
```

## Results (`linux/x86_64`, `1280x800`, 15 samples x 60 frames)

### `dense_boxes` (Zero text — 100% apples-to-apples Stage 1 + Stage 2)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `nsh` (`0.4.0`) | 105.46 | 141.11 | 1050.1 | 257.41 | 8426.3 |
| `egui` (`0.37.0`) | 175.53 | 176.03 | 261.0 | 244.51 | 631.0 |
| `gpui-fast` (`0.1.13`) | 229.56 | 232.38 | 445.0 | 262.55 | 3620.0 |
| `tessera` (`4.0.0@d5d818e9`) | 473.85 | 486.70 | 1971.1 | 480.08 | 1234.2 |
| `gpui` (`0.3.11 gpui-pre`) | 550.68 | 559.79 | 1093.0 | 910.41 | 3226.7 |

### `scroll_list` (6,000-row virtualized list)

| Framework | Text Shaping | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `nsh` (`0.4.0`) | Stub | 20.00 | 21.39 | 3.4 | 1.61 | 2218.0 |
| `gpui-fast` (`0.1.13`) | Stub | 44.03 | 52.89 | 107.5 | 52.18 | 4548.4 |
| `egui` (`0.37.0`) | **Real** | 53.54 | 53.90 | 267.1 | 190.35 | 568.7 |
| `tessera` (`4.0.0@d5d818e9`) | **Real** | 165.25 | 169.47 | 794.6 | 175.67 | 1796.1 |
| `gpui` (`0.3.11 gpui-pre`) | Stub | 170.79 | 172.47 | 527.9 | 327.59 | 2583.9 |

### `dense_layout` (96-card `12x8` dashboard)

| Framework | Text Shaping | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `nsh` (`0.4.0`) | Stub | 28.63 | 29.54 | 432.0 | 40.67 | 3629.9 |
| `gpui-fast` (`0.1.13`) | Stub | 441.30 | 453.15 | 1221.0 | 356.43 | 6966.7 |
| `egui` (`0.37.0`) | **Real** | 694.10 | 696.50 | 1610.1 | 1425.55 | 1105.6 |
| `tessera` (`4.0.0@d5d818e9`) | **Real** | 1609.66 | 1631.90 | 4072.8 | 893.49 | 7427.5 |
| `gpui` (`0.3.11 gpui-pre`) | Stub | 1804.43 | 1881.09 | 4533.0 | 3914.59 | 4704.5 |

### `idle` (Zero text, zero mutations)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `gpui` (`0.3.11 gpui-pre`) | 0.04 | 0.04 | 0.0 | 0.00 | 2196.9 |
| `gpui-fast` (`0.1.13`) | 0.04 | 0.04 | 0.0 | 0.00 | 2577.7 |
| `nsh` (`0.4.0`) | 0.05 | 0.05 | 0.0 | 0.00 | 655.2 |
| `tessera` (`4.0.0@d5d818e9`) | 1.04 | 1.14 | 4.0 | 0.28 | **62.8** |
| `egui` (`0.37.0`) | 3.87 | 4.07 | 26.0 | 10.02 | 287.3 |

Raw machine-readable data is stored in `results/cross-framework.json`.
