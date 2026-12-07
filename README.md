# Tessera Benchmark

Cross-platform, pure-CPU Stage 1 + Stage 2 headless benchmark suite comparing **Tessera**, **GPUI**, **GPUI-fast**, **egui**, and **NSH**.

## Methodology

- **Single primary metric**: median CPU frame time (`us/frame`) at `1280x800` on a fixed 60 Hz virtual clock (60 warmup frames, 15 samples x 60 frames = 900 measured frames per scenario).
- **Stage 1 + Stage 2 aligned (zero GPU / zero VSync / zero software rasterization)**: every framework executes build/reconciliation, layout, and CPU draw-command / scene / mesh / mount-batch generation without opening an OS window or touching a GPU driver.
- **Driver-free Rust heap diagnostics**: every adapter links the same lock-free `bench_common::CountingAllocator` (`#[global_allocator]` wrapping `std::alloc::System`), reporting `allocs/frame`, `alloc KiB/frame`, and steady-state `live heap KiB` without OS shared-page or GPU driver memory pollution.
- **100% text-free apples-to-apples workloads**: all four scenarios contain **zero text** so headless adapters with stub text engines (`gpui`, `gpui-fast`, `nsh-core`) and adapters with full font shapers (`tessera`, `egui`) are measured on an identical pure-UI workload.

## Scenarios

| Scenario | Workload | Text |
| --- | --- | --- |
| `dense_boxes` | 192-box (`12x16`) nested colored grid; 1 row (16 boxes) updated/frame | **No** |
| `scroll_list` | 6,000-row virtualized list (`24 px` rows with deterministic colored indicator bars) scrolling at 72 px/s | **No** |
| `dense_layout` | 96-card (`12x8`) nested rounded dashboard (2 indicator bars/card); 1 row (8 cards) changes bar width & color/frame | **No** |
| `idle` | Static full-screen white background, zero mutations | **No** |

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
| **`tessera` (`4.0.0` / PR #294)** | **133.41** | **136.47** | **310.1** | **57.23** | 1223.0 |
| `nsh` (`0.4.0`) | 144.91 | 175.82 | 1050.1 | 257.41 | 8426.3 |
| `egui` (`0.37.0`) | 245.73 | 248.40 | 261.0 | 244.51 | 631.0 |
| `gpui-fast` (`0.1.13`) | 321.06 | 327.05 | 445.0 | 262.55 | 3619.8 |
| `gpui` (`0.3.11 gpui-pre`) | 682.66 | 695.93 | 1093.0 | 910.41 | 3226.7 |

### `scroll_list` (6,000-row virtualized list)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `nsh` (`0.4.0`) | 28.98 | 29.64 | 3.6 | 2.34 | 2422.1 |
| `gpui-fast` (`0.1.13`) | 63.62 | 69.73 | 100.5 | 52.52 | 4038.4 |
| `egui` (`0.37.0`) | 74.84 | 76.82 | 194.2 | 68.19 | 372.4 |
| **`tessera` (`4.0.0` / PR #294)** | **77.59** | **82.67** | 353.8 | 112.08 | 1143.8 |
| `gpui` (`0.3.11 gpui-pre`) | 138.83 | 141.49 | 239.9 | 124.08 | 2465.4 |

### `dense_layout` (96-card `12x8` nested dashboard)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `nsh` (`0.4.0`) | 165.04 | 189.13 | 1019.2 | 246.27 | 8970.7 |
| **`tessera` (`4.0.0` / PR #294)** | **415.46** | **478.13** | 1888.6 | 312.31 | 5624.0 |
| `gpui-fast` (`0.1.13`) | 527.14 | 538.84 | 728.2 | 457.51 | 4005.5 |
| `egui` (`0.37.0`) | 610.23 | 619.95 | 745.0 | 922.57 | 655.0 |
| `gpui` (`0.3.11 gpui-pre`) | 1100.98 | 1107.67 | 1765.0 | 1130.16 | 3480.0 |

### `idle` (Static frame)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `gpui-fast` (`0.1.13`) | 0.05 | 0.05 | 0.0 | 0.00 | 2577.6 |
| `gpui` (`0.3.11 gpui-pre`) | 0.05 | 0.05 | 0.0 | 0.00 | 2196.9 |
| `nsh` (`0.4.0`) | 0.06 | 0.07 | 0.0 | 0.00 | 655.2 |
| **`tessera` (`4.0.0` / PR #294)** | **1.02** | **1.22** | 3.0 | 0.11 | **105.8** |
| `egui` (`0.37.0`) | 5.43 | 5.64 | 26.0 | 10.02 | 287.3 |
