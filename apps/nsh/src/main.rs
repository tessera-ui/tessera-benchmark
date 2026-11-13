use nsh_core::{element::desktop::close_window, prelude::*};
use nsh_platform_windows::{AppOptions, AppSource, Root, run_app};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::OnceLock,
    time::{Duration, Instant},
};
const ROWS: usize = 6_000;
#[derive(Clone, Copy)]
enum Scenario {
    Scroll,
    Idle,
}
impl Scenario {
    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "scroll" => Ok(Self::Scroll),
            "idle" => Ok(Self::Idle),
            _ => Err(format!("unknown benchmark scenario: {name}")),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Scroll => "scroll",
            Self::Idle => "idle",
        }
    }
}
#[derive(Clone, Copy)]
struct Config {
    scenario: Scenario,
    warmup: Duration,
    duration: Duration,
}
static CONFIG: OnceLock<Config> = OnceLock::new();
struct Measurement {
    created: Instant,
    started: Option<Instant>,
    previous: Option<Instant>,
    intervals: Vec<u64>,
}
fn report(config: Config, intervals: &[u64]) {
    let size = window();
    let scale = pixel_ratio();
    let physical = [
        (size.width.0 * scale).round() as u32,
        (size.height.0 * scale).round() as u32,
    ];
    println!(
        "{}",
        serde_json::json!({"type":"result","frames_ns":intervals,"app_metrics":{
            "adapter":"nsh-windows-rust","window_physical_px":physical,
            "list_items":if matches!(config.scenario,Scenario::Scroll){ROWS}else{0}
        }})
    );
    close_window();
}
fn tick(
    config: Config,
    state: Rc<RefCell<Measurement>>,
    list: ElementRef,
) {
    request_animation_frame(move |now| {
        let mut measured = state.borrow_mut();
        if measured.started.is_none()
            && now.saturating_duration_since(measured.created) >= config.warmup
        {
            measured.started = Some(now);
            measured.previous = Some(now);
            println!(
                "{}",
                serde_json::json!({"type":"ready","framework":"nsh","scenario":config.scenario.name()})
            );
        } else if let Some(started) = measured.started {
            if let Some(previous) = measured.previous.replace(now) {
                measured
                    .intervals
                    .push(now.saturating_duration_since(previous).as_nanos() as u64);
            }
            if now.saturating_duration_since(started) >= config.duration {
                report(config, &measured.intervals);
                return;
            }
        }
        if let Some(started) = measured.started {
            let max = (ROWS as f32 * 24.0 - 800.0).max(1.0);
            let offset = (now.saturating_duration_since(started).as_secs_f32() * 72.0) % max;
            list.scroll_to_offset(px(offset / pixel_ratio()), false);
        }
        drop(measured);
        tick(config, state, list);
    });
}
#[component]
fn Benchmark() -> impl IntoElement {
    let config = *CONFIG.get().expect("benchmark config");
    if matches!(config.scenario, Scenario::Idle) {
        set_timeout(config.warmup, move || {
            println!(
                "{}",
                serde_json::json!({"type":"ready","framework":"nsh","scenario":"idle"})
            );
            set_timeout(config.duration, move || report(config, &[]));
        });
        return view().size_full().bg(rgb(0xffffff)).into_element();
    }
    let scale = pixel_ratio().max(1.0);
    let list = element_ref();
    let state = Rc::new(RefCell::new(Measurement {
        created: Instant::now(),
        started: None,
        previous: None,
        intervals: Vec::new(),
    }));
    tick(config, state, list);
    view()
        .size_full()
        .bg(rgb(0xffffff))
        .child(
            virtual_list(ROWS, move |at| {
                view()
                    .h(px(24.0 / scale))
                    .flex_row()
                    .items_center()
                    .text_size(px(14.0 / scale))
                    .text_color(rgb(0x222222))
                    .child(text(move || {
                        let row = at.index();
                        format!(
                            "Row {row:04} | item {:08x}",
                            (row as u32).wrapping_mul(2_654_435_761)
                        )
                    }))
            })
            .estimated_item_size(px(24.0 / scale))
            .size_full()
            .element_ref(&list),
        )
        .into_element()
}
fn argument(name: &str, default: &str) -> String {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == name {
            return args.next().unwrap_or_else(|| default.to_owned());
        }
    }
    default.to_owned()
}
fn main() -> std::process::ExitCode {
    let name = argument("--benchmark-scenario", "idle");
    let scenario = Scenario::parse(&name).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2)
    });
    CONFIG
        .set(Config {
            scenario,
            warmup: Duration::from_secs(
                argument("--benchmark-warmup-seconds", "2")
                    .parse()
                    .unwrap_or(2),
            ),
            duration: Duration::from_secs(
                argument("--benchmark-duration-seconds", "8")
                    .parse()
                    .unwrap_or(8),
            ),
        })
        .ok()
        .expect("config set once");
    run_app(
        AppSource::Rust(Root::new::<Benchmark>(|| ())),
        AppOptions {
            app_id: "dev.nsh.benchmark".to_owned(),
            title: "UI Framework Benchmark - NSH".to_owned(),
            size: (1280, 800),
            ..AppOptions::default()
        },
    )
}
