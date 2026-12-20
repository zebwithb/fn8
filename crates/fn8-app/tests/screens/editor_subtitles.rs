//! The tests of the editor: the subtitles and the speakers (WP-GP8, fix round WP-GP8F). Each
//! test of a control runs in the real layout of the editor at 1280 x 800, with the real key
//! bindings of the editor and the pointer.

use std::time::Duration;

use fn8_app::model::AppModel;
use fn8_app::screens::editor::speakers::{SpeakersPart, open_speaker_menu};
use fn8_app::screens::editor::state::{RenamePlace, SAVE_DELAY};
use fn8_app::screens::editor::subtitles::{STYLE_NAME_WIDTH, SubtitlesPart};
use fn8_app::screens::editor::video_subs::VideoSubsPart;
use fn8_app::screens::editor::{
    EditorEvent, EditorOrder, EditorState, EditorView, Selection, SpeakerRename, Workspace,
};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_subtitles::ModelState;
use fn8_types::config::BufferMode;
use fn8_types::edit::{
    ClipEdits, SPEAKER_COLORS, SubtitleKind, SubtitleLine, SubtitleStyle, SubtitleWord, Subtitles,
    Transcript, VoiceTrack,
};
use fn8_ui::types::{
    ExportOutput, ExportState, ExportTarget, JobKind, QueuedExport, SpeakerChange,
};
use fn8_ui::{AppEvent, Backend as _, UiEvent};
use gpui::{
    Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, px, size,
};

use crate::common::{self, EditorApp, editor_app};

/// A line of `words` from `start` to `end` ms, the words spread evenly.
fn line(start: u32, end: u32, words: &[&str], track: VoiceTrack, speaker: u8) -> SubtitleLine {
    let step = (end - start) / words.len() as u32;
    SubtitleLine {
        start_ms: start,
        end_ms: end,
        words: words
            .iter()
            .enumerate()
            .map(|(i, text)| SubtitleWord {
                text: (*text).into(),
                start_ms: start + step * i as u32,
                end_ms: start + step * (i as u32 + 1),
            })
            .collect(),
        track,
        speaker,
        unsure: None,
        share: None,
    }
}

/// The subtitles of the tests: the owner (1) and 2 Discord voices (2 and 3), each speaker in
/// its own color.
fn sample() -> Subtitles {
    let mut subtitles = Subtitles::from_lines(
        SubtitleStyle::default(),
        vec![
            line(1_000, 2_500, &["nice", "shot"], VoiceTrack::Mic, 1),
            line(
                3_000,
                5_000,
                &["he", "is", "low", "push"],
                VoiceTrack::Discord,
                2,
            ),
            line(6_000, 7_500, &["on", "me"], VoiceTrack::Discord, 3),
            line(8_000, 9_500, &["rotate", "B"], VoiceTrack::Discord, 2),
            // A line of speaker 3 that shares its time with a line of speaker 2.
            line(8_500, 9_800, &["wait"], VoiceTrack::Discord, 3),
        ],
    );
    for speaker in &mut subtitles.speakers {
        speaker.color = SPEAKER_COLORS[usize::from(speaker.number) - 1].into();
    }
    subtitles
}

/// The edits of the state.
fn edits(cx: &mut VisualTestContext, state: &Entity<EditorState>) -> ClipEdits {
    state.read_with(cx, |state, _| state.edits().cloned().expect("the edits"))
}

/// The words of line `index` of the state.
fn words(cx: &mut VisualTestContext, state: &Entity<EditorState>, index: usize) -> String {
    edits(cx, state)
        .subtitles
        .expect("subtitles")
        .lines
        .get(index)
        .map(SubtitleLine::text)
        .unwrap_or_default()
}

/// The count of the lines of the state.
fn line_count(cx: &mut VisualTestContext, state: &Entity<EditorState>) -> usize {
    edits(cx, state).subtitles.map_or(0, |s| s.lines.len())
}

/// The selection of the state.
fn selection(cx: &mut VisualTestContext, state: &Entity<EditorState>) -> Selection {
    state.read_with(cx, |s, _| s.selection())
}

/// The window at the size of the design: 1280 x 800.
fn real_size(cx: &mut VisualTestContext) {
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    cx.run_until_parked();
}

/// The debug selectors of the rows of the list of the lines.
const ROWS: [&str; 7] = [
    "sub-row-0",
    "sub-row-1",
    "sub-row-2",
    "sub-row-3",
    "sub-row-4",
    "sub-row-5",
    "sub-row-6",
];
/// The debug selectors of the name cells and the controls of the rows of the style.
const STYLE_ROWS: [(&str, &str); 5] = [
    ("sub-style-name-0", "sub-style-control-0"),
    ("sub-style-name-1", "sub-style-control-1"),
    ("sub-style-name-2", "sub-style-control-2"),
    ("sub-style-name-3", "sub-style-control-3"),
    ("sub-style-name-4", "sub-style-control-4"),
];

/// The motion of a menu (its shutter) ends, and the window draws again.
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// A click on the menu button `opener`, then on its item `item`, each with its motion.
fn pick(cx: &mut VisualTestContext, opener: &'static str, item: &'static str) {
    common::click(cx, opener);
    settle(cx);
    common::click(cx, item);
    settle(cx);
}

/// The editor of the first clip with the subtitles of [`sample`] in the tab `Subtitles`, in a
/// window of 1280 x 800.
fn subtitled(cx: &mut TestAppContext) -> EditorApp<'_> {
    let app = editor_app(cx);
    real_size(app.cx);
    let state = app.state.clone();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let mut next = state.edits().cloned().expect("the edits");
            next.subtitles = Some(sample());
            assert!(state.commit(Some(next), None, cx), "the subtitles");
            state.set_workspace(Workspace::Subtitles, cx);
        });
    });
    app.cx.run_until_parked();
    app
}

/// The view of the editor of the window `view`.
fn editor_view(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<EditorView> {
    view.read_with(cx, |view, _| view.screen_view(ScreenId::Editor).cloned())
        .expect("the editor")
        .downcast::<EditorView>()
        .expect("an editor view")
}

/// The part over the video.
fn video_subs(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<VideoSubsPart> {
    let editor = editor_view(cx, view);
    editor
        .read_with(cx, |editor, _| editor.parts().video_subs.clone())
        .downcast::<VideoSubsPart>()
        .expect("the part over the video")
}

/// The tab `Subtitles`.
fn subtitles_part(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<SubtitlesPart> {
    let editor = editor_view(cx, view);
    editor
        .read_with(cx, |editor, _| editor.parts().subtitles.clone())
        .downcast::<SubtitlesPart>()
        .expect("the tab Subtitles")
}

/// The tools row `Line`.
fn speakers_part(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<SpeakersPart> {
    let editor = editor_view(cx, view);
    editor
        .read_with(cx, |editor, _| editor.parts().speakers.clone())
        .downcast::<SpeakersPart>()
        .expect("the tools row")
}

/// Send a list of the queue to the model, as the backend does.
fn send(cx: &mut VisualTestContext, model: &Entity<AppModel>, jobs: Vec<QueuedExport>) {
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(AppEvent::Ui(UiEvent::Exports { jobs }), cx);
        });
    });
    cx.run_until_parked();
}

/// A subtitles job of `path` in `state`.
fn job(id: u64, path: &std::path::Path, kind: JobKind, state: ExportState) -> QueuedExport {
    QueuedExport {
        id,
        clip_path: path.to_path_buf(),
        target: ExportTarget::Fit20Mb,
        keyframe_copy: false,
        output: ExportOutput::Save,
        state,
        added_unix_ms: 0,
        run_now: false,
        kind,
    }
}

/// The end of a subtitles job that wrote its lines.
fn written(id: u64, path: &std::path::Path) -> QueuedExport {
    job(
        id,
        path,
        JobKind::Subtitles,
        ExportState::Transcribed {
            lines: 5,
            written: true,
            split: None,
        },
    )
}

/// The state of the speech model, as its event gives it.
fn set_model(cx: &mut VisualTestContext, model: &Entity<AppModel>, state: ModelState) {
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(AppEvent::Ui(UiEvent::SubtitleModel { model: state }), cx);
        });
    });
    cx.run_until_parked();
}

/// The tree has a node with the label `label`.
fn shows(cx: &mut VisualTestContext, label: &str) -> bool {
    common::tree(cx).contains(&format!("\"{label}\""))
}

/// What the engine gives for `change` on `before` (the fixture of `edit_speakers`).
fn engine(app: &EditorApp<'_>, before: &ClipEdits, change: SpeakerChange) -> ClipEdits {
    app.app
        .edit_speakers(&app.path, before.clone(), change)
        .expect("the engine changes the speakers")
        .edits
}

/// The path of the clip `index` of the mock (0 is the clip of [`editor_app`]).
fn clip_path(app: &EditorApp<'_>, index: usize) -> std::path::PathBuf {
    app.mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .remove(index)
        .meta
        .path
}

/// The stored lines of the clip at `path` on the mock.
fn stored_lines(app: &EditorApp<'_>, path: &std::path::Path) -> Option<Subtitles> {
    app.mock
        .clip_edits(path)
        .expect("the read")
        .and_then(|edits| edits.subtitles)
}

/// The transcript of [`sample`]: `Start` gives its lines at once.
fn transcript() -> Transcript {
    Transcript {
        lines: sample().lines,
        tracks: vec![VoiceTrack::Mic, VoiceTrack::Discord],
        split: None,
    }
}

/// Open the route `route` in the window (the shell opens it after the current update).
fn navigate(cx: &mut gpui::App, window: &mut gpui::Window, view: &Entity<AppView>, route: Route) {
    view.update(cx, |app, cx| app.navigate(route, window, cx));
}

/// A press and a release at `at` inside the current update: the tasks of the click wait.
fn click_now(window: &mut gpui::Window, cx: &mut gpui::App, at: Point<Pixels>) {
    window.dispatch_event(
        gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        }),
        cx,
    );
    window.dispatch_event(
        gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
        }),
        cx,
    );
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

/// Run the test clock until `done` or `limit` (a real thread of the export queue works).
fn poll_until(
    cx: &mut VisualTestContext,
    limit: Duration,
    done: impl Fn(&mut VisualTestContext) -> bool,
) -> bool {
    let start = std::time::Instant::now();
    while start.elapsed() < limit {
        cx.run_until_parked();
        if done(cx) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

/// The position of the subtitles in the style of the state.
fn position(cx: &mut VisualTestContext, state: &Entity<EditorState>) -> (f64, f64) {
    let style = edits(cx, state).subtitles.expect("subtitles").style;
    let position = style.block_position();
    (position.x, position.y)
}

#[gpui::test]
fn the_screen_opens(cx: &mut TestAppContext) {
    let (_, _, _, cx) = common::app(
        cx,
        Route::Editor {
            path: "C:/Users/Sam/Videos/fn8/Valorant.mp4".into(),
        },
        false,
    );
    assert!(common::tree(cx).contains("\"EDITOR\""));
}

#[gpui::test]
fn the_tab_shows_each_state_of_the_svelte_app(cx: &mut TestAppContext) {
    let EditorApp {
        model,
        state,
        path,
        cx,
        ..
    } = editor_app(cx);
    real_size(cx);
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        });
    });
    cx.run_until_parked();
    // No subtitles: `No subtitles` and `Start`.
    assert!(shows(cx, "No subtitles"), "{}", common::tree(cx));
    assert!(shows(cx, "Start"));
    // No model: its size, `Not downloaded` and `Download`.
    set_model(
        cx,
        &model,
        ModelState::None {
            download_bytes: 487_855_297,
            disk_bytes: 671_220_638,
        },
    );
    assert!(shows(cx, "Not downloaded"));
    assert!(shows(cx, "Download"));
    // A download: the percent and `Cancel`.
    set_model(
        cx,
        &model,
        ModelState::Downloading {
            done_bytes: 50_000_000,
            total_bytes: 100_000_000,
        },
    );
    assert!(shows(cx, "50%"));
    assert!(shows(cx, "Download progress"));
    assert!(shows(cx, "Cancel"));
    set_model(cx, &model, ModelState::Ready { disk_bytes: 1 });
    // A job that waits, then its 2 steps.
    send(
        cx,
        &model,
        vec![job(1, &path, JobKind::Subtitles, ExportState::Queued)],
    );
    assert!(shows(cx, "Queued"));
    let running = |step| ExportState::Running {
        done_ms: 15_000,
        total_ms: 30_000,
        step: Some(fn8_ui::types::SubtitlesStep {
            step,
            track: VoiceTrack::Discord,
            done_ms: 15_000,
            total_ms: 30_000,
        }),
    };
    send(
        cx,
        &model,
        vec![job(
            1,
            &path,
            JobKind::Subtitles,
            running(fn8_subtitles::JobStep::Transcribing),
        )],
    );
    assert!(shows(cx, "TRANSCRIBING"));
    assert!(shows(cx, "15.0/30.0 s · Discord"));
    send(
        cx,
        &model,
        vec![job(
            1,
            &path,
            JobKind::Subtitles,
            running(fn8_subtitles::JobStep::Splitting),
        )],
    );
    assert!(shows(cx, "SPLITTING VOICES"));
    assert!(shows(cx, "~50%"), "the split gives an estimate");
    // With lines: the style, the speaker of the selection, the head and the list.
    send(cx, &model, Vec::new());
    cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let mut next = state.edits().cloned().expect("the edits");
            next.subtitles = Some(sample());
            state.commit(Some(next), None, cx);
            state.select(Selection::Line(1), cx);
        });
    });
    cx.run_until_parked();
    for label in [
        "STYLE",
        "Word pop",
        "Font",
        "Highlight",
        "Lines",
        "Speaker 2",
        "he is low push",
    ] {
        assert!(shows(cx, label), "the workspace shows {label}");
    }
}

#[gpui::test]
fn a_failed_job_shows_subtitles_failed_and_retry_starts_again(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    real_size(app.cx);
    let (model, state, path) = (app.model.clone(), app.state.clone(), app.path.clone());
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        });
    });
    set_model(app.cx, &model, ModelState::Ready { disk_bytes: 1 });
    send(
        app.cx,
        &model,
        vec![job(
            3,
            &path,
            JobKind::Subtitles,
            ExportState::Failed {
                error: "the model stopped".into(),
            },
        )],
    );
    assert!(shows(app.cx, "Subtitles failed"));
    // `Retry` is `Start`: the stored transcript gives the lines at once.
    app.mock
        .set_transcript(&path, Some(&transcript()))
        .expect("the transcript");
    common::click(app.cx, "sub-retry");
    assert_eq!(line_count(app.cx, &state), 5, "the lines of the transcript");
}

#[gpui::test]
fn start_gives_the_lines_of_the_stored_transcript(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    real_size(app.cx);
    let (model, state, path) = (app.model.clone(), app.state.clone(), app.path.clone());
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        });
    });
    set_model(app.cx, &model, ModelState::Ready { disk_bytes: 1 });
    app.mock
        .set_transcript(&path, Some(&transcript()))
        .expect("the transcript");
    common::click(app.cx, "sub-start");
    assert_eq!(
        edits(app.cx, &state).subtitles.map(|s| s
            .lines
            .iter()
            .map(SubtitleLine::text)
            .collect::<Vec<_>>()),
        Some(sample().lines.iter().map(SubtitleLine::text).collect()),
        "the reply gives the lines"
    );
    assert!(shows(app.cx, "STYLE"), "the workspace shows");
}

#[gpui::test]
fn cancel_of_the_tab_cancels_the_job_of_the_clip(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let app = editor_app(cx);
    real_size(app.cx);
    let (model, state) = (app.model.clone(), app.state.clone());
    // A game records and `Wait for game` is on: the job of the queue waits.
    app.mock
        .set_subtitle_model(ModelState::Ready { disk_bytes: 1 });
    app.cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.ui.wait_for_game = true, cx);
        });
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        });
    });
    set_model(app.cx, &model, ModelState::Ready { disk_bytes: 1 });
    // No transcript: `Start` adds a job to the queue.
    common::click(app.cx, "sub-start");
    assert!(
        poll_until(app.cx, Duration::from_secs(10), |cx| shows(cx, "Queued")),
        "the job waits"
    );
    common::click(app.cx, "sub-cancel-job");
    assert!(
        poll_until(app.cx, Duration::from_secs(10), |cx| {
            model.read_with(cx, |m, cx| {
                m.jobs(cx)
                    .iter()
                    .any(|j| j.kind == JobKind::Subtitles && j.state == ExportState::Cancelled)
            })
        }),
        "Cancel cancelled the job"
    );
}

#[gpui::test]
fn five_cases_of_the_engine_give_the_same_edits_through_the_controls(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    // 1. A move of a line: a click on the row of line 1 (speaker 2), then on the cell 3.
    let before = edits(app.cx, &state);
    let expected = engine(
        &app,
        &before,
        SpeakerChange::MoveLines {
            lines: vec![1],
            speaker: 3,
        },
    );
    common::click(app.cx, "sub-row-1");
    assert_eq!(selection(app.cx, &state), Selection::Line(1), "a row click");
    common::click(app.cx, "line-speakers-segment-2");
    assert_eq!(edits(app.cx, &state), expected, "the move");
    // 2. A new speaker: a click on `New`.
    let before = edits(app.cx, &state);
    let Selection::Line(index) = selection(app.cx, &state) else {
        panic!("the moved line stays selected");
    };
    let expected = engine(
        &app,
        &before,
        SpeakerChange::NewSpeaker { lines: vec![index] },
    );
    common::click(app.cx, "line-new");
    assert_eq!(edits(app.cx, &state), expected, "the new speaker");
    // 3. A split of a line: its row, the playhead between `is` (3.5 s) and `low` (4.0 s),
    // then a click on `Split`: the second line starts at `low`.
    let before = edits(app.cx, &state);
    let split = before
        .subtitles
        .as_ref()
        .and_then(|s| s.lines.iter().position(|l| l.text() == "he is low push"))
        .expect("the line");
    common::click(app.cx, ROWS[split]);
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.seek(3_900.0, cx)));
    app.cx.run_until_parked();
    let expected = engine(
        &app,
        &before,
        SpeakerChange::SplitLine {
            line: split,
            word: 2,
        },
    );
    common::click(app.cx, "line-split");
    assert_eq!(edits(app.cx, &state), expected, "the split");
    // 4. A rename: `More`, `Rename`, the name, Enter.
    let before = edits(app.cx, &state);
    let speaker = state.read_with(app.cx, |s, _| {
        fn8_app::screens::editor::speakers::current_speaker(s).expect("a speaker")
    });
    let expected = engine(
        &app,
        &before,
        SpeakerChange::Rename {
            speaker,
            name: "Mira".into(),
        },
    );
    pick(app.cx, "speaker-more-button", "speaker-more-menu-item-0");
    app.cx.simulate_input("Mira");
    common::keys(app.cx, "enter");
    assert_eq!(edits(app.cx, &state), expected, "the rename");
    assert_eq!(state.read_with(app.cx, |s, _| s.rename()), None);
    // 5. A merge: `More`, `Merge into`, then a click on the first other speaker.
    let before = edits(app.cx, &state);
    let into = before
        .subtitles
        .as_ref()
        .and_then(|s| {
            fn8_view::speakers::lane_speakers(Some(s))
                .into_iter()
                .map(|sp| sp.number)
                .find(|&n| n != speaker)
        })
        .expect("another speaker");
    let expected = engine(
        &app,
        &before,
        SpeakerChange::Merge {
            from: speaker,
            into,
        },
    );
    pick(app.cx, "speaker-more-button", "speaker-more-menu-item-4");
    assert_eq!(
        common::count_nodes(app.cx, "Menu", Some("Merge into")),
        1,
        "the list Merge into"
    );
    common::click(app.cx, "speaker-more-menu-item-0");
    settle(app.cx);
    assert_eq!(edits(app.cx, &state), expected, "the merge");
    let snack = app.model.read_with(app.cx, |model, cx| {
        model.snack(cx).map(|s| s.text.to_string())
    });
    assert_eq!(snack.as_deref(), Some("Merged"));
    // Each change is 1 undo step, and undo keeps the selected line.
    let selected = selection(app.cx, &state);
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.undo(cx)));
    assert_eq!(edits(app.cx, &state), before, "1 step");
    assert_eq!(selection(app.cx, &state), selected);
}

#[gpui::test]
fn five_cases_of_the_engine_give_the_same_edits_with_the_keys(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    // 1. A move: the list has the focus, Down selects line 1, then the key 3.
    let before = edits(app.cx, &state);
    let expected = engine(
        &app,
        &before,
        SpeakerChange::MoveLines {
            lines: vec![1],
            speaker: 3,
        },
    );
    common::click(app.cx, "sub-row-0");
    common::keys(app.cx, "down");
    assert_eq!(selection(app.cx, &state), Selection::Line(1), "Down");
    common::keys(app.cx, "3");
    assert_eq!(edits(app.cx, &state), expected, "the move");
    // 2. A new speaker: the key of the first free number.
    let before = edits(app.cx, &state);
    let Selection::Line(index) = selection(app.cx, &state) else {
        panic!("the moved line stays selected");
    };
    let free = before
        .subtitles
        .as_ref()
        .and_then(fn8_subtitles::speakers::first_free)
        .expect("a free number");
    let expected = engine(
        &app,
        &before,
        SpeakerChange::NewSpeaker { lines: vec![index] },
    );
    common::keys(app.cx, &free.to_string());
    assert_eq!(edits(app.cx, &state), expected, "the new speaker");
    // 3. A split: Shift+Enter at the playhead.
    let before = edits(app.cx, &state);
    let split = before
        .subtitles
        .as_ref()
        .and_then(|s| s.lines.iter().position(|l| l.text() == "he is low push"))
        .expect("the line");
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(split), cx);
            state.seek(3_900.0, cx);
        });
    });
    app.cx.run_until_parked();
    let expected = engine(
        &app,
        &before,
        SpeakerChange::SplitLine {
            line: split,
            word: 2,
        },
    );
    common::keys(app.cx, "shift-enter");
    assert_eq!(edits(app.cx, &state), expected, "the split");
    // 4. A rename: Enter on the name starts the typing, Enter ends it.
    let before = edits(app.cx, &state);
    let speaker = state.read_with(app.cx, |s, _| {
        fn8_app::screens::editor::speakers::current_speaker(s).expect("a speaker")
    });
    let expected = engine(
        &app,
        &before,
        SpeakerChange::Rename {
            speaker,
            name: "Mira".into(),
        },
    );
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_rename(
                Some(SpeakerRename {
                    speaker,
                    place: RenamePlace::Panel,
                }),
                cx,
            );
        });
    });
    app.cx.run_until_parked();
    app.cx.simulate_input("Mira");
    common::keys(app.cx, "enter");
    assert_eq!(edits(app.cx, &state), expected, "the rename");
    // 5. A merge: the menu `More`, End goes to `Merge into`, Enter opens its list, and the key
    // of a speaker takes it.
    let before = edits(app.cx, &state);
    let into = before
        .subtitles
        .as_ref()
        .and_then(|s| {
            fn8_view::speakers::lane_speakers(Some(s))
                .into_iter()
                .map(|sp| sp.number)
                .find(|&n| n != speaker && n != 1)
        })
        .expect("another speaker");
    let expected = engine(
        &app,
        &before,
        SpeakerChange::Merge {
            from: speaker,
            into,
        },
    );
    common::click(app.cx, "speaker-more-button");
    settle(app.cx);
    common::keys(app.cx, "end enter");
    assert_eq!(
        common::focused_name(app.cx).as_deref(),
        Some("Merge into"),
        "the list has the focus"
    );
    common::keys(app.cx, &into.to_string());
    assert_eq!(edits(app.cx, &state), expected, "the merge");
}

#[gpui::test]
fn each_item_of_the_speaker_menu_takes_a_click(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    common::click(app.cx, "sub-row-1");
    let hidden = |cx: &mut VisualTestContext, n: u8| {
        edits(cx, &state).subtitles.is_some_and(|s| s.is_hidden(n))
    };
    // `Hide`.
    pick(app.cx, "speaker-more-button", "speaker-more-menu-item-1");
    assert!(hidden(app.cx, 2), "Hide");
    // `Show`, then `Show only`.
    pick(app.cx, "speaker-more-button", "speaker-more-menu-item-1");
    assert!(!hidden(app.cx, 2), "Show");
    pick(app.cx, "speaker-more-button", "speaker-more-menu-item-2");
    assert!(
        hidden(app.cx, 1) && hidden(app.cx, 3) && !hidden(app.cx, 2),
        "Show only"
    );
    // `Rename` starts the typing of the name in the panel.
    pick(app.cx, "speaker-more-button", "speaker-more-menu-item-0");
    assert_eq!(
        state.read_with(app.cx, |s, _| s.rename()),
        Some(SpeakerRename {
            speaker: 2,
            place: RenamePlace::Panel
        })
    );
    common::keys(app.cx, "escape");
    assert!(!state.read_with(app.cx, |s, _| s.speaker_menu()), "closed");
}

#[gpui::test]
fn the_name_of_a_speaker_takes_enter_esc_24_characters_and_a_voice(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    // A voice that fn8 remembers, for the list below the name: the workspace reads the voices
    // when it opens.
    let mira = app
        .mock
        .voices()
        .voice_for_name("Mira", "#33E0FF")
        .expect("a voice");
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Export, cx);
            state.set_workspace(Workspace::Subtitles, cx);
            state.select(Selection::Line(1), cx);
        });
    });
    app.cx.run_until_parked();
    // Enter on the name starts the typing; Esc ends it with no change.
    let before = edits(app.cx, &state);
    common::click(app.cx, "speaker-name-2");
    common::keys(app.cx, "enter");
    assert!(
        state.read_with(app.cx, |s, _| s.rename().is_some()),
        "Enter starts the typing"
    );
    app.cx.simulate_input("Zed");
    common::keys(app.cx, "escape");
    assert_eq!(edits(app.cx, &state), before, "Esc changes nothing");
    assert_eq!(state.read_with(app.cx, |s, _| s.rename()), None);
    // 24 characters at most.
    common::keys(app.cx, "enter");
    app.cx.simulate_input("abcdefghijklmnopqrstuvwxyz0123");
    common::keys(app.cx, "enter");
    let name = state.read_with(app.cx, |s, _| {
        s.edits()
            .and_then(|e| e.subtitles.as_ref())
            .and_then(|s| s.speaker(2))
            .and_then(|sp| sp.name.clone())
    });
    assert_eq!(
        name.as_deref(),
        Some("abcdefghijklmnopqrstuvwx"),
        "24 characters"
    );
    // A voice of the list takes the name: Down, then Enter.
    let before = edits(app.cx, &state);
    let expected = engine(
        &app,
        &before,
        SpeakerChange::TakeVoice {
            speaker: 2,
            voice: mira.clone(),
        },
    );
    common::keys(app.cx, "enter");
    common::keys(app.cx, "ctrl-a backspace");
    app.cx.simulate_input("mi");
    common::keys(app.cx, "down enter");
    assert_eq!(edits(app.cx, &state), expected, "the voice of the list");
}

#[gpui::test]
fn a_store_that_comes_while_a_job_writes_its_lines_waits(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    let (model, state, path, duration) = (
        app.model.clone(),
        app.state.clone(),
        app.path.clone(),
        app.duration,
    );
    // An edit of the user waits for its store.
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let next = fn8_view::edits::set_handles(
                state.edits().expect("the edits"),
                1_000.0,
                duration - 1_000.0,
            );
            assert!(state.commit(next, Some("handles"), cx));
        });
    });
    // The job writes its lines into the stored edits and its transcript, then ends.
    let lines = sample();
    let mut job_edits = app
        .mock
        .clip_edits(&path)
        .expect("the read")
        .unwrap_or_else(|| ClipEdits::new(duration as u32));
    job_edits.subtitles = Some(lines.clone());
    app.mock
        .set_clip_edits(&path, Some(&job_edits))
        .expect("the job writes");
    app.mock
        .set_transcript(&path, Some(&transcript()))
        .expect("the transcript");
    app.cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(
                AppEvent::Ui(UiEvent::Exports {
                    jobs: vec![written(7, &path)],
                }),
                cx,
            );
        });
    });
    // A store comes while the part reads the lines (the hold is on: it writes nothing).
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| state.flush(cx)).detach();
    });
    app.cx.run_until_parked();
    assert_eq!(
        stored_lines(&app, &path).as_ref(),
        Some(&lines),
        "the store during the read kept the lines of the job"
    );
    app.cx.executor().advance_clock(SAVE_DELAY * 3);
    app.cx.run_until_parked();
    let shown = edits(app.cx, &state);
    assert_eq!(
        shown.subtitles.as_ref(),
        Some(&lines),
        "the lines of the job"
    );
    assert_eq!(shown.start_ms, 1_000, "the edit of the user stays");
    let stored = app
        .mock
        .clip_edits(&path)
        .expect("the read")
        .expect("stored");
    assert_eq!(
        stored.subtitles.as_ref(),
        Some(&lines),
        "stored after the hold"
    );
    assert_eq!(stored.start_ms, 1_000);
    assert!(
        state.read_with(app.cx, |s, _| s.transcript().is_some()),
        "the transcript"
    );
}

#[gpui::test]
fn a_job_that_ends_before_the_stored_edits_came_gives_its_lines_after_them(
    cx: &mut TestAppContext,
) {
    let app = editor_app(cx);
    let (model, state, path, duration) = (
        app.model.clone(),
        app.state.clone(),
        app.path.clone(),
        app.duration,
    );
    let card = app
        .mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the clips")
        .remove(0);
    // The clip opens again: the stored edits are not read yet.
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| state.open(path.clone(), cx));
    });
    app.cx.run_until_parked();
    // The job wrote its lines after the read of the open, and ends before that read came.
    let mut job_edits = ClipEdits::new(duration as u32);
    job_edits.subtitles = Some(sample());
    app.mock
        .set_clip_edits(&path, Some(&job_edits))
        .expect("the job writes");
    send(app.cx, &model, vec![written(9, &path)]);
    // The card and the stored edits come in 1 update, as `EditorView::opened` gives them.
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_card(card, cx);
            state.set_loaded(&path, None, cx);
        });
    });
    app.cx.run_until_parked();
    assert_eq!(
        edits(app.cx, &state).subtitles,
        Some(sample()),
        "the lines of the job after the stored edits"
    );
}

#[gpui::test]
fn the_subtitles_over_the_video_draw_only_when_the_shown_text_changes(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    let part = video_subs(app.cx, &app.view);
    let at = |cx: &mut VisualTestContext, ms: f64| {
        cx.update(|_, cx| state.update(cx, |state, cx| state.set_playhead(ms, cx)));
        cx.run_until_parked();
    };
    at(app.cx, 3_100.0);
    let shown = app.cx.update(|_, cx| part.read(cx).shown_text(cx));
    assert_eq!(shown, ["he is low push"]);
    let draws = app.cx.update(|_, cx| part.read(cx).draws());
    // The player plays inside the same line: no frame of the part.
    for ms in [3_200.0, 3_600.0, 4_200.0, 4_900.0] {
        at(app.cx, ms);
    }
    assert_eq!(
        app.cx.update(|_, cx| part.read(cx).draws()),
        draws,
        "no draw"
    );
    // A new selection changes nothing that the part draws.
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| state.select(Selection::Line(2), cx));
    });
    app.cx.run_until_parked();
    assert_eq!(
        app.cx.update(|_, cx| part.read(cx).draws()),
        draws,
        "no draw for a selection"
    );
    // The next line: 1 draw.
    at(app.cx, 6_100.0);
    assert_eq!(app.cx.update(|_, cx| part.read(cx).draws()), draws + 1);
    assert_eq!(
        app.cx.update(|_, cx| part.read(cx).shown_text(cx)),
        ["on me"]
    );
    // 2 speakers at once: 2 stacked lines, the lower slot first.
    at(app.cx, 8_600.0);
    assert_eq!(
        app.cx.update(|_, cx| part.read(cx).shown_text(cx)),
        ["rotate B", "wait"]
    );
    // Word pop: a group of words, and each new current word draws again.
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let mut next = state.edits().cloned().expect("the edits");
            if let Some(s) = next.subtitles.as_mut() {
                s.style.kind = SubtitleKind::Pop;
            }
            state.commit(Some(next), None, cx);
        });
    });
    at(app.cx, 3_100.0);
    let pop = app.cx.update(|_, cx| part.read(cx).draws());
    at(app.cx, 3_600.0);
    assert_eq!(
        app.cx.update(|_, cx| part.read(cx).draws()),
        pop + 1,
        "a new current word"
    );
}

#[gpui::test]
fn undo_of_a_split_of_the_last_line_shows_the_lines_of_after_the_undo(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    let part = video_subs(app.cx, &app.view);
    // A last line of 3 words, selected, the playhead between its first and second word.
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let mut next = state.edits().cloned().expect("the edits");
            if let Some(s) = next.subtitles.as_mut() {
                s.lines.push(line(
                    10_000,
                    12_000,
                    &["go", "go", "now"],
                    VoiceTrack::Mic,
                    1,
                ));
            }
            state.commit(Some(next), None, cx);
            state.select(Selection::Line(5), cx);
            state.seek(10_900.0, cx);
        });
    });
    app.cx.run_until_parked();
    assert!(
        app.cx
            .update(|_, cx| state.read(cx).picture_size().width > px(0.0)),
        "the layout sized the picture"
    );
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| state.order(EditorOrder::SplitLine, cx));
    });
    app.cx.run_until_parked();
    assert_eq!(line_count(app.cx, &state), 7, "the split");
    assert_eq!(selection(app.cx, &state), Selection::Line(6));
    // Undo: the selected line 6 is past the end of the 6 lines.
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.undo(cx)));
    app.cx.run_until_parked();
    assert_eq!(line_count(app.cx, &state), 6);
    assert_eq!(
        app.cx.update(|_, cx| part.read(cx).shown_text(cx)),
        ["go go now"],
        "the block shows the lines of after the undo"
    );
}

#[gpui::test]
fn a_click_selects_a_double_click_types_and_a_drag_moves(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.set_playhead(3_100.0, cx)));
    app.cx.run_until_parked();
    common::click(app.cx, "video-subs-1");
    assert_eq!(selection(app.cx, &state), Selection::Line(1));
    // The arrow keys move the position in steps of 1%.
    common::keys(app.cx, "left");
    assert_eq!(
        position(app.cx, &state),
        (0.5, 0.92),
        "snapped to the center"
    );
    common::keys(app.cx, "up");
    assert_eq!(position(app.cx, &state), (0.5, 0.91));
    // A drag with the button down moves both slots with the pointer.
    let at = common::center(app.cx, "video-subs-1");
    let picture = app.cx.update(|_, cx| state.read(cx).picture_size());
    app.cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    let to = at - gpui::point(px(0.0), picture.height * 0.2);
    app.cx.simulate_event(gpui::MouseMoveEvent {
        position: to,
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::none(),
    });
    app.cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: to,
        modifiers: Modifiers::none(),
        click_count: 1,
    });
    let (_, y) = position(app.cx, &state);
    assert!((y - 0.71).abs() < 0.011, "the drag moved the block up: {y}");
    // A double click types the line in the tab.
    let at = common::center(app.cx, "video-subs-1");
    app.cx.simulate_click(at, Modifiers::none());
    app.cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    app.cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 2,
    });
    assert!(state.read_with(app.cx, |s, _| s.editing()), "the typing");
    assert!(shows(app.cx, "Words of line 2"));
}

#[gpui::test]
fn a_move_with_the_button_up_ends_the_drag_of_the_block(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.set_playhead(3_100.0, cx)));
    app.cx.run_until_parked();
    let at = common::center(app.cx, "video-subs-1");
    // The press starts a drag; its release went to another window (Alt+Tab).
    app.cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    let before = position(app.cx, &state);
    for dy in [40.0, 80.0] {
        app.cx.simulate_event(gpui::MouseMoveEvent {
            position: at - gpui::point(px(0.0), px(dy)),
            pressed_button: None,
            modifiers: Modifiers::none(),
        });
    }
    assert_eq!(
        position(app.cx, &state),
        before,
        "the pointer moves nothing"
    );
}

#[gpui::test]
fn space_and_enter_on_the_block_act_as_in_the_editor(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.set_playhead(3_100.0, cx)));
    app.cx.run_until_parked();
    common::click(app.cx, "video-subs-1");
    let before = position(app.cx, &state);
    // Enter types the selected line (`EditLine` of the editor).
    common::keys(app.cx, "enter");
    assert!(state.read_with(app.cx, |s, _| s.editing()), "Enter types");
    assert_eq!(position(app.cx, &state), before);
}

#[gpui::test]
fn the_typing_of_a_line_changes_its_words_splits_at_the_caret_and_ends(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.set_editing(true, cx);
        });
    });
    app.cx.run_until_parked();
    // The words follow each change; the caret word is the place of `Split`.
    common::keys(app.cx, "end");
    app.cx.simulate_input(" now");
    assert_eq!(words(app.cx, &state, 1), "he is low push now");
    assert_eq!(state.read_with(app.cx, |s, _| s.caret_word()), Some(5));
    // Shift+Enter splits before the word at the caret; the typing goes on in the new line.
    common::keys(app.cx, "home right right right right right shift-enter");
    assert_eq!(words(app.cx, &state, 1), "he is");
    assert_eq!(words(app.cx, &state, 2), "low push now");
    assert_eq!(selection(app.cx, &state), Selection::Line(2));
    assert!(
        state.read_with(app.cx, |s, _| s.editing()),
        "the typing goes on"
    );
    app.cx.simulate_input("!");
    assert_eq!(words(app.cx, &state, 2), "low push now!");
    // Enter ends the typing; a typed line with no words goes away at Esc.
    common::keys(app.cx, "enter");
    assert!(!state.read_with(app.cx, |s, _| s.editing()));
    let count = line_count(app.cx, &state);
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.set_editing(true, cx)));
    app.cx.run_until_parked();
    common::keys(app.cx, "ctrl-a backspace escape");
    assert_eq!(line_count(app.cx, &state), count - 1, "the empty line went");
}

#[gpui::test]
fn delete_at_the_end_joins_and_the_field_has_the_joined_words(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.set_editing(true, cx);
        });
    });
    app.cx.run_until_parked();
    // Line 1 (speaker 2), the caret at its end: Delete joins line 3 of speaker 2.
    common::keys(app.cx, "end delete");
    assert_eq!(words(app.cx, &state, 1), "he is low push rotate B");
    // The next letter keeps the joined words.
    app.cx.simulate_input("x");
    assert_eq!(words(app.cx, &state, 1), "he is low push rotate Bx");
}

#[gpui::test]
fn backspace_at_the_start_joins_the_line_before_of_its_speaker(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(3), cx);
            state.set_editing(true, cx);
        });
    });
    app.cx.run_until_parked();
    common::keys(app.cx, "home backspace");
    assert_eq!(words(app.cx, &state, 1), "he is low push rotate B");
    assert_eq!(line_count(app.cx, &state), 4);
    assert_eq!(selection(app.cx, &state), Selection::Line(1));
    assert!(
        state.read_with(app.cx, |s, _| s.editing()),
        "the typing goes on"
    );
    app.cx.simulate_input("x");
    assert_eq!(words(app.cx, &state, 1), "he is low push rotate Bx");
}

#[gpui::test]
fn up_and_down_keep_the_typing_and_an_empty_line_goes(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.set_editing(true, cx);
        });
    });
    app.cx.run_until_parked();
    // Down: the next line, still typed (spec section 18.9 rule 1).
    common::keys(app.cx, "down");
    assert_eq!(selection(app.cx, &state), Selection::Line(2));
    assert!(state.read_with(app.cx, |s, _| s.editing()));
    // A typed line with no words goes away; Up then types the line before it.
    common::keys(app.cx, "ctrl-a backspace up");
    assert_eq!(line_count(app.cx, &state), 4, "the empty line went");
    assert_eq!(selection(app.cx, &state), Selection::Line(1));
    assert_eq!(words(app.cx, &state, 1), "he is low push");
    assert!(state.read_with(app.cx, |s, _| s.editing()));
}

#[gpui::test]
fn split_with_the_mouse_keeps_the_typing_and_splits_at_the_caret(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    // The window has the focus of Windows, so a field hears that it lost the focus.
    app.cx.update(|window, _| window.activate_window());
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.set_editing(true, cx);
        });
    });
    app.cx.run_until_parked();
    // The caret after `is`; the playhead stays at the start of the line.
    common::keys(app.cx, "home right right right right right");
    assert_eq!(state.read_with(app.cx, |s, _| s.caret_word()), Some(2));
    // The press and the release in 2 frames, as a hand does: a focus that the press moved
    // ends the typing before the release.
    let at = common::center(app.cx, "line-split");
    app.cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    app.cx.update(|window, _| window.refresh());
    app.cx.run_until_parked();
    // The press shows the pressed look of `Split`, also with no focus (C2 of WP-GP8F).
    let row = speakers_part(app.cx, &app.view);
    assert_eq!(
        row.read_with(app.cx, |row, _| row.pressed()),
        Some("line-split")
    );
    app.cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
    });
    assert_eq!(row.read_with(app.cx, |row, _| row.pressed()), None);
    assert_eq!(words(app.cx, &state, 1), "he is");
    assert_eq!(words(app.cx, &state, 2), "low push");
    assert!(
        state.read_with(app.cx, |s, _| s.editing()),
        "the typing goes on"
    );
    app.cx.simulate_input("x");
    assert_eq!(words(app.cx, &state, 2), "low pushx");
}

#[gpui::test]
fn split_takes_the_playhead_of_the_press(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    common::click(app.cx, "sub-row-1");
    let at = |cx: &mut VisualTestContext, ms: f64| {
        cx.update(|_, cx| state.update(cx, |state, cx| state.set_playhead(ms, cx)));
        cx.run_until_parked();
    };
    at(app.cx, 3_100.0);
    // The pointer presses `Split` (the row draws for its hover), the playhead moves on inside
    // the line, then the release: the split is before the word of the playhead at the press.
    let split = common::center(app.cx, "line-split");
    app.cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: split,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    at(app.cx, 4_100.0);
    let before = edits(app.cx, &state);
    let line = before.subtitles.as_ref().expect("subtitles").lines[1].clone();
    let word = fn8_view::subtitles::split_word_at(&line, 4_100.0).expect("a word");
    assert_ne!(
        Some(word),
        fn8_view::subtitles::split_word_at(&line, 3_100.0),
        "another word than at the draw"
    );
    let expected = engine(&app, &before, SpeakerChange::SplitLine { line: 1, word });
    app.cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: split,
        modifiers: Modifiers::none(),
        click_count: 1,
    });
    assert_eq!(
        edits(app.cx, &state),
        expected,
        "the split at the playhead of the press"
    );
}

#[gpui::test]
fn split_turns_on_and_off_with_the_playhead(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let (state, view) = (app.state.clone(), app.view.clone());
    common::click(app.cx, "sub-row-1");
    let row = speakers_part(app.cx, &view);
    let split_on = |cx: &mut VisualTestContext| {
        let before = line_count(cx, &state);
        common::click(cx, "line-split");
        let after = line_count(cx, &state);
        if after != before {
            cx.update(|_, cx| {
                state.update(cx, |state, cx| {
                    state.undo(cx);
                    state.select(Selection::Line(1), cx);
                })
            });
            cx.run_until_parked();
        }
        after != before
    };
    let at = |cx: &mut VisualTestContext, ms: f64| {
        cx.update(|_, cx| state.update(cx, |state, cx| state.set_playhead(ms, cx)));
        cx.run_until_parked();
    };
    // The row click put the playhead at the start of the line: `Split` is on.
    assert!(split_on(app.cx), "on at the start of the line");
    // In the last word no word follows: off, and the row drew once for it.
    let draws = app.cx.update(|_, cx| row.read(cx).draws());
    at(app.cx, 4_600.0);
    assert_eq!(
        app.cx.update(|_, cx| row.read(cx).draws()),
        draws + 1,
        "the row drew for Split"
    );
    assert!(!split_on(app.cx), "off in the last word");
    // A seek into the third word: on again.
    at(app.cx, 4_100.0);
    assert!(split_on(app.cx), "on after the seek");
}

#[gpui::test]
fn the_list_keeps_only_its_own_keys(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    common::click(app.cx, "sub-row-1");
    let playhead = |cx: &mut VisualTestContext| state.read_with(cx, |s, cx| s.playhead_ms(cx));
    let before = playhead(app.cx);
    // Right and Left seek, as everywhere in the editor.
    common::keys(app.cx, "right");
    assert_eq!(playhead(app.cx), before + 1_000.0, "Right seeks");
    common::keys(app.cx, "left");
    assert_eq!(playhead(app.cx), before);
    // Down and Enter stay keys of the list.
    common::keys(app.cx, "down");
    assert_eq!(selection(app.cx, &state), Selection::Line(2));
    common::keys(app.cx, "enter");
    assert!(state.read_with(app.cx, |s, _| s.editing()), "Enter types");
}

#[gpui::test]
fn join_and_remove_of_the_tools_row_take_a_click(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    common::click(app.cx, "sub-row-1");
    common::click(app.cx, "line-join");
    assert_eq!(words(app.cx, &state, 1), "he is low push rotate B");
    assert_eq!(selection(app.cx, &state), Selection::Line(1));
    common::click(app.cx, "line-remove");
    assert_eq!(line_count(app.cx, &state), 3);
    assert_eq!(selection(app.cx, &state), Selection::None);
    // No line: `Remove` is off.
    common::click(app.cx, "line-remove");
    assert_eq!(line_count(app.cx, &state), 3, "Remove with no line");
}

#[gpui::test]
fn the_tools_row_and_the_filter_follow_the_selection(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    // The filter: the lines of speaker 2 (the items: All, a separator, 1, 2, 3).
    common::click(app.cx, "sub-row-2");
    pick(app.cx, "sub-filter", "sub-filter-menu-item-3");
    assert_eq!(
        state.read_with(app.cx, |s, _| s.line_filter()),
        fn8_view::speakers::LineFilter::Speaker(2)
    );
    assert!(shows(app.cx, "2/5"), "the count of the filter");
    assert_eq!(
        selection(app.cx, &state),
        Selection::None,
        "a line out of the list is no longer selected"
    );
    // H hides the current speaker, Shift+H shows only it.
    common::click(app.cx, "sub-row-3");
    common::keys(app.cx, "h");
    let hidden = |cx: &mut VisualTestContext, n: u8| {
        edits(cx, &state).subtitles.is_some_and(|s| s.is_hidden(n))
    };
    assert!(hidden(app.cx, 2), "H");
    common::keys(app.cx, "shift-h");
    assert!(
        !hidden(app.cx, 2) && hidden(app.cx, 1) && hidden(app.cx, 3),
        "Shift+H"
    );
    // A move to another speaker leaves the list of the filter: the next line is selected.
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.order(EditorOrder::MoveLine(3), cx);
        });
    });
    app.cx.run_until_parked();
    let Selection::Line(next) = selection(app.cx, &state) else {
        panic!("the next line");
    };
    assert_eq!(words(app.cx, &state, next), "rotate B");
}

#[gpui::test]
fn the_speaker_menu_closes_when_the_speaker_block_goes(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.set_speaker_menu(true, cx);
        });
    });
    app.cx.run_until_parked();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| state.select(Selection::None, cx));
    });
    app.cx.run_until_parked();
    assert!(
        !state.read_with(app.cx, |s, _| s.speaker_menu()),
        "no speaker, no menu"
    );
    // The next selected line does not open it.
    common::click(app.cx, "sub-row-2");
    assert_eq!(common::count_nodes(app.cx, "Menu", None), 0);
}

#[gpui::test]
fn the_voices_are_read_when_the_lines_arrive_in_the_open_tab(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    let state = app.state.clone();
    app.mock
        .voices()
        .voice_for_name("Mira", "#33E0FF")
        .expect("a voice");
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        });
    });
    app.cx.run_until_parked();
    assert!(state.read_with(app.cx, |s, _| s.voices().is_empty()));
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let mut next = state.edits().cloned().expect("the edits");
            next.subtitles = Some(sample());
            state.commit(Some(next), None, cx);
        });
    });
    app.cx.run_until_parked();
    assert_eq!(
        state.read_with(app.cx, |s, _| s.voices().len()),
        1,
        "the workspace opened: the voices"
    );
}

#[gpui::test]
fn a_download_that_ends_after_another_clip_opened_starts_nothing(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    real_size(app.cx);
    let (model, state, view, path) = (
        app.model.clone(),
        app.state.clone(),
        app.view.clone(),
        app.path.clone(),
    );
    let other = clip_path(&app, 1);
    for clip in [&path, &other] {
        app.mock
            .set_transcript(clip, Some(&transcript()))
            .expect("a transcript");
    }
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        });
    });
    set_model(
        app.cx,
        &model,
        ModelState::None {
            download_bytes: 1,
            disk_bytes: 1,
        },
    );
    // `Download` on clip A; the real backend sends `Downloading` while the call runs.
    let at = common::center(app.cx, "sub-download");
    app.cx.update(|window, cx| {
        click_now(window, cx, at);
        model.update(cx, |m, cx| {
            m.handle_event(
                AppEvent::Ui(UiEvent::SubtitleModel {
                    model: ModelState::Downloading {
                        done_bytes: 1,
                        total_bytes: 2,
                    },
                }),
                cx,
            );
        });
    });
    app.cx.run_until_parked();
    assert!(stored_lines(&app, &path).is_none(), "still downloading");
    // Clip B opens, then the download ends.
    app.cx.update(|window, cx| {
        navigate(
            cx,
            window,
            &view,
            Route::Editor {
                path: other.clone(),
            },
        )
    });
    app.cx.run_until_parked();
    set_model(app.cx, &model, ModelState::Ready { disk_bytes: 1 });
    assert!(stored_lines(&app, &other).is_none(), "no job for clip B");
    assert!(
        edits(app.cx, &state).subtitles.is_none(),
        "no lines in clip B"
    );
}

#[gpui::test]
fn a_download_that_ends_after_the_leave_starts_nothing(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    real_size(app.cx);
    let (model, state, view, path) = (
        app.model.clone(),
        app.state.clone(),
        app.view.clone(),
        app.path.clone(),
    );
    app.mock
        .set_transcript(&path, Some(&transcript()))
        .expect("a transcript");
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        });
    });
    set_model(
        app.cx,
        &model,
        ModelState::None {
            download_bytes: 1,
            disk_bytes: 1,
        },
    );
    let at = common::center(app.cx, "sub-download");
    app.cx.update(|window, cx| {
        click_now(window, cx, at);
        model.update(cx, |m, cx| {
            m.handle_event(
                AppEvent::Ui(UiEvent::SubtitleModel {
                    model: ModelState::Downloading {
                        done_bytes: 1,
                        total_bytes: 2,
                    },
                }),
                cx,
            );
        });
    });
    app.cx.run_until_parked();
    // The user goes to the Library; the download ends during the next match.
    app.cx
        .update(|window, cx| navigate(cx, window, &view, Route::Library));
    app.cx.run_until_parked();
    set_model(app.cx, &model, ModelState::Ready { disk_bytes: 1 });
    assert!(
        stored_lines(&app, &path).is_none(),
        "no job after the leave"
    );
}

#[gpui::test]
fn a_late_downloading_reply_keeps_a_newer_failure(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    real_size(app.cx);
    let (model, state) = (app.model.clone(), app.state.clone());
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        });
    });
    set_model(
        app.cx,
        &model,
        ModelState::None {
            download_bytes: 1,
            disk_bytes: 1,
        },
    );
    let failed = ModelState::Failed {
        reason: fn8_subtitles::DownloadFailure::Network,
        download_bytes: 1,
        disk_bytes: 1,
    };
    let at = common::center(app.cx, "sub-download");
    app.cx.update(|window, cx| {
        click_now(window, cx, at);
        // A fast failure: its event comes before the reply of the call.
        model.update(cx, |m, cx| {
            m.handle_event(AppEvent::Ui(UiEvent::SubtitleModel { model: failed }), cx);
        });
    });
    app.cx.run_until_parked();
    assert_eq!(
        model.read_with(app.cx, |m, cx| m.models(cx).speech),
        Some(failed),
        "the newer event stays"
    );
    assert!(shows(app.cx, "Download failed"));
}

#[gpui::test]
fn a_late_reply_of_start_changes_nothing_of_the_next_clip(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    let (model, state, view, path) = (
        app.model.clone(),
        app.state.clone(),
        app.view.clone(),
        app.path.clone(),
    );
    let other = clip_path(&app, 1);
    app.mock
        .set_transcript(&path, Some(&transcript()))
        .expect("a transcript");
    set_model(app.cx, &model, ModelState::Ready { disk_bytes: 1 });
    let part = subtitles_part(app.cx, &view);
    // `Start` on clip A, and Page Down opens clip B before the reply.
    app.cx.update(|window, cx| {
        part.update(cx, |part, cx| part.start(cx));
        navigate(
            cx,
            window,
            &view,
            Route::Editor {
                path: other.clone(),
            },
        );
    });
    app.cx.run_until_parked();
    assert_eq!(
        state.read_with(app.cx, |s, _| s.path().cloned()),
        Some(other)
    );
    assert!(
        edits(app.cx, &state).subtitles.is_none(),
        "the lines of clip A are not in clip B"
    );
}

#[gpui::test]
fn a_late_job_reply_changes_nothing_of_the_next_clip(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    let (model, state, view, path) = (
        app.model.clone(),
        app.state.clone(),
        app.view.clone(),
        app.path.clone(),
    );
    let other = clip_path(&app, 1);
    let mut job_edits = ClipEdits::new(app.duration as u32);
    job_edits.subtitles = Some(sample());
    app.mock
        .set_clip_edits(&path, Some(&job_edits))
        .expect("the job writes");
    let card = app
        .mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the clips")
        .remove(1);
    // The split job of clip A ends: the part reads its lines.
    app.cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.handle_event(
                AppEvent::Ui(UiEvent::Exports {
                    jobs: vec![job(
                        4,
                        &path,
                        JobKind::SplitVoices,
                        ExportState::Transcribed {
                            lines: 5,
                            written: true,
                            split: None,
                        },
                    )],
                }),
                cx,
            );
        });
    });
    // Page Down: clip B shows with its edits before the reply of clip A comes.
    app.cx.update(|window, cx| {
        state.update(cx, |state, cx| {
            state.open(other.clone(), cx);
            state.set_card(card, cx);
            state.set_loaded(&other, None, cx);
        });
        navigate(
            cx,
            window,
            &view,
            Route::Editor {
                path: other.clone(),
            },
        );
    });
    app.cx.run_until_parked();
    assert_eq!(
        state.read_with(app.cx, |s, _| s.path().cloned()),
        Some(other)
    );
    assert!(
        edits(app.cx, &state).subtitles.is_none(),
        "the lines of clip A are not in clip B"
    );
}

#[gpui::test]
fn a_job_of_the_left_clip_commits_nothing_into_the_kept_editor(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    let (model, state, view, path) = (
        app.model.clone(),
        app.state.clone(),
        app.view.clone(),
        app.path.clone(),
    );
    app.cx
        .update(|window, cx| navigate(cx, window, &view, Route::Library));
    app.cx.run_until_parked();
    let mut job_edits = ClipEdits::new(app.duration as u32);
    job_edits.subtitles = Some(sample());
    app.mock
        .set_clip_edits(&path, Some(&job_edits))
        .expect("the job writes");
    send(app.cx, &model, vec![written(5, &path)]);
    app.cx.executor().advance_clock(SAVE_DELAY * 3);
    app.cx.run_until_parked();
    assert!(
        edits(app.cx, &state).subtitles.is_none(),
        "the kept editor took no lines"
    );
    assert_eq!(
        stored_lines(&app, &path),
        Some(sample()),
        "the lines of the job stay on the disk"
    );
}

#[gpui::test]
fn keep_during_the_read_of_an_ended_job_still_gives_its_lines(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    let (model, state, path) = (app.model.clone(), app.state.clone(), app.path.clone());
    let mut job_edits = ClipEdits::new(app.duration as u32);
    job_edits.subtitles = Some(sample());
    app.mock
        .set_clip_edits(&path, Some(&job_edits))
        .expect("the job writes");
    let mut kept = app
        .mock
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the clips")
        .remove(0);
    kept.meta.path = path.with_file_name("kept.mp4");
    // The job ends: the part holds the store and reads the lines of the job.
    app.cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(
                AppEvent::Ui(UiEvent::Exports {
                    jobs: vec![written(7, &path)],
                }),
                cx,
            );
        });
    });
    // K moves the clip to the list Clips before the reply of that read: the path changes, the
    // open does not.
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.moved(&path, kept, cx)));
    app.cx.run_until_parked();
    assert_eq!(
        edits(app.cx, &state).subtitles,
        Some(sample()),
        "the reply of the read was dropped after Keep"
    );
}

#[gpui::test]
fn u_starts_the_subtitles_of_a_clip_with_none(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    let (model, state, path) = (app.model.clone(), app.state.clone(), app.path.clone());
    set_model(app.cx, &model, ModelState::Ready { disk_bytes: 1 });
    app.mock
        .set_transcript(&path, Some(&transcript()))
        .expect("a transcript");
    common::keys(app.cx, "u");
    assert_eq!(
        state.read_with(app.cx, |s, _| s.workspace()),
        Workspace::Subtitles
    );
    assert_eq!(line_count(app.cx, &state), 5, "U gave the lines");
}

#[gpui::test]
fn a_frame_of_the_player_draws_no_tab_and_no_tools_row(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let (state, view) = (app.state.clone(), app.view.clone());
    common::click(app.cx, "sub-row-1");
    let tab = subtitles_part(app.cx, &view);
    let row = speakers_part(app.cx, &view);
    let over = video_subs(app.cx, &view);
    let before = app.cx.update(|_, cx| {
        (
            tab.read(cx).draws(),
            row.read(cx).draws(),
            over.read(cx).draws(),
        )
    });
    // 60 frames of the player inside the words 2 to 4 of line 1 (3.5 s to 5 s).
    for frame in 0..60 {
        app.cx.update(|_, cx| {
            state.update(cx, |state, cx| {
                state.set_playhead(3_550.0 + f64::from(frame) * 16.0, cx)
            });
        });
        app.cx.run_until_parked();
    }
    let after = app.cx.update(|_, cx| {
        (
            tab.read(cx).draws(),
            row.read(cx).draws(),
            over.read(cx).draws(),
        )
    });
    assert_eq!(after.0 - before.0, 0, "the tab drew");
    assert_eq!(after.1 - before.1, 0, "the tools row drew");
    assert_eq!(after.2 - before.2, 0, "the block over the picture drew");
}

#[gpui::test]
fn an_open_tab_with_no_input_draws_no_frame_in_10_s(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    common::click(app.cx, "sub-row-1");
    app.cx.simulate_accessibility_activation();
    app.cx.run_until_parked();
    app.cx.executor().advance_clock(Duration::from_secs(10));
    app.cx.run_until_parked();
    let before = frame_number(app.cx);
    app.cx.executor().advance_clock(Duration::from_secs(10));
    app.cx.run_until_parked();
    assert_eq!(frame_number(app.cx), before, "an idle tab drew frames");
}

#[gpui::test]
fn the_tab_fills_its_box_and_the_rows_of_the_style_line_up(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    common::click(app.cx, "sub-row-1");
    let tab = app.cx.debug_bounds("subtitles-tab").expect("the tab");
    let content = app.cx.debug_bounds("panel-content").expect("the box");
    assert_eq!(tab, content, "the tab fills the box of the panel");
    assert_eq!(content.size.width, px(287.0));
    // No padding of its own, and a gap of 12 px.
    let style = app.cx.debug_bounds("sub-style").expect("the style");
    assert_eq!(style.origin, tab.origin, "no padding");
    let speaker = app.cx.debug_bounds("spk-block").expect("the speaker");
    assert_eq!(speaker.origin.y - style.bottom(), px(12.0), "the gap");
    // 1 row for each setting: the name cell 88 px, on the middle line of its control.
    for (row, (name, control)) in STYLE_ROWS.into_iter().enumerate() {
        let name = app.cx.debug_bounds(name).expect("a name");
        let control = app.cx.debug_bounds(control).expect("a control");
        assert_eq!(name.size.width, px(STYLE_NAME_WIDTH), "row {row}");
        assert_eq!(name.center().y, control.center().y, "row {row}");
        assert!(control.right() <= tab.right(), "row {row} fits the tab");
    }
}

#[gpui::test]
fn the_wheel_opens_at_the_right_edge_of_its_button_and_takes_a_click(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    common::click(app.cx, "sub-row-1");
    // A swatch.
    common::click(app.cx, "speaker-color-swatch-2");
    let color = |cx: &mut VisualTestContext| {
        edits(cx, &state)
            .subtitles
            .and_then(|s| s.speaker(2).map(|sp| sp.color.clone()))
            .expect("the color")
    };
    let swatch = fn8_view::speakers::speaker_swatches()
        .nth(2)
        .map(|(_, hex)| hex.to_owned())
        .expect("a swatch");
    assert_eq!(color(app.cx), swatch, "a click on a swatch");
    // The wheel: its right edge at the right edge of `Wheel`, inside the panel. It opens with
    // a shutter: a click on a cell waits for its end.
    common::click(app.cx, "speaker-color-wheel");
    settle(app.cx);
    let button = app.cx.debug_bounds("speaker-color-wheel").expect("Wheel");
    let pop = app.cx.debug_bounds("wheel-pop").expect("the popover");
    let content = app.cx.debug_bounds("panel-content").expect("the box");
    assert_eq!(pop.right(), button.right(), "the right edges");
    assert!(pop.left() >= content.left(), "inside the panel");
    // A click on a cell of the wheel: the color of that cell.
    let face = app.cx.debug_bounds("wheel-face").expect("the wheel");
    let (x, y) = (50.0, 20.0);
    let cell = fn8_app::kit::wheel::cell_at(x, y).expect("a cell");
    let at = face.origin + gpui::point(face.size.width * 0.5, face.size.height * 0.2);
    app.cx.simulate_click(at, Modifiers::none());
    app.cx.run_until_parked();
    assert_eq!(
        color(app.cx),
        fn8_view::wheel::cell_color(cell),
        "a click on a cell"
    );
    // An arrow key moves to the next cell; Esc closes the wheel.
    common::keys(app.cx, "right");
    assert_ne!(color(app.cx), fn8_view::wheel::cell_color(cell));
    common::keys(app.cx, "escape");
    settle(app.cx);
    assert!(
        !shows(app.cx, "Wheel: Color of Speaker 2"),
        "Esc closed the wheel"
    );
}

#[gpui::test]
fn the_wheel_sets_a_color_and_the_quads_have_no_hue_outside_their_areas(cx: &mut TestAppContext) {
    common::init(cx);
    cx.update(fn8_app::kit::record_picture_areas);
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.set_playhead(3_100.0, cx);
        });
    });
    app.cx.run_until_parked();
    common::click(app.cx, "speaker-color-wheel");
    assert!(
        shows(app.cx, "Wheel: Color of Speaker 2"),
        "the wheel opened"
    );
    common::keys(app.cx, "right");
    // The check of the quads with the wheel open: the swatch fills and the preview square
    // are quads with a hue, each inside its declared area. (The cells of the wheel are
    // paths and the subtitles are glyphs: the GPU pictures check their pixels.)
    app.cx.update(|window, _| window.refresh());
    app.cx.run_until_parked();
    let (quads, underlines, areas) = app.cx.update(|window, cx| {
        (
            window.painted_quads(),
            window.painted_underlines(),
            fn8_app::kit::picture_areas(window, cx),
        )
    });
    let failures: Vec<String> = fn8_app::shot::scene_failures_in(&quads, &underlines, &areas)
        .into_iter()
        .chain(fn8_app::shot::tree_failures(&common::tree(app.cx)))
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The pictures of the GPU test: 1 size of `FN8_SUBS_GPU_SIZE` (1280 or 2560).
const GPU_SIZES: [(u32, u32); 2] = [(1280, 800), (2560, 1440)];
/// The longest GPU run: the rule of the owner is under 60 s.
const GPU_BUDGET: Duration = Duration::from_secs(50);

/// A state of the editor for a picture.
#[derive(Clone, Copy, Debug)]
enum Shot {
    Model,
    Download,
    Start,
    Queued,
    Transcribing,
    Splitting,
    Failed,
    Lines,
    Typing,
    SpeakerMenu,
    Wheel,
    FontPreview,
    WordPop,
    MissingFont,
    BlockFocus,
}

impl Shot {
    fn name(self) -> &'static str {
        match self {
            Shot::Model => "model",
            Shot::Download => "download",
            Shot::Start => "start",
            Shot::Queued => "queued",
            Shot::Transcribing => "transcribing",
            Shot::Splitting => "splitting",
            Shot::Failed => "failed",
            Shot::Lines => "lines",
            Shot::Typing => "typing",
            Shot::SpeakerMenu => "speaker-menu",
            Shot::Wheel => "wheel",
            Shot::FontPreview => "font-preview",
            Shot::WordPop => "word-pop",
            Shot::MissingFont => "missing-font",
            Shot::BlockFocus => "block-focus",
        }
    }

    /// Put the editor of `view` into this state, as the backend and the user do.
    fn apply(
        self,
        view: &AppView,
        path: &std::path::Path,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) {
        let model = view.model().clone();
        let editor = view
            .screen_view(ScreenId::Editor)
            .cloned()
            .and_then(|v| v.downcast::<EditorView>().ok())
            .expect("the editor");
        let state = editor.read(cx).state().clone();
        let event = |cx: &mut gpui::App, event: UiEvent| {
            model.update(cx, |model, cx| model.handle_event(AppEvent::Ui(event), cx));
        };
        let running = |step| ExportState::Running {
            done_ms: 12_400,
            total_ms: 30_000,
            step: Some(fn8_ui::types::SubtitlesStep {
                step,
                track: VoiceTrack::Discord,
                done_ms: 12_400,
                total_ms: 30_000,
            }),
        };
        let jobs = |cx: &mut gpui::App, state: ExportState| {
            event(
                cx,
                UiEvent::Exports {
                    jobs: vec![job(1, path, JobKind::Subtitles, state)],
                },
            );
        };
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx);
        });
        match self {
            Shot::Model => event(
                cx,
                UiEvent::SubtitleModel {
                    model: ModelState::None {
                        download_bytes: 487_855_297,
                        disk_bytes: 671_220_638,
                    },
                },
            ),
            Shot::Download => event(
                cx,
                UiEvent::SubtitleModel {
                    model: ModelState::Downloading {
                        done_bytes: 211_000_000,
                        total_bytes: 487_855_297,
                    },
                },
            ),
            Shot::Start => event(
                cx,
                UiEvent::SubtitleModel {
                    model: ModelState::Ready {
                        disk_bytes: 671_220_638,
                    },
                },
            ),
            Shot::Queued => jobs(cx, ExportState::Queued),
            Shot::Transcribing => jobs(cx, running(fn8_subtitles::JobStep::Transcribing)),
            Shot::Splitting => jobs(cx, running(fn8_subtitles::JobStep::Splitting)),
            Shot::Failed => jobs(
                cx,
                ExportState::Failed {
                    error: "the model stopped".into(),
                },
            ),
            Shot::Lines => {
                event(cx, UiEvent::Exports { jobs: Vec::new() });
                // The snackbar of the failed job of the picture before goes.
                model.update(cx, |model, cx| model.close_snack(cx));
                state.update(cx, |state, cx| {
                    let mut next = state.edits().cloned().expect("the edits");
                    next.subtitles = Some(sample());
                    state.commit(Some(next), None, cx);
                    state.select(Selection::Line(3), cx);
                    state.set_playhead(8_600.0, cx);
                });
            }
            Shot::Typing => state.update(cx, |state, cx| {
                state.select(Selection::Line(1), cx);
                state.set_playhead(3_100.0, cx);
                state.set_editing(true, cx);
            }),
            Shot::SpeakerMenu => state.update(cx, |state, cx| {
                state.set_editing(false, cx);
                state.set_speaker_menu(true, cx);
            }),
            Shot::Wheel => {
                state.update(cx, |state, cx| state.set_speaker_menu(false, cx));
                let color = editor
                    .read(cx)
                    .parts()
                    .subtitles
                    .clone()
                    .downcast::<SubtitlesPart>()
                    .expect("the tab")
                    .read(cx)
                    .speaker_color()
                    .clone();
                color.update(cx, |control, cx| control.open(window, cx));
            }
            Shot::FontPreview => {
                let color = editor
                    .read(cx)
                    .parts()
                    .subtitles
                    .clone()
                    .downcast::<SubtitlesPart>()
                    .expect("the tab")
                    .read(cx)
                    .speaker_color()
                    .clone();
                color.update(cx, |control, cx| control.close(false, window, cx));
                state.update(cx, |state, cx| {
                    state.set_preview_font(Some("Impact".into()), cx);
                });
            }
            Shot::WordPop => state.update(cx, |state, cx| {
                state.set_preview_font(None, cx);
                let mut next = state.edits().cloned().expect("the edits");
                if let Some(s) = next.subtitles.as_mut() {
                    s.style.kind = SubtitleKind::Pop;
                }
                state.commit(Some(next), None, cx);
                state.set_playhead(8_700.0, cx);
            }),
            // A font of the style that Windows does not have: the mark `Missing` before the
            // select (`.sub-control`).
            Shot::MissingFont => state.update(cx, |state, cx| {
                let mut next = state.edits().cloned().expect("the edits");
                if let Some(s) = next.subtitles.as_mut() {
                    s.style.kind = SubtitleKind::Line;
                    s.style.font = "Fn8 Missing Font".into();
                }
                state.commit(Some(next), None, cx);
            }),
            // The block over the picture with the keyboard focus: its frame in `--handle` and
            // its outer line in `--on-handle` (`.video-subs:focus-visible`).
            Shot::BlockFocus => {
                state.update(cx, |state, cx| {
                    let mut next = state.edits().cloned().expect("the edits");
                    if let Some(s) = next.subtitles.as_mut() {
                        s.style.font = fn8_types::edit::DEFAULT_SUBTITLE_FONT.into();
                    }
                    state.commit(Some(next), None, cx);
                    state.set_playhead(3_100.0, cx);
                });
                let part = editor
                    .read(cx)
                    .parts()
                    .video_subs
                    .clone()
                    .downcast::<VideoSubsPart>()
                    .expect("the part over the picture");
                let focus = gpui::Focusable::focus_handle(part.read(cx), cx);
                window.focus(&focus, cx);
                // The key of no action that makes the last input the keyboard
                // (`:focus-visible`) goes to the window outside this update: see `shoot_editor`.
            }
        }
    }
}

/// The options of a hidden window of `width` x `height` device pixels: no show, no focus, no
/// caption (`tests/gpu_shot.rs`).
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

/// Draw `window` until 2 frames in a row paint the same quads (their places and their
/// colors), then 1 frame in which each view draws again, and read the picture back from the
/// GPU.
async fn settled(
    window: gpui::AnyWindowHandle,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<(
    image::RgbaImage,
    Vec<gpui::Quad>,
    Vec<gpui::Underline>,
    Vec<fn8_app::shot::Area>,
)> {
    let mut last: Option<String> = None;
    for _ in 0..12 {
        cx.background_executor()
            .timer(Duration::from_millis(16))
            .await;
        let quads = window.update(cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            format!("{:?}", window.painted_quads())
        })?;
        if last.as_ref() == Some(&quads) {
            break;
        }
        last = Some(quads);
    }
    let (image, quads, underlines, areas) = window.update(cx, |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        (
            window.render_to_image(),
            window.painted_quads(),
            window.painted_underlines(),
            fn8_app::kit::picture_areas(window, cx),
        )
    })?;
    Ok((image?, quads, underlines, areas))
}

/// Save the picture `name` and give the failures of the checks of the look.
fn checked(
    name: &str,
    (image, quads, underlines, areas): &(
        image::RgbaImage,
        Vec<gpui::Quad>,
        Vec<gpui::Underline>,
        Vec<fn8_app::shot::Area>,
    ),
) -> gpui::Result<Vec<String>> {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui");
    std::fs::create_dir_all(&out)?;
    image.save(out.join(format!("{name}.png")))?;
    let found: Vec<String> =
        fn8_app::shot::hue_failures(image.as_raw(), image.width(), image.height(), areas)
            .into_iter()
            .chain(fn8_app::shot::picture_failures(image.as_raw()))
            .chain(fn8_app::shot::scene_failures_in(quads, underlines, areas))
            .chain(fn8_app::shot::area_failures(
                areas,
                image.width(),
                image.height(),
            ))
            .map(|failure| format!("{name}: {failure}"))
            .collect();
    println!("{name}: {} quads, {} failures", quads.len(), found.len());
    Ok(found)
}

/// The font list open, alone in a hidden window: the kit opens a list only at a click or a
/// key, and a hidden window takes no pointer.
struct Fonts;

impl gpui::Render for Fonts {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{ParentElement as _, Styled as _};
        let fonts: Vec<(String, gpui::SharedString)> = [
            "Arial",
            "Bahnschrift",
            "Cascadia Mono",
            "Consolas",
            "Impact",
            "Segoe UI",
            "Verdana",
        ]
        .into_iter()
        .map(|name| (name.to_owned(), name.into()))
        .collect();
        fn8_app::kit::root("fonts", window, cx).child(
            gpui::div().p(px(24.0)).child(
                fn8_app::kit::Select::new("sub-font", "Font", fonts, "Cascadia Mono".to_owned())
                    .list()
                    .open(),
            ),
        )
    }
}

/// Each state of the tab and the workspace in the real editor, in 1 hidden window of
/// `width` x `height`.
async fn shoot_editor(
    width: u32,
    height: u32,
    dark: bool,
    start: std::time::Instant,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<Vec<String>> {
    use gpui::AppContext as _;
    let theme_name = if dark { "dark" } else { "light" };
    cx.update(|cx| {
        fn8_app::theme::Theme::set(dark, cx);
    });
    let backend = std::sync::Arc::new(common::themed_mock(dark));
    let path = backend
        .list_clips(&fn8_ui::ClipFilter::default())
        .expect("the mock clips")
        .remove(0)
        .meta
        .path;
    let route = Route::Editor { path: path.clone() };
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
                cx.new(|cx| AppView::new(model, route, true, window, cx))
            })
        })
        .await?;
    let any: gpui::AnyWindowHandle = window.into();
    let mut failures = Vec::new();
    let sized = fn8_app::shell::size_hidden_windows(width, height);
    if sized != 1 {
        failures.push(format!("{sized} hidden windows took the size, not 1"));
    }
    // The model reads the config and the editor reads the clip on the background executor.
    for _ in 0..100 {
        let ready = window.update(cx, |view, _, cx| {
            let loaded = view
                .screen_view(ScreenId::Editor)
                .cloned()
                .and_then(|v| v.downcast::<EditorView>().ok())
                .is_some_and(|editor| editor.read(cx).state().read(cx).edits().is_some());
            view.model().read(cx).config(cx).is_some() && loaded
        })?;
        if ready {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(30))
            .await;
    }
    // The pictures show each state at its end: no shutter or slide in the middle.
    window.update(cx, |view, _, cx| {
        view.model().update(cx, |model, cx| {
            model.update_config(|c| c.ui.motion = false, cx);
        });
    })?;
    let shots: Vec<Shot> = if width > 2000 {
        vec![Shot::Lines]
    } else {
        vec![
            Shot::Model,
            Shot::Download,
            Shot::Start,
            Shot::Queued,
            Shot::Transcribing,
            Shot::Splitting,
            Shot::Failed,
            Shot::Lines,
            Shot::Typing,
            Shot::SpeakerMenu,
            Shot::Wheel,
            Shot::FontPreview,
            Shot::WordPop,
            Shot::MissingFont,
            Shot::BlockFocus,
        ]
    };
    for shot in shots {
        if start.elapsed() > GPU_BUDGET {
            failures.push(format!("{width}x{height}: the run took too long"));
            break;
        }
        window.update(cx, |view, window, cx| shot.apply(view, &path, window, cx))?;
        if matches!(shot, Shot::BlockFocus) {
            // A key of no action: the last input is the keyboard (`:focus-visible`). It goes
            // to the window with no view in an update.
            any.update(cx, |_, window, cx| {
                window.dispatch_keystroke(gpui::Keystroke::parse("f13").expect("a key"), cx);
            })?;
        }
        let picture = settled(any, cx).await?;
        let name = format!("subtitles-{}-{width}x{height}-{theme_name}", shot.name());
        failures.extend(checked(&name, &picture)?);
    }
    any.update(cx, |_, window, _| window.remove_window())?;
    if width < 2000 {
        // The list alone in a window of its size: the room of the right panel.
        let (list_w, list_h) = (320, 320);
        let fonts: gpui::WindowHandle<Fonts> = cx
            .update(|cx| cx.open_window(hidden(list_w, list_h), |_, cx| cx.new(|_| Fonts)))
            .await?;
        let any: gpui::AnyWindowHandle = fonts.into();
        fn8_app::shell::size_hidden_windows(list_w, list_h);
        let picture = settled(any, cx).await?;
        failures.extend(checked(
            &format!("subtitles-font-list-{list_w}x{list_h}-{theme_name}"),
            &picture,
        )?);
        any.update(cx, |_, window, _| window.remove_window())?;
    }
    Ok(failures)
}

/// The pictures of the tab `Subtitles`, the tools row `Line`, the subtitles over the picture,
/// the wheel and the font list in hidden windows on the GPU, inside the real editor, with the
/// checks of the look: `FN8_SUBS_GPU_SIZE=1280` (dark and light) or `2560` (dark), each run
/// under 60 s.
#[test]
#[ignore = "it needs the GPU"]
fn gpu_subtitles_pictures() {
    let only: u32 = std::env::var("FN8_SUBS_GPU_SIZE")
        .ok()
        .and_then(|size| size.parse().ok())
        .unwrap_or(1280);
    let (width, height) = GPU_SIZES
        .into_iter()
        .find(|(w, _)| *w == only)
        .expect("FN8_SUBS_GPU_SIZE is 1280 or 2560");
    let failures = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let found = std::sync::Arc::clone(&failures);
    let start = std::time::Instant::now();
    gpui_platform::application()
        .with_assets(fn8_app::icons::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut gpui::App| {
            fn8_app::kit::init(cx);
            fn8_app::kit::record_picture_areas(cx);
            fn8_app::shell::init(cx);
            let names = cx.text_system().all_font_names();
            fn8_app::theme::Theme::set_font(fn8_app::theme::pick_font(&names), cx);
            cx.spawn(async move |cx| {
                let mut all = Vec::new();
                let themes: &[bool] = if width > 2000 {
                    &[true]
                } else {
                    &[true, false]
                };
                for &dark in themes {
                    match shoot_editor(width, height, dark, start, cx).await {
                        Ok(more) => all.extend(more),
                        Err(error) => all.push(format!("{width}x{height}: {error:#}")),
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

/// A press and a release at the center of `selector` in 2 frames, as a hand does.
fn press(cx: &mut VisualTestContext, selector: &'static str) {
    let at = common::center(cx, selector);
    cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
    });
    cx.run_until_parked();
}

/// The name of speaker `number` in the edits of the state.
fn speaker_name(
    cx: &mut VisualTestContext,
    state: &Entity<EditorState>,
    number: u8,
) -> Option<String> {
    edits(cx, state)
        .subtitles
        .and_then(|s| s.speaker(number).and_then(|sp| sp.name.clone()))
}

#[gpui::test]
fn the_speaker_menu_of_the_tab_opens_merge_into_and_a_number_takes_a_speaker(
    cx: &mut TestAppContext,
) {
    let app = subtitled(cx);
    let state = app.state.clone();
    common::click(app.cx, "sub-row-1");
    pick(app.cx, "speaker-more-button", "speaker-more-menu-item-4");
    assert_eq!(
        common::count_nodes(app.cx, "Menu", Some("Merge into")),
        1,
        "Merge into opens its list in the place of the menu"
    );
    assert_eq!(common::focused_name(app.cx).as_deref(), Some("Merge into"));
    assert!(state.read_with(app.cx, |s, _| s.speaker_menu()));
    // The number of a speaker takes it, as in the tools row.
    let before = edits(app.cx, &state);
    let expected = engine(&app, &before, SpeakerChange::Merge { from: 2, into: 3 });
    common::keys(app.cx, "3");
    assert_eq!(edits(app.cx, &state), expected, "merged into 3");
    assert_eq!(
        common::count_nodes(app.cx, "Menu", None),
        0,
        "the menu closed"
    );
    assert!(!state.read_with(app.cx, |s, _| s.speaker_menu()));
    // A click on an item of the list takes that speaker.
    common::click(app.cx, "sub-row-0");
    common::click(app.cx, "sub-row-2");
    pick(app.cx, "speaker-more-button", "speaker-more-menu-item-4");
    let before = edits(app.cx, &state);
    let expected = engine(&app, &before, SpeakerChange::Merge { from: 3, into: 1 });
    common::click(app.cx, "speaker-more-menu-item-0");
    settle(app.cx);
    assert_eq!(edits(app.cx, &state), expected, "merged into 1");
    assert!(
        !state.read_with(app.cx, |s, _| s.speaker_menu()),
        "the state heard the close"
    );
}

#[gpui::test]
fn the_menu_of_a_lane_opens_also_when_the_menu_of_another_speaker_is_open(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    common::click(app.cx, "sub-row-1");
    common::click(app.cx, "speaker-more-button");
    settle(app.cx);
    assert_eq!(
        common::count_nodes(app.cx, "Menu", Some("Speaker 2: Speaker 2")),
        1
    );
    // A right click on the lane of speaker 3: the press outside closes the menu, and the lane
    // opens it again for its speaker (`SubtitlesPanel.svelte` line 471).
    let at = common::center(app.cx, "line-bar-2");
    app.cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Right,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    app.cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Right,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
    });
    settle(app.cx);
    assert_eq!(
        common::count_nodes(app.cx, "Menu", Some("Speaker 3: Speaker 3")),
        1,
        "the menu of speaker 3"
    );
    assert_eq!(state.read_with(app.cx, |s, _| s.chosen_speaker()), Some(3));
    // The call for the timeline (`speakers::open_speaker_menu`): the menu of speaker 1.
    app.cx.update(|_, cx| open_speaker_menu(&state, 1, cx));
    settle(app.cx);
    assert_eq!(
        common::count_nodes(app.cx, "Menu", Some("Speaker 1: You")),
        1,
        "the menu of speaker 1"
    );
    assert_eq!(common::count_nodes(app.cx, "Menu", None), 1);
    common::keys(app.cx, "escape");
    assert_eq!(common::count_nodes(app.cx, "Menu", None), 0);
    assert!(!state.read_with(app.cx, |s, _| s.speaker_menu()));
}

#[gpui::test]
fn a_typed_name_ends_with_its_text_when_a_bar_of_another_speaker_is_pressed(
    cx: &mut TestAppContext,
) {
    let app = subtitled(cx);
    let state = app.state.clone();
    // The window has the focus of Windows, so a field hears that it lost the focus.
    app.cx.update(|window, _| window.activate_window());
    common::click(app.cx, "sub-row-1");
    common::click(app.cx, "speaker-name-2");
    common::keys(app.cx, "enter");
    app.cx.simulate_input("Mira");
    // The bar of line 3 (speaker 3) in its lane.
    press(app.cx, "line-bar-2");
    assert_eq!(selection(app.cx, &state), Selection::Line(2));
    assert_eq!(speaker_name(app.cx, &state, 2).as_deref(), Some("Mira"));
    assert_eq!(state.read_with(app.cx, |s, _| s.rename()), None);
    // Later, a line of speaker 2: the name does not open by itself and takes no key.
    common::click(app.cx, "sub-row-3");
    assert_eq!(state.read_with(app.cx, |s, _| s.rename()), None);
    assert_ne!(
        common::focused_name(app.cx).as_deref(),
        Some("Name of speaker 2")
    );
    // The same with the subtitles on the picture.
    common::click(app.cx, "speaker-name-2");
    common::keys(app.cx, "enter ctrl-a");
    app.cx.simulate_input("Max");
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.set_playhead(6_100.0, cx)));
    app.cx.run_until_parked();
    press(app.cx, "video-subs-2");
    assert_eq!(speaker_name(app.cx, &state, 2).as_deref(), Some("Max"));
    assert_eq!(state.read_with(app.cx, |s, _| s.rename()), None);
}

#[gpui::test]
fn backspace_and_delete_in_an_emptied_line_bring_no_old_words_back(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(3), cx);
            state.set_editing(true, cx);
        });
    });
    app.cx.run_until_parked();
    // Line 3 (speaker 2) is empty: Backspace at its start and Delete at its end join nothing.
    common::keys(app.cx, "ctrl-a backspace backspace delete");
    assert_eq!(line_count(app.cx, &state), 5);
    assert_eq!(words(app.cx, &state, 1), "he is low push");
    assert!(
        state.read_with(app.cx, |s, _| s.editing()),
        "the typing goes on"
    );
    // The end of the typing removes the empty line.
    common::keys(app.cx, "escape");
    assert_eq!(line_count(app.cx, &state), 4);
    assert_eq!(words(app.cx, &state, 1), "he is low push");
}

#[gpui::test]
fn ctrl_enter_ends_the_typing_and_ctrl_s_saves_nothing_in_a_typed_line(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    let orders = common::calls::<EditorOrder>();
    let heard = orders.clone();
    let _subscription = app.cx.update(|_, cx| {
        cx.subscribe(&state, move |_, event: &EditorEvent, _| {
            if let EditorEvent::Order(order) = event {
                heard.borrow_mut().push(*order);
            }
        })
    });
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.set_editing(true, cx);
        });
    });
    app.cx.run_until_parked();
    common::keys(app.cx, "ctrl-s ctrl-shift-s");
    assert!(orders.borrow().is_empty(), "no Save: {:?}", orders.borrow());
    assert!(state.read_with(app.cx, |s, _| s.editing()));
    common::keys(app.cx, "ctrl-enter");
    assert!(
        !state.read_with(app.cx, |s, _| s.editing()),
        "Ctrl+Enter ends it"
    );
    assert!(orders.borrow().is_empty(), "no Save: {:?}", orders.borrow());
    // Outside the typing, Ctrl+S saves.
    common::keys(app.cx, "ctrl-s");
    assert_eq!(*orders.borrow(), [EditorOrder::Save]);
}

#[gpui::test]
fn the_position_goes_into_the_config_after_the_last_step_or_at_the_end_of_a_drag(
    cx: &mut TestAppContext,
) {
    let app = subtitled(cx);
    let (state, model) = (app.state.clone(), app.model.clone());
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.set_playhead(3_100.0, cx)));
    app.cx.run_until_parked();
    let remembered = |cx: &mut VisualTestContext| {
        model.read_with(cx, |m, cx| {
            m.config(cx)
                .and_then(|c| c.ui.subtitle_style.clone())
                .map(|s| {
                    let p = s.block_position();
                    (p.x, p.y)
                })
        })
    };
    let first = remembered(app.cx);
    common::click(app.cx, "video-subs-1");
    // The arrow keys: each step shows at once; the config gets the last one 400 ms later.
    common::keys(app.cx, "up up up");
    assert_eq!(remembered(app.cx), first, "the steps wait");
    app.cx.executor().advance_clock(SAVE_DELAY);
    app.cx.run_until_parked();
    assert_eq!(remembered(app.cx), Some(position(app.cx, &state)));
    // A drag: no write for a step, 1 write at the release.
    let written = remembered(app.cx);
    let at = common::center(app.cx, "video-subs-1");
    let picture = app.cx.update(|_, cx| state.read(cx).picture_size());
    app.cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    app.cx.update(|window, _| window.refresh());
    app.cx.run_until_parked();
    let mut to = at;
    for _ in 0..3 {
        to -= gpui::point(px(0.0), picture.height * 0.05);
        app.cx.simulate_event(gpui::MouseMoveEvent {
            position: to,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::none(),
        });
    }
    assert_ne!(
        Some(position(app.cx, &state)),
        written,
        "the drag moved the block"
    );
    assert_eq!(
        remembered(app.cx),
        written,
        "a step of the drag writes nothing"
    );
    app.cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: to,
        modifiers: Modifiers::none(),
        click_count: 1,
    });
    assert_eq!(
        remembered(app.cx),
        Some(position(app.cx, &state)),
        "the release writes"
    );
}

#[gpui::test]
fn a_status_and_a_step_of_another_job_draw_no_frame_of_the_tab(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let model = app.model.clone();
    common::click(app.cx, "sub-row-1");
    let tab = subtitles_part(app.cx, &app.view);
    let draws = |cx: &mut VisualTestContext| tab.read_with(cx, |tab, _| tab.draws());
    let before = draws(app.cx);
    // Each percent step of a subtitles job and of an export of another clip.
    let other = clip_path(&app, 1);
    for done in [100, 200, 300] {
        let running = ExportState::Running {
            done_ms: done,
            total_ms: 1000,
            step: None,
        };
        send(
            app.cx,
            &model,
            vec![
                job(8, &other, JobKind::Subtitles, running.clone()),
                job(9, &other, JobKind::Export, running),
            ],
        );
    }
    assert_eq!(
        draws(app.cx),
        before,
        "the steps of other jobs drew the tab"
    );
    // A status with the same `Game running`.
    for mode in [BufferMode::On, BufferMode::Auto, BufferMode::On] {
        let mut status = fn8_ui::backend::sample_status();
        status.buffer_mode = mode;
        app.cx.update(|_, cx| {
            model.update(cx, |m, cx| {
                m.handle_event(
                    AppEvent::Ui(UiEvent::Status {
                        status: Some(status),
                    }),
                    cx,
                )
            })
        });
        app.cx.run_until_parked();
    }
    assert_eq!(draws(app.cx), before, "a status drew the tab");
    // A write of the style into the config (the tab shows no value of it).
    app.cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.ui.subtitle_style = Some(SubtitleStyle::default()), cx)
        });
    });
    app.cx.run_until_parked();
    assert_eq!(draws(app.cx), before, "a config write drew the tab");
}

#[gpui::test]
fn a_frame_inside_a_still_time_computes_no_block(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    let part = video_subs(app.cx, &app.view);
    let at = |cx: &mut VisualTestContext, ms: f64| {
        cx.update(|_, cx| state.update(cx, |state, cx| state.set_playhead(ms, cx)));
        cx.run_until_parked();
    };
    at(app.cx, 3_100.0);
    let computes = |cx: &mut VisualTestContext| part.read_with(cx, |part, _| part.computes());
    let before = computes(app.cx);
    // Frames of the player before the next word of line 1 (it starts at 3.5 s).
    for frame in 1..=20 {
        at(app.cx, 3_100.0 + f64::from(frame) * 16.0);
    }
    assert_eq!(computes(app.cx), before, "a frame computed the blocks");
    // The next word: the blocks are computed again, and they show the same line.
    at(app.cx, 3_550.0);
    assert_eq!(computes(app.cx), before + 1);
    assert_eq!(
        app.cx.update(|_, cx| part.read(cx).shown_text(cx)),
        ["he is low push"]
    );
}

/// A change of the speakers is an action of the user: it lands also when the user leaves the
/// editor before the reply, and the store of the edits writes it.
#[gpui::test]
fn a_speaker_change_of_the_user_lands_also_after_the_leave(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let (state, view) = (app.state.clone(), app.view.clone());
    common::click(app.cx, "sub-row-2");
    let before = edits(app.cx, &state);
    // The key 2 moves line 3 to speaker 2, and the user leaves before the reply.
    app.cx.update(|window, cx| {
        window.dispatch_keystroke(gpui::Keystroke::parse("2").expect("a key"), cx);
        navigate(cx, window, &view, Route::Library);
    });
    app.cx.run_until_parked();
    let after = edits(app.cx, &state);
    assert_ne!(after, before, "the change lands after the leave");
    assert_eq!(
        after.subtitles.as_ref().map(|s| s.lines[2].speaker),
        Some(2)
    );
    app.cx
        .executor()
        .advance_clock(SAVE_DELAY + Duration::from_millis(100));
    app.cx.run_until_parked();
    assert_eq!(
        stored_lines(&app, &app.path).map(|s| s.lines[2].speaker),
        Some(2),
        "the store has the change"
    );
}

/// A name that the user types in the panel ends with its text when the user leaves the editor
/// in the same frame (no draw, so the field hears no blur), and the rename is over: the kept
/// view finds no rename later.
#[gpui::test]
fn a_name_typed_in_the_panel_ends_with_its_text_at_a_leave(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let (state, view) = (app.state.clone(), app.view.clone());
    app.cx.update(|window, _| window.activate_window());
    common::click(app.cx, "sub-row-1");
    common::click(app.cx, "speaker-name-2");
    common::keys(app.cx, "enter");
    app.cx.simulate_input("Mira");
    app.cx
        .update(|window, cx| navigate(cx, window, &view, Route::Library));
    app.cx.run_until_parked();
    assert_eq!(speaker_name(app.cx, &state, 2).as_deref(), Some("Mira"));
    assert_eq!(state.read_with(app.cx, |s, _| s.rename()), None);
}

/// The tab follows the job of the clip that it shows now: after another clip opened, the end
/// of the job of that clip draws the tab (the job that the tab compares is the one of the new
/// clip, not of the clip before).
#[gpui::test]
fn a_job_that_goes_after_another_clip_opened_draws_the_tab(cx: &mut TestAppContext) {
    let app = editor_app(cx);
    real_size(app.cx);
    let (model, state, view) = (app.model.clone(), app.state.clone(), app.view.clone());
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        });
    });
    set_model(app.cx, &model, ModelState::Ready { disk_bytes: 1 });
    // The first clip has no job. The second clip has a failed job before it opens.
    let second = clip_path(&app, 1);
    send(
        app.cx,
        &model,
        vec![job(
            3,
            &second,
            JobKind::Subtitles,
            ExportState::Failed {
                error: "the model stopped".into(),
            },
        )],
    );
    app.cx.update(|window, cx| {
        navigate(cx, window, &view, Route::Editor { path: second });
    });
    app.cx.run_until_parked();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx)
        });
    });
    assert!(shows(app.cx, "Subtitles failed"));
    let part = subtitles_part(app.cx, &view);
    let draws = part.read_with(app.cx, |part, _| part.draws());
    send(app.cx, &model, Vec::new());
    assert!(
        part.read_with(app.cx, |part, _| part.draws()) > draws,
        "the tab draws when the job of its clip goes"
    );
}

#[gpui::test]
fn an_emptied_line_and_a_press_on_the_last_bar_select_that_line(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx.update(|window, _| window.activate_window());
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.set_editing(true, cx);
        });
    });
    app.cx.run_until_parked();
    common::keys(app.cx, "ctrl-a backspace");
    // The last bar: the empty line goes, and no measure of the old lines is read.
    press(app.cx, "line-bar-4");
    assert_eq!(line_count(app.cx, &state), 4);
    assert_eq!(selection(app.cx, &state), Selection::Line(3));
}

#[gpui::test]
fn join_with_the_mouse_keeps_the_typing(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx.update(|window, _| window.activate_window());
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.set_editing(true, cx);
        });
    });
    app.cx.run_until_parked();
    press(app.cx, "line-join");
    assert_eq!(words(app.cx, &state, 1), "he is low push rotate B");
    assert!(
        state.read_with(app.cx, |s, _| s.editing()),
        "the typing goes on"
    );
    app.cx.simulate_input("!");
    assert_eq!(words(app.cx, &state, 1), "he is low push rotate B!");
}

#[gpui::test]
fn a_double_click_on_the_picture_from_the_tab_export_types_the_line(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Export, cx);
            state.set_playhead(3_100.0, cx);
        });
    });
    app.cx.run_until_parked();
    let at = common::center(app.cx, "video-subs-1");
    for count in [1, 2] {
        app.cx.simulate_event(gpui::MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: count,
            first_mouse: false,
        });
        app.cx.simulate_event(gpui::MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: count,
        });
    }
    assert_eq!(
        state.read_with(app.cx, |s, _| s.workspace()),
        Workspace::Subtitles
    );
    assert!(state.read_with(app.cx, |s, _| s.editing()));
    assert!(shows(app.cx, "Words of line 2"));
}

#[gpui::test]
fn at_800_x_500_the_tab_scrolls_with_a_bar_and_a_new_clip_starts_at_the_top(
    cx: &mut TestAppContext,
) {
    let app = subtitled(cx);
    let (state, view) = (app.state.clone(), app.view.clone());
    app.cx.simulate_resize(size(px(800.0), px(500.0)));
    app.cx.run_until_parked();
    common::click(app.cx, "sub-row-1");
    assert_eq!(
        common::count_nodes(app.cx, "ScrollView", Some("Subtitles")),
        1,
        "the bar of the tab"
    );
    // The tab scrolls down; the next clip starts at the top.
    let at = common::center(app.cx, "sub-style");
    app.cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-400.0))),
        ..Default::default()
    });
    app.cx.run_until_parked();
    let top = app
        .cx
        .debug_bounds("subtitles-tab")
        .expect("the tab")
        .origin
        .y;
    let scrolled = app
        .cx
        .debug_bounds("sub-style")
        .expect("the style")
        .origin
        .y;
    assert!(scrolled < top, "the tab scrolled: {scrolled:?} {top:?}");
    let next = clip_path(&app, 1);
    app.cx
        .update(|window, cx| navigate(cx, window, &view, Route::Editor { path: next }));
    app.cx.run_until_parked();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let mut edits = state.edits().cloned().expect("the edits");
            edits.subtitles = Some(sample());
            state.commit(Some(edits), None, cx);
            state.set_workspace(Workspace::Subtitles, cx);
        });
    });
    app.cx.run_until_parked();
    let top = app
        .cx
        .debug_bounds("subtitles-tab")
        .expect("the tab")
        .origin
        .y;
    let style = app
        .cx
        .debug_bounds("sub-style")
        .expect("the style")
        .origin
        .y;
    assert_eq!(style, top, "the next clip starts at the top");
}

#[gpui::test]
fn the_wheel_opens_and_closes_with_a_shutter(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    app.cx.update(|_, cx| cx.set_reduce_motion(false));
    common::click(app.cx, "sub-row-1");
    common::click(app.cx, "speaker-color-wheel");
    let full = fn8_app::kit::wheel::FACE + 2.0 * 12.0 + 2.0;
    let shutter = |cx: &mut VisualTestContext| {
        cx.debug_bounds("wheel-shutter")
            .map(|b| f32::from(b.size.height))
    };
    let opening = shutter(app.cx).expect("the shutter");
    settle(app.cx);
    assert_eq!(shutter(app.cx), Some(full), "open");
    assert!(opening < full, "the shutter starts small: {opening}");
    common::keys(app.cx, "escape");
    assert!(
        shutter(app.cx).is_some(),
        "the popover shows while its shutter closes"
    );
    settle(app.cx);
    assert_eq!(app.cx.debug_bounds("wheel-pop"), None, "closed");
}

#[gpui::test]
fn the_hex_field_shows_capitals(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    common::click(app.cx, "sub-row-1");
    // The hex field is below `Wheel`.
    let wheel = common::center(app.cx, "speaker-color-wheel");
    app.cx
        .simulate_click(wheel + gpui::point(px(0.0), px(26.0)), Modifiers::none());
    common::keys(app.cx, "ctrl-a");
    app.cx.simulate_input("#ff8800");
    assert!(shows(app.cx, "#FF8800"), "capitals");
    let color = edits(app.cx, &state)
        .subtitles
        .and_then(|s| s.speaker(2).map(|sp| sp.color.clone()));
    assert_eq!(color.as_deref(), Some("#FF8800"));
}
