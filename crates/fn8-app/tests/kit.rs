//! The controls of the kit on the test platform of GPUI (no GPU): for each control the click,
//! the keys and the disabled state.

mod common;

use std::cell::Cell;
use std::rc::Rc;

use common::{calls, center, click, focused_name, keys, open, tree};
use fn8_app::icons::IconName;
use fn8_app::kit::{
    Button, GridSection, Help, IconButton, KeysList, ListTabs, MenuButton, MenuItem, ScrollArea,
    Segment, Segmented, Select, Slider, Switch, TextInput, TextInputEvent, Thumb, ThumbCache,
    VirtualGrid, text,
};
use gpui::{
    AppContext as _, ClipboardItem, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    MouseDownEvent, ParentElement as _, ScrollDelta, ScrollEvent, SharedString, Styled as _,
    TestAppContext, div, point, prelude::FluentBuilder as _, px,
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
fn a_button_with_no_tab_stop_keeps_its_click_and_tab_skips_it(cx: &mut TestAppContext) {
    let count = Rc::new(Cell::new(0));
    let clicks = Rc::clone(&count);
    let cx = open(cx, move |_, _| {
        let word = Rc::clone(&clicks);
        let cross = Rc::clone(&clicks);
        div()
            .child(
                Button::new("copy", "Copy")
                    .tab_stop(false)
                    .on_click(move |_, _, _| word.set(word.get() + 1)),
            )
            .child(
                IconButton::new("remove", IconName::Cross, "Remove")
                    .tab_stop(false)
                    .on_click(move |_, _, _| cross.set(cross.get() + 10)),
            )
            .child(Button::new("next", "Next"))
            .into_any_element()
    });
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Next"),
        "Tab skips the 2 buttons with no Tab stop"
    );
    click(cx, "copy");
    click(cx, "remove");
    assert_eq!(count.get(), 11, "both keep their click");
}

#[gpui::test]
fn a_locked_switch_keeps_the_focus_and_takes_no_click(cx: &mut TestAppContext) {
    let count = Rc::new(Cell::new(0));
    let changes = Rc::clone(&count);
    let cx = open(cx, move |_, _| {
        let locked = Rc::clone(&changes);
        let skipped = Rc::clone(&changes);
        div()
            .child(
                Switch::new("scan", "Record Valorant", false)
                    .locked(true)
                    .on_change(move |_, _, _| locked.set(locked.get() + 1)),
            )
            .child(
                Switch::new("row", "Record Overwatch", false)
                    .tab_stop(false)
                    .on_change(move |_, _, _| skipped.set(skipped.get() + 10)),
            )
            .child(Button::new("next", "Next"))
            .into_any_element()
    });
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Record Valorant"),
        "a locked switch is a Tab stop"
    );
    keys(cx, "space enter");
    click(cx, "scan");
    assert_eq!(count.get(), 0, "a locked switch changes nothing");
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Next"),
        "Tab skips the switch with no Tab stop"
    );
    click(cx, "row");
    assert_eq!(
        count.get(),
        10,
        "the switch with no Tab stop keeps its click"
    );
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
    assert_eq!(
        input.read_with(cx, |input, _| input.selection()),
        13..13,
        "the caret is where it was before the delete, with no selection"
    );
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
    snackbar_pauses(cx, false);
}

#[gpui::test]
fn keyboard_focus_pauses_the_snackbar_with_motion_on(cx: &mut TestAppContext) {
    snackbar_pauses(cx, true);
}

/// The snackbar stays while the keyboard focus is on its button, with or without the motion.
fn snackbar_pauses(cx: &mut TestAppContext, motion: bool) {
    let (_, model, _, cx) =
        common::app(cx, fn8_app::shell::Route::settings(Some("capture")), false);
    cx.update(|_, cx| cx.set_reduce_motion(!motion));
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

// ---------- WP-GP0G: the second fix round ----------

#[gpui::test]
fn typed_characters_are_1_undo_step_and_ctrl_y_does_it_again(cx: &mut TestAppContext) {
    let (input, cx) = input_of_240_px(cx);
    keys(cx, "g g space w p");
    assert_eq!(text_of(&input, cx), "gg wp");
    keys(cx, "ctrl-z");
    assert_eq!(text_of(&input, cx), "", "1 step for the typed run");
    keys(cx, "ctrl-y");
    assert_eq!(text_of(&input, cx), "gg wp", "Ctrl+Y does it again");
    assert_eq!(input.read_with(cx, |input, _| input.selection()), 5..5);
    keys(cx, "ctrl-z ctrl-shift-z");
    assert_eq!(text_of(&input, cx), "gg wp", "Ctrl+Shift+Z does it again");
    // A move of the caret ends the run.
    keys(cx, "left x");
    assert_eq!(text_of(&input, cx), "gg wxp");
    keys(cx, "ctrl-z");
    assert_eq!(text_of(&input, cx), "gg wp", "the new run is its own step");
}

/// Turn the motion on, as Windows has it for the owner.
fn motion_on(cx: &mut gpui::VisualTestContext) {
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.run_until_parked();
}

/// The frames that the window asks for after a few drawn frames (0: idle).
fn frames_asked(cx: &mut gpui::VisualTestContext) -> usize {
    for _ in 0..5 {
        cx.update(|window, cx| {
            window.refresh();
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
    }
    cx.update(|window, cx| window.simulate_next_frame(cx))
}

/// Let `ms` of the motion run and draw.
fn run_motion(cx: &mut gpui::VisualTestContext, ms: u64) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(ms));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// A select of 60 and 30 with its changes.
fn fps_select(cx: &mut TestAppContext) -> (common::Calls<u32>, &mut gpui::VisualTestContext) {
    let changes = calls::<u32>();
    let seen = Rc::clone(&changes);
    let cx = open(cx, move |_, _| {
        let seen = Rc::clone(&seen);
        let options: Vec<(u32, SharedString)> = vec![(60, "60".into()), (30, "30".into())];
        div()
            .p(px(40.0))
            .child(
                Select::new("fps", "Max FPS", options, 60)
                    .on_change(move |fps, _, _| seen.borrow_mut().push(*fps)),
            )
            .into_any_element()
    });
    (changes, cx)
}

#[gpui::test]
fn the_select_and_the_menu_work_with_motion_on(cx: &mut TestAppContext) {
    let (changes, cx) = fps_select(cx);
    motion_on(cx);
    click(cx, "fps");
    run_motion(cx, 300);
    assert_eq!(
        frames_asked(cx),
        0,
        "an open menu after its shutter asks for no frame"
    );
    click(cx, "fps-menu-item-1");
    assert_eq!(*changes.borrow(), vec![30], "a click after the shutter");
    run_motion(cx, 300);
    assert_eq!(common::count_nodes(cx, "Menu", None), 0, "the menu closed");
    keys(cx, "down");
    run_motion(cx, 300);
    keys(cx, "down enter");
    assert_eq!(*changes.borrow(), vec![30, 30], "the keys with motion on");
    // A motion that ended asks for no frame.
    run_motion(cx, 400);
    let asked = frames_asked(cx);
    assert_eq!(asked, 0, "an ended shutter asks for no frame");
}

#[gpui::test]
fn a_press_during_the_shutter_and_a_release_after_it_is_a_click(cx: &mut TestAppContext) {
    let (changes, cx) = fps_select(cx);
    motion_on(cx);
    click(cx, "fps");
    // The shutter runs 130 ms: press in its middle, release after its end.
    run_motion(cx, 80);
    let item = cx.debug_bounds("fps-menu-item-0").expect("the first item");
    let at = point(item.left() + px(10.0), item.top() + px(4.0));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    run_motion(cx, 300);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        *changes.borrow(),
        vec![60],
        "the press and the release are 1 click"
    );
}

#[gpui::test]
fn the_keys_list_blocks_the_pointer(cx: &mut TestAppContext) {
    let count = Rc::new(Cell::new(0));
    let clicks = Rc::clone(&count);
    let cx = open(cx, move |_, _| {
        let clicks = Rc::clone(&clicks);
        div()
            .relative()
            .w(px(400.0))
            .h(px(200.0))
            .child(div().size_full().child(
                Button::new("under", "Copy").on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
            ))
            .child(
                div()
                    .id("keys")
                    .debug_selector(|| "keys".into())
                    .absolute()
                    .top_0()
                    .left_0()
                    .child(KeysList::new(
                        "keys-list",
                        vec![("Tab".into(), "Next".into()), ("Q".into(), "Queue".into())],
                    )),
            )
            .into_any_element()
    });
    let button = cx.debug_bounds("under").expect("the button");
    let list = cx.debug_bounds("keys").expect("the keys list");
    assert!(
        list.intersects(&button),
        "the Keys list covers the button: {list:?} {button:?}"
    );
    let at = point(
        button.left().max(list.left()) + px(4.0),
        button.top().max(list.top()) + px(4.0),
    );
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        count.get(),
        0,
        "a click on the Keys list reaches no control below it"
    );
}

#[gpui::test]
fn a_list_menu_is_as_wide_as_its_items(cx: &mut TestAppContext) {
    let cx = open(cx, |_, _| {
        let games: Vec<(usize, SharedString)> = fn8_app::gallery::GAMES
            .iter()
            .enumerate()
            .map(|(index, name)| (index, SharedString::from(*name)))
            .collect();
        div()
            .p(px(40.0))
            .child(Select::new("game", "Game", games, 0).list())
            .into_any_element()
    });
    click(cx, "game");
    let long = cx.debug_bounds("game-menu-item-23").expect("the long item");
    assert!(
        long.size.width > px(200.0),
        "the list is wider than 168 px for its long item: {long:?}"
    );
    assert!(long.size.width <= px(640.0), "at most the widest column");
}

#[gpui::test]
fn the_wheel_over_a_grid_moves_only_the_grid(cx: &mut TestAppContext) {
    let model = quiet(cx);
    let cache = cx.update(|cx| ThumbCache::new(24, &model, cx));
    let cx = open(cx, move |_, _| {
        div()
            .w(px(1000.0))
            .h(px(400.0))
            .flex()
            .child(
                ScrollArea::new("outer")
                    .child(
                        div()
                            .id("first")
                            .debug_selector(|| "first".into())
                            .h(px(10.0)),
                    )
                    .child(div().h(px(300.0)).flex().child(VirtualGrid::new(
                        "grid",
                        vec![GridSection::plain(60)],
                        cache.clone(),
                        |index, _, _| {
                            div()
                                .id(index)
                                .debug_selector(move || format!("card-{index}"))
                                .size_full()
                                .into_any_element()
                        },
                    )))
                    .child(div().h(px(1000.0))),
            )
            .into_any_element()
    });
    let outer = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("first").expect("first").top();
    let card = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("card-0").map(|b| b.top());
    let (outer_before, card_before) = (outer(cx), card(cx));
    let over_grid = center(cx, "card-0");
    cx.simulate_event(ScrollEvent {
        position: over_grid,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-60.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert_ne!(card(cx), card_before, "the grid moved");
    assert_eq!(outer(cx), outer_before, "the area around the grid stays");
    // Over the area outside the grid, the area moves.
    let below = point(over_grid.x, px(390.0));
    cx.simulate_event(ScrollEvent {
        position: below,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-60.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(outer(cx) < outer_before, "the area moved");
}

#[gpui::test]
fn the_wheel_over_an_inner_area_moves_only_it_until_its_end(cx: &mut TestAppContext) {
    let cx = open(cx, |_, _| {
        div()
            .w(px(400.0))
            .h(px(300.0))
            .flex()
            .child(
                ScrollArea::new("outer")
                    .child(
                        div()
                            .id("first")
                            .debug_selector(|| "first".into())
                            .h(px(10.0)),
                    )
                    .child(
                        div()
                            .h(px(150.0))
                            .flex()
                            .child(ScrollArea::new("inner").children((0..20).map(|row| {
                                div()
                                    .id(row)
                                    .debug_selector(move || format!("row-{row}"))
                                    .h(px(28.0))
                            }))),
                    )
                    .child(div().h(px(1000.0))),
            )
            .into_any_element()
    });
    let outer = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("first").expect("first").top();
    let row = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("row-0").expect("row").top();
    let (outer_before, row_before) = (outer(cx), row(cx));
    let at = center(cx, "row-1");
    let wheel = |cx: &mut gpui::VisualTestContext, dy: f32| {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
            ..Default::default()
        });
        cx.run_until_parked();
    };
    wheel(cx, -100.0);
    assert!(row(cx) < row_before, "the inner area moved");
    assert_eq!(outer(cx), outer_before, "the outer area stays");
    // The inner area at its end: the wheel down goes on to the outer area.
    wheel(cx, -1000.0);
    assert_eq!(
        outer(cx),
        outer_before,
        "the inner area took the wheel to its end"
    );
    wheel(cx, -100.0);
    assert!(
        outer(cx) < outer_before,
        "the inner area at its end hands the wheel to the outer one"
    );
    // The inner area at its top: the wheel up goes to the outer area, which goes back to its
    // top.
    wheel(cx, 1000.0);
    wheel(cx, 1000.0);
    assert_eq!(
        outer(cx),
        outer_before,
        "the outer area is at its top again"
    );
}

/// A view that draws a grid of 1 card with a picture, inside a cached child view.
struct Cached(gpui::AnyView);

impl gpui::Render for Cached {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl IntoElement {
        fn8_app::kit::root("root", window, cx).child(
            self.0
                .clone()
                .cached(gpui::StyleRefinement::default().size_full()),
        )
    }
}

/// The grid of 1 picture in the cached view.
struct OnePicture {
    cache: gpui::Entity<ThumbCache>,
    file: std::path::PathBuf,
    draws: Rc<Cell<usize>>,
}

impl gpui::Render for OnePicture {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let file = self.file.clone();
        let draws = Rc::clone(&self.draws);
        div()
            .w(px(600.0))
            .h(px(400.0))
            .flex()
            .child(VirtualGrid::new(
                "grid",
                vec![GridSection::plain(1)],
                self.cache.clone(),
                move |_, _, _| {
                    draws.set(draws.get() + 1);
                    Thumb::new(Some(file.clone())).into_any_element()
                },
            ))
    }
}

#[gpui::test]
fn a_picture_that_arrives_later_shows_in_a_cached_view(cx: &mut TestAppContext) {
    common::init(cx);
    let model = quiet(cx);
    let cache = cx.update(|cx| ThumbCache::new(24, &model, cx));
    let folder = std::env::temp_dir().join(format!("fn8-app-ready-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the temp folder");
    let file = folder.join("later.png");
    let draws = Rc::new(Cell::new(0));
    let picture = OnePicture {
        cache: cache.clone(),
        file: file.clone(),
        draws: Rc::clone(&draws),
    };
    let (_, cx) = cx.add_window_view(move |_, cx| Cached(cx.new(|_| picture).into()));
    for _ in 0..200 {
        if !cx.executor().tick() {
            break;
        }
    }
    cx.run_until_parked();
    let before = draws.get();
    assert!(before > 0, "the card drew");
    // A picture of a card that the cache does not hold draws nothing.
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            let other = folder.join("other.png");
            model.handle_event(
                fn8_ui::AppEvent::Ui(fn8_ui::UiEvent::ThumbReady {
                    path: other.clone(),
                    thumb: other,
                }),
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert_eq!(
        draws.get(),
        before,
        "a picture of no card in view drew a frame"
    );
    // The picture is made now, and the backend says so.
    image::RgbaImage::from_pixel(4, 4, image::Rgba([90, 90, 90, 255]))
        .save(&file)
        .expect("a picture");
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(
                fn8_ui::AppEvent::Ui(fn8_ui::UiEvent::ThumbReady {
                    path: file.clone(),
                    thumb: file.clone(),
                }),
                cx,
            )
        })
    });
    cx.run_until_parked();
    std::fs::remove_dir_all(&folder).ok();
    assert!(
        draws.get() > before,
        "the cached view drew the card again after ThumbReady"
    );
}

#[gpui::test]
fn the_picture_cache_keeps_its_byte_limit_out_of_view(cx: &mut TestAppContext) {
    // 40 pictures of 64 x 64 (16,384 bytes each); a limit of 10 pictures out of view.
    let folder = std::env::temp_dir().join(format!("fn8-app-bytes-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the temp folder");
    for index in 0..40 {
        image::RgbaImage::from_pixel(64, 64, image::Rgba([60, 60, 60, 255]))
            .save(folder.join(format!("{index}.png")))
            .expect("a picture");
    }
    let limit = 10 * 64 * 64 * 4;
    let model = quiet(cx);
    let cache = cx.update(|cx| ThumbCache::with_bytes(1, limit, &model, cx));
    let grid_cache = cache.clone();
    let files = folder.clone();
    let cx = open(cx, move |_, _| {
        let files = files.clone();
        div()
            .w(px(1000.0))
            .h(px(300.0))
            .flex()
            .child(VirtualGrid::new(
                "grid",
                vec![GridSection::plain(40)],
                grid_cache.clone(),
                move |index, _, _| {
                    Thumb::new(Some(files.join(format!("{index}.png")))).into_any_element()
                },
            ))
            .into_any_element()
    });
    let settle = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..5_000 {
            if !cx.executor().tick() {
                break;
            }
        }
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    };
    settle(cx);
    // Scroll the grid to its end, and back: each row loads its pictures.
    let at = point(px(500.0), px(150.0));
    for dy in [-400.0, -400.0, -400.0, -400.0, 2000.0] {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
            ..Default::default()
        });
        settle(cx);
    }
    std::fs::remove_dir_all(&folder).ok();
    let out_of_view = cx.update(|_, cx| cache.read(cx).bytes_out_of_view());
    assert!(
        out_of_view <= limit,
        "{out_of_view} bytes out of view, limit {limit}"
    );
    let kept = cx.update(|_, cx| cache.read(cx).len());
    assert!(kept < 40, "the cache dropped pictures: {kept}");
}

#[gpui::test]
fn an_open_menu_moves_with_its_opener_in_the_same_frame(cx: &mut TestAppContext) {
    let cx = open(cx, |_, _| {
        let options: Vec<(u32, SharedString)> = vec![(60, "60".into()), (30, "30".into())];
        div()
            .w(px(400.0))
            .h(px(300.0))
            .flex()
            .child(
                ScrollArea::new("page")
                    .child(div().h(px(100.0)))
                    .child(div().child(Select::new("fps", "Max FPS", options, 60)))
                    .child(div().h(px(1000.0))),
            )
            .into_any_element()
    });
    click(cx, "fps");
    let gap = |cx: &mut gpui::VisualTestContext| {
        let opener = cx.debug_bounds("fps").expect("the opener");
        let item = cx.debug_bounds("fps-menu-item-0").expect("an open menu");
        (opener.bottom(), item.top() - opener.bottom())
    };
    let (opener_before, gap_before) = gap(cx);
    // The wheel over the page beside the menu: the page moves 1 notch.
    cx.simulate_event(ScrollEvent {
        position: point(px(380.0), px(20.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-40.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let (opener_after, gap_after) = gap(cx);
    assert!(opener_after < opener_before, "the page moved");
    assert_eq!(gap_after, gap_before, "the menu stayed behind its opener");
}

// ---------- WP-GP0H: the additions that WP-GP0K asked for ----------

use fn8_app::kit::{InfoBar, Mark, MarkKind};

/// Type each character of `text` as 1 key.
fn type_chars(cx: &mut gpui::VisualTestContext, text: &str) {
    for c in text.chars() {
        cx.simulate_input(&c.to_string());
    }
}

/// The selection of `input`.
fn selection_of(
    input: &gpui::Entity<TextInput>,
    cx: &mut gpui::VisualTestContext,
) -> std::ops::Range<usize> {
    input.read_with(cx, |input, _| input.selection())
}

#[gpui::test]
fn a_filter_refuses_a_change_and_keeps_the_text_the_caret_and_the_undo(cx: &mut TestAppContext) {
    let (input, cx) = input_of_240_px(cx);
    // The number field: digits and 1 decimal point.
    input.update(cx, |input, _| {
        input.set_filter(|text| {
            text.chars().all(|c| c.is_ascii_digit() || c == '.') && text.matches('.').count() <= 1
        })
    });
    type_chars(cx, "12a.5.3");
    assert_eq!(
        text_of(&input, cx),
        "12.53",
        "a letter and a second point are refused"
    );
    // A refused change over a selection keeps the selection.
    input.update(cx, |input, cx| input.select_all(cx));
    cx.simulate_input("x");
    assert_eq!(text_of(&input, cx), "12.53");
    assert_eq!(selection_of(&input, cx), 0..5, "the selection stays");
    // A refused paste adds no undo step: Ctrl+Z takes back the typed run.
    cx.write_to_clipboard(ClipboardItem::new_string("1.2.3".into()));
    keys(cx, "end ctrl-v");
    assert_eq!(text_of(&input, cx), "12.53", "the paste is refused");
    keys(cx, "ctrl-z");
    assert_eq!(
        text_of(&input, cx),
        "",
        "the refused paste made no undo step"
    );
}

#[gpui::test]
fn a_max_of_characters_refuses_typed_text_and_cuts_a_paste(cx: &mut TestAppContext) {
    let (input, cx) = input_of_240_px(cx);
    input.update(cx, |input, _| input.set_max_chars(5));
    // A flag is 1 character for the user.
    type_chars(cx, "ab\u{1F1F3}\u{1F1F1}cdef");
    assert_eq!(
        text_of(&input, cx),
        "ab\u{1F1F3}\u{1F1F1}cd",
        "5 characters"
    );
    keys(cx, "backspace backspace");
    cx.write_to_clipboard(ClipboardItem::new_string("1234".into()));
    keys(cx, "ctrl-v");
    assert_eq!(
        text_of(&input, cx),
        "ab\u{1F1F3}\u{1F1F1}12",
        "the paste is cut to what fits"
    );
}

#[gpui::test]
fn select_all_from_the_code_selects_the_whole_text(cx: &mut TestAppContext) {
    let (input, cx) = input_of_240_px(cx);
    cx.simulate_input("Sam");
    input.update(cx, |input, cx| input.select_all(cx));
    assert_eq!(selection_of(&input, cx), 0..3);
    cx.simulate_input("Alex");
    assert_eq!(text_of(&input, cx), "Alex", "typing replaces the selection");
}

/// The x of the caret of the window in logical px.
fn caret_x(cx: &mut gpui::VisualTestContext) -> f32 {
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
fn a_click_on_a_digit_of_a_right_aligned_field_puts_the_caret_there(cx: &mut TestAppContext) {
    let (input, cx) = input_of_240_px(cx);
    input.update(cx, |input, _| input.set_align_end(true));
    cx.simulate_input("12345");
    let field = cx.debug_bounds("field").expect("the input");
    let end = caret_x(cx);
    // The padding of the input box is inside the field: the end is within 1 padding of its
    // right edge.
    assert!(
        end > f32::from(field.right()) - 16.0 && end <= f32::from(field.right()),
        "the end of the text at the right edge: {end} in {field:?}"
    );
    keys(cx, "home");
    let start = caret_x(cx);
    assert!(
        start > f32::from(field.center().x),
        "the text sits at the right"
    );
    // A click in the middle of the 3rd digit puts the caret before or after it.
    let digit = (end - start) / 5.0;
    let at = point(px(start + digit * 2.4), field.center().y);
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        selection_of(&input, cx),
        2..2,
        "the caret at the clicked digit"
    );
    // A click left of the text puts the caret at its start.
    cx.simulate_click(
        point(field.left() + px(4.0), field.center().y),
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(selection_of(&input, cx), 0..0);
}

#[gpui::test]
fn a_long_right_aligned_text_keeps_the_caret_in_the_box(cx: &mut TestAppContext) {
    let (input, cx) = input_of_240_px(cx);
    input.update(cx, |input, _| input.set_align_end(true));
    cx.simulate_input(&"9".repeat(60));
    let field = cx.debug_bounds("field").expect("the input");
    for keys_now in ["", "home", "end"] {
        if !keys_now.is_empty() {
            keys(cx, keys_now);
        }
        let x = caret_x(cx);
        assert!(
            x >= f32::from(field.left()) && x <= f32::from(field.right()),
            "{keys_now}: the caret at {x} is outside the box {field:?}"
        );
    }
    assert_eq!(text_of(&input, cx).len(), 60);
}

#[gpui::test]
fn an_info_bar_shows_tip_lines_and_a_mark_has_its_own_name(cx: &mut TestAppContext) {
    let cx = open(cx, |_, _| {
        div()
            .p(px(80.0))
            .child(Mark::new("finding", MarkKind::Error).label("Blocks"))
            .child(
                InfoBar::new("update", MarkKind::Info, "Update ready")
                    .tip_lines(vec!["0.2.0".into(), "Faster export".into()]),
            )
            .into_any_element()
    });
    assert_eq!(common::count_nodes(cx, "Image", Some("Blocks")), 1);
    assert_eq!(common::count_nodes(cx, "Image", Some("Error")), 0);
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Help: Update ready"));
    assert_eq!(
        common::count_nodes(cx, "Tooltip", Some("0.2.0 Faster export")),
        1,
        "the tip of the bar has the lines"
    );
}

#[gpui::test]
fn a_help_glyph_and_a_button_take_a_focus_from_the_screen(cx: &mut TestAppContext) {
    // `Reads` of Settings > Highlights opens its tip from code at the first use; `Quick cut`
    // of the editor sees the keyboard focus on its button.
    let handles: Rc<std::cell::RefCell<Option<(gpui::FocusHandle, gpui::FocusHandle)>>> =
        Rc::default();
    let made = Rc::clone(&handles);
    let cx = open(cx, move |_, cx| {
        let (help, button) = made
            .borrow_mut()
            .get_or_insert_with(|| (cx.focus_handle(), cx.focus_handle()))
            .clone();
        div()
            .p(px(80.0))
            .flex()
            .gap(px(40.0))
            .child(Help::new("reads", "Reads", "fn8 reads the kill feed.").with_focus(help))
            .child(Button::new("quick", "Quick cut").with_focus(button))
            .into_any_element()
    });
    let (help, button) = handles.borrow().clone().expect("the handles");
    assert!(!tree(cx).contains("\"Tooltip\""), "no tip at rest");
    cx.update(|window, cx| window.focus(&help, cx));
    cx.run_until_parked();
    assert!(
        tree(cx).contains("fn8 reads the kill feed."),
        "a focus from code opens the tip"
    );
    cx.update(|window, cx| window.focus(&button, cx));
    cx.run_until_parked();
    assert_eq!(focused_name(cx).as_deref(), Some("Quick cut"));
}

#[gpui::test]
fn a_text_input_tells_esc_and_the_loss_of_the_focus(cx: &mut TestAppContext) {
    let events = calls::<TextInputEvent>();
    let seen = Rc::clone(&events);
    let input = cx.new(|cx| TextInput::new("Title", cx));
    cx.update(|cx| {
        cx.subscribe(&input, move |_, event: &TextInputEvent, _| {
            seen.borrow_mut().push(event.clone());
        })
        .detach();
    });
    let field = input.clone();
    let cx = open(cx, move |_, _| {
        div()
            .flex()
            .child(div().w(px(240.0)).child(field.clone()))
            .child(Button::new("after", "After"))
            .into_any_element()
    });
    // The test window is active, as the window of the owner: a loss of the focus tells the
    // owner.
    cx.update(|window, _| window.activate_window());
    keys(cx, "tab");
    cx.simulate_input("Ace");
    keys(cx, "escape");
    assert_eq!(
        events.borrow().last(),
        Some(&TextInputEvent::Cancelled),
        "Esc tells the owner"
    );
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("After"));
    assert_eq!(
        events.borrow().last(),
        Some(&TextInputEvent::Blurred("Ace".into())),
        "the loss of the focus tells the owner with the text"
    );
}

#[gpui::test]
fn a_settings_row_has_no_glyph_or_a_tip_above_it(cx: &mut TestAppContext) {
    use fn8_app::screens::settings::{RowHelp, row_with};
    let cx = open(cx, |_, cx| {
        div()
            .pt(px(200.0))
            .w(px(600.0))
            .child(row_with(
                "plain",
                "Plain",
                RowHelp::None,
                text("v", "On"),
                cx,
            ))
            .child(row_with(
                "up",
                "Above",
                RowHelp::Up("The tip opens above."),
                text("w", "On"),
                cx,
            ))
            .into_any_element()
    });
    assert_eq!(common::count_nodes(cx, "Button", Some("Help: Plain")), 0);
    assert_eq!(common::count_nodes(cx, "Button", Some("Help: Above")), 1);
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Help: Above"));
    let glyph = common::center(cx, "row-up-help");
    let tip = cx
        .debug_bounds("row-up-help-tip")
        .expect("the tip shows on focus");
    assert!(tip.bottom() <= glyph.y, "the tip opens above the glyph");
}

#[gpui::test]
fn shift_enter_in_a_text_input_adds_no_line_break(cx: &mut TestAppContext) {
    let input = cx.new(|cx| TextInput::new("Line", cx));
    let field = input.clone();
    let cx = open(cx, move |_, _| {
        div().w(px(240.0)).child(field.clone()).into_any_element()
    });
    keys(cx, "tab");
    cx.simulate_input("Ace");
    keys(cx, "shift-enter");
    assert_eq!(
        input.read_with(cx, |input, _| input.text().to_string()),
        "Ace",
        "a line break went into the line"
    );
}

#[gpui::test]
fn a_number_field_keeps_the_typed_text_when_the_screen_sets_the_same_value(
    cx: &mut TestAppContext,
) {
    use fn8_app::kit::number::{NumberField, NumberSpec};
    common::init(cx);
    let (field, cx) = cx.add_window_view(|window, cx| {
        NumberField::new(
            NumberSpec::new("Bitrate in Mbps", "Mbps")
                .range(1.0, Some(200.0))
                .fallback(20.0),
            20.0,
            window,
            cx,
        )
    });
    cx.update(|window, cx| {
        let focus = gpui::Focusable::focus_handle(field.read(cx), cx);
        window.focus(&focus, cx);
    });
    cx.run_until_parked();
    keys(cx, "ctrl-a");
    cx.simulate_input("12");
    // A screen calls `set_value` with the value that the field has on each notify.
    cx.update(|_, cx| field.update(cx, |field, cx| field.set_value(20.0, cx)));
    assert_eq!(
        field.read_with(cx, |field, cx| field.text(cx).to_string()),
        "12",
        "the screen replaced the typed text"
    );
    // A new value shows.
    cx.update(|_, cx| field.update(cx, |field, cx| field.set_value(40.0, cx)));
    assert_eq!(
        field.read_with(cx, |field, cx| field.text(cx).to_string()),
        "40"
    );
}

/// A view that holds a progress bar and counts its renders.
struct ProgressOwner {
    percent: Rc<Cell<f64>>,
    renders: Rc<Cell<u32>>,
}

impl gpui::Render for ProgressOwner {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        fn8_app::kit::root("owner", window, cx).child(div().w(px(200.0)).child(
            fn8_app::kit::bars::ProgressBar::new("job", "Export progress", self.percent.get()),
        ))
    }
}

#[gpui::test]
fn a_percent_step_draws_the_view_of_the_bar_once_and_nothing_after_it(cx: &mut TestAppContext) {
    common::init(cx);
    let (percent, renders) = (Rc::new(Cell::new(0.0)), Rc::new(Cell::new(0)));
    let (p, r) = (Rc::clone(&percent), Rc::clone(&renders));
    let (view, cx) = cx.add_window_view(move |_, _| ProgressOwner {
        percent: p,
        renders: r,
    });
    cx.run_until_parked();
    // 10 percent steps of an export with the motion off: 1 draw of the owner each.
    let before = renders.get();
    for step in 1..=10 {
        percent.set(f64::from(step) * 10.0);
        cx.update(|_, cx| view.update(cx, |_, cx| cx.notify()));
        cx.run_until_parked();
    }
    assert_eq!(
        renders.get() - before,
        10,
        "the owner drew more than once a step"
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(
        renders.get() - before,
        10,
        "the owner drew between the steps"
    );
    // With the motion on, 1 step moves the fill for 100 ms (`--dur-fast`), then stops.
    cx.update(|_, cx| cx.set_reduce_motion(false));
    let before = renders.get();
    percent.set(50.0);
    cx.update(|_, cx| view.update(cx, |_, cx| cx.notify()));
    cx.run_until_parked();
    let mut frames = 0;
    for _ in 0..30 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(16));
        if cx.update(|window, cx| window.simulate_next_frame(cx)) == 0 {
            break;
        }
        cx.run_until_parked();
        frames += 1;
    }
    let drawn = renders.get() - before;
    assert!(frames < 30, "the motion of the fill never ended");
    assert!(drawn <= 9, "1 step drew the owner {drawn} times");
    println!("motion on: 1 step drew the owner {drawn} times in {frames} frames");
}

#[gpui::test]
fn a_text_input_has_the_look_of_a_title_a_bare_field_or_a_typed_line(cx: &mut TestAppContext) {
    use fn8_app::kit::InputLook;
    let looks = [
        InputLook::Box,
        InputLook::Title,
        InputLook::Bare(24.0),
        InputLook::Line,
    ];
    let inputs: Vec<gpui::Entity<TextInput>> = looks
        .iter()
        .map(|look| {
            let look = *look;
            cx.new(move |cx| {
                let mut input = TextInput::new("Name", cx);
                input.set_text("GG", cx);
                input.set_look(look, cx);
                input
            })
        })
        .collect();
    let fields = inputs.clone();
    let cx = open(cx, move |_, _| {
        div()
            .flex()
            .flex_col()
            .items_start()
            .children(fields.iter().enumerate().map(|(index, field)| {
                div()
                    .id(SharedString::from(format!("look-{index}")))
                    .debug_selector(move || format!("look-{index}"))
                    // A bare field is as wide as its text; the others fill 240 px.
                    .when(index != 2, |el| el.w(px(240.0)))
                    .child(field.clone())
            }))
            .into_any_element()
    });
    cx.run_until_parked();
    let bounds = |cx: &mut gpui::VisualTestContext, index: usize| {
        let selector: &'static str = format!("look-{index}").leak();
        cx.debug_bounds(selector).expect("a field")
    };
    let (boxed, title, bare, line) = (bounds(cx, 0), bounds(cx, 1), bounds(cx, 2), bounds(cx, 3));
    assert_eq!(boxed.size.height, px(28.0), "the box of `.input`");
    assert_eq!(title.size.height, px(20.0), "`.input--title` is 20 px high");
    assert_eq!(
        title.size.width,
        px(240.0),
        "the title takes the full width"
    );
    assert_eq!(line.size.height, px(20.0), "`.sub-edit` is 20 px high");
    assert!(
        (f32::from(bare.size.height) - 24.0 * 1.2).abs() <= 0.5,
        "a bare field: a line of 1.2 em: {:?}",
        bare.size.height
    );
    assert!(
        bare.size.width > px(0.0) && bare.size.width < px(120.0),
        "a bare field is as wide as its text: {:?}",
        bare.size.width
    );
    let quads = cx.update(|window, _| window.painted_quads());
    let scale = cx.update(|window, _| window.scale_factor());
    let inside = |quad: &gpui::Quad, area: gpui::Bounds<gpui::Pixels>| {
        let x = quad.bounds.origin.x.0 / scale;
        let y = quad.bounds.origin.y.0 / scale;
        x >= f32::from(area.origin.x) - 0.5
            && y >= f32::from(area.origin.y) - 0.5
            && x < f32::from(area.origin.x + area.size.width)
            && y < f32::from(area.origin.y + area.size.height)
    };
    let bordered = |quad: &gpui::Quad| quad.border_widths.top.0 > 0.0;
    assert!(
        !quads.iter().any(|q| inside(q, bare) && bordered(q)),
        "a bare field draws no box"
    );
    assert!(
        quads
            .iter()
            .any(|q| inside(q, line) && bordered(q) && q.border_style == gpui::BorderStyle::Dashed),
        "a typed line has a dashed border"
    );
    // The bare field grows with its text (`field-sizing: content`).
    cx.update(|_, cx| inputs[2].update(cx, |input, cx| input.set_text("GG WP all", cx)));
    cx.run_until_parked();
    assert!(
        bounds(cx, 2).size.width > bare.size.width,
        "the bare field grew"
    );
}

#[gpui::test]
fn a_menu_button_with_the_look_of_a_select_keeps_its_items(cx: &mut TestAppContext) {
    let runs = calls::<&'static str>();
    let seen = Rc::clone(&runs);
    let cx = open(cx, move |_, _| {
        let (auto, card, basic) = (Rc::clone(&seen), Rc::clone(&seen), Rc::clone(&seen));
        MenuButton::new(
            "gpu",
            "GPU",
            vec![
                Some(
                    MenuItem::new("Auto", move |_, _| auto.borrow_mut().push("auto")).checked(true),
                ),
                Some(
                    MenuItem::new("Radeon", move |_, _| card.borrow_mut().push("card"))
                        .detail("AV1 · H.264")
                        .checked(false),
                ),
                None,
                Some(
                    MenuItem::new("Basic", move |_, _| basic.borrow_mut().push("basic"))
                        .detail("None")
                        .checked(false)
                        .disabled(true),
                ),
            ],
        )
        .select("Auto")
        .into_any_element()
    });
    assert_eq!(
        common::count_nodes(cx, "ComboBox", Some("GPU")),
        1,
        "the button is a select"
    );
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("GPU"));
    // Up and Down open the menu, as on a select; Down skips the separator and the disabled item.
    keys(cx, "down");
    assert!(tree(cx).contains("\"Menu\""), "Down opens the menu");
    keys(cx, "down enter");
    assert_eq!(*runs.borrow(), vec!["card"]);
    // From Radeon, Down skips the separator and the disabled item: it wraps to Auto.
    keys(cx, "down down down enter");
    assert_eq!(*runs.borrow(), vec!["card", "auto"]);
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("GPU"),
        "the focus goes back to the select"
    );
    click(cx, "gpu");
    click(cx, "gpu-menu-item-3");
    assert_eq!(
        *runs.borrow(),
        vec!["card", "auto"],
        "a disabled item does nothing"
    );
}

#[gpui::test]
fn a_segment_has_a_help_glyph_that_is_its_own_tab_stop(cx: &mut TestAppContext) {
    let cx = open(cx, move |_, _| {
        Segmented::new(
            "profile",
            "Profile",
            vec![
                Segment::new(0u8, "Fluid").help("AV1 at 60 fps."),
                Segment::new(1u8, "Sharp").help("AV1 with the largest picture."),
            ],
            Some(0),
        )
        .into_any_element()
    });
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Fluid"));
    keys(cx, "tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Help: Fluid"),
        "the glyph of the cell"
    );
    assert_eq!(common::count_nodes(cx, "Tooltip", None), 1, "its tip shows");
    // The unchecked cell is no Tab stop; its glyph is.
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Help: Sharp"));
}

// ---------- WP-GP17: the kit round after the screens ----------

/// The controls and the options that the screen packages built as local solutions (each
/// `// CCR` mark of a screen) and that WP-GP17 put into the kit.
mod kit_round {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use fn8_app::icons::IconName;
    use fn8_app::kit::bars::{METER_HEIGHT, METER_WIDTH, Meter};
    use fn8_app::kit::findings::mark_kind;
    use fn8_app::kit::{
        BUSY_DESCRIPTION, Button, ButtonSize, COMPACT_HEIGHT, GridHandle, GridSection, Help,
        IconButton, InfoBar, InputLook, Mark, MarkKind, MenuButton, MenuHandle, MenuItem,
        PanelTabs, ScrollArea, Segment, Segmented, Select, Slider, TextInput, ThumbCache,
        VirtualGrid,
    };
    use fn8_view::pc_check::LEVELS;
    use gpui::{
        AppContext as _, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
        MouseDownEvent, ParentElement as _, Styled as _, TestAppContext, VisualTestContext, div,
        px,
    };
    use serde_json::Value;

    use gpui::Focusable as _;

    use super::common::{self, calls, click, focused_name, keys, open, tree};

    /// The nodes of the accessibility tree.
    fn nodes(cx: &mut VisualTestContext) -> Vec<Value> {
        let tree: Value = serde_json::from_str(&tree(cx)).expect("JSON");
        tree["nodes"]
            .as_object()
            .map(|nodes| nodes.values().cloned().collect())
            .unwrap_or_default()
    }

    /// The 1 node with `role` and `label`.
    fn node(cx: &mut VisualTestContext, role: &str, label: &str) -> Value {
        let found: Vec<Value> = nodes(cx)
            .into_iter()
            .filter(|node| {
                node["aria"]["role"].as_str() == Some(role)
                    && node["aria"]["label"].as_str() == Some(label)
            })
            .collect();
        assert_eq!(found.len(), 1, "1 {role} named {label}: {found:?}");
        found[0].clone()
    }

    /// Draw the window again and let the tasks run.
    fn redraw(cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    /// The width and the height of the element `selector` in px.
    fn size_of(cx: &mut VisualTestContext, selector: &'static str) -> (f32, f32) {
        cx.run_until_parked();
        let bounds = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("no element {selector}"));
        (f32::from(bounds.size.width), f32::from(bounds.size.height))
    }

    // ---------- 1. Button and IconButton ----------

    #[gpui::test]
    fn a_busy_button_keeps_its_focus_and_its_width_and_takes_no_click(cx: &mut TestAppContext) {
        let count = Rc::new(Cell::new(0));
        let busy = Rc::new(Cell::new(false));
        let (clicks, running) = (Rc::clone(&count), Rc::clone(&busy));
        let cx = open(cx, move |_, _| {
            let clicks = Rc::clone(&clicks);
            let busy = running.get();
            div()
                .flex()
                .child(
                    Button::new("pc-run", if busy { "Running" } else { "Run" })
                        .aria("Run PC check")
                        .busy(busy)
                        .min_width(px(80.0))
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                )
                .into_any_element()
        });
        assert_eq!(
            size_of(cx, "pc-run").0,
            80.0,
            "the least width holds the short word"
        );
        keys(cx, "tab enter");
        assert_eq!(count.get(), 1, "an idle button runs");
        busy.set(true);
        redraw(cx);
        keys(cx, "enter space");
        click(cx, "pc-run");
        assert_eq!(count.get(), 1, "a busy button takes no click and no key");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("Run PC check"),
            "a busy button keeps its focus"
        );
        assert!(size_of(cx, "pc-run").0 >= 80.0);
        let button = node(cx, "Button", "Run PC check");
        assert_eq!(
            button["aria"]["description"].as_str(),
            Some(BUSY_DESCRIPTION),
            "a screen reader hears the busy state: {button}"
        );
    }

    #[gpui::test]
    fn a_state_button_fills_its_row_keeps_its_focus_and_takes_no_click(cx: &mut TestAppContext) {
        let count = Rc::new(Cell::new(0));
        let clicks = Rc::clone(&count);
        let cx = open(cx, move |_, _| {
            let clicks = Rc::clone(&clicks);
            div()
                .w(px(320.0))
                .flex()
                .child(
                    Button::new("save", "42%")
                        .size(ButtonSize::Large)
                        .state()
                        .icon(IconName::Play)
                        .aria("Save: running, 42%")
                        .extra(Meter::new("save-meter", "Save progress", 42))
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                )
                .into_any_element()
        });
        assert_eq!(
            size_of(cx, "save"),
            (320.0, 36.0),
            "a state fills its row at its size"
        );
        click(cx, "save");
        keys(cx, "tab");
        assert_eq!(focused_name(cx).as_deref(), Some("Save: running, 42%"));
        keys(cx, "enter space");
        assert_eq!(count.get(), 0, "a state takes no click and no key");
    }

    #[gpui::test]
    fn compact_buttons_are_24_px_high_and_keep_their_hint(cx: &mut TestAppContext) {
        let cx = open(cx, move |_, _| {
            div()
                .flex()
                .items_start()
                .child(Button::new("card-copy", "Copy").compact().hint("Ctrl+C"))
                .child(
                    Button::new("job-folder", "Folder")
                        .size(ButtonSize::Small)
                        .compact(),
                )
                .child(IconButton::new("job-cancel", IconName::Cross, "Cancel").compact())
                .child(Button::new("plain", "Copy"))
                .into_any_element()
        });
        assert_eq!(size_of(cx, "card-copy").1, COMPACT_HEIGHT);
        assert_eq!(size_of(cx, "job-folder").1, COMPACT_HEIGHT);
        assert_eq!(
            size_of(cx, "job-cancel"),
            (COMPACT_HEIGHT, COMPACT_HEIGHT),
            "a compact icon button is 24 x 24 px"
        );
        assert_eq!(size_of(cx, "plain").1, 28.0, "the normal button stays");
        assert!(tree(cx).contains("Ctrl+C"), "the hint stays");
    }

    #[gpui::test]
    fn a_heading_button_is_data_at_most_60_percent_wide_and_runs_with_its_keys(
        cx: &mut TestAppContext,
    ) {
        const TITLE: &str = "Ace on Ascent with a long title that does not fit in its row";
        let count = Rc::new(Cell::new(0));
        let clicks = Rc::clone(&count);
        let cx = open(cx, move |_, _| {
            let clicks = Rc::clone(&clicks);
            div()
                .w(px(500.0))
                .flex()
                .child(
                    Button::new("editor-title", TITLE)
                        .heading()
                        .aria("Rename Ace")
                        .title("Rename (F2)")
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                )
                .into_any_element()
        });
        assert!(
            size_of(cx, "editor-title").0 <= 300.5,
            "at most 60 % of a row of 500 px"
        );
        click(cx, "editor-title");
        keys(cx, "tab");
        assert_eq!(focused_name(cx).as_deref(), Some("Rename Ace"));
        keys(cx, "enter space");
        assert_eq!(count.get(), 3, "a click, Enter and Space run it");
        let title = nodes(cx)
            .into_iter()
            .find(|node| node["aria"]["value"].as_str() == Some(TITLE))
            .expect("the title");
        assert_eq!(
            title["aria"]["role_description"].as_str(),
            Some(fn8_app::kit::DATA_ROLE),
            "the title is data: the check of the words skips it"
        );
    }

    // ---------- 2. Mark and the findings ----------

    #[gpui::test]
    fn a_mark_can_be_decorative_large_empty_or_dim(cx: &mut TestAppContext) {
        let cx = open(cx, move |_, _| {
            div()
                .flex()
                .items_start()
                .child(
                    Mark::new("level-none", MarkKind::Error)
                        .empty(true)
                        .decorative(),
                )
                .child(
                    div()
                        .debug_selector(|| "large".into())
                        .child(Mark::new("size-mark", MarkKind::Ok).large()),
                )
                .child(Mark::new("job-mark", MarkKind::Cancelled).dim(true))
                .into_any_element()
        });
        assert_eq!(
            common::count_nodes(cx, "Image", Some("Error")),
            0,
            "a decorative mark has no node"
        );
        assert_eq!(common::count_nodes(cx, "Image", Some("Cancelled")), 1);
        assert_eq!(size_of(cx, "large"), (28.0, 28.0), "a large mark is 28 px");
        let kinds: Vec<MarkKind> = LEVELS.iter().map(mark_kind).collect();
        assert_eq!(
            kinds,
            vec![MarkKind::Error, MarkKind::Warning, MarkKind::Info],
            "the kit gives the mark of each level"
        );
    }

    // ---------- 3. MenuButton ----------

    /// The calls of a menu: the items that ran and each close (`true`: after an item).
    type MenuLog = (common::Calls<&'static str>, common::Calls<bool>);

    /// A `More` menu with the items `Rename` and `Hide` that tracks `handle`, after a button
    /// `Before`.
    fn tracked_menu<'a>(
        cx: &'a mut TestAppContext,
        handle: &MenuHandle,
    ) -> (MenuLog, &'a mut VisualTestContext) {
        let runs = calls::<&'static str>();
        let closes = calls::<bool>();
        let (run_log, close_log, handle) = (Rc::clone(&runs), Rc::clone(&closes), handle.clone());
        let cx = open(cx, move |_, _| {
            let (rename, hide) = (Rc::clone(&run_log), Rc::clone(&run_log));
            let close_log = Rc::clone(&close_log);
            div()
                .flex()
                .gap(px(8.0))
                .child(Button::new("before", "Before"))
                .child(
                    MenuButton::new(
                        "speaker",
                        "More",
                        vec![
                            Some(MenuItem::new("Rename", move |_, _| {
                                rename.borrow_mut().push("rename")
                            })),
                            Some(MenuItem::new("Hide", move |_, _| {
                                hide.borrow_mut().push("hide")
                            })),
                        ],
                    )
                    .menu_name("Speaker 2: Mira")
                    .track(&handle)
                    .on_close(move |ran, _, _| close_log.borrow_mut().push(ran)),
                )
                .into_any_element()
        });
        cx.run_until_parked();
        ((runs, closes), cx)
    }

    /// Open the menu of `handle` from code, as a key of a screen does.
    fn open_from_code(cx: &mut VisualTestContext, handle: &MenuHandle) {
        let handle = handle.clone();
        cx.update(|window, cx| handle.open(window, cx));
        cx.run_until_parked();
    }

    /// A screen that is a cached view, with a tracked menu of 3 items; the screen can give
    /// the same element another handle.
    struct KeysHost {
        handle: MenuHandle,
        runs: common::Calls<&'static str>,
    }

    impl gpui::Render for KeysHost {
        fn render(
            &mut self,
            _window: &mut gpui::Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let item = |name: &'static str| {
                let log = Rc::clone(&self.runs);
                Some(MenuItem::new(name, move |_, _| log.borrow_mut().push(name)))
            };
            MenuButton::new("more", "More", vec![item("A"), item("B"), item("C")])
                .track(&self.handle)
        }
    }

    #[gpui::test]
    fn a_tracked_menu_draws_again_for_each_key_also_after_its_handle_changed(
        cx: &mut TestAppContext,
    ) {
        let first = cx.update(MenuHandle::new);
        let second = cx.update(MenuHandle::new);
        let runs = calls::<&'static str>();
        let host = cx.new(|_| KeysHost {
            handle: first.clone(),
            runs: Rc::clone(&runs),
        });
        let view = host.clone();
        let cx = open(cx, move |_, _| {
            div()
                .size_full()
                .child(
                    gpui::AnyView::from(view.clone())
                        .cached(gpui::StyleRefinement::default().size_full()),
                )
                .into_any_element()
        });
        cx.run_until_parked();
        // No read of the tree between the keys: a read draws the window again, and the fault
        // is a menu in a cached view that does not draw again for a key.
        open_from_code(cx, &first);
        keys(cx, "down down enter");
        assert_eq!(*runs.borrow(), vec!["C"], "each Down moved the mark");
        // The same element tracks another handle in a later frame (a card of the Library that
        // shows another clip after a delete).
        host.update(cx, |host, cx| {
            host.handle = second.clone();
            cx.notify();
        });
        cx.run_until_parked();
        open_from_code(cx, &second);
        keys(cx, "down down enter");
        assert_eq!(
            *runs.borrow(),
            vec!["C", "C"],
            "the watch follows the handle"
        );
    }

    #[gpui::test]
    fn a_menu_handle_opens_the_menu_from_code_and_the_menu_tells_each_close(
        cx: &mut TestAppContext,
    ) {
        let handle = cx.update(MenuHandle::new);
        let ((runs, closes), cx) = tracked_menu(cx, &handle);
        let is_open = |cx: &mut VisualTestContext| cx.update(|_, cx| handle.is_open(cx));
        open_from_code(cx, &handle);
        assert!(is_open(cx), "the handle opened the menu");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("Speaker 2: Mira"),
            "the menu has the focus"
        );
        keys(cx, "down enter");
        assert_eq!(*runs.borrow(), vec!["hide"]);
        assert_eq!(*closes.borrow(), vec![true], "an item ran");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("More"),
            "back on the opener"
        );
        open_from_code(cx, &handle);
        keys(cx, "escape");
        open_from_code(cx, &handle);
        keys(cx, "tab");
        assert_eq!(*closes.borrow(), vec![true, false, false], "Esc and Tab");
        open_from_code(cx, &handle);
        click(cx, "before");
        assert_eq!(
            *closes.borrow(),
            vec![true, false, false, false],
            "a press outside"
        );
        assert!(!is_open(cx));
        open_from_code(cx, &handle);
        let code = handle.clone();
        cx.update(|window, cx| code.close(window, cx));
        cx.run_until_parked();
        assert!(!is_open(cx), "a close from code");
        assert_eq!(closes.borrow().len(), 4, "a close from code calls nothing");
        // The opener: a click opens and closes the menu.
        click(cx, "speaker-button");
        assert!(is_open(cx));
        click(cx, "speaker-button");
        assert!(!is_open(cx));
        assert!(
            !*closes.borrow().last().expect("a close"),
            "a click on the opener"
        );
    }

    /// A view that draws a menu of a handle of the screen.
    struct MenuHost {
        handle: MenuHandle,
    }

    impl gpui::Render for MenuHost {
        fn render(
            &mut self,
            _window: &mut gpui::Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            MenuButton::new(
                "cached",
                "More",
                vec![Some(MenuItem::new("Rename", |_, _| {}))],
            )
            .track(&self.handle)
        }
    }

    /// A screen is a cached view: a menu that code opens draws in it with no notify of the
    /// screen (the handle is no keyed state of the view).
    #[gpui::test]
    fn a_menu_opened_from_code_draws_in_a_cached_view(cx: &mut TestAppContext) {
        let handle = cx.update(MenuHandle::new);
        let host = cx.new(|_| MenuHost {
            handle: handle.clone(),
        });
        let cx = open(cx, move |_, _| {
            div()
                .size_full()
                .child(
                    gpui::AnyView::from(host.clone())
                        .cached(gpui::StyleRefinement::default().size_full()),
                )
                .into_any_element()
        });
        cx.run_until_parked();
        open_from_code(cx, &handle);
        assert!(
            cx.debug_bounds("cached-menu-item-0").is_some(),
            "the cached view drew the open menu"
        );
        let code = handle.clone();
        cx.update(|window, cx| code.close(window, cx));
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("cached-menu-item-0").is_none(),
            "and drew it closed"
        );
    }

    /// The speaker menu of the editor (`screens/editor/subtitles.rs`) with the wrapper
    /// `OpenMenu`: the screen holds the open state as a generation; `Merge into` opens it again.
    struct OpenHost {
        generation: u64,
        open: bool,
        merging: bool,
    }

    impl gpui::Render for OpenHost {
        fn render(
            &mut self,
            _window: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let (merge, toggle) = (cx.entity(), cx.entity());
            let items = if self.merging {
                vec![Some(MenuItem::new("Speaker 1", |_, _| {}))]
            } else {
                vec![
                    Some(MenuItem::new("Rename", |_, _| {})),
                    None,
                    Some(MenuItem::new("Merge into", move |_, cx| {
                        merge.update(cx, |host, cx| {
                            host.merging = true;
                            host.generation += 1;
                            cx.notify();
                        });
                    })),
                ]
            };
            fn8_app::kit::wheel::OpenMenu::new(
                "speaker-more",
                "More",
                if self.merging {
                    "Merge into"
                } else {
                    "Speaker 2: Mira"
                },
                items,
                self.open.then_some(self.generation),
                move |opening, _, cx| {
                    toggle.update(cx, |host, cx| {
                        host.open = opening;
                        if opening {
                            host.generation += 1;
                        } else {
                            host.merging = false;
                        }
                        cx.notify();
                    });
                },
            )
        }
    }

    #[gpui::test]
    fn the_open_menu_wrapper_opens_its_second_menu_with_the_focus(cx: &mut TestAppContext) {
        let host = cx.new(|_| OpenHost {
            generation: 0,
            open: false,
            merging: false,
        });
        let cx = open(cx, move |_, _| div().child(host.clone()).into_any_element());
        click(cx, "speaker-more-button");
        assert_eq!(focused_name(cx).as_deref(), Some("Speaker 2: Mira"));
        keys(cx, "end enter");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("Merge into"),
            "the second menu has the focus"
        );
        keys(cx, "escape");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("More"),
            "back on the opener"
        );
    }

    #[gpui::test]
    fn a_menu_opened_from_code_with_motion_on_takes_a_click_after_its_shutter(
        cx: &mut TestAppContext,
    ) {
        let handle = cx.update(MenuHandle::new);
        let ((runs, closes), cx) = tracked_menu(cx, &handle);
        cx.update(|_, cx| cx.set_reduce_motion(false));
        open_from_code(cx, &handle);
        // The shutter of 130 ms: the test advances the clock before it clicks an item.
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(300));
        redraw(cx);
        click(cx, "speaker-menu-item-0");
        assert_eq!(*runs.borrow(), vec!["rename"]);
        assert_eq!(*closes.borrow(), vec![true]);
    }

    #[gpui::test]
    fn an_item_that_opens_the_menu_again_shows_the_new_items_and_no_close(cx: &mut TestAppContext) {
        let handle = cx.update(MenuHandle::new);
        let merging = Rc::new(Cell::new(false));
        let closes = calls::<bool>();
        let merged = calls::<&'static str>();
        let (menu, close_log, merge_log, merge) = (
            handle.clone(),
            Rc::clone(&closes),
            Rc::clone(&merged),
            Rc::clone(&merging),
        );
        let cx = open(cx, move |_, _| {
            let close_log = Rc::clone(&close_log);
            let items = if merge.get() {
                let (one, three) = (Rc::clone(&merge_log), Rc::clone(&merge_log));
                vec![
                    Some(MenuItem::new("Speaker 1", move |_, _| {
                        one.borrow_mut().push("1")
                    })),
                    Some(MenuItem::new("Speaker 3", move |_, _| {
                        three.borrow_mut().push("3")
                    })),
                ]
            } else {
                let (reopen, flag) = (menu.clone(), Rc::clone(&merge));
                vec![
                    Some(MenuItem::new("Rename", |_, _| {})),
                    Some(MenuItem::new("Hide", |_, _| {})),
                    None,
                    Some(MenuItem::new("Merge into", move |window, cx| {
                        flag.set(true);
                        reopen.open(window, cx);
                    })),
                ]
            };
            MenuButton::new("speaker-more", "More", items)
                .menu_name(if merge.get() {
                    "Merge into"
                } else {
                    "Speaker 2: Mira"
                })
                .end()
                .track(&menu)
                .on_close(move |ran, _, _| close_log.borrow_mut().push(ran))
                .into_any_element()
        });
        click(cx, "speaker-more-button");
        assert_eq!(common::count_nodes(cx, "Menu", Some("Speaker 2: Mira")), 1);
        click(cx, "speaker-more-menu-item-3");
        assert_eq!(
            common::count_nodes(cx, "Menu", Some("Merge into")),
            1,
            "the new menu in its place"
        );
        assert!(
            closes.borrow().is_empty(),
            "an item that opens again closes nothing"
        );
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("Merge into"),
            "the new menu has the focus"
        );
        keys(cx, "down enter");
        assert_eq!(*merged.borrow(), vec!["3"]);
        assert_eq!(*closes.borrow(), vec![true]);
    }

    #[gpui::test]
    fn a_word_button_opens_a_menu_after_the_screen_read_its_items(cx: &mut TestAppContext) {
        let handle = cx.update(MenuHandle::new);
        let asked = Rc::new(Cell::new(0));
        let runs = calls::<&'static str>();
        let (menu, ask, run_log) = (handle.clone(), Rc::clone(&asked), Rc::clone(&runs));
        let cx = open(cx, move |_, _| {
            let (ask, run_log) = (Rc::clone(&ask), Rc::clone(&run_log));
            div()
                .flex()
                .child(
                    MenuButton::new(
                        "add",
                        "Add game",
                        vec![Some(
                            MenuItem::new("Valorant.exe", move |_, _| {
                                run_log.borrow_mut().push("valorant")
                            })
                            .detail("Riot Games")
                            .title("C:/Games/Riot Games/Valorant.exe"),
                        )],
                    )
                    .word(
                        Button::new("add-game", "Add game")
                            .icon(IconName::Plus)
                            .hint("A"),
                    )
                    .track(&menu)
                    .open_with(move |_, _| ask.set(ask.get() + 1)),
                )
                .child(
                    MenuButton::new("card-more", "More", Vec::new())
                        .cell()
                        .tab_stop(false),
                )
                .child(Button::new("after", "After"))
                .into_any_element()
        });
        click(cx, "add-game");
        assert_eq!(asked.get(), 1, "the screen reads the items first");
        assert!(!cx.update(|_, cx| handle.is_open(cx)), "no menu yet");
        open_from_code(cx, &handle);
        let opener = node(cx, "Button", "Add game");
        assert_eq!(opener["aria"]["expanded"].as_bool(), Some(true), "{opener}");
        click(cx, "add-menu-item-0");
        assert_eq!(*runs.borrow(), vec!["valorant"]);
        assert_eq!(focused_name(cx).as_deref(), Some("Add game"));
        keys(cx, "tab");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("After"),
            "the cell opener with no Tab stop is skipped"
        );
        assert_eq!(
            size_of(cx, "card-more-button"),
            (22.0, 22.0),
            "the cell look is 22 px"
        );
    }

    // ---------- 4. Segmented ----------

    #[gpui::test]
    fn a_block_segmented_control_fills_its_row_with_equal_cells(cx: &mut TestAppContext) {
        let value = Rc::new(Cell::new(0u8));
        let shown = Rc::clone(&value);
        let cx = open(cx, move |_, _| {
            let set = Rc::clone(&shown);
            div()
                .w(px(300.0))
                .flex()
                .flex_col()
                .child(
                    Segmented::new(
                        "size-mode",
                        "Size",
                        vec![
                            Segment::new(0u8, "Limit"),
                            Segment::new(1u8, "Bitrate"),
                            Segment::new(2u8, "Quality"),
                        ],
                        Some(shown.get()),
                    )
                    .block()
                    .on_change(move |mode, _, _| set.set(*mode)),
                )
                .into_any_element()
        });
        let widths: Vec<f32> = [
            "size-mode-segment-0",
            "size-mode-segment-1",
            "size-mode-segment-2",
        ]
        .into_iter()
        .map(|cell| size_of(cx, cell).0)
        .collect();
        let total: f32 = widths.iter().sum();
        assert!(
            (total - 302.0).abs() < 1.5,
            "the cells fill 300 px with their overlap of 1 px: {widths:?}"
        );
        assert!(
            widths.iter().all(|w| (w - widths[0]).abs() < 1.0),
            "equal cells: {widths:?}"
        );
        keys(cx, "tab right");
        assert_eq!(value.get(), 1, "the arrows still change the value");
    }

    // ---------- 5. The text input ----------

    #[gpui::test]
    fn a_heading_and_a_caption_input_have_their_size_and_take_the_kit_actions(
        cx: &mut TestAppContext,
    ) {
        let (heading, caption) = cx.update(|cx| {
            let heading = cx.new(|cx| {
                let mut input = TextInput::new("Clip title", cx);
                input.set_text("Ace on Ascent", cx);
                input.set_look(InputLook::Heading, cx);
                input
            });
            let caption = cx.new(|cx| {
                let mut input = TextInput::new("Color as a hex value", cx);
                input.set_text("#FF0080", cx);
                input.set_look(InputLook::Caption, cx);
                input
            });
            (heading, caption)
        });
        let (row_heading, row_caption) = (heading.clone(), caption.clone());
        let cx = open(cx, move |_, _| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .debug_selector(|| "heading-row".into())
                        .w(px(500.0))
                        .flex()
                        .child(row_heading.clone()),
                )
                .child(
                    div()
                        .debug_selector(|| "hex".into())
                        .w(px(64.0))
                        .child(row_caption.clone()),
                )
                .into_any_element()
        });
        assert_eq!(
            size_of(cx, "heading-row").1,
            28.0,
            "a heading input is 28 px"
        );
        assert_eq!(size_of(cx, "hex").1, 28.0, "a caption input is 28 px");
        let focus = heading.read_with(cx, |input, cx| input.focus_handle(cx));
        cx.update(|window, cx| window.focus(&focus, cx));
        keys(cx, "end");
        cx.dispatch_action(fn8_app::kit::Backspace);
        cx.run_until_parked();
        assert_eq!(
            heading.read_with(cx, |input, _| input.text().to_string()),
            "Ace on Ascen",
            "kit::Backspace is the action of the input"
        );
        let _ = caption;
    }

    #[gpui::test]
    fn a_heading_input_takes_60_percent_of_its_row(cx: &mut TestAppContext) {
        let heading = cx.update(|cx| {
            cx.new(|cx| {
                let mut input = TextInput::new("Clip title", cx);
                input.set_look(InputLook::Heading, cx);
                input
            })
        });
        let cx = open(cx, move |_, _| {
            div()
                .w(px(500.0))
                .flex()
                .child(heading.clone())
                .child(div().debug_selector(|| "rest".into()).flex_1().h(px(10.0)))
                .into_any_element()
        });
        assert_eq!(
            size_of(cx, "rest").0,
            200.0,
            "the input takes 300 of 500 px"
        );
    }

    // ---------- 6. Focus handles from outside, the inert help glyph ----------

    #[gpui::test]
    fn a_select_takes_its_focus_from_the_screen_and_gets_it_back_after_its_menu(
        cx: &mut TestAppContext,
    ) {
        let focus = cx.update(|cx| cx.focus_handle());
        let handle = focus.clone();
        let cx = open(cx, move |_, _| {
            Select::new(
                "length",
                "Length",
                vec![(30u32, "30 s".into()), (60, "1 min".into())],
                30,
            )
            .with_focus(handle.clone())
            .into_any_element()
        });
        cx.update(|window, cx| window.focus(&focus, cx));
        cx.run_until_parked();
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("Length"),
            "the screen focuses it"
        );
        keys(cx, "down");
        assert_eq!(common::count_nodes(cx, "Menu", Some("Length")), 1);
        keys(cx, "escape");
        assert!(
            cx.update(|window, _| focus.is_focused(window)),
            "the menu gives the focus back to the handle of the screen"
        );
    }

    #[gpui::test]
    fn an_inert_help_glyph_has_no_tab_stop_and_no_tip(cx: &mut TestAppContext) {
        let cx = open(cx, move |_, _| {
            div()
                .flex()
                .flex_col()
                .child(
                    Help::new("waiting-help", "Waiting", "The export waits for the game.")
                        .inert(true),
                )
                .child(
                    InfoBar::new("queue-waiting", MarkKind::Info, "Waiting")
                        .tip("The export waits for the game.")
                        .inert(true),
                )
                .child(Button::new("after", "After"))
                .into_any_element()
        });
        keys(cx, "tab");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("After"),
            "Tab skips both glyphs"
        );
        let glyph = common::center(cx, "waiting-help");
        cx.simulate_mouse_move(glyph, None, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            common::count_nodes(cx, "Tooltip", None),
            0,
            "no tip on hover"
        );
        assert_eq!(common::count_nodes(cx, "Button", Some("Help: Waiting")), 0);
    }

    // ---------- 7. Panel tabs ----------

    #[gpui::test]
    fn panel_tabs_choose_with_a_click_enter_and_space_and_leave_the_arrows_to_the_screen(
        cx: &mut TestAppContext,
    ) {
        let chosen = calls::<u8>();
        let arrows = calls::<String>();
        let selected = Rc::new(Cell::new(0u8));
        let (log, screen_keys, value) =
            (Rc::clone(&chosen), Rc::clone(&arrows), Rc::clone(&selected));
        let cx = open(cx, move |_, _| {
            let (log, value_set, screen_keys) =
                (Rc::clone(&log), Rc::clone(&value), Rc::clone(&screen_keys));
            div()
                .id("screen")
                .w(px(320.0))
                .on_key_down(move |event, _, _| {
                    screen_keys.borrow_mut().push(event.keystroke.key.clone());
                })
                .child(
                    PanelTabs::new(
                        "panel-tabs",
                        "Panel",
                        vec![
                            (0u8, "Export".into(), "Export (U)".into()),
                            (1u8, "Subtitles".into(), "Subtitles (U)".into()),
                        ],
                        value.get(),
                    )
                    .on_select(move |tab, _, _| {
                        log.borrow_mut().push(*tab);
                        value_set.set(*tab);
                    }),
                )
                .into_any_element()
        });
        assert_eq!(
            size_of(cx, "panel-tabs-tab-0").1,
            27.0,
            "28 px with the line below"
        );
        assert_eq!(common::count_nodes(cx, "TabList", Some("Panel")), 1);
        keys(cx, "tab");
        assert_eq!(focused_name(cx).as_deref(), Some("Export"));
        keys(cx, "tab");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("Subtitles"),
            "each tab is a Tab stop"
        );
        keys(cx, "enter");
        keys(cx, "right left");
        assert_eq!(*chosen.borrow(), vec![1], "Enter chose; the arrows did not");
        let screen = arrows.borrow();
        assert!(
            screen.iter().any(|key| key == "right") && screen.iter().any(|key| key == "left"),
            "Left and Right reach the screen: {screen:?}"
        );
        drop(screen);
        keys(cx, "shift-tab space");
        click(cx, "panel-tabs-tab-1");
        assert_eq!(*chosen.borrow(), vec![1, 0, 1], "Space and a click choose");
        let tab = node(cx, "Tab", "Subtitles");
        assert_eq!(tab["aria"]["selected"].as_bool(), Some(true), "{tab}");
    }

    // ---------- 8. The gain slider ----------

    #[gpui::test]
    fn a_gain_slider_steps_in_db_and_a_double_click_sets_0_db(cx: &mut TestAppContext) {
        let value = Rc::new(Cell::new(-6i8));
        let shown = Rc::clone(&value);
        let cx = open(cx, move |_, _| {
            let set = Rc::clone(&shown);
            div()
                .w(px(200.0))
                .flex()
                .child(
                    Slider::gain("lane-gain-1", "Game volume", shown.get())
                        .on_gain(move |db, _, _| set.set(*db)),
                )
                .into_any_element()
        });
        assert_eq!(
            size_of(cx, "lane-gain-1"),
            (200.0, 20.0),
            "it fills its row"
        );
        // The screen draws the new value after each change (a commit of the edits).
        let step = |cx: &mut VisualTestContext, key: &str| {
            keys(cx, key);
            redraw(cx);
        };
        step(cx, "tab");
        step(cx, "right");
        assert_eq!(value.get(), -5);
        step(cx, "pageup");
        assert_eq!(value.get(), 1, "Page Up: 6 dB");
        step(cx, "end");
        assert_eq!(value.get(), 12);
        step(cx, "home");
        assert_eq!(value.get(), -24);
        let slider = node(cx, "Slider", "Game volume");
        assert_eq!(slider["aria"]["min_numeric_value"].as_f64(), Some(-24.0));
        assert_eq!(slider["aria"]["max_numeric_value"].as_f64(), Some(12.0));
        let at = common::center(cx, "lane-gain-1");
        cx.simulate_event(MouseDownEvent {
            position: at,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: 2,
            first_mouse: false,
        });
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(value.get(), 0, "a double click sets 0 dB");
    }

    // ---------- 9. The scroll area with a bar only while it scrolls ----------

    #[gpui::test]
    fn a_scroll_area_shows_its_bar_only_while_its_content_scrolls(cx: &mut TestAppContext) {
        let height = Rc::new(Cell::new(100.0f32));
        let drawn = Rc::new(Cell::new(0usize));
        let (content, count) = (Rc::clone(&height), Rc::clone(&drawn));
        let cx = open(cx, move |_, _| {
            count.set(count.get() + 1);
            div()
                .flex()
                .flex_col()
                .child(
                    div().w(px(300.0)).h(px(200.0)).flex().flex_col().child(
                        ScrollArea::new("export-scroll")
                            .bar_when_scrolls("Export")
                            .child(
                                div()
                                    .debug_selector(|| "content".into())
                                    .flex()
                                    .flex_col()
                                    .h(px(content.get()))
                                    .child(Button::new("inside", "Inside")),
                            ),
                    ),
                )
                .child(Button::new("after", "After"))
                .into_any_element()
        });
        cx.update(|window, _| window.activate_window());
        assert_eq!(
            size_of(cx, "content").0,
            300.0,
            "no bar: the content is 300 px wide"
        );
        keys(cx, "tab");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("Inside"),
            "no Tab stop on the area"
        );
        // The content grows over its box: the area draws again once, with its bar.
        height.set(400.0);
        let before = drawn.get();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!(
            drawn.get(),
            before + 2,
            "the refresh, then 1 draw for the bar"
        );
        assert_eq!(size_of(cx, "content").0, 290.0, "the bar takes 10 px");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("Inside"),
            "the control inside keeps its state (1 element path)"
        );
        keys(cx, "shift-tab");
        assert_eq!(
            focused_name(cx).as_deref(),
            Some("Export"),
            "the area is a Tab stop with its name while it scrolls"
        );
        // Idle: no frame in 10 s.
        let idle = drawn.get();
        for _ in 0..10 {
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
        }
        assert_eq!(drawn.get(), idle, "0 draws in 10 s with no input");
        // The content fits again: the bar goes.
        height.set(100.0);
        redraw(cx);
        assert_eq!(size_of(cx, "content").0, 300.0);
    }

    // ---------- 10. The page scroll of the grid ----------

    #[gpui::test]
    fn a_grid_scrolls_by_a_page(cx: &mut TestAppContext) {
        let model = common::model(cx, std::sync::Arc::new(fn8_ui::MockBackend::new()));
        let cache = cx.update(|cx| ThumbCache::new(24, &model, cx));
        let grid = GridHandle::new();
        let drawn: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
        let (handle, cards) = (grid.clone(), Rc::clone(&drawn));
        let cx = open(cx, move |_, _| {
            let cards = Rc::clone(&cards);
            div()
                .w(px(1000.0))
                .h(px(600.0))
                .flex()
                .child(
                    VirtualGrid::new(
                        "grid",
                        vec![GridSection::plain(200)],
                        cache.clone(),
                        move |index, _, _| {
                            cards.borrow_mut().push(index);
                            div().size_full().into_any_element()
                        },
                    )
                    .card_extra(40.0)
                    .track(&handle),
                )
                .into_any_element()
        });
        let first_drawn = |cx: &mut VisualTestContext| {
            drawn.borrow_mut().clear();
            redraw(cx);
            drawn.borrow().iter().copied().min().unwrap_or(0)
        };
        assert_eq!(first_drawn(cx), 0);
        assert!(
            !grid.scroll_page(false),
            "at the top, Page Up does not move"
        );
        assert!(grid.scroll_page(true), "Page Down moves");
        let after_page = first_drawn(cx);
        assert!(
            after_page > 0,
            "the first cards left the view: {after_page}"
        );
        assert!(grid.scroll_page(false));
        assert_eq!(first_drawn(cx), 0, "Page Up goes back to the top");
        while grid.scroll_page(true) {
            redraw(cx);
        }
        assert!(
            !grid.scroll_page(true),
            "at the end, Page Down does not move"
        );
        assert!(first_drawn(cx) > after_page);
    }

    // ---------- 11. The meter ----------

    #[gpui::test]
    fn a_meter_is_a_progress_bar_of_56_by_8_px(cx: &mut TestAppContext) {
        let cx = open(cx, move |_, _| {
            div()
                .flex()
                .items_start()
                .child(div().debug_selector(|| "meter".into()).child(Meter::new(
                    "queue-meter",
                    "Export progress",
                    42u32,
                )))
                .into_any_element()
        });
        assert_eq!(size_of(cx, "meter"), (METER_WIDTH, METER_HEIGHT));
        let meter = node(cx, "ProgressIndicator", "Export progress");
        assert_eq!(
            meter["aria"]["numeric_value"].as_f64(),
            Some(42.0),
            "{meter}"
        );
        assert_eq!(meter["aria"]["max_numeric_value"].as_f64(), Some(100.0));
    }
}

// ---------- WP-GP26: the key recorder stores the key that is down ----------

mod key_recorder_keys {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::Duration;

    use fn8_app::kit::key_recorder::{KeyRecorder, KeyRecorderEvent, KeyState, POLL, down_vk};
    use fn8_types::config::{
        KeyChord, MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_WIN, VK_XBUTTON1, VK_XBUTTON2,
    };
    use gpui::{
        Entity, Modifiers, MouseButton, MouseDownEvent, NavigationDirection, TestAppContext,
        VisualTestContext, point, px,
    };

    use super::common::{init, keys};
    use super::frames_asked;

    const VK_SHIFT: u16 = 0x10;
    const VK_CONTROL: u16 = 0x11;
    const VK_CANCEL: u16 = 0x03;
    const VK_PAUSE: u16 = 0x13;
    const VK_SNAPSHOT: u16 = 0x2C;
    const VK_SCROLL: u16 = 0x91;
    const VK_NUMPAD5: u16 = 0x65;
    const VK_MULTIPLY: u16 = 0x6A;
    const VK_OEM_MINUS: u16 = 0xBD;

    /// The physical keys that the test holds down, and the count of reads of the key state.
    #[derive(Clone, Default)]
    struct Keyboard {
        down: Rc<RefCell<Vec<u16>>>,
        reads: Rc<Cell<usize>>,
    }

    impl Keyboard {
        fn hold(&self, keys: &[u16]) {
            *self.down.borrow_mut() = keys.to_vec();
        }
    }

    /// A recorder of F8 in an active window, with the keyboard of the test as its key state.
    struct Rig<'a> {
        keyboard: Keyboard,
        recorder: Entity<KeyRecorder>,
        events: Rc<RefCell<Vec<KeyRecorderEvent>>>,
        cx: &'a mut VisualTestContext,
    }

    fn rig(cx: &mut TestAppContext) -> Rig<'_> {
        init(cx);
        let keyboard = Keyboard::default();
        let (down, reads) = (Rc::clone(&keyboard.down), Rc::clone(&keyboard.reads));
        cx.update(|cx| {
            cx.set_global(KeyState(Rc::new(move |vk| {
                reads.set(reads.get() + 1);
                down.borrow().contains(&vk)
            })));
        });
        let (recorder, cx) = cx.add_window_view(|window, cx| {
            KeyRecorder::new("key", None, KeyChord::new(0x77, 0), window, cx)
        });
        cx.update(|window, _| window.activate_window());
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&events);
        cx.update(|_, cx| {
            cx.subscribe(&recorder, move |_, event, _| sink.borrow_mut().push(*event))
                .detach();
        });
        cx.run_until_parked();
        Rig {
            keyboard,
            recorder,
            events,
            cx,
        }
    }

    impl Rig<'_> {
        fn listen(&mut self, on: bool) {
            let recorder = self.recorder.clone();
            self.cx
                .update(|window, cx| recorder.update(cx, |r, cx| r.listen(on, window, cx)));
            self.cx.run_until_parked();
        }

        fn listening(&mut self) -> bool {
            self.recorder.read_with(self.cx, |r, _| r.is_listening())
        }

        /// The key that the recorder stores when the physical keys `held` are down and GPUI
        /// gives the keystroke `key`; `None` when it keeps listening.
        fn press(&mut self, held: &[u16], key: &str) -> Option<KeyChord> {
            self.events.borrow_mut().clear();
            self.listen(true);
            self.keyboard.hold(held);
            keys(self.cx, key);
            self.keyboard.hold(&[]);
            let picked = self.picked();
            self.listen(false);
            picked
        }

        fn picked(&self) -> Option<KeyChord> {
            self.events.borrow().iter().find_map(|event| match event {
                KeyRecorderEvent::Picked(chord) => Some(*chord),
                _ => None,
            })
        }

        /// Let the timer of the recorder run for `ms`.
        fn wait(&mut self, ms: u64) {
            self.cx.executor().advance_clock(Duration::from_millis(ms));
            self.cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn numpad_keys_are_ignored_as_in_svelte(cx: &mut TestAppContext) {
        let mut rig = rig(cx);
        assert_eq!(
            rig.press(&[VK_NUMPAD5], "5"),
            None,
            "GPUI names Numpad 5 `5`"
        );
        assert_eq!(
            rig.press(&[VK_MULTIPLY], "*"),
            None,
            "Numpad * is not Shift+8"
        );
        assert_eq!(rig.press(&[0x35], "5"), Some(KeyChord::new(0x35, 0)));
    }

    #[gpui::test]
    fn a_german_layout_stores_the_digit_that_is_down(cx: &mut TestAppContext) {
        let mut rig = rig(cx);
        for (digit, name) in [(0x36, "&"), (0x38, "("), (0x39, ")")] {
            assert_eq!(
                rig.press(&[digit, VK_SHIFT], name),
                Some(KeyChord::new(digit, MOD_SHIFT)),
                "Shift+{} gives `{name}`",
                digit - 0x30
            );
        }
    }

    #[gpui::test]
    fn a_french_layout_stores_the_digit_1_for_its_plain_ampersand(cx: &mut TestAppContext) {
        let mut rig = rig(cx);
        assert_eq!(rig.press(&[0x31], "&"), Some(KeyChord::new(0x31, 0)));
    }

    #[gpui::test]
    fn a_layout_with_no_latin_letters_stores_the_letter_key(cx: &mut TestAppContext) {
        let mut rig = rig(cx);
        assert_eq!(rig.press(&[0x41], "ф"), Some(KeyChord::new(0x41, 0)));
        assert_eq!(rig.press(&[0x5A], "я"), Some(KeyChord::new(0x5A, 0)));
    }

    #[gpui::test]
    fn each_key_of_a_us_layout_stores_the_key_of_before(cx: &mut TestAppContext) {
        let mut rig = rig(cx);
        for n in 1..=24u16 {
            let vk = 0x6F + n;
            assert_eq!(
                rig.press(&[vk], &format!("f{n}")),
                Some(KeyChord::new(vk, 0)),
                "F{n}"
            );
        }
        for vk in (0x41..=0x5Au16).chain(0x30..=0x39) {
            let name = char::from(vk as u8).to_ascii_lowercase().to_string();
            assert_eq!(
                rig.press(&[vk], &name),
                Some(KeyChord::new(vk, 0)),
                "{name}"
            );
        }
        // GPUI gives `!` with no Shift for Shift+1.
        assert_eq!(
            rig.press(&[0x31, VK_SHIFT], "!"),
            Some(KeyChord::new(0x31, MOD_SHIFT))
        );
        assert_eq!(rig.press(&[0x2D], "insert"), Some(KeyChord::new(0x2D, 0)));
        assert_eq!(rig.press(&[0x2E], "delete"), Some(KeyChord::new(0x2E, 0)));
        assert_eq!(
            rig.press(
                &[0x77, VK_CONTROL, VK_SHIFT, 0x12, 0x5B],
                "ctrl-alt-shift-win-f8"
            ),
            Some(KeyChord::new(
                0x77,
                MOD_CTRL | MOD_ALT | MOD_SHIFT | MOD_WIN
            ))
        );
        assert_eq!(
            rig.press(&[0x41, VK_SHIFT], "shift-a"),
            Some(KeyChord::new(0x41, MOD_SHIFT)),
            "Shift once"
        );
        // The mouse side buttons, with a modifier.
        for (direction, vk) in [
            (NavigationDirection::Back, VK_XBUTTON1),
            (NavigationDirection::Forward, VK_XBUTTON2),
        ] {
            rig.events.borrow_mut().clear();
            rig.listen(true);
            rig.cx.simulate_event(MouseDownEvent {
                button: MouseButton::Navigate(direction),
                position: point(px(4.0), px(4.0)),
                modifiers: Modifiers::control(),
                click_count: 1,
                first_mouse: false,
            });
            rig.cx.run_until_parked();
            assert_eq!(rig.picked(), Some(KeyChord::new(vk, MOD_CTRL)));
        }
    }

    #[gpui::test]
    fn a_held_key_does_not_take_the_place_of_the_pressed_key(cx: &mut TestAppContext) {
        let mut rig = rig(cx);
        // W held for the game, A pressed: A. And the other way: the name picks the key, not
        // the order of the key codes.
        assert_eq!(rig.press(&[0x57, 0x41], "a"), Some(KeyChord::new(0x41, 0)));
        assert_eq!(rig.press(&[0x41, 0x57], "w"), Some(KeyChord::new(0x57, 0)));
        // W held, an OEM key pressed: ignored, not W.
        assert_eq!(rig.press(&[0x57, VK_OEM_MINUS], "-"), None);
        // An OEM key alone: ignored.
        assert_eq!(rig.press(&[VK_OEM_MINUS], "-"), None);
        // A German layout: Shift+6 has the name `&`, which is Shift+7 of a US layout. With W
        // held, or with 7 held or rolled after it, the press is ignored: never Shift+7.
        assert_eq!(rig.press(&[0x57, 0x36, VK_SHIFT], "&"), None);
        assert_eq!(rig.press(&[0x36, 0x37, VK_SHIFT], "&"), None);
        // Ctrl+Pause with W held: the name of `VK_CANCEL` is a control character, no key.
        assert_eq!(down_vk("\u{3}", &|vk| vk == 0x57), None);
    }

    #[gpui::test]
    fn print_screen_scroll_lock_and_pause_count_while_it_listens(cx: &mut TestAppContext) {
        let mut rig = rig(cx);
        for (held, stored) in [
            (vec![VK_SNAPSHOT], KeyChord::new(VK_SNAPSHOT, 0)),
            (
                vec![VK_SCROLL, VK_SHIFT],
                KeyChord::new(VK_SCROLL, MOD_SHIFT),
            ),
            (vec![VK_PAUSE], KeyChord::new(VK_PAUSE, 0)),
            // Ctrl+Pause is VK_CANCEL: Svelte stores Pause with Ctrl.
            (
                vec![VK_CANCEL, VK_CONTROL],
                KeyChord::new(VK_PAUSE, MOD_CTRL),
            ),
        ] {
            rig.events.borrow_mut().clear();
            rig.listen(true);
            rig.keyboard.hold(&held);
            rig.wait(POLL.as_millis() as u64 * 2);
            rig.keyboard.hold(&[]);
            assert_eq!(rig.picked(), Some(stored), "{held:?}");
            assert!(!rig.listening(), "the key ends the listening");
        }
        // Not while the window is inactive: the next key after the window is back counts.
        rig.events.borrow_mut().clear();
        rig.listen(true);
        rig.cx.deactivate_window();
        rig.keyboard.hold(&[VK_SNAPSHOT]);
        rig.wait(100);
        assert_eq!(rig.picked(), None);
        assert!(rig.listening());
    }

    #[gpui::test]
    fn a_recorder_that_does_not_listen_reads_no_key_state_and_draws_no_frame(
        cx: &mut TestAppContext,
    ) {
        let mut rig = rig(cx);
        // Keys while it does not listen: no read.
        rig.keyboard.hold(&[0x77]);
        keys(rig.cx, "f8 a");
        rig.keyboard.hold(&[]);
        rig.wait(10_000);
        assert_eq!(rig.keyboard.reads.get(), 0, "no read before the listening");
        assert_eq!(frames_asked(rig.cx), 0, "idle: no frame in 10 s");
        // While it listens, the timer reads PrintScreen, Scroll Lock and Pause and asks for
        // no frame.
        rig.listen(true);
        rig.wait(1_000);
        assert!(
            rig.keyboard.reads.get() > 0,
            "the timer reads while it listens"
        );
        assert_eq!(frames_asked(rig.cx), 0, "the timer asks for no frame");
        // Esc ends it: no read and no frame after it.
        keys(rig.cx, "escape");
        assert!(!rig.listening());
        rig.keyboard.reads.set(0);
        rig.wait(10_000);
        assert_eq!(rig.keyboard.reads.get(), 0, "no read after the listening");
        assert_eq!(frames_asked(rig.cx), 0, "no frame after the listening");
    }
}
