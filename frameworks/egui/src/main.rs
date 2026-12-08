//! egui pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! immediate-mode build, layout, and mesh tessellation — text-free).

use std::hint::black_box;

use bench_common::{
    AdapterCli, CountingAllocator, FRAME_STEP, FULL_COLS, FULL_ROWS, FrameworkReport, LIST_ITEMS,
    LIST_ROW_PX, PARTIAL_COLS, PARTIAL_ROWS, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, full_box_color_rgb, full_box_width, list_row_badge_color_rgb,
    list_row_bar_width, list_row_color_rgb, list_row_sub_bar_width, list_row_sub_color_rgb,
    measure_scenario, partial_bar_color_rgb, partial_bar_width, partial_card_value,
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
                Scenario::PartialUpdate => {
                    draw_partial_update(ui, frame_index);
                }
                Scenario::FullUpdate => {
                    draw_full_update(ui, frame_index);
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
                        let [br, bg, bb] = list_row_badge_color_rgb(index);
                        let bar_w = list_row_bar_width(index);
                        let [r, g, b] = list_row_color_rgb(index);
                        let sub_w = list_row_sub_bar_width(index);
                        let [sr, sg, sb] = list_row_sub_color_rgb(index);
                        ui.allocate_ui_with_layout(
                            Vec2::new(1200.0, LIST_ROW_PX as f32),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add_space(6.0);
                                let (badge_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(18.0, 18.0),
                                    egui::Sense::empty(),
                                );
                                ui.painter().rect_filled(
                                    badge_rect.shrink(2.0),
                                    0.0,
                                    Color32::from_rgb(br, bg, bb),
                                );

                                let (bar_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(bar_w + 4.0, 16.0),
                                    egui::Sense::empty(),
                                );
                                ui.painter().rect_filled(
                                    bar_rect.shrink(2.0),
                                    0.0,
                                    Color32::from_rgb(r, g, b),
                                );

                                let (sub_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(sub_w + 4.0, 14.0),
                                    egui::Sense::empty(),
                                );
                                ui.painter().rect_filled(
                                    sub_rect.shrink(2.0),
                                    0.0,
                                    Color32::from_rgb(sr, sg, sb),
                                );
                            },
                        );
                    }
                });
        });
}

fn draw_partial_update(ui: &mut egui::Ui, tick: u64) {
    let active_row = (tick as usize) % PARTIAL_ROWS;
    let label_color = Color32::from_rgb(200, 204, 212);
    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(Color32::WHITE)
                .inner_margin(Margin::same(8)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for r in 0..PARTIAL_ROWS {
                ui.horizontal(|ui| {
                    for c in 0..PARTIAL_COLS {
                        let val = partial_card_value(r, c, active_row, tick);
                        let bar_w = partial_bar_width(val);
                        let [br, bg, bb] = partial_bar_color_rgb(val);
                        Frame::new()
                            .fill(Color32::from_rgb(245, 245, 248))
                            .corner_radius(4.0)
                            .outer_margin(Margin::same(2))
                            .inner_margin(Margin::same(3))
                            .show(ui, |ui| {
                                ui.set_min_size(Vec2::new(68.0, 14.0));
                                ui.set_max_size(Vec2::new(68.0, 14.0));
                                ui.vertical(|ui| {
                                    let (label_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(36.0, 4.0),
                                        egui::Sense::empty(),
                                    );
                                    ui.painter().rect_filled(label_rect, 0.0, label_color);

                                    let (bar_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(bar_w + 2.0, 8.0),
                                        egui::Sense::empty(),
                                    );
                                    ui.painter().rect_filled(
                                        bar_rect.shrink(1.0),
                                        0.0,
                                        Color32::from_rgb(br, bg, bb),
                                    );
                                });
                            });
                    }
                });
            }
        });
}

fn draw_full_update(ui: &mut egui::Ui, tick: u64) {
    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(Color32::WHITE)
                .inner_margin(Margin::same(8)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for r in 0..FULL_ROWS {
                ui.horizontal(|ui| {
                    for c in 0..FULL_COLS {
                        let w = full_box_width(r, c, tick);
                        let [cr, cg, cb] = full_box_color_rgb(r, c, tick);
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(w + 4.0, 24.0),
                            egui::Sense::empty(),
                        );
                        ui.painter().rect_filled(
                            rect.shrink(2.0),
                            0.0,
                            Color32::from_rgb(cr, cg, cb),
                        );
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
