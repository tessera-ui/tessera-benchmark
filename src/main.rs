//! Cross-platform, pure-CPU headless benchmark runner for Tessera UI.
//!
//! Primary metric: median CPU frame time (`us/frame`) measured via
//! `tessera_ui::testing::UiTest` on a deterministic 60 Hz virtual clock,
//! with zero GPU driver or VSync interference.

mod allocator;
mod scenarios;

use std::{fs, path::PathBuf};

use clap::Parser;
use serde::{Deserialize, Serialize};

use crate::{
    allocator::CountingAllocator,
    scenarios::{RunConfig, Scenario, ScenarioResult, run_scenario},
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Cross-platform, pure-CPU headless benchmark suite for Tessera UI.
#[derive(Debug, Parser)]
#[command(name = "tessera-benchmark", about)]
struct Cli {
    /// Scenarios to run (defaults to all scenarios).
    #[arg(long = "scenario", value_enum)]
    scenarios: Vec<Scenario>,

    /// Number of warmup frames executed before timing begins.
    #[arg(long, default_value_t = 60)]
    warmup_frames: u32,

    /// Number of timed batches collected per scenario.
    #[arg(long, default_value_t = 15)]
    samples: usize,

    /// Number of frames executed per timed batch.
    #[arg(long, default_value_t = 60)]
    frames_per_sample: u32,

    /// Virtual viewport width in physical pixels.
    #[arg(long, default_value_t = 1280)]
    width: u32,

    /// Virtual viewport height in physical pixels.
    #[arg(long, default_value_t = 800)]
    height: u32,

    /// Optional label stored in the JSON report (e.g. git commit or branch).
    #[arg(long)]
    label: Option<String>,

    /// Optional path to write the machine-readable JSON report.
    #[arg(long)]
    json: Option<PathBuf>,

    /// Optional path to a baseline JSON report for before/after comparison.
    #[arg(long)]
    compare: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BenchmarkReport {
    label: Option<String>,
    os: String,
    arch: String,
    viewport: [u32; 2],
    warmup_frames: u32,
    samples: usize,
    frames_per_sample: u32,
    results: Vec<ScenarioResult>,
}

fn main() {
    let cli = Cli::parse();
    let selected = if cli.scenarios.is_empty() {
        Scenario::ALL.to_vec()
    } else {
        cli.scenarios.clone()
    };

    let config = RunConfig {
        viewport: (cli.width, cli.height),
        warmup_frames: cli.warmup_frames,
        samples: cli.samples.max(1),
        frames_per_sample: cli.frames_per_sample.max(1),
    };

    let mut results = Vec::with_capacity(selected.len());
    for scenario in selected {
        results.push(run_scenario(scenario, config));
    }

    let report = BenchmarkReport {
        label: cli.label,
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        viewport: [cli.width, cli.height],
        warmup_frames: config.warmup_frames,
        samples: config.samples,
        frames_per_sample: config.frames_per_sample,
        results,
    };

    print_table(&report);

    if let Some(baseline_path) = &cli.compare {
        let raw = fs::read_to_string(baseline_path).unwrap_or_else(|err| {
            panic!("failed to read baseline {}: {err}", baseline_path.display())
        });
        let baseline: BenchmarkReport = serde_json::from_str(&raw).unwrap_or_else(|err| {
            panic!(
                "failed to parse baseline {}: {err}",
                baseline_path.display()
            )
        });
        println!();
        print_comparison(&baseline, &report);
    }

    if let Some(json_path) = &cli.json {
        if let Some(parent) = json_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).expect("failed to create JSON output directory");
        }
        let body = serde_json::to_string_pretty(&report).expect("failed to serialize JSON report");
        fs::write(json_path, body)
            .unwrap_or_else(|err| panic!("failed to write {}: {err}", json_path.display()));
        println!("\nWrote JSON report to {}", json_path.display());
    }
}

fn print_table(report: &BenchmarkReport) {
    let header_label = report
        .label
        .as_deref()
        .map(|l| format!(" [{l}]"))
        .unwrap_or_default();
    println!(
        "Tessera CPU Headless Benchmark{header_label} ({}/{}, {}x{}, {} samples x {} frames)",
        report.os,
        report.arch,
        report.viewport[0],
        report.viewport[1],
        report.samples,
        report.frames_per_sample
    );
    println!(
        "{:<16} {:>12} {:>12} {:>12} {:>14} {:>14}",
        "Scenario", "Median us/f", "p95 us/f", "Allocs/f", "Alloc KiB/f", "Live Heap KiB"
    );
    println!("{}", "-".repeat(86));
    for r in &report.results {
        println!(
            "{:<16} {:>12.2} {:>12.2} {:>12.1} {:>14.2} {:>14.1}",
            r.scenario.id(),
            r.median_us,
            r.p95_us,
            r.allocs_per_frame,
            r.alloc_kib_per_frame,
            r.live_heap_kib,
        );
    }
}

fn print_comparison(baseline: &BenchmarkReport, current: &BenchmarkReport) {
    let base_name = baseline.label.as_deref().unwrap_or("baseline");
    let curr_name = current.label.as_deref().unwrap_or("current");
    println!("Comparison: {base_name} -> {curr_name} (primary metric: median us/frame)");
    println!(
        "{:<16} {:>12} {:>12} {:>10} {:>12} {:>12}",
        "Scenario", "Base us/f", "Curr us/f", "Speedup", "Base alloc/f", "Curr alloc/f"
    );
    println!("{}", "-".repeat(80));
    for curr in &current.results {
        if let Some(base) = baseline
            .results
            .iter()
            .find(|b| b.scenario == curr.scenario)
        {
            let speedup = if curr.median_us > 0.0 {
                base.median_us / curr.median_us
            } else {
                0.0
            };
            println!(
                "{:<16} {:>12.2} {:>12.2} {:>9.2}x {:>12.1} {:>12.1}",
                curr.scenario.id(),
                base.median_us,
                curr.median_us,
                speedup,
                base.allocs_per_frame,
                curr.allocs_per_frame,
            );
        }
    }
}
