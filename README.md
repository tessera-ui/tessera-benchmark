# Tessera Benchmark

Cross-platform, pure-CPU Stage 1 + Stage 2 headless benchmark suite comparing **Tessera**, **GPUI**, **GPUI-fast**, **egui**, **NSH**, **iced**, **Xilem**, **Cranpose**, **zgui**, and **MyGo** (`1.0.0-beta.13`, Go).

## Methodology

- **Single primary metric**: median CPU frame time (`us/frame`) at `1280x800` on a fixed 60 Hz virtual clock (60 warmup frames, 60 samples x 60 frames = 3,600 measured frames per active scenario).
- **Stage 1 + Stage 2 aligned (zero GPU / zero VSync / zero software rasterization)**: every framework executes build/reconciliation, layout, and CPU draw-command / scene / mesh / mount-batch generation without opening an OS window or touching a GPU driver.
- **Idiomatic per-row reactivity**: every retained-tree framework uses its idiomatic fine-grained reactivity (`tessera`: per-row `State` + instance replay, `gpui` & `gpui-fast`: per-row `Entity::cached`, `nsh`: reactive signals + shadow tree, `iced`: `lazy` row caching, `xilem`: `memoize` view diffing, `cranpose`: slot-table recomposition, `zgui`: signals + incremental paint, `mygo`: signals + dynamic style bindings + incremental paint, `egui`: immediate-mode redraw).
- **Driver-free heap diagnostics**: every Rust adapter links the same lock-free `bench_common::CountingAllocator` (`#[global_allocator]` wrapping `std::alloc::System`), and the Go adapter (`mygo`) captures `runtime.ReadMemStats` outside the timed batch window, reporting `allocs/frame`, `alloc KiB/frame`, and steady-state `live heap KiB` without OS shared-page or GPU driver memory pollution.
- **100% text-free apples-to-apples workloads**: all four scenarios contain **zero text** so headless adapters with stub text engines and adapters with full font shapers are measured on an identical pure-UI workload.

## Scenarios

| Scenario | Workload | Text |
| --- | --- | --- |
| `scroll_list` | 6,000-row virtualized list (`32 px` rows, 3 sub-elements/row) scrolling at 96 px/s | **No** |
| `partial_update` | 512-card (`32x16`) nested rounded dashboard (~2,600 nodes); 1 row (16 cards, ~3.1% of tree) updated/frame | **No** |
| `full_update` | 1,280-box (`32x40`) grid; all 1,280 boxes change width & color every frame | **No** |
| `idle` | Static full-screen white background (steady-state empty-app `Live Heap` baseline only) | **No** |

## Usage

Run all 10 frameworks and print the unified comparison tables (requires Rust and Go 1.27+ for `mygo`):

```bash
cargo run --release -- --samples 60 --json results/cross-framework.json
```

Run a subset of frameworks or scenarios:

```bash
cargo run --release -- --framework tessera --framework egui --scenario partial-update --scenario scroll-list
```

## Results

Hardware: **AMD Ryzen 9 7940HX**, **32 GB RAM**, **Windows (`x86_64`)**, **`rustc 1.100.1`**, `1280x800`, 60 samples x 60 frames (3,600 measured frames), text-free.

![Tessera Benchmark Results](results/benchmark-results.png)

### `scroll_list` (6,000-row virtualized list)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| **`tessera` (`4.0.0@main`)** | **7.16** | **7.89** | 10.4 | 3.80 | 1000.9 |
| `cranpose` (`0.32.0`) | 10.34 | 11.13 | 9.9 | 2.33 | 392.7 |
| `nsh` (`0.4.0`) | 11.59 | 12.16 | **4.0** | **0.91** | 3664.5 |
| `xilem` (`0.5.0`) | 19.93 | 22.80 | 53.5 | 132.10 | 854.9 |
| `iced` (`0.14.2`) | 21.24 | 24.06 | 465.0 | 25.95 | **41.8** |
| `egui` (`0.37.0`) | 30.18 | 31.23 | 109.3 | 96.85 | 360.4 |
| `gpui-fast` (`0.1.13`) | 49.70 | 53.38 | 110.3 | 66.70 | 4866.7 |
| `zgui` (`0.1.0`) | 97.73 | 106.55 | 859.4 | 56.87 | 3315.1 |
| `gpui` (`0.3.11 gpui-pre`) | 116.79 | 121.50 | 300.6 | 154.30 | 2521.3 |

### `partial_update` (512 nested cards, 1 row / 16 cards updated/frame)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `cranpose` (`0.32.0`) | **67.68** | **83.19** | 10.9 | **1.91** | 3513.0 |
| `nsh` (`0.4.0`) | 83.52 | 108.45 | 482.6 | 134.69 | 17663.8 |
| **`tessera` (`4.0.0@main`)** | 86.95 | 94.38 | **5.0** | 18.17 | 8720.8 |
| `iced` (`0.14.2`) | 214.40 | 226.40 | 3566.0 | 188.41 | **1012.2** |
| `gpui-fast` (`0.1.13`) | 269.82 | 276.73 | 499.9 | 333.04 | 9972.8 |
| `zgui` (`0.1.0`) | 568.51 | 636.82 | 2298.7 | 203.10 | 95077.8 |
| `gpui` (`0.3.11 gpui-pre`) | 596.61 | 620.73 | 507.0 | 462.15 | 10040.5 |
| `xilem` (`0.5.0`) | 770.02 | 812.57 | 668.3 | 2149.36 | 17247.8 |
| `egui` (`0.37.0`) | 1139.53 | 1224.67 | 2167.0 | 4125.08 | 1765.0 |

### `full_update` (1,280 boxes, 100% dirty/frame)

| Framework | Median (`us/f`) | p95 (`us/f`) | Allocs/f | Alloc KiB/f | Live Heap (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `iced` (`0.14.2`) | **245.96** | **248.84** | 5318.0 | 318.96 | **632.7** |
| `egui` (`0.37.0`) | 311.09 | 347.97 | 115.0 | 1356.97 | 1121.0 |
| **`tessera` (`4.0.0@main`)** | 1014.59 | 1049.16 | **4.0** | **11.52** | 4527.7 |
| `cranpose` (`0.32.0`) | 1256.60 | 1601.78 | 89.0 | 196.55 | 2425.2 |
| `gpui-fast` (`0.1.13`) | 1258.85 | 1300.29 | 2114.0 | 2838.77 | 7528.0 |
| `gpui` (`0.3.11 gpui-pre`) | 1404.14 | 1456.49 | 1549.0 | 1708.91 | 8336.0 |
| `nsh` (`0.4.0`) | 1514.15 | 1701.60 | 7995.9 | 4075.51 | 12926.2 |
| `xilem` (`0.5.0`) | 1626.27 | 1979.49 | 8351.1 | 3605.77 | 10888.2 |
| `zgui` (`0.1.0`) | 17161.71 | 18902.80 | 109986.4 | 6276.56 | 36371.7 |

### `idle` (Empty-app steady-state heap baseline)

| Framework | Live Heap (KiB) |
| --- | ---: |
| `iced` (`0.14.2`) | **1.6** |
| `xilem` (`0.5.0`) | 112.0 |
| **`tessera` (`4.0.0@main`)** | 185.3 |
| `cranpose` (`0.32.0`) | 197.6 |
| `egui` (`0.37.0`) | 286.8 |
| `nsh` (`0.4.0`) | 654.7 |
| `zgui` (`0.1.0`) | 664.6 |
| `gpui` (`0.3.11 gpui-pre`) | 2196.5 |
| `gpui-fast` (`0.1.13`) | 2577.1 |
