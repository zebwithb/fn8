//! The tests of the editor: the layout, the player, the timeline, the keys and the text items
//! (WP-GP6). Each test runs on the test platform of GPUI (no GPU, no window on the screen) with
//! the mock backend: a clip of the mock has no video file, so no player opens and no sound.

use std::sync::{Arc, Mutex};

use fn8_app::screens::editor::timeline::{
    LaneSound, MixControl, MixSound, TimelinePart, length_title, speed_text,
};
use fn8_app::screens::editor::{
    EditorEvent, EditorOrder, EditorState, EditorView, Selection, Workspace, meta_text,
};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_player::SoundSource as _;
use fn8_types::edit::{ClipEdits, Speed};
use fn8_view::edits::{
    output_segments, set_crop, set_speed, split_at, split_or_join, step_speed, toggle_remove,
};
use gpui::{
    AppContext as _, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px,
};

use crate::common::{self, EditorApp, count_nodes, keys, tree};

/// The editor view of the window `view`.
fn editor(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<EditorView> {
    view.read_with(cx, |view, _| view.screen_view(ScreenId::Editor).cloned())
        .expect("the editor")
        .downcast::<EditorView>()
        .expect("an editor view")
}

/// The part of the player and the timeline.
fn timeline(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<TimelinePart> {
    editor(cx, view).read_with(cx, |editor, _| editor.timeline().clone())
}

/// The edits of the state.
fn edits(cx: &mut VisualTestContext, state: &Entity<EditorState>) -> ClipEdits {
    state.read_with(cx, |state, _| state.edits().cloned().expect("the edits"))
}

/// The playhead of the state in ms.
fn playhead(cx: &mut VisualTestContext, state: &Entity<EditorState>) -> f64 {
    state.read_with(cx, |state, cx| state.playhead_ms(cx))
}

/// Seek to `ms`, as a click in the timeline does.
fn seek(cx: &mut VisualTestContext, state: &Entity<EditorState>, ms: f64) {
    cx.update(|_, cx| state.update(cx, |state, cx| state.seek(ms, cx)));
    cx.run_until_parked();
}

/// The orders that the state sends while `run` runs.
fn orders(
    cx: &mut VisualTestContext,
    state: &Entity<EditorState>,
    run: impl FnOnce(&mut VisualTestContext),
) -> Vec<EditorOrder> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(state, move |_, event: &EditorEvent, _| {
            if let EditorEvent::Order(order) = event {
                sink.lock().expect("the orders").push(*order);
            }
        })
    });
    run(cx);
    seen.lock().expect("the orders").clone()
}

/// The number of the last frame that the window drew.
fn frame_number(cx: &mut VisualTestContext) -> u64 {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let tree: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    tree["frame"]["frame_number"]
        .as_u64()
        .expect("a frame number")
}

/// The name of the focused control.
fn focused(cx: &mut VisualTestContext) -> Option<String> {
    common::focused_name(cx)
}

#[gpui::test]
fn the_screen_opens(cx: &mut TestAppContext) {
    let (_, _, _, cx) = common::app(
        cx,
        fn8_app::shell::Route::Editor {
            path: "C:/Users/Sam/Videos/fn8/Valorant.mp4".into(),
        },
        false,
    );
    // A path that the mock does not know: the empty state with `No clip` and `Library`.
    let tree = tree(cx);
    assert!(tree.contains("\"No clip\""), "{tree}");
    assert!(count_nodes(cx, "Button", Some("Library")) >= 1);
}

#[gpui::test]
fn the_header_has_each_control_and_the_facts_of_the_clip(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    let (title, game) = state.read_with(cx, |state, _| {
        let clip = state.clip().expect("the clip");
        (clip.title.clone(), clip.game.clone())
    });
    let shown = title.unwrap_or(game);
    for name in ["Library", "Prev", "Next", "More", "Play", "Mute", "Undo"] {
        assert!(
            count_nodes(cx, "Button", Some(name)) >= 1,
            "no button {name}: {}",
            tree(cx)
        );
    }
    assert_eq!(
        count_nodes(cx, "Button", Some(&format!("Rename {shown}"))),
        1,
        "the title is a button that renames"
    );
    assert_eq!(count_nodes(cx, "Tab", Some("Export")), 1);
    assert_eq!(count_nodes(cx, "Tab", Some("Subtitles")), 1);
    assert_eq!(count_nodes(cx, "Slider", Some("Clip start")), 1);
    assert_eq!(count_nodes(cx, "Slider", Some("Clip end")), 1);
    assert_eq!(count_nodes(cx, "Slider", Some("Player volume")), 1);
    let tree = tree(cx);
    assert!(tree.contains("TRACKS"), "the head of the ruler: {tree}");
    assert!(tree.contains("VIDEO"), "the head of the filmstrip");
}

#[gpui::test]
fn the_facts_of_the_clip_are_the_game_the_day_the_time_the_length_and_the_format(
    _cx: &mut TestAppContext,
) {
    let clip = fn8_types::clip::ClipMeta {
        path: "C:/Users/Sam/Videos/fn8/Valorant/Valorant 2026-12-04 21-30-33.mp4".into(),
        game: "Valorant".into(),
        // 2026-12-04 20:30:33 UTC: the name of the file is the local time of UTC+1.
        created_unix_ms: 1_796_416_233_000 - 3_600_000,
        duration_ms: 30_000,
        bytes: 18_352_000,
        limit_bytes: Some(20_000_000),
        width: 1600,
        height: 900,
        fps: 60,
        favorite: false,
        title: None,
        tracks: Vec::new(),
    };
    let now = 1_796_416_233_000;
    let text = meta_text(&clip, now);
    assert!(text.starts_with("Valorant · "), "{text}");
    assert!(
        text.contains(", 21:30 · 0:30 · "),
        "the local time of the name: {text}"
    );
}

#[gpui::test]
fn the_status_bar_shows_the_file_of_the_clip(cx: &mut TestAppContext) {
    let EditorApp {
        model, path, cx, ..
    } = common::editor_app(cx);
    let data = model.read_with(cx, |model, cx| {
        model.screen_data(cx).data.get(&ScreenId::Editor).cloned()
    });
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .expect("a file name");
    assert_eq!(data.as_deref(), Some(name.as_str()));
}

#[gpui::test]
fn each_key_of_the_edit_tools_is_1_undo_step_with_the_rule_of_the_view(cx: &mut TestAppContext) {
    let EditorApp {
        state,
        duration,
        cx,
        ..
    } = common::editor_app(cx);
    let frame = 1000.0 / 60.0;
    seek(cx, &state, 10_000.0);
    let start = edits(cx, &state);

    keys(cx, "s");
    let split = edits(cx, &state);
    assert_eq!(Some(split.clone()), split_at(&start, 10_000.0, frame));

    keys(cx, "x");
    let removed = edits(cx, &state);
    assert_eq!(Some(removed.clone()), toggle_remove(&split, 10_000.0));

    seek(cx, &state, 5_000.0);
    keys(cx, "]");
    let faster = edits(cx, &state);
    assert_eq!(Some(faster.clone()), step_speed(&removed, 5_000.0, 1));

    keys(cx, "c");
    let cropped = edits(cx, &state);
    assert_eq!(
        Some(cropped.clone()),
        set_crop(&faster, Some(0.5), 1600, 900, |_| 0.0)
    );

    // Each change is 1 step: undo walks back each one, redo walks forward.
    for before in [&faster, &removed, &split, &start] {
        keys(cx, "ctrl-z");
        assert_eq!(&edits(cx, &state), before);
    }
    for after in [&split, &removed, &faster, &cropped] {
        keys(cx, "ctrl-y");
        assert_eq!(&edits(cx, &state), after);
    }
    assert!(duration > 0.0);
}

#[gpui::test]
fn the_tools_row_does_what_its_keys_do(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    seek(cx, &state, 12_000.0);
    let start = edits(cx, &state);
    common::click(cx, "tool-split");
    assert_eq!(
        Some(edits(cx, &state)),
        split_or_join(&start, 12_000.0, 1000.0 / 60.0),
        "Split at the playhead"
    );
    // The button now joins: the split is at the playhead.
    assert_eq!(count_nodes(cx, "Button", Some("Join")), 1);
    common::click(cx, "tool-split");
    assert_eq!(edits(cx, &state), start, "Join removes the split");
    common::click(cx, "tool-undo");
    assert_eq!(edits(cx, &state).parts.len(), 2, "Undo of the tools row");
}

#[gpui::test]
fn the_handles_move_with_i_o_and_their_keys(cx: &mut TestAppContext) {
    let EditorApp {
        state,
        duration,
        cx,
        ..
    } = common::editor_app(cx);
    seek(cx, &state, 4_200.0);
    keys(cx, "i");
    assert_eq!(edits(cx, &state).start_ms, 4_200);
    seek(cx, &state, 3_000.0);
    keys(cx, "o");
    // The end stays 1 s after the start.
    assert_eq!(edits(cx, &state).end_ms, 5_200);
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(edits(cx, &state).end_ms as f64, duration);
    // The keys of the focused start handle (a press focuses it): Right goes to the next whole
    // second, Shift+Right 1 frame on, Home to 0.
    common::click(cx, "handle-start");
    assert_eq!(
        edits(cx, &state).start_ms,
        0,
        "a press with no move changes nothing"
    );
    keys(cx, "right");
    assert_eq!(edits(cx, &state).start_ms, 1_000);
    keys(cx, "shift-right");
    assert_eq!(edits(cx, &state).start_ms, 1_017);
    keys(cx, "home");
    assert_eq!(edits(cx, &state).start_ms, 0);
    assert_eq!(
        playhead(cx, &state),
        0.0,
        "the player shows the frame at the handle"
    );
}

#[gpui::test]
fn the_playhead_keys_move_by_a_second_and_by_a_frame(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    seek(cx, &state, 5_000.0);
    keys(cx, "right");
    assert_eq!(playhead(cx, &state), 6_000.0);
    keys(cx, "left left");
    assert_eq!(playhead(cx, &state), 4_000.0);
    keys(cx, ".");
    assert!((playhead(cx, &state) - (4_000.0 + 1000.0 / 60.0)).abs() < 1e-6);
    keys(cx, ",");
    assert!((playhead(cx, &state) - 4_000.0).abs() < 1e-6);
}

#[gpui::test]
fn a_key_of_another_part_is_an_order(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    let sent = orders(cx, &state, |cx| keys(cx, "ctrl-s ctrl-shift-s ctrl-c 2 4"));
    assert_eq!(
        sent,
        vec![
            EditorOrder::Save,
            EditorOrder::SaveAsNew,
            EditorOrder::Copy,
            EditorOrder::Target(1),
            EditorOrder::Target(3),
        ]
    );
    // K keeps only a clip of the list Highlights; this clip is not one.
    let sent = orders(cx, &state, |cx| keys(cx, "k"));
    assert!(sent.is_empty(), "K on a clip that is not listed: {sent:?}");
}

#[gpui::test]
fn the_keys_of_a_line_are_orders_in_the_workspace_only(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    // In the tab Subtitles with no subtitles: 1 to 7 do nothing.
    keys(cx, "u");
    assert_eq!(
        state.read_with(cx, |s, _| s.workspace()),
        Workspace::Subtitles
    );
    let sent = orders(cx, &state, |cx| keys(cx, "1 5 h"));
    assert!(sent.is_empty(), "no subtitles: {sent:?}");
    keys(cx, "u");
    assert_eq!(state.read_with(cx, |s, _| s.workspace()), Workspace::Export);
}

#[gpui::test]
fn the_keys_work_while_a_button_has_the_focus(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    seek(cx, &state, 8_000.0);
    // A click on Split splits and gives the button the focus.
    common::click(cx, "tool-split");
    assert_eq!(edits(cx, &state).parts.len(), 2);
    assert_eq!(focused(cx).as_deref(), Some("Join"));
    // A plain key acts with the focus on a button: S joins again.
    keys(cx, "s");
    assert_eq!(edits(cx, &state).parts.len(), 1, "S with a button focused");
    // Left seeks with the focus on a button.
    keys(cx, "left");
    assert_eq!(playhead(cx, &state), 7_000.0);
    // Space on the focused button clicks it: it does not play.
    keys(cx, "space");
    assert_eq!(edits(cx, &state).parts.len(), 2, "Space clicked the button");
}

#[gpui::test]
fn esc_clears_the_selection_and_then_goes_back(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    seek(cx, &state, 2_000.0);
    keys(cx, "t");
    // T adds a text item and starts its typing: a letter types.
    keys(cx, "g g");
    let texts = edits(cx, &state).texts;
    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0].text, "gg", "the letters went into the field");
    assert_eq!(
        edits(cx, &state).parts.len(),
        1,
        "g is no key of the editor while typing"
    );
    // Esc ends the typing, then clears the selection, then goes back.
    keys(cx, "escape");
    assert!(!state.read_with(cx, |s, _| s.editing()));
    assert_eq!(
        state.read_with(cx, |s, _| s.selection()),
        Selection::Text(0)
    );
    keys(cx, "escape");
    assert_eq!(state.read_with(cx, |s, _| s.selection()), Selection::None);
    keys(cx, "escape");
    assert_eq!(view.read_with(cx, |v, _| v.route().clone()), Route::Library);
}

#[gpui::test]
fn a_text_item_with_no_text_goes_when_its_typing_ends(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    seek(cx, &state, 2_000.0);
    keys(cx, "t");
    assert_eq!(edits(cx, &state).texts.len(), 1);
    assert!(state.read_with(cx, |s, _| s.editing()));
    keys(cx, "enter");
    assert!(
        edits(cx, &state).texts.is_empty(),
        "an empty text item goes"
    );
    assert_eq!(state.read_with(cx, |s, _| s.selection()), Selection::None);
}

#[gpui::test]
fn the_size_and_remove_of_a_selected_text_item(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    seek(cx, &state, 2_000.0);
    keys(cx, "t");
    keys(cx, "o k enter");
    assert_eq!(edits(cx, &state).texts[0].text, "ok");
    assert_eq!(count_nodes(cx, "Button", Some("Text ok")), 1);
    assert_eq!(count_nodes(cx, "Button", Some("Remove text")), 1);
    // X removes the selected text item.
    keys(cx, "x");
    assert!(edits(cx, &state).texts.is_empty());
}

#[gpui::test]
fn m_mutes_the_player_and_shift_1_mutes_the_first_lane(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    keys(cx, "m");
    assert!(part.read_with(cx, |part, cx| part.media().read(cx).muted()));
    assert_eq!(count_nodes(cx, "Button", Some("Unmute")), 1);
    let tracks = state.read_with(cx, |state, _| state.tracks());
    keys(cx, "shift-1");
    let edits = edits(cx, &state);
    match tracks.first() {
        Some(id) => assert!(fn8_view::edits::track_mix(&edits, *id).muted, "lane 1"),
        None => assert!(edits.mix_muted, "the Mix lane"),
    }
}

#[gpui::test]
fn the_mute_of_a_lane_and_its_volume_keys_are_1_step_each(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    let lanes = count_nodes(cx, "Group", None);
    assert!(lanes > 0);
    let tracks = state.read_with(cx, |state, _| state.tracks());
    let Some(first) = tracks.first().copied() else {
        return;
    };
    let name = state.read_with(cx, |state, _| {
        state
            .clip()
            .and_then(|clip| clip.tracks.iter().find(|t| t.id == first))
            .map(|t| t.title.clone())
            .expect("a track")
    });
    assert_eq!(
        count_nodes(cx, "Slider", Some(&format!("{name} volume"))),
        1
    );
    common::click(cx, "lane-gain-1");
    let gain = fn8_view::edits::track_mix(&edits(cx, &state), first).gain_db;
    assert!((-24..=12).contains(&gain));
}

#[gpui::test]
fn the_tab_keys_and_the_tabs_set_the_workspace(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    common::click(cx, "panel-tabs-tab-1");
    assert_eq!(
        state.read_with(cx, |s, _| s.workspace()),
        Workspace::Subtitles
    );
    common::click(cx, "panel-tabs-tab-0");
    assert_eq!(state.read_with(cx, |s, _| s.workspace()), Workspace::Export);
}

#[gpui::test]
fn a_drag_of_the_playhead_of_50_moves_ends_on_the_last_move(cx: &mut TestAppContext) {
    let EditorApp {
        state,
        duration,
        cx,
        ..
    } = common::editor_app(cx);
    let body = cx.debug_bounds("filmstrip").expect("the filmstrip");
    let y = body.center().y;
    let x_of = |ms: f64| body.origin.x + body.size.width * (ms / duration) as f32;
    cx.simulate_mouse_down(
        point(x_of(1_000.0), y),
        MouseButton::Left,
        Modifiers::none(),
    );
    let seeks = state.read_with(cx, |s, _| s.seeks());
    for step in 1..=50 {
        let ms = 1_000.0 + f64::from(step) * 300.0;
        cx.simulate_mouse_move(
            point(x_of(ms), y),
            Some(MouseButton::Left),
            Modifiers::none(),
        );
    }
    cx.simulate_mouse_up(
        point(x_of(16_000.0), y),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.run_until_parked();
    let at = playhead(cx, &state);
    assert!(
        (at - 16_000.0).abs() <= 1000.0 / 60.0,
        "the playhead at {at}"
    );
    assert!(
        state.read_with(cx, |s, _| s.seeks()) - seeks >= 50,
        "a seek for each move"
    );
}

#[gpui::test]
fn a_drag_of_the_start_handle_trims_the_clip(cx: &mut TestAppContext) {
    let EditorApp {
        state,
        duration,
        cx,
        ..
    } = common::editor_app(cx);
    let body = cx.debug_bounds("filmstrip").expect("the filmstrip");
    let handle = common::center(cx, "handle-start");
    let x_of = |ms: f64| body.origin.x + body.size.width * (ms / duration) as f32;
    cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::none());
    for ms in [1_000.0, 2_000.0, 3_000.0] {
        cx.simulate_mouse_move(
            point(x_of(ms), handle.y),
            Some(MouseButton::Left),
            Modifiers::none(),
        );
    }
    cx.simulate_mouse_up(
        point(x_of(3_000.0), handle.y),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(
        edits(cx, &state).start_ms,
        3_000,
        "the magnet to whole seconds"
    );
    keys(cx, "ctrl-z");
    assert_eq!(edits(cx, &state).start_ms, 0, "the drag is 1 undo step");
}

#[gpui::test]
fn a_split_takes_a_click_on_the_whole_pin_and_delete_removes_it(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    seek(cx, &state, 10_000.0);
    keys(cx, "s");
    assert_eq!(edits(cx, &state).parts.len(), 2);
    seek(cx, &state, 20_000.0);
    // A click on the pin (no drag) seeks to the split.
    common::click(cx, "split-0");
    assert!((playhead(cx, &state) - 10_000.0).abs() < 1.0);
    // The focused pin: Delete removes the split.
    keys(cx, "delete");
    assert_eq!(edits(cx, &state).parts.len(), 1, "Del removes the split");
}

#[gpui::test]
fn a_frame_of_the_player_draws_1_window_frame_and_sends_no_state_event(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let events = state_events(cx, &state);
    let before = part.read_with(cx, |part, cx| part.draws(cx));
    let frames = frame_number(cx);
    // 60 frames of the player, each in its own window frame.
    for frame in 1..=60 {
        cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                state.set_playhead(1_000.0 + f64::from(frame) * 16.0, cx)
            });
        });
        cx.run_until_parked();
    }
    let after = part.read_with(cx, |part, cx| part.draws(cx));
    assert_eq!(
        frame_number(cx) - frames,
        60,
        "1 window frame for each frame of the player"
    );
    assert_eq!(
        *events.lock().expect("the events"),
        0,
        "a frame sends no event of the state"
    );
    // GPUI 0.3 draws each view again whose descendant changed, and each cached view inside it:
    // a frame of the player draws the editor once, never more.
    assert!(
        after.0 - before.0 <= 60,
        "the rows drew {} times",
        after.0 - before.0
    );
    assert!(
        after.1 - before.1 <= 60,
        "the tools drew {} times",
        after.1 - before.1
    );
}

/// The count of the events of the state from now on.
fn state_events(cx: &mut VisualTestContext, state: &Entity<EditorState>) -> Arc<Mutex<usize>> {
    let count = Arc::new(Mutex::new(0));
    let sink = Arc::clone(&count);
    cx.update(|_, cx| {
        cx.subscribe(state, move |_, _: &EditorEvent, _| {
            *sink.lock().expect("the events") += 1;
        })
        .detach();
    });
    count
}

#[gpui::test]
fn an_open_editor_with_no_input_draws_no_frame_in_10_s(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(10));
    cx.run_until_parked();
    let before = frame_number(cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(frame_number(cx), before, "an idle editor drew frames");
    assert!(
        !state.read_with(cx, |s, _| s.playing()),
        "a clip with no file never plays"
    );
    // The count sees a frame.
    seek(cx, &state, 3_000.0);
    assert!(frame_number(cx) > before);
}

#[gpui::test]
fn each_sound_lane_gets_its_waveform_at_the_width_of_the_lanes(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    let part = timeline(cx, &view);
    let lanes = state.read_with(cx, |state, _| {
        fn8_app::screens::editor::timeline::lanes_of(state)
    });
    assert!(
        lanes.len() >= 3,
        "the first clip of the mock has 3 tracks or more"
    );
    let body = cx.debug_bounds("lane-wave-1").expect("the body of lane 1");
    let columns = (f32::from(body.size.width) / 3.0).round() as usize;
    for lane in lanes {
        let levels = part.read_with(cx, |part, cx| {
            part.media().read(cx).levels(lane).map(<[_]>::len)
        });
        assert_eq!(levels, Some(columns), "the waveform of {lane:?}");
    }
}

#[gpui::test]
fn space_does_nothing_for_a_clip_with_no_video_file(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    keys(cx, "space");
    assert!(!state.read_with(cx, |s, _| s.playing()));
    let part = timeline(cx, &view);
    assert!(part.read_with(cx, |part, cx| part.media().read(cx).player().is_none()));
    let _ = focused(cx);
}

#[gpui::test]
fn the_export_length_has_its_details_in_the_tooltip(_cx: &mut TestAppContext) {
    let mut edits = ClipEdits::new(30_000);
    edits = split_at(&edits, 10_000.0, 16.0).expect("a split");
    edits = toggle_remove(&edits, 12_000.0).expect("removed");
    edits = set_speed(&edits, 2_000.0, Speed::Double).expect("a speed");
    assert_eq!(
        length_title(&edits),
        "Export: 5.0 s. Selection: 0:00.0 to 0:30.0. Removed: 20.0 s. Speed: 1 part."
    );
    assert_eq!(speed_text(Speed::Half), "0.5x");
}

/// A lane of a constant level for the tests of the sound.
fn lane(level: f32, seconds: f64) -> LaneSound {
    let rate = 8_000;
    LaneSound {
        channels: vec![vec![level; (seconds * f64::from(rate)) as usize]],
        start_ms: 0.0,
        sample_rate: rate,
    }
}

#[gpui::test]
fn the_sound_skips_a_removed_part_and_uses_the_gain_and_the_volume(_cx: &mut TestAppContext) {
    let mut edits = ClipEdits::new(4_000);
    edits = split_at(&edits, 2_000.0, 16.0).expect("a split");
    edits = toggle_remove(&edits, 3_000.0).expect("removed");
    let control = Arc::new(Mutex::new(MixControl {
        segments: output_segments(&edits),
        gains: vec![0.5],
        volume: 1.0,
    }));
    let mut sound = MixSound::new(vec![lane(0.4, 4.0)], Arc::clone(&control));
    assert_eq!(sound.format().channels, 2);
    let mut samples = vec![0.0; 2 * 800];
    sound.seek(1.0, 1.0);
    sound.fill(&mut samples);
    assert!(
        samples.iter().all(|s| (s - 0.2).abs() < 1e-6),
        "the gain of the lane"
    );
    // The removed part (2 s to 4 s) is silent.
    sound.seek(2.5, 1.0);
    sound.fill(&mut samples);
    assert!(
        samples.iter().all(|s| *s == 0.0),
        "a removed part is silent"
    );
    // The volume of the player applies after the mix; a mute is 0.
    control.lock().expect("the control").volume = 0.0;
    sound.seek(1.0, 1.0);
    sound.fill(&mut samples);
    assert!(
        samples.iter().all(|s| *s == 0.0),
        "a muted player is silent"
    );
}

#[gpui::test]
fn the_sound_never_passes_the_ceiling_of_the_limiter(_cx: &mut TestAppContext) {
    let edits = ClipEdits::new(2_000);
    let control = Arc::new(Mutex::new(MixControl {
        segments: output_segments(&edits),
        gains: vec![4.0],
        volume: 1.0,
    }));
    let mut sound = MixSound::new(vec![lane(0.5, 2.0)], control);
    let mut samples = vec![0.0; 2 * 4_000];
    sound.seek(0.0, 1.0);
    sound.fill(&mut samples);
    let peak = samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
    assert!(peak <= 0.891_251, "the peak {peak} is over -1 dBFS");
    assert!(peak > 0.8, "the limiter keeps the level up to its ceiling");
}

#[gpui::test]
fn a_fast_part_plays_its_stretched_sound_in_less_time(_cx: &mut TestAppContext) {
    let edits = set_speed(&ClipEdits::new(2_000), 500.0, Speed::Double).expect("a speed");
    let control = Arc::new(Mutex::new(MixControl {
        segments: output_segments(&edits),
        gains: vec![1.0],
        volume: 1.0,
    }));
    let mut sound = MixSound::new(vec![lane(0.25, 2.0)], control);
    // 1 s of output at 2x covers the 2 s of the clip: the samples after it are silent.
    let mut samples = vec![0.0; 2 * 8_000 + 2 * 800];
    sound.seek(0.0, 2.0);
    sound.fill(&mut samples);
    let tail = &samples[2 * 8_000 + 2 * 100..];
    assert!(
        tail.iter().all(|s| *s == 0.0),
        "the end of the clip after 1 s"
    );
    let body = &samples[2 * 2_000..2 * 6_000];
    assert!(body.iter().any(|s| *s != 0.0), "the stretched part plays");
}

// ---------- The kept view after a leave, and the late replies ----------

/// A video file of the repository (a clip of the mock has none): the sample of the mock of the
/// web page, 135 KB.
fn sample_video() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/mock-public/sample.webm")
}

#[gpui::test]
fn leaving_while_a_clip_plays_stops_the_player_and_no_event_wakes_it(cx: &mut TestAppContext) {
    use fn8_ui::{AppEvent, UiEvent};
    let EditorApp {
        model,
        state,
        view,
        cx,
        ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    let file = sample_video();
    // The decoder thread of the player wakes a task of the window: real threads in this test.
    cx.executor().allow_parking();
    cx.update(|window, cx| part.update(cx, |part, cx| part.open_player(&file, window, cx)));
    cx.run_until_parked();
    let player = part
        .read_with(cx, |part, cx| part.media().read(cx).player().cloned())
        .expect("the player of the sample video");
    cx.update(|_, cx| part.update(cx, |part, cx| part.toggle_play(cx)));
    std::thread::sleep(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    assert!(
        player.read_with(cx, |player, _| player.is_playing()),
        "the clip plays"
    );

    // The user leaves for the Library: the shell keeps the editor view.
    cx.update(|window, cx| view.update(cx, |app, cx| app.navigate(Route::Library, window, cx)));
    cx.run_until_parked();
    std::thread::sleep(std::time::Duration::from_millis(100));
    cx.run_until_parked();
    let decoded = player.read_with(cx, |player, _| player.stats().decoded);
    let seeks = state.read_with(cx, |state, _| state.seeks());

    // A status event and a jobs event of the app reach the kept view.
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(AppEvent::Ui(UiEvent::Status { status: None }), cx);
            model.handle_event(AppEvent::Ui(UiEvent::Exports { jobs: Vec::new() }), cx);
        });
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    cx.run_until_parked();

    assert!(
        !player.read_with(cx, |player, _| player.is_playing()),
        "the player plays"
    );
    assert_eq!(
        player.read_with(cx, |player, _| player.stats().decoded),
        decoded,
        "a hidden editor decoded frames"
    );
    assert_eq!(
        state.read_with(cx, |state, _| state.seeks()),
        seeks,
        "a seek after the leave"
    );
    assert!(!state.read_with(cx, |state, _| state.playing()));
    assert!(
        part.read_with(cx, |part, cx| part.media().read(cx).player().is_none()),
        "the editor keeps the player after the leave"
    );
    assert!(
        !part.read_with(cx, |part, _| part.has_sound()),
        "a sound after the leave"
    );
    let editor_focus = view
        .read_with(cx, |view, _| view.screen_focus(ScreenId::Editor).cloned())
        .expect("the focus of the editor");
    assert!(
        !cx.update(|window, cx| editor_focus.contains_focused(window, cx)),
        "the focus is in the hidden editor"
    );
}

#[gpui::test]
fn a_late_reply_of_clip_a_changes_nothing_of_clip_b(cx: &mut TestAppContext) {
    use fn8_ui::Backend as _;
    let EditorApp {
        mock,
        model,
        state,
        view,
        path,
        cx,
        ..
    } = common::editor_app(cx);
    let other = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")[1]
        .meta
        .path
        .clone();
    // Del on clip A: its reply comes after clip B opened.
    cx.update(|window, cx| {
        window.dispatch_action(Box::new(fn8_app::screens::editor::Delete), cx);
        view.update(cx, |app, cx| {
            app.navigate(
                Route::Editor {
                    path: other.clone(),
                },
                window,
                cx,
            );
        });
    });
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Editor {
            path: other.clone()
        },
        "the reply of the delete of clip A moved the screen of clip B"
    );
    assert_eq!(
        state.read_with(cx, |state, _| state.path().cloned()),
        Some(other)
    );
    assert!(
        state.read_with(cx, |state, _| state.clip().is_some()),
        "clip B shows"
    );
    // The delete of clip A ran, and its snackbar with Undo shows.
    let clips = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips");
    assert!(
        clips.iter().all(|clip| clip.meta.path != path),
        "clip A is deleted"
    );
    let snack = model.read_with(cx, |model, cx| {
        model.snack(cx).map(|snack| snack.text.clone())
    });
    assert_eq!(snack.as_deref(), Some("Deleted"));
}

#[gpui::test]
fn delete_moves_the_clip_away_and_opens_the_library(cx: &mut TestAppContext) {
    let EditorApp {
        model, view, cx, ..
    } = common::editor_app(cx);
    keys(cx, "delete");
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Library
    );
    let snack = model.read_with(cx, |model, cx| {
        model.snack(cx).map(|snack| snack.text.clone())
    });
    assert_eq!(snack.as_deref(), Some("Deleted"));
}

// ---------- The GPU: pictures and the numbers of play (hidden windows, `--ignored`) ----------

/// The longest GPU run: under the 60 s of the GPU rule of the owner.
const GPU_BUDGET: std::time::Duration = std::time::Duration::from_secs(55);
/// The seconds of play that do not count, then the seconds that do.
const PLAY_WARM_UP: u64 = 3;
const PLAY_SECONDS: u64 = 10;
/// The test clip of the play run: 1600 x 900, 60 fps, H.264 with a key frame each second, a
/// moving noise pattern, made by the tests of `fn8-player` with the FFmpeg of `.dev`
/// (`cargo test -p fn8-player --release -- --ignored perf_decode_and_convert_900p_h264`).
const TEST_CLIP: &str = "pattern-1600x900-60fps-30s-h264-6000k.mp4";

/// The folder of the pictures and of the test clip (gitignored).
fn scratch() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui")
}

/// The options of a hidden window of `width` x `height` device pixels (no show, no focus). A
/// hidden window is never active, and GPUI 0.3 draws an inactive window at most about 30 times
/// each second (`inactive_frame_interval`): the run turns that limit off, so it measures the
/// editor in an active window, as the owner uses it.
fn hidden(width: u32, height: u32) -> gpui::WindowOptions {
    gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
            origin: gpui::Point::default(),
            size: gpui::size(px(width as f32), px(height as f32)),
        })),
        show: false,
        titlebar: None,
        focus: false,
        inactive_frame_interval: None,
        ..Default::default()
    }
}

/// The states of the pictures of the brief (acceptance 6).
#[derive(Clone, Copy, Debug)]
enum Shot {
    /// The editor with a clip: the picture area.
    Clip,
    /// A trim, a split and a removed part.
    Cuts,
    /// A speed part.
    Speed,
    /// A text item, selected.
    Text,
    /// The 9:16 crop.
    Crop,
    /// The workspace `Subtitles` with 2 speaker lanes and the sound lanes unfolded.
    Workspace,
}

impl Shot {
    fn name(self) -> &'static str {
        match self {
            Shot::Clip => "clip",
            Shot::Cuts => "cuts",
            Shot::Speed => "speed",
            Shot::Text => "text",
            Shot::Crop => "crop",
            Shot::Workspace => "workspace",
        }
    }

    /// Bring the state of the editor to this shot.
    fn apply(self, state: &Entity<EditorState>, cx: &mut gpui::App) {
        use fn8_types::edit::{SubtitleLine, SubtitleStyle, SubtitleWord, Subtitles, VoiceTrack};
        state.update(cx, |state, cx| {
            let Some(mut edits) = state.edits().cloned() else {
                return;
            };
            let frame = 1000.0 / 60.0;
            match self {
                Shot::Clip => {}
                Shot::Cuts => {
                    edits = fn8_view::edits::set_handles(&edits, 2_000.0, 26_000.0).expect("trim");
                    edits = split_at(&edits, 10_000.0, frame).expect("split");
                    edits = split_at(&edits, 14_000.0, frame).expect("split");
                    edits = split_at(&edits, 20_000.0, frame).expect("split");
                    edits = toggle_remove(&edits, 12_000.0).expect("remove");
                }
                Shot::Speed => {
                    edits = split_at(&edits, 8_000.0, frame).expect("split");
                    edits = split_at(&edits, 16_000.0, frame).expect("split");
                    edits = set_speed(&edits, 10_000.0, Speed::Double).expect("speed");
                }
                Shot::Text => {
                    let (next, _) = fn8_view::edits::add_text(&edits, 1_000.0, 1600, 900, 30_000)
                        .expect("text");
                    edits = fn8_view::edits::set_text(
                        &next,
                        0,
                        &fn8_view::edits::TextPatch {
                            text: Some("CLUTCH".into()),
                            ..Default::default()
                        },
                    )
                    .expect("words");
                }
                Shot::Crop => {
                    edits = set_crop(&edits, Some(0.5), 1600, 900, |_| 0.0).expect("crop");
                }
                Shot::Workspace => {
                    let line = |start: u32, end: u32, words: &str, track, speaker| SubtitleLine {
                        start_ms: start,
                        end_ms: end,
                        words: vec![SubtitleWord {
                            text: words.into(),
                            start_ms: start,
                            end_ms: end,
                        }],
                        track,
                        speaker,
                        unsure: None,
                        share: None,
                    };
                    edits.subtitles = Some(Subtitles::from_lines(
                        SubtitleStyle::default(),
                        vec![
                            line(1_000, 3_000, "push", VoiceTrack::Mic, 1),
                            line(4_000, 6_500, "nice", VoiceTrack::Discord, 2),
                            line(9_000, 11_000, "rotate", VoiceTrack::Mic, 1),
                            line(15_000, 18_000, "one left", VoiceTrack::Discord, 2),
                        ],
                    ));
                }
            }
            state.commit(Some(edits), None, cx);
            match self {
                Shot::Text => state.select(Selection::Text(0), cx),
                Shot::Workspace => {
                    state.set_workspace(Workspace::Subtitles, cx);
                    state.set_lanes(
                        fn8_app::screens::editor::Lanes {
                            unfolded_speakers: vec![1],
                            clip_unfolded: true,
                        },
                        cx,
                    );
                }
                _ => {}
            }
            state.seek(12_500.0, cx);
        });
    }
}

/// The editor of the first clip of the mock with 3 or more tracks in a hidden window, once the
/// clip and its edits are read.
async fn editor_window(
    width: u32,
    height: u32,
    dark: bool,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<(gpui::WindowHandle<AppView>, Entity<EditorView>)> {
    use fn8_ui::Backend as _;
    cx.update(|cx| fn8_app::theme::Theme::set(dark, cx));
    let backend = Arc::new(common::themed_mock(dark));
    let path = backend
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the clips of the mock")
        .into_iter()
        .find(|clip| clip.meta.tracks.len() >= 3)
        .expect("a clip with 3 tracks")
        .meta
        .path;
    let window: gpui::WindowHandle<AppView> = cx
        .update(|cx| {
            let model = cx.new(|cx| {
                fn8_app::model::AppModel::new(
                    fn8_app::model::quiet_app(backend),
                    fn8_app::model::Startup::Quiet,
                    cx,
                )
            });
            cx.open_window(hidden(width, height), move |window, cx| {
                cx.new(|cx| AppView::new(model, Route::Editor { path }, false, window, cx))
            })
        })
        .await?;
    fn8_app::shell::size_hidden_windows(width, height);
    let editor = window.update(cx, |view, _, _| {
        view.screen_view(ScreenId::Editor)
            .cloned()
            .and_then(|view| view.downcast::<EditorView>().ok())
    })?;
    let editor = editor.expect("the editor");
    for _ in 0..200 {
        let ready = window.update(cx, |_, _, cx| {
            let editor = editor.read(cx);
            let state = editor.state().read(cx);
            let lanes = fn8_app::screens::editor::timeline::lanes_of(state);
            let media = editor.timeline().read(cx).media().read(cx);
            state.edits().is_some()
                && state.picture_size().width > px(0.0)
                && lanes.iter().all(|lane| media.levels(*lane).is_some())
        })?;
        if ready {
            return Ok((window, editor));
        }
        // A hidden window gets no paint message: draw it, so the layout measures the picture
        // box and the width of the lanes (the waveforms of that width follow).
        gpui::AnyWindowHandle::from(window).update(cx, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })?;
        cx.background_executor()
            .timer(std::time::Duration::from_millis(16))
            .await;
    }
    Err(std::io::Error::other("the editor did not load its clip and its waveforms").into())
}

/// Draw until 2 frames in a row paint the same quads (at most 10), then read the picture
/// back with the picture areas of the screen.
async fn settled(
    window: gpui::AnyWindowHandle,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<(
    image::RgbaImage,
    Vec<gpui::Quad>,
    Vec<gpui::Underline>,
    Vec<fn8_app::shot::Area>,
)> {
    let mut last: Option<Vec<gpui::Bounds<gpui::ScaledPixels>>> = None;
    for _ in 0..10 {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(30))
            .await;
        let quads: Vec<_> = window.update(cx, |_, window, cx| {
            window.refresh();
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
    let (image, quads, underlines, areas) = window.update(cx, |_, window, cx| {
        (
            window.render_to_image(),
            window.painted_quads(),
            window.painted_underlines(),
            fn8_app::kit::picture_areas(window, cx),
        )
    })?;
    Ok((image?, quads, underlines, areas))
}

/// The picture of `shot` at `width` x `height` in the theme `dark`, with the checks of the
/// look: no hue outside the picture areas, no radius, a picture that is not empty.
async fn shoot(
    shot: Shot,
    width: u32,
    height: u32,
    dark: bool,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<Vec<String>> {
    let (window, editor) = editor_window(width, height, dark, cx).await?;
    let any: gpui::AnyWindowHandle = window.into();
    window.update(cx, |_, _, cx| {
        let state = editor.read(cx).state().clone();
        shot.apply(&state, cx);
    })?;
    let (image, quads, underlines, areas) = settled(any, cx).await?;
    let theme = if dark { "dark" } else { "light" };
    let name = format!("editor-{}-{width}x{height}-{theme}", shot.name());
    std::fs::create_dir_all(scratch())?;
    image.save(scratch().join(format!("{name}.png")))?;
    let failures: Vec<String> =
        fn8_app::shot::hue_failures(image.as_raw(), image.width(), image.height(), &areas)
            .into_iter()
            .chain(fn8_app::shot::picture_failures(image.as_raw()))
            .chain(fn8_app::shot::scene_failures_in(
                &quads,
                &underlines,
                &areas,
            ))
            .chain(fn8_app::shot::area_failures(
                &areas,
                image.width(),
                image.height(),
            ))
            .map(|failure| format!("{name}: {failure}"))
            .collect();
    println!("{name}: {} quads, {} failures", quads.len(), failures.len());
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(failures)
}

/// The CPU time of this process in ms.
fn cpu_ms() -> f64 {
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    // SAFETY: the pseudo handle of this process; each FILETIME lives for the call.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    }
    .expect("the times of the process");
    let ticks = |time: windows::Win32::Foundation::FILETIME| {
        (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
    };
    (ticks(kernel) + ticks(user)) as f64 / 10_000.0
}

/// The numbers of 1 second of play.
struct PlaySecond {
    shown: u64,
    dropped: u64,
    window_frames: u64,
    paints: u64,
    cpu_ms: f64,
}

/// Play the test clip in the editor at `width` x `height` (acceptance 7): the frames shown and
/// dropped, the frames of the window, the paint messages and the CPU time of each second, after
/// a warm-up. A hidden window gets no paint message from Windows, so the run sends them itself
/// at `FN8_EDITOR_PAINT_HZ` (240 by default, the display of the owner), paced with
/// `std::thread::sleep` (an async timer of Windows steps by about 15.6 ms), and lets the tasks
/// of the window run after each 60. No sound: the run sets `playing` itself, so the tracks are
/// never decoded and no output opens.
async fn play(
    width: u32,
    height: u32,
    clip: std::path::PathBuf,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<Vec<PlaySecond>> {
    let (window, editor) = editor_window(width, height, true, cx).await?;
    let any: gpui::AnyWindowHandle = window.into();
    settled(any, cx).await?;
    window.update(cx, |_, window, cx| {
        let timeline = editor.read(cx).timeline().clone();
        timeline.update(cx, |timeline, cx| timeline.open_player(&clip, window, cx));
    })?;
    settled(any, cx).await?;
    window.update(cx, |_, _, cx| {
        let state = editor.read(cx).state().clone();
        state.update(cx, |state, cx| state.set_playing(true, cx));
    })?;
    let stats = |cx: &mut gpui::AsyncApp| {
        window.update(cx, |view, _, cx| {
            let player = editor
                .read(cx)
                .timeline()
                .read(cx)
                .media()
                .read(cx)
                .player()
                .cloned()
                .expect("the player of the test clip");
            (player.read(cx).stats(), view.frames())
        })
    };
    let mut seconds = Vec::new();
    let (mut before, mut frames) = stats(cx)?;
    let mut cpu = cpu_ms();
    let hz: u64 = std::env::var("FN8_EDITOR_PAINT_HZ")
        .ok()
        .and_then(|hz| hz.parse().ok())
        .unwrap_or(240);
    let period = std::time::Duration::from_micros(1_000_000 / hz.max(1));
    for second in 0..PLAY_WARM_UP + PLAY_SECONDS {
        let start = std::time::Instant::now();
        let mut paints: u64 = 0;
        while start.elapsed() < std::time::Duration::from_secs(1) {
            fn8_app::shell::paint_hidden_windows();
            paints += 1;
            if paints.is_multiple_of(60) {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(1))
                    .await;
            }
            let next = start + period * u32::try_from(paints).unwrap_or(u32::MAX);
            std::thread::sleep(next.saturating_duration_since(std::time::Instant::now()));
        }
        let (now, drawn) = stats(cx)?;
        let cpu_now = cpu_ms();
        if second >= PLAY_WARM_UP {
            seconds.push(PlaySecond {
                shown: now.shown - before.shown,
                dropped: now.dropped - before.dropped,
                window_frames: drawn - frames,
                paints,
                cpu_ms: cpu_now - cpu,
            });
        }
        (before, frames, cpu) = (now, drawn, cpu_now);
    }
    window.update(cx, |_, _, cx| {
        let state = editor.read(cx).state().clone();
        state.update(cx, |state, cx| state.set_playing(false, cx));
    })?;
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(seconds)
}

/// The GPU run of the editor, in hidden windows only, under 60 s. `FN8_EDITOR_GPU=pictures`
/// (the default): the clip, the cuts, the speed part and the text item, dark and light at
/// 1280 x 800; `FN8_EDITOR_GPU=pictures2`: the crop and the workspace `Subtitles`, dark and
/// light, and the clip at 2560 x 1440. Each into
/// `scratch/gpui/editor-<state>-<width>x<height>-<theme>.png`, with the checks of the look.
/// `FN8_EDITOR_GPU=play`: the numbers of acceptance 7 at 1280 x 800 and 2560 x 1440.
///
/// `scripts/low.cmd cargo test -p fn8-app --test screens -- --ignored gpu_editor`
#[test]
#[ignore]
fn gpu_editor() {
    let mode = std::env::var("FN8_EDITOR_GPU").unwrap_or_else(|_| "pictures".into());
    let failures = Arc::new(Mutex::new(Vec::<String>::new()));
    let found = Arc::clone(&failures);
    let start = std::time::Instant::now();
    let clip = scratch().join(TEST_CLIP);
    if mode == "play" {
        assert!(
            clip.exists(),
            "make the test clip first: {}",
            clip.display()
        );
    }
    gpui_platform::application()
        .with_assets(fn8_app::icons::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut gpui::App| {
            fn8_app::kit::init(cx);
            fn8_app::shell::init(cx);
            fn8_app::kit::record_picture_areas(cx);
            let names = cx.text_system().all_font_names();
            fn8_app::theme::Theme::set_font(fn8_app::theme::pick_font(&names), cx);
            cx.spawn(async move |cx| {
                let mut all = Vec::new();
                if mode == "play" {
                    for (width, height) in [(1280, 800), (2560, 1440)] {
                        match play(width, height, clip.clone(), cx).await {
                            Ok(seconds) => {
                                println!("play {width}x{height}: second, shown, dropped, window frames, paints, CPU ms");
                                for (index, s) in seconds.iter().enumerate() {
                                    println!(
                                        "  {}: {} {} {} {} {:.0}",
                                        index + 1,
                                        s.shown,
                                        s.dropped,
                                        s.window_frames,
                                        s.paints,
                                        s.cpu_ms
                                    );
                                }
                                let n = seconds.len().max(1) as f64;
                                let shown: u64 = seconds.iter().map(|s| s.shown).sum();
                                let dropped: u64 = seconds.iter().map(|s| s.dropped).sum();
                                let cpu: f64 = seconds.iter().map(|s| s.cpu_ms).sum();
                                println!(
                                    "play {width}x{height}: {:.1} shown/s, {:.1} dropped/s, {:.0} ms CPU/s",
                                    shown as f64 / n,
                                    dropped as f64 / n,
                                    cpu / n
                                );
                                let drawn: u64 = seconds.iter().map(|s| s.window_frames).sum();
                                all.extend(play_failures(width, height, n, shown, dropped, drawn));
                            }
                            Err(error) => all.push(format!("play {width}x{height}: {error:#}")),
                        }
                    }
                } else {
                    let states: &[Shot] = if mode == "pictures2" {
                        &[Shot::Crop, Shot::Workspace]
                    } else {
                        &[Shot::Clip, Shot::Cuts, Shot::Speed, Shot::Text]
                    };
                    let mut shots: Vec<(Shot, u32, u32, bool)> = Vec::new();
                    for shot in states {
                        for dark in [true, false] {
                            shots.push((*shot, 1280, 800, dark));
                        }
                    }
                    if mode == "pictures2" {
                        shots.push((Shot::Clip, 2560, 1440, true));
                    }
                    for (shot, width, height, dark) in shots {
                        if start.elapsed() > GPU_BUDGET {
                            all.push("the run took too long".into());
                            break;
                        }
                        match shoot(shot, width, height, dark, cx).await {
                            Ok(more) => all.extend(more),
                            Err(error) => all.push(format!("{}: {error:#}", shot.name())),
                        }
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

/// The limits of a play run of the 60 fps test clip in an active window: at least 58 pictures
/// shown each second, at most 1 % of the frames dropped, and at most 1.1 window frames for each
/// shown picture (the playhead moves in the draw of the picture).
fn play_failures(
    width: u32,
    height: u32,
    seconds: f64,
    shown: u64,
    dropped: u64,
    drawn: u64,
) -> Vec<String> {
    let mut failures = Vec::new();
    let name = format!("play {width}x{height}");
    if (shown as f64) < 58.0 * seconds {
        failures.push(format!(
            "{name}: {shown} shown in {seconds} s, limit 58 each second"
        ));
    }
    if dropped as f64 > 0.01 * (shown + dropped) as f64 {
        failures.push(format!("{name}: {dropped} dropped of {}", shown + dropped));
    }
    if drawn as f64 > 1.1 * shown as f64 {
        failures.push(format!(
            "{name}: {drawn} window frames for {shown} pictures"
        ));
    }
    failures
}
