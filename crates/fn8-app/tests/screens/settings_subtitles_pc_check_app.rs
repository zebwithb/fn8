//! The tests of Settings > Subtitles, PC check, App (WP-GP11).
//!
//! Each test opens the app on the test platform of GPUI with the quiet model: the mock backend,
//! no microphone, and the gate that blocks each real call (`Not in demo`). The ends of a log
//! export are tested in `src/screens/settings/app.rs`: the export is a real call.

use std::sync::Arc;
use std::time::Duration;

use fn8_app::model::{AppModel, PcState, UpdateState, local_now};
use fn8_app::screens::settings::{SaveSection, SectionOrder, SettingsView};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_subtitles::{DownloadFailure, ModelState};
use fn8_types::ipc::{KeyPress, PressResult, Status};
use fn8_ui::{
    AppEvent, Backend as _, FindingGroup, FindingLevel, MockBackend, PcCheck, PcFinding, UiEvent,
};
use fn8_view::logs::{PressMark, press_time, press_view};
use fn8_view::pc_check::{LEVELS, TIP_FOUND, TIP_LAST_RUN, count_findings, sort_findings};
use gpui::{
    AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput,
    TestAppContext, VisualTestContext,
};

use crate::common::{self, app_on, click, count_nodes, focused_name, keys, tree};

#[gpui::test]
fn the_sections_open(cx: &mut TestAppContext) {
    for slug in ["subtitles", "pc-check", "app"] {
        let (_, _, _, cx) = common::app(cx, fn8_app::shell::Route::settings(Some(slug)), false);
        let title = slug.replace('-', " ").to_uppercase();
        assert!(common::tree(cx).contains(&format!("\"{title}\"")), "{slug}");
    }
}

/// The window on Settings > `slug` with `mock`.
fn open<'a>(
    cx: &'a mut TestAppContext,
    mock: MockBackend,
    slug: &str,
) -> (
    Arc<MockBackend>,
    Entity<AppModel>,
    Entity<AppView>,
    &'a mut VisualTestContext,
) {
    app_on(cx, Arc::new(mock), Route::settings(Some(slug)), false)
}

/// The text and the detail of the snackbar.
fn snack(model: &Entity<AppModel>, cx: &mut VisualTestContext) -> Option<(String, Option<String>)> {
    cx.update(|_, cx| {
        model.read(cx).snack(cx).map(|snack| {
            (
                snack.text.to_string(),
                snack.detail.as_ref().map(ToString::to_string),
            )
        })
    })
}

/// The model gets `event`, as from the backend.
fn event(model: &Entity<AppModel>, event: UiEvent, cx: &mut VisualTestContext) {
    cx.update(|_, cx| model.update(cx, |model, cx| model.handle_event(AppEvent::Ui(event), cx)));
    cx.run_until_parked();
}

/// The labels of the nodes of `role` below the node `parent_role` named `parent`, in the order
/// of the tree (`labels_in` of `tests/kit_shared.rs`).
fn labels(cx: &mut VisualTestContext, parent_role: &str, parent: &str, role: &str) -> Vec<String> {
    subtree(cx, parent_role, parent)
        .into_iter()
        .filter(|(node_role, _)| node_role == role)
        .map(|(_, label)| label)
        .collect()
}

/// The role and the name of each named node below the node `parent_role` named `parent`, in
/// the order of the tree: its label, or the value of a text.
fn subtree(cx: &mut VisualTestContext, parent_role: &str, parent: &str) -> Vec<(String, String)> {
    let tree: serde_json::Value = serde_json::from_str(&tree(cx)).expect("JSON");
    let all = &tree["nodes"];
    let start = all
        .as_object()
        .into_iter()
        .flat_map(|nodes| nodes.iter())
        .find(|(_, node)| {
            node["aria"]["role"].as_str() == Some(parent_role)
                && node["aria"]["label"].as_str() == Some(parent)
        })
        .map(|(key, _)| key.clone());
    let mut out = Vec::new();
    let mut stack: Vec<String> = start.into_iter().collect();
    while let Some(key) = stack.pop() {
        let node = &all[&key];
        let aria = &node["aria"];
        if let Some(label) = aria["label"].as_str().or(aria["value"].as_str()) {
            let role = aria["role"].as_str().unwrap_or_default();
            out.push((role.to_owned(), label.to_owned()));
        }
        if let Some(children) = node["children"].as_array() {
            stack.extend(
                children
                    .iter()
                    .rev()
                    .filter_map(|child| child.as_str().map(str::to_owned)),
            );
        }
    }
    out
}

/// Press and release the left button on the element `selector`, then run `then` in the same
/// update: a backend event or a change that comes while the call of the click runs.
fn click_then(
    cx: &mut VisualTestContext,
    selector: &'static str,
    then: impl FnOnce(&mut gpui::Window, &mut gpui::App),
) {
    let position = common::center(cx, selector);
    cx.update(|window, cx| {
        window.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                position,
                modifiers: Modifiers::none(),
                button: MouseButton::Left,
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                position,
                modifiers: Modifiers::none(),
                button: MouseButton::Left,
                click_count: 1,
            }),
            cx,
        );
        then(window, cx);
    });
    cx.run_until_parked();
}

/// The stored config of the mock.
fn stored(mock: &MockBackend) -> fn8_types::config::Config {
    mock.read_config().expect("the config of the mock")
}

/// Let `ms` pass on the clock of the test.
fn wait(cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

/// The time of a menu to open or close, and a frame (`settle` of `tests/model.rs`).
fn settle(cx: &mut VisualTestContext) {
    wait(cx, 300);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

// ---- Subtitles ----

const SPEECH_NONE: ModelState = ModelState::None {
    download_bytes: 487_855_297,
    disk_bytes: 671_220_638,
};

#[gpui::test]
fn each_state_of_the_speech_model_has_its_row(cx: &mut TestAppContext) {
    let states = [
        (SPEECH_NONE, vec!["0.5 GB", "Download"]),
        (
            ModelState::Downloading {
                done_bytes: 212_000_000,
                total_bytes: 602_000_000,
            },
            vec!["Download progress", "212/602 MB", "Cancel"],
        ),
        (
            ModelState::Failed {
                reason: DownloadFailure::Network,
                download_bytes: 487_855_297,
                disk_bytes: 671_220_638,
            },
            vec!["0.5 GB", "Download", "Download failed", "Retry"],
        ),
        (
            ModelState::Ready {
                disk_bytes: 602_000_000,
            },
            vec!["602 MB", "Remove"],
        ),
    ];
    for (state, texts) in states {
        let mock = MockBackend::new();
        mock.set_subtitle_model(state);
        let (_, _, _, cx) = open(cx, mock, "subtitles");
        let shown = tree(cx);
        for text in texts {
            assert!(shown.contains(&format!("\"{text}\"")), "{state:?}: {text}");
        }
    }
}

#[gpui::test]
fn the_tips_of_the_model_rows_name_the_sizes_and_the_reason(cx: &mut TestAppContext) {
    let mock = MockBackend::new();
    mock.set_subtitle_model(ModelState::Failed {
        reason: DownloadFailure::DiskFull,
        download_bytes: 487_855_297,
        disk_bytes: 671_220_638,
    });
    mock.set_voice_model(ModelState::None {
        download_bytes: 36_555_423,
        disk_bytes: 35_589_892,
    });
    let (_, _, _, cx) = open(cx, mock, "subtitles");
    let shown = tree(cx);
    for text in [
        "The speech model is a file of 0.5 GB, and fn8 downloads it only after a click.",
        "The disk has less than 0.7 GB free, so make room and try again.",
        "The voice model is a file of 36.6 MB that finds who speaks, and fn8 downloads it after a click.",
        "36.6 MB",
        "Download the model first, because automatic subtitles need it.",
    ] {
        assert!(shown.contains(text), "{text}");
    }
}

#[gpui::test]
fn download_shows_the_model_and_turns_auto_subtitles_on(cx: &mut TestAppContext) {
    let mock = MockBackend::new();
    mock.set_subtitle_model(SPEECH_NONE);
    let (mock, model, _, cx) = open(cx, mock, "subtitles");
    // With no model the switch is off and takes no click.
    click(cx, "auto-subtitles");
    assert!(!stored(&mock).subtitles.auto, "a disabled switch");
    click(cx, "model-download");
    assert!(
        tree(cx).contains("\"Remove\""),
        "the mock model is ready at once"
    );
    assert!(matches!(
        cx.update(|_, cx| model.read(cx).models(cx).speech),
        Some(ModelState::Ready { .. })
    ));
    click(cx, "auto-subtitles");
    assert!(stored(&mock).subtitles.auto, "the switch writes the config");
}

/// `Auto subtitles` on in the stored config and the model.
fn auto_on(model: &Entity<AppModel>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.update_config(|c| c.subtitles.auto = true, cx)
        });
    });
    cx.run_until_parked();
}

fn auto_shown(model: &Entity<AppModel>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| model.read(cx).config(cx).expect("config").subtitles.auto)
}

#[gpui::test]
fn remove_then_ctrl_z_within_8_s_gives_the_model_and_auto_subtitles_back(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = open(cx, MockBackend::new(), "subtitles");
    auto_on(&model, cx);
    click(cx, "model-remove");
    assert_eq!(
        snack(&model, cx).map(|s| s.0).as_deref(),
        Some("Model removed")
    );
    assert!(
        !stored(&mock).subtitles.auto,
        "Remove turns Auto subtitles off"
    );
    assert!(
        !auto_shown(&model, cx),
        "the section reads the config again"
    );
    assert!(tree(cx).contains("\"Download\""));
    wait(cx, 7_000);
    keys(cx, "ctrl-z");
    assert!(matches!(
        cx.update(|_, cx| model.read(cx).models(cx).speech),
        Some(ModelState::Ready { .. })
    ));
    assert!(stored(&mock).subtitles.auto, "Undo turns it on again");
    assert!(auto_shown(&model, cx));
}

#[gpui::test]
fn ctrl_z_after_8_s_gives_nothing_back(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = open(cx, MockBackend::new(), "subtitles");
    auto_on(&model, cx);
    click(cx, "model-remove");
    wait(cx, 8_100);
    keys(cx, "ctrl-z");
    assert!(matches!(
        cx.update(|_, cx| model.read(cx).models(cx).speech),
        Some(ModelState::None { .. })
    ));
    assert!(!stored(&mock).subtitles.auto);
}

#[gpui::test]
fn undo_of_the_snackbar_gives_the_model_back(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "subtitles");
    click(cx, "model-remove");
    let run = cx.update(|_, cx| {
        model
            .read(cx)
            .snack(cx)
            .and_then(|snack| snack.action.clone())
            .expect("Undo")
    });
    assert_eq!(run.label.as_ref(), "Undo");
    assert_eq!(run.hint.as_deref(), Some("Ctrl+Z"));
    cx.update(|window, cx| (run.run)(window, cx));
    cx.run_until_parked();
    assert!(matches!(
        cx.update(|_, cx| model.read(cx).models(cx).speech),
        Some(ModelState::Ready { .. })
    ));
}

#[gpui::test]
fn after_remove_another_change_keeps_auto_subtitles_off(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = open(cx, MockBackend::new(), "subtitles");
    auto_on(&model, cx);
    click(cx, "model-remove");
    click(cx, "remember-voices");
    let config = stored(&mock);
    assert!(
        !config.subtitles.remember_voices,
        "the other change is written"
    );
    assert!(!config.subtitles.auto, "and Auto subtitles stays off");
}

#[gpui::test]
fn an_event_of_the_model_while_its_call_runs_stays(cx: &mut TestAppContext) {
    for (selector, which) in [
        ("model-download", fn8_app::model::ModelKind::Speech),
        ("voice-model-download", fn8_app::model::ModelKind::Voice),
    ] {
        let mock = MockBackend::new();
        mock.set_subtitle_model(SPEECH_NONE);
        mock.set_voice_model(ModelState::None {
            download_bytes: 36_555_423,
            disk_bytes: 35_589_892,
        });
        let (_, model, _, cx) = open(cx, mock, "subtitles");
        let failed = ModelState::Failed {
            reason: DownloadFailure::Network,
            download_bytes: 487_855_297,
            disk_bytes: 671_220_638,
        };
        // The download fails at once: the backend sends `Failed` before the call gives its
        // older state back (the mock gives `Ready`).
        let event = match which {
            fn8_app::model::ModelKind::Speech => UiEvent::SubtitleModel { model: failed },
            fn8_app::model::ModelKind::Voice => UiEvent::VoiceModel { model: failed },
        };
        let m = model.clone();
        click_then(cx, selector, move |_, cx| {
            m.update(cx, |m, cx| m.handle_event(AppEvent::Ui(event), cx));
        });
        let models = cx.update(|_, cx| model.read(cx).models(cx));
        let state = match which {
            fn8_app::model::ModelKind::Speech => models.speech,
            fn8_app::model::ModelKind::Voice => models.voice,
        };
        assert_eq!(state, Some(failed), "{selector}: the newer event stays");
        let shown = tree(cx);
        assert!(shown.contains("\"Download failed\""), "{selector}");
        assert!(shown.contains("\"Retry\""), "{selector}");
    }
}

/// `Remove` while a write of `Auto subtitles` is in flight: the order of the 2 background
/// jobs changes with the seed, so the test runs many seeds.
#[gpui::test(iterations = 24)]
fn remove_during_a_write_in_flight_keeps_auto_subtitles_off(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = open(cx, MockBackend::new(), "subtitles");
    let m = model.clone();
    click_then(cx, "model-remove", move |_, cx| {
        m.update(cx, |m, cx| m.update_config(|c| c.subtitles.auto = true, cx));
    });
    wait(cx, 100);
    assert!(
        matches!(
            cx.update(|_, cx| model.read(cx).models(cx).speech),
            Some(ModelState::None { .. })
        ),
        "removed"
    );
    assert!(!stored(&mock).subtitles.auto, "the stored config");
    assert!(!auto_shown(&model, cx), "the shown config");
}

#[gpui::test]
fn the_bar_of_a_failed_download_has_8_px_above_and_below(cx: &mut TestAppContext) {
    let mock = MockBackend::new();
    mock.set_subtitle_model(ModelState::Failed {
        reason: DownloadFailure::Network,
        download_bytes: 487_855_297,
        disk_bytes: 671_220_638,
    });
    let (_, _, _, cx) = open(cx, mock, "subtitles");
    cx.run_until_parked();
    let row = cx.debug_bounds("model-row-box").expect("the row");
    let bar = cx.debug_bounds("model-failed-box").expect("the bar");
    let block = cx.debug_bounds("model-block").expect("the row and its bar");
    assert_eq!(f32::from(bar.top() - row.bottom()), 8.0, "above");
    assert_eq!(f32::from(block.bottom() - bar.bottom()), 8.0, "below");
}

#[gpui::test]
fn the_voice_model_downloads_and_removes_with_no_undo(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "subtitles");
    assert!(tree(cx).contains("\"35.6 MB\""), "the size on the disk");
    click(cx, "voice-model-remove");
    assert!(matches!(
        cx.update(|_, cx| model.read(cx).models(cx).voice),
        Some(ModelState::None { .. })
    ));
    assert_eq!(snack(&model, cx), None, "no snackbar");
    click(cx, "voice-model-download");
    assert!(matches!(
        cx.update(|_, cx| model.read(cx).models(cx).voice),
        Some(ModelState::Ready { .. })
    ));
}

/// A mock with the voices `names`.
fn with_voices(names: &[&str]) -> MockBackend {
    let mock = MockBackend::new();
    for name in names {
        mock.voices()
            .voice_for_name(name, "#FFFFFF")
            .expect("a voice");
    }
    mock
}

#[gpui::test]
fn no_voice_shows_no_voices_and_no_more(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open(cx, MockBackend::new(), "subtitles");
    let shown = tree(cx);
    assert!(shown.contains("\"No voices\""));
    assert_eq!(count_nodes(cx, "Button", Some("More")), 0);
}

#[gpui::test]
fn the_cross_of_a_voice_removes_it_with_undo(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = open(cx, with_voices(&["Mira", "Alex"]), "subtitles");
    assert_eq!(
        labels(cx, "List", "Voices", "ListItem"),
        ["Alex, 0 clips", "Mira, 0 clips"]
    );
    assert!(tree(cx).contains("\"0 clips · "), "the count and the day");
    // The rows are A to Z: Alex is row 0, Mira row 1.
    click(cx, "voice-1-remove");
    assert_eq!(
        snack(&model, cx),
        Some(("Voice removed".into(), Some("Mira".into())))
    );
    assert_eq!(labels(cx, "List", "Voices", "ListItem"), ["Alex, 0 clips"]);
    let undo = cx.update(|_, cx| model.read(cx).snack(cx).and_then(|s| s.action.clone()));
    let undo = undo.expect("Undo");
    cx.update(|window, cx| (undo.run)(window, cx));
    cx.run_until_parked();
    assert_eq!(mock.voices().list().len(), 2);
    assert_eq!(
        labels(cx, "List", "Voices", "ListItem"),
        ["Alex, 0 clips", "Mira, 0 clips"]
    );
}

#[gpui::test]
fn the_list_is_1_tab_stop_with_up_down_and_del(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = open(cx, with_voices(&["Mira", "Alex", "Sam"]), "subtitles");
    click(cx, "voice-0");
    assert_eq!(focused_name(cx).as_deref(), Some("Alex, 0 clips"));
    // Tab leaves the list: no cross is a Tab stop (`VoicesSection.svelte` line 175).
    keys(cx, "tab");
    let after = focused_name(cx).unwrap_or_default();
    assert!(
        !after.starts_with("Remove ") && !after.ends_with(" clips"),
        "Tab leaves the list, not to {after}"
    );
    keys(cx, "shift-tab");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Alex, 0 clips"),
        "Shift+Tab comes back to the active row"
    );
    keys(cx, "down");
    assert_eq!(focused_name(cx).as_deref(), Some("Mira, 0 clips"));
    keys(cx, "up up");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Alex, 0 clips"),
        "the first row stays"
    );
    keys(cx, "delete");
    assert_eq!(
        snack(&model, cx),
        Some(("Voice removed".into(), Some("Alex".into())))
    );
    assert_eq!(mock.voices().list().len(), 2);
    // Del on the last row: the new last row takes the focus.
    keys(cx, "down");
    assert_eq!(focused_name(cx).as_deref(), Some("Sam, 0 clips"));
    keys(cx, "delete");
    assert_eq!(
        snack(&model, cx),
        Some(("Voice removed".into(), Some("Sam".into())))
    );
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Mira, 0 clips"),
        "the focus stays in the list"
    );
}

#[gpui::test]
fn a_held_del_removes_1_voice(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, with_voices(&["Mira", "Alex", "Sam"]), "subtitles");
    click(cx, "voice-0");
    keys(cx, "delete");
    assert_eq!(mock.voices().list().len(), 2);
    // Windows repeats a held key as key-down events with `is_held`.
    for _ in 0..5 {
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("delete").expect("a key"),
            is_held: true,
            prefer_character_input: false,
        });
        cx.run_until_parked();
    }
    assert_eq!(mock.voices().list().len(), 2, "the repeats remove no voice");
}

#[gpui::test]
fn del_removes_the_voice_of_the_row_whose_cross_has_the_focus(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = open(cx, with_voices(&["Mira", "Alex", "Sam"]), "subtitles");
    click(cx, "voice-0");
    // The cross of row 1 (Mira): the row of its place then shows Sam, and the cross keeps
    // the focus.
    click(cx, "voice-1-remove");
    assert_eq!(
        snack(&model, cx),
        Some(("Voice removed".into(), Some("Mira".into())))
    );
    assert_eq!(focused_name(cx).as_deref(), Some("Remove Sam"));
    keys(cx, "delete");
    assert_eq!(
        snack(&model, cx),
        Some(("Voice removed".into(), Some("Sam".into()))),
        "the voice of the row with the focus, not the row of the last click"
    );
    let names: Vec<String> = mock.voices().list().into_iter().map(|v| v.name).collect();
    assert_eq!(names, ["Alex"]);
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Alex, 0 clips"),
        "the focus stays in the list"
    );
}

/// Del on the only voice: the help glyph of `Voices` takes the focus, so Tab goes on from the
/// section and not from the first Tab stop of the window.
#[gpui::test]
fn del_on_the_only_voice_gives_the_focus_to_the_help_of_voices(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, with_voices(&["Mira"]), "subtitles");
    click(cx, "voice-0");
    keys(cx, "delete");
    assert!(mock.voices().list().is_empty());
    assert_eq!(focused_name(cx).as_deref(), Some("Help: Voices"));
}

#[gpui::test]
fn remove_all_removes_each_voice_with_the_count(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = open(cx, with_voices(&["Mira", "Alex"]), "subtitles");
    click(cx, "voices-more-button");
    settle(cx);
    click(cx, "voices-more-menu-item-0");
    settle(cx);
    assert_eq!(
        snack(&model, cx),
        Some(("Voices removed".into(), Some("2".into())))
    );
    assert!(mock.voices().list().is_empty());
    assert!(tree(cx).contains("\"No voices\""));
}

// ---- PC check ----

fn finding(id: &str, level: FindingLevel, name: &str, detail: &str) -> PcFinding {
    PcFinding {
        id: id.into(),
        group: FindingGroup::PcState,
        level,
        name: name.into(),
        detail: detail.into(),
        fix: Some(format!("Fix {name}.")),
    }
}

fn three_levels() -> PcCheck {
    PcCheck {
        at_ms: 1_765_000_000_000,
        findings: vec![
            finding("hags", FindingLevel::Info, "GPU scheduling", "On"),
            finding(
                "xbox_game_bar",
                FindingLevel::MayAffect,
                "Xbox Game Bar",
                "Background recording on",
            ),
            finding(
                "save_key_taken",
                FindingLevel::Blocks,
                "Save key taken by another program",
                "F8 is used by a program that runs now",
            ),
        ],
    }
}

#[gpui::test]
fn the_first_run_shows_checking_and_running(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "pc-check");
    let shown = tree(cx);
    assert!(shown.contains("\"Checking\""));
    assert!(shown.contains(TIP_LAST_RUN));
    assert!(shown.contains(TIP_FOUND));
    assert!(
        !shown.contains("\"Findings by level\""),
        "no cell before the first result"
    );
    assert!(shown.contains("\"Running\""));
    // A click on `Running` does nothing: no run, no `Not in demo`.
    click(cx, "pc-run");
    assert_eq!(snack(&model, cx), None);
}

#[gpui::test]
fn the_findings_show_the_worst_first_with_the_words_of_the_levels(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "pc-check");
    let mut check = three_levels();
    check.findings.push(finding(
        "power_plan",
        FindingLevel::Info,
        "Power plan",
        "Balanced",
    ));
    event(
        &model,
        UiEvent::PcCheck {
            check: check.clone(),
        },
        cx,
    );
    let sorted: Vec<String> = sort_findings(&check.findings)
        .into_iter()
        .map(|f| f.name)
        .collect();
    let items = labels(cx, "List", "Findings", "ListItem");
    assert_eq!(items, sorted, "the order of fn8_view::pc_check");
    assert_eq!(items[0], "Save key taken by another program");
    // Each level cell: its mark (named by the word), its count and its word.
    let counts = count_findings(&check.findings);
    let mut cells = Vec::new();
    for (level, count) in LEVELS.iter().zip(counts) {
        if count > 0 {
            cells.push(level.word.to_owned());
        }
        cells.push(count.to_string());
        cells.push(level.word.to_owned());
    }
    let shown: Vec<String> = subtree(cx, "Group", "Findings by level")
        .into_iter()
        .skip(1)
        .map(|(_, label)| label)
        .collect();
    assert_eq!(shown, cells, "the cells of the levels");
    assert!(counts.contains(&2), "a level with 2 findings");
    let shown = tree(cx);
    assert!(shown.contains("\"Run\""));
    // A long name shows its first 21 characters and `…`.
    assert!(shown.contains("\"Save key taken by ano…\""));
    assert_eq!(count_nodes(cx, "Button", Some("Change save key")), 1);
    assert!(shown.contains("\"Open Windows settings\""));
    assert!(shown.contains("Fix Xbox Game Bar."));
    // `Last run` in the local time.
    let (now, offset) = local_now();
    let at = serde_json::to_string(&press_time(check.at_ms, now, offset)).expect("JSON");
    assert!(shown.contains(&at), "the time {at}");
}

#[gpui::test]
fn no_finding_shows_nothing_found(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "pc-check");
    let check = PcCheck {
        at_ms: 1_765_000_000_000,
        findings: Vec::new(),
    };
    event(&model, UiEvent::PcCheck { check }, cx);
    let shown = tree(cx);
    assert!(shown.contains("\"Nothing found\""));
    assert!(
        shown.contains("\"Findings by level\""),
        "the 3 cells show at all times"
    );
    assert_eq!(count_nodes(cx, "ListItem", None), 0);
}

#[gpui::test]
fn run_and_open_go_through_the_gate(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "pc-check");
    event(
        &model,
        UiEvent::PcCheck {
            check: three_levels(),
        },
        cx,
    );
    click(cx, "pc-run");
    assert_eq!(
        snack(&model, cx),
        Some(("Not in demo".into(), Some("PC check".into())))
    );
    click(cx, "pc-list-xbox_game_bar:Xbox Game Bar-action");
    assert_eq!(
        snack(&model, cx),
        Some(("Not in demo".into(), Some("Open".into())))
    );
}

#[gpui::test]
fn the_demo_shows_the_sample_check_and_run_shows_not_in_demo(cx: &mut TestAppContext) {
    let (_, model, _, cx) = common::app(cx, Route::settings(Some("pc-check")), true);
    let sample = fn8_ui::pc_check::sample_pc_check();
    assert!(!sample.findings.is_empty());
    let (now, offset) = local_now();
    let shown = tree(cx);
    let at = serde_json::to_string(&press_time(sample.at_ms, now, offset)).expect("JSON");
    assert!(shown.contains(&at), "Last run {at}");
    assert!(shown.contains("\"Run\""));
    assert!(!shown.contains("\"Checking\""));
    assert_eq!(
        labels(cx, "List", "Findings", "ListItem").len(),
        sample.findings.len()
    );
    click(cx, "pc-run");
    assert_eq!(
        snack(&model, cx),
        Some(("Not in demo".into(), Some("PC check".into())))
    );
}

/// The PC check with an older result while a run runs (the mockup
/// `settings-pc-check-running`): the time of the older run, `Running` with its findings, and a
/// click on `Running` starts nothing.
#[gpui::test]
fn a_run_with_an_older_result_shows_running_with_the_older_findings(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "pc-check");
    let older = three_levels();
    let pc = PcState {
        read: true,
        check: Some(older.clone()),
        running: true,
        ..PcState::default()
    };
    cx.update(|_, cx| model.update(cx, |m, cx| m.set_sample_pc(pc, cx)));
    cx.run_until_parked();
    let shown = tree(cx);
    assert!(shown.contains("\"Running\""));
    assert!(!shown.contains("\"Checking\""), "an older result shows");
    let (now, offset) = local_now();
    let at = serde_json::to_string(&press_time(older.at_ms, now, offset)).expect("JSON");
    assert!(shown.contains(&at), "the time of the older run {at}");
    assert_eq!(
        labels(cx, "List", "Findings", "ListItem").len(),
        older.findings.len()
    );
    click(cx, "pc-run");
    assert_eq!(snack(&model, cx), None, "a click on Running started a run");
}

/// The 2 states of the update bar of App: `Update ready` of a found update, then
/// `Downloading` while `Install` downloads it.
#[gpui::test]
fn the_update_bar_shows_update_ready_and_downloading(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "app");
    assert!(!tree(cx).contains("\"Update ready\""));
    let ready = UpdateState {
        found: Some(sample_update()),
        ..UpdateState::default()
    };
    cx.update(|_, cx| model.update(cx, |m, cx| m.set_sample_update(ready.clone(), cx)));
    cx.run_until_parked();
    assert!(tree(cx).contains("\"Update ready\""));
    let downloading = UpdateState {
        download: Some(fn8_view::update_check::DownloadState {
            done_bytes: 12_400_000,
            total_bytes: 31_800_000,
        }),
        ..ready
    };
    cx.update(|_, cx| model.update(cx, |m, cx| m.set_sample_update(downloading, cx)));
    cx.run_until_parked();
    let shown = tree(cx);
    assert!(shown.contains("\"Downloading\""));
    assert!(!shown.contains("\"Update ready\""));
}

/// A found update of the samples: a release on GitHub.
fn sample_update() -> fn8_ui::UpdateInfo {
    fn8_ui::UpdateInfo {
        version: "0.2.0".into(),
        sha: "abc1234".into(),
        built_at: "2026-12-20T10:00:00Z".into(),
        notes: vec!["Faster export".into()],
        package: None,
    }
}

#[gpui::test]
fn change_key_opens_save_on_the_change_of_the_key(cx: &mut TestAppContext) {
    let (_, model, view, cx) = open(cx, MockBackend::new(), "pc-check");
    event(
        &model,
        UiEvent::PcCheck {
            check: three_levels(),
        },
        cx,
    );
    click(
        cx,
        "pc-list-save_key_taken:Save key taken by another program-action",
    );
    let route = view.read_with(cx, |view, _| view.route().clone());
    assert_eq!(
        route,
        Route::Settings {
            section: Some("save".into()),
            test: false,
            change: true,
        }
    );
    let orders = cx.update(|_, cx| {
        let settings = view
            .read(cx)
            .screen_view(ScreenId::Settings)
            .cloned()
            .and_then(|v| v.downcast::<SettingsView>().ok())
            .expect("Settings");
        let save = settings
            .read(cx)
            .section_of("Save")
            .cloned()
            .and_then(|v| v.downcast::<SaveSection>().ok())
            .expect("Save");
        save.read(cx).orders().to_vec()
    });
    assert_eq!(orders, [SectionOrder::Change]);
}

// ---- App ----

fn status_with(result: Option<PressResult>) -> Status {
    let mut status = fn8_ui::backend::sample_status();
    status.last_press = result.map(|result| KeyPress {
        key: "F8".into(),
        at_ms: 1_765_000_000_000,
        buffer_on: true,
        result,
    });
    status
}

/// The texts of the row `Last F8` in the tree: the labels after its help glyph, up to the
/// name of the next row.
fn press_texts(cx: &mut VisualTestContext) -> Vec<String> {
    subtree(cx, "Group", "App")
        .into_iter()
        .map(|(_, label)| label)
        .skip_while(|label| label != "Help: Last F8")
        .skip(1)
        .take_while(|label| label != "Logs")
        .collect()
}

/// The texts that `press_view` gives for `status` now, in the local time, and the tip.
fn press_expected(status: Option<&Status>) -> (Vec<String>, String) {
    let (now, offset) = local_now();
    let press = press_view(status, now, offset);
    let mark = press.mark.map(|mark| {
        match mark {
            PressMark::Ok => "OK",
            PressMark::Fail => "Failed",
            PressMark::Wait => "Waiting",
            PressMark::Info => "Info",
        }
        .to_owned()
    });
    let texts = mark
        .into_iter()
        .chain(press.word.map(str::to_owned))
        .chain(press.data)
        .chain(press.time)
        .collect();
    (texts, press.tip)
}

#[gpui::test]
fn last_f8_shows_each_text_of_fn8_view(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "app");
    let results = [
        None,
        Some(PressResult::Saving),
        Some(PressResult::Saved {
            path: "clip.mp4".into(),
            bytes: 1,
        }),
        Some(PressResult::BufferOff),
        Some(PressResult::SaveFailed {
            reason: "disk".into(),
        }),
        Some(PressResult::NoFrames),
        Some(PressResult::DiskFull { free_bytes: 1 }),
        Some(PressResult::Test),
    ];
    for result in results {
        let status = status_with(result.clone());
        event(
            &model,
            UiEvent::Status {
                status: Some(status.clone()),
            },
            cx,
        );
        let (expected, tip) = press_expected(Some(&status));
        assert_eq!(press_texts(cx), expected, "{result:?}");
        assert!(tree(cx).contains(&tip), "{result:?}: the tip");
    }
    event(&model, UiEvent::Status { status: None }, cx);
    let (expected, tip) = press_expected(None);
    assert!(expected.contains(&"Not running".to_owned()));
    assert_eq!(press_texts(cx), expected);
    assert!(tree(cx).contains(&tip));
}

#[gpui::test]
fn the_logs_row_shows_the_folder_and_its_buttons_go_through_the_gate(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "app");
    let folder = fn8_ui::backend::sample_log_folder().display().to_string();
    let shown = tree(cx);
    // The tree is JSON: the path has its backslashes escaped there.
    let path = serde_json::to_string(&fn8_view::logs::short_path(&folder)).expect("JSON");
    assert!(shown.contains(&path), "the folder");
    assert!(shown.contains(fn8_view::logs::LOGS_TIP));
    click(cx, "logs-open");
    assert_eq!(
        snack(&model, cx),
        Some(("Not in demo".into(), Some("Log folder".into())))
    );
    click(cx, "logs-export");
    assert_eq!(
        snack(&model, cx),
        Some(("Not in demo".into(), Some("Export logs".into())))
    );
    let shown = tree(cx);
    assert!(shown.contains("\"Export logs\""));
    assert!(
        !shown.contains("\"Exporting\""),
        "the button is at rest again"
    );
}

#[gpui::test]
fn a_development_build_cannot_check(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "app");
    let shown = tree(cx);
    assert!(shown.contains("Only the installed fn8 updates."));
    click(cx, "version-check");
    assert_eq!(snack(&model, cx), None, "a disabled Check");
}

#[gpui::test]
fn theme_motion_preview_startup_and_online_check_write_the_config(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, MockBackend::new(), "app");
    let before = stored(&mock);
    click(cx, "theme");
    settle(cx);
    click(cx, "theme-menu-item-1");
    settle(cx);
    assert_eq!(stored(&mock).ui.theme, fn8_types::config::Theme::Light);
    for (switch, read) in [
        (
            "motion",
            (|c: &fn8_types::config::Config| c.ui.motion) as fn(&_) -> bool,
        ),
        ("preview", |c| c.ui.preview),
        ("startup", |c| c.start_with_windows),
        ("online-check", |c| c.updates.check_online),
    ] {
        click(cx, switch);
        assert_eq!(read(&stored(&mock)), !read(&before), "{switch}");
    }
}

#[gpui::test]
fn the_app_rows_are_in_the_order_of_settings_svelte(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open(cx, MockBackend::new(), "app");
    let buttons = labels(cx, "Group", "App", "Button");
    let helps: Vec<&String> = buttons.iter().filter(|b| b.starts_with("Help: ")).collect();
    let order = [
        "Help: Startup",
        "Help: Theme",
        "Help: Motion",
        "Help: Preview",
        "Help: Config",
        "Help: Last F8",
        "Help: Logs",
        "Help: Version",
        "Help: Online check",
    ];
    let shown: Vec<&str> = helps
        .iter()
        .map(|h| h.as_str())
        .filter(|h| order.contains(h))
        .collect();
    assert_eq!(shown, order);
}

// ---- Idle ----

/// The number of the last frame that the window drew.
fn frame_number(cx: &mut VisualTestContext) -> u64 {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let tree: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    tree["frame"]["frame_number"].as_u64().expect("a frame")
}

#[gpui::test]
fn each_section_is_idle_with_no_input(cx: &mut TestAppContext) {
    for slug in ["subtitles", "pc-check", "app"] {
        let mock = MockBackend::new();
        mock.set_subtitle_model(ModelState::Downloading {
            done_bytes: 1,
            total_bytes: 2,
        });
        let (_, model, _, cx) = open(cx, mock, slug);
        cx.update(|_, cx| cx.set_reduce_motion(false));
        event(
            &model,
            UiEvent::PcCheck {
                check: three_levels(),
            },
            cx,
        );
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        // The motions and the timers of the first frames end first.
        wait(cx, 10_000);
        let before = frame_number(cx);
        wait(cx, 10_000);
        assert_eq!(frame_number(cx), before, "{slug}: 0 frames in 10 s");
    }
}

// ---- The GPU: pictures in hidden windows (`--ignored`) ----

/// A state of a picture: its name, its section, and the mock and the events that make it.
struct Shot {
    name: &'static str,
    slug: &'static str,
    speech: Option<ModelState>,
    voice: Option<ModelState>,
    voices: &'static [&'static str],
    check: Option<PcCheck>,
    /// A state of the PC check that only a sample setter reaches (WP-GP19).
    pc: Option<PcState>,
    /// A state of the update bar that only a sample setter reaches (WP-GP19).
    update: Option<UpdateState>,
}

/// The states of the brief: Subtitles with each state of a model and with voices, PC check
/// with 3 levels, with no finding and while the first run runs, App with the log rows.
fn shots() -> Vec<Shot> {
    let failed = |reason| ModelState::Failed {
        reason,
        download_bytes: 487_855_297,
        disk_bytes: 671_220_638,
    };
    let shot = |name, slug| Shot {
        name,
        slug,
        speech: None,
        voice: None,
        voices: &[],
        check: None,
        pc: None,
        update: None,
    };
    vec![
        Shot {
            speech: Some(ModelState::Downloading {
                done_bytes: 212_000_000,
                total_bytes: 602_000_000,
            }),
            voice: Some(ModelState::Failed {
                reason: DownloadFailure::Network,
                download_bytes: 36_555_423,
                disk_bytes: 35_589_892,
            }),
            voices: &["Mira", "Alex", "Sam"],
            ..shot("subtitles-download", "subtitles")
        },
        Shot {
            speech: Some(failed(DownloadFailure::DiskFull)),
            voice: Some(ModelState::None {
                download_bytes: 36_555_423,
                disk_bytes: 35_589_892,
            }),
            ..shot("subtitles-failed", "subtitles")
        },
        Shot {
            speech: Some(SPEECH_NONE),
            voice: Some(ModelState::Downloading {
                done_bytes: 13_000_000,
                total_bytes: 36_555_423,
            }),
            voices: &["Mira"],
            ..shot("subtitles-none", "subtitles")
        },
        Shot {
            voices: &["Mira", "Alex"],
            ..shot("subtitles-ready", "subtitles")
        },
        Shot {
            check: Some(three_levels()),
            ..shot("pc-check", "pc-check")
        },
        Shot {
            check: Some(PcCheck {
                at_ms: 1_765_000_000_000,
                findings: Vec::new(),
            }),
            ..shot("pc-check-clear", "pc-check")
        },
        shot("pc-check-running", "pc-check"),
        Shot {
            pc: Some(PcState {
                read: true,
                check: Some(three_levels()),
                running: true,
                ..PcState::default()
            }),
            ..shot("pc-check-older-running", "pc-check")
        },
        shot("app", "app"),
        Shot {
            update: Some(UpdateState {
                found: Some(sample_update()),
                ..UpdateState::default()
            }),
            ..shot("app-update-ready", "app")
        },
        Shot {
            update: Some(UpdateState {
                found: Some(sample_update()),
                download: Some(fn8_view::update_check::DownloadState {
                    done_bytes: 12_400_000,
                    total_bytes: 31_800_000,
                }),
                ..UpdateState::default()
            }),
            ..shot("app-downloading", "app")
        },
    ]
}

/// The options of a hidden window of `width` x `height` device pixels (no show, no focus, no
/// caption).
fn hidden(width: u32, height: u32) -> gpui::WindowOptions {
    gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
            origin: gpui::Point::default(),
            size: gpui::size(gpui::px(width as f32), gpui::px(height as f32)),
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

/// 1 picture of `shot` at `width` x `height` in the theme `dark`, with the checks of the look.
async fn picture(
    shot: &Shot,
    width: u32,
    height: u32,
    dark: bool,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<Vec<String>> {
    cx.update(|cx| fn8_app::theme::Theme::set(dark, cx));
    let mock = common::themed_mock(dark);
    if let Some(state) = shot.speech {
        mock.set_subtitle_model(state);
    }
    if let Some(state) = shot.voice {
        mock.set_voice_model(state);
    }
    for name in shot.voices {
        mock.voices().voice_for_name(name, "#FFFFFF")?;
    }
    let backend = Arc::new(mock);
    let route = Route::settings(Some(shot.slug));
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
                cx.new(|cx| AppView::new(model, route, false, window, cx))
            })
        })
        .await?;
    fn8_app::shell::size_hidden_windows(width, height);
    for _ in 0..100 {
        let ready = window.update(cx, |view, _, cx| {
            let model = view.model().read(cx);
            model.config(cx).is_some() && model.models(cx).speech.is_some()
        })?;
        if ready {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(30))
            .await;
    }
    if let Some(check) = shot.check.clone() {
        window.update(cx, |view, _, cx| {
            let event = AppEvent::Ui(UiEvent::PcCheck { check });
            view.model()
                .update(cx, |model, cx| model.handle_event(event, cx));
        })?;
    }
    let (pc, update) = (shot.pc.clone(), shot.update.clone());
    window.update(cx, |view, _, cx| {
        view.model().update(cx, |model, cx| {
            if let Some(pc) = pc {
                model.set_sample_pc(pc, cx);
            }
            if let Some(update) = update {
                model.set_sample_update(update, cx);
            }
        });
    })?;
    // The motion of a bar ends before the picture.
    cx.background_executor()
        .timer(Duration::from_millis(300))
        .await;
    let any: gpui::AnyWindowHandle = window.into();
    let (image, quads, underlines) = settled(any, cx).await?;
    let theme = if dark { "dark" } else { "light" };
    let name = format!("wp-gp11-{}-{width}x{height}-{theme}", shot.name);
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui");
    std::fs::create_dir_all(&out)?;
    image.save(out.join(format!("{name}.png")))?;
    let failures: Vec<String> =
        fn8_app::shot::hue_failures(image.as_raw(), image.width(), image.height(), &[])
            .into_iter()
            .chain(fn8_app::shot::picture_failures(image.as_raw()))
            .chain(fn8_app::shot::scene_failures(&quads, &underlines))
            .map(|failure| format!("{name}: {failure}"))
            .collect();
    println!("{name}: {} quads, {} failures", quads.len(), failures.len());
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(failures)
}

/// The pictures of the states of the 3 sections in hidden windows: each state dark and light at
/// 1280 x 800, and the first state at 2560 x 1440. The files go to
/// `scratch/gpui/wp-gp11-<state>-<width>x<height>-<theme>.png`. The run stops at 50 s (the GPU
/// rule of the owner: under 60 s).
///
/// `scripts/low.cmd cargo test -p fn8-app --test screens -- --ignored gpu_wp_gp11`
#[test]
#[ignore = "draws on the GPU in hidden windows"]
fn gpu_wp_gp11_pictures() {
    let failures = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let found = Arc::clone(&failures);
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
                let shots = shots();
                let mut runs: Vec<(&Shot, u32, u32, bool)> = Vec::new();
                for shot in &shots {
                    runs.push((shot, 1280, 800, true));
                    runs.push((shot, 1280, 800, false));
                }
                runs.push((&shots[0], 2560, 1440, true));
                for (shot, width, height, dark) in runs {
                    if start.elapsed() > Duration::from_secs(50) {
                        all.push("the run took too long".to_owned());
                        break;
                    }
                    match picture(shot, width, height, dark, cx).await {
                        Ok(more) => all.extend(more),
                        Err(error) => all.push(format!("{}: {error:#}", shot.name)),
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
