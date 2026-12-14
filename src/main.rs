//! Cross-platform, pure-CPU headless benchmark orchestrator.
//!
//! Builds and executes each framework adapter in release mode under identical
//! workloads (Stage 1 + Stage 2, zero GPU/VSync), reporting one primary metric
//! (`median us/frame`) alongside driver-free heap diagnostics.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use bench_common::{DEFAULT_HEIGHT, DEFAULT_WIDTH, FrameworkReport, Scenario};
use clap::{Parser, ValueEnum};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Framework {
    Tessera,
    Gpui,
    GpuiFast,
    Egui,
    Nsh,
    Iced,
    Xilem,
    Cranpose,
    Zgui,
    Mygo,
}

impl Framework {
    const ALL: [Self; 10] = [
        Self::Tessera,
        Self::Gpui,
        Self::GpuiFast,
        Self::Egui,
        Self::Nsh,
        Self::Iced,
        Self::Xilem,
        Self::Cranpose,
        Self::Zgui,
        Self::Mygo,
    ];

    const fn dir_name(self) -> &'static str {
        match self {
            Self::Tessera => "tessera",
            Self::Gpui => "gpui",
            Self::GpuiFast => "gpui-fast",
            Self::Egui => "egui",
            Self::Nsh => "nsh",
            Self::Iced => "iced",
            Self::Xilem => "xilem",
            Self::Cranpose => "cranpose",
            Self::Zgui => "zgui",
            Self::Mygo => "mygo",
        }
    }

    const fn bin_name(self) -> &'static str {
        match self {
            Self::Tessera => "bench-tessera",
            Self::Gpui => "bench-gpui",
            Self::GpuiFast => "bench-gpui-fast",
            Self::Egui => "bench-egui",
            Self::Nsh => "bench-nsh",
            Self::Iced => "bench-iced",
            Self::Xilem => "bench-xilem",
            Self::Cranpose => "bench-cranpose",
            Self::Zgui => "bench-zgui",
            Self::Mygo => "bench-mygo",
        }
    }

    const fn is_go(self) -> bool {
        matches!(self, Self::Mygo)
    }

    fn exe_path(self, target_dir: &Path) -> PathBuf {
        let exe_name = if cfg!(windows) {
            format!("{}.exe", self.bin_name())
        } else {
            self.bin_name().to_owned()
        };
        target_dir.join("release").join(exe_name)
    }
}

#[derive(Debug, Parser)]
#[command(name = "tessera-benchmark", about)]
struct Cli {
    /// Frameworks to run (defaults to all 10).
    #[arg(long = "framework", value_enum)]
    frameworks: Vec<Framework>,

    /// Scenarios to run (defaults to all 4).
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
    #[arg(long, default_value_t = DEFAULT_WIDTH)]
    width: u32,

    /// Virtual viewport height in physical pixels.
    #[arg(long, default_value_t = DEFAULT_HEIGHT)]
    height: u32,

    /// Skip building adapters when binaries are already built.
    #[arg(long)]
    skip_build: bool,

    /// Optional path to write the combined JSON report.
    #[arg(long)]
    json: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SuiteReport {
    os: String,
    arch: String,
    viewport: [u32; 2],
    warmup_frames: u32,
    samples: usize,
    frames_per_sample: u32,
    frameworks: Vec<FrameworkReport>,
}

fn main() {
    let cli = Cli::parse();
    let frameworks = if cli.frameworks.is_empty() {
        Framework::ALL.to_vec()
    } else {
        cli.frameworks.clone()
    };
    let scenarios = if cli.scenarios.is_empty() {
        Scenario::ALL.to_vec()
    } else {
        cli.scenarios.clone()
    };

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let target_dir = repo_root.join("target");

    let mut reports = Vec::with_capacity(frameworks.len());
    for fw in frameworks {
        let fw_dir = repo_root.join("frameworks").join(fw.dir_name());
        if !cli.skip_build {
            if fw.is_go() {
                eprintln!("==> Building {} (go build)...", fw.dir_name());
            } else {
                eprintln!("==> Building {} (--release)...", fw.dir_name());
            }
            build_framework(fw, &fw_dir, &target_dir);
        }
        eprintln!("==> Running {}...", fw.dir_name());
        let report = run_framework(fw, &target_dir, &cli, &scenarios);
        reports.push(report);
    }

    let suite = SuiteReport {
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        viewport: [cli.width, cli.height],
        warmup_frames: cli.warmup_frames,
        samples: cli.samples.max(1),
        frames_per_sample: cli.frames_per_sample.max(1),
        frameworks: reports,
    };

    print_suite_tables(&suite, &scenarios);

    if let Some(json_path) = &cli.json {
        if let Some(parent) = json_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).expect("failed to create JSON output directory");
        }
        let body = serde_json::to_string_pretty(&suite).expect("failed to serialize SuiteReport");
        fs::write(json_path, body)
            .unwrap_or_else(|err| panic!("failed to write {}: {err}", json_path.display()));
        println!("\nWrote combined JSON report to {}", json_path.display());
    }
}

fn build_framework(fw: Framework, fw_dir: &Path, target_dir: &Path) {
    if fw.is_go() {
        let out_bin = fw.exe_path(target_dir);
        if let Some(parent) = out_bin.parent() {
            fs::create_dir_all(parent).expect("failed to create release output directory");
        }
        let status = Command::new("go")
            .arg("build")
            .arg("-o")
            .arg(&out_bin)
            .arg(".")
            .current_dir(fw_dir)
            .status()
            .expect("failed to spawn go build (ensure Go 1.27+ is on PATH)");
        assert!(status.success(), "go build failed in {}", fw_dir.display());
        return;
    }

    let status = Command::new("cargo")
        .arg("build")
        .arg("--release")
        .current_dir(fw_dir)
        .env("CARGO_TARGET_DIR", target_dir)
        .status()
        .expect("failed to spawn cargo build");
    assert!(
        status.success(),
        "cargo build --release failed in {}",
        fw_dir.display()
    );
}

fn run_framework(
    fw: Framework,
    target_dir: &Path,
    cli: &Cli,
    scenarios: &[Scenario],
) -> FrameworkReport {
    let bin = fw.exe_path(target_dir);
    let mut cmd = Command::new(&bin);
    cmd.arg("--warmup-frames")
        .arg(cli.warmup_frames.to_string())
        .arg("--samples")
        .arg(cli.samples.max(1).to_string())
        .arg("--frames-per-sample")
        .arg(cli.frames_per_sample.max(1).to_string())
        .arg("--width")
        .arg(cli.width.to_string())
        .arg("--height")
        .arg(cli.height.to_string());
    for scenario in scenarios {
        cmd.arg("--scenario").arg(scenario.id().replace('_', "-"));
    }

    let output = cmd
        .output()
        .unwrap_or_else(|err| panic!("failed to run {}: {err}", bin.display()));
    assert!(
        output.status.success(),
        "{} failed:\n{}",
        bin.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("adapter stdout was not valid UTF-8");
    let json_line = stdout
        .lines()
        .rev()
        .find(|line| line.trim_start().starts_with('{'))
        .unwrap_or_else(|| panic!("no JSON output from {}:\n{stdout}", bin.display()));
    serde_json::from_str(json_line)
        .unwrap_or_else(|err| panic!("invalid JSON from {}: {err}\n{json_line}", bin.display()))
}

fn print_suite_tables(suite: &SuiteReport, scenarios: &[Scenario]) {
    println!(
        "\nCross-Framework Pure-CPU Headless Benchmark ({}/{}, {}x{}, {} samples x {} frames)",
        suite.os,
        suite.arch,
        suite.viewport[0],
        suite.viewport[1],
        suite.samples,
        suite.frames_per_sample
    );
    println!("Primary metric: Median us/frame (Stage 1 + Stage 2 on CPU, no GPU/VSync)\n");

    println!("Framework Metadata:");
    for fw in &suite.frameworks {
        println!(
            "  - {:<10} {:<18} | text: {:<38} | scope: {}",
            fw.framework, fw.version, fw.text_shaping, fw.stage_scope
        );
    }

    for &scenario in scenarios {
        println!("\n=== {} ===", scenario.id());
        if scenario == Scenario::Idle {
            println!("{:<12} {:>14}", "Framework", "Live Heap KiB");
            println!("{}", "-".repeat(28));
            let mut rows: Vec<(&str, f64)> = suite
                .frameworks
                .iter()
                .filter_map(|fw| {
                    fw.results
                        .iter()
                        .find(|r| r.scenario == scenario)
                        .map(|r| (fw.framework.as_str(), r.live_heap_kib))
                })
                .collect();
            rows.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (framework, live_heap_kib) in rows {
                println!("{:<12} {:>14.1}", framework, live_heap_kib);
            }
            continue;
        }
        println!(
            "{:<12} {:>12} {:>12} {:>12} {:>14} {:>14}",
            "Framework", "Median us/f", "p95 us/f", "Allocs/f", "Alloc KiB/f", "Live Heap KiB"
        );
        println!("{}", "-".repeat(82));
        let mut rows: Vec<(&str, &bench_common::ScenarioResult)> = suite
            .frameworks
            .iter()
            .filter_map(|fw| {
                fw.results
                    .iter()
                    .find(|r| r.scenario == scenario)
                    .map(|r| (fw.framework.as_str(), r))
            })
            .collect();
        rows.sort_by(|a, b| {
            a.1.median_us
                .unwrap_or(f64::INFINITY)
                .total_cmp(&b.1.median_us.unwrap_or(f64::INFINITY))
        });
        for (framework, r) in rows {
            println!(
                "{:<12} {:>12.2} {:>12.2} {:>12.1} {:>14.2} {:>14.1}",
                framework,
                r.median_us.unwrap_or_default(),
                r.p95_us.unwrap_or_default(),
                r.allocs_per_frame.unwrap_or_default(),
                r.alloc_kib_per_frame.unwrap_or_default(),
                r.live_heap_kib,
            );
        }
    }
}
