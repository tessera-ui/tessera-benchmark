//! Cranpose pure-CPU headless benchmark adapter (Stage 1 + Stage 2:
//! Compose-style recomposition, layout, and retained Scene recording — no GPU, text-free).

use std::{cell::RefCell, hint::black_box, rc::Rc};

use bench_common::{
    AdapterCli, CountingAllocator, FRAME_STEP, FULL_COLS, FULL_ROWS, FrameworkReport, LIST_ITEMS,
    LIST_ROW_PX, PARTIAL_COLS, PARTIAL_ROWS, RunConfig, SCROLL_SPEED_PX_PER_SECOND, Scenario,
    ScenarioResult, full_box_color_rgb, full_box_width, list_row_badge_color_rgb,
    list_row_bar_width, list_row_color_rgb, list_row_sub_bar_width, list_row_sub_color_rgb,
    measure_scenario, partial_bar_color_rgb, partial_bar_width, partial_card_value,
};
use clap::Parser;
use cranpose_core::{Composition, MemoryApplier, MutableState, NodeId, location_key};
use cranpose_render_common::{NodeUpdate, RenderScene, graph_scene::Scene};
use cranpose_ui::{
    AppContext, Box as CpBox, BoxSpec, Column, ColumnSpec, LazyColumn, LazyColumnSpec, LazyItems,
    LazyListScope, LazyListState, LayoutEngine, MeasureLayoutOptions, Modifier, Row, RowSpec, Size,
    composable, measure_layout_with_options, rememberLazyListState,
};
use cranpose_ui_graphics::Color;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn rgb_color([r, g, b]: [u8; 3]) -> Color {
    Color::rgba(
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    )
}

#[composable]
fn ScrollListScreen(scroll_capture: Rc<RefCell<Option<LazyListState>>>) {
    let state = rememberLazyListState();
    *scroll_capture.borrow_mut() = Some(state);
    LazyColumn(
        Modifier::empty().fill_max_size().background(Color::WHITE),
        state,
        LazyColumnSpec::default(),
        move |scope| {
            scope.items(
                LazyItems::new(LIST_ITEMS).key(|index| index as u64),
                move |index| {
                    let badge_color = rgb_color(list_row_badge_color_rgb(index));
                    let bar_w = list_row_bar_width(index);
                    let bar_color = rgb_color(list_row_color_rgb(index));
                    let sub_w = list_row_sub_bar_width(index);
                    let sub_color = rgb_color(list_row_sub_color_rgb(index));
                    Row(
                        Modifier::empty()
                            .size(Size::new(1200.0, LIST_ROW_PX as f32))
                            .padding(6.0),
                        RowSpec::default(),
                        move || {
                            CpBox(
                                Modifier::empty()
                                    .padding(2.0)
                                    .size(Size::new(14.0, 14.0))
                                    .background(badge_color),
                                BoxSpec::default(),
                                || {},
                            );
                            CpBox(
                                Modifier::empty()
                                    .padding(2.0)
                                    .size(Size::new(bar_w, 12.0))
                                    .background(bar_color),
                                BoxSpec::default(),
                                || {},
                            );
                            CpBox(
                                Modifier::empty()
                                    .padding(2.0)
                                    .size(Size::new(sub_w, 10.0))
                                    .background(sub_color),
                                BoxSpec::default(),
                                || {},
                            );
                        },
                    );
                },
            );
        },
    );
}

#[composable]
fn PartialUpdateRow(row_index: usize, active_tick: MutableState<Option<u64>>, label_color: Color) {
    let (active_row, tick) = match active_tick.get() {
        Some(t) => (row_index, t),
        None => ((row_index + 1) % PARTIAL_ROWS, 0),
    };
    let card_bg = rgb_color([245, 245, 248]);
    Row(
        Modifier::empty().fill_max_width().height(24.0),
        RowSpec::default(),
        move || {
            for c in 0..PARTIAL_COLS {
                let val = partial_card_value(row_index, c, active_row, tick);
                let bar_w = partial_bar_width(val);
                let bar_color = rgb_color(partial_bar_color_rgb(val));
                CpBox(
                    Modifier::empty()
                        .size(Size::new(78.0, 24.0))
                        .padding(2.0),
                    BoxSpec::default(),
                    move || {
                        Column(
                            Modifier::empty()
                                .fill_max_size()
                                .rounded_corners(4.0)
                                .background(card_bg)
                                .padding(3.0),
                            ColumnSpec::default(),
                            move || {
                                CpBox(
                                    Modifier::empty()
                                        .size(Size::new(36.0, 4.0))
                                        .background(label_color),
                                    BoxSpec::default(),
                                    || {},
                                );
                                CpBox(
                                    Modifier::empty()
                                        .padding(1.0)
                                        .size(Size::new(bar_w, 6.0))
                                        .background(bar_color),
                                    BoxSpec::default(),
                                    || {},
                                );
                            },
                        );
                    },
                );
            }
        },
    );
}

#[composable]
fn PartialUpdateScreen(row_states: [MutableState<Option<u64>>; PARTIAL_ROWS]) {
    let label_color = rgb_color([200, 204, 212]);
    Column(
        Modifier::empty()
            .fill_max_size()
            .background(Color::WHITE)
            .padding(8.0),
        ColumnSpec::default(),
        move || {
            for r in 0..PARTIAL_ROWS {
                PartialUpdateRow(r, row_states[r], label_color);
            }
        },
    );
}

#[composable]
fn FullUpdateScreen(tick_state: MutableState<u64>) {
    let tick = tick_state.get();
    Column(
        Modifier::empty()
            .fill_max_size()
            .background(Color::WHITE)
            .padding(8.0),
        ColumnSpec::default(),
        move || {
            for r in 0..FULL_ROWS {
                Row(
                    Modifier::empty().fill_max_width().height(24.0),
                    RowSpec::default(),
                    move || {
                        for c in 0..FULL_COLS {
                            let w = full_box_width(r, c, tick);
                            let color = rgb_color(full_box_color_rgb(r, c, tick));
                            CpBox(
                                Modifier::empty()
                                    .padding(2.0)
                                    .size(Size::new(w, 20.0))
                                    .background(color),
                                BoxSpec::default(),
                                || {},
                            );
                        }
                    },
                );
            }
        },
    );
}

#[composable]
fn IdleScreen() {
    CpBox(
        Modifier::empty().fill_max_size().background(Color::WHITE),
        BoxSpec::default(),
        || {},
    );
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
        "cranpose",
        "0.32.0",
        "recompose + layout + Scene update (no GPU, text-free)",
        "none (text-free UI workload)",
        config,
        results,
    )
    .print_json();
}

fn update_scene(
    composition: &mut Composition<MemoryApplier>,
    root: NodeId,
    viewport: Size,
    scene: &mut Scene,
    layers_buf: &mut Vec<NodeId>,
    updates_buf: &mut Vec<(NodeId, NodeUpdate)>,
) {
    while composition.process_invalid_scopes().expect("recompose") {}
    let runtime = composition.runtime_handle();
    let mut applier = composition.applier_mut();
    applier.set_runtime_handle(runtime);
    measure_layout_with_options(
        &mut applier,
        root,
        viewport,
        MeasureLayoutOptions {
            collect_semantics: false,
            build_layout_tree: false,
        },
    )
    .expect("relayout");

    let geometry = cranpose_ui::take_geometry_scene_nodes();
    let mut content = geometry.reshaped;
    for &node in &geometry.unplaced {
        content.extend(scene.drawn_parent(node));
    }
    content.extend(cranpose_ui::take_draw_repass_nodes());
    content.extend(applier.take_structural_change_parents_attached_to(root));
    content.sort_unstable();
    content.dedup();

    layers_buf.clear();
    cranpose_ui::take_layer_property_repass_nodes_into(layers_buf);

    updates_buf.clear();
    updates_buf.extend(content.iter().map(|&id| (id, NodeUpdate::Content)));
    updates_buf.extend(layers_buf.iter().map(|&id| (id, NodeUpdate::Layer)));
    updates_buf.extend(geometry.moved.iter().map(|m| (m.node, NodeUpdate::Moved)));

    if !updates_buf.is_empty() {
        let applied = scene.update_from_applier(&applier, root, updates_buf);
        if !applied {
            scene.rebuild_from_applier(&applier, root);
        }
    }
    applier.clear_runtime_handle();
}

fn run_one(scenario: Scenario, config: RunConfig) -> ScenarioResult {
    let viewport = Size::new(config.viewport.0 as f32, config.viewport.1 as f32);
    let app_context = AppContext::new();
    let mut composition = Composition::new(MemoryApplier::new());
    let runtime_handle = composition.runtime_handle();

    let scroll_capture: Rc<RefCell<Option<LazyListState>>> = Rc::new(RefCell::new(None));
    let row_states: [MutableState<Option<u64>>; PARTIAL_ROWS] =
        std::array::from_fn(|r| MutableState::with_runtime((r == 0).then_some(0_u64), runtime_handle.clone()));
    let tick_state = MutableState::with_runtime(0_u64, runtime_handle);

    let scroll_clone = Rc::clone(&scroll_capture);
    let mut scene = Scene::new();
    let mut layers_buf = Vec::new();
    let mut updates_buf = Vec::new();

    app_context.enter(|| {
        composition
            .render(location_key(file!(), line!(), column!()), || match scenario {
                Scenario::ScrollList => ScrollListScreen(Rc::clone(&scroll_clone)),
                Scenario::PartialUpdate => PartialUpdateScreen(row_states),
                Scenario::FullUpdate => FullUpdateScreen(tick_state),
                Scenario::Idle => IdleScreen(),
            })
            .expect("initial composition");

        let root = composition.root().expect("composition root");
        {
            let runtime = composition.runtime_handle();
            let mut applier = composition.applier_mut();
            applier.set_runtime_handle(runtime);
            applier
                .compute_layout(root, viewport)
                .expect("initial layout");
            scene.rebuild_from_applier(&applier, root);
            applier.clear_runtime_handle();
        }

        let scroll_state = scroll_capture.borrow().as_ref().copied();
        let scroll_step = (SCROLL_SPEED_PX_PER_SECOND * FRAME_STEP.as_secs_f64()) as f32;
        let range = (LIST_ITEMS as f64 * LIST_ROW_PX - config.viewport.1 as f64).max(1.0) as f32;
        let mut current_scroll = 0.0_f32;
        let mut tick: u64 = 0;

        measure_scenario(scenario, config, |frames| {
            for _ in 0..frames {
                match scenario {
                    Scenario::ScrollList => {
                        if let Some(state) = scroll_state {
                            // Negative delta scrolls forward (down) in Cranpose LazyListState.
                            let delta = if current_scroll + scroll_step >= range {
                                let reset = current_scroll;
                                current_scroll = 0.0;
                                reset
                            } else {
                                current_scroll += scroll_step;
                                -scroll_step
                            };
                            state.dispatch_scroll_delta(delta);
                        }
                    }
                    Scenario::PartialUpdate => {
                        let prev_row = (tick as usize) % PARTIAL_ROWS;
                        tick = tick.wrapping_add(1);
                        let next_row = (tick as usize) % PARTIAL_ROWS;
                        row_states[prev_row].set(None);
                        row_states[next_row].set(Some(tick));
                    }
                    Scenario::FullUpdate => {
                        tick = tick.wrapping_add(1);
                        tick_state.set(tick);
                    }
                    Scenario::Idle => {}
                }
                update_scene(
                    &mut composition,
                    root,
                    viewport,
                    &mut scene,
                    &mut layers_buf,
                    &mut updates_buf,
                );
                black_box(scene.root_layer().is_some());
            }
        })
    })
}
