//! The tests of the editor: the layout, the player, the timeline, the keys and the text items
//! (WP-GP6). Each test runs on the test platform of GPUI (no GPU, no window on the screen) with
//! the mock backend: a clip of the mock has no video file, so no player opens and no sound.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fn8_app::screens::editor::timeline::{
    Lane, LaneSound, MixControl, MixSound, TimelinePart, TransportView, filmstrip, lanes_of,
    length_title, speed_text, usable_tracks,
};
use fn8_app::screens::editor::{
    EditorEvent, EditorOrder, EditorState, EditorView, Lanes, Selection, Workspace, meta_text,
};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_player::SoundSource as _;
use fn8_types::edit::{ClipEdits, Speed};
use fn8_view::edits::{
    output_segments, set_crop, set_speed, split_at, split_or_join, step_speed, toggle_remove,
};
use gpui::{
    AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext,
    VisualTestContext, point, px,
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
        // A name with no recorder stamp: the local time comes from the offset of the PC, not
        // from the name of the file.
        path: "C:/Users/Sam/Videos/fn8/Valorant/Valorant (2).mp4".into(),
        game: "Valorant".into(),
        // 2026-12-04 20:30:33 UTC.
        created_unix_ms: 1_796_416_233_000,
        duration_ms: 30_000,
        bytes: 18_352_000,
        limit_bytes: Some(20_000_000),
        width: 1600,
        height: 900,
        fps: 60,
        favorite: false,
        title: None,
        tracks: Vec::new(),
        bookmarks: Vec::new(),
    };
    let now = 1_796_416_233_000;
    // A PC at UTC+1.
    let text = meta_text(&clip, now, 60);
    assert!(text.starts_with("Valorant · "), "{text}");
    assert!(
        text.contains(", 21:30 · 0:30 · "),
        "the local time of the PC: {text}"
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
    // I and O within 800 ms are 1 step (the key `handles`), as a drag is.
    keys(cx, "ctrl-z");
    assert_eq!(edits(cx, &state).start_ms, 0);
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

    // With subtitles and a selected line: in the workspace each key is an order of WP-GP8.
    with_speakers(cx, &state);
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx);
            state.select(Selection::Line(0), cx);
        });
    });
    cx.run_until_parked();
    let sent = orders(cx, &state, |cx| keys(cx, "shift-enter j h shift-h 2"));
    assert_eq!(
        sent,
        vec![
            EditorOrder::SplitLine,
            EditorOrder::JoinLine,
            EditorOrder::HideSpeaker { only: false },
            EditorOrder::HideSpeaker { only: true },
            EditorOrder::MoveLine(2),
        ]
    );
    // In the tab Export: 2 is a target, H is nothing.
    keys(cx, "u");
    let sent = orders(cx, &state, |cx| keys(cx, "2 h"));
    assert_eq!(sent, vec![EditorOrder::Target(1)]);
}

/// The lines of 2 speakers (1: `push` and `rotate` on the mic, 2: `nice` and `one left` on
/// Discord), committed as 1 step.
fn with_speakers(cx: &mut VisualTestContext, state: &Entity<EditorState>) {
    use fn8_types::edit::{SubtitleLine, SubtitleStyle, SubtitleWord, Subtitles, VoiceTrack};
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
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let mut edits = state.edits().cloned().expect("the edits");
            edits.subtitles = Some(Subtitles::from_lines(
                SubtitleStyle::default(),
                vec![
                    line(1_000, 3_000, "push", VoiceTrack::Mic, 1),
                    line(4_000, 6_500, "nice", VoiceTrack::Discord, 2),
                    line(9_000, 11_000, "rotate", VoiceTrack::Mic, 1),
                    line(15_000, 18_000, "one left", VoiceTrack::Discord, 2),
                ],
            ));
            state.commit(Some(edits), None, cx);
        });
    });
    cx.run_until_parked();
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
fn the_mute_and_the_volume_of_a_lane_change_its_mix(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    let first = state
        .read_with(cx, |state, _| state.tracks().first().copied())
        .expect("the first clip of the mock has tracks");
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
    let mix = |cx: &mut VisualTestContext| fn8_view::edits::track_mix(&edits(cx, &state), first);
    // The mute: a click mutes the lane, Ctrl+Z turns it on again.
    common::click(cx, "lane-mute-1");
    assert!(mix(cx).muted, "the click on the mute");
    keys(cx, "ctrl-z");
    assert!(!mix(cx).muted, "the undo of the mute");
    // The volume: a click in the middle of -24 to +12 dB is -6 dB, then each key of the slider.
    common::click(cx, "lane-gain-1");
    assert_eq!(mix(cx).gain_db, -6, "the click");
    for (key, gain) in [
        ("right", -5),
        ("pageup", 1),
        ("left", 0),
        ("pagedown", -6),
        ("home", -24),
        ("end", 12),
    ] {
        keys(cx, key);
        assert_eq!(mix(cx).gain_db, gain, "the key {key}");
    }
    // A double click sets 0 dB.
    let at = common::center(cx, "lane-gain-1");
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 2,
    });
    cx.run_until_parked();
    assert_eq!(mix(cx).gain_db, 0, "the double click");
    // The changes of the volume within 800 ms are 1 step.
    keys(cx, "ctrl-z");
    assert_eq!(mix(cx).gain_db, 0);
    assert!(!mix(cx).muted);
    assert!(
        !state.read_with(cx, |s, _| s.can_undo()),
        "1 step for the volume"
    );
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

/// Open the player of the editor on the sample video and wait for its first picture. The
/// decoder thread of the player wakes a task of the window: real threads in this test.
fn open_sample(
    cx: &mut VisualTestContext,
    part: &Entity<TimelinePart>,
) -> Entity<fn8_player::Player> {
    let file = sample_video();
    cx.executor().allow_parking();
    cx.update(|window, cx| part.update(cx, |part, cx| part.open_player(&file, window, cx)));
    let player = part
        .read_with(cx, |part, cx| part.media().read(cx).player().cloned())
        .expect("the player of the sample video");
    assert!(
        settle(cx, |cx| player
            .read_with(cx, |p, _| p.image_time().is_some())),
        "the first picture of the sample video"
    );
    player
}

/// Let the real threads and the window run until `done`, at most 3 s.
fn settle(cx: &mut VisualTestContext, done: impl Fn(&mut VisualTestContext) -> bool) -> bool {
    for _ in 0..150 {
        cx.run_until_parked();
        if done(cx) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// The length of the sample video in seconds.
fn sample_seconds() -> f64 {
    fn8_player::Playback::open(&sample_video(), (160, 90))
        .expect("the sample video")
        .duration()
}

#[gpui::test]
fn a_drag_of_the_playhead_of_50_moves_ends_on_the_decoded_frame_of_the_last_move(
    cx: &mut TestAppContext,
) {
    let EditorApp {
        state,
        view,
        duration,
        cx,
        ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    let player = open_sample(cx, &part);
    let (seconds, frame) = player.read_with(cx, |p, _| (p.duration(), p.info().frame_seconds()));
    let last = (seconds * 800.0).floor();
    let body = cx.debug_bounds("filmstrip").expect("the filmstrip");
    let y = body.center().y;
    let x_of = |ms: f64| body.origin.x + body.size.width * (ms / duration) as f32;
    cx.simulate_mouse_down(point(x_of(0.0), y), MouseButton::Left, Modifiers::none());
    let seeks = state.read_with(cx, |s, _| s.seeks());
    for step in 1..=50 {
        cx.simulate_mouse_move(
            point(x_of(last * f64::from(step) / 50.0), y),
            Some(MouseButton::Left),
            Modifiers::none(),
        );
    }
    cx.simulate_mouse_up(point(x_of(last), y), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(
        state.read_with(cx, |s, _| s.seeks()) - seeks >= 50,
        "a seek for each move"
    );
    let at = playhead(cx, &state) / 1000.0;
    assert!(
        (at - last / 1000.0).abs() <= 1.0 / 60.0,
        "the playhead at {at}"
    );
    // The newest seek wins: the picture ends on the frame of the last move.
    let on_last = |cx: &mut VisualTestContext| {
        player.read_with(cx, |p, _| {
            p.image_time()
                .is_some_and(|shown| shown <= at + 1e-3 && at - shown < frame + 1e-3)
        })
    };
    assert!(
        settle(cx, on_last),
        "the picture at {:?}, the last move at {at}",
        player.read_with(cx, |p, _| p.image_time())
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
fn the_cross_of_a_split_stays_under_the_pointer_and_removes_the_split(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    seek(cx, &state, 10_000.0);
    keys(cx, "s");
    seek(cx, &state, 20_000.0);
    let pin = cx.debug_bounds("split-0").expect("the pin");
    cx.simulate_mouse_move(pin.center(), None, Modifiers::none());
    cx.run_until_parked();
    let cross = cx
        .debug_bounds("split-remove-0")
        .expect("the cross shows on the pin");
    // The top of the cross is above the pin: the pointer leaves the pin for it.
    let at = point(cross.center().x, cross.origin.y + px(3.0));
    assert!(
        at.y < pin.origin.y,
        "the cross {cross:?} is not above the pin {pin:?}"
    );
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("split-remove-0").is_some(),
        "the cross went away under the pointer"
    );
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        edits(cx, &state).parts.len(),
        1,
        "the cross removes the split"
    );
}

#[gpui::test]
fn a_frame_of_the_player_draws_no_row_no_tools_row_and_no_header(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    let editor_view = editor(cx, &view);
    let header = editor_view.read_with(cx, |editor, _| editor.header().clone());
    let tabs = editor_view.read_with(cx, |editor, _| editor.tabs().clone());
    let panel = editor_view
        .read_with(cx, |editor, _| editor.parts().panel.clone())
        .downcast::<fn8_app::screens::editor::panel::PanelPart>()
        .expect("the tab Export");
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let events = state_events(cx, &state);
    let before = part.read_with(cx, |part, cx| part.draws(cx));
    let header_before = header.read_with(cx, |header, _| header.draws());
    let others = |cx: &mut VisualTestContext| {
        (
            tabs.read_with(cx, |tabs, _| tabs.draws()),
            panel.read_with(cx, |panel, _| panel.draws()),
            part.read_with(cx, |part, cx| part.head_draws(cx)),
        )
    };
    let others_before = others(cx);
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
    // Acceptance 2 of WP-GP6: a part that does not show the playhead draws 0 times.
    assert_eq!(
        after.0 - before.0,
        0,
        "the rows drew for frames of the player"
    );
    assert_eq!(after.1 - before.1, 0, "the tools row drew");
    assert_eq!(
        header.read_with(cx, |header, _| header.draws()) - header_before,
        0,
        "the header drew"
    );
    // Acceptance 5: the tabs, the tab content and the heads of the rows draw 0 times too.
    assert_eq!(
        others(cx),
        others_before,
        "the tabs, the tab Export or the heads drew"
    );
}

#[gpui::test]
fn a_volume_change_draws_no_row_and_no_picture(cx: &mut TestAppContext) {
    let EditorApp { view, cx, .. } = common::editor_app(cx);
    let part = timeline(cx, &view);
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    let before = part.read_with(cx, |part, cx| part.draws(cx));
    cx.update(|_, cx| {
        part.update(cx, |part, cx| {
            part.set_volume(30, cx);
            part.toggle_mute(cx);
        });
    });
    cx.run_until_parked();
    let after = part.read_with(cx, |part, cx| part.draws(cx));
    assert_eq!(after.0, before.0, "the rows drew for the volume");
    assert_eq!(after.2, before.2, "the picture drew for the volume");
    // (The tree of the window draws each view again: read it last.)
    assert_eq!(
        count_nodes(cx, "Button", Some("Unmute")),
        1,
        "the transport shows it"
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
    // Each waveform is a picture with a name (the rule `lanes` of `design-check.ts`).
    let names: Vec<String> = state.read_with(cx, |state, _| {
        let clip = state.clip().expect("the clip");
        clip.tracks
            .iter()
            .map(|track| track.title.clone())
            .collect()
    });
    for name in names {
        assert_eq!(
            count_nodes(cx, "Image", Some(&format!("{name} waveform"))),
            1,
            "the waveform of {name}"
        );
    }
}

#[gpui::test]
fn space_plays_the_test_clip_and_does_nothing_for_a_clip_with_no_file(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    // A clip of the mock has no video file: no player, Space does nothing.
    keys(cx, "space");
    assert!(!state.read_with(cx, |s, _| s.playing()));
    assert!(part.read_with(cx, |part, cx| part.media().read(cx).player().is_none()));
    // With a video file, Space plays and Space pauses.
    let player = open_sample(cx, &part);
    keys(cx, "space");
    assert!(
        state.read_with(cx, |s, _| s.playing()),
        "Space played nothing"
    );
    assert!(
        settle(cx, |cx| player.read_with(cx, |p, _| p.is_playing())),
        "the player does not play"
    );
    // A quiet model never opens the sound output: no sound after a play.
    std::thread::sleep(Duration::from_millis(100));
    cx.run_until_parked();
    assert!(
        !part.read_with(cx, |part, _| part.has_sound()),
        "a sound in a quiet model"
    );
    keys(cx, "space");
    assert!(!state.read_with(cx, |s, _| s.playing()));
    assert!(
        !player.read_with(cx, |p, _| p.is_playing()),
        "Space did not pause"
    );
}

#[gpui::test]
fn the_export_length_has_its_details_in_the_tooltip(cx: &mut TestAppContext) {
    let mut sample = ClipEdits::new(30_000);
    sample = split_at(&sample, 10_000.0, 16.0).expect("a split");
    sample = toggle_remove(&sample, 12_000.0).expect("removed");
    sample = set_speed(&sample, 2_000.0, Speed::Double).expect("a speed");
    assert_eq!(
        length_title(&sample),
        "Export: 5.0 s. Selection: 0:00.0 to 0:30.0. Removed: 20.0 s. Speed: 1 part."
    );
    assert_eq!(speed_text(Speed::Half), "0.5x");
    // The transport keeps the tip of the edits that show, and changes it with each edit (not
    // with each frame of the player).
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    let transport = timeline(cx, &view)
        .read_with(cx, |part, _| part.transport())
        .downcast::<TransportView>()
        .expect("the transport");
    seek(cx, &state, 10_000.0);
    keys(cx, "s x");
    let shown = transport.read_with(cx, |transport, _| transport.length_tip().to_string());
    assert_eq!(shown, length_title(&edits(cx, &state)));
    assert!(shown.contains("Removed:"), "{shown}");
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
fn leaving_while_a_clip_plays_stops_the_player_and_the_filmstrip(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    let player = open_sample(cx, &part);
    let stop = part
        .read_with(cx, |part, _| part.filmstrip_stop())
        .expect("the filmstrip decode of the sample video");
    cx.update(|_, cx| part.update(cx, |part, cx| part.toggle_play(cx)));
    std::thread::sleep(Duration::from_millis(200));
    cx.run_until_parked();
    assert!(
        player.read_with(cx, |player, _| player.is_playing()),
        "the clip plays"
    );

    // The user leaves for the Library: the shell keeps the editor view.
    cx.update(|window, cx| view.update(cx, |app, cx| app.navigate(Route::Library, window, cx)));
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(100));
    cx.run_until_parked();
    let decoded = player.read_with(cx, |player, _| player.stats().decoded);
    let seeks = state.read_with(cx, |state, _| state.seeks());
    std::thread::sleep(Duration::from_millis(300));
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
        stop.load(Ordering::Relaxed),
        "the filmstrip decode goes on after the leave"
    );
    let editor_focus = view
        .read_with(cx, |view, _| view.screen_focus(ScreenId::Editor).cloned())
        .expect("the focus of the editor");
    assert!(
        !cx.update(|window, cx| editor_focus.contains_focused(window, cx)),
        "the focus is in the hidden editor"
    );
}

#[test]
fn the_filmstrip_decode_ends_once_its_stop_flag_is_set() {
    let file = sample_video();
    let frames = filmstrip(&file, 2_000.0, &AtomicBool::new(false));
    assert!(!frames.is_empty(), "the filmstrip of the sample video");
    let stopped = filmstrip(&file, 2_000.0, &AtomicBool::new(true));
    assert!(
        stopped.is_empty(),
        "a stopped decode gave {} frames",
        stopped.len()
    );
}

#[test]
fn a_track_that_does_not_decode_leaves_the_other_tracks_to_the_sound() {
    use fn8_types::tracks::TrackId;
    let audio = |gain_db: f64| fn8_ui::types::TrackAudio {
        sample_rate: 8_000,
        channels: 1,
        start_ms: 0.0,
        gain_db,
        samples: vec![0.1; 800],
    };
    let kept = usable_tracks(vec![
        (TrackId::Game, Ok(audio(0.0))),
        (TrackId::Mic, Err("no track".to_owned())),
        (TrackId::Discord, Ok(audio(-3.0))),
    ]);
    let ids: Vec<TrackId> = kept.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, vec![TrackId::Game, TrackId::Discord]);
}

#[gpui::test]
fn esc_before_the_reads_of_an_open_end_starts_no_player_and_no_waveform_read(
    cx: &mut TestAppContext,
) {
    use fn8_ui::Backend as _;
    let EditorApp {
        mock,
        state,
        view,
        cx,
        ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    let other = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")[1]
        .meta
        .clone();
    // Open clip B, and Esc to the Library before its reads end.
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.navigate(
                Route::Editor {
                    path: other.path.clone(),
                },
                window,
                cx,
            );
        });
    });
    cx.update(|window, cx| view.update(cx, |app, cx| app.navigate(Route::Library, window, cx)));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Library
    );
    assert!(
        state.read_with(cx, |state, _| state.clip().is_none()),
        "the late reply showed clip B in the hidden editor"
    );
    assert!(
        part.read_with(cx, |part, cx| part.media().read(cx).file().is_none()),
        "a player opened for the hidden editor"
    );
    for track in &other.tracks {
        assert!(
            part.read_with(cx, |part, cx| {
                part.media()
                    .read(cx)
                    .levels(Lane::Track(track.id))
                    .is_none()
            }),
            "a waveform read for the hidden editor"
        );
    }
}

#[gpui::test]
fn a_second_open_after_a_drag_and_esc_trims_nothing(cx: &mut TestAppContext) {
    let EditorApp {
        state,
        view,
        path,
        duration,
        cx,
        ..
    } = common::editor_app(cx);
    let body = cx.debug_bounds("filmstrip").expect("the filmstrip");
    let x_of = |ms: f64| body.origin.x + body.size.width * (ms / duration) as f32;
    let y = body.center().y;
    // A drag of the start handle, and Esc in the middle of it.
    let handle = common::center(cx, "handle-start");
    cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(
        point(x_of(2_000.0), handle.y),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(
        edits(cx, &state).start_ms,
        2_000,
        "the drag moves the start"
    );
    keys(cx, "escape");
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Library
    );
    // The clip opens again; a press elsewhere and a move with the button down.
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.navigate(Route::Editor { path: path.clone() }, window, cx);
        });
    });
    cx.run_until_parked();
    let start = edits(cx, &state).start_ms;
    let elsewhere = common::center(cx, "panel-content");
    cx.simulate_mouse_down(elsewhere, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(
        point(x_of(6_000.0), y),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.simulate_mouse_up(
        point(x_of(6_000.0), y),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(
        edits(cx, &state).start_ms,
        start,
        "the drag of the last open trimmed the clip"
    );
}

#[gpui::test]
fn a_volume_drag_during_the_play_seeks_0_times(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    let player = open_sample(cx, &part);
    let opened = player.read_with(cx, |p, _| p.stats().seeks);
    cx.update(|_, cx| part.update(cx, |part, cx| part.toggle_play(cx)));
    assert!(settle(cx, |cx| player.read_with(cx, |p, _| p.is_playing())));
    // The play starts with a seek of the decoder: the count starts after it.
    assert!(settle(cx, |cx| player
        .read_with(cx, |p, _| p.stats().seeks)
        > opened));
    let seeks = player.read_with(cx, |p, _| p.stats().seeks);
    let gain = |cx: &mut VisualTestContext| {
        let first = state.read_with(cx, |s, _| s.tracks()[0]);
        fn8_view::edits::track_mix(&edits(cx, &state), first).gain_db
    };
    // 10 steps of the volume of lane 1: a click, then 9 keys.
    common::click(cx, "lane-gain-1");
    for _ in 0..9 {
        std::thread::sleep(Duration::from_millis(15));
        keys(cx, "right");
    }
    std::thread::sleep(Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(gain(cx), 3, "the 10 steps of the volume");
    assert!(state.read_with(cx, |s, _| s.playing()));
    assert_eq!(
        player.read_with(cx, |p, _| p.stats().seeks) - seeks,
        0,
        "a change of the volume restarted the play"
    );
    // A change of the time line restarts it at the playhead (`setEdits` of `player.ts`).
    assert!(
        state.read_with(cx, |s, _| s.playing()),
        "the clip still plays"
    );
    keys(cx, "]");
    assert_ne!(
        edits(cx, &state).parts[0].speed,
        Speed::Normal,
        "] speeds up"
    );
    assert!(
        settle(cx, |cx| player.read_with(cx, |p, _| p.stats().seeks)
            > seeks),
        "a split did not restart the play"
    );
}

#[gpui::test]
fn the_panel_gives_its_tab_636_px_at_1280_x_800(cx: &mut TestAppContext) {
    let EditorApp { cx, .. } = common::editor_app(cx);
    cx.simulate_resize(gpui::size(px(1280.0), px(800.0)));
    cx.run_until_parked();
    let content = cx
        .debug_bounds("panel-content")
        .expect("the tab of the panel");
    // 800 - 40 (top bar) - 28 (status bar) - 44 (header) - 28 (tabs) - 2 x 12 (padding).
    assert_eq!(content.size.height, px(636.0), "the room of the tab");
    let tabs = cx.debug_bounds("panel-tabs-tab-0").expect("the tab Export");
    assert_eq!(
        content.origin.y - (tabs.origin.y + tabs.size.height),
        px(13.0)
    );
    assert_eq!(count_nodes(cx, "TabList", Some("Panel")), 1);
    assert_eq!(count_nodes(cx, "Tab", Some("Export")), 1);
}

#[gpui::test]
fn u_on_the_tab_export_starts_the_subtitles_of_a_clip_with_none(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    let sent = orders(cx, &state, |cx| keys(cx, "u"));
    assert_eq!(sent, vec![EditorOrder::StartSubtitles]);
    assert_eq!(
        state.read_with(cx, |s, _| s.workspace()),
        Workspace::Subtitles
    );
    // Back to Export, and a clip with subtitles: U only changes the tab.
    keys(cx, "u");
    with_speakers(cx, &state);
    let sent = orders(cx, &state, |cx| keys(cx, "u"));
    assert!(sent.is_empty(), "{sent:?}");
}

#[gpui::test]
fn shift_1_to_3_mute_the_lanes_and_the_keys_at_and_hash_mute_none(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    let lanes = state.read_with(cx, |state, _| lanes_of(state));
    assert!(lanes.len() >= 3, "3 lanes");
    let muted = |cx: &mut VisualTestContext| {
        let edits = edits(cx, &state);
        lanes[..3]
            .iter()
            .map(|lane| match lane {
                Lane::Mix => edits.mix_muted,
                Lane::Track(id) => fn8_view::edits::track_mix(&edits, *id).muted,
            })
            .collect::<Vec<_>>()
    };
    // `#` and `@` have keys of their own on a UK and a German layout (`#` with no Shift on a
    // UK layout, `@` with AltGr on a German one): they are no Shift+digit and mute no lane.
    keys(cx, "# @ !");
    assert_eq!(muted(cx), [false, false, false], "a character muted a lane");
    // The place of the key: the test platform sends `shift-1`; on Windows the binding takes
    // the character that Shift gives on that key of the layout (`KeyBinding::load`).
    keys(cx, "shift-1 shift-2 shift-3");
    assert_eq!(muted(cx), [true, true, true]);
}

#[gpui::test]
fn a_letter_key_with_shift_acts_as_the_plain_key(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    seek(cx, &state, 10_000.0);
    keys(cx, "shift-s");
    assert_eq!(edits(cx, &state).parts.len(), 2, "Shift+S splits");
    keys(cx, "shift-x");
    assert!(edits(cx, &state).parts[1].removed, "Shift+X removes");
    keys(cx, "shift-m");
    let part = timeline(cx, &view);
    assert!(
        part.read_with(cx, |part, cx| part.media().read(cx).muted()),
        "Shift+M"
    );
    keys(cx, "shift-u");
    assert_eq!(
        state.read_with(cx, |s, _| s.workspace()),
        Workspace::Subtitles,
        "Shift+U"
    );
}

#[gpui::test]
fn each_clip_starts_at_the_volume_70_and_not_muted(cx: &mut TestAppContext) {
    use fn8_ui::Backend as _;
    let EditorApp { mock, view, cx, .. } = common::editor_app(cx);
    let part = timeline(cx, &view);
    cx.update(|_, cx| {
        part.update(cx, |part, cx| {
            part.set_volume(20, cx);
            part.toggle_mute(cx);
        });
    });
    let other = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")[1]
        .meta
        .path
        .clone();
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.navigate(Route::Editor { path: other }, window, cx)
        });
    });
    cx.run_until_parked();
    let (volume, muted) = part.read_with(cx, |part, cx| {
        let media = part.media().read(cx);
        (media.volume(), media.muted())
    });
    assert_eq!((volume, muted), (70, false));
}

#[gpui::test]
fn another_clip_while_renaming_stores_the_title_on_the_clip_that_showed(cx: &mut TestAppContext) {
    use fn8_ui::Backend as _;
    let EditorApp {
        mock,
        view,
        path,
        cx,
        ..
    } = common::editor_app(cx);
    let title_of = |path: &std::path::Path| {
        mock.list_clips(&fn8_ui::ClipFilter::default())
            .expect("the mock clips")
            .into_iter()
            .find(|clip| clip.meta.path == path)
            .expect("the clip")
            .meta
            .title
    };
    let other = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")[1]
        .meta
        .path
        .clone();
    let other_title = title_of(&other);
    // F2 selects the title; a letter replaces it.
    keys(cx, "f2 z");
    // Another clip opens (the queue, the Library) while the title is typed.
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.navigate(
                Route::Editor {
                    path: other.clone(),
                },
                window,
                cx,
            )
        });
    });
    cx.run_until_parked();
    let header = editor(cx, &view).read_with(cx, |editor, _| editor.header().clone());
    assert!(!header.read_with(cx, |header, _| header.renaming()));
    assert_eq!(title_of(&path).as_deref(), Some("z"), "the title of clip A");
    assert_eq!(title_of(&other), other_title, "the title of clip B");
}

#[gpui::test]
fn a_press_on_a_text_item_never_plays_and_gives_it_the_focus(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    let _player = open_sample(cx, &part);
    seek(cx, &state, 300.0);
    keys(cx, "t o k");
    // A press in the field of the item that the user types.
    common::click(cx, "video-text-0");
    assert!(
        !state.read_with(cx, |s, _| s.playing()),
        "a press in the field played the clip"
    );
    assert!(
        state.read_with(cx, |s, _| s.editing()),
        "the typing goes on"
    );
    keys(cx, "enter");
    // A click on the item: it takes the focus, and the arrows move it.
    common::click(cx, "video-text-0");
    assert!(
        !state.read_with(cx, |s, _| s.playing()),
        "a press played the clip"
    );
    assert_eq!(focused(cx).as_deref(), Some("Text ok"));
    let x = edits(cx, &state).texts[0].x;
    keys(cx, "right");
    assert!(
        (edits(cx, &state).texts[0].x - (x + 0.01)).abs() < 1e-9,
        "Right moves it"
    );
}

#[gpui::test]
fn drags_of_2_text_bars_are_2_undo_steps(cx: &mut TestAppContext) {
    let EditorApp {
        state,
        duration,
        cx,
        ..
    } = common::editor_app(cx);
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let mut edits = state.edits().cloned().expect("the edits");
            for (at, words) in [(2_000.0, "a"), (12_000.0, "b")] {
                let (next, index) =
                    fn8_view::edits::add_text(&edits, at, 1600, 900, 30_000).expect("a text");
                edits = fn8_view::edits::set_text(
                    &next,
                    index,
                    &fn8_view::edits::TextPatch {
                        text: Some(words.into()),
                        ..Default::default()
                    },
                )
                .expect("its words");
            }
            state.commit(Some(edits), None, cx);
        });
    });
    cx.run_until_parked();
    let starts = |cx: &mut VisualTestContext| -> Vec<u32> {
        edits(cx, &state).texts.iter().map(|t| t.start_ms).collect()
    };
    let before = starts(cx);
    let body = cx.debug_bounds("filmstrip").expect("the filmstrip");
    let dx = body.size.width * (3_000.0 / duration) as f32;
    for bar in ["text-bar-0", "text-bar-1"] {
        let at = common::center(cx, bar);
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(
            point(at.x + dx, at.y),
            Some(MouseButton::Left),
            Modifiers::none(),
        );
        cx.simulate_mouse_up(point(at.x + dx, at.y), MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    }
    let moved = starts(cx);
    assert!(
        moved[0] > before[0] && moved[1] > before[1],
        "{before:?} {moved:?}"
    );
    keys(cx, "ctrl-z");
    let undone = starts(cx);
    assert_eq!(
        undone,
        vec![moved[0], before[1]],
        "1 undo takes back the drag of 1 bar"
    );
}

#[gpui::test]
fn left_and_right_on_a_bar_of_a_speaker_lane_go_to_the_bar_of_that_speaker(
    cx: &mut TestAppContext,
) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    with_speakers(cx, &state);
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        })
    });
    cx.run_until_parked();
    common::click(cx, "line-bar-0");
    assert_eq!(
        state.read_with(cx, |s, _| s.selection()),
        Selection::Line(0)
    );
    keys(cx, "right");
    // Line 3 is the next line of speaker 1 (line 2 is speaker 2).
    assert_eq!(
        state.read_with(cx, |s, _| s.selection()),
        Selection::Line(2)
    );
    assert_eq!(focused(cx).as_deref(), Some("Line 3: rotate"));
    assert_eq!(
        playhead(cx, &state),
        9_000.0,
        "the playhead at the line, not 1 s on"
    );
    keys(cx, "left");
    assert_eq!(
        state.read_with(cx, |s, _| s.selection()),
        Selection::Line(0)
    );
    assert_eq!(focused(cx).as_deref(), Some("Line 1: push"));
}

#[gpui::test]
fn esc_during_a_drag_of_a_bar_to_another_lane_puts_the_bar_back(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    with_speakers(cx, &state);
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        })
    });
    cx.run_until_parked();
    let bar = common::center(cx, "line-bar-0");
    let lane = cx
        .debug_bounds("speaker-body-2")
        .expect("the lane of speaker 2")
        .center();
    cx.simulate_mouse_down(bar, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(lane, Some(MouseButton::Left), Modifiers::none());
    cx.run_until_parked();
    keys(cx, "escape");
    cx.simulate_mouse_up(lane, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let speaker = edits(cx, &state)
        .subtitles
        .expect("the subtitles")
        .lines
        .iter()
        .find(|line| line.text() == "push")
        .expect("the line")
        .speaker;
    assert_eq!(speaker, 1, "the drop after Esc moved the line");
    assert_eq!(
        state.read_with(cx, |s, _| s.selection()),
        Selection::Line(0),
        "Esc ended the drag only"
    );
    assert!(matches!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Editor { .. }
    ));
}

#[gpui::test]
fn a_kept_clip_opens_its_player_at_the_playhead(cx: &mut TestAppContext) {
    let EditorApp {
        state,
        view,
        path,
        cx,
        ..
    } = common::editor_app(cx);
    let part = timeline(cx, &view);
    cx.executor().allow_parking();
    let at = (sample_seconds() * 500.0).floor();
    seek(cx, &state, at);
    // `Keep` moved the clip to a new path: here the path of the sample video.
    let mut card = state.read_with(cx, |s, _| s.card().cloned().expect("the card"));
    card.meta.path = sample_video();
    cx.update(|_, cx| state.update(cx, |state, cx| state.moved(&path, card, cx)));
    assert!(settle(cx, |cx| {
        part.read_with(cx, |part, cx| part.media().read(cx).player().is_some())
    }));
    let player = part
        .read_with(cx, |part, cx| part.media().read(cx).player().cloned())
        .expect("the player of the kept clip");
    let frame = player.read_with(cx, |p, _| p.info().frame_seconds());
    let shown = |cx: &mut VisualTestContext| {
        player.read_with(cx, |p, _| {
            p.image_time()
                .is_some_and(|t| (t - at / 1000.0).abs() <= frame + 1e-3)
        })
    };
    assert!(
        settle(cx, shown),
        "the picture at {:?}, the playhead at {at} ms",
        player.read_with(cx, |p, _| p.image_time())
    );
}

#[gpui::test]
fn a_paused_clip_decodes_no_frame_and_draws_no_frame(cx: &mut TestAppContext) {
    let EditorApp { view, cx, .. } = common::editor_app(cx);
    let part = timeline(cx, &view);
    let player = open_sample(cx, &part);
    // The filmstrip and the first picture settle first.
    assert!(settle(cx, |cx| {
        part.read_with(cx, |part, cx| !part.media().read(cx).frames().is_empty())
    }));
    std::thread::sleep(Duration::from_millis(200));
    cx.run_until_parked();
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    // The timers of the open end first (the store of the edits, the waveforms).
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    let decoded = player.read_with(cx, |p, _| p.stats().decoded);
    let frames = frame_number(cx);
    // 1 s of real time for the decoder thread, 10 s of the clock of the window.
    std::thread::sleep(Duration::from_secs(1));
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(
        player.read_with(cx, |p, _| p.stats().decoded),
        decoded,
        "a paused clip decoded frames"
    );
    assert_eq!(frame_number(cx), frames, "a paused clip drew frames");
}

#[gpui::test]
fn the_workspace_has_the_sizes_of_the_mockup(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    with_speakers(cx, &state);
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx);
            state.set_lanes(
                Lanes {
                    unfolded_speakers: vec![1],
                    clip_unfolded: false,
                },
                cx,
            );
            state.select(Selection::Line(0), cx);
        });
    });
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    // The video and the sound lanes folded: the video row is 20 px.
    let video = cx.debug_bounds("filmstrip").expect("the video row");
    assert_eq!(video.size.height, px(20.0), "the folded video row");
    // An unfolded speaker lane: the bars keep 19 px at the top, the ends 23 px, and the voice
    // is the lowest 20 px (`.tl-row--speaker.is-unfolded`).
    let lane = cx
        .debug_bounds("speaker-body-1")
        .expect("the lane of speaker 1");
    let bar = cx.debug_bounds("line-bar-0").expect("the bar of line 1");
    assert_eq!(bar.size.height, px(19.0), "the bar");
    assert_eq!(bar.origin.y - lane.origin.y, px(2.0), "the top of the bar");
    let end = cx
        .debug_bounds("line-end-start")
        .expect("the start of line 1");
    assert_eq!(end.size.height, px(23.0), "the end of the line");
    let voice = cx.debug_bounds("voice-1").expect("the voice of speaker 1");
    assert_eq!(voice.size.height, px(20.0), "the voice");
    assert_eq!(
        voice.origin.y + voice.size.height,
        lane.origin.y + lane.size.height,
        "the voice at the bottom of the lane"
    );
}

#[gpui::test]
fn the_rows_fill_the_box_of_their_cache_in_each_layout(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    let check = |cx: &mut VisualTestContext, layout: &str| {
        cx.run_until_parked();
        let rows = cx.debug_bounds("timeline-rows").expect("the rows");
        let frame = cx.debug_bounds("timeline").expect("the timeline");
        assert_eq!(rows.size.height, frame.size.height, "{layout}");
    };
    check(cx, "the tab Export");
    keys(cx, "t a enter");
    with_speakers(cx, &state);
    check(cx, "a text and the subtitle lane");
    for (speakers, clip) in [(vec![], false), (vec![1], false), (vec![1, 2], true)] {
        cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                state.set_workspace(Workspace::Subtitles, cx);
                state.set_lanes(
                    Lanes {
                        unfolded_speakers: speakers.clone(),
                        clip_unfolded: clip,
                    },
                    cx,
                );
            });
        });
        check(
            cx,
            &format!("the workspace: {speakers:?} unfolded, clip {clip}"),
        );
    }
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
    /// The workspace `Subtitles` with 2 speaker lanes (lane 1 unfolded, line 1 selected) and
    /// the sound lanes unfolded.
    Workspace,
    /// The same workspace with the video and the sound lanes folded (a video row of 20 px).
    Folded,
    /// 2 presses of the mark key: 2 ticks in the top edge of the video row.
    Marks,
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
            Shot::Folded => "folded",
            Shot::Marks => "marks",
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
                Shot::Clip | Shot::Marks => {}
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
                Shot::Workspace | Shot::Folded => {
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
                Shot::Workspace | Shot::Folded => {
                    state.set_workspace(Workspace::Subtitles, cx);
                    state.set_lanes(
                        fn8_app::screens::editor::Lanes {
                            unfolded_speakers: vec![1],
                            clip_unfolded: matches!(self, Shot::Workspace),
                        },
                        cx,
                    );
                    state.select(Selection::Line(0), cx);
                }
                Shot::Marks => {
                    if let Some(mut card) = state.card().cloned() {
                        card.meta.bookmarks = vec![8_500, 21_000];
                        state.update_card(card, cx);
                    }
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
) -> gpui::Result<(Vec<PlaySecond>, [u64; 6])> {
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
    let draws = |cx: &mut gpui::AsyncApp| window.update(cx, |_, _, cx| part_draws(&editor, cx));
    let mut parts = [0; 6];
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
        if second + 1 == PLAY_WARM_UP {
            parts = draws(cx)?;
        }
    }
    let after = draws(cx)?;
    for (part, now) in parts.iter_mut().zip(after) {
        *part = now - *part;
    }
    window.update(cx, |_, _, cx| {
        let state = editor.read(cx).state().clone();
        state.update(cx, |state, cx| state.set_playing(false, cx));
    })?;
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok((seconds, parts))
}

/// The names of [`part_draws`].
const PARTS: [&str; 6] = ["rows", "tools", "heads", "header", "tabs", "tab Export"];

/// The draws of the cached parts of the editor so far (acceptance 5): the rows, the tools row,
/// the heads of the rows, the header, the tabs and the tab `Export`.
fn part_draws(editor: &Entity<EditorView>, cx: &gpui::App) -> [u64; 6] {
    let editor = editor.read(cx);
    let timeline = editor.timeline().read(cx);
    let (rows, tools, _) = timeline.draws(cx);
    let panel = editor
        .parts()
        .panel
        .clone()
        .downcast::<fn8_app::screens::editor::panel::PanelPart>()
        .map_or(0, |panel| panel.read(cx).draws());
    [
        rows,
        tools,
        timeline.head_draws(cx),
        editor.header().read(cx).draws(),
        editor.tabs().read(cx).draws(),
        panel,
    ]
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
                            Ok((seconds, parts)) => {
                                // Acceptance 5 on the GPU: the frames of the player draw no
                                // cached part of the editor.
                                for (name, drawn) in PARTS.iter().zip(parts) {
                                    if drawn > 0 {
                                        all.push(format!(
                                            "play {width}x{height}: the {name} drew {drawn} times"
                                        ));
                                    }
                                }
                                println!("play {width}x{height}: the parts drew {parts:?} times");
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
                                all.extend(play_failures(
                                    width,
                                    height,
                                    n,
                                    (shown, dropped, drawn),
                                    cpu / n,
                                ));
                            }
                            Err(error) => all.push(format!("play {width}x{height}: {error:#}")),
                        }
                    }
                } else {
                    let states: &[Shot] = if mode == "pictures2" {
                        &[Shot::Crop, Shot::Workspace, Shot::Marks]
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
                        shots.push((Shot::Folded, 1280, 800, true));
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
/// shown each second, at most 1 % of the frames dropped and at most 1.1 window frames for each
/// shown picture (the playhead moves in the draw of the picture). The CPU time each second has
/// the limits of WP-GP6 (480 ms at 1280 x 800, 528 ms at 2560 x 1440): other programs of the PC
/// move it by more than the limit allows, so it fails the run only with `FN8_EDITOR_CPU_LIMIT`
/// set (the release measure on a quiet PC), and is a printed note else.
fn play_failures(
    width: u32,
    height: u32,
    seconds: f64,
    (shown, dropped, drawn): (u64, u64, u64),
    cpu_ms: f64,
) -> Vec<String> {
    let mut failures = Vec::new();
    let name = format!("play {width}x{height}");
    let cpu_limit = if width > 1280 { 528.0 } else { 480.0 };
    if cpu_ms > cpu_limit {
        let text = format!("{name}: {cpu_ms:.0} ms CPU each second, limit {cpu_limit:.0}");
        if std::env::var_os("FN8_EDITOR_CPU_LIMIT").is_some() {
            failures.push(text);
        } else {
            println!("NOTE {text}");
        }
    }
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

#[gpui::test]
fn a_failed_favorite_that_ends_after_a_leave_shows_nothing(cx: &mut TestAppContext) {
    use fn8_ui::Backend as _;
    let EditorApp {
        mock,
        model,
        view,
        path,
        cx,
        ..
    } = common::editor_app(cx);
    // The file goes behind the back of the editor: the call of F fails.
    mock.delete_clip(&path).expect("the mock deletes the clip");
    let snack = |cx: &mut VisualTestContext| {
        model.read_with(cx, |model, cx| model.snack(cx).map(|s| s.text.to_string()))
    };
    // F, and the Library before its reply: the reply shows nothing on the Library.
    cx.update(|window, cx| {
        window.dispatch_action(Box::new(fn8_app::screens::editor::Favorite), cx);
        view.update(cx, |app, cx| app.navigate(Route::Library, window, cx));
    });
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Library
    );
    assert_ne!(
        snack(cx).as_deref(),
        Some("Failed"),
        "a late reply showed Failed"
    );
}

// ---------- The second round (WP-GP21) ----------

/// Give the card of the open clip the presses of the mark key `marks` (ms).
fn with_bookmarks(cx: &mut VisualTestContext, state: &Entity<EditorState>, marks: Vec<u32>) {
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let mut card = state.card().cloned().expect("the card");
            card.meta.bookmarks = marks;
            state.update_card(card, cx);
        });
    });
    cx.run_until_parked();
}

#[gpui::test]
fn b_and_shift_b_go_to_the_marks_of_the_mark_key_and_a_tick_seeks(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    with_bookmarks(cx, &state, vec![21_000, 8_500, 27_300]);
    seek(cx, &state, 0.0);
    // B: the next mark; a second press goes on (`stepMark`).
    keys(cx, "b");
    assert_eq!(playhead(cx, &state), 8_500.0);
    keys(cx, "b");
    assert_eq!(playhead(cx, &state), 21_000.0);
    keys(cx, "shift-b");
    assert_eq!(playhead(cx, &state), 8_500.0);
    // Before the first mark Shift+B does nothing.
    keys(cx, "shift-b");
    assert_eq!(playhead(cx, &state), 8_500.0);
    // A tick for each mark: a button with the time, and a click moves the playhead there.
    assert_eq!(count_nodes(cx, "Button", Some("Mark at 0:08.5")), 1);
    assert_eq!(count_nodes(cx, "Button", Some("Mark at 0:27.3")), 1);
    common::click(cx, "bookmark-2");
    assert_eq!(playhead(cx, &state), 27_300.0);
}

#[gpui::test]
fn a_pointer_over_the_bars_and_the_heads_draws_no_row(cx: &mut TestAppContext) {
    let EditorApp {
        state, view, cx, ..
    } = common::editor_app(cx);
    with_speakers(cx, &state);
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let clip = state.clip().cloned().expect("the clip");
            let edits = state.edits().cloned().expect("the edits");
            let (next, _) = fn8_view::edits::add_text(
                &edits,
                20_000.0,
                clip.width,
                clip.height,
                clip.duration_ms,
            )
            .expect("a text item");
            state.commit(Some(next), None, cx);
        });
    });
    cx.run_until_parked();
    let part = timeline(cx, &view);
    let rows = |cx: &mut VisualTestContext| part.read_with(cx, |part, cx| part.draws(cx).0);
    let heads = |cx: &mut VisualTestContext| part.read_with(cx, |part, cx| part.head_draws(cx));
    let (rows_before, heads_before) = (rows(cx), heads(cx));
    // A sweep over the 4 bars of the lines and the bar of the text item, then over the mute and
    // the volume of lane 1.
    for selector in [
        "line-bar-0",
        "line-bar-1",
        "line-bar-2",
        "line-bar-3",
        "text-bar-0",
        "lane-mute-1",
        "lane-gain-1",
    ] {
        let at = common::center(cx, selector);
        cx.simulate_mouse_move(at, None, Modifiers::none());
        cx.run_until_parked();
    }
    cx.simulate_mouse_move(point(px(1.0), px(1.0)), None, Modifiers::none());
    cx.run_until_parked();
    let (rows_after, heads_after) = (rows(cx), heads(cx));
    println!(
        "a sweep over 5 bars and 2 head controls: the rows drew {} times, the heads {} times",
        rows_after - rows_before,
        heads_after - heads_before
    );
    assert_eq!(rows_after, rows_before, "the rows drew for the pointer");
    assert!(
        heads_after - heads_before <= 4,
        "the heads drew {} times",
        heads_after - heads_before
    );
}

#[gpui::test]
fn the_sound_of_a_clip_is_asked_for_when_its_player_opens(cx: &mut TestAppContext) {
    let EditorApp { view, cx, .. } = common::editor_app(cx);
    let part = timeline(cx, &view);
    let _player = open_sample(cx, &part);
    // `onloadeddata`: the decode starts with the player, so the first play has its sound (a
    // quiet model decodes nothing and opens no output).
    assert!(part.read_with(cx, |part, _| part.sound_asked()));
    assert!(!part.read_with(cx, |part, _| part.has_sound()));
}

#[gpui::test]
fn a_drag_of_a_split_over_a_fast_part_keeps_1_stretched_copy(_cx: &mut TestAppContext) {
    let fast = |split: f64| {
        let edits = split_at(&ClipEdits::new(4_000), split, 16.0).expect("a split");
        set_speed(&edits, 3_500.0, Speed::Double).expect("a speed")
    };
    let control = Arc::new(Mutex::new(MixControl {
        segments: output_segments(&fast(1_000.0)),
        gains: vec![1.0],
        volume: 1.0,
    }));
    let mut sound = MixSound::new(vec![lane(0.4, 4.0)], Arc::clone(&control));
    let mut samples = vec![0.0; 2 * 800];
    // 20 steps of a drag of the split: each step makes the fast part another segment.
    for step in 0..20 {
        control.lock().expect("the control").segments =
            output_segments(&fast(1_000.0 + f64::from(step) * 40.0));
        sound.seek(3.0, 2.0);
        sound.fill(&mut samples);
    }
    assert_eq!(
        sound.stretched_parts(),
        1,
        "a stretched copy of each step stayed"
    );
}

#[gpui::test]
fn a_drag_of_a_handle_ends_when_another_clip_opens(cx: &mut TestAppContext) {
    use fn8_ui::Backend as _;
    let EditorApp {
        mock,
        state,
        view,
        path,
        duration,
        cx,
        ..
    } = common::editor_app(cx);
    let other = mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .into_iter()
        .map(|clip| clip.meta.path)
        .find(|clip| *clip != path)
        .expect("a second clip");
    let body = cx.debug_bounds("filmstrip").expect("the filmstrip");
    let x_of = |ms: f64| body.origin.x + body.size.width * (ms / duration) as f32;
    let handle = common::center(cx, "handle-start");
    cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::none());
    // Another clip opens (Page Down, the queue) while the button is still down.
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.navigate(Route::Editor { path: other }, window, cx);
        });
    });
    cx.run_until_parked();
    let start = edits(cx, &state).start_ms;
    cx.simulate_mouse_move(
        point(x_of(5_000.0), handle.y),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(
        edits(cx, &state).start_ms,
        start,
        "the drag of the clip before trimmed this clip"
    );
}

#[gpui::test]
fn the_cross_of_a_split_goes_with_its_split_at_an_undo(cx: &mut TestAppContext) {
    let EditorApp { state, cx, .. } = common::editor_app(cx);
    seek(cx, &state, 10_000.0);
    keys(cx, "s");
    // The playhead leaves the split (it lies over the pin).
    seek(cx, &state, 20_000.0);
    let pin = cx.debug_bounds("split-0").expect("the split");
    cx.simulate_mouse_move(pin.center(), None, Modifiers::none());
    cx.run_until_parked();
    let cross = cx.debug_bounds("split-remove-0").expect("the cross");
    cx.simulate_mouse_move(
        point(cross.center().x, cross.origin.y + px(3.0)),
        None,
        Modifiers::none(),
    );
    cx.run_until_parked();
    // Ctrl+Z takes the split from under the pointer, the pointer leaves, Ctrl+Y brings the
    // split back: its cross shows only with the pointer on it.
    keys(cx, "ctrl-z");
    cx.simulate_mouse_move(point(px(1.0), px(1.0)), None, Modifiers::none());
    cx.run_until_parked();
    keys(cx, "ctrl-y");
    assert!(cx.debug_bounds("split-0").is_some(), "the split is back");
    assert!(
        cx.debug_bounds("split-remove-0").is_none(),
        "the cross shows with no pointer on it"
    );
}

#[gpui::test]
fn a_bar_drag_after_a_line_went_moves_the_line_of_the_press(cx: &mut TestAppContext) {
    let EditorApp {
        state,
        duration,
        cx,
        ..
    } = common::editor_app(cx);
    with_speakers(cx, &state);
    let body = cx.debug_bounds("subs-body").expect("the subtitle lane");
    let x_of = |ms: f64| body.origin.x + body.size.width * (ms / duration) as f32;
    let bar = common::center(cx, "line-bar-3");
    cx.simulate_mouse_down(bar, MouseButton::Left, Modifiers::none());
    // After the press a line before it goes (a typed line that went empty).
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let next = state
                .edits()
                .and_then(|edits| fn8_view::subtitles::remove_line(edits, 1));
            state.commit(next, None, cx);
        });
    });
    cx.run_until_parked();
    cx.simulate_mouse_move(
        point(bar.x + (x_of(1_000.0) - x_of(0.0)), bar.y),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.run_until_parked();
    cx.simulate_mouse_up(bar, MouseButton::Left, Modifiers::none());
    let lines = edits(cx, &state).subtitles.expect("the lines").lines;
    let words: Vec<(String, u32)> = lines
        .iter()
        .map(|line| (line.text(), line.start_ms))
        .collect();
    assert_eq!(words.len(), 3, "{words:?}");
    assert_eq!(words[0], ("push".to_owned(), 1_000), "{words:?}");
    assert_eq!(words[1], ("rotate".to_owned(), 9_000), "{words:?}");
    assert_eq!(words[2].0, "one left");
    // The line of the press moved by about 1 s (the steps of a frame).
    assert!(
        (15_950..=16_050).contains(&words[2].1),
        "the line of the press did not move: {words:?}"
    );
}
