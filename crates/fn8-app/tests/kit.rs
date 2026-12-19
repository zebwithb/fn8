//! The controls of the kit on the test platform of GPUI (no GPU): for each control the click,
//! the keys and the disabled state.

mod common;

use std::cell::Cell;
use std::rc::Rc;

use common::{calls, center, click, focused_name, keys, open, tree};
use fn8_app::icons::IconName;
use fn8_app::kit::{
    Button, GridSection, Help, IconButton, ListTabs, MenuButton, MenuItem, ScrollArea, Segment,
    Segmented, Select, Slider, Switch, TextInput, TextInputEvent, Thumb, ThumbCache, VirtualGrid,
    text,
};
use gpui::{
    AppContext as _, ClipboardItem, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    MouseDownEvent, ParentElement as _, ScrollDelta, ScrollEvent, SharedString, Styled as _,
    TestAppContext, div, point, px,
};

#[gpui::test]
fn button_click_keys_disabled(cx: &mut TestAppContext) {
    let count = Rc::new(Cell::new(0));
    let clicks = Rc::clone(&count);
    let cx = open(cx, move |_, _| {
        let clicks = Rc::clone(&clicks);
        Button::new("copy", "Copy")
            .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
            .into_any_element()
    });
    click(cx, "copy");
    assert_eq!(count.get(), 1, "a click runs the button");
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Copy"),
        "Tab focuses the button"
    );
    keys(cx, "enter");
    keys(cx, "space");
    assert_eq!(count.get(), 3, "Enter and Space run the button");
}

#[gpui::test]
fn disabled_button_takes_no_click_and_no_focus(cx: &mut TestAppContext) {
    let count = Rc::new(Cell::new(0));
    let clicks = Rc::clone(&count);
    let cx = open(cx, move |_, _| {
        let clicks = Rc::clone(&clicks);
        Button::new("retry", "Retry")
            .disabled(true)
            .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
            .into_any_element()
    });
    click(cx, "retry");
    keys(cx, "tab enter");
    assert_eq!(count.get(), 0);
    assert_eq!(focused_name(cx), None);
}

#[gpui::test]
fn icon_button_click_keys_disabled(cx: &mut TestAppContext) {
    let count = Rc::new(Cell::new(0));
    let clicks = Rc::clone(&count);
    let cx = open(cx, move |_, _| {
        let clicks = Rc::clone(&clicks);
        let second = Rc::clone(&clicks);
        div()
            .child(
                IconButton::new("fav", IconName::Star, "Favorite")
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            )
            .child(
                IconButton::new("bin", IconName::Bin, "Delete")
                    .disabled(true)
                    .on_click(move |_, _, _| second.set(second.get() + 100)),
            )
            .into_any_element()
    });
    click(cx, "fav");
    click(cx, "bin");
    assert_eq!(count.get(), 1, "the disabled button takes no click");
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Favorite"));
    keys(cx, "space");
    assert_eq!(count.get(), 2);
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Favorite"),
        "the disabled button is no Tab stop"
    );
}

#[gpui::test]
fn help_shows_its_tip_on_keyboard_focus(cx: &mut TestAppContext) {
    let cx = open(cx, |_, _| {
        // Away from the test pointer at (0, 0): the tip also shows on hover.
        div()
            .p(px(80.0))
            .child(Help::new(
                "help",
                "Desktop",
                "fn8 records the desktop while no game runs.",
            ))
            .into_any_element()
    });
    assert!(!tree(cx).contains("Tooltip"), "no tip at rest");
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Help: Desktop"));
    let shown = tree(cx);
    assert!(
        shown.contains("\"Tooltip\""),
        "the tip shows on keyboard focus: {shown}"
    );
    assert!(shown.contains("fn8 records the desktop while no game runs."));
    keys(cx, "escape");
    assert!(!tree(cx).contains("\"Tooltip\""), "Esc hides the tip");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Help: Desktop"),
        "Esc keeps the focus"
    );
}

#[gpui::test]
fn switch_click_keys_disabled(cx: &mut TestAppContext) {
    let changes = calls::<bool>();
    let seen = Rc::clone(&changes);
    let cx = open(cx, move |_, _| {
        let seen = Rc::clone(&seen);
        let off = Rc::clone(&seen);
        div()
            .child(
                Switch::new("desktop", "Desktop", false)
                    .on_change(move |on, _, _| seen.borrow_mut().push(*on)),
            )
            .child(
                Switch::new("balance", "Balance", true)
                    .disabled(true)
                    .on_change(move |on, _, _| off.borrow_mut().push(!*on)),
            )
            .into_any_element()
    });
    click(cx, "desktop");
    click(cx, "balance");
    assert_eq!(
        *changes.borrow(),
        vec![true],
        "a click turns it on; the disabled one ignores"
    );
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Desktop"));
    keys(cx, "space");
    assert_eq!(*changes.borrow(), vec![true, true]);
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Desktop"),
        "the disabled switch is no Tab stop"
    );
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    Window,
    Monitor,
}

#[gpui::test]
fn segmented_click_arrows_disabled(cx: &mut TestAppContext) {
    let changes = calls::<Source>();
    let seen = Rc::clone(&changes);
    let value = Rc::new(Cell::new(Source::Window));
    let current = Rc::clone(&value);
    let disabled = Rc::new(Cell::new(false));
    let off = Rc::clone(&disabled);
    let cx = open(cx, move |_, _| {
        let seen = Rc::clone(&seen);
        let current_set = Rc::clone(&current);
        Segmented::new(
            "source",
            "Source",
            vec![
                Segment::new(Source::Window, "Window"),
                Segment::new(Source::Monitor, "Monitor"),
            ],
            Some(current.get()),
        )
        .disabled(off.get())
        .on_change(move |value, _, _| {
            seen.borrow_mut().push(*value);
            current_set.set(*value);
        })
        .into_any_element()
    });
    let monitor = center(cx, "source-segment-1");
    cx.simulate_click(monitor, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(*changes.borrow(), vec![Source::Monitor]);
    cx.update(|window, _| window.refresh());
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Monitor"),
        "Tab goes to the active segment"
    );
    keys(cx, "right");
    assert_eq!(
        *changes.borrow(),
        vec![Source::Monitor, Source::Window],
        "Right wraps"
    );
    disabled.set(true);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let window_segment = center(cx, "source-segment-0");
    cx.simulate_click(window_segment, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(changes.borrow().len(), 2, "disabled segments take no click");
}

#[gpui::test]
fn select_click_keys_disabled(cx: &mut TestAppContext) {
    let changes = calls::<u32>();
    let seen = Rc::clone(&changes);
    let cx = open(cx, move |_, _| {
        let seen = Rc::clone(&seen);
        let off = Rc::clone(&seen);
        let options: Vec<(u32, SharedString)> = vec![(60, "60".into()), (30, "30".into())];
        div()
            .child(
                Select::new("fps", "Max FPS", options.clone(), 60)
                    .on_change(move |fps, _, _| seen.borrow_mut().push(*fps)),
            )
            .child(
                Select::new("mic", "Mic device", options, 60)
                    .disabled(true)
                    .on_change(move |fps, _, _| off.borrow_mut().push(*fps + 1000)),
            )
            .into_any_element()
    });
    click(cx, "fps");
    assert!(tree(cx).contains("\"Menu\""), "a click opens the menu");
    click(cx, "fps-menu-item-1");
    assert_eq!(*changes.borrow(), vec![30], "a click on an item chooses it");
    assert!(
        !tree(cx).contains("\"Menu\""),
        "the menu closes after a choice"
    );
    // The keys: Down opens, Down moves, Enter chooses.
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Max FPS"));
    keys(cx, "down down enter");
    assert_eq!(*changes.borrow(), vec![30, 30]);
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Max FPS"),
        "the focus goes back to the select"
    );
    keys(cx, "down escape");
    assert!(!tree(cx).contains("\"Menu\""), "Esc closes the menu");
    click(cx, "mic");
    assert!(
        !tree(cx).contains("\"Menu\""),
        "a disabled select opens no menu"
    );
}

#[gpui::test]
fn menu_click_keys_disabled_item(cx: &mut TestAppContext) {
    let runs = calls::<&'static str>();
    let seen = Rc::clone(&runs);
    let cx = open(cx, move |_, _| {
        let rename = Rc::clone(&seen);
        let delete = Rc::clone(&seen);
        let folder = Rc::clone(&seen);
        MenuButton::new(
            "more",
            "More",
            vec![
                Some(MenuItem::new("Rename", move |_, _| {
                    rename.borrow_mut().push("rename")
                })),
                None,
                Some(
                    MenuItem::new("Folder", move |_, _| folder.borrow_mut().push("folder"))
                        .disabled(true),
                ),
                Some(MenuItem::new("Delete", move |_, _| {
                    delete.borrow_mut().push("delete")
                })),
            ],
        )
        .into_any_element()
    });
    click(cx, "more-button");
    assert!(tree(cx).contains("\"Menu\""));
    click(cx, "more-menu-item-2");
    assert!(runs.borrow().is_empty(), "a disabled item does nothing");
    click(cx, "more-menu-item-0");
    assert_eq!(*runs.borrow(), vec!["rename"]);
    // A second click on the button closes an open menu.
    click(cx, "more-button");
    click(cx, "more-button");
    assert!(
        !tree(cx).contains("\"Menu\""),
        "the button closes its open menu"
    );
    keys(cx, "tab enter");
    assert!(tree(cx).contains("\"Menu\""), "Enter opens the menu");
    // Down skips the separator and the disabled item.
    keys(cx, "down enter");
    assert_eq!(*runs.borrow(), vec!["rename", "delete"]);
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("More"),
        "the focus goes back to the button"
    );
}

#[gpui::test]
fn slider_pointer_keys_disabled(cx: &mut TestAppContext) {
    let value = Rc::new(Cell::new(40u8));
    let current = Rc::clone(&value);
    let cx = open(cx, move |_, _| {
        let current_set = Rc::clone(&current);
        let off = Rc::clone(&current);
        div()
            .flex()
            .flex_col()
            .child(
                Slider::new("volume", "Volume", current.get()).on_change(move |v, window, _| {
                    current_set.set(*v);
                    window.refresh();
                }),
            )
            .child(
                Slider::new("gain", "Gain", 10)
                    .disabled(true)
                    .on_change(move |_, _, _| off.set(0)),
            )
            .into_any_element()
    });
    let bounds = cx.debug_bounds("volume").expect("the slider");
    let at = point(
        bounds.origin.x + bounds.size.width * 0.75,
        bounds.center().y,
    );
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(value.get(), 75, "a press sets the value of its place");
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Volume"));
    keys(cx, "right");
    assert_eq!(value.get(), 76);
    keys(cx, "pagedown");
    assert_eq!(value.get(), 66);
    keys(cx, "end");
    assert_eq!(value.get(), 100);
    click(cx, "gain");
    assert_eq!(value.get(), 100, "a disabled slider takes no press");
}

#[gpui::test]
fn text_input_types_selects_copies_and_pastes(cx: &mut TestAppContext) {
    let events = calls::<TextInputEvent>();
    let seen = Rc::clone(&events);
    let input = cx.new(|cx| TextInput::new("Search", cx));
    cx.update(|cx| {
        cx.subscribe(&input, move |_, event: &TextInputEvent, _| {
            seen.borrow_mut().push(event.clone());
        })
        .detach();
    });
    let field = input.clone();
    let cx = open(cx, move |_, _| {
        div().w(px(240.0)).child(field.clone()).into_any_element()
    });
    keys(cx, "tab");
    let shown = tree(cx);
    assert_eq!(focused_name(cx).as_deref(), Some("Search"), "{shown}");
    cx.simulate_input("Ace");
    assert_eq!(
        input.read_with(cx, |input, _| input.text().to_string()),
        "Ace"
    );
    keys(cx, "shift-left ctrl-c");
    assert_eq!(
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .as_deref(),
        Some("e")
    );
    keys(cx, "ctrl-a backspace");
    assert_eq!(input.read_with(cx, |input, _| input.text().to_string()), "");
    cx.write_to_clipboard(ClipboardItem::new_string("Ascent".into()));
    keys(cx, "ctrl-v enter");
    assert_eq!(
        input.read_with(cx, |input, _| input.text().to_string()),
        "Ascent"
    );
    assert_eq!(
        events.borrow().last(),
        Some(&TextInputEvent::Submitted("Ascent".into())),
        "Enter submits"
    );
    // Disabled: no focus and no text.
    cx.update(|window, cx| input.update(cx, |input, cx| input.set_disabled(true, window, cx)));
    cx.simulate_input("x");
    assert_eq!(
        input.read_with(cx, |input, _| input.text().to_string()),
        "Ascent"
    );
}

#[gpui::test]
fn list_tabs_click_and_arrows(cx: &mut TestAppContext) {
    let value = Rc::new(Cell::new("clips"));
    let current = Rc::clone(&value);
    let cx = open(cx, move |_, _| {
        let set = Rc::clone(&current);
        ListTabs::new(
            "lists",
            vec![
                ("clips", "Clips".into(), "12".into()),
                ("highlights", "Highlights".into(), "3".into()),
            ],
            current.get(),
        )
        .on_select(move |list, _, _| set.set(list))
        .into_any_element()
    });
    click(cx, "lists-tab-1");
    assert_eq!(value.get(), "highlights");
    cx.update(|window, _| window.refresh());
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Highlights"),
        "one Tab stop: the selected tab"
    );
    keys(cx, "right");
    assert_eq!(value.get(), "clips");
}

#[gpui::test]
fn scroll_area_scrolls_with_the_wheel(cx: &mut TestAppContext) {
    let cx = open(cx, |_, _| {
        div()
            .h(px(200.0))
            .flex()
            .child(ScrollArea::new("area").children((0..50).map(|row| {
                div()
                    .id(row)
                    .debug_selector(move || format!("row-{row}"))
                    .h(px(28.0))
                    .child("Row")
            })))
            .into_any_element()
    });
    let before = cx.debug_bounds("row-0").expect("row 0").origin.y;
    let at = center(cx, "row-1");
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-120.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let after = cx.debug_bounds("row-0").expect("row 0").origin.y;
    assert!(
        after < before,
        "the wheel scrolls the content: {before:?} -> {after:?}"
    );
}

/// A quiet model of the mock backend, for a picture cache.
fn quiet(cx: &mut TestAppContext) -> gpui::Entity<fn8_app::model::AppModel> {
    common::model(cx, std::sync::Arc::new(fn8_ui::MockBackend::new()))
}

#[gpui::test]
fn grid_has_sections_and_draws_only_the_rows_in_view(cx: &mut TestAppContext) {
    let model = quiet(cx);
    let cache = cx.update(|cx| ThumbCache::new(24, &model, cx));
    let drawn = Rc::new(Cell::new(0usize));
    let count = Rc::clone(&drawn);
    let cx = open(cx, move |_, _| {
        let count = Rc::clone(&count);
        div()
            .w(px(1000.0))
            .h(px(600.0))
            .flex()
            .child(
                VirtualGrid::new(
                    "grid",
                    vec![GridSection::with_header(3), GridSection::with_header(597)],
                    cache.clone(),
                    move |index, _, _| {
                        count.set(count.get().max(index + 1));
                        div().size_full().into_any_element()
                    },
                )
                .card_extra(40.0)
                .header(28.0, |section, _, _| {
                    text(
                        SharedString::from(format!("day-{section}")),
                        format!("DAY {section}"),
                    )
                    .into_any_element()
                }),
            )
            .into_any_element()
    });
    cx.run_until_parked();
    let shown = tree(cx);
    assert!(
        shown.contains("DAY 0") && shown.contains("DAY 1"),
        "the headers: {shown}"
    );
    let first = drawn.get();
    assert!(first > 3, "the grid draws the cards of the second section");
    assert!(
        first < 40,
        "600 cards draw only the rows in view: up to card {first}"
    );
}

#[gpui::test]
fn a_control_in_a_card_keeps_its_own_state(cx: &mut TestAppContext) {
    let model = quiet(cx);
    let cache = cx.update(|cx| ThumbCache::new(24, &model, cx));
    let cx = open(cx, move |_, _| {
        div()
            .w(px(1000.0))
            .h(px(600.0))
            .flex()
            .child(
                VirtualGrid::new(
                    "grid",
                    vec![GridSection::plain(8)],
                    cache.clone(),
                    |index, _, _| {
                        div()
                            .id("card")
                            .debug_selector(move || format!("card-{index}"))
                            .size_full()
                            .child(MenuButton::new(
                                "more",
                                "More",
                                vec![Some(MenuItem::new("Rename", |_, _| {}))],
                            ))
                            .into_any_element()
                    },
                )
                .card_extra(40.0),
            )
            .into_any_element()
    });
    let card = cx.debug_bounds("card-3").expect("card 3");
    cx.simulate_click(
        point(card.origin.x + px(10.0), card.origin.y + px(10.0)),
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(
        common::count_nodes(cx, "Menu", None),
        1,
        "1 menu opens: the one of card 3"
    );
}

/// Write `count` small gray PNG files into a new folder of the temp folder.
fn pictures(count: usize) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("fn8-app-thumbs-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the temp folder");
    for index in 0..count {
        let gray = (index % 200) as u8 + 20;
        image::RgbaImage::from_pixel(4, 4, image::Rgba([gray, gray, gray, 255]))
            .save(folder.join(format!("{index}.png")))
            .expect("a picture");
    }
    folder
}

#[gpui::test]
fn a_grid_with_more_cards_in_view_than_the_cache_ends_idle(cx: &mut TestAppContext) {
    let folder = pictures(170);
    let model = quiet(cx);
    let cache = cx.update(|cx| ThumbCache::new(96, &model, cx));
    let draws = Rc::new(Cell::new(0usize));
    let counted = Rc::clone(&draws);
    let grid_cache = cache.clone();
    let files = folder.clone();
    let cx = open(cx, move |_, _| {
        let counted = Rc::clone(&counted);
        let files = files.clone();
        // 14 columns of cards of 240 x 135 px and 10 rows in view: 140 cards.
        div()
            .w(px(14.0 * 252.0 - 12.0 + 10.0))
            .h(px(10.0 * 147.0))
            .flex()
            .child(VirtualGrid::new(
                "grid",
                vec![GridSection::plain(600)],
                grid_cache.clone(),
                move |index, _, _| {
                    counted.set(counted.get() + 1);
                    Thumb::new(Some(files.join(format!("{}.png", index % 170)))).into_any_element()
                },
            ))
            .into_any_element()
    });
    cx.simulate_resize(gpui::size(px(4000.0), px(2000.0)));
    // Bounded: a cache that drops a picture of the current frame loads and draws forever.
    let settle = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..20_000 {
            if !cx.executor().tick() {
                break;
            }
        }
    };
    settle(cx);
    let visible = cx.update(|_, cx| cache.read(cx).capacity());
    assert!(
        visible >= 280,
        "the cache follows the 140 cards in view: {visible}"
    );
    let before = draws.get();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(10));
    settle(cx);
    let after = draws.get();
    std::fs::remove_dir_all(&folder).ok();
    assert_eq!(
        after,
        before,
        "the idle grid drew {} more cards in 10 s",
        after - before
    );
    let kept = cx.update(|_, cx| cache.read(cx).len());
    assert!(kept >= 140, "each picture in view stays: {kept}");
}

#[gpui::test]
fn a_slider_drag_follows_the_pointer_outside_the_slider(cx: &mut TestAppContext) {
    let value = Rc::new(Cell::new(40u8));
    let current = Rc::clone(&value);
    let cx = open(cx, move |_, _| {
        let current_set = Rc::clone(&current);
        div()
            .p(px(100.0))
            .flex()
            .flex_col()
            .gap(px(40.0))
            .child(
                Slider::new("volume", "Volume", current.get()).on_change(move |v, window, _| {
                    current_set.set(*v);
                    window.refresh();
                }),
            )
            .child(
                div()
                    .id("other")
                    .debug_selector(|| "other".into())
                    .h(px(28.0))
                    .w(px(200.0)),
            )
            .into_any_element()
    });
    let bounds = cx.debug_bounds("volume").expect("the slider");
    let at = |share: f32, dy: f32| {
        point(
            bounds.origin.x + bounds.size.width * share,
            bounds.center().y + px(dy),
        )
    };
    cx.simulate_mouse_down(at(0.5, 0.0), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(value.get(), 50);
    // 50 px above the slider: the drag still follows.
    cx.simulate_mouse_move(at(0.75, -50.0), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(value.get(), 75, "the drag follows 50 px outside the box");
    cx.simulate_mouse_up(at(0.75, -50.0), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    // A drag that started on another element changes nothing.
    let other = cx.debug_bounds("other").expect("other").center();
    cx.simulate_mouse_down(other, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at(0.2, 0.0), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at(0.2, 0.0), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(value.get(), 75, "a drag from outside changed the slider");
}

/// A text input of 240 px in a test window.
fn input_of_240_px(
    cx: &mut TestAppContext,
) -> (gpui::Entity<TextInput>, &mut gpui::VisualTestContext) {
    let input = cx.new(|cx| TextInput::new("Title", cx));
    let field = input.clone();
    let cx = open(cx, move |_, _| {
        div()
            .id("field")
            .debug_selector(|| "field".into())
            .w(px(240.0))
            .child(field.clone())
            .into_any_element()
    });
    keys(cx, "tab");
    (input, cx)
}

fn text_of(input: &gpui::Entity<TextInput>, cx: &mut gpui::VisualTestContext) -> String {
    input.read_with(cx, |input, _| input.text().to_string())
}

#[gpui::test]
fn a_long_text_keeps_the_caret_in_the_box(cx: &mut TestAppContext) {
    let (input, cx) = input_of_240_px(cx);
    cx.simulate_input(&"a".repeat(40));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(text_of(&input, cx).len(), 40);
    let field = cx.debug_bounds("field").expect("the input");
    let scale = cx.update(|window, _| window.scale_factor());
    let quads = cx.update(|window, _| window.painted_quads());
    let caret = quads
        .iter()
        .find(|quad| (quad.bounds.size.width.0 - scale).abs() < 0.01)
        .expect("the caret");
    let x = caret.bounds.origin.x.0 / scale;
    assert!(
        x >= f32::from(field.left()) && x <= f32::from(field.right()),
        "the caret at {x} is outside the box {field:?}"
    );
}

#[gpui::test]
fn the_caret_moves_by_what_the_user_sees(cx: &mut TestAppContext) {
    let (input, cx) = input_of_240_px(cx);
    cx.simulate_input("a\u{1F1F3}\u{1F1F1}");
    keys(cx, "backspace");
    assert_eq!(text_of(&input, cx), "a", "Backspace removes the whole flag");
    keys(cx, "backspace");
    cx.simulate_input("Ace on Ascent");
    keys(cx, "ctrl-backspace");
    assert_eq!(
        text_of(&input, cx),
        "Ace on ",
        "Ctrl+Backspace removes a word"
    );
    keys(cx, "ctrl-z");
    assert_eq!(text_of(&input, cx), "Ace on Ascent", "Ctrl+Z undoes it");
    keys(cx, "ctrl-left ctrl-left shift-end");
    assert_eq!(
        input.read_with(cx, |input, _| input.selection()),
        4..13,
        "Ctrl+Left moves by word"
    );
    let field = cx.debug_bounds("field").expect("the input");
    cx.simulate_event(MouseDownEvent {
        position: point(field.left() + px(14.0), field.center().y),
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(field.center(), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        input.read_with(cx, |input, _| input.selection()),
        0..3,
        "a double click selects the word"
    );
}

#[gpui::test]
fn empty_lists_do_not_panic(cx: &mut TestAppContext) {
    let cx = open(cx, |_, _| {
        div()
            .child(Segmented::<u8>::new("none", "None", Vec::new(), None))
            .child(ListTabs::<u8>::new("no-tabs", Vec::new(), 0))
            .child(MenuButton::new(
                "off",
                "Off",
                vec![Some(MenuItem::new("Gone", |_, _| {}).disabled(true))],
            ))
            .into_any_element()
    });
    click(cx, "off-button");
    keys(cx, "down up home end a enter");
    assert_eq!(common::count_nodes(cx, "Menu", None), 1, "the menu stays");
}

#[gpui::test]
fn a_scroll_area_scrolls_with_the_page_keys_and_shows_the_focus(cx: &mut TestAppContext) {
    let cx = open(cx, |_, _| {
        div()
            .h(px(200.0))
            .flex()
            .child(ScrollArea::new("area").children((0..30).map(|row| {
                div().h(px(40.0)).child(Button::new(
                    SharedString::from(format!("row-{row}")),
                    "Copy",
                ))
            })))
            .into_any_element()
    });
    let top = cx.debug_bounds("row-0").expect("row 0").origin.y;
    // Tab to the 10th button: it is below the fold, and the area scrolls to it.
    for _ in 0..10 {
        keys(cx, "tab");
    }
    cx.run_until_parked();
    let focused = cx.debug_bounds("row-9").expect("row 9");
    assert!(
        focused.bottom() <= top + px(200.0) + px(1.0),
        "the focused button shows: {focused:?}"
    );
    let before = cx.debug_bounds("row-0").expect("row 0").origin.y;
    keys(cx, "pagedown");
    let after = cx.debug_bounds("row-0").expect("row 0").origin.y;
    assert!(after < before, "Page Down scrolls: {before:?} -> {after:?}");
    keys(cx, "home");
    let home = cx.debug_bounds("row-0").expect("row 0").origin.y;
    assert_eq!(home, top, "Home goes to the top");
}

#[gpui::test]
fn keyboard_focus_pauses_the_snackbar(cx: &mut TestAppContext) {
    let (_, model, _, cx) =
        common::app(cx, fn8_app::shell::Route::settings(Some("capture")), false);
    // The focus listeners of GPUI follow the focus of an active window only.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            let mut snack = fn8_app::model::Snack::new(None, "Deleted");
            snack.undo = true;
            snack.action = Some(fn8_app::model::SnackAction {
                label: "Undo".into(),
                hint: None,
                primary: true,
                title: None,
                run: Rc::new(|_, _| {}),
            });
            model.show_snack(snack, cx);
        });
    });
    cx.run_until_parked();
    let mut found = false;
    for _ in 0..60 {
        keys(cx, "tab");
        if focused_name(cx).as_deref() == Some("Undo") {
            found = true;
            break;
        }
    }
    assert!(found, "Tab reaches Undo");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(20));
    cx.run_until_parked();
    assert!(
        model.read_with(cx, |model, cx| model.snack(cx).is_some()),
        "the snackbar stays while the focus is on it"
    );
    keys(cx, "tab");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(20));
    cx.run_until_parked();
    assert!(
        model.read_with(cx, |model, cx| model.snack(cx).is_none()),
        "the snackbar closes after the focus left"
    );
}

#[gpui::test]
fn a_motion_runs_and_then_asks_for_no_frame(cx: &mut TestAppContext) {
    let on = Rc::new(Cell::new(false));
    let state = Rc::clone(&on);
    let cx = open(cx, move |_, _| {
        let set = Rc::clone(&state);
        Switch::new("sound", "Sound", state.get())
            .on_change(move |value, window, _| {
                set.set(*value);
                window.refresh();
            })
            .into_any_element()
    });
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.run_until_parked();
    click(cx, "sound");
    assert!(on.get());
    let asked = cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(asked > 0, "the slide of the pill asks for frames");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(400));
    for _ in 0..5 {
        cx.update(|window, cx| {
            window.refresh();
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
    }
    let after = cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(after, 0, "a motion that ended asks for no frame");
}
