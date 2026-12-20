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
