//! Pure-CPU headless benchmark scenarios for Tessera UI.
//!
//! Every scenario runs inside [`tessera_ui::testing::UiTest`] with a fixed
//! 60 Hz virtual clock and zero GPU or window-system involvement.

use std::time::{Duration, Instant};

use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use tessera_components::{
    column::column,
    md3::{
        lazy_list::{LazyListController, lazy_column},
        lazy_staggered_grid::{StaggeredGridCells, lazy_vertical_staggered_grid},
        surface::surface,
        text::text,
        text_input::{TextInputController, text_input},
        theme::material_theme,
    },
    modifier::ModifierExt as _,
    row::row,
    spacer::spacer,
};
use tessera_foundation::modifier::ModifierExt as _;
use tessera_ui::{
    Color, Dp, Modifier, Px, PxPosition, launch_once, remember, tessera, testing::UiTest,
    with_frame_time,
};

use crate::allocator::AllocSnapshot;

const FRAME_STEP: Duration = Duration::from_nanos(16_666_667);

const LIST_ITEMS: usize = 6_000;
const LIST_ROW_PX: f64 = 24.0;
const SCROLL_SPEED_PX_PER_SECOND: f64 = 72.0;

const STAGGERED_ITEMS: usize = 2_000;
const GRID_ROWS: usize = 12;
const GRID_COLS: usize = 8;

/// Available headless CPU benchmark scenarios.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scenario {
    /// 6,000-row virtualized `lazy_column` scrolling continuously at 72 px/s.
    ScrollList,
    /// 2,000-item 3-column `lazy_vertical_staggered_grid` with variable-height cards.
    StaggeredGrid,
    /// 96-card (`12x8`) nested dashboard with 1 row (8 cards) mutating per frame.
    DenseLayout,
    /// Multi-line `text_input` mutating a 32-line document every frame.
    TextEditing,
    /// Static full-screen `spacer` with zero state updates (no-op frame floor).
    Idle,
}

impl Scenario {
    /// All scenarios in canonical execution order.
    pub const ALL: [Self; 5] = [
        Self::ScrollList,
        Self::StaggeredGrid,
        Self::DenseLayout,
        Self::TextEditing,
        Self::Idle,
    ];

    /// Stable machine-readable identifier.
    pub const fn id(self) -> &'static str {
        match self {
            Self::ScrollList => "scroll_list",
            Self::StaggeredGrid => "staggered_grid",
            Self::DenseLayout => "dense_layout",
            Self::TextEditing => "text_editing",
            Self::Idle => "idle",
        }
    }

    /// Short description of the workload.
    pub const fn description(self) -> &'static str {
        match self {
            Self::ScrollList => "6,000-row lazy_column scrolling at 72 px/s",
            Self::StaggeredGrid => "2,000-item 3-col lazy_vertical_staggered_grid scrolling",
            Self::DenseLayout => "96-card (12x8) dashboard, 8 cards updated/frame",
            Self::TextEditing => "32-line text_input mutated every frame",
            Self::Idle => "static spacer, zero mutations (no-op frame floor)",
        }
    }
}

/// Configuration for running a scenario.
#[derive(Clone, Copy, Debug)]
pub struct RunConfig {
    pub viewport: (u32, u32),
    pub warmup_frames: u32,
    pub samples: usize,
    pub frames_per_sample: u32,
}

/// Measured results for a single scenario.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub scenario: Scenario,
    pub description: String,
    pub measured_frames: u32,
    /// Primary metric: median CPU time per frame in microseconds.
    pub median_us: f64,
    /// 95th-percentile sample CPU time per frame in microseconds.
    pub p95_us: f64,
    /// Minimum sample CPU time per frame in microseconds.
    pub min_us: f64,
    /// Maximum sample CPU time per frame in microseconds.
    pub max_us: f64,
    /// Mean Rust heap allocations per frame during measured samples.
    pub allocs_per_frame: f64,
    /// Mean Rust heap bytes allocated per frame (KiB) during measured samples.
    pub alloc_kib_per_frame: f64,
    /// Live Rust heap bytes (KiB) at the end of steady-state measurement.
    pub live_heap_kib: f64,
}

/// Runs a single scenario and returns its aggregated CPU and allocation metrics.
pub fn run_scenario(scenario: Scenario, config: RunConfig) -> ScenarioResult {
    let viewport = config.viewport;
    let mut test = UiTest::new()
        .viewport(viewport.0, viewport.1)
        .frame_step(FRAME_STEP)
        .content(move || {
            scenario_root(scenario, viewport.1 as f64);
        });

    // Warmup: run initial frame + warmup frames to populate caches and font state.
    let _ = test.frame();
    if config.warmup_frames > 0 {
        step_batch(&mut test, scenario, viewport, config.warmup_frames);
    }

    let mut sample_us = Vec::with_capacity(config.samples);
    let mut total_allocs: usize = 0;
    let mut total_alloc_bytes: usize = 0;
    let mut end_live_bytes: usize = 0;

    for _ in 0..config.samples {
        let alloc_before = AllocSnapshot::capture();
        let start = Instant::now();
        step_batch(&mut test, scenario, viewport, config.frames_per_sample);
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
        description: scenario.description().to_owned(),
        measured_frames,
        median_us: percentile(&sample_us, 0.50),
        p95_us: percentile(&sample_us, 0.95),
        min_us: *sample_us.first().unwrap_or(&0.0),
        max_us: *sample_us.last().unwrap_or(&0.0),
        allocs_per_frame: total_allocs as f64 / measured_frames_f64,
        alloc_kib_per_frame: total_alloc_bytes as f64 / 1024.0 / measured_frames_f64,
        live_heap_kib: end_live_bytes as f64 / 1024.0,
    }
}

fn step_batch(test: &mut UiTest<'_>, scenario: Scenario, viewport: (u32, u32), frames: u32) {
    if scenario == Scenario::StaggeredGrid {
        // Inject a scroll impulse at the viewport center every 10 frames so
        // smooth scrolling continuously advances through the staggered grid
        // without calling LayoutSnapshot::capture on every single frame.
        let center = PxPosition::new(
            Px::new((viewport.0 / 2) as i32),
            Px::new((viewport.1 / 2) as i32),
        );
        let mut remaining = frames;
        while remaining > 0 {
            let chunk = remaining.min(10);
            test.pointer_scroll(1, center, 0.0, -180.0);
            let _ = test.frames(chunk);
            remaining -= chunk;
        }
    } else {
        let _ = test.frames(frames);
    }
}

fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

#[tessera]
fn scenario_root(scenario: Scenario, viewport_height_px: f64) {
    material_theme().child(move || match scenario {
        Scenario::ScrollList => {
            scroll_list_scene(viewport_height_px);
        }
        Scenario::StaggeredGrid => {
            staggered_grid_scene();
        }
        Scenario::DenseLayout => {
            dense_layout_scene();
        }
        Scenario::TextEditing => {
            text_editing_scene();
        }
        Scenario::Idle => {
            idle_scene();
        }
    });
}

#[tessera]
fn scroll_list_scene(viewport_height_px: f64) {
    let controller = remember(LazyListController::new);
    launch_once(async move {
        let start = with_frame_time(|now| now).await;
        let range = (LIST_ITEMS as f64 * LIST_ROW_PX - viewport_height_px).max(1.0);
        loop {
            let now = with_frame_time(|now| now).await;
            let elapsed = now.saturating_duration_since(start).as_secs_f64();
            let offset = (elapsed * SCROLL_SPEED_PX_PER_SECOND) % range;
            controller.with_mut(|list| list.scroll_to(Dp(0.0), Dp::from_pixels_f64(offset)));
        }
    });

    lazy_column()
        .modifier(Modifier::new().fill_max_size().background(Color::WHITE))
        .estimated_item_size(Dp::from_pixels_f64(LIST_ROW_PX))
        .controller(controller)
        .items(LIST_ITEMS, |index| {
            text(format!(
                "Row {index:04} | item {:08x}",
                (index as u32).wrapping_mul(2_654_435_761)
            ))
            .size(Dp::from_pixels_f64(14.0))
            .color(Color::new(0.015996294, 0.015996294, 0.015996294, 1.0))
            .modifier(Modifier::new().size(
                Dp::from_pixels_f64(1200.0),
                Dp::from_pixels_f64(LIST_ROW_PX),
            ));
        });
}

#[tessera]
fn staggered_grid_scene() {
    lazy_vertical_staggered_grid()
        .modifier(Modifier::new().fill_max_size().background(Color::WHITE))
        .columns(StaggeredGridCells::fixed(3))
        .main_axis_spacing(Dp(8.0))
        .cross_axis_spacing(Dp(8.0))
        .scroll_smoothing(0.92)
        .estimated_item_size(Dp(120.0))
        .items(STAGGERED_ITEMS, |index| {
            let height = 80.0 + ((index * 37) % 96) as f64;
            let hash = (index as u32).wrapping_mul(2_654_435_761);
            surface()
                .modifier(Modifier::new().fill_max_width().height(Dp(height)))
                .child(move || {
                    column()
                        .modifier(Modifier::new().fill_max_size().padding_all(Dp(10.0)))
                        .children(move || {
                            text(format!("Card #{index:04}")).size(Dp(14.0));
                            text(format!("token {hash:08x}")).size(Dp(12.0));
                        });
                });
        });
}

#[tessera]
fn dense_layout_scene() {
    let tick = remember(|| 0_u64);
    launch_once(async move {
        loop {
            let _ = with_frame_time(|now| now).await;
            tick.with_mut(|value| *value += 1);
        }
    });

    let active_row = (tick.get() as usize) % GRID_ROWS;
    let frame_count = tick.get();

    column()
        .modifier(Modifier::new().fill_max_size().padding_all(Dp(8.0)))
        .children(move || {
            for r in 0..GRID_ROWS {
                let row_val = if r == active_row {
                    frame_count
                } else {
                    r as u64
                };
                row()
                    .modifier(Modifier::new().fill_max_width())
                    .children(move || {
                        for c in 0..GRID_COLS {
                            let idx = r * GRID_COLS + c;
                            let val = row_val.wrapping_mul(31).wrapping_add(c as u64);
                            surface()
                                .modifier(
                                    Modifier::new()
                                        .size(Dp(148.0), Dp(58.0))
                                        .padding_all(Dp(4.0)),
                                )
                                .child(move || {
                                    column()
                                        .modifier(
                                            Modifier::new().fill_max_size().padding_all(Dp(6.0)),
                                        )
                                        .children(move || {
                                            text(format!("Metric {idx:02}")).size(Dp(11.0));
                                            text(format!("{val:06}")).size(Dp(14.0));
                                        });
                                });
                        }
                    });
            }
        });
}

#[tessera]
fn text_editing_scene() {
    let base_doc = build_sample_document(32);
    let initial = base_doc.clone();
    let controller = remember(move || {
        let mut c = TextInputController::new(Dp(14.0), None);
        c.set_text(&initial);
        c
    });

    launch_once(async move {
        let mut step = 0_u64;
        loop {
            let _ = with_frame_time(|now| now).await;
            step += 1;
            let updated = format!("{base_doc}\nEdited line #{step:05}: throughput sample");
            controller.with_mut(|c| c.set_text(&updated));
        }
    });

    text_input()
        .modifier(Modifier::new().fill_max_size().padding_all(Dp(16.0)))
        .controller(controller);
}

#[tessera]
fn idle_scene() {
    spacer().modifier(Modifier::new().fill_max_size().background(Color::WHITE));
}

fn build_sample_document(lines: usize) -> String {
    let mut doc = String::with_capacity(lines * 64);
    for i in 0..lines {
        if i > 0 {
            doc.push('\n');
        }
        doc.push_str(&format!(
            "Line {i:02}: Tessera declarative UI layout and text shaping benchmark payload."
        ));
    }
    doc
}
