# Desktop UI benchmark

Six desktop UI frameworks run the same two workloads on Windows: a 6,000-row list that scrolls continuously, and a blank window doing nothing. A Rust harness launches each app, checks its window really is 1280 × 800 physical pixels, and records frame callback intervals and process memory.

The frameworks are Tessera, GPUI, GPUI Fast, NSH, egui (eframe), and Compose Desktop.

## Results

| Framework | Scroll FPS | Scroll p95 (ms) | Scroll private commit (MiB) | Idle private commit (MiB) |
|---|---:|---:|---:|---:|
| Tessera | 164.79 | 6.745 | 203.8 | 194.9 |
| GPUI | 160.62 | 6.802 | 93.1 | 87.4 |
| GPUI Fast | 160.02 | 6.886 | 96.7 | 89.1 |
| NSH | 159.36 | 8.239 | 64.8 | 54.9 |
| egui | 156.13 | 8.919 | 447.2 | 443.5 |
| Compose | 133.50 | 13.289 | 655.4 | 566.3 |

Working set, peaks, and frame counts are in [RESULTS.md](results/2026-11-13/RESULTS.md) and [summary.csv](results/2026-11-13/summary.csv). Each JSON file in [results/2026-11-13](results/2026-11-13/) has the raw memory trace for its run.

What the numbers support:

- **Scroll is capped by the display.** The monitor runs at 165 Hz, and five of the six frameworks land within 9 FPS of that. Their order is not meaningful. Compose is the only one clearly below the cap.
- **Memory differs a lot.** NSH, GPUI, and GPUI Fast stay under 100 MiB of private commit. Tessera sits around 200 MiB, egui around 450 MiB, and Compose (a JVM) above 550 MiB.
- **The tables use private commit rather than working set.** Working set moves with Windows trimming. GPUI's scroll run reports 15 MiB of working set against 59 MiB when idle.

## What is measured

- **Scroll:** a virtualized list of 6,000 rows, each 24 physical pixels tall, scrolled at about 72 physical pixels per second.
- **Idle:** a white window with no continuous updates. Frame rate isn't reported for idle. GPUI, GPUI Fast, and Tessera stop requesting frames when idle, so the harness ends those runs after the observation window. Their JSON is marked `idle_stopped_by_harness: true`.
- **Timing:** two seconds of warmup, then eight seconds of observation.
- **Metrics:** scroll FPS is the reciprocal of the mean callback interval, and p95 is the nearest-rank 95th-percentile interval. Memory covers the whole process tree, sampled every 50 ms during observation and time-weighted.

Each adapter drives frames with its framework's own mechanism, for example `with_frame_time` in Tessera, `on_next_frame` in GPUI, and `withFrameNanos` in Compose. Callback FPS shows how often the framework produced a frame. It is not a count of frames the display presented.

## Caveats

- Every number comes from a single run. On a busy machine, the same binary has varied by up to about 25% between runs, so treat small gaps as noise.
- Tessera was measured on November 13, 2026. The other frameworks were measured on November 9 on the same machine, and their scroll and idle code has not changed since.
- Tested on one machine only: Windows 11 (build 28000), NVIDIA GeForce RTX 4060 Laptop GPU, and a 2560 × 1600 monitor at 144 DPI and 165 Hz.

## Versions

Tessera commit [`efbdd623`](https://github.com/tessera-ui/tessera/commit/efbdd623abffa594e0d949861c5508c7572e1234), pinned as a git dependency in `apps/tessera/Cargo.toml`. GPUI 0.2.2, GPUI Fast 0.1.13, NSH 0.4.0, eframe 0.37.0, Compose Desktop 1.12.2.

## Reproduce

You need Windows, Rust 1.98.1, JDK 21, and Gradle 9.4.1. The GPUI build also needs the Windows SDK's `fxc.exe`.

```powershell
cargo build --release --locked
foreach ($app in 'gpui', 'gpui-fast', 'nsh', 'egui', 'tessera', 'compose-launcher') {
  cargo build --release --locked --manifest-path "apps/$app/Cargo.toml"
}
gradle -p apps/compose installDist --no-daemon   # with JAVA_HOME pointing at JDK 21
```

Then run both scenarios for every framework:

```powershell
& .\target\release\tessera-benchmark.exe suite `
  --adapter gpui=apps/gpui/target/release/benchmark-gpui.exe `
  --adapter gpui-fast=apps/gpui-fast/target/release/benchmark-gpui-fast.exe `
  --adapter nsh=apps/nsh/target/release/benchmark-nsh.exe `
  --adapter egui=apps/egui/target/release/benchmark-egui.exe `
  --adapter tessera=apps/tessera/target/release/benchmark-tessera.exe `
  --adapter compose=apps/compose-launcher/target/release/benchmark-compose-launcher.exe `
  --warmup-seconds 2 --duration-seconds 8 --output-dir results/my-run
```

The output directory must be empty. Pass a single `--adapter` to measure one framework. `run` measures a single framework and scenario. `summarize --input-dir DIR --output-dir DIR` rebuilds the CSV and Markdown tables from existing JSON without launching anything.
