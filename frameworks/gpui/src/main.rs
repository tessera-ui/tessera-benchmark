//! gpui pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! view render, Taffy layout, prepaint, and paint into Scene — text-free).

use std::ops::Range;

use bench_common::{
    AdapterCli, BOX_COLS, BOX_ROWS, CountingAllocator, FRAME_STEP, FrameworkReport, GRID_COLS,
    GRID_ROWS, LIST_ITEMS, LIST_ROW_PX, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, box_color_rgb, card_bar_color_rgb, card_bar_width, card_value,
    list_row_bar_width, list_row_color_rgb, measure_scenario,
};
use clap::Parser;
use gpui::{
    Bounds, Context, Render, TestAppContext, UniformListScrollHandle, Window, WindowBounds,
    WindowOptions, div, point, prelude::*, px, rgb, size, uniform_list,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn rgb_hex([r, g, b]: [u8; 3]) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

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
                                    let bar_w = list_row_bar_width(index);
                                    let bar_hex = rgb_hex(list_row_color_rgb(index));
                                    div()
                                        .id(index)
                                        .h(px(LIST_ROW_PX as f32))
                                        .w_full()
                                        .p(px(6.0))
                                        .flex()
                                        .items_center()
                                        .child(div().w(px(bar_w)).h(px(12.0)).bg(rgb(bar_hex)))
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
                                let val = card_value(r, c, active_row, tick);
                                let bar_w = card_bar_width(val);
                                let bar_hex = rgb_hex(card_bar_color_rgb(val));
                                div().w(px(148.0)).h(px(58.0)).p(px(4.0)).child(
                                    div()
                                        .size_full()
                                        .bg(rgb(0xf5f5f8))
                                        .rounded(px(6.0))
                                        .p(px(6.0))
                                        .flex()
                                        .flex_col()
                                        .child(div().w(px(84.0)).h(px(10.0)).bg(rgb(0xc8ccd4)))
                                        .child(
                                            div()
                                                .w(px(bar_w))
                                                .h(px(14.0))
                                                .p(px(2.0))
                                                .child(div().size_full().bg(rgb(bar_hex))),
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
                                let hex = rgb_hex(box_color_rgb(r, c, active_row, tick));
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
        "gpui",
        "0.3.11 (gpui-pre)",
        "render + Taffy layout + prepaint + paint/Scene (no GPU, text-free)",
        "none (text-free UI workload)",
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
        .expect("failed to open TestWindow")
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
