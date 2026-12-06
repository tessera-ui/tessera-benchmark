//! Tessera pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! build, state/replay, layout, text shaping, draw pass, and RenderGraph).

use bench_common::{
    AdapterCli, BOX_COLS, BOX_ROWS, CountingAllocator, FRAME_STEP, FrameworkReport, GRID_COLS,
    GRID_ROWS, LIST_ITEMS, LIST_ROW_PX, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, box_color_rgb, card_value, format_list_row, measure_scenario,
};
use clap::Parser;
use tessera_components::{
    column::column,
    md3::{
        lazy_list::{LazyListController, lazy_column},
        surface::surface,
        text::text,
        theme::material_theme,
    },
    modifier::ModifierExt as _,
    row::row,
    spacer::spacer,
};
use tessera_foundation::modifier::ModifierExt as _;
use tessera_ui::{
    Color, Dp, Modifier, launch_once, remember, tessera, testing::UiTest, with_frame_time,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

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
        "4.0.0@d5d818e9",
        "build + layout + text + draw/RenderGraph (no GPU)",
        "real (cosmic-text/harfrust)",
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
        Scenario::DenseLayout => {
            dense_layout_scene();
        }
        Scenario::DenseBoxes => {
            dense_boxes_scene();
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
            text(format_list_row(index))
                .size(Dp::from_pixels_f64(14.0))
                .color(Color::new(0.015996294, 0.015996294, 0.015996294, 1.0))
                .modifier(Modifier::new().size(
                    Dp::from_pixels_f64(1200.0),
                    Dp::from_pixels_f64(LIST_ROW_PX),
                ));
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

    let frame_count = tick.get();
    let active_row = (frame_count as usize) % GRID_ROWS;

    column()
        .modifier(Modifier::new().fill_max_size().padding_all(Dp(8.0)))
        .children(move || {
            for r in 0..GRID_ROWS {
                row()
                    .modifier(Modifier::new().fill_max_width())
                    .children(move || {
                        for c in 0..GRID_COLS {
                            let idx = r * GRID_COLS + c;
                            let val = card_value(r, c, active_row, frame_count);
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
fn dense_boxes_scene() {
    let tick = remember(|| 0_u64);
    launch_once(async move {
        loop {
            let _ = with_frame_time(|now| now).await;
            tick.with_mut(|value| *value += 1);
        }
    });

    let frame_count = tick.get();
    let active_row = (frame_count as usize) % BOX_ROWS;

    column()
        .modifier(Modifier::new().fill_max_size().padding_all(Dp(8.0)))
        .children(move || {
            for r in 0..BOX_ROWS {
                row()
                    .modifier(Modifier::new().fill_max_width())
                    .children(move || {
                        for c in 0..BOX_COLS {
                            let [cr, cg, cb] = box_color_rgb(r, c, active_row, frame_count);
                            let color = Color::new(
                                f32::from(cr) / 255.0,
                                f32::from(cg) / 255.0,
                                f32::from(cb) / 255.0,
                                1.0,
                            );
                            spacer().modifier(
                                Modifier::new()
                                    .size(Dp(72.0), Dp(56.0))
                                    .padding_all(Dp(3.0))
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
