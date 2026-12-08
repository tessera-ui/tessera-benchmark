//! Shared pure-CPU headless benchmark infrastructure:
//! - Lock-free `CountingAllocator` (`#[global_allocator]`) for driver-free Rust heap metrics
//! - Canonical workload constants & `Scenario` enum
//! - Uniform timing loop, percentile stats, CLI args, and JSON report schema

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

use clap::{Parser, ValueEnum};
use serde::{Deserialize, Serialize};

/// Fixed 60 Hz virtual frame step used by all frameworks.
pub const FRAME_STEP: Duration = Duration::from_nanos(16_666_667);

/// Default virtual viewport dimensions in logical/physical pixels (scale factor = 1.0).
pub const DEFAULT_WIDTH: u32 = 1280;
pub const DEFAULT_HEIGHT: u32 = 800;

/// Canonical `scroll_list` workload constants (6,000 rows, 3 sub-elements/row).
pub const LIST_ITEMS: usize = 6_000;
pub const LIST_ROW_PX: f64 = 32.0;
pub const SCROLL_SPEED_PX_PER_SECOND: f64 = 96.0;

/// Canonical `partial_update` workload constants:
/// 512 nested rounded cards (`32x16`, ~2,600 nodes) fully visible in 1280x800;
/// 1 row (16 cards, ~3.1% of tree) updated per frame.
pub const PARTIAL_ROWS: usize = 32;
pub const PARTIAL_COLS: usize = 16;

/// Canonical `full_update` workload constants:
/// 1,280 boxes (`32x40`) fully visible in 1280x800;
/// ALL 1,280 boxes change width and color every frame (full build + layout + paint).
pub const FULL_ROWS: usize = 32;
pub const FULL_COLS: usize = 40;

/// Deterministic value used by every framework in `partial_update`.
#[inline]
pub fn partial_card_value(row: usize, col: usize, active_row: usize, tick: u64) -> u64 {
    let row_val = if row == active_row { tick } else { row as u64 };
    row_val.wrapping_mul(31).wrapping_add(col as u64)
}

/// Deterministic dynamic bar width in logical pixels (`12..=64`) for a card in `partial_update`.
#[inline]
pub fn partial_bar_width(val: u64) -> f32 {
    12.0 + (val % 53) as f32
}

/// Deterministic dynamic bar RGB color for a card in `partial_update`.
#[inline]
pub fn partial_bar_color_rgb(val: u64) -> [u8; 3] {
    let r = 75 + ((val.wrapping_mul(41)) % 140) as u8;
    let g = 95 + ((val.wrapping_mul(67)) % 125) as u8;
    let b = 120 + ((val.wrapping_mul(101)) % 115) as u8;
    [r, g, b]
}

/// Deterministic per-frame value for every box in `full_update` (100% dirty every frame).
#[inline]
fn full_box_value(row: usize, col: usize, tick: u64) -> u64 {
    tick.wrapping_mul(31)
        .wrapping_add((row as u64).wrapping_mul(17))
        .wrapping_add(col as u64)
}

/// Deterministic dynamic width (`20..=27` px, inner box without 2px margin) for `full_update`.
/// Max outer cell width is `27 + 4 = 31` px (`31 * 40 = 1240 <= 1264` usable width).
#[inline]
pub fn full_box_width(row: usize, col: usize, tick: u64) -> f32 {
    20.0 + (full_box_value(row, col, tick) % 8) as f32
}

/// Deterministic RGB color for every box in `full_update`.
#[inline]
pub fn full_box_color_rgb(row: usize, col: usize, tick: u64) -> [u8; 3] {
    let v = full_box_value(row, col, tick);
    let r = 80 + ((v.wrapping_mul(37)) % 140) as u8;
    let g = 90 + ((v.wrapping_mul(73)) % 130) as u8;
    let b = 110 + ((v.wrapping_mul(113)) % 120) as u8;
    [r, g, b]
}

/// Deterministic badge RGB color for a row in `scroll_list`.
#[inline]
pub fn list_row_badge_color_rgb(index: usize) -> [u8; 3] {
    let v = (index as u64).wrapping_mul(1_140_071_481_932_319_8485);
    let r = 90 + ((v >> 12) % 130) as u8;
    let g = 100 + ((v >> 20) % 120) as u8;
    let b = 125 + ((v >> 28) % 110) as u8;
    [r, g, b]
}

/// Deterministic primary bar width (`80..=479` px) for a row in `scroll_list`.
#[inline]
pub fn list_row_bar_width(index: usize) -> f32 {
    80.0 + ((index.wrapping_mul(37)) % 400) as f32
}

/// Deterministic primary bar RGB color for a row in `scroll_list`.
#[inline]
pub fn list_row_color_rgb(index: usize) -> [u8; 3] {
    let v = (index as u64).wrapping_mul(2_654_435_761);
    let r = 70 + ((v >> 8) % 140) as u8;
    let g = 85 + ((v >> 16) % 130) as u8;
    let b = 105 + ((v >> 24) % 120) as u8;
    [r, g, b]
}

/// Deterministic secondary bar width (`40..=199` px) for a row in `scroll_list`.
#[inline]
pub fn list_row_sub_bar_width(index: usize) -> f32 {
    40.0 + ((index.wrapping_mul(53)) % 160) as f32
}

/// Deterministic secondary bar RGB color for a row in `scroll_list`.
#[inline]
pub fn list_row_sub_color_rgb(index: usize) -> [u8; 3] {
    let v = (index as u64).wrapping_mul(2_246_822_519);
    let r = 135 + ((v >> 8) % 80) as u8;
    let g = 145 + ((v >> 16) % 75) as u8;
    let b = 160 + ((v >> 24) % 70) as u8;
    [r, g, b]
}

/// Cross-framework pure-CPU benchmark scenarios (Stage 1 + Stage 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scenario {
    /// 6,000-row virtualized list (3 elements/row) scrolling continuously at 96 px/s.
    ScrollList,
    /// 512 nested rounded cards (`32x16`); 1 row (16 cards, ~3.1%) updated per frame.
    PartialUpdate,
    /// 1,280 boxes (`32x40`); all 1,280 boxes change width and color every frame.
    FullUpdate,
    /// Static full-screen white background (steady-state Live Heap KiB baseline).
    Idle,
}

impl Scenario {
    pub const ALL: [Self; 4] = [
        Self::ScrollList,
        Self::PartialUpdate,
        Self::FullUpdate,
        Self::Idle,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::ScrollList => "scroll_list",
            Self::PartialUpdate => "partial_update",
            Self::FullUpdate => "full_update",
            Self::Idle => "idle",
        }
    }
}

/// Standard CLI arguments accepted by every framework adapter binary.
#[derive(Clone, Debug, Parser)]
pub struct AdapterCli {
    #[arg(long = "scenario", value_enum)]
    pub scenarios: Vec<Scenario>,

    #[arg(long, default_value_t = 60)]
    pub warmup_frames: u32,

    #[arg(long, default_value_t = 15)]
    pub samples: usize,

    #[arg(long, default_value_t = 60)]
    pub frames_per_sample: u32,

    #[arg(long, default_value_t = DEFAULT_WIDTH)]
    pub width: u32,

    #[arg(long, default_value_t = DEFAULT_HEIGHT)]
    pub height: u32,
}

impl AdapterCli {
    pub fn selected_scenarios(&self) -> Vec<Scenario> {
        if self.scenarios.is_empty() {
            Scenario::ALL.to_vec()
        } else {
            self.scenarios.clone()
        }
    }

    pub fn run_config(&self) -> RunConfig {
        RunConfig {
            viewport: (self.width, self.height),
            warmup_frames: self.warmup_frames,
            samples: self.samples.max(1),
            frames_per_sample: self.frames_per_sample.max(1),
        }
    }
}

/// Configuration passed to a framework's scenario runner.
#[derive(Clone, Copy, Debug)]
pub struct RunConfig {
    pub viewport: (u32, u32),
    pub warmup_frames: u32,
    pub samples: usize,
    pub frames_per_sample: u32,
}

/// Measured results for one scenario in one framework.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub scenario: Scenario,
    pub measured_frames: u32,
    /// Primary metric: median CPU frame time in microseconds (omitted for `idle`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median_us: Option<f64>,
    /// 95th-percentile sample CPU frame time in microseconds (omitted for `idle`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p95_us: Option<f64>,
    /// Minimum sample CPU frame time in microseconds (omitted for `idle`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_us: Option<f64>,
    /// Maximum sample CPU frame time in microseconds (omitted for `idle`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_us: Option<f64>,
    /// Mean Rust heap allocations per frame (omitted for `idle`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allocs_per_frame: Option<f64>,
    /// Mean Rust heap bytes allocated per frame (KiB, omitted for `idle`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alloc_kib_per_frame: Option<f64>,
    /// Steady-state live Rust heap bytes (KiB) at end of measurement.
    pub live_heap_kib: f64,
}

/// Complete JSON report printed by a framework adapter binary.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FrameworkReport {
    pub framework: String,
    pub version: String,
    pub stage_scope: String,
    pub text_shaping: String,
    pub os: String,
    pub arch: String,
    pub viewport: [u32; 2],
    pub warmup_frames: u32,
    pub samples: usize,
    pub frames_per_sample: u32,
    pub results: Vec<ScenarioResult>,
}

impl FrameworkReport {
    pub fn new(
        framework: impl Into<String>,
        version: impl Into<String>,
        stage_scope: impl Into<String>,
        text_shaping: impl Into<String>,
        config: RunConfig,
        results: Vec<ScenarioResult>,
    ) -> Self {
        Self {
            framework: framework.into(),
            version: version.into(),
            stage_scope: stage_scope.into(),
            text_shaping: text_shaping.into(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            viewport: [config.viewport.0, config.viewport.1],
            warmup_frames: config.warmup_frames,
            samples: config.samples,
            frames_per_sample: config.frames_per_sample,
            results,
        }
    }

    pub fn print_json(&self) {
        println!(
            "{}",
            serde_json::to_string(self).expect("failed to serialize FrameworkReport")
        );
    }
}

/// Runs the uniform warmup + batched measurement loop for any framework.
///
/// `step_batch(count)` must advance the framework by `count` frames (Stage 1 + Stage 2).
pub fn measure_scenario(
    scenario: Scenario,
    config: RunConfig,
    mut step_batch: impl FnMut(u32),
) -> ScenarioResult {
    // Initial mount frame + warmup frames.
    step_batch(1);
    if config.warmup_frames > 0 {
        step_batch(config.warmup_frames);
    }

    // `idle` only measures steady-state empty-app live heap.
    if scenario == Scenario::Idle {
        let snapshot = AllocSnapshot::capture();
        return ScenarioResult {
            scenario,
            measured_frames: 0,
            median_us: None,
            p95_us: None,
            min_us: None,
            max_us: None,
            allocs_per_frame: None,
            alloc_kib_per_frame: None,
            live_heap_kib: snapshot.live_bytes as f64 / 1024.0,
        };
    }

    let mut sample_us = Vec::with_capacity(config.samples);
    let mut total_allocs: usize = 0;
    let mut total_alloc_bytes: usize = 0;
    let mut end_live_bytes: usize = 0;

    for _ in 0..config.samples {
        let alloc_before = AllocSnapshot::capture();
        let start = Instant::now();
        step_batch(config.frames_per_sample);
        let elapsed = start.elapsed();
        let alloc_after = AllocSnapshot::capture();

        let delta = alloc_before.delta_to(alloc_after);
        total_allocs += delta.alloc_count;
        total_alloc_bytes += delta.alloc_bytes;
        end_live_bytes = delta.end_live_bytes;

        let us_per_frame =
            elapsed.as_secs_f64() * 1_000_000.0 / f64::from(config.frames_per_sample);
        sample_us.push(us_per_frame);
    }

    sample_us.sort_by(f64::total_cmp);
    let measured_frames = config.samples as u32 * config.frames_per_sample;
    let measured_frames_f64 = f64::from(measured_frames);

    ScenarioResult {
        scenario,
        measured_frames,
        median_us: Some(percentile(&sample_us, 0.50)),
        p95_us: Some(percentile(&sample_us, 0.95)),
        min_us: Some(*sample_us.first().unwrap_or(&0.0)),
        max_us: Some(*sample_us.last().unwrap_or(&0.0)),
        allocs_per_frame: Some(total_allocs as f64 / measured_frames_f64),
        alloc_kib_per_frame: Some(total_alloc_bytes as f64 / 1024.0 / measured_frames_f64),
        live_heap_kib: end_live_bytes as f64 / 1024.0,
    }
}

fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

/// Lock-free global allocator wrapper that records Rust heap allocation counters.
pub struct CountingAllocator;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);
static LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, Default)]
pub struct AllocSnapshot {
    pub alloc_count: usize,
    pub alloc_bytes: usize,
    pub live_bytes: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AllocDelta {
    pub alloc_count: usize,
    pub alloc_bytes: usize,
    pub end_live_bytes: usize,
}

impl AllocSnapshot {
    #[inline]
    pub fn capture() -> Self {
        Self {
            alloc_count: ALLOC_COUNT.load(Ordering::Relaxed),
            alloc_bytes: ALLOC_BYTES.load(Ordering::Relaxed),
            live_bytes: LIVE_BYTES.load(Ordering::Relaxed),
        }
    }

    #[inline]
    pub fn delta_to(self, end: Self) -> AllocDelta {
        AllocDelta {
            alloc_count: end.alloc_count.saturating_sub(self.alloc_count),
            alloc_bytes: end.alloc_bytes.saturating_sub(self.alloc_bytes),
            end_live_bytes: end.live_bytes,
        }
    }
}

unsafe impl GlobalAlloc for CountingAllocator {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
            LIVE_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
            LIVE_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        ptr
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE_BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) };
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size, Ordering::Relaxed);
            if new_size >= layout.size() {
                LIVE_BYTES.fetch_add(new_size - layout.size(), Ordering::Relaxed);
            } else {
                LIVE_BYTES.fetch_sub(layout.size() - new_size, Ordering::Relaxed);
            }
        }
        new_ptr
    }
}
