//! GPUI-fast pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! view render, Taffy layout, prepaint, and paint into Scene via TestAppContext).

use std::ops::Range;

use bench_common::{
    AdapterCli, BOX_COLS, BOX_ROWS, CountingAllocator, FRAME_STEP, FrameworkReport, GRID_COLS,
    GRID_ROWS, LIST_ITEMS, LIST_ROW_PX, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, box_color_rgb, card_value, format_list_row, measure_scenario,
};
use clap::Parser;
use gpui::{
    Bounds, Context, Render, TestAppContext, UniformListScrollHandle, Window, WindowBounds,
    WindowOptions, div, point, prelude::*, px, rgb, size, uniform_list,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

struct BenchView {
    scenario: Scenario,
    scroll: UniformListScrollHandle,
    tick: u64,
}

impl Render for BenchView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.scenario {
            Scenario::ScrollList => div()
                .size_full()
                .bg(rgb(0xffffff))
                .child(
                    uniform_list(
                        "bench-list",
                        LIST_ITEMS,
                        cx.processor(|_this, range: Range<usize>, _window, _cx| {
                            range
                                .map(|index| {
                                    div()
                                        .id(index)
                                        .h(px(LIST_ROW_PX as f32))
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .text_size(px(14.0))
                                        .text_color(rgb(0x222222))
                                        .child(format_list_row(index))
                                })
                                .collect()
                        }),
                    )
                    .size_full()
                    .track_scroll(&self.scroll),
                )
                .into_any_element(),

            Scenario::DenseLayout => {
                let tick = self.tick;
                let active_row = (tick as usize) % GRID_ROWS;
                div()
                    .size_full()
                    .bg(rgb(0xffffff))
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .children((0..GRID_ROWS).map(|r| {
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .children((0..GRID_COLS).map(move |c| {
                                let idx = r * GRID_COLS + c;
                                let val = card_value(r, c, active_row, tick);
                                div().w(px(148.0)).h(px(58.0)).p(px(4.0)).child(
                                    div()
                                        .size_full()
                                        .bg(rgb(0xf5f5f8))
                                        .rounded(px(6.0))
                                        .p(px(6.0))
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .child(format!("Metric {idx:02}")),
                                        )
                                        .child(
                                            div().text_size(px(14.0)).child(format!("{val:06}")),
                                        ),
                                )
                            }))
                    }))
                    .into_any_element()
            }

            Scenario::DenseBoxes => {
                let tick = self.tick;
                let active_row = (tick as usize) % BOX_ROWS;
                div()
                    .size_full()
                    .bg(rgb(0xffffff))
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .children((0..BOX_ROWS).map(|r| {
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .children((0..BOX_COLS).map(move |c| {
                                let [cr, cg, cb] = box_color_rgb(r, c, active_row, tick);
                                let hex =
                                    (u32::from(cr) << 16) | (u32::from(cg) << 8) | u32::from(cb);
                                div()
                                    .w(px(72.0))
                                    .h(px(56.0))
                                    .p(px(3.0))
                                    .child(div().size_full().bg(rgb(hex)))
                            }))
                    }))
                    .into_any_element()
            }

            Scenario::Idle => div().size_full().bg(rgb(0xffffff)).into_any_element(),
        }
    }
}

fn main() {
    let cli = AdapterCli::parse();
    let config = cli.run_config();
    let results: Vec<ScenarioResult> = cli
        .selected_scenarios()
        .into_iter()
        .map(|scenario| run_one(scenario, config))
        .collect();

    FrameworkReport::new(
        "gpui-fast",
        "0.1.13",
        "render + Taffy layout + prepaint + paint/Scene (no GPU)",
        "stub (NoopTextSystem in TestAppContext)",
        config,
        results,
    )
    .print_json();
}

fn run_one(scenario: Scenario, config: RunConfig) -> ScenarioResult {
    let mut cx = TestAppContext::single();
    let bounds = Bounds::new(
        point(px(0.0), px(0.0)),
        size(px(config.viewport.0 as f32), px(config.viewport.1 as f32)),
    );
    let scroll_handle = UniformListScrollHandle::new();
    let scroll_clone = scroll_handle.clone();

    let window = cx.update(|app| {
        app.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_window, cx| {
                cx.new(|_cx| BenchView {
                    scenario,
                    scroll: scroll_clone,
                    tick: 0,
                })
            },
        )
        .expect("failed to open GPUI-fast TestWindow")
    });
    cx.run_until_parked();

    let range = (LIST_ITEMS as f64 * LIST_ROW_PX - config.viewport.1 as f64).max(1.0);
    let mut frame_index: u64 = 0;

    measure_scenario(scenario, config, |frames| {
        for _ in 0..frames {
            match scenario {
                Scenario::ScrollList => {
                    let elapsed = frame_index as f64 * FRAME_STEP.as_secs_f64();
                    let offset = ((elapsed * SCROLL_SPEED_PX_PER_SECOND) % range) as f32;
                    let _ = window.update(&mut cx, |view, _window, view_cx| {
                        view.scroll
                            .0
                            .borrow_mut()
                            .base_handle
                            .set_offset(point(px(0.0), px(-offset)));
                        view_cx.notify();
                    });
                    cx.run_until_parked();
                }
                Scenario::DenseLayout | Scenario::DenseBoxes => {
                    let _ = window.update(&mut cx, |view, _window, view_cx| {
                        view.tick = view.tick.wrapping_add(1);
                        view_cx.notify();
                    });
                    cx.run_until_parked();
                }
                Scenario::Idle => {
                    cx.run_until_parked();
                }
            }
            frame_index += 1;
        }
    })
}
