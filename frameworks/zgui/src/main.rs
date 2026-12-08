//! zgui pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! Leptos fine-grained signals, Stylo CSS restyle, box layout, incremental paint,
//! and Scene emission into a zero-overhead NoopRenderer — no GPU, text-free).

use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bench_common::{
    AdapterCli, CountingAllocator, FRAME_STEP, FULL_COLS, FULL_ROWS, FrameworkReport, LIST_ITEMS,
    LIST_ROW_PX, PARTIAL_COLS, PARTIAL_ROWS, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, full_box_color_rgb, full_box_width, list_row_badge_color_rgb,
    list_row_bar_width, list_row_color_rgb, list_row_sub_bar_width, list_row_sub_color_rgb,
    measure_scenario, partial_bar_color_rgb, partial_bar_width, partial_card_value,
};
use clap::Parser;
use zgui_elements::{column, row};
use zgui_geom::{Css, CssPx, Device, DevicePx, Size};
use zgui_platform::app::{AppHandler, WakeReason};
use zgui_platform::capabilities::PlatformCapabilities;
use zgui_platform::clipboard::{
    Clipboard, ClipboardData, ClipboardError, ClipboardFormat, ClipboardKind, ClipboardSerial,
    ClipboardSerials, ClipboardWriteOptions,
};
use zgui_platform::clock::{Clock, VirtualClock};
use zgui_platform::cx::PlatformCx;
use zgui_platform::error::PlatformError;
use zgui_platform::monitor::MonitorInfo;
use zgui_platform::surface::{
    CursorStyle, Decorations, FullscreenMode, Surface, SurfaceAttributes, SurfaceId, TextInput,
};
use zgui_platform::theme::ColorScheme;
use zgui_platform::waker::Waker;
use zgui_reactive::prelude::{Get, Set};
use zgui_reactive::signal;
use zgui_runtime::App;
use zgui_runtime::text::NoText;
use zgui_atlas::{MemorySink, TextureSink};
use zgui_bits::DamageSet;
use zgui_render::{
    ExternalTexture, FrameOutcome, FrameStats, MemoryReport, RenderCapabilities, RenderTarget,
    Renderer, TextureHandle,
};
use zgui_scene::Scene;
use zgui_testkit_scene::{FixedMetrics, MonoRaster};
use zgui_view::{Anchor, BuildCx, IntoView, View};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const BENCH_CSS: &str = "
:root { background: #ffffff; }
.root { width: 100%; height: 100%; background: #ffffff; display: flex; flex-direction: column; }
.pad8 { padding: 8px; }
.scroll-row { width: 1200px; height: 32px; padding: 6px; display: flex; flex-direction: row; align-items: center; }
.badge { width: 14px; height: 14px; margin: 2px; }
.bar { height: 12px; margin: 2px; }
.sub-bar { height: 10px; margin: 2px; }
.grid-row { width: 100%; height: 24px; display: flex; flex-direction: row; }
.card-outer { width: 78px; height: 24px; padding: 2px; display: flex; }
.card-inner { width: 100%; height: 100%; background: #f5f5f8; border-radius: 4px; padding: 3px; display: flex; flex-direction: column; }
.card-label { width: 36px; height: 4px; background: #c8ccd4; }
.card-bar { height: 6px; margin: 1px; }
.full-box { height: 20px; margin: 2px; }
";

fn hex_color([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}


#[derive(Default)]
struct NoopRenderer {
    target: Option<RenderTarget>,
    atlas: MemorySink,
    next_handle: u64,
}

impl Renderer for NoopRenderer {
    fn capabilities(&self) -> RenderCapabilities {
        RenderCapabilities::MINIMAL
    }

    fn configure(&mut self, target: RenderTarget) {
        self.target = Some(target);
    }

    fn target(&self) -> Option<RenderTarget> {
        self.target
    }

    fn draw(&mut self, scene: &Scene, damage: &DamageSet) -> FrameOutcome {
        let passes = scene.pass_plan().passes.len() as u32;
        black_box((passes, damage.is_empty()));
        FrameOutcome::Presented(FrameStats {
            vector_passes: passes,
            draw_calls: 0,
            damage_px: 0,
            bytes_uploaded: 0,
            memory: MemoryReport::ZERO,
        })
    }

    fn texture_sink(&mut self) -> &mut dyn TextureSink {
        &mut self.atlas
    }

    fn register_external(&mut self, _texture: ExternalTexture) -> TextureHandle {
        self.next_handle += 1;
        TextureHandle(self.next_handle)
    }

    fn release_external(&mut self, _handle: TextureHandle) {}

    fn memory(&self) -> MemoryReport {
        MemoryReport::ZERO
    }
}

#[derive(Default)]
struct NoopWaker;

impl Waker for NoopWaker {
    fn wake(&self, _reason: WakeReason) {}
}

#[derive(Default)]
struct NoopClipboard {
    serials: ClipboardSerials,
}

impl Clipboard for NoopClipboard {
    fn read(&self, _kind: ClipboardKind, _format: ClipboardFormat) -> ClipboardSerial {
        self.serials.take()
    }

    fn read_blocking(
        &self,
        kind: ClipboardKind,
        _format: ClipboardFormat,
    ) -> Result<ClipboardData, ClipboardError> {
        Err(ClipboardError::Empty(kind))
    }

    fn write(
        &self,
        _kind: ClipboardKind,
        _data: ClipboardData,
        _options: ClipboardWriteOptions,
    ) -> Result<(), ClipboardError> {
        Ok(())
    }

    fn clear(&self, _kind: ClipboardKind) -> Result<(), ClipboardError> {
        Ok(())
    }
}

struct HeadlessSurface {
    id: SurfaceId,
    size: Mutex<Size<DevicePx, Device>>,
}

impl HeadlessSurface {
    fn new(id: SurfaceId, size: Size<DevicePx, Device>) -> Self {
        Self {
            id,
            size: Mutex::new(size),
        }
    }
}

impl Surface for HeadlessSurface {
    fn id(&self) -> SurfaceId {
        self.id
    }

    fn size(&self) -> Size<DevicePx, Device> {
        *self.size.lock().expect("surface size lock")
    }

    fn scale_factor(&self) -> f64 {
        1.0
    }

    fn request_size(&self, size: Size<CssPx, Css>) -> Option<Size<DevicePx, Device>> {
        let taken = Size::new(DevicePx(size.width.0), DevicePx(size.height.0));
        *self.size.lock().expect("surface size lock") = taken;
        Some(taken)
    }

    fn set_min_size(&self, _size: Option<Size<CssPx, Css>>) {}
    fn set_max_size(&self, _size: Option<Size<CssPx, Css>>) {}
    fn request_redraw(&self) {}
    fn pre_present_notify(&self) {}
    fn set_title(&self, _title: &str) {}
    fn set_visible(&self, _visible: bool) {}
    fn set_decorations(&self, _decorations: Decorations) {}
    fn set_resizable(&self, _resizable: bool) {}
    fn set_maximized(&self, _maximized: bool) {}
    fn set_minimized(&self, _minimized: bool) {}
    fn set_fullscreen(&self, _mode: Option<FullscreenMode>) {}
    fn set_cursor(&self, _cursor: CursorStyle) {}
    fn set_text_input(&self, _state: Option<TextInput>) {}
    fn push_a11y_update(&self, _build: &mut dyn FnMut() -> accesskit::TreeUpdate) {}
}

struct HeadlessPlatform {
    clock: Arc<VirtualClock>,
    clipboard: NoopClipboard,
    capabilities: PlatformCapabilities,
    waker: Arc<NoopWaker>,
    surfaces: Mutex<Vec<Arc<dyn Surface>>>,
    next_surface: AtomicU64,
    exiting: AtomicBool,
}

impl HeadlessPlatform {
    fn new(clock: Arc<VirtualClock>) -> Self {
        Self {
            clock,
            clipboard: NoopClipboard::default(),
            capabilities: PlatformCapabilities::none(),
            waker: Arc::new(NoopWaker),
            surfaces: Mutex::new(Vec::new()),
            next_surface: AtomicU64::new(1),
            exiting: AtomicBool::new(false),
        }
    }
}

impl PlatformCx for HeadlessPlatform {
    fn create_surface(
        &self,
        attributes: &SurfaceAttributes,
    ) -> Result<Arc<dyn Surface>, PlatformError> {
        let size = attributes
            .size
            .map_or(Size::new(DevicePx(1280.0), DevicePx(800.0)), |s| {
                Size::new(DevicePx(s.width.0), DevicePx(s.height.0))
            });
        let id = SurfaceId::new(self.next_surface.fetch_add(1, Ordering::Relaxed));
        let surface: Arc<dyn Surface> = Arc::new(HeadlessSurface::new(id, size));
        self.surfaces
            .lock()
            .expect("surfaces lock")
            .push(Arc::clone(&surface));
        Ok(surface)
    }

    fn destroy_surface(&self, id: SurfaceId) {
        self.surfaces
            .lock()
            .expect("surfaces lock")
            .retain(|s| s.id() != id);
    }

    fn surface(&self, id: SurfaceId) -> Option<Arc<dyn Surface>> {
        self.surfaces
            .lock()
            .expect("surfaces lock")
            .iter()
            .find(|s| s.id() == id)
            .cloned()
    }

    fn surfaces(&self) -> Vec<Arc<dyn Surface>> {
        self.surfaces.lock().expect("surfaces lock").clone()
    }

    fn monitors(&self) -> Vec<MonitorInfo> {
        Vec::new()
    }

    fn primary_monitor(&self) -> Option<MonitorInfo> {
        None
    }

    fn color_scheme(&self) -> Option<ColorScheme> {
        Some(ColorScheme::Light)
    }

    fn clipboard(&self) -> &dyn Clipboard {
        &self.clipboard
    }

    fn capabilities(&self) -> &PlatformCapabilities {
        &self.capabilities
    }

    fn clock(&self) -> Arc<dyn Clock> {
        Arc::clone(&self.clock) as Arc<dyn Clock>
    }

    fn waker(&self) -> Arc<dyn Waker> {
        Arc::clone(&self.waker) as Arc<dyn Waker>
    }

    fn request_exit(&self) {
        self.exiting.store(true, Ordering::Relaxed);
    }

    fn is_exiting(&self) -> bool {
        self.exiting.load(Ordering::Relaxed)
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
        "zgui",
        "0.1.0",
        "signals + Stylo CSS + layout + incremental paint/Scene (no GPU, text-free)",
        "none (text-free UI workload)",
        config,
        results,
    )
    .print_json();
}

fn run_one(scenario: Scenario, config: RunConfig) -> ScenarioResult {
    let clock = Arc::new(VirtualClock::new());
    let platform = HeadlessPlatform::new(Arc::clone(&clock));

    let scroll_driver = Arc::new(Mutex::new(None));
    let partial_drivers = Arc::new(Mutex::new(Vec::new()));
    let full_driver = Arc::new(Mutex::new(None));

    let scroll_cap = Arc::clone(&scroll_driver);
    let partial_cap = Arc::clone(&partial_drivers);
    let full_cap = Arc::clone(&full_driver);
    let viewport_h = config.viewport.1 as f64;

    let mut runtime = App::new()
        .with_size(config.viewport.0 as f32, config.viewport.1 as f32)
        .with_style_threads(1)
        .with_layout_threads(1)
        .with_stylesheet(BENCH_CSS)
        .with_renderer(Box::new(|_, _| Ok(Box::new(NoopRenderer::default()))))
        .with_text_engine(Box::new(|| Box::new(NoText::default())))
        .with_metrics(Box::new(|| Arc::new(FixedMetrics::new())))
        .with_glyph_raster(Box::new(|| Arc::new(MonoRaster)))
        .into_handler(move |cx: &mut BuildCx<'_>| -> Box<dyn Anchor> {
            let view = match scenario {
                Scenario::ScrollList => {
                    let (first_row, set_first_row) = signal(0_usize);
                    *scroll_cap.lock().expect("scroll cap") = Some(set_first_row);
                    let visible = (viewport_h / LIST_ROW_PX).ceil() as usize + 2;
                    let mut root = column().class("root");
                    for slot in 0..visible {
                        let r = row()
                            .class("scroll-row")
                            .child(row().class("badge").style_property("background-color", move || {
                                let idx = (first_row.get() + slot).min(LIST_ITEMS - 1);
                                Some(hex_color(list_row_badge_color_rgb(idx)))
                            }))
                            .child(
                                row()
                                    .class("bar")
                                    .style_property("width", move || {
                                        let idx = (first_row.get() + slot).min(LIST_ITEMS - 1);
                                        Some(format!("{}px", list_row_bar_width(idx)))
                                    })
                                    .style_property("background-color", move || {
                                        let idx = (first_row.get() + slot).min(LIST_ITEMS - 1);
                                        Some(hex_color(list_row_color_rgb(idx)))
                                    }),
                            )
                            .child(
                                row()
                                    .class("sub-bar")
                                    .style_property("width", move || {
                                        let idx = (first_row.get() + slot).min(LIST_ITEMS - 1);
                                        Some(format!("{}px", list_row_sub_bar_width(idx)))
                                    })
                                    .style_property("background-color", move || {
                                        let idx = (first_row.get() + slot).min(LIST_ITEMS - 1);
                                        Some(hex_color(list_row_sub_color_rgb(idx)))
                                    }),
                            );
                        root = root.child(r);
                    }
                    root.into_view().build(cx)
                }
                Scenario::PartialUpdate => {
                    let mut setters = Vec::with_capacity(PARTIAL_ROWS);
                    let mut root = column().class("root pad8");
                    for r in 0..PARTIAL_ROWS {
                        let (row_sig, set_row) = signal((r == 0).then_some(0_u64));
                        setters.push(set_row);
                        let mut row_el = row().class("grid-row");
                        for c in 0..PARTIAL_COLS {
                            let card = row().class("card-outer").child(
                                column()
                                    .class("card-inner")
                                    .child(row().class("card-label"))
                                    .child(
                                        row()
                                            .class("card-bar")
                                            .style_property("width", move || {
                                                let (active_row, t) = match row_sig.get() {
                                                    Some(t) => (r, t),
                                                    None => ((r + 1) % PARTIAL_ROWS, 0),
                                                };
                                                Some(format!(
                                                    "{}px",
                                                    partial_bar_width(partial_card_value(
                                                        r, c, active_row, t
                                                    ))
                                                ))
                                            })
                                            .style_property("background-color", move || {
                                                let (active_row, t) = match row_sig.get() {
                                                    Some(t) => (r, t),
                                                    None => ((r + 1) % PARTIAL_ROWS, 0),
                                                };
                                                Some(hex_color(partial_bar_color_rgb(
                                                    partial_card_value(r, c, active_row, t),
                                                )))
                                            }),
                                    ),
                            );
                            row_el = row_el.child(card);
                        }
                        root = root.child(row_el);
                    }
                    *partial_cap.lock().expect("partial cap") = setters;
                    root.into_view().build(cx)
                }
                Scenario::FullUpdate => {
                    let (tick_sig, set_tick) = signal(0_u64);
                    *full_cap.lock().expect("full cap") = Some(set_tick);
                    let mut root = column().class("root pad8");
                    for r in 0..FULL_ROWS {
                        let mut row_el = row().class("grid-row");
                        for c in 0..FULL_COLS {
                            let cell = row()
                                .class("full-box")
                                .style_property("width", move || {
                                    Some(format!("{}px", full_box_width(r, c, tick_sig.get())))
                                })
                                .style_property("background-color", move || {
                                    Some(hex_color(full_box_color_rgb(r, c, tick_sig.get())))
                                });
                            row_el = row_el.child(cell);
                        }
                        root = root.child(row_el);
                    }
                    root.into_view().build(cx)
                }
                Scenario::Idle => column().class("root").into_view().build(cx),
            };
            Box::new(view)
        })
        .expect("zgui runtime init");

    runtime.surfaces_available(&platform);
    let _ = runtime.windows_mut()[0].frame(clock.as_ref());

    let range = (LIST_ITEMS as f64 * LIST_ROW_PX - config.viewport.1 as f64).max(1.0);
    let mut frame_index: u64 = 0;

    let result = measure_scenario(scenario, config, |frames| {
        for _ in 0..frames {
            clock.advance(FRAME_STEP);
            match scenario {
                Scenario::ScrollList => {
                    let elapsed = frame_index as f64 * FRAME_STEP.as_secs_f64();
                    let offset = (elapsed * SCROLL_SPEED_PX_PER_SECOND) % range;
                    let first = ((offset / LIST_ROW_PX).floor() as usize)
                        .min(LIST_ITEMS.saturating_sub(1));
                    if let Some(set_first) = scroll_driver.lock().expect("scroll lock").as_ref() {
                        set_first.set(first);
                    }
                }
                Scenario::PartialUpdate => {
                    let setters = partial_drivers.lock().expect("partial lock");
                    let prev_row = (frame_index as usize) % PARTIAL_ROWS;
                    let next_t = frame_index.wrapping_add(1);
                    let next_row = (next_t as usize) % PARTIAL_ROWS;
                    setters[prev_row].set(None);
                    setters[next_row].set(Some(next_t));
                }
                Scenario::FullUpdate => {
                    if let Some(set_tick) = full_driver.lock().expect("full lock").as_ref() {
                        set_tick.set(frame_index.wrapping_add(1));
                    }
                }
                Scenario::Idle => {}
            }
            let report = runtime.windows_mut()[0].frame(clock.as_ref());
            black_box(report);
            frame_index += 1;
        }
    });

    drop(runtime);
    zgui_reactive::shutdown();
    result
}
