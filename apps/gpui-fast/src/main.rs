use std::ops::Range;
use std::time::{Duration, Instant};

use gpui_platform::application;

use gpui::{
    App, Bounds, Context, Render, UniformListScrollHandle, Window, WindowBounds,
    WindowOptions, div, prelude::*, px, rgb, size, uniform_list,
};

const ROW_COUNT: usize = 6_000;
const ROW_HEIGHT: f32 = 24.0;

#[derive(Clone, Copy)]
enum Scenario {
    Scroll,
    Idle,
}

impl Scenario {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "scroll" => Ok(Self::Scroll),
            "idle" => Ok(Self::Idle),
            _ => Err(format!("unknown benchmark scenario: {value}")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Scroll => "scroll",
            Self::Idle => "idle",
        }
    }
}

struct Benchmark {
    scenario: Scenario,
    driver: gpui::Entity<Driver>,
    scroll: UniformListScrollHandle,
}

struct Driver {
    scenario: Scenario,
    warmup: Duration,
    duration: Duration,
    created: Instant,
    previous: Option<Instant>,
    started: Option<Instant>,
    ready: bool,
    intervals_ns: Vec<u64>,
    scroll: UniformListScrollHandle,
}

impl Driver {
    fn new(
        scenario: Scenario,
        warmup: Duration,
        duration: Duration,
        scroll: UniformListScrollHandle,
    ) -> Self {
        Self {
            scenario,
            warmup,
            duration,
            created: Instant::now(),
            previous: None,
            started: None,
            ready: false,
            intervals_ns: Vec::new(),
            scroll,
        }
    }

    fn on_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        if !self.ready && now.saturating_duration_since(self.created) >= self.warmup {
            self.ready = true;
            self.started = Some(now);
            self.previous = Some(now);
            println!(
                "{}",
                serde_json::json!({"type":"ready","framework":"gpui-fast","scenario":self.scenario.name()})
            );
        } else if self.ready {
            if let Some(previous) = self.previous.replace(now) {
                self.intervals_ns
                    .push(now.saturating_duration_since(previous).as_nanos() as u64);
            }
        }
        if self
            .started
            .is_some_and(|start| now.saturating_duration_since(start) >= self.duration)
        {
            println!(
                "{}",
                serde_json::json!({"type":"result","frames_ns":self.intervals_ns,"app_metrics":{
                    "adapter":"gpui-fast","window_physical_px":[1280,800],
                    "list_items":if matches!(self.scenario,Scenario::Scroll){ROW_COUNT}else{0}
                }})
            );
            window.remove_window();
            cx.quit();
            return;
        }
        if let Scenario::Scroll = self.scenario {
            let maximum = (ROW_COUNT as f32 * ROW_HEIGHT - 800.0).max(1.0);
            let seconds = self
                .started
                .map_or(0.0, |start| now.duration_since(start).as_secs_f32());
            let offset = (seconds * 72.0 % maximum) / window.scale_factor();
            self.scroll
                .0
                .borrow()
                .base_handle
                .set_offset(gpui::point(px(0.0), px(-offset)));
        }
        if matches!(self.scenario, Scenario::Scroll) || !self.ready {
            cx.notify();
        }
    }
}
impl Render for Driver {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        cx.on_next_frame(window, |this, window, cx| this.on_frame(window, cx));
        div().w(px(0.0)).h(px(0.0))
    }
}

impl Benchmark {
    fn new(scenario: Scenario, warmup: Duration, duration: Duration, cx: &mut App) -> Self {
        let scroll = UniformListScrollHandle::new();
        let driver = cx.new(|cx| {
            cx.notify();
            Driver::new(scenario, warmup, duration, scroll.clone())
        });
        Self {
            scenario,
            driver,
            scroll,
        }
    }
}

impl Render for Benchmark {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row_height = ROW_HEIGHT / window.scale_factor();
        let font_size = 14.0 / window.scale_factor();
        match self.scenario {
            Scenario::Idle => div()
                .size_full()
                .bg(rgb(0xffffff))
                .child(self.driver.clone()),
            Scenario::Scroll => div()
                .size_full()
                .bg(rgb(0xffffff))
                .child(self.driver.clone())
                .child(
                    uniform_list(
                        "benchmark-list",
                        ROW_COUNT,
                        cx.processor(move |_, range: Range<usize>, _, _| {
                            range
                                .map(|row| {
                                    div()
                                        .id(row)
                                        .h(px(row_height))
                                        .flex()
                                        .items_center()
                                        .text_size(px(font_size))
                                        .text_color(rgb(0x222222))
                                        .child(format!(
                                            "Row {row:04} | item {:08x}",
                                            (row as u32).wrapping_mul(2_654_435_761)
                                        ))
                                })
                                .collect()
                        }),
                    )
                    .size_full()
                    .track_scroll(&self.scroll),
                ),
        }
    }
}

fn argument(name: &str, default: &str) -> String {
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == name {
            if let Some(value) = arguments.next() {
                return value;
            }
        }
    }
    default.to_owned()
}

fn main() {
    let scenario_name = argument("--benchmark-scenario", "idle");
    let scenario = Scenario::parse(&scenario_name).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    let warmup = Duration::from_secs(
        argument("--benchmark-warmup-seconds", "2")
            .parse()
            .unwrap_or(2),
    );
    let duration = Duration::from_secs(
        argument("--benchmark-duration-seconds", "8")
            .parse()
            .unwrap_or(8),
    );
    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        if let Err(error) = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                window.set_window_title("UI Framework Benchmark — GPUI");
                cx.new(|cx| {
                    let benchmark = Benchmark::new(scenario, warmup, duration, cx);
                    cx.notify();
                    benchmark
                })
            },
        ) {
            eprintln!("failed to open benchmark window: {error}");
        }
        cx.activate(true);
    });
}
