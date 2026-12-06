//! egui pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! immediate-mode build, layout, and mesh tessellation — text-free).

use std::hint::black_box;

use bench_common::{
    AdapterCli, BOX_COLS, BOX_ROWS, CountingAllocator, FRAME_STEP, FrameworkReport, GRID_COLS,
    GRID_ROWS, LIST_ITEMS, LIST_ROW_PX, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, box_color_rgb, card_bar_color_rgb, card_bar_width, card_value,
    list_row_bar_width, list_row_color_rgb, measure_scenario,
};
use clap::Parser;
use egui::{Color32, Context, Frame, Margin, Pos2, RawInput, Rect, ScrollArea, Vec2};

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
        "egui",
        "0.37.0",
        "build + layout + tessellate (no GPU, text-free)",
        "none (text-free UI workload)",
        config,
        results,
    )
    .print_json();
}

fn run_one(scenario: Scenario, config: RunConfig) -> ScenarioResult {
    let ctx = Context::default();
    let screen_rect = Rect::from_min_size(
        Pos2::ZERO,
        Vec2::new(config.viewport.0 as f32, config.viewport.1 as f32),
    );
    let mut frame_index: u64 = 0;

    measure_scenario(scenario, config, |frames| {
        for _ in 0..frames {
            let elapsed_secs = frame_index as f64 * FRAME_STEP.as_secs_f64();
            let raw_input = RawInput {
                screen_rect: Some(screen_rect),
                time: Some(elapsed_secs),
                ..Default::default()
            };

            let output = ctx.run_ui(raw_input, |ui| match scenario {
                Scenario::ScrollList => {
                    draw_scroll_list(ui, config.viewport.1 as f64, elapsed_secs);
                }
                Scenario::DenseLayout => {
                    draw_dense_layout(ui, frame_index);
                }
                Scenario::DenseBoxes => {
                    draw_dense_boxes(ui, frame_index);
                }
                Scenario::Idle => {
                    draw_idle(ui);
                }
            });

            // Stage 2: tessellate paint shapes into GPU-ready meshes on CPU.
            let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
            black_box(primitives);
            frame_index += 1;
        }
    })
}

fn draw_scroll_list(ui: &mut egui::Ui, viewport_height_px: f64, elapsed_secs: f64) {
    let range = (LIST_ITEMS as f64 * LIST_ROW_PX - viewport_height_px).max(1.0);
    let offset = ((elapsed_secs * SCROLL_SPEED_PX_PER_SECOND) % range) as f32;

    egui::CentralPanel::default()
        .frame(Frame::new().fill(Color32::WHITE).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ScrollArea::vertical()
                .vertical_scroll_offset(offset)
                .show_rows(ui, LIST_ROW_PX as f32, LIST_ITEMS, |ui, row_range| {
                    for index in row_range {
                        let bar_w = list_row_bar_width(index);
                        let [r, g, b] = list_row_color_rgb(index);
                        ui.allocate_ui_with_layout(
                            Vec2::new(1200.0, LIST_ROW_PX as f32),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                Frame::new()
                                    .fill(Color32::from_rgb(r, g, b))
                                    .outer_margin(Margin::same(6))
                                    .show(ui, |ui| {
                                        ui.allocate_exact_size(
                                            Vec2::new(bar_w, 12.0),
                                            egui::Sense::empty(),
                                        );
                                    });
                            },
                        );
                    }
                });
        });
}

fn draw_dense_layout(ui: &mut egui::Ui, tick: u64) {
    let active_row = (tick as usize) % GRID_ROWS;
    let label_color = Color32::from_rgb(200, 204, 212);
    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(Color32::WHITE)
                .inner_margin(Margin::same(8)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for r in 0..GRID_ROWS {
                ui.horizontal(|ui| {
                    for c in 0..GRID_COLS {
                        let val = card_value(r, c, active_row, tick);
                        let bar_w = card_bar_width(val);
                        let [br, bg, bb] = card_bar_color_rgb(val);
                        Frame::new()
                            .fill(Color32::from_rgb(245, 245, 248))
                            .corner_radius(6.0)
                            .outer_margin(Margin::same(4))
                            .inner_margin(Margin::same(6))
                            .show(ui, |ui| {
                                ui.set_min_size(Vec2::new(128.0, 38.0));
                                ui.set_max_size(Vec2::new(128.0, 38.0));
                                ui.vertical(|ui| {
                                    Frame::new().fill(label_color).show(ui, |ui| {
                                        ui.allocate_exact_size(
                                            Vec2::new(84.0, 10.0),
                                            egui::Sense::empty(),
                                        );
                                    });
                                    Frame::new()
                                        .fill(Color32::from_rgb(br, bg, bb))
                                        .outer_margin(Margin::same(2))
                                        .show(ui, |ui| {
                                            ui.allocate_exact_size(
                                                Vec2::new(bar_w, 10.0),
                                                egui::Sense::empty(),
                                            );
                                        });
                                });
                            });
                    }
                });
            }
        });
}

fn draw_dense_boxes(ui: &mut egui::Ui, tick: u64) {
    let active_row = (tick as usize) % BOX_ROWS;
    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(Color32::WHITE)
                .inner_margin(Margin::same(8)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for r in 0..BOX_ROWS {
                ui.horizontal(|ui| {
                    for c in 0..BOX_COLS {
                        let [cr, cg, cb] = box_color_rgb(r, c, active_row, tick);
                        Frame::new()
                            .fill(Color32::from_rgb(cr, cg, cb))
                            .outer_margin(Margin::same(3))
                            .show(ui, |ui| {
                                ui.allocate_exact_size(Vec2::new(66.0, 50.0), egui::Sense::empty());
                            });
                    }
                });
            }
        });
}

fn draw_idle(ui: &mut egui::Ui) {
    egui::CentralPanel::default()
        .frame(Frame::new().fill(Color32::WHITE).inner_margin(Margin::ZERO))
        .show(ui, |_ui| {});
}
