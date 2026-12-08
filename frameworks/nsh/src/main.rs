//! NSH pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! reactive graph, shadow tree, Taffy layout, and mount batch instructions).

use std::{cell::RefCell, hint::black_box, sync::Arc};

use bench_common::{
    AdapterCli, CountingAllocator, FRAME_STEP, FULL_COLS, FULL_ROWS, FrameworkReport, LIST_ITEMS,
    LIST_ROW_PX, PARTIAL_COLS, PARTIAL_ROWS, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, full_box_color_rgb, full_box_width, list_row_badge_color_rgb,
    list_row_bar_width, list_row_color_rgb, list_row_sub_bar_width, list_row_sub_color_rgb,
    measure_scenario, partial_bar_color_rgb, partial_bar_width, partial_card_value,
};
use clap::Parser;
use nsh_core::{
    AttributedText, Core, EventKind, EventPayload, MountItem, NodeId, Points, TextEngine,
    TextLayout,
    element::Root,
    geometry::{Point, Size, point},
    prelude::*,
};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Minimal fixed-metric text engine for platform-independent headless `nsh-core`.
#[derive(Default)]
struct StubTextEngine;

struct StubLayout;

impl TextEngine for StubTextEngine {
    type Prepared = usize;

    fn prepare(&self, text: &AttributedText) -> usize {
        text.text.chars().count()
    }

    fn measure(&self, &chars: &usize, max_width: Option<Points>) -> Size<Points> {
        let w = chars as f32 * 8.0;
        match max_width.map(|m| m.0) {
            Some(max) if w > max && max > 0.0 => Size {
                width: Points(max),
                height: Points((w / max).ceil() * 16.0),
            },
            _ => Size {
                width: Points(w),
                height: Points(16.0),
            },
        }
    }

    fn layout(&self, _: &usize, _: Size<Points>) -> TextLayout {
        TextLayout(Arc::new(StubLayout))
    }

    fn attachments(&self, _: &TextLayout) -> Vec<Option<Point<Points>>> {
        Vec::new()
    }
}

thread_local! {
    static CURRENT_SCENARIO: RefCell<Scenario> = const { RefCell::new(Scenario::Idle) };
}

fn rgb_hex([r, g, b]: [u8; 3]) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

#[component]
fn BenchApp() -> impl IntoElement {
    let scenario = CURRENT_SCENARIO.with(|s| *s.borrow());
    match scenario {
        Scenario::ScrollList => view()
            .size_full()
            .bg(rgb(0xffffff))
            .child(
                virtual_list(LIST_ITEMS, move |at| {
                    view()
                        .h(px(LIST_ROW_PX as f32))
                        .p(px(6.0))
                        .flex_row()
                        .items_center()
                        .child(
                            view()
                                .w(px(14.0))
                                .h(px(14.0))
                                .m(px(2.0))
                                .bg(move || rgb(rgb_hex(list_row_badge_color_rgb(at.index())))),
                        )
                        .child(
                            view()
                                .w(move || px(list_row_bar_width(at.index())))
                                .h(px(12.0))
                                .m(px(2.0))
                                .bg(move || rgb(rgb_hex(list_row_color_rgb(at.index())))),
                        )
                        .child(
                            view()
                                .w(move || px(list_row_sub_bar_width(at.index())))
                                .h(px(10.0))
                                .m(px(2.0))
                                .bg(move || rgb(rgb_hex(list_row_sub_color_rgb(at.index())))),
                        )
                })
                .estimated_item_size(px(LIST_ROW_PX as f32))
                .size_full(),
            )
            .into_element(),
        Scenario::PartialUpdate => {
            let row_signals: [_; PARTIAL_ROWS] =
                std::array::from_fn(|r| signal((r == 0).then_some(0_u64)));
            let frame_counter = std::cell::Cell::new(0_u64);
            let mut root = view()
                .size_full()
                .bg(rgb(0xffffff))
                .p(px(8.0))
                .flex_col()
                .on_press(move || {
                    let prev_t = frame_counter.get();
                    let prev_row = (prev_t as usize) % PARTIAL_ROWS;
                    let next_t = prev_t.wrapping_add(1);
                    let next_row = (next_t as usize) % PARTIAL_ROWS;
                    frame_counter.set(next_t);
                    row_signals[prev_row].set(None);
                    row_signals[next_row].set(Some(next_t));
                });
            for r in 0..PARTIAL_ROWS {
                let row_sig = row_signals[r];
                let mut row_el = view().w_full().h(px(24.0)).flex_row();
                for c in 0..PARTIAL_COLS {
                    let card = view().w(px(78.0)).h(px(24.0)).p(px(2.0)).child(
                        view()
                            .size_full()
                            .bg(rgb(0xf5f5f8))
                            .rounded(px(4.0))
                            .p(px(3.0))
                            .flex_col()
                            .child(view().w(px(36.0)).h(px(4.0)).bg(rgb(0xc8ccd4)))
                            .child(
                                view()
                                    .w(move || {
                                        let (active_row, t) = match row_sig.get() {
                                            Some(t) => (r, t),
                                            None => ((r + 1) % PARTIAL_ROWS, 0),
                                        };
                                        px(partial_bar_width(partial_card_value(
                                            r, c, active_row, t,
                                        )))
                                    })
                                    .h(px(6.0))
                                    .m(px(1.0))
                                    .bg(move || {
                                        let (active_row, t) = match row_sig.get() {
                                            Some(t) => (r, t),
                                            None => ((r + 1) % PARTIAL_ROWS, 0),
                                        };
                                        rgb(rgb_hex(partial_bar_color_rgb(partial_card_value(
                                            r, c, active_row, t,
                                        ))))
                                    }),
                            ),
                    );
                    row_el = row_el.child(card);
                }
                root = root.child(row_el);
            }
            root.into_element()
        }
        Scenario::FullUpdate => {
            let tick = signal(0_u64);
            let mut root = view()
                .size_full()
                .bg(rgb(0xffffff))
                .p(px(8.0))
                .flex_col()
                .on_press(move || {
                    tick.set(tick.get_untracked().wrapping_add(1));
                });
            for r in 0..FULL_ROWS {
                let mut row_el = view().w_full().h(px(24.0)).flex_row();
                for c in 0..FULL_COLS {
                    let cell = view()
                        .w(move || px(full_box_width(r, c, tick.get())))
                        .h(px(20.0))
                        .m(px(2.0))
                        .bg(move || rgb(rgb_hex(full_box_color_rgb(r, c, tick.get()))));
                    row_el = row_el.child(cell);
                }
                root = root.child(row_el);
            }
            root.into_element()
        }
        Scenario::Idle => view().size_full().bg(rgb(0xffffff)).into_element(),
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
        "nsh",
        "0.4.0",
        "reactive graph + shadow tree + Taffy layout + MountBatch (no GPU, text-free)",
        "none (text-free UI workload)",
        config,
        results,
    )
    .print_json();
}

fn run_one(scenario: Scenario, config: RunConfig) -> ScenarioResult {
    CURRENT_SCENARIO.with(|s| *s.borrow_mut() = scenario);

    let mut core = Core::new(
        StubTextEngine,
        Size {
            width: Points(config.viewport.0 as f32),
            height: Points(config.viewport.1 as f32),
        },
    );
    core.mount_root(&Root::new::<BenchApp>(|| ()));
    let initial = core.commit().expect("initial nsh commit");

    let scroll_node_id: Option<NodeId> = initial.items.iter().find_map(|item| match item {
        MountItem::ScrollConfig { id, .. } => Some(*id),
        _ => None,
    });
    let press_node_id: Option<NodeId> = initial.items.iter().find_map(|item| match item {
        MountItem::Events { id, events } if events.contains(EventKind::Press) => Some(*id),
        _ => None,
    });
    if scenario == Scenario::ScrollList {
        assert!(
            scroll_node_id.is_some(),
            "nsh scroll_list missing ScrollConfig node"
        );
    }
    if matches!(scenario, Scenario::PartialUpdate | Scenario::FullUpdate) {
        assert!(
            press_node_id.is_some(),
            "nsh update scene missing Press driver node"
        );
    }
    black_box(initial);

    let range = (LIST_ITEMS as f64 * LIST_ROW_PX - config.viewport.1 as f64).max(1.0);
    let mut frame_index: u64 = 0;

    measure_scenario(scenario, config, |frames| {
        for _ in 0..frames {
            match scenario {
                Scenario::ScrollList => {
                    let elapsed = frame_index as f64 * FRAME_STEP.as_secs_f64();
                    let offset = ((elapsed * SCROLL_SPEED_PX_PER_SECOND) % range) as f32;
                    let id = scroll_node_id.unwrap();
                    core.set_scroll_offset(
                        id,
                        point(Points(0.0), Points(offset)),
                        frame_index as u32,
                    );
                    black_box(core.commit());
                }
                Scenario::PartialUpdate | Scenario::FullUpdate => {
                    let id = press_node_id.unwrap();
                    let handled = core.component_event(id, EventKind::Press, &EventPayload::None);
                    debug_assert!(handled);
                    black_box(core.commit());
                }
                Scenario::Idle => {
                    black_box(core.commit());
                }
            }
            frame_index += 1;
        }
    })
}
