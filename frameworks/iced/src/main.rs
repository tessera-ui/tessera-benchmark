//! iced pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! view + layout + draw quad command recording — no tiny-skia pixel rasterization, text-free).

use std::hint::black_box;

use bench_common::{
    AdapterCli, CountingAllocator, FRAME_STEP, FULL_COLS, FULL_ROWS, FrameworkReport, LIST_ITEMS,
    LIST_ROW_PX, PARTIAL_COLS, PARTIAL_ROWS, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, full_box_color_rgb, full_box_width, list_row_badge_color_rgb,
    list_row_bar_width, list_row_color_rgb, list_row_sub_bar_width, list_row_sub_color_rgb,
    measure_scenario, partial_bar_color_rgb, partial_bar_width, partial_card_value,
};
use clap::Parser;
use iced_core::{
    Alignment, Background, Border, Color, Element, Length, Padding, Rectangle, Size, Theme,
    Transformation, mouse, renderer,
};
use iced_runtime::user_interface::{self, UserInterface};
use iced_widget::{column, container, lazy, row, space};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Lightweight Stage-2 command-recording `Renderer` for iced.
///
/// Records emitted `Quad` + `Background` primitives without running `tiny-skia`
/// CPU pixel rasterization (Stage 3), matching Tessera's RenderGraph / GPUI's Scene.
#[derive(Default)]
struct QuadRenderer {
    quads: Vec<(renderer::Quad, Background)>,
    layer_depth: usize,
    transform_depth: usize,
}

impl iced_core::Renderer for QuadRenderer {
    fn start_layer(&mut self, _bounds: Rectangle) {
        self.layer_depth += 1;
    }

    fn end_layer(&mut self) {
        self.layer_depth = self.layer_depth.saturating_sub(1);
    }

    fn start_transformation(&mut self, _transformation: Transformation) {
        self.transform_depth += 1;
    }

    fn end_transformation(&mut self) {
        self.transform_depth = self.transform_depth.saturating_sub(1);
    }

    fn fill_quad(&mut self, quad: renderer::Quad, background: impl Into<Background>) {
        self.quads.push((quad, background.into()));
    }

    fn reset(&mut self, _new_bounds: Rectangle) {
        self.quads.clear();
        self.layer_depth = 0;
        self.transform_depth = 0;
    }

    fn allocate_image(
        &mut self,
        _handle: &iced_core::image::Handle,
        _callback: impl FnOnce(Result<iced_core::image::Allocation, iced_core::image::Error>)
        + Send
        + 'static,
    ) {
    }
}

type BenchElement<'a> = Element<'a, (), Theme, QuadRenderer>;

fn rgb_color([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb8(r, g, b)
}

fn colored_box<'a>(width: f32, height: f32, color: Color) -> BenchElement<'a> {
    container(space().width(Length::Fixed(width)).height(Length::Fixed(height)))
        .style(move |_theme: &Theme| container::Style {
            background: Some(Background::Color(color)),
            ..Default::default()
        })
        .into()
}

fn view_scroll_list<'a>(viewport_height_px: f64, offset_px: f64) -> BenchElement<'a> {
    let first = ((offset_px / LIST_ROW_PX).floor() as usize).min(LIST_ITEMS.saturating_sub(1));
    let visible = ((viewport_height_px / LIST_ROW_PX).ceil() as usize + 2)
        .min(LIST_ITEMS.saturating_sub(first));

    let rows: Vec<BenchElement<'a>> = (first..first + visible)
        .map(|index| {
            let badge_color = rgb_color(list_row_badge_color_rgb(index));
            let bar_w = list_row_bar_width(index);
            let bar_color = rgb_color(list_row_color_rgb(index));
            let sub_w = list_row_sub_bar_width(index);
            let sub_color = rgb_color(list_row_sub_color_rgb(index));

            container(
                row![
                    colored_box(14.0, 14.0, badge_color),
                    colored_box(bar_w, 12.0, bar_color),
                    colored_box(sub_w, 10.0, sub_color),
                ]
                .spacing(4.0)
                .align_y(Alignment::Center),
            )
            .width(Length::Fixed(1200.0))
            .height(Length::Fixed(LIST_ROW_PX as f32))
            .padding(6.0)
            .into()
        })
        .collect();

    container(column(rows))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            ..Default::default()
        })
        .into()
}

fn view_partial_update<'a>(tick: u64) -> BenchElement<'a> {
    let active_row = (tick as usize) % PARTIAL_ROWS;
    let label_color = rgb_color([200, 204, 212]);
    let card_bg = Color::from_rgb8(245, 245, 248);

    let rows: Vec<BenchElement<'a>> = (0..PARTIAL_ROWS)
        .map(|r| {
            let dep = (r, (r == active_row).then_some(tick));
            lazy(dep, move |&(row_idx, active_tick)| {
                let (eff_active, eff_tick) = match active_tick {
                    Some(t) => (row_idx, t),
                    None => ((row_idx + 1) % PARTIAL_ROWS, 0),
                };
                let cards: Vec<Element<'static, (), Theme, QuadRenderer>> = (0..PARTIAL_COLS)
                    .map(|c| {
                        let val = partial_card_value(row_idx, c, eff_active, eff_tick);
                        let bar_w = partial_bar_width(val);
                        let bar_color = rgb_color(partial_bar_color_rgb(val));

                        container(
                            container(
                                column![
                                    colored_box(36.0, 4.0, label_color),
                                    container(colored_box(bar_w, 6.0, bar_color)).padding(1.0),
                                ]
                                .spacing(0.0),
                            )
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .padding(3.0)
                            .style(move |_theme: &Theme| container::Style {
                                background: Some(Background::Color(card_bg)),
                                border: Border {
                                    radius: 4.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                        )
                        .width(Length::Fixed(78.0))
                        .height(Length::Fixed(24.0))
                        .padding(2.0)
                        .into()
                    })
                    .collect();

                row(cards).height(Length::Fixed(24.0))
            })
            .into()
        })
        .collect();

    container(column(rows))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(8.0)
        .style(|_theme: &Theme| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            ..Default::default()
        })
        .into()
}

fn view_full_update<'a>(tick: u64) -> BenchElement<'a> {
    let rows: Vec<BenchElement<'a>> = (0..FULL_ROWS)
        .map(|r| {
            let cells: Vec<BenchElement<'a>> = (0..FULL_COLS)
                .map(|c| {
                    let w = full_box_width(r, c, tick);
                    let color = rgb_color(full_box_color_rgb(r, c, tick));
                    colored_box(w, 20.0, color)
                })
                .collect();
            container(row(cells).spacing(4.0))
                .height(Length::Fixed(24.0))
                .padding(Padding {
                    top: 2.0,
                    right: 2.0,
                    bottom: 2.0,
                    left: 2.0,
                })
                .into()
        })
        .collect();

    container(column(rows))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(8.0)
        .style(|_theme: &Theme| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            ..Default::default()
        })
        .into()
}

fn view_idle<'a>() -> BenchElement<'a> {
    container(space().width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_theme: &Theme| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            ..Default::default()
        })
        .into()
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
        "iced",
        "0.14.2",
        "view + lazy + layout + quad draw recording (no GPU/tiny-skia, text-free)",
        "none (text-free UI workload)",
        config,
        results,
    )
    .print_json();
}

fn run_one(scenario: Scenario, config: RunConfig) -> ScenarioResult {
    let bounds = Size::new(config.viewport.0 as f32, config.viewport.1 as f32);
    let theme = Theme::Light;
    let style = renderer::Style::default();
    let mut renderer = QuadRenderer::default();
    let mut cache = Some(user_interface::Cache::new());

    let range = (LIST_ITEMS as f64 * LIST_ROW_PX - config.viewport.1 as f64).max(1.0);
    let mut frame_index: u64 = 0;

    measure_scenario(scenario, config, |frames| {
        for _ in 0..frames {
            let root = match scenario {
                Scenario::ScrollList => {
                    let elapsed = frame_index as f64 * FRAME_STEP.as_secs_f64();
                    let offset = (elapsed * SCROLL_SPEED_PX_PER_SECOND) % range;
                    view_scroll_list(config.viewport.1 as f64, offset)
                }
                Scenario::PartialUpdate => view_partial_update(frame_index),
                Scenario::FullUpdate => view_full_update(frame_index),
                Scenario::Idle => view_idle(),
            };

            let mut ui = UserInterface::build(
                root,
                bounds,
                cache.take().expect("iced cache missing"),
                &mut renderer,
            );
            ui.draw(&mut renderer, &theme, &style, mouse::Cursor::Unavailable);
            black_box(renderer.quads.len());
            cache = Some(ui.into_cache());
            frame_index += 1;
        }
    })
}
