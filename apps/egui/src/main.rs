use eframe::egui::{self, Color32, ScrollArea, Vec2};
#[cfg(windows)]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::time::{Duration, Instant};

#[cfg(windows)]
fn physical_client_size(frame: &eframe::Frame) -> Option<[u32; 2]> {
    use windows::Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::GetClientRect,
    };
    let handle = frame.window_handle().ok()?;
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        return None;
    };
    let mut rect = RECT::default();
    unsafe { GetClientRect(HWND(window.hwnd.get() as *mut _), &mut rect) }.ok()?;
    Some([
        (rect.right - rect.left) as u32,
        (rect.bottom - rect.top) as u32,
    ])
}

const ROWS: usize = 6_000;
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
struct BenchmarkApp {
    scenario: Scenario,
    warmup: Duration,
    duration: Duration,
    created: Instant,
    measured: Option<Instant>,
    previous: Option<Instant>,
    frames: Vec<u64>,
    window_physical_px: [u32; 2],
    size_requested: bool,
    completed: bool,
}
impl BenchmarkApp {
    fn new(scenario: Scenario, warmup: Duration, duration: Duration) -> Self {
        Self {
            scenario,
            warmup,
            duration,
            created: Instant::now(),
            measured: None,
            previous: None,
            frames: Vec::new(),
            window_physical_px: [0; 2],
            size_requested: false,
            completed: false,
        }
    }
    fn finish(&mut self, ctx: &egui::Context) {
        if self.completed {
            return;
        }
        self.completed = true;
        println!(
            "{}",
            serde_json::json!({"type":"result","frames_ns":self.frames,"app_metrics":{
                "adapter":"eframe-wgpu","window_physical_px":self.window_physical_px,
                "list_items":if matches!(self.scenario,Scenario::Scroll){ROWS}else{0}
            }})
        );
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}
impl eframe::App for BenchmarkApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let now = Instant::now();
        let scale = ui.ctx().pixels_per_point().max(1.0);
        ui.painter().rect_filled(ui.max_rect(), 0.0, Color32::WHITE);
        #[cfg(windows)]
        if let Some(size) = physical_client_size(frame) {
            self.window_physical_px = size;
        }
        #[cfg(not(windows))]
        if let Some(rect) = ui.ctx().input(|input| input.viewport().inner_rect) {
            let size = rect.size() * scale;
            self.window_physical_px = [size.x.round() as u32, size.y.round() as u32];
        }
        if !self.size_requested {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                    1280.0 / scale,
                    800.0 / scale,
                )));
            self.size_requested = true;
        }
        if self.measured.is_none() && now.duration_since(self.created) >= self.warmup {
            self.measured = Some(now);
            self.previous = Some(now);
            println!(
                "{}",
                serde_json::json!({"type":"ready","framework":"egui","scenario":self.scenario.name()})
            );
        } else if self.measured.is_some() && !matches!(self.scenario, Scenario::Idle) {
            if let Some(previous) = self.previous.replace(now) {
                self.frames
                    .push(now.duration_since(previous).as_nanos() as u64);
            }
        }
        if self
            .measured
            .is_some_and(|start| now.duration_since(start) >= self.duration)
        {
            self.finish(ui.ctx());
            return;
        }
        match self.scenario {
            Scenario::Idle => {
                let remaining = if let Some(start) = self.measured {
                    self.duration.saturating_sub(now.duration_since(start))
                } else {
                    self.warmup.saturating_sub(now.duration_since(self.created))
                };
                ui.ctx()
                    .request_repaint_after(remaining.max(Duration::from_millis(1)));
            }
            Scenario::Scroll => {
                let elapsed = self
                    .measured
                    .map_or(0.0, |start| now.duration_since(start).as_secs_f32());
                let offset = (elapsed * 72.0) % (ROWS as f32 * 24.0 - 800.0);
                ScrollArea::vertical()
                    .id_salt("benchmark-list")
                    .vertical_scroll_offset(offset / scale)
                    .show_rows(ui, 24.0 / scale, ROWS, |ui, visible| {
                        for row in visible {
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), 24.0 / scale),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Row {row:04} | item {:08x}",
                                            (row as u32).wrapping_mul(2_654_435_761)
                                        ))
                                        .size(14.0 / scale)
                                        .color(Color32::from_rgb(34, 34, 34)),
                                    );
                                },
                            );
                        }
                    });
                ui.ctx().request_repaint();
            }
        }
    }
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
fn main() -> eframe::Result {
    let scenario =
        Scenario::parse(&argument("--benchmark-scenario", "idle")).unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(2)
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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "UI Framework Benchmark - egui",
        options,
        Box::new(move |_| Ok(Box::new(BenchmarkApp::new(scenario, warmup, duration)))),
    )
}
