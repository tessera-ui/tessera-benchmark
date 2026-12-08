# Tessera Benchmark

Cross-platform, pure-CPU Stage 1 + Stage 2 headless benchmark suite comparing **Tessera**, **GPUI**, **GPUI-fast**, **egui**, and **NSH**.

## Methodology

- **Single primary metric**: median CPU frame time (`us/frame`) at `1280x800` on a fixed 60 Hz virtual clock (60 warmup frames, 30 samples x 60 frames = 1,800 measured frames per active scenario).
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
cargo run --release -- --samples 30 --json results/cross-framework.json
```

Run a subset of frameworks or scenarios:

```bash
cargo run --release -- --framework tessera --framework egui --scenario dense-boxes --scenario scroll-list
```

## Results

Hardware: **AMD Ryzen 9 7940HX**, **32 GB RAM**, **Windows (`x86_64`)**, **`rustc 1.98.1`**, `1280x800`, 30 samples x 60 frames (1,800 measured frames), text-free.

![Tessera Benchmark Results](results/benchmark-results.png)

### `dense_boxes` (192 boxes, 16 updated/frame)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| **`tessera` (`4.0.0@main`)** | **39.35** | **40.44** | **157.4** | **29.36** | 1308.7 |
| `gpui-fast` (`0.1.13`) | 60.03 | 62.21 | 164.4 | 67.21 | 3686.7 |
| `nsh` (`0.4.0`) | 61.72 | 84.81 | 406.9 | 103.45 | 6068.8 |
| `gpui` (`0.3.11 gpui-pre`) | 103.76 | 122.94 | 223.0 | 170.68 | 3244.0 |
| `egui` (`0.37.0`) | 119.17 | 120.66 | 261.0 | 244.51 | **630.7** |

### `scroll_list` (6,000-row virtualized list)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `nsh` (`0.4.0`) | **15.29** | **16.44** | **3.0** | **1.31** | 2488.7 |
| **`tessera` (`4.0.0@main`)** | **17.92** | **19.68** | 70.5 | 20.60 | 1072.3 |
| `egui` (`0.37.0`) | 37.66 | 39.37 | 194.2 | 68.19 | **372.2** |
| `gpui-fast` (`0.1.13`) | 46.03 | 51.76 | 104.2 | 59.25 | 4196.6 |
| `gpui` (`0.3.11 gpui-pre`) | 88.78 | 95.52 | 239.9 | 124.08 | 2465.2 |

### `dense_layout` (96-card `12x8` nested dashboard)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `nsh` (`0.4.0`) | **73.25** | 95.65 | 374.7 | 92.12 | 8067.9 |
| **`tessera` (`4.0.0@main`)** | **77.81** | **89.08** | **157.6** | **42.70** | 2731.1 |
| `gpui-fast` (`0.1.13`) | 115.62 | 123.30 | 343.7 | 197.94 | 4082.2 |
| `gpui` (`0.3.11 gpui-pre`) | 183.71 | 201.50 | 345.0 | 227.93 | 3497.1 |
| `egui` (`0.37.0`) | 375.50 | 417.29 | 745.0 | 922.57 | **654.7** |

### `idle` (Empty-app steady-state heap baseline)

| Framework | Live Heap (KiB) |
| --- | ---: |
| **`tessera` (`4.0.0@main`)** | **271.9** |
| `egui` (`0.37.0`) | 286.8 |
| `nsh` (`0.4.0`) | 654.7 |
| `gpui` (`0.3.11 gpui-pre`) | 2196.5 |
| `gpui-fast` (`0.1.13`) | 2577.2 |
