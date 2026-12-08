//! gpui pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! view render, Taffy layout, prepaint, and paint into Scene — text-free).

use std::ops::Range;

use bench_common::{
    AdapterCli, CountingAllocator, FRAME_STEP, FULL_COLS, FULL_ROWS, FrameworkReport, LIST_ITEMS,
    LIST_ROW_PX, PARTIAL_COLS, PARTIAL_ROWS, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, full_box_color_rgb, full_box_width, list_row_badge_color_rgb,
    list_row_bar_width, list_row_color_rgb, list_row_sub_bar_width, list_row_sub_color_rgb,
    measure_scenario, partial_bar_color_rgb, partial_bar_width, partial_card_value,
};
use clap::Parser;
use gpui::{
    Bounds, Context, Entity, Render, StyleRefinement, TestAppContext, UniformListScrollHandle,
    Window, WindowBounds, WindowOptions, div, point, prelude::*, px, relative, rgb, size,
    uniform_list,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn rgb_hex([r, g, b]: [u8; 3]) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

struct PartialUpdateRowView {
    row_index: usize,
    active_tick: Option<u64>,
}

impl Render for PartialUpdateRowView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let r = self.row_index;
        let (active_row, tick) = match self.active_tick {
            Some(t) => (r, t),
            None => ((r + 1) % PARTIAL_ROWS, 0),
        };
        div()
            .w_full()
            .h(px(24.0))
            .flex()
            .flex_row()
            .children((0..PARTIAL_COLS).map(move |c| {
                let val = partial_card_value(r, c, active_row, tick);
                let bar_w = partial_bar_width(val);
                let bar_hex = rgb_hex(partial_bar_color_rgb(val));
                div().w(px(78.0)).h(px(24.0)).p(px(2.0)).child(
                    div()
                        .size_full()
                        .bg(rgb(0xf5f5f8))
                        .rounded(px(4.0))
                        .p(px(3.0))
                        .flex()
                        .flex_col()
                        .child(div().w(px(36.0)).h(px(4.0)).bg(rgb(0xc8ccd4)))
                        .child(div().w(px(bar_w)).h(px(6.0)).m(px(1.0)).bg(rgb(bar_hex))),
                )
            }))
    }
}

struct BenchView {
    scenario: Scenario,
    scroll: UniformListScrollHandle,
    tick: u64,
    partial_rows: Vec<Entity<PartialUpdateRowView>>,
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
                                    let badge_hex = rgb_hex(list_row_badge_color_rgb(index));
                                    let bar_w = list_row_bar_width(index);
                                    let bar_hex = rgb_hex(list_row_color_rgb(index));
                                    let sub_w = list_row_sub_bar_width(index);
                                    let sub_hex = rgb_hex(list_row_sub_color_rgb(index));
                                    div()
                                        .id(index)
                                        .h(px(LIST_ROW_PX as f32))
                                        .w_full()
                                        .p(px(6.0))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .child(
                                            div()
                                                .w(px(14.0))
                                                .h(px(14.0))
                                                .m(px(2.0))
                                                .bg(rgb(badge_hex)),
                                        )
                                        .child(
                                            div()
                                                .w(px(bar_w))
                                                .h(px(12.0))
                                                .m(px(2.0))
                                                .bg(rgb(bar_hex)),
                                        )
                                        .child(
                                            div()
                                                .w(px(sub_w))
                                                .h(px(10.0))
                                                .m(px(2.0))
                                                .bg(rgb(sub_hex)),
                                        )
                                })
                                .collect()
                        }),
                    )
                    .size_full()
                    .track_scroll(&self.scroll),
                )
                .into_any_element(),

            Scenario::PartialUpdate => div()
                .size_full()
                .bg(rgb(0xffffff))
                .p(px(8.0))
                .flex()
                .flex_col()
                .children(self.partial_rows.iter().map(|row| {
                    let mut style = StyleRefinement::default();
                    style.size.width = Some(relative(1.0).into());
                    style.size.height = Some(px(24.0).into());
                    row.clone().cached(style)
                }))
                .into_any_element(),

            Scenario::FullUpdate => {
                let tick = self.tick;
                div()
                    .size_full()
                    .bg(rgb(0xffffff))
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .children((0..FULL_ROWS).map(move |r| {
                        div()
                            .w_full()
                            .h(px(24.0))
                            .flex()
                            .flex_row()
                            .children((0..FULL_COLS).map(move |c| {
                                let w = full_box_width(r, c, tick);
                                let hex = rgb_hex(full_box_color_rgb(r, c, tick));
                                div().w(px(w)).h(px(20.0)).m(px(2.0)).bg(rgb(hex))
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
                let partial_rows = if scenario == Scenario::PartialUpdate {
                    (0..PARTIAL_ROWS)
                        .map(|r| {
                            cx.new(|_cx| PartialUpdateRowView {
                                row_index: r,
                                active_tick: (r == 0).then_some(0),
                            })
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                cx.new(|_cx| BenchView {
                    scenario,
                    scroll: scroll_clone,
                    tick: 0,
                    partial_rows,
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
                Scenario::PartialUpdate => {
                    let _ = window.update(&mut cx, |view, _window, view_cx| {
                        let prev_row = (view.tick as usize) % PARTIAL_ROWS;
                        view.tick = view.tick.wrapping_add(1);
                        let next_row = (view.tick as usize) % PARTIAL_ROWS;
                        let tick = view.tick;
                        view.partial_rows[prev_row].update(view_cx, |row, row_cx| {
                            row.active_tick = None;
                            row_cx.notify();
                        });
                        view.partial_rows[next_row].update(view_cx, |row, row_cx| {
                            row.active_tick = Some(tick);
                            row_cx.notify();
                        });
                    });
                    cx.run_until_parked();
                }
                Scenario::FullUpdate => {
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
