//! The tests of the editor: the subtitles and the speakers (WP-GP8).

use fn8_app::model::AppModel;
use fn8_app::screens::editor::state::{RenamePlace, SAVE_DELAY};
use fn8_app::screens::editor::video_subs::VideoSubsPart;
use fn8_app::screens::editor::{
    EditorOrder, EditorState, EditorView, Selection, SpeakerRename, Workspace,
};
use fn8_app::shell::{AppView, ScreenId};
use fn8_subtitles::ModelState;
use fn8_types::edit::{
    ClipEdits, SPEAKER_COLORS, SubtitleKind, SubtitleLine, SubtitleStyle, SubtitleWord, Subtitles,
    Transcript, VoiceTrack,
};
use fn8_ui::types::{
    ExportOutput, ExportState, ExportTarget, JobKind, QueuedExport, SpeakerChange,
};
use fn8_ui::{AppEvent, Backend as _, UiEvent};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};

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

/// The editor of the first clip with the subtitles of [`sample`] in the tab `Subtitles`, the
/// picture box 960 x 540.
fn subtitled(cx: &mut TestAppContext) -> EditorApp<'_> {
    let app = editor_app(cx);
    let state = app.state.clone();
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            let mut next = state.edits().cloned().expect("the edits");
            next.subtitles = Some(sample());
            assert!(state.commit(Some(next), None, cx), "the subtitles");
            state.set_workspace(Workspace::Subtitles, cx);
            state.set_picture_size(size(px(960.0), px(540.0)), cx);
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

#[gpui::test]
fn the_screen_opens(cx: &mut TestAppContext) {
    let (_, _, _, cx) = common::app(
        cx,
        fn8_app::shell::Route::Editor {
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
    // A failed job: `Subtitles failed` and `Retry`.
    send(
        cx,
        &model,
        vec![job(
            1,
            &path,
            JobKind::Subtitles,
            ExportState::Failed {
                error: "the model stopped".into(),
            },
        )],
    );
    assert!(shows(cx, "Subtitles failed"));
    assert!(shows(cx, "Retry"));
    // With lines: the style, the speaker of the selection, the head and the list.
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
fn five_cases_of_the_engine_give_the_same_edits_through_the_controls(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    // 1. A move of a line: line 1 (speaker 2) to speaker 3 with the key 3.
    let before = edits(app.cx, &state);
    let expected = engine(
        &app,
        &before,
        SpeakerChange::MoveLines {
            lines: vec![1],
            speaker: 3,
        },
    );
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.order(EditorOrder::MoveLine(3), cx);
        });
    });
    app.cx.run_until_parked();
    assert_eq!(edits(app.cx, &state), expected, "the move");
    // 2. A new speaker: `New` of the tools row.
    let before = edits(app.cx, &state);
    let selected = state.read_with(app.cx, |s, _| s.selection());
    let Selection::Line(index) = selected else {
        panic!("the moved line stays selected: {selected:?}");
    };
    let expected = engine(
        &app,
        &before,
        SpeakerChange::NewSpeaker { lines: vec![index] },
    );
    common::click(app.cx, "line-new");
    assert_eq!(edits(app.cx, &state), expected, "the new speaker");
    // 3. A split of a line: line `he is low push` at the playhead between its words.
    let before = edits(app.cx, &state);
    let split = before
        .subtitles
        .as_ref()
        .and_then(|s| s.lines.iter().position(|l| l.text() == "he is low push"))
        .expect("the line");
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(split), cx);
            // Between `is` (3.5 s) and `low` (4.0 s): the second line starts at `low`.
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
    common::click(app.cx, "line-split");
    assert_eq!(edits(app.cx, &state), expected, "the split");
    // 4. A rename in the panel: Enter starts the typing, Enter ends it.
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
    assert_eq!(
        state.read_with(app.cx, |s, _| s.rename()),
        None,
        "the typing ended"
    );
    // 5. A merge: the `More` menu of the speaker, `Merge into`, then the key of a speaker.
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
    assert!(
        state.read_with(app.cx, |s, _| s.speaker_menu()),
        "the menu opened"
    );
    // The keys of the menu: End goes to `Merge into`, Enter opens its list, and the key of a
    // speaker takes it.
    common::keys(app.cx, "end enter");
    assert_eq!(
        common::count_nodes(app.cx, "Menu", Some("Merge into")),
        1,
        "the list Merge into"
    );
    assert_eq!(
        common::focused_name(app.cx).as_deref(),
        Some("Merge into"),
        "the list has the focus"
    );
    common::keys(app.cx, &into.to_string());
    assert_eq!(edits(app.cx, &state), expected, "the merge");
    let snack = app.model.read_with(app.cx, |model, cx| {
        model.snack(cx).map(|s| s.text.to_string())
    });
    assert_eq!(snack.as_deref(), Some("Merged"));
    // Each change is 1 undo step, and undo keeps the selected line.
    let selected = state.read_with(app.cx, |s, _| s.selection());
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.undo(cx)));
    assert_eq!(edits(app.cx, &state), before, "1 step");
    assert_eq!(state.read_with(app.cx, |s, _| s.selection()), selected);
}

#[gpui::test]
fn the_name_of_a_speaker_takes_enter_esc_24_characters_and_a_voice(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    // A voice that fn8 remembers, for the list below the name.
    let mira = app
        .mock
        .voices()
        .voice_for_name("Mira", "#33E0FF")
        .expect("a voice");
    let (model, view_state) = (app.model.clone(), state.clone());
    app.cx.update(|_, cx| {
        fn8_app::screens::editor::speakers::read_voices(&model, &view_state, cx);
        state.update(cx, |state, cx| state.select(Selection::Line(1), cx));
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
fn a_job_that_ends_while_an_edit_waits_keeps_its_lines(cx: &mut TestAppContext) {
    let EditorApp {
        mock,
        model,
        state,
        path,
        duration,
        cx,
        ..
    } = editor_app(cx);
    // An edit of the user waits for its store.
    cx.update(|_, cx| {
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
    let mut written = mock
        .clip_edits(&path)
        .expect("the read")
        .unwrap_or_else(|| ClipEdits::new(duration as u32));
    written.subtitles = Some(lines.clone());
    mock.set_clip_edits(&path, Some(&written))
        .expect("the job writes");
    mock.set_transcript(
        &path,
        Some(&Transcript {
            lines: lines.lines.clone(),
            tracks: vec![VoiceTrack::Mic, VoiceTrack::Discord],
            split: None,
        }),
    )
    .expect("the transcript");
    let running = ExportState::Running {
        done_ms: 10,
        total_ms: 100,
        step: None,
    };
    send(cx, &model, vec![job(7, &path, JobKind::Subtitles, running)]);
    send(
        cx,
        &model,
        vec![job(
            7,
            &path,
            JobKind::Subtitles,
            ExportState::Transcribed {
                lines: 5,
                written: true,
                split: None,
            },
        )],
    );
    cx.executor().advance_clock(SAVE_DELAY * 3);
    cx.run_until_parked();
    let shown = edits(cx, &state);
    assert_eq!(
        shown.subtitles.as_ref(),
        Some(&lines),
        "the lines of the job"
    );
    assert_eq!(shown.start_ms, 1_000, "the edit of the user stays");
    let stored = mock.clip_edits(&path).expect("the read").expect("stored");
    assert_eq!(
        stored.subtitles.as_ref(),
        Some(&lines),
        "no older store replaced them"
    );
    assert_eq!(stored.start_ms, 1_000);
    assert!(
        state.read_with(cx, |s, _| s.transcript().is_some()),
        "the transcript"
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
fn a_click_selects_a_double_click_types_and_a_drag_moves(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.set_playhead(3_100.0, cx)));
    app.cx.run_until_parked();
    common::click(app.cx, "video-subs-1");
    assert_eq!(
        state.read_with(app.cx, |s, _| s.selection()),
        Selection::Line(1)
    );
    // The arrow keys move the position in steps of 1%.
    common::keys(app.cx, "left");
    let position = edits(app.cx, &state)
        .subtitles
        .and_then(|s| s.style.position)
        .expect("a position");
    assert_eq!(
        (position.x, position.y),
        (0.5, 0.92),
        "snapped to the center line"
    );
    common::keys(app.cx, "up");
    let position = edits(app.cx, &state)
        .subtitles
        .and_then(|s| s.style.position)
        .expect("a position");
    assert_eq!((position.x, position.y), (0.5, 0.91));
    // A double click types the line in the tab.
    let at = common::center(app.cx, "video-subs-1");
    app.cx.simulate_click(at, gpui::Modifiers::none());
    app.cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: at,
        modifiers: gpui::Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    app.cx.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position: at,
        modifiers: gpui::Modifiers::none(),
        click_count: 2,
    });
    app.cx.run_until_parked();
    assert!(state.read_with(app.cx, |s, _| s.editing()), "the typing");
    assert!(shows(app.cx, "Words of line 2"));
}

#[gpui::test]
fn the_typing_of_a_line_changes_its_words_and_splits_and_joins(cx: &mut TestAppContext) {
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
    let words = |cx: &mut VisualTestContext| {
        edits(cx, &state).subtitles.expect("subtitles").lines[1].text()
    };
    assert_eq!(words(app.cx), "he is low push now");
    assert_eq!(state.read_with(app.cx, |s, _| s.caret_word()), Some(5));
    // Enter ends the typing; a line with no words goes away.
    common::keys(app.cx, "enter");
    assert!(!state.read_with(app.cx, |s, _| s.editing()));
    let count = edits(app.cx, &state)
        .subtitles
        .expect("subtitles")
        .lines
        .len();
    app.cx
        .update(|_, cx| state.update(cx, |state, cx| state.set_editing(true, cx)));
    app.cx.run_until_parked();
    common::keys(app.cx, "ctrl-a backspace escape");
    assert_eq!(
        edits(app.cx, &state)
            .subtitles
            .expect("subtitles")
            .lines
            .len(),
        count - 1,
        "the empty line went away"
    );
    // J joins the selected line with the next line of its speaker.
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(0), cx);
            state.order(EditorOrder::JoinLine, cx);
        });
    });
    app.cx.run_until_parked();
    let joined = edits(app.cx, &state).subtitles.expect("subtitles");
    assert_eq!(
        joined.lines.len(),
        count - 1,
        "no line of the owner follows: no join"
    );
}

#[gpui::test]
fn the_wheel_sets_a_color_and_the_look_has_no_hue_outside_its_areas(cx: &mut TestAppContext) {
    common::init(cx);
    cx.update(fn8_app::kit::record_picture_areas);
    let app = subtitled(cx);
    let state = app.state.clone();
    // The base layout of the editor stacks its parts in 1 column (WP-GP6 places them): a
    // small picture keeps the color control of the tab inside the window.
    app.cx.simulate_resize(size(px(1280.0), px(1000.0)));
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.set_picture_size(size(px(320.0), px(180.0)), cx);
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
    // An arrow key sets the color at once; Esc closes the wheel.
    common::keys(app.cx, "right");
    let color = edits(app.cx, &state)
        .subtitles
        .and_then(|s| s.speaker(2).map(|sp| sp.color.clone()))
        .expect("the color");
    assert_ne!(color, SPEAKER_COLORS[1], "the arrow changed the color");
    assert!(
        fn8_view::wheel::cell_of(&color).is_some(),
        "a cell of the wheel"
    );
    // The look checks with the wheel open: no hue outside the declared areas.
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
    common::keys(app.cx, "escape");
    assert!(
        !shows(app.cx, "Wheel: Color of Speaker 2"),
        "Esc closed the wheel"
    );
}

#[gpui::test]
fn the_tools_row_and_the_filter_follow_the_selection(cx: &mut TestAppContext) {
    let app = subtitled(cx);
    let state = app.state.clone();
    // No line: the actions are off.
    assert!(shows(app.cx, "Line"), "the tools row");
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(3), cx);
            state.set_line_filter(fn8_view::speakers::LineFilter::Speaker(2), cx);
        });
    });
    app.cx.run_until_parked();
    assert!(shows(app.cx, "2/5"), "the count of the filter");
    // H hides the current speaker, Shift+H shows only it.
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.order(EditorOrder::HideSpeaker { only: false }, cx)
        });
    });
    app.cx.run_until_parked();
    let hidden = |cx: &mut VisualTestContext, n: u8| {
        edits(cx, &state).subtitles.is_some_and(|s| s.is_hidden(n))
    };
    assert!(hidden(app.cx, 2), "H");
    // A move to another speaker leaves the list of the filter: the next line is selected.
    app.cx.update(|_, cx| {
        state.update(cx, |state, cx| {
            state.select(Selection::Line(1), cx);
            state.order(EditorOrder::MoveLine(3), cx);
        });
    });
    app.cx.run_until_parked();
    let selection = state.read_with(app.cx, |s, _| s.selection());
    let lines = edits(app.cx, &state).subtitles.expect("subtitles").lines;
    let Selection::Line(next) = selection else {
        panic!("the next line: {selection:?}");
    };
    assert_eq!(lines[next].text(), "rotate B");
    assert!(shows(app.cx, "rotate B"));
}

/// The pictures of the GPU test: 1 size of `FN8_SUBS_GPU_SIZE` (1280 or 2560).
const GPU_SIZES: [(u32, u32); 2] = [(1280, 800), (2560, 1440)];
/// The longest GPU run: the rule of the owner is under 60 s.
const GPU_BUDGET: std::time::Duration = std::time::Duration::from_secs(50);

/// A state of the editor for a picture.
#[derive(Clone, Copy, Debug)]
enum Shot {
    Model,
    Download,
    Start,
    Transcribing,
    Splitting,
    Lines,
    Typing,
    SpeakerMenu,
    WordPop,
}

impl Shot {
    fn name(self) -> &'static str {
        match self {
            Shot::Model => "model",
            Shot::Download => "download",
            Shot::Start => "start",
            Shot::Transcribing => "transcribing",
            Shot::Splitting => "splitting",
            Shot::Lines => "lines",
            Shot::Typing => "typing",
            Shot::SpeakerMenu => "speaker-menu",
            Shot::WordPop => "word-pop",
        }
    }

    /// Put the editor of `view` into this state, as the backend and the user do.
    fn apply(self, view: &AppView, path: &std::path::Path, cx: &mut gpui::App) {
        let model = view.model().clone();
        let state = view
            .screen_view(ScreenId::Editor)
            .cloned()
            .and_then(|v| v.downcast::<EditorView>().ok())
            .map(|editor| editor.read(cx).state().clone())
            .expect("the editor");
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
        state.update(cx, |state, cx| {
            state.set_workspace(Workspace::Subtitles, cx);
            state.set_picture_size(size(px(480.0), px(270.0)), cx);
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
            Shot::Transcribing | Shot::Splitting => {
                let step = if matches!(self, Shot::Transcribing) {
                    fn8_subtitles::JobStep::Transcribing
                } else {
                    fn8_subtitles::JobStep::Splitting
                };
                event(
                    cx,
                    UiEvent::Exports {
                        jobs: vec![job(1, path, JobKind::Subtitles, running(step))],
                    },
                );
            }
            Shot::Lines => {
                event(cx, UiEvent::Exports { jobs: Vec::new() });
                state.update(cx, |state, cx| {
                    let mut next = state.edits().cloned().expect("the edits");
                    next.subtitles = Some(sample());
                    state.commit(Some(next), None, cx);
                    state.select(Selection::Line(3), cx);
                    state.set_playhead(8_600.0, cx);
                });
            }
            Shot::Typing => state.update(cx, |state, cx| state.set_editing(true, cx)),
            Shot::SpeakerMenu => state.update(cx, |state, cx| {
                state.set_editing(false, cx);
                state.set_speaker_menu(true, cx);
            }),
            Shot::WordPop => state.update(cx, |state, cx| {
                state.set_speaker_menu(false, cx);
                let mut next = state.edits().cloned().expect("the edits");
                if let Some(s) = next.subtitles.as_mut() {
                    s.style.kind = SubtitleKind::Pop;
                }
                state.commit(Some(next), None, cx);
                state.set_playhead(8_700.0, cx);
            }),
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

/// Draw `window` until 2 frames in a row paint the same quads, then 1 frame in which each
/// view draws again, and read the picture back from the GPU.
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
    for _ in 0..8 {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(16))
            .await;
        let quads: Vec<_> = window.update(cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            window.painted_quads().iter().map(|q| q.bounds).collect()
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

/// A view of the color control with its wheel open and the font list open: the 2 popups of
/// the tab, alone in a hidden window.
struct Popups {
    color: Entity<fn8_app::kit::wheel::ColorControl>,
}

impl gpui::Render for Popups {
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
        fn8_app::kit::root("popups", window, cx).child(
            gpui::div()
                .flex()
                .gap(px(48.0))
                .p(px(24.0))
                .child(
                    fn8_app::kit::Select::new(
                        "sub-font",
                        "Font",
                        fonts,
                        "Cascadia Mono".to_owned(),
                    )
                    .list()
                    .open(),
                )
                .child(gpui::div().w(px(320.0)).child(self.color.clone())),
        )
    }
}

/// Each state of the tab and the workspace in 1 hidden window of `width` x `height`.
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
    let route = fn8_app::shell::Route::Editor { path: path.clone() };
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
            .timer(std::time::Duration::from_millis(30))
            .await;
    }
    let shots: Vec<Shot> = if width > 2000 {
        vec![Shot::Lines]
    } else {
        vec![
            Shot::Model,
            Shot::Download,
            Shot::Start,
            Shot::Transcribing,
            Shot::Splitting,
            Shot::Lines,
            Shot::Typing,
            Shot::SpeakerMenu,
            Shot::WordPop,
        ]
    };
    for shot in shots {
        if start.elapsed() > GPU_BUDGET {
            failures.push(format!("{width}x{height}: the run took too long"));
            break;
        }
        window.update(cx, |view, _, cx| shot.apply(view, &path, cx))?;
        let picture = settled(any, cx).await?;
        let name = format!("subtitles-{}-{width}x{height}-{theme_name}", shot.name());
        failures.extend(checked(&name, &picture)?);
    }
    any.update(cx, |_, window, _| window.remove_window())?;
    if width < 2000 {
        // The 2 popups of the tab: the wheel open and the font list open.
        let popups: gpui::WindowHandle<Popups> = cx
            .update(|cx| {
                cx.open_window(hidden(width, height), |window, cx| {
                    let color = cx.new(|cx| {
                        fn8_app::kit::wheel::ColorControl::new(
                            "speaker-color",
                            "Color",
                            "Color of Mira",
                            fn8_view::speakers::speaker_swatches()
                                .map(|(n, h)| (n.into(), h.into()))
                                .collect(),
                            "#33E0FF",
                            window,
                            cx,
                        )
                    });
                    color.update(cx, |control, cx| control.open(window, cx));
                    cx.new(|_| Popups { color })
                })
            })
            .await?;
        let any: gpui::AnyWindowHandle = popups.into();
        fn8_app::shell::size_hidden_windows(width, height);
        let picture = settled(any, cx).await?;
        failures.extend(checked(
            &format!("subtitles-wheel-fonts-{width}x{height}-{theme_name}"),
            &picture,
        )?);
        any.update(cx, |_, window, _| window.remove_window())?;
    }
    Ok(failures)
}

/// The pictures of the tab `Subtitles`, the tools row `Line`, the subtitles over the picture,
/// the wheel and the font list in hidden windows on the GPU, with the checks of the look:
/// `FN8_SUBS_GPU_SIZE=1280` (dark and light) or `2560` (dark), each run under 60 s.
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

#[gpui::test]
fn the_speaker_menu_takes_clicks_and_opens_the_list_merge_into(cx: &mut TestAppContext) {
    use gpui::IntoElement as _;
    use std::cell::Cell;
    use std::rc::Rc;

    use fn8_app::kit::MenuItem;
    use fn8_app::kit::wheel::OpenMenu;

    // The menu of the speaker as the tab draws it: its screen holds the open state, `Merge
    // into` replaces the items with the list, and a close tells the screen.
    let open: Rc<Cell<Option<u64>>> = Rc::default();
    let merge: Rc<Cell<bool>> = Rc::default();
    let runs = common::calls::<&'static str>();
    let (o, m, r) = (Rc::clone(&open), Rc::clone(&merge), Rc::clone(&runs));
    let cx = common::open(cx, move |_, _| {
        let items = if m.get() {
            let r = Rc::clone(&r);
            vec![Some(
                MenuItem::new("3 Mira", move |_, _| r.borrow_mut().push("mira")).detail("3"),
            )]
        } else {
            let (o, m, r) = (Rc::clone(&o), Rc::clone(&m), Rc::clone(&r));
            vec![
                Some(MenuItem::new("Rename", move |_, _| {
                    r.borrow_mut().push("rename")
                })),
                None,
                Some(MenuItem::new("Merge into", move |window, _| {
                    m.set(true);
                    o.set(Some(o.get().unwrap_or(0) + 1));
                    window.refresh();
                })),
            ]
        };
        let menu_aria = if m.get() { "Merge into" } else { "Speaker 2" };
        let (toggle, reset) = (Rc::clone(&o), Rc::clone(&m));
        OpenMenu::new(
            "more",
            "More",
            menu_aria,
            items,
            o.get(),
            move |opening, window, _| {
                toggle.set(opening.then(|| toggle.get().unwrap_or(0) + 1));
                if !opening {
                    reset.set(false);
                }
                window.refresh();
            },
        )
        .into_any_element()
    });
    common::click(cx, "more-button");
    assert_eq!(
        common::count_nodes(cx, "Menu", Some("Speaker 2")),
        1,
        "a click opens it"
    );
    common::click(cx, "more-menu-item-2");
    assert_eq!(
        common::count_nodes(cx, "Menu", Some("Merge into")),
        1,
        "a click on Merge into opens its list"
    );
    assert_eq!(common::focused_name(cx).as_deref(), Some("Merge into"));
    common::click(cx, "more-menu-item-0");
    assert_eq!(*runs.borrow(), vec!["mira"], "a click takes the speaker");
    assert_eq!(open.get(), None, "the screen heard the close");
    assert!(!merge.get());
    assert_eq!(common::count_nodes(cx, "Menu", None), 0, "the menu closed");
}
