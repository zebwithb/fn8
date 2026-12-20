//! The shared kit controls of WP-GP0K on the test platform of GPUI (no GPU): the hatch, the
//! bars, the keycap, the number field, the findings, the update bar, the lost bar and the name
//! of a speaker. For each control its states, its keys, its disabled state and its name for a
//! screen reader; each text against the function of `fn8-view` or the text of the Svelte
//! component; the live rows of the gallery with motion on; the idle window. The test
//! `gpu_shared_kit_pictures` draws the groups on the GPU in hidden windows (`--ignored`).

mod common;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use common::{calls, click, focused_name, keys, open, tree};
use fn8_app::gallery::Gallery;
use fn8_app::kit::bars::{CapMeter, DiskBar, ProgressBar};
use fn8_app::kit::findings::{Findings, NO_FIX};
use fn8_app::kit::hatch::{self, Hatch};
use fn8_app::kit::keycap::{Keycap, KeycapState};
use fn8_app::kit::lost_bar::LostBar;
use fn8_app::kit::number::{NumberField, NumberFieldEvent, NumberSpec};
use fn8_app::kit::speaker_name::{SpeakerName, SpeakerNameEvent};
use fn8_app::kit::update_bar::{TIP_DOWNLOAD, UpdateBar};
use fn8_app::model::{AppModel, UpdateState};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_app::shot;
use fn8_app::theme::theme;
use fn8_subtitles::VoiceInfo;
use fn8_types::config::HighlightsConfig;
use fn8_types::highlight::{HighlightsStatus, LostDetection, LostReason};
use fn8_types::ipc::{DiskState, DiskStatus, Status};
use fn8_ui::{FindingGroup, FindingLevel, PcFinding, UpdateInfo};
use fn8_view::disk::disk_bar;
use fn8_view::format::{download_text, note_lines, version_text};
use fn8_view::highlights::{TIP_CAP_METER, cap_meter, lost_bar};
use fn8_view::pc_check::{DETAIL_LIMIT, FindingAction, NAME_LIMIT, finding_action, shorten};
use fn8_view::update_check::DownloadState;
use gpui::{
    AppContext as _, Entity, IntoElement, Modifiers, ParentElement as _, Styled as _,
    TestAppContext, VisualTestContext, div, point, px, size,
};
use serde_json::Value;

// ---------- Helpers ----------

/// The nodes of the accessibility tree.
fn nodes(cx: &mut VisualTestContext) -> Vec<Value> {
    let tree: Value = serde_json::from_str(&tree(cx)).expect("JSON");
    tree["nodes"]
        .as_object()
        .map(|nodes| nodes.values().cloned().collect())
        .unwrap_or_default()
}

/// The nodes with `role` (and `label`), in the order of the tree (by accesskit ID).
fn find(cx: &mut VisualTestContext, role: &str, label: Option<&str>) -> Vec<Value> {
    let mut found: Vec<Value> = nodes(cx)
        .into_iter()
        .filter(|node| {
            node["aria"]["role"].as_str() == Some(role)
                && label.is_none_or(|label| node["aria"]["label"].as_str() == Some(label))
        })
        .collect();
    found.sort_by_key(|node| {
        node["accesskit_id"]
            .as_str()
            .and_then(|id| id.parse::<u64>().ok())
            .unwrap_or(0)
    });
    found
}

/// The one node with `role` and `label`.
fn node(cx: &mut VisualTestContext, role: &str, label: &str) -> Value {
    let found = find(cx, role, Some(label));
    assert_eq!(found.len(), 1, "1 {role} named {label}: {found:?}");
    found[0].clone()
}

/// The labels of the nodes with `role` below the node `parent_role` named `parent`, in the
/// order of the tree.
fn labels_in(
    cx: &mut VisualTestContext,
    parent_role: &str,
    parent: &str,
    role: &str,
) -> Vec<String> {
    let tree: Value = serde_json::from_str(&tree(cx)).expect("JSON");
    let all = &tree["nodes"];
    let start = all
        .as_object()
        .into_iter()
        .flat_map(|nodes| nodes.iter())
        .find(|(_, node)| {
            node["aria"]["role"].as_str() == Some(parent_role)
                && node["aria"]["label"].as_str() == Some(parent)
        })
        .map(|(key, _)| key.clone())
        .unwrap_or_else(|| panic!("no {parent_role} {parent}"));
    let mut out = Vec::new();
    let mut stack = vec![start];
    while let Some(key) = stack.pop() {
        let node = &all[&key];
        if node["aria"]["role"].as_str() == Some(role)
            && let Some(label) = node["aria"]["label"].as_str()
        {
            out.push(label.to_owned());
        }
        if let Some(children) = node["children"].as_array() {
            stack.extend(
                children
                    .iter()
                    .rev()
                    .filter_map(|c| c.as_str().map(str::to_owned)),
            );
        }
    }
    out
}

/// The node of the element with the ID `id` (a name).
fn by_id(cx: &mut VisualTestContext, id: &str) -> Value {
    let wanted = format!("Name(\"{id}\")");
    nodes(cx)
        .into_iter()
        .find(|node| node["element_id"].as_str() == Some(wanted.as_str()))
        .unwrap_or_else(|| panic!("no node of {id}"))
}

/// The values of the visible texts (labels) of the window.
fn texts(cx: &mut VisualTestContext) -> Vec<String> {
    find(cx, "Label", None)
        .into_iter()
        .filter_map(|node| node["aria"]["value"].as_str().map(str::to_owned))
        .collect()
}

/// Turn the motion on, as Windows has it for the owner.
fn motion_on(cx: &mut VisualTestContext) {
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.run_until_parked();
}

/// The frames that the window asks for after a few drawn frames (0: idle).
fn frames_asked(cx: &mut VisualTestContext) -> usize {
    for _ in 0..5 {
        cx.update(|window, cx| {
            window.refresh();
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
    }
    cx.update(|window, cx| window.simulate_next_frame(cx))
}

/// Let `ms` pass on the clock of the test and draw.
fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// A slot for an entity that the window makes on its first draw.
type Slot<T> = Rc<RefCell<Option<Entity<T>>>>;

/// A test window with 1 entity view, made with the window.
fn open_view<T: gpui::Render>(
    cx: &mut TestAppContext,
    make: impl Fn(&mut gpui::Window, &mut gpui::Context<T>) -> T + 'static,
) -> (Entity<T>, &mut VisualTestContext) {
    open_view_at(cx, 40.0, make)
}

/// [`open_view`] with the view `top` px below the top of the window.
fn open_view_at<T: gpui::Render>(
    cx: &mut TestAppContext,
    top: f32,
    make: impl Fn(&mut gpui::Window, &mut gpui::Context<T>) -> T + 'static,
) -> (Entity<T>, &mut VisualTestContext) {
    let slot: Slot<T> = Rc::new(RefCell::new(None));
    let draw = Rc::clone(&slot);
    let make = Rc::new(make);
    let cx = open(cx, move |window, cx| {
        let mut slot = draw.borrow_mut();
        let entity = slot
            .get_or_insert_with(|| {
                let make = Rc::clone(&make);
                cx.new(|cx| make(window, cx))
            })
            .clone();
        div()
            .w(px(400.0))
            .p(px(40.0))
            .pt(px(top))
            .child(entity)
            .into_any_element()
    });
    cx.run_until_parked();
    // The test window is active, as the window of the owner: a loss of the focus tells the
    // views (no window shows on the test platform).
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let entity = slot.borrow().clone().expect("the view");
    (entity, cx)
}

fn sample_finding(id: &str, level: FindingLevel, name: &str, fix: Option<&str>) -> PcFinding {
    PcFinding {
        id: id.into(),
        group: FindingGroup::Recorders,
        level,
        name: name.into(),
        detail: "The detail of this finding is longer than the limit".into(),
        fix: fix.map(str::to_owned),
    }
}

fn update_info() -> UpdateInfo {
    UpdateInfo {
        version: "0.1.418".into(),
        sha: "9b1c2d3".into(),
        built_at: "2026-12-05T14:03:22Z".into(),
        notes: (1..=7)
            .map(|i| format!("Merge WP-{i}: change {i}"))
            .collect(),
        package: None,
    }
}

// ---------- The hatch ----------

#[gpui::test]
fn the_hatch_paints_gray_lines_that_rise_to_the_right_inside_its_box(cx: &mut TestAppContext) {
    let cx = open(cx, |_, _| {
        div()
            .child(Hatch::new().w(px(21.0)).h(px(3.0)))
            .into_any_element()
    });
    let scale = cx.update(|window, _| window.scale_factor());
    let quads = cx.update(|window, _| window.painted_quads());
    assert!(
        shot::scene_failures(&quads, &[]).is_empty(),
        "gray only, square"
    );
    let dots: Vec<(u32, u32)> = quads
        .iter()
        .filter(|quad| quad.bounds.size.width.0 <= 1.01)
        .map(|quad| {
            (
                quad.bounds.origin.x.0.round() as u32,
                quad.bounds.origin.y.0.round() as u32,
            )
        })
        .collect();
    let width = (21.0 * scale).round() as u32;
    let height = (3.0 * scale).round() as u32;
    let expected: Vec<_> = hatch::pixels(width, height, hatch::period(scale)).collect();
    assert_eq!(dots, expected, "1 device pixel for each pixel of the lines");
    assert!(dots.iter().all(|(x, y)| *x < width && *y < height));
    let text = cx.update(|_, cx| theme(cx).colors.text);
    let line = quads
        .iter()
        .find(|quad| quad.bounds.size.width.0 <= 1.01)
        .expect("a line");
    assert_eq!(line.background.as_solid(), Some(gpui::Hsla::from(text)));
}

// ---------- The bars ----------

#[gpui::test]
fn the_progress_bar_has_its_value_and_moves_only_while_its_motion_runs(cx: &mut TestAppContext) {
    let value = Rc::new(Cell::new(20.0));
    let shown = Rc::clone(&value);
    let cx = open(cx, move |_, _| {
        div()
            .w(px(200.0))
            .child(ProgressBar::new("job", "Export progress", shown.get()))
            .into_any_element()
    });
    let bar = node(cx, "ProgressIndicator", "Export progress");
    assert_eq!(bar["aria"]["numeric_value"], 20.0);
    assert_eq!(bar["aria"]["max_numeric_value"], 100.0);
    // Motion off: the new value shows at once and asks for no frame.
    value.set(62.4);
    assert_eq!(frames_asked(cx), 0);
    assert_eq!(
        node(cx, "ProgressIndicator", "Export progress")["aria"]["numeric_value"],
        62.0
    );
    // Motion on: the fill moves for 100 ms, then the window is idle.
    motion_on(cx);
    value.set(90.0);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let asked = cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(asked > 0, "the fill moves");
    wait(cx, 400);
    assert_eq!(frames_asked(cx), 0, "a motion that ended asks for no frame");
    // A value out of the range is clamped.
    value.set(140.0);
    assert_eq!(
        node(cx, "ProgressIndicator", "Export progress")["aria"]["numeric_value"],
        100.0
    );
}

#[gpui::test]
fn the_disk_bar_shows_the_texts_of_the_view_logic_and_storage_works(cx: &mut TestAppContext) {
    let status = Status {
        disk: DiskStatus {
            state: DiskState::Full,
            free_bytes: 400_000_000,
        },
        ..Status::default()
    };
    let view = disk_bar(Some(&status)).expect("a bar");
    let clicks = Rc::new(Cell::new(0));
    let seen = Rc::clone(&clicks);
    let shown = view.clone();
    let cx = open(cx, move |_, _| {
        let seen = Rc::clone(&seen);
        div()
            .w(px(600.0))
            .child(DiskBar::new("disk", shown.clone(), move |_, _| {
                seen.set(seen.get() + 1);
            }))
            .into_any_element()
    });
    let bar = node(cx, "Alert", view.title);
    assert_eq!(bar["aria"]["label"], "Disk full");
    let shown = texts(cx);
    assert!(shown.contains(&view.detail), "{shown:?}");
    assert!(shown.contains(&"Storage".to_owned()));
    assert_eq!(find(cx, "Image", Some("Error")).len(), 1, "the error mark");
    click(cx, "disk-storage");
    keys(cx, "tab tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Storage"));
    keys(cx, "enter");
    assert_eq!(clicks.get(), 2, "a click and Enter open Storage");
}

#[gpui::test]
fn the_cap_meter_shows_its_text_and_its_bar(cx: &mut TestAppContext) {
    let cx = open(cx, |_, _| {
        div()
            .w(px(208.0))
            .child(CapMeter::new("cap", 3_000_000_000, 10_000_000_000))
            .into_any_element()
    });
    let meter = cap_meter(3_000_000_000, 10_000_000_000);
    let shown = texts(cx);
    // `Cap` of `CapMeter.svelte` in the capitals of `.label`.
    assert!(shown.contains(&"CAP".to_owned()), "{shown:?}");
    assert!(shown.contains(&meter.text), "{shown:?}");
    let bar = node(cx, "ProgressIndicator", "Highlights");
    assert_eq!(bar["aria"]["numeric_value"], meter.percent.round());
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Help: Cap"));
    assert!(
        tree(cx).contains(TIP_CAP_METER),
        "the tip of the view logic"
    );
}

// ---------- The keycap ----------

#[gpui::test]
fn the_keycap_shows_its_states_by_frame_and_fill(cx: &mut TestAppContext) {
    let state = Rc::new(Cell::new(KeycapState::Rest));
    let hero = Rc::new(Cell::new(false));
    let (shown, big) = (Rc::clone(&state), Rc::clone(&hero));
    let cx = open(cx, move |_, _| {
        let cap = Keycap::new("key", "Ctrl+F8").state(shown.get());
        let cap = if big.get() { cap.hero() } else { cap };
        div().p(px(20.0)).child(cap).into_any_element()
    });
    let (text, inv, control) = cx.update(|_, cx| {
        let c = theme(cx).colors;
        (c.text, c.inv, c.control)
    });
    let scale = cx.update(|window, _| window.scale_factor());
    // The keycap box: the first quad at the padding.
    let quads = |cx: &mut VisualTestContext| -> Vec<gpui::Quad> {
        cx.update(|window, _| window.painted_quads())
            .into_iter()
            .filter(|quad| quad.bounds.origin.x.0 == 40.0 && quad.bounds.origin.y.0 == 40.0)
            .collect()
    };
    // GPUI paints a frame with sides of 2 widths as 1 quad for each side, each in a mask of
    // that side: the heights of the top and the bottom strip in px.
    let edges = |cx: &mut VisualTestContext, color: gpui::Rgba| -> (f32, f32) {
        let strips: Vec<gpui::Quad> = quads(cx)
            .into_iter()
            .filter(|quad| {
                quad.background.as_solid() == Some(color.into())
                    && quad.content_mask.bounds.size.width == quad.bounds.size.width
                    && quad.content_mask.bounds.size.height < quad.bounds.size.height
            })
            .collect();
        let top = strips.iter().min_by(|a, b| {
            a.content_mask
                .bounds
                .origin
                .y
                .0
                .total_cmp(&b.content_mask.bounds.origin.y.0)
        });
        let bottom = strips.iter().max_by(|a, b| {
            a.content_mask
                .bounds
                .origin
                .y
                .0
                .total_cmp(&b.content_mask.bounds.origin.y.0)
        });
        let height = |quad: Option<&gpui::Quad>| {
            quad.map_or(0.0, |quad| quad.content_mask.bounds.size.height.0 / scale)
        };
        (height(top), height(bottom))
    };
    let fill = |cx: &mut VisualTestContext| quads(cx)[0].background.as_solid();
    assert_eq!(
        edges(cx, text),
        (1.0, 3.0),
        "a frame of 1 px with a thick bottom edge"
    );
    assert_eq!(fill(cx), Some(control.into()));
    assert_eq!(node(cx, "Label", "Ctrl+F8")["aria"]["description"], "Key");
    state.set(KeycapState::Listening);
    cx.update(|window, _| window.refresh());
    assert!(
        quads(cx)
            .iter()
            .any(|quad| quad.border_style == gpui::BorderStyle::Dashed),
        "a dashed frame"
    );
    assert_eq!(
        node(cx, "Label", "Ctrl+F8")["aria"]["description"],
        "Listening"
    );
    state.set(KeycapState::Pressed);
    cx.update(|window, _| window.refresh());
    assert_eq!(fill(cx), Some(inv.into()), "inverse");
    assert_eq!(edges(cx, inv), (1.0, 3.0));
    state.set(KeycapState::Rest);
    hero.set(true);
    cx.update(|window, _| window.refresh());
    assert_eq!(
        quads(cx)[0].bounds.size.height.0 / scale,
        96.0,
        "the hero height"
    );
    assert_eq!(edges(cx, text), (2.0, 8.0), "the frame of the hero");
    keys(cx, "tab");
    assert_eq!(focused_name(cx), None, "a keycap is no Tab stop");
}

// ---------- The number field ----------

fn bitrate() -> NumberSpec {
    NumberSpec::new("Bitrate in Mbps", "Mbps")
        .range(1.0, Some(200.0))
        .fallback(20.0)
}

fn input_value(cx: &mut VisualTestContext, name: &str) -> String {
    node(cx, "TextInput", name)["aria"]["value"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

#[gpui::test]
fn the_number_field_takes_digits_clamps_and_steps(cx: &mut TestAppContext) {
    let (field, cx) = open_view(cx, |window, cx| {
        NumberField::new(bitrate(), 20.0, window, cx)
    });
    let changes = calls::<f64>();
    let seen = Rc::clone(&changes);
    cx.update(|_, cx| {
        cx.subscribe(&field, move |_, NumberFieldEvent::Changed(value), _| {
            seen.borrow_mut().push(*value);
        })
        .detach();
    });
    assert!(texts(cx).contains(&"Mbps".to_owned()), "the unit");
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Bitrate in Mbps"));
    keys(cx, "ctrl-a 1 2 a");
    assert_eq!(
        input_value(cx, "Bitrate in Mbps"),
        "12",
        "a letter is refused"
    );
    keys(cx, "- .");
    assert_eq!(
        input_value(cx, "Bitrate in Mbps"),
        "12",
        "no sign, no point"
    );
    keys(cx, "enter");
    assert_eq!(*changes.borrow(), [12.0]);
    keys(cx, "up up down");
    assert_eq!(input_value(cx, "Bitrate in Mbps"), "13");
    assert_eq!(
        *changes.borrow(),
        [12.0, 13.0, 14.0, 13.0],
        "each arrow key changes it"
    );
    // Above the limit: Enter takes the limit, as the Svelte handler does.
    keys(cx, "ctrl-a 4 5 0 enter");
    assert_eq!(input_value(cx, "Bitrate in Mbps"), "200");
    assert_eq!(field.read_with(cx, |field, _| field.value()), 200.0);
    keys(cx, "up");
    assert_eq!(
        input_value(cx, "Bitrate in Mbps"),
        "200",
        "Up stops at the limit"
    );
    // Empty: the fallback of the handler (`valueAsNumber || 20`) when the focus leaves.
    keys(cx, "ctrl-a backspace");
    cx.update(|window, cx| {
        window.blur(cx);
        window.refresh();
    });
    cx.run_until_parked();
    assert_eq!(input_value(cx, "Bitrate in Mbps"), "20");
    assert_eq!(changes.borrow().last(), Some(&20.0));
}

#[gpui::test]
fn a_refused_key_keeps_the_caret_the_selection_and_the_undo(cx: &mut TestAppContext) {
    let (_, cx) = open_view(cx, |window, cx| {
        NumberField::new(bitrate(), 20.0, window, cx)
    });
    keys(cx, "tab ctrl-a 1 2 left a");
    assert_eq!(
        input_value(cx, "Bitrate in Mbps"),
        "12",
        "a letter is refused"
    );
    keys(cx, "3");
    assert_eq!(
        input_value(cx, "Bitrate in Mbps"),
        "132",
        "the caret stayed between the digits"
    );
    keys(cx, "ctrl-z");
    assert_eq!(
        input_value(cx, "Bitrate in Mbps"),
        "12",
        "the undo list stayed: Ctrl+Z takes back the 3"
    );
    keys(cx, "ctrl-a - 7");
    assert_eq!(
        input_value(cx, "Bitrate in Mbps"),
        "7",
        "the selection stayed: the next digit replaces the whole text"
    );
}

fn limit_mb(max: f64) -> NumberSpec {
    NumberSpec::new("Limit in MB", "MB")
        .range(1.0, Some(max))
        .fallback(25.0)
}

#[gpui::test]
fn a_new_spec_gives_the_field_its_new_limits(cx: &mut TestAppContext) {
    // Advanced turns on: the limit goes from 50 to 10,000 in the kept view.
    let (field, cx) = open_view(cx, |window, cx| {
        NumberField::new(limit_mb(50.0), 20.0, window, cx)
    });
    field.update(cx, |field, cx| field.set_spec(limit_mb(10_000.0), cx));
    keys(cx, "tab ctrl-a 1 0 0 enter");
    assert_eq!(input_value(cx, "Limit in MB"), "100");
    assert_eq!(field.read_with(cx, |field, _| field.value()), 100.0);
    // Advanced turns off: the field keeps its text, as the browser field when `max` changes,
    // and Enter takes the new limit.
    field.update(cx, |field, cx| field.set_spec(limit_mb(50.0), cx));
    assert_eq!(input_value(cx, "Limit in MB"), "100");
    keys(cx, "enter");
    assert_eq!(input_value(cx, "Limit in MB"), "50");
    assert_eq!(field.read_with(cx, |field, _| field.value()), 50.0);
    // The value of the screen (`Math.min(limit, max)`) is clamped to the new limit too.
    field.update(cx, |field, cx| {
        field.set_spec(limit_mb(10_000.0), cx);
        field.set_value(500.0, cx);
        field.set_spec(limit_mb(50.0), cx);
        field.set_value(500.0, cx);
    });
    assert_eq!(input_value(cx, "Limit in MB"), "50");
    // A new fallback (the floor of the profile) is the value of an empty field.
    field.update(cx, |field, cx| {
        field.set_spec(limit_mb(50.0).fallback(8.0), cx)
    });
    keys(cx, "ctrl-a backspace enter");
    assert_eq!(input_value(cx, "Limit in MB"), "8");
    // An equal spec notifies nobody.
    let notified = Rc::new(Cell::new(0));
    let count = Rc::clone(&notified);
    cx.update(|_, cx| {
        cx.observe(&field, move |_, _| count.set(count.get() + 1))
            .detach();
    });
    field.update(cx, |field, cx| {
        field.set_spec(limit_mb(50.0).fallback(8.0), cx)
    });
    cx.run_until_parked();
    assert_eq!(notified.get(), 0);
}

#[gpui::test]
fn a_new_count_of_decimals_shows_the_value_with_them(cx: &mut TestAppContext) {
    let (field, cx) = open_view(cx, |window, cx| {
        NumberField::new(bitrate(), 20.0, window, cx)
    });
    field.update(cx, |field, cx| {
        field.set_spec(bitrate().step(0.5, 1), cx);
    });
    assert_eq!(input_value(cx, "Bitrate in Mbps"), "20.0");
    keys(cx, "tab end backspace 5 enter");
    assert_eq!(
        input_value(cx, "Bitrate in Mbps"),
        "20.5",
        "the point goes in now"
    );
}

/// The x of the caret in logical px: the only quad of 1 device pixel width.
fn caret_x(cx: &mut VisualTestContext) -> f32 {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let scale = cx.update(|window, _| window.scale_factor());
    let quads = cx.update(|window, _| window.painted_quads());
    let caret = quads
        .iter()
        .find(|quad| (quad.bounds.size.width.0 - scale).abs() < 0.01)
        .expect("the caret");
    caret.bounds.origin.x.0 / scale
}

#[gpui::test]
fn the_number_sits_at_the_right_and_a_click_lands_on_its_digit(cx: &mut TestAppContext) {
    let (_, cx) = open_view(cx, |window, cx| {
        NumberField::new(bitrate(), 20.0, window, cx)
    });
    let field = cx
        .debug_bounds("number-Bitrate in Mbps")
        .expect("the field");
    let (left, right) = (f32::from(field.left()), f32::from(field.right()));
    keys(cx, "tab end");
    let end = caret_x(cx);
    keys(cx, "home");
    let start = caret_x(cx);
    let digit = (end - start) / 2.0;
    assert!(
        end > right - 16.0 && end <= right,
        "the end of 20 at the right edge: {end} in {left}..{right}"
    );
    assert!(
        start - left > right - end + digit,
        "the room is at the left (.input--number): {start} and {end} in {left}..{right}"
    );
    // 3 digits; a click in the middle of the 2nd one puts the caret after it.
    keys(cx, "ctrl-a 1 2 3");
    let end = caret_x(cx);
    keys(cx, "home");
    let start = caret_x(cx);
    let digit = (end - start) / 3.0;
    cx.simulate_click(
        point(px(start + digit * 1.6), field.center().y),
        Modifiers::none(),
    );
    cx.run_until_parked();
    keys(cx, "0");
    assert_eq!(
        input_value(cx, "Bitrate in Mbps"),
        "1203",
        "the caret at the clicked digit"
    );
}

#[gpui::test]
fn a_disabled_number_field_takes_no_focus_and_no_key(cx: &mut TestAppContext) {
    let (field, cx) = open_view(cx, |window, cx| {
        let mut field = NumberField::new(
            NumberSpec::new("Cap in GB", "GB").fallback(50.0),
            50.0,
            window,
            cx,
        );
        field.set_disabled(true, window, cx);
        field
    });
    click(cx, "number-Cap in GB");
    keys(cx, "tab up 7");
    assert_eq!(focused_name(cx), None);
    assert_eq!(input_value(cx, "Cap in GB"), "50");
    assert_eq!(field.read_with(cx, |field, _| field.value()), 50.0);
}

#[gpui::test]
fn the_decimal_field_keeps_its_decimals(cx: &mut TestAppContext) {
    let (_, cx) = open_view(cx, |window, cx| {
        NumberField::new(
            NumberSpec::new("Floor in bits per pixel", "bpp")
                .range(0.005, Some(0.2))
                .step(0.005, 3)
                .fallback(0.035)
                .wide(),
            0.035,
            window,
            cx,
        )
    });
    assert_eq!(input_value(cx, "Floor in bits per pixel"), "0.035");
    keys(cx, "tab up");
    assert_eq!(input_value(cx, "Floor in bits per pixel"), "0.040");
    keys(cx, "ctrl-a 0 . 0 1 2 3 enter");
    // Math.round(0.0123 * 200) / 200, shown with 3 decimals.
    assert_eq!(input_value(cx, "Floor in bits per pixel"), "0.010");
}

// ---------- The findings ----------

#[gpui::test]
fn the_findings_show_the_worst_first_with_their_buttons(cx: &mut TestAppContext) {
    let list = vec![
        sample_finding("overlay", FindingLevel::Info, "Discord overlay", None),
        sample_finding(
            "xbox_game_bar",
            FindingLevel::MayAffect,
            "Xbox Game Bar",
            Some("Turn it off."),
        ),
        sample_finding(
            "save_key_taken",
            FindingLevel::Blocks,
            "A program with a very long name",
            Some("Change the key."),
        ),
    ];
    let actions = calls::<FindingAction>();
    let seen = Rc::clone(&actions);
    let shown = list.clone();
    let buttons = Rc::new(Cell::new(true));
    let with = Rc::clone(&buttons);
    let cx = open(cx, move |_, _| {
        let seen = Rc::clone(&seen);
        let findings = Findings::new("pc", &shown)
            .on_action(move |action, _, _| seen.borrow_mut().push(*action));
        let findings = if with.get() {
            findings
        } else {
            findings.no_buttons()
        };
        div().w(px(700.0)).child(findings).into_any_element()
    });
    let items = labels_in(cx, "List", "Findings", "ListItem");
    assert_eq!(
        items,
        [
            "A program with a very long name",
            "Xbox Game Bar",
            "Discord overlay"
        ],
        "the worst level first"
    );
    let marks = labels_in(cx, "List", "Findings", "Image");
    assert_eq!(
        marks,
        ["Blocks", "May affect", "Info"],
        "the words of LEVELS"
    );
    let shown = texts(cx);
    let long = &list[2];
    assert!(
        shown.contains(&shorten(&long.name, NAME_LIMIT)),
        "{shown:?}"
    );
    assert!(shown.contains(&shorten(&long.detail, DETAIL_LIMIT)));
    assert!(!shown.contains(&long.name), "the long name is shortened");
    assert_eq!(
        node(cx, "ListItem", &long.name)["aria"]["description"],
        long.detail.as_str(),
        "the whole detail for a screen reader"
    );
    // The buttons of `finding_action`, by their names.
    let key = finding_action(&list[2]).expect("a key action");
    let windows = finding_action(&list[1]).expect("a Windows action");
    assert_eq!(find(cx, "Button", Some("Change save key")).len(), 1);
    assert_eq!(find(cx, "Button", Some("Open Windows settings")).len(), 1);
    assert!(texts(cx).contains(&key.label().to_owned()));
    click(
        cx,
        "pc-save_key_taken:A program with a very long name-action",
    );
    click(cx, "pc-xbox_game_bar:Xbox Game Bar-action");
    assert_eq!(*actions.borrow(), [key, windows]);
    // The help of a finding with no fix says that no action is necessary.
    for _ in 0..7 {
        keys(cx, "tab");
        if focused_name(cx).as_deref() == Some("Help: Discord overlay") {
            break;
        }
    }
    assert_eq!(focused_name(cx).as_deref(), Some("Help: Discord overlay"));
    assert!(tree(cx).contains(NO_FIX));
    // The first run: no buttons.
    buttons.set(false);
    cx.update(|window, _| window.refresh());
    assert_eq!(find(cx, "Button", Some("Change save key")).len(), 0);
    assert_eq!(find(cx, "Button", Some("Open Windows settings")).len(), 0);
}

// ---------- The update bar ----------

#[gpui::test]
fn the_update_bar_shows_ready_installing_and_the_download(cx: &mut TestAppContext) {
    let state = Rc::new(RefCell::new(UpdateState::default()));
    let installs = Rc::new(Cell::new(0));
    let cancels = Rc::new(Cell::new(0));
    let (shown, i, c) = (Rc::clone(&state), Rc::clone(&installs), Rc::clone(&cancels));
    let cx = open(cx, move |_, _| {
        let (i, c) = (Rc::clone(&i), Rc::clone(&c));
        div()
            .w(px(600.0))
            .child(UpdateBar::new(
                "up",
                &shown.borrow(),
                move |_, _| i.set(i.get() + 1),
                move |_, _| c.set(c.get() + 1),
            ))
            .into_any_element()
    });
    assert!(find(cx, "Status", None).is_empty(), "no update: no bar");
    let info = update_info();
    state.borrow_mut().found = Some(info.clone());
    cx.update(|window, _| window.refresh());
    assert_eq!(
        node(cx, "Status", "Update ready")["aria"]["label"],
        "Update ready"
    );
    let version = version_text(&info.version, Some(&info.sha));
    assert!(texts(cx).contains(&version), "{:?}", texts(cx));
    // The notes in the tip: 5 lines or fewer.
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Help: Update ready"));
    let all = tree(cx);
    for line in note_lines(&info.notes) {
        assert!(all.contains(&line), "the note {line}");
    }
    click(cx, "up-install");
    for _ in 0..3 {
        if focused_name(cx).as_deref() == Some("Install") {
            break;
        }
        keys(cx, "tab");
    }
    keys(cx, "enter");
    assert_eq!(installs.get(), 2, "a click and Enter install");
    // From the click to the failure or the cancel the model says `installing`: Install is off.
    state.borrow_mut().installing = true;
    cx.update(|window, _| window.refresh());
    click(cx, "up-install");
    assert_eq!(installs.get(), 2);
    assert_eq!(find(cx, "Button", Some("Install")).len(), 1);
    // The download.
    state.borrow_mut().download = Some(DownloadState {
        done_bytes: 12_400_000,
        total_bytes: 31_800_000,
    });
    cx.update(|window, _| window.refresh());
    node(cx, "Alert", "Downloading");
    assert!(texts(cx).contains(&download_text(12_400_000, 31_800_000)));
    keys(cx, "tab");
    assert!(tree(cx).contains(TIP_DOWNLOAD));
    click(cx, "up-cancel");
    assert_eq!(cancels.get(), 1);
    // A download of an unknown size shows the version.
    state.borrow_mut().download = Some(DownloadState::default());
    cx.update(|window, _| window.refresh());
    assert!(texts(cx).contains(&version));
}

// ---------- The lost bar ----------

#[gpui::test]
fn the_lost_bar_shows_the_view_logic_and_turns_the_game_off(cx: &mut TestAppContext) {
    let status = HighlightsStatus {
        lost: Some(LostDetection {
            game: "Valorant".into(),
            since_ms: 78_240_000,
            reason: LostReason::PictureShape,
        }),
        ..HighlightsStatus::default()
    };
    let config = HighlightsConfig {
        enabled: true,
        ..HighlightsConfig::default()
    };
    let view = lost_bar(Some(&status), Some(&config), 0).expect("a bar");
    let games = calls::<String>();
    let seen = Rc::clone(&games);
    let shown = view.clone();
    let cx = open(cx, move |_, _| {
        let seen = Rc::clone(&seen);
        div()
            .w(px(600.0))
            .child(LostBar::new("lost", shown.clone(), move |game, _, _| {
                seen.borrow_mut().push(game.to_owned());
            }))
            .into_any_element()
    });
    node(cx, "Alert", "No detection");
    assert!(texts(cx).contains(&view.detail));
    keys(cx, "tab");
    assert!(tree(cx).contains(view.tip));
    click(cx, "lost-turn-off");
    assert_eq!(*games.borrow(), ["Valorant"]);
}

// ---------- The speaker name ----------

fn voices() -> Vec<VoiceInfo> {
    ["Mira", "Max", "Mo"]
        .iter()
        .enumerate()
        .map(|(index, name)| VoiceInfo {
            id: format!("v{index}"),
            name: (*name).into(),
            color: "#FFFFFF".into(),
            own: false,
            clips: 2,
            last_unix_ms: 0,
        })
        .collect()
}

fn speaker<'a>(
    cx: &'a mut TestAppContext,
    label: &'static str,
) -> (
    Entity<SpeakerName>,
    common::Calls<SpeakerNameEvent>,
    &'a mut VisualTestContext,
) {
    let (name, cx) = open_view(cx, move |window, cx| {
        let mut name = SpeakerName::new(2, label, window, cx);
        name.set_voices(voices(), Vec::new(), cx);
        name
    });
    let events = calls::<SpeakerNameEvent>();
    let seen = Rc::clone(&events);
    cx.update(|_, cx| {
        cx.subscribe(&name, move |_, event: &SpeakerNameEvent, _| {
            seen.borrow_mut().push(event.clone());
        })
        .detach();
    });
    (name, events, cx)
}

#[gpui::test]
fn a_click_selects_and_enter_types_a_new_name(cx: &mut TestAppContext) {
    let (name, events, cx) = speaker(cx, "Speaker 2");
    assert_eq!(
        texts(cx).iter().filter(|t| *t == "2").count(),
        1,
        "the number cell"
    );
    click(cx, "speaker-name-2");
    assert_eq!(*events.borrow(), [SpeakerNameEvent::Select]);
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Speaker 2"));
    keys(cx, "enter");
    assert!(name.read_with(cx, |name, _| name.typing()));
    assert_eq!(focused_name(cx).as_deref(), Some("Name of speaker 2"));
    assert_eq!(
        input_value(cx, "Name of speaker 2"),
        "",
        "no text for Speaker 2"
    );
    keys(cx, "k a i enter");
    assert_eq!(
        events.borrow().last(),
        Some(&SpeakerNameEvent::End(Some("kai".into())))
    );
    assert!(!name.read_with(cx, |name, _| name.typing()));
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Speaker 2"),
        "the focus comes back"
    );
    // Each typed character after 24 is refused (`maxlength`).
    keys(cx, "enter");
    for _ in 0..30 {
        keys(cx, "x");
    }
    assert_eq!(input_value(cx, "Name of speaker 2").chars().count(), 24);
    // Esc keeps the old name.
    keys(cx, "escape");
    assert_eq!(events.borrow().last(), Some(&SpeakerNameEvent::End(None)));
    // A click outside (the field loses the focus) ends it with the text.
    keys(cx, "enter");
    keys(cx, "z");
    cx.update(|window, cx| {
        window.blur(cx);
        window.refresh();
    });
    cx.run_until_parked();
    assert_eq!(
        events.borrow().last(),
        Some(&SpeakerNameEvent::End(Some("z".into())))
    );
}

#[gpui::test]
fn a_double_click_selects_the_name_and_a_voice_of_the_list_can_be_taken(cx: &mut TestAppContext) {
    let (name, events, cx) = speaker(cx, "Mira");
    let at = common::center(cx, "speaker-name-2");
    cx.simulate_click(at, Modifiers::none());
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 2,
    });
    cx.run_until_parked();
    assert!(events.borrow().contains(&SpeakerNameEvent::Start));
    assert_eq!(input_value(cx, "Name of speaker 2"), "Mira");
    // The name is selected: a typed letter replaces it.
    keys(cx, "m");
    assert_eq!(input_value(cx, "Name of speaker 2"), "m");
    // The list: the voices with M, not the current name.
    let list = labels_in(cx, "Menu", "Voices", "MenuItem");
    assert_eq!(list, ["Max", "Mo"]);
    keys(cx, "down down enter");
    assert_eq!(
        events.borrow().last(),
        Some(&SpeakerNameEvent::Take("v2".into()))
    );
    assert!(!name.read_with(cx, |name, _| name.typing()));
    // Tab ends the typing with the text.
    keys(cx, "enter");
    keys(cx, "z tab");
    assert_eq!(
        events.borrow().last(),
        Some(&SpeakerNameEvent::End(Some("z".into())))
    );
}

#[gpui::test]
fn a_speaker_name_takes_a_new_number_and_a_cancel_from_outside(cx: &mut TestAppContext) {
    let (name, events, cx) = speaker(cx, "Speaker 2");
    keys(cx, "tab enter");
    assert_eq!(focused_name(cx).as_deref(), Some("Name of speaker 2"));
    // Another action ends the typing: no event, and the name keeps the focus.
    cx.update(|window, cx| name.update(cx, |name, cx| name.cancel(window, cx)));
    cx.run_until_parked();
    assert!(!name.read_with(cx, |name, _| name.typing()));
    assert_eq!(*events.borrow(), [SpeakerNameEvent::Start]);
    assert_eq!(focused_name(cx).as_deref(), Some("Speaker 2"));
    // The panel shows another speaker: a typing of the old one ends with no event.
    keys(cx, "enter");
    cx.update(|window, cx| name.update(cx, |name, cx| name.set_number(5, window, cx)));
    cx.run_until_parked();
    assert!(!name.read_with(cx, |name, _| name.typing()));
    assert_eq!(
        *events.borrow(),
        [SpeakerNameEvent::Start, SpeakerNameEvent::Start]
    );
    assert!(texts(cx).contains(&"5".to_owned()), "the number cell");
    click(cx, "speaker-name-5");
    keys(cx, "enter");
    assert_eq!(focused_name(cx).as_deref(), Some("Name of speaker 5"));
    keys(cx, "k a i enter");
    assert_eq!(
        events.borrow().last(),
        Some(&SpeakerNameEvent::End(Some("kai".into()))),
        "the field of the new number ends the typing"
    );
}

#[gpui::test]
fn a_hidden_speaker_is_gray_and_the_panel_name_is_large(cx: &mut TestAppContext) {
    let (name, _, cx) = speaker(cx, "Speaker 2");
    let (stroke, control) = cx.update(|_, cx| {
        let c = theme(cx).colors;
        (c.stroke, c.stroke_control)
    });
    let scale = cx.update(|window, _| window.scale_factor());
    // The frame of the number cell: the quad of 16 x 16 px.
    let cell_border = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.update(|window, _| window.painted_quads())
            .into_iter()
            .find(|quad| {
                (quad.bounds.size.width.0 / scale - 16.0).abs() < 0.01
                    && (quad.bounds.size.height.0 / scale - 16.0).abs() < 0.01
            })
            .expect("the number cell")
            .border_color
    };
    assert_eq!(cell_border(cx), control.into());
    name.update(cx, |name, cx| name.set_hidden(true, cx));
    assert_eq!(
        cell_border(cx),
        stroke.into(),
        "the light frame of a hidden speaker"
    );
    name.update(cx, |name, cx| name.set_hidden(false, cx));
    assert_eq!(cell_border(cx), control.into());
    // `.spk-block .spk-name`: the body type of 20 px lines, not the caption of 16 px.
    let height = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        f32::from(
            cx.debug_bounds("speaker-name-2")
                .expect("the name")
                .size
                .height,
        )
    };
    assert_eq!(height(cx), 16.0);
    name.update(cx, |name, cx| name.set_large(true, cx));
    assert_eq!(height(cx), 20.0);
}

/// The bounds of the field and of the voice list after `m` in the field of speaker 2.
fn voice_list_bounds(
    cx: &mut VisualTestContext,
) -> (gpui::Bounds<gpui::Pixels>, gpui::Bounds<gpui::Pixels>) {
    keys(cx, "tab enter m");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let field = cx.debug_bounds("speaker-typing-2").expect("the field");
    let list = cx.debug_bounds("speaker-voices").expect("the voice list");
    (field, list)
}

#[gpui::test]
fn the_voice_list_opens_below_the_field_when_it_has_room(cx: &mut TestAppContext) {
    let (_, cx) = open_view_at(cx, 40.0, |window, cx| {
        let mut name = SpeakerName::new(2, "Speaker 2", window, cx);
        name.set_voices(voices(), Vec::new(), cx);
        name
    });
    cx.simulate_resize(size(px(400.0), px(300.0)));
    let (field, list) = voice_list_bounds(cx);
    assert!(list.top() >= field.bottom(), "below: {list:?} {field:?}");
    assert_eq!(list.left(), field.left());
}

#[gpui::test]
fn the_voice_list_opens_above_a_field_at_the_bottom_of_the_window(cx: &mut TestAppContext) {
    let (_, cx) = open_view_at(cx, 240.0, |window, cx| {
        let mut name = SpeakerName::new(2, "Speaker 2", window, cx);
        name.set_voices(voices(), Vec::new(), cx);
        name
    });
    cx.simulate_resize(size(px(400.0), px(300.0)));
    let (field, list) = voice_list_bounds(cx);
    assert!(
        list.bottom() <= field.top() && list.top() >= px(0.0),
        "above and inside the window: {list:?} {field:?}"
    );
}

#[gpui::test]
fn equal_voices_notify_nobody(cx: &mut TestAppContext) {
    let (name, _, cx) = speaker(cx, "Speaker 2");
    let notified = Rc::new(Cell::new(0));
    let count = Rc::clone(&notified);
    cx.update(|_, cx| {
        cx.observe(&name, move |_, _| count.set(count.get() + 1))
            .detach();
    });
    name.update(cx, |name, cx| name.set_voices(voices(), Vec::new(), cx));
    cx.run_until_parked();
    assert_eq!(notified.get(), 0);
    name.update(cx, |name, cx| {
        name.set_voices(voices(), vec!["v0".into()], cx)
    });
    cx.run_until_parked();
    assert_eq!(notified.get(), 1, "a new refused voice draws again");
}

// ---------- The gallery ----------

/// The demo window on the tab `Kit`, with motion on.
fn kit(cx: &mut TestAppContext) -> (Entity<AppModel>, Entity<Gallery>, &mut VisualTestContext) {
    let (_, model, view, cx) = common::app(cx, Route::Kit, true);
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    motion_on(cx);
    let gallery = gallery_of(&view, cx);
    (model, gallery, cx)
}

fn gallery_of(view: &Entity<AppView>, cx: &mut VisualTestContext) -> Entity<Gallery> {
    view.read_with(cx, |view, _| view.screen_view(ScreenId::Kit).cloned())
        .expect("the gallery")
        .downcast::<Gallery>()
        .expect("a gallery view")
}

/// Scroll the gallery so that the element `selector` is in view, and click it.
fn reveal(cx: &mut VisualTestContext, gallery: &Entity<Gallery>, selector: &'static str) {
    cx.run_until_parked();
    let element = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no element {selector}"));
    let scroll = gallery.read_with(cx, |gallery, _| gallery.scroll().clone());
    let view = scroll.bounds();
    let offset = scroll.offset();
    let target = offset.y - (element.origin.y - view.origin.y) + px(120.0);
    scroll.set_offset(point(offset.x, target));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn snack_text(model: &Entity<AppModel>, cx: &mut VisualTestContext) -> Option<String> {
    model.read_with(cx, |model, cx| {
        model.snack(cx).map(|snack| snack.text.to_string())
    })
}

#[gpui::test]
fn each_live_control_of_the_shared_groups_reacts(cx: &mut TestAppContext) {
    let (model, gallery, cx) = kit(cx);
    // Step moves the progress bar, with its motion.
    reveal(cx, &gallery, "k-step");
    let before = by_id(cx, "k-progress")["aria"]["numeric_value"].clone();
    click(cx, "k-step");
    let after = by_id(cx, "k-progress")["aria"]["numeric_value"].clone();
    assert_ne!(before, after, "Step moves the bar");
    assert!(
        cx.update(|window, cx| window.simulate_next_frame(cx)) > 0,
        "the fill moves"
    );
    wait(cx, 400);
    // Storage shows a snackbar.
    reveal(cx, &gallery, "k-disk-storage");
    click(cx, "k-disk-storage");
    assert_eq!(snack_text(&model, cx).as_deref(), Some("Storage"));
    // Change makes the keycap listen; Esc ends it.
    reveal(cx, &gallery, "k-change");
    click(cx, "k-change");
    assert_eq!(by_id(cx, "k-keycap")["aria"]["description"], "Listening");
    keys(cx, "escape");
    assert_eq!(by_id(cx, "k-keycap")["aria"]["description"], "Key");
    // The number field takes digits and refuses a letter.
    reveal(cx, &gallery, "number-Bitrate in Mbps");
    click(cx, "number-Bitrate in Mbps");
    keys(cx, "ctrl-a 6 0 x enter");
    assert_eq!(input_value(cx, "Bitrate in Mbps"), "60");
    // A finding button shows a snackbar with its name.
    reveal(cx, &gallery, "k-findings-live-save_key_taken:Medal-action");
    click(cx, "k-findings-live-save_key_taken:Medal-action");
    assert_eq!(snack_text(&model, cx).as_deref(), Some("Change key"));
    // Install starts the fake download; it ends by itself.
    reveal(cx, &gallery, "k-update-live-install");
    click(cx, "k-update-live-install");
    assert_eq!(by_id(cx, "k-update-live")["aria"]["label"], "Downloading");
    wait(cx, 160);
    assert!(
        texts(cx).contains(&download_text(3_180_000, 31_800_000)),
        "{:?}",
        texts(cx)
    );
    for _ in 0..12 {
        wait(cx, 150);
    }
    assert_eq!(
        by_id(cx, "k-update-live")["aria"]["label"],
        "Update ready",
        "the download ended"
    );
    assert_eq!(snack_text(&model, cx).as_deref(), Some("Install"));
    // Cancel stops it.
    click(cx, "k-update-live-install");
    click(cx, "k-update-live-cancel");
    assert_eq!(by_id(cx, "k-update-live")["aria"]["label"], "Update ready");
    // Turn off shows a snackbar.
    reveal(cx, &gallery, "k-lost-live-turn-off");
    click(cx, "k-lost-live-turn-off");
    assert_eq!(snack_text(&model, cx).as_deref(), Some("Turn off"));
    // A speaker name takes a new name, and a voice of the list.
    reveal(cx, &gallery, "speaker-name-2");
    click(cx, "speaker-name-2");
    keys(cx, "enter");
    keys(cx, "m i down enter");
    assert_eq!(find(cx, "Button", Some("Mira")).len(), 1, "the voice Mira");
    click(cx, "speaker-name-1");
    keys(cx, "enter");
    keys(cx, "r i o enter");
    assert_eq!(find(cx, "Button", Some("rio")).len(), 1, "the typed name");
    // The values outlive a change of the screen.
    cx.update(|window, cx| {
        let app = window.root::<AppView>().flatten().expect("the app");
        app.update(cx, |app, cx| app.navigate(Route::Library, window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let app = window.root::<AppView>().flatten().expect("the app");
        app.update(cx, |app, cx| app.navigate(Route::Kit, window, cx));
    });
    cx.run_until_parked();
    assert_eq!(input_value(cx, "Bitrate in Mbps"), "60");
    assert_eq!(find(cx, "Button", Some("rio")).len(), 1);
}

#[gpui::test]
fn the_kit_tab_with_the_shared_groups_ends_idle(cx: &mut TestAppContext) {
    let (_, gallery, cx) = kit(cx);
    reveal(cx, &gallery, "k-step");
    let drawn = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let app = window.root::<AppView>().flatten().expect("the app");
            app.read(cx).frames()
        })
    };
    // A change draws a frame with no call of the test: the count below is not empty.
    let before = drawn(cx);
    click(cx, "k-step");
    assert!(drawn(cx) > before, "a click draws");
    // The motion of the fill and the sample snackbar of the gallery end by themselves.
    wait(cx, 9_000);
    assert_eq!(frames_asked(cx), 0, "an idle Kit tab asks for no frame");
    let idle = drawn(cx);
    for _ in 0..10 {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
    assert_eq!(drawn(cx), idle, "0 frames in 10 s with no input");
}

/// The live samples of the kit round WP-GP17 in the gallery react with motion on and end
/// idle: the busy `Export` for 2 s, the menu whose item `Merge into` opens it again.
#[gpui::test]
fn the_samples_of_the_kit_round_react_and_end_idle(cx: &mut TestAppContext) {
    let (_, gallery, cx) = kit(cx);
    reveal(cx, &gallery, "k17-export");
    click(cx, "k17-export");
    let busy = node(cx, "Button", "Export logs");
    assert_eq!(
        busy["aria"]["description"].as_str(),
        Some(fn8_app::kit::BUSY_DESCRIPTION),
        "{busy}"
    );
    wait(cx, 2_100);
    let idle = node(cx, "Button", "Export logs");
    assert!(
        idle["aria"]["description"].is_null(),
        "busy for 2 s: {idle}"
    );
    reveal(cx, &gallery, "k17-speaker-more-button");
    click(cx, "k17-speaker-more-button");
    // The shutter of the menu: an item takes a click after it.
    wait(cx, 300);
    click(cx, "k17-speaker-more-menu-item-3");
    wait(cx, 300);
    assert_eq!(
        find(cx, "Menu", Some("Merge into")).len(),
        1,
        "the new items"
    );
    keys(cx, "escape");
    wait(cx, 300);
    assert_eq!(find(cx, "Menu", None).len(), 0, "the menu closed");
    wait(cx, 9_000);
    assert_eq!(frames_asked(cx), 0, "an idle Kit tab asks for no frame");
}

/// The GPU pictures scroll up from the end of the gallery by [`SHARED_GROUPS_MAX`] at most:
/// the shared groups, the groups of the kit round WP-GP17 and the grid after them must fit.
#[gpui::test]
fn the_shared_groups_fit_in_the_pictures_of_the_gpu_run(cx: &mut TestAppContext) {
    let (_, gallery, cx) = kit(cx);
    for first in ["k-step", "k17-export"] {
        reveal(cx, &gallery, first);
        let bounds = cx.debug_bounds(first).expect("the first sample of a group");
        let scroll = gallery.read_with(cx, |gallery, _| gallery.scroll().clone());
        let content_bottom = scroll.bounds().origin.y
            + scroll.offset().y
            + scroll.max_offset().y
            + scroll.bounds().size.height;
        let from_end = f32::from(content_bottom - bounds.origin.y);
        assert!(
            from_end < SHARED_GROUPS_MAX,
            "{first} is {from_end} px above the end"
        );
    }
}

/// The distance from the end of the gallery that the GPU pictures cover: the shared groups
/// of WP-GP0K and the groups of the kit round WP-GP17.
const SHARED_GROUPS_MAX: f32 = 6_500.0;

// ---------- The GPU: pictures and the idle window (hidden windows, `--ignored`) ----------

/// The sizes of the pictures in device pixels.
const GPU_SIZES: [(u32, u32); 2] = [(1280, 800), (2560, 1440)];
/// The longest time of the pictures: with the 13 s of the idle check, the run stays under the
/// 60 s of the GPU rule of the owner.
const GPU_BUDGET: Duration = Duration::from_secs(30);
/// The seconds of the idle check that do not count, then the seconds that do.
const IDLE_WARM_UP: u64 = 3;
const IDLE_SECONDS: u64 = 10;

/// The options of a hidden window of `width` x `height` device pixels (no show, no focus, no
/// caption).
fn hidden(width: u32, height: u32) -> gpui::WindowOptions {
    gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
            origin: gpui::Point::default(),
            size: size(px(width as f32), px(height as f32)),
        })),
        show: false,
        titlebar: None,
        focus: false,
        ..Default::default()
    }
}

/// Draw until 2 frames in a row paint the same quads (at most 8), then read the picture back.
async fn settled(
    window: gpui::AnyWindowHandle,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<(image::RgbaImage, Vec<gpui::Quad>, Vec<gpui::Underline>)> {
    let mut last: Option<Vec<gpui::Bounds<gpui::ScaledPixels>>> = None;
    for _ in 0..8 {
        cx.background_executor()
            .timer(Duration::from_millis(16))
            .await;
        let quads: Vec<_> = window.update(cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            window
                .painted_quads()
                .iter()
                .map(|quad| quad.bounds)
                .collect()
        })?;
        if last.as_ref() == Some(&quads) {
            break;
        }
        last = Some(quads);
    }
    let (image, quads, underlines) = window.update(cx, |_, window, _| {
        (
            window.render_to_image(),
            window.painted_quads(),
            window.painted_underlines(),
        )
    })?;
    Ok((image?, quads, underlines))
}

/// The demo window on the tab `Kit` in a hidden window, with the config read.
async fn kit_window(
    width: u32,
    height: u32,
    dark: bool,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<(gpui::WindowHandle<AppView>, Entity<Gallery>)> {
    cx.update(|cx| {
        fn8_app::theme::Theme::set(dark, cx);
    });
    let backend = std::sync::Arc::new(common::themed_mock(dark));
    let window: gpui::WindowHandle<AppView> = cx
        .update(|cx| {
            let model = cx.new(|cx| {
                AppModel::new(
                    fn8_app::model::quiet_app(backend),
                    fn8_app::model::Startup::Quiet,
                    cx,
                )
            });
            cx.open_window(hidden(width, height), move |window, cx| {
                cx.new(|cx| AppView::new(model, Route::Kit, true, window, cx))
            })
        })
        .await?;
    fn8_app::shell::size_hidden_windows(width, height);
    for _ in 0..100 {
        let ready = window.update(cx, |view, _, cx| view.model().read(cx).config(cx).is_some())?;
        if ready {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(30))
            .await;
    }
    let gallery = window.update(cx, |view, _, _| {
        view.screen_view(ScreenId::Kit)
            .cloned()
            .and_then(|view| view.downcast::<Gallery>().ok())
    })?;
    let gallery = gallery.expect("the gallery of the demo");
    // The sample snackbar of the gallery: closed, so it draws no frame later.
    window.update(cx, |view, _, cx| {
        view.model().update(cx, |model, cx| model.close_snack(cx));
    })?;
    Ok((window, gallery))
}

/// The pictures of the shared groups: from the end of the gallery up by
/// [`SHARED_GROUPS_MAX`], with the checks of the look on each.
async fn shoot(
    width: u32,
    height: u32,
    dark: bool,
    start: std::time::Instant,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<Vec<String>> {
    let theme_name = if dark { "dark" } else { "light" };
    let (window, gallery) = kit_window(width, height, dark, cx).await?;
    let any: gpui::AnyWindowHandle = window.into();
    settled(any, cx).await?;
    let scroll = window.update(cx, |_, _, cx| gallery.read(cx).scroll().clone())?;
    let view = f32::from(scroll.bounds().size.height);
    let end = f32::from(scroll.max_offset().y);
    let last = (end + view - SHARED_GROUPS_MAX).max(0.0);
    let mut failures = Vec::new();
    let mut at = end;
    let mut index = 0;
    loop {
        if start.elapsed() > GPU_BUDGET {
            failures.push(format!(
                "{width}x{height} {theme_name}: the run took too long"
            ));
            break;
        }
        scroll.set_offset(point(px(0.0), px(-at)));
        window.update(cx, |_, window, _| window.refresh())?;
        let (image, quads, underlines) = settled(any, cx).await?;
        let name = format!("kit-shared-{index}-{width}x{height}-{theme_name}");
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui");
        std::fs::create_dir_all(&out)?;
        image.save(out.join(format!("{name}.png")))?;
        let found: Vec<String> =
            shot::hue_failures(image.as_raw(), image.width(), image.height(), &[])
                .into_iter()
                .chain(shot::picture_failures(image.as_raw()))
                .chain(shot::scene_failures(&quads, &underlines))
                .map(|failure| format!("{name}: {failure}"))
                .collect();
        println!("{name}: {} quads, {} failures", quads.len(), found.len());
        failures.extend(found);
        index += 1;
        if at <= last {
            break;
        }
        at = (at - view * 0.85).max(last);
    }
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(failures)
}

/// The frames of a hidden window of 2560 x 1440 on the shared groups in 10 s with no input:
/// a paint message each 16 ms, as Windows sends them to a visible window at 60 Hz.
async fn idle_frames(cx: &mut gpui::AsyncApp) -> gpui::Result<u64> {
    let (window, gallery) = kit_window(2560, 1440, true, cx).await?;
    let any: gpui::AnyWindowHandle = window.into();
    settled(any, cx).await?;
    let scroll = window.update(cx, |_, _, cx| gallery.read(cx).scroll().clone())?;
    let end = f32::from(scroll.max_offset().y);
    scroll.set_offset(point(
        px(0.0),
        px(-(end - SHARED_GROUPS_MAX / 2.0).max(0.0)),
    ));
    window.update(cx, |_, window, _| window.refresh())?;
    settled(any, cx).await?;
    let mut counted = 0;
    let mut before = window.update(cx, |view, _, _| view.frames())?;
    for second in 0..IDLE_WARM_UP + IDLE_SECONDS {
        let end = std::time::Instant::now() + Duration::from_secs(1);
        while std::time::Instant::now() < end {
            fn8_app::shell::paint_hidden_windows();
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
        }
        let drawn = window.update(cx, |view, _, _| view.frames())?;
        if second >= IDLE_WARM_UP {
            counted += drawn - before;
        }
        before = drawn;
    }
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(counted)
}

/// The GPU run: hidden windows only, under 60 s. 1 size for each run (the environment
/// variable `FN8_KIT_GPU_SIZE`, `1280` when it is not set), both themes; the run of 2560 also
/// counts the frames of the idle window. The pictures go to
/// `scratch/gpui/kit-shared-<n>-<width>x<height>-<theme>.png`.
///
/// `scripts/low.cmd cargo test -p fn8-app --test kit_shared -- --ignored gpu_`
#[test]
#[ignore]
fn gpu_shared_kit_pictures_and_idle() {
    let only: u32 = std::env::var("FN8_KIT_GPU_SIZE")
        .ok()
        .and_then(|size| size.parse().ok())
        .unwrap_or(1280);
    let sizes: Vec<(u32, u32)> = GPU_SIZES
        .into_iter()
        .filter(|(width, _)| *width == only)
        .collect();
    assert_eq!(sizes.len(), 1, "FN8_KIT_GPU_SIZE is 1280 or 2560");
    let idle = only == 2560;
    let failures = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let found = std::sync::Arc::clone(&failures);
    let start = std::time::Instant::now();
    gpui_platform::application()
        .with_assets(fn8_app::icons::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut gpui::App| {
            fn8_app::kit::init(cx);
            fn8_app::shell::init(cx);
            let names = cx.text_system().all_font_names();
            fn8_app::theme::Theme::set_font(fn8_app::theme::pick_font(&names), cx);
            cx.spawn(async move |cx| {
                let mut all = Vec::new();
                for (width, height) in sizes {
                    for dark in [true, false] {
                        match shoot(width, height, dark, start, cx).await {
                            Ok(more) => all.extend(more),
                            Err(error) => all.push(format!("{width}x{height}: {error:#}")),
                        }
                    }
                }
                if idle {
                    match idle_frames(cx).await {
                        Ok(frames) => {
                            println!("idle: {frames} frames in {IDLE_SECONDS} s");
                            if frames > 0 {
                                all.push(format!(
                                    "idle: {frames} frames in {IDLE_SECONDS} s, limit 0"
                                ));
                            }
                        }
                        Err(error) => all.push(format!("idle: {error:#}")),
                    }
                }
                println!("gpu run: {:.1} s", start.elapsed().as_secs_f32());
                found.lock().expect("the failures").extend(all);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    let failures = failures.lock().expect("the failures");
    assert!(failures.is_empty(), "{failures:#?}");
}
