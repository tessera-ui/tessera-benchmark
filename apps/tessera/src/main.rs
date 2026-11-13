use std::time::Duration;

use serde_json::json;
use tessera_components::{
    ComponentsPackage,
    lazy_list::{LazyListController, lazy_column},
    modifier::ModifierExt as _,
    spacer::spacer,
    text::text,
    theme::material_theme,
};
use tessera_foundation::modifier::ModifierExt as _;
use tessera_ui::{
    Color, Dispatcher, Dp, EntryPoint, Modifier, launch_once, on, remember,
    renderer::{TesseraConfig, WindowConfig},
    tessera,
    time::Instant,
    with_frame_time,
};

const LIST_ITEMS: usize = 6_000;
const LIST_ROW_PX: f64 = 24.0;
const VIEWPORT_HEIGHT_PX: f64 = 800.0;
const SCROLL_SPEED_PX_PER_SECOND: f64 = 72.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Scroll,
    Idle,
}

impl Scenario {
    fn name(self) -> &'static str {
        match self {
            Self::Scroll => "scroll",
            Self::Idle => "idle",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Workload {
    scenario: Scenario,
    warmup: Duration,
    duration: Duration,
}

impl Workload {
    fn from_args() -> Self {
        let scenario = match argument("--benchmark-scenario").as_deref() {
            Some("scroll") => Scenario::Scroll,
            Some("idle") | None => Scenario::Idle,
            Some(other) => panic!("unknown benchmark scenario: {other}"),
        };
        let seconds = |name, default| {
            Duration::from_secs(
                argument(name)
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(default),
            )
        };
        Self {
            scenario,
            warmup: seconds("--benchmark-warmup-seconds", 2),
            duration: seconds("--benchmark-duration-seconds", 8),
        }
    }
}

#[tessera]
fn benchmark(workload: Workload) {
    material_theme().child(move || match workload.scenario {
        Scenario::Scroll => {
            scrolling_list(workload);
        }
        Scenario::Idle => {
            idle(workload);
        }
    });
}

#[tessera]
fn scrolling_list(workload: Workload) {
    let controller = remember(LazyListController::new);
    launch_once(observe(workload, move |elapsed| {
        let range = LIST_ITEMS as f64 * LIST_ROW_PX - VIEWPORT_HEIGHT_PX;
        let offset = (elapsed.as_secs_f64() * SCROLL_SPEED_PX_PER_SECOND) % range;
        controller.with_mut(|list| list.scroll_to(Dp(0.0), Dp::from_pixels_f64(offset)));
    }));
    lazy_column()
        .modifier(Modifier::new().fill_max_size().background(Color::WHITE))
        .estimated_item_size(Dp::from_pixels_f64(LIST_ROW_PX))
        .controller(controller)
        .items(LIST_ITEMS, |index| {
            text(format!(
                "Row {index:04} | item {:08x}",
                (index as u32).wrapping_mul(2_654_435_761)
            ))
            .size(Dp::from_pixels_f64(14.0))
            .color(Color::new(0.015996294, 0.015996294, 0.015996294, 1.0))
            .modifier(
                Modifier::new().size(Dp::from_pixels_f64(1200.0), Dp::from_pixels_f64(LIST_ROW_PX)),
            );
        });
}

/// Requests no frames: readiness waits off the UI thread.
#[tessera]
fn idle(workload: Workload) {
    launch_once(async move {
        on(Dispatcher::Io, async move { std::thread::sleep(workload.warmup) }).await;
        report_ready(Scenario::Idle);
    });
    spacer().modifier(Modifier::new().fill_max_size().background(Color::WHITE));
}

/// Records frame intervals for the observation window after the warmup.
///
/// Before each observed frame, `advance` receives the time since observation
/// started, so its writes appear in that frame.
async fn observe(workload: Workload, mut advance: impl FnMut(Duration)) {
    let launched = next_frame().await;
    let start = loop {
        let now = next_frame().await;
        if now.saturating_duration_since(launched) >= workload.warmup {
            break now;
        }
    };
    report_ready(workload.scenario);
    let mut intervals = Vec::new();
    let mut previous = start;
    loop {
        advance(previous - start);
        let now = next_frame().await;
        intervals.push((now - previous).as_nanos() as u64);
        previous = now;
        if now - start >= workload.duration {
            break;
        }
    }
    let items = match workload.scenario {
        Scenario::Scroll => LIST_ITEMS,
        Scenario::Idle => 0,
    };
    println!(
        "{}",
        json!({"type": "result", "frames_ns": intervals, "app_metrics": {
            "adapter": "tessera-native", "window_physical_px": [1280, 800], "list_items": items,
        }})
    );
    tessera_platform::window::close();
}

async fn next_frame() -> Instant {
    with_frame_time(|now| now).await
}

fn report_ready(scenario: Scenario) {
    println!(
        "{}",
        json!({"type": "ready", "framework": "tessera", "scenario": scenario.name()})
    );
}

fn argument(name: &str) -> Option<String> {
    let mut args = std::env::args().skip(1);
    args.find(|arg| arg == name)?;
    args.next()
}

#[tessera_ui::entry]
pub fn run() -> EntryPoint {
    let workload = Workload::from_args();
    let config = TesseraConfig {
        window_title: "UI Framework Benchmark — Tessera".to_owned(),
        window: WindowConfig {
            transparent: false,
            resizable: false,
            ..WindowConfig::default()
        },
        ..TesseraConfig::default()
    };
    EntryPoint::new(move || benchmark(workload))
        .config(config)
        .package(ComponentsPackage)
}

fn main() {
    run().run_desktop().expect("Tessera benchmark failed");
}
