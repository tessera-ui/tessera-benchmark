//! Xilem + Masonry pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! view diffing with `memoize`, Masonry layout, and `imaging::record::Scene` recording — text-free).

use std::hint::black_box;
use std::sync::Arc;

use bench_common::{
    AdapterCli, CountingAllocator, FRAME_STEP, FULL_COLS, FULL_ROWS, FrameworkReport, LIST_ITEMS,
    LIST_ROW_PX, PARTIAL_COLS, PARTIAL_ROWS, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, full_box_color_rgb, full_box_width, list_row_badge_color_rgb,
    list_row_bar_width, list_row_color_rgb, list_row_sub_bar_width, list_row_sub_color_rgb,
    measure_scenario, partial_bar_color_rgb, partial_bar_width, partial_card_value,
};
use clap::Parser;
use masonry::dpi::LogicalSize;
use masonry::layout::AsUnit as _;
use masonry::peniko::Color;
use masonry::properties::Padding;
use masonry::theme::default_property_set;
use masonry_testing::TestHarness;
use xilem_core::{ProxyError, RawProxy, SendMessage, View as _, ViewId, memoize};
use xilem_masonry::style::Style as _;
use xilem_masonry::view::{CrossAxisAlignment, flex_col, flex_row};
use xilem_masonry::{MasonryRoot, ViewCtx, WidgetView};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[derive(Debug)]
struct NoopProxy;

impl RawProxy for NoopProxy {
    fn send_message(&self, _path: Arc<[ViewId]>, _message: SendMessage) -> Result<(), ProxyError> {
        Ok(())
    }

    fn dyn_debug(&self) -> &dyn std::fmt::Debug {
        self
    }
}

struct AppState {
    scenario: Scenario,
    viewport_height_px: f64,
    offset_px: f64,
    tick: u64,
}

fn rgb_color([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb8(r, g, b)
}

fn leaf_box(width: f64, height: f64, color: Color) -> impl WidgetView<AppState> {
    flex_row(())
        .width(width.px())
        .height(height.px())
        .background_color(color)
}

fn build_scroll_list(state: &AppState) -> impl WidgetView<AppState> {
    let first =
        ((state.offset_px / LIST_ROW_PX).floor() as usize).min(LIST_ITEMS.saturating_sub(1));
    let visible = ((state.viewport_height_px / LIST_ROW_PX).ceil() as usize + 2)
        .min(LIST_ITEMS.saturating_sub(first));

    let rows: Vec<_> = (first..first + visible)
        .map(|index| {
            memoize(index, |&idx| {
                let badge_color = rgb_color(list_row_badge_color_rgb(idx));
                let bar_w = f64::from(list_row_bar_width(idx));
                let bar_color = rgb_color(list_row_color_rgb(idx));
                let sub_w = f64::from(list_row_sub_bar_width(idx));
                let sub_color = rgb_color(list_row_sub_color_rgb(idx));

                flex_row((
                    leaf_box(14.0, 14.0, badge_color),
                    leaf_box(bar_w, 12.0, bar_color),
                    leaf_box(sub_w, 10.0, sub_color),
                ))
                .cross_axis_alignment(CrossAxisAlignment::Center)
                .gap(4.px())
                .padding(Padding::all(6.px()))
                .width(1200.px())
                .height(LIST_ROW_PX.px())
            })
        })
        .collect();

    flex_col(rows).background_color(Color::WHITE)
}

fn build_partial_update(state: &AppState) -> impl WidgetView<AppState> {
    let active_row = (state.tick as usize) % PARTIAL_ROWS;
    let tick = state.tick;

    let rows: Vec<_> = (0..PARTIAL_ROWS)
        .map(|r| {
            let dep = (r, (r == active_row).then_some(tick));
            memoize(dep, |&(row_idx, active_tick)| {
                let (eff_active, eff_tick) = match active_tick {
                    Some(t) => (row_idx, t),
                    None => ((row_idx + 1) % PARTIAL_ROWS, 0),
                };
                let label_color = rgb_color([200, 204, 212]);
                let card_bg = Color::from_rgb8(245, 245, 248);

                let cards: Vec<_> = (0..PARTIAL_COLS)
                    .map(|c| {
                        let val = partial_card_value(row_idx, c, eff_active, eff_tick);
                        let bar_w = f64::from(partial_bar_width(val));
                        let bar_color = rgb_color(partial_bar_color_rgb(val));

                        let inner = flex_col((
                            leaf_box(36.0, 4.0, label_color),
                            leaf_box(bar_w, 6.0, bar_color),
                        ))
                        .gap(1.px())
                        .padding(Padding::all(3.px()))
                        .background_color(card_bg)
                        .corner_radius(4.px())
                        .width(74.px())
                        .height(20.px());

                        flex_row((inner,))
                            .padding(Padding::all(2.px()))
                            .width(78.px())
                            .height(24.px())
                    })
                    .collect();

                flex_row(cards).height(24.px())
            })
        })
        .collect();

    flex_col(rows)
        .padding(Padding::all(8.px()))
        .background_color(Color::WHITE)
}

fn build_full_update(state: &AppState) -> impl WidgetView<AppState> {
    let tick = state.tick;
    let rows: Vec<_> = (0..FULL_ROWS)
        .map(|r| {
            let cells: Vec<_> = (0..FULL_COLS)
                .map(|c| {
                    let w = f64::from(full_box_width(r, c, tick));
                    let color = rgb_color(full_box_color_rgb(r, c, tick));
                    leaf_box(w, 20.0, color)
                })
                .collect();
            flex_row(cells)
                .gap(4.px())
                .padding(Padding::all(2.px()))
                .height(24.px())
        })
        .collect();

    flex_col(rows)
        .padding(Padding::all(8.px()))
        .background_color(Color::WHITE)
}

fn build_root(state: &AppState) -> MasonryRoot<AppState> {
    match state.scenario {
        Scenario::ScrollList => MasonryRoot::new(build_scroll_list(state)),
        Scenario::PartialUpdate => MasonryRoot::new(build_partial_update(state)),
        Scenario::FullUpdate => MasonryRoot::new(build_full_update(state)),
        Scenario::Idle => MasonryRoot::new(flex_col(()).background_color(Color::WHITE)),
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
        "xilem",
        "0.5.0",
        "view diff (memoize) + Masonry layout + imaging::record::Scene (no GPU, text-free)",
        "none (text-free UI workload)",
        config,
        results,
    )
    .print_json();
}

fn run_one(scenario: Scenario, config: RunConfig) -> ScenarioResult {
    let mut state = AppState {
        scenario,
        viewport_height_px: config.viewport.1 as f64,
        offset_px: 0.0,
        tick: 0,
    };
    let rt = Arc::new(
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("tokio runtime"),
    );
    let mut view_ctx = ViewCtx::new(Arc::new(NoopProxy), rt);
    let mut prev_root = build_root(&state);
    let (initial_widget, mut root_state) = prev_root.build(&mut view_ctx, &mut state);

    let mut harness = TestHarness::create_with_size(
        default_property_set(),
        initial_widget.0.new_widget,
        LogicalSize::new(config.viewport.0, config.viewport.1),
    );
    let _ = harness.render_root().redraw();

    let range = (LIST_ITEMS as f64 * LIST_ROW_PX - config.viewport.1 as f64).max(1.0);
    let mut frame_index: u64 = 0;

    measure_scenario(scenario, config, |frames| {
        for _ in 0..frames {
            match scenario {
                Scenario::ScrollList => {
                    let elapsed = frame_index as f64 * FRAME_STEP.as_secs_f64();
                    state.offset_px = (elapsed * SCROLL_SPEED_PX_PER_SECOND) % range;
                }
                Scenario::PartialUpdate | Scenario::FullUpdate => {
                    state.tick = frame_index;
                }
                Scenario::Idle => {}
            }
            let next_root = build_root(&state);
            next_root.rebuild(
                &prev_root,
                &mut root_state,
                &mut view_ctx,
                harness.render_root(),
                &mut state,
            );
            prev_root = next_root;
            let (visual_layers, _) = harness.render_root().redraw();
            black_box(visual_layers);
            frame_index += 1;
        }
    })
}
