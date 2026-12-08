# Tessera Benchmark

Cross-platform, pure-CPU Stage 1 + Stage 2 headless benchmark suite comparing **Tessera**, **GPUI**, **GPUI-fast**, **egui**, and **NSH**.

## Methodology

- **Single primary metric**: median CPU frame time (`us/frame`) at `1280x800` on a fixed 60 Hz virtual clock (60 warmup frames, 15 samples x 60 frames = 900 measured frames per active scenario).
- **Stage 1 + Stage 2 aligned (zero GPU / zero VSync / zero software rasterization)**: every framework executes build/reconciliation, layout, and CPU draw-command / scene / mesh / mount-batch generation without opening an OS window or touching a GPU driver.
- **Idiomatic per-row reactivity**: every retained-tree framework uses its idiomatic fine-grained per-row reactivity (`tessera`: 12x `State<Option<u64>>`, `gpui` & `gpui-fast`: 12x `Entity<RowView>::cached(style)`, `nsh`: 12x per-row `signal`, `egui`: immediate-mode redraw).
- **Driver-free Rust heap diagnostics**: every adapter links the same lock-free `bench_common::CountingAllocator` (`#[global_allocator]` wrapping `std::alloc::System`), reporting `allocs/frame`, `alloc KiB/frame`, and steady-state `live heap KiB` without OS shared-page or GPU driver memory pollution.
- **100% text-free apples-to-apples workloads**: all four scenarios contain **zero text** so headless adapters with stub text engines (`gpui`, `gpui-fast`, `nsh-core`) and adapters with full font shapers (`tessera`, `egui`) are measured on an identical pure-UI workload.

## Scenarios

| Scenario | Workload | Text |
| --- | --- | --- |
| `dense_boxes` | 192-box (`12x16`) nested colored grid; 1 row (16 boxes) updated/frame | **No** |
| `scroll_list` | 6,000-row virtualized list (`24 px` rows with deterministic colored indicator bars) scrolling at 72 px/s | **No** |
| `dense_layout` | 96-card (`12x8`) nested rounded dashboard (2 indicator bars/card); 1 row (8 cards) changes bar width & color/frame | **No** |
| `idle` | Static full-screen white background (steady-state empty-app `Live Heap` baseline only) | **No** |

## Usage

Run all 5 frameworks and print the unified comparison tables:

```bash
cargo run --release -- --json results/cross-framework.json
```

Run a subset of frameworks or scenarios:

```bash
cargo run --release -- --framework tessera --framework egui --scenario dense-boxes --scenario scroll-list
```

## Results (`linux/x86_64`, `1280x800`, 15 samples x 60 frames, text-free)

### `dense_boxes` (192 boxes, 16 updated/frame)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| **`tessera` (`4.0.0` / PR #298)** | **44.08** | **47.85** | **157.4** | **29.36** | 1184.4 |
| `nsh` (`0.4.0`) | 63.99 | 92.04 | 407.1 | 104.05 | 8426.4 |
| `gpui-fast` (`0.1.13`) | 65.89 | 66.44 | 164.4 | 67.21 | 3687.1 |
| `gpui` (`0.3.11 gpui-pre`) | 124.17 | 124.83 | 223.0 | 170.68 | 3244.4 |
| `egui` (`0.37.0`) | 177.09 | 185.61 | 261.0 | 244.51 | **631.2** |

### `scroll_list` (6,000-row virtualized list)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `nsh` (`0.4.0`) | **20.24** | **21.83** | **3.6** | **2.34** | 2422.3 |
| **`tessera` (`4.0.0` / PR #298)** | **21.82** | **22.61** | 70.5 | 20.61 | 938.7 |
| `gpui-fast` (`0.1.13`) | 46.96 | 49.50 | 100.5 | 52.52 | 4038.6 |
| `egui` (`0.37.0`) | 53.03 | 53.21 | 194.2 | 68.19 | **372.6** |
| `gpui` (`0.3.11 gpui-pre`) | 93.20 | 93.45 | 239.9 | 124.08 | 2465.7 |

### `dense_layout` (96-card `12x8` nested dashboard)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `nsh` (`0.4.0`) | **85.39** | 106.32 | 374.7 | 92.73 | 8970.8 |
| **`tessera` (`4.0.0` / PR #298)** | **97.57** | **101.97** | **157.7** | **42.71** | 2605.2 |
| `gpui-fast` (`0.1.13`) | 125.45 | 134.37 | 344.6 | 198.63 | 4082.6 |
| `gpui` (`0.3.11 gpui-pre`) | 199.09 | 200.46 | 345.0 | 227.93 | 3497.5 |
| `egui` (`0.37.0`) | 444.42 | 458.92 | 745.0 | 922.57 | **655.2** |

### `idle` (Empty-app steady-state heap baseline)

| Framework | Live Heap (KiB) |
| --- | ---: |
| **`tessera` (`4.0.0` / PR #298)** | **147.7** |
| `egui` (`0.37.0`) | 287.4 |
| `nsh` (`0.4.0`) | 655.3 |
| `gpui` (`0.3.11 gpui-pre`) | 2197.0 |
| `gpui-fast` (`0.1.13`) | 2577.7 |
