//! Tessera pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! build, state/replay, layout, draw pass, and RenderGraph — text-free).

use bench_common::{
    AdapterCli, CountingAllocator, FRAME_STEP, FULL_COLS, FULL_ROWS, FrameworkReport, LIST_ITEMS,
    LIST_ROW_PX, PARTIAL_COLS, PARTIAL_ROWS, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, full_box_color_rgb, full_box_width, list_row_badge_color_rgb,
    list_row_bar_width, list_row_color_rgb, list_row_sub_bar_width, list_row_sub_color_rgb,
    measure_scenario, partial_bar_color_rgb, partial_bar_width, partial_card_value,
};
use clap::Parser;
use tessera_components::{
    column::column,
    md3::{
        lazy_list::{LazyListController, lazy_column},
        surface::surface,
        theme::material_theme,
    },
    modifier::ModifierExt as _,
    row::row,
    spacer::spacer,
};
use tessera_foundation::modifier::ModifierExt as _;
use tessera_ui::{
    Color, Dp, Modifier, State, launch_once, remember, tessera, testing::UiTest, with_frame_time,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn rgb_color([r, g, b]: [u8; 3]) -> Color {
    Color::new(
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    )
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
        "tessera",
        "4.0.0@latest",
        "build + layout + draw/RenderGraph (no GPU, text-free)",
        "none (text-free UI workload)",
        config,
        results,
    )
    .print_json();
}

fn run_one(scenario: Scenario, config: RunConfig) -> ScenarioResult {
    let viewport = config.viewport;
    let mut test = UiTest::new()
        .viewport(viewport.0, viewport.1)
        .frame_step(FRAME_STEP)
        .with_render_graph()
        .content(move || {
            scene_root(scenario, viewport.1 as f64);
        });

    measure_scenario(scenario, config, |frames| {
        let _ = test.frames(frames);
    })
}

#[tessera]
fn scene_root(scenario: Scenario, viewport_height_px: f64) {
    material_theme().child(move || match scenario {
        Scenario::ScrollList => {
            scroll_list_scene(viewport_height_px);
        }
        Scenario::PartialUpdate => {
            partial_update_scene();
        }
        Scenario::FullUpdate => {
            full_update_scene();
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
            let badge_color = rgb_color(list_row_badge_color_rgb(index));
            let bar_w = list_row_bar_width(index);
            let bar_color = rgb_color(list_row_color_rgb(index));
            let sub_w = list_row_sub_bar_width(index);
            let sub_color = rgb_color(list_row_sub_color_rgb(index));
            row()
                .modifier(
                    Modifier::new()
                        .size(
                            Dp::from_pixels_f64(1200.0),
                            Dp::from_pixels_f64(LIST_ROW_PX),
                        )
                        .padding_all(Dp(6.0)),
                )
                .children(move || {
                    spacer().modifier(
                        Modifier::new()
                            .size(Dp(18.0), Dp(18.0))
                            .padding_all(Dp(2.0))
                            .background(badge_color),
                    );
                    spacer().modifier(
                        Modifier::new()
                            .size(Dp(f64::from(bar_w) + 4.0), Dp(16.0))
                            .padding_all(Dp(2.0))
                            .background(bar_color),
                    );
                    spacer().modifier(
                        Modifier::new()
                            .size(Dp(f64::from(sub_w) + 4.0), Dp(14.0))
                            .padding_all(Dp(2.0))
                            .background(sub_color),
                    );
                });
        });
}

#[tessera]
fn partial_update_row(row_index: usize, active_tick: State<Option<u64>>, label_color: Color) {
    let tick_opt = active_tick.get();
    let (active_row, frame_count) = match tick_opt {
        Some(t) => (row_index, t),
        None => ((row_index + 1) % PARTIAL_ROWS, 0),
    };
    row()
        .modifier(Modifier::new().fill_max_width())
        .children(move || {
            for c in 0..PARTIAL_COLS {
                let val = partial_card_value(row_index, c, active_row, frame_count);
                let bar_w = partial_bar_width(val);
                let bar_color = rgb_color(partial_bar_color_rgb(val));
                surface()
                    .modifier(
                        Modifier::new()
                            .size(Dp(78.0), Dp(24.0))
                            .padding_all(Dp(2.0)),
                    )
                    .child(move || {
                        column()
                            .modifier(Modifier::new().fill_max_size().padding_all(Dp(3.0)))
                            .children(move || {
                                spacer().modifier(
                                    Modifier::new()
                                        .size(Dp(36.0), Dp(4.0))
                                        .background(label_color),
                                );
                                spacer().modifier(
                                    Modifier::new()
                                        .size(Dp(f64::from(bar_w) + 2.0), Dp(8.0))
                                        .padding_all(Dp(1.0))
                                        .background(bar_color),
                                );
                            });
                    });
            }
        });
}

#[tessera]
fn partial_update_scene() {
    let row_states: [State<Option<u64>>; PARTIAL_ROWS] =
        std::array::from_fn(|r| remember(|| (r == 0).then_some(0_u64)));
    launch_once(async move {
        let mut frame_count = 0_u64;
        loop {
            let _ = with_frame_time(|now| now).await;
            let prev_row = (frame_count as usize) % PARTIAL_ROWS;
            frame_count += 1;
            let next_row = (frame_count as usize) % PARTIAL_ROWS;
            row_states[prev_row].set(None);
            row_states[next_row].set(Some(frame_count));
        }
    });

    let label_color = rgb_color([200, 204, 212]);

    column()
        .modifier(Modifier::new().fill_max_size().padding_all(Dp(8.0)))
        .children(move || {
            for r in 0..PARTIAL_ROWS {
                partial_update_row(r, row_states[r], label_color);
            }
        });
}

#[tessera]
fn full_update_scene() {
    let tick = remember(|| 0_u64);
    launch_once(async move {
        let mut frame_count = 0_u64;
        loop {
            let _ = with_frame_time(|now| now).await;
            frame_count += 1;
            tick.set(frame_count);
        }
    });

    let current_tick = tick.get();
    column()
        .modifier(Modifier::new().fill_max_size().padding_all(Dp(8.0)))
        .children(move || {
            for r in 0..FULL_ROWS {
                row()
                    .modifier(Modifier::new().fill_max_width())
                    .children(move || {
                        for c in 0..FULL_COLS {
                            let w = full_box_width(r, c, current_tick);
                            let color = rgb_color(full_box_color_rgb(r, c, current_tick));
                            spacer().modifier(
                                Modifier::new()
                                    .size(Dp(f64::from(w) + 4.0), Dp(24.0))
                                    .padding_all(Dp(2.0))
                                    .background(color),
                            );
                        }
                    });
            }
        });
}

#[tessera]
fn idle_scene() {
    spacer().modifier(Modifier::new().fill_max_size().background(Color::WHITE));
}
