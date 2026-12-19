//! The controls of the kit on the test platform of GPUI (no GPU): for each control the click,
//! the keys and the disabled state.

mod common;

use std::cell::Cell;
use std::rc::Rc;

use common::{calls, center, click, focused_name, keys, open, tree};
use fn8_app::icons::IconName;
use fn8_app::kit::{
    Button, Help, IconButton, ListTabs, MenuButton, MenuItem, ScrollArea, Segment, Segmented,
    Select, Slider, Switch, TextInput, TextInputEvent, ThumbCache, VirtualGrid,
};
use gpui::{
    AppContext as _, ClipboardItem, InteractiveElement as _, IntoElement, Modifiers,
    ParentElement as _, ScrollDelta, ScrollEvent, SharedString, Styled as _, TestAppContext, div,
    point, px,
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
    cx.update(|_, cx| input.update(cx, |input, cx| input.set_disabled(true, cx)));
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

#[gpui::test]
fn grid_draws_only_the_rows_in_view_and_bounds_the_cache(cx: &mut TestAppContext) {
    // The highest index of a card that the grid drew.
    let drawn = Rc::new(Cell::new(0usize));
    let count = Rc::clone(&drawn);
    let cache = cx.update(|cx| ThumbCache::new(24, cx));
    let grid_cache = cache.clone();
    let cx = open(cx, move |_, _| {
        let count = Rc::clone(&count);
        div()
            .w(px(1000.0))
            .h(px(600.0))
            .flex()
            .child(VirtualGrid::new(
                "grid",
                600,
                grid_cache.clone(),
                move |index, _, _| {
                    count.set(count.get().max(index + 1));
                    gpui::img(std::path::PathBuf::from(format!("missing-{index}.jpg")))
                        .w_full()
                        .h(px(120.0))
                        .into_any_element()
                },
            ))
            .into_any_element()
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let first = drawn.get();
    assert!(first > 0, "the grid draws the first rows");
    assert!(
        first < 60,
        "600 cards draw only the rows in view: up to card {first}"
    );
    // Scroll through the grid: the cache keeps at most its 24 pictures.
    for _ in 0..20 {
        let at = center(cx, "grid");
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.0), px(-600.0))),
            ..Default::default()
        });
        cx.run_until_parked();
    }
    let kept = cx.update(|_, cx| cache.read(cx).len());
    assert!(kept <= 24, "the cache is bounded: {kept}");
}
