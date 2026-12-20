//! The tests of the first run (WP-GP12): every state, control, key, tooltip, backend call,
//! idle check, and hidden-window GPU picture capture.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use fn8_app::model::{AppModel, Startup, quiet_app};
use fn8_app::screens::first_run::{
    Advance, FirstRunView, KeyState, LIMIT_CHOICES, STEP_NAMES, TIP_ENCODER_FAILED, TIP_NO_KEY,
    TIP_STEP_ENCODER, TIP_STEP_LIMIT, tip_step_key,
};
use fn8_app::shell::{self, AppView, Route, ScreenId};
use fn8_app::theme::{self, Theme};
use fn8_app::{icons, kit, shot};
use fn8_types::budget::{DISCORD_FREE_LIMIT_BYTES, DISCORD_NITRO_BASIC_LIMIT_BYTES};
use fn8_types::config::MOD_CTRL;
use fn8_types::events::RecorderState;
use fn8_ui::backend::MockKeyTest;
use fn8_ui::{
    AppEvent, Backend as _, FindingGroup, FindingLevel, MockBackend, PcCheck, PcFinding,
    RecordingRecycler, UiEvent,
};
use fn8_view::pc_check::{TIP_FIRST_RUN, first_run_line};
use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Entity, Point, QuitMode,
    TestAppContext, VisualTestContext, WindowBounds, WindowHandle, WindowOptions, px, size,
};

use crate::common;

/// Open the first-run screen on `step` with motion ON (as for the owner) and wait until settled.
fn setup_app(
    cx: &mut TestAppContext,
    step: u8,
) -> (
    Arc<MockBackend>,
    Entity<AppModel>,
    Entity<AppView>,
    &mut VisualTestContext,
) {
    let (mock, model, view, cx) = common::app(cx, Route::Setup { step }, false);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.run_until_parked();
    (mock, model, view, cx)
}

/// Downcast the kept `FirstRunView` from `view`.
fn first_run_view(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<FirstRunView> {
    view.read_with(cx, |app, _| app.screen_view(ScreenId::Setup).cloned())
        .expect("FirstRunView")
        .downcast::<FirstRunView>()
        .expect("FirstRunView downcast")
}

/// Send one `UiEvent` to `model` and wait until settled.
fn send_ui(cx: &mut VisualTestContext, model: &Entity<AppModel>, event: UiEvent) {
    cx.update(|_, cx| {
        model.update(cx, |m, cx| m.handle_event(AppEvent::Ui(event), cx));
    });
    cx.run_until_parked();
}

/// Parsed accessibility tree nodes matching `role` and optional `label`.
fn nodes_matching(
    cx: &mut VisualTestContext,
    role: &str,
    label: Option<&str>,
) -> Vec<serde_json::Value> {
    let tree: serde_json::Value = serde_json::from_str(&common::tree(cx)).expect("JSON");
    tree["nodes"]
        .as_object()
        .into_iter()
        .flat_map(|nodes| nodes.values())
        .filter(|node| {
            node["aria"]["role"].as_str() == Some(role)
                && label.is_none_or(|wanted| node["aria"]["label"].as_str() == Some(wanted))
        })
        .cloned()
        .collect()
}

/// All visible label values (`role == "Label"`) in the accessibility tree.
fn visible_labels(cx: &mut VisualTestContext) -> Vec<String> {
    let tree: serde_json::Value = serde_json::from_str(&common::tree(cx)).expect("JSON");
    tree["nodes"]
        .as_object()
        .into_iter()
        .flat_map(|nodes| nodes.values())
        .filter(|node| node["aria"]["role"].as_str() == Some("Label"))
        .filter_map(|node| node["aria"]["value"].as_str().map(str::to_owned))
        .collect()
}

/// Current frame count of the window without forcing a redraw (pattern of `tests/model.rs`).
fn frame_number(cx: &mut VisualTestContext) -> u64 {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let tree: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    tree["frame"]["frame_number"]
        .as_u64()
        .expect("a frame number")
}

/// Make a test `PcFinding`.
fn finding(
    id: &str,
    level: FindingLevel,
    name: &str,
    detail: &str,
    fix: Option<&str>,
) -> PcFinding {
    PcFinding {
        id: id.into(),
        group: FindingGroup::PcState,
        level,
        name: name.into(),
        detail: detail.into(),
        fix: fix.map(str::to_owned),
    }
}

/// Sample PC check matching `first-run-1-pc.html` (1 `Blocks` + 2 `May affect`).
fn sample_pc_findings() -> PcCheck {
    PcCheck {
        at_ms: 1_796_418_000_000,
        findings: vec![
            finding(
                "xbox_game_bar",
                FindingLevel::MayAffect,
                "Xbox Game Bar",
                "Background recording on",
                Some(
                    "Windows records in the background too, so turn it off in Settings > Gaming > Captures.",
                ),
            ),
            finding(
                "disk",
                FindingLevel::Blocks,
                "Disk",
                "0.4 GB free · C:",
                Some(
                    "The disk of the clip folder is almost full, so make room or change the folder in Settings > Storage.",
                ),
            ),
            finding(
                "nvidia_instant_replay",
                FindingLevel::MayAffect,
                "NVIDIA Instant Replay",
                "On · 1 encoder session",
                Some("Instant Replay records the same game, so turn it off in the NVIDIA app."),
            ),
        ],
    }
}

#[gpui::test]
fn the_screen_opens(cx: &mut TestAppContext) {
    let (_, model, view, cx) = setup_app(cx, 1);
    let shown = common::tree(cx);
    assert!(shown.contains("\"SETUP\""), "status bar mode SETUP");
    assert!(shown.contains("\"1/3\""), "status bar data 1/3");
    assert!(shown.contains("\"Setup\""), "top bar title Setup");
    assert_eq!(common::count_nodes(cx, "Link", Some("Library")), 0);
    assert_eq!(common::count_nodes(cx, "Link", Some("Settings")), 0);
    assert_eq!(common::count_nodes(cx, "Button", Some("Queue")), 0);
    assert_eq!(common::count_nodes(cx, "Button", Some("Keys")), 0);

    // Stepper: all 3 names, only step 1 has a help glyph with the exact tooltip text.
    let labels = visible_labels(cx);
    for name in STEP_NAMES {
        assert!(labels.contains(&name.to_owned()), "missing step {name}");
    }
    let helps = nodes_matching(cx, "Button", Some("Help: Encoder"));
    assert_eq!(helps.len(), 1);
    assert_eq!(
        helps[0]["aria"]["description"].as_str(),
        Some(TIP_STEP_ENCODER)
    );
    assert_eq!(common::count_nodes(cx, "Button", Some("Help: Limit")), 0);
    assert_eq!(common::count_nodes(cx, "Button", Some("Help: Key")), 0);

    // Shell keys are disabled during Setup (`?` as Windows sends Shift+/).
    common::keys(cx, "ctrl-1 ctrl-, ? q");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Setup { step: 1 }
    );
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).keys));
    assert!(!model.read_with(cx, |m, cx| m.popups(cx).queue));
    // The same keys act on another screen: the check above cannot pass with broken bindings.
    cx.update(|window, cx| {
        view.update(cx, |app, cx| app.navigate(Route::Library, window, cx));
    });
    cx.run_until_parked();
    common::keys(cx, "?");
    assert!(
        model.read_with(cx, |m, cx| m.popups(cx).keys),
        "? opens Keys"
    );
    common::keys(cx, "escape q");
    assert!(
        model.read_with(cx, |m, cx| m.popups(cx).queue),
        "Q opens the queue"
    );
}

#[gpui::test]
fn step_1_shows_passed_recorder_encoder_and_clear_pc_check(cx: &mut TestAppContext) {
    let (mock, model, view, cx) = setup_app(cx, 1);
    let expected_encoder = mock.status().expect("status").expect("running").encoder;

    // Before PC check finishes (`pc.check == None`), PC check line shows Waiting.
    assert_eq!(common::count_nodes(cx, "Image", Some("Waiting")), 1);
    assert_eq!(common::count_nodes(cx, "Image", Some("OK")), 2);

    // Send an Info-only PC check: first run hides Info findings and shows OK.
    send_ui(
        cx,
        &model,
        UiEvent::PcCheck {
            check: PcCheck {
                at_ms: 1,
                findings: vec![finding(
                    "power_plan",
                    FindingLevel::Info,
                    "Power plan",
                    "Balanced",
                    None,
                )],
            },
        },
    );

    let labels = visible_labels(cx);
    assert!(labels.contains(&"Recorder".to_owned()));
    assert!(labels.contains(&"Encoder".to_owned()));
    assert!(labels.contains(&expected_encoder));
    assert!(labels.contains(&"PC check".to_owned()));
    assert!(!labels.iter().any(|l| l.ends_with("found")));
    assert_eq!(common::count_nodes(cx, "Image", Some("OK")), 3);
    assert_eq!(common::count_nodes(cx, "Button", Some("Start")), 0);
    assert_eq!(common::count_nodes(cx, "Button", Some("Retry")), 0);
    assert_eq!(common::count_nodes(cx, "Button", Some("Run PC check")), 0);
    assert_eq!(common::count_nodes(cx, "Button", Some("Back")), 0);
    assert_eq!(common::count_nodes(cx, "Button", Some("Skip")), 1);
    assert_eq!(common::count_nodes(cx, "Button", Some("Next")), 1);
    assert_eq!(common::focused_name(cx).as_deref(), Some("Next"));
    assert!(!first_run_view(cx, &view).read_with(cx, |v, _| v.checking()));
}

#[gpui::test]
fn step_1_recorder_absent_blocks_next_and_start_is_gated(cx: &mut TestAppContext) {
    let (_, model, view, cx) = setup_app(cx, 1);
    send_ui(cx, &model, UiEvent::Status { status: None });

    let labels = visible_labels(cx);
    assert!(labels.contains(&"Not running".to_owned()));
    assert_eq!(common::count_nodes(cx, "Image", Some("Failed")), 1);
    assert_eq!(common::count_nodes(cx, "Button", Some("Start")), 1);

    // Next is disabled: Enter must not advance.
    common::keys(cx, "enter");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Setup { step: 1 }
    );

    // Start goes through the real-call gate in the quiet model -> Not in demo snackbar.
    common::click(cx, "first-run-start");
    let snack = model
        .read_with(cx, |m, cx| m.snack(cx).cloned())
        .expect("Not in demo snackbar");
    assert_eq!(snack.text.as_ref(), "Not in demo");
    assert_eq!(snack.detail.as_deref(), Some("Start"));
}

#[gpui::test]
fn step_1_encoder_failed_blocks_next_and_retry_recovers(cx: &mut TestAppContext) {
    let (_, model, view, cx) = setup_app(cx, 1);
    let mut failed = fn8_ui::backend::sample_status();
    failed.state = RecorderState::Error;
    failed.error = Some("Cannot open the NVENC encoder".into());
    send_ui(
        cx,
        &model,
        UiEvent::Status {
            status: Some(failed),
        },
    );

    let labels = visible_labels(cx);
    assert!(labels.contains(&"Cannot open the NVENC encoder".to_owned()));
    assert_eq!(common::count_nodes(cx, "Image", Some("Failed")), 1);
    assert_eq!(common::count_nodes(cx, "Button", Some("Retry")), 1);
    let encoder_helps = nodes_matching(cx, "Button", Some("Help: Encoder"));
    assert_eq!(encoder_helps.len(), 2, "stepper help + encoder error help");
    assert!(
        encoder_helps
            .iter()
            .any(|node| node["aria"]["description"].as_str() == Some(TIP_ENCODER_FAILED))
    );

    // Next is disabled: Enter must not advance.
    common::keys(cx, "enter");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Setup { step: 1 }
    );

    // Retry queries the mock backend (which is healthy) -> unblocks and focuses Next.
    common::click(cx, "first-run-retry-encoder");
    assert_eq!(common::count_nodes(cx, "Button", Some("Retry")), 0);
    assert_eq!(common::focused_name(cx).as_deref(), Some("Next"));
    common::keys(cx, "enter");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Setup { step: 2 }
    );
}

#[gpui::test]
fn step_1_pc_check_blocks_finding_shows_list_without_buttons_and_keeps_next_on(
    cx: &mut TestAppContext,
) {
    let (_, model, view, cx) = setup_app(cx, 1);
    let mut all = vec![
        finding("vanguard", FindingLevel::Info, "Vanguard", "Running", None),
        finding(
            "encoder",
            FindingLevel::Blocks,
            "Encoder",
            "Missing",
            Some("Update driver."),
        ),
        finding(
            "save_key_taken",
            FindingLevel::MayAffect,
            "F8",
            "Taken by Medal",
            Some("Change save key."),
        ),
        finding(
            "xbox_game_bar",
            FindingLevel::MayAffect,
            "Xbox Game Bar",
            "Background recording on",
            Some("Turn off Game Bar."),
        ),
    ];
    for extra in ["Medal", "OBS", "RTSS", "Overwolf"] {
        all.push(finding(
            extra,
            FindingLevel::MayAffect,
            extra,
            "Running",
            Some("Close it."),
        ));
    }
    all.push(finding(
        "disk",
        FindingLevel::Blocks,
        "Disk",
        "0.4 GB free · C:",
        Some("Free space."),
    ));
    let check = PcCheck {
        at_ms: 42,
        findings: all,
    };
    let expected = first_run_line(Some(&check));
    assert_eq!(expected.count, 7);
    assert_eq!(expected.shown.len(), 5);
    assert_eq!(expected.shown[0].name, "Disk");

    send_ui(cx, &model, UiEvent::PcCheck { check });

    let labels = visible_labels(cx);
    assert!(labels.contains(&format!("{} found", expected.count)));
    assert!(labels.contains(&"Disk".to_owned()));
    // Mark on PC check row + mark on Disk row both have label "Blocks".
    assert_eq!(common::count_nodes(cx, "Image", Some("Blocks")), 2);
    // Help tooltip matches fn8_view::pc_check::TIP_FIRST_RUN.
    let pc_help = nodes_matching(cx, "Button", Some("Help: PC check"));
    assert_eq!(pc_help.len(), 1);
    assert_eq!(
        pc_help[0]["aria"]["description"].as_str(),
        Some(TIP_FIRST_RUN)
    );
    // Findings have NO action buttons in First Run (spec 21.5).
    assert_eq!(
        common::count_nodes(cx, "Button", Some("Change save key")),
        0
    );
    assert_eq!(
        common::count_nodes(cx, "Button", Some("Open Windows settings")),
        0
    );
    // `Run` button is present and goes through the real-call gate in the quiet model.
    assert_eq!(common::count_nodes(cx, "Button", Some("Run PC check")), 1);
    common::click(cx, "first-run-pc-run");
    let snack = model
        .read_with(cx, |m, cx| m.snack(cx).cloned())
        .expect("Not in demo snackbar");
    assert_eq!(snack.text.as_ref(), "Not in demo");
    assert_eq!(snack.detail.as_deref(), Some("PC check"));

    // `May affect`-only PC check shows the `May affect` mark on the PC check row.
    send_ui(
        cx,
        &model,
        UiEvent::PcCheck {
            check: PcCheck {
                at_ms: 43,
                findings: vec![finding(
                    "xbox_game_bar",
                    FindingLevel::MayAffect,
                    "Xbox Game Bar",
                    "Background recording on",
                    Some("Turn off Game Bar."),
                )],
            },
        },
    );
    assert_eq!(common::count_nodes(cx, "Image", Some("Blocks")), 0);
    assert_eq!(common::count_nodes(cx, "Image", Some("May affect")), 2);

    // A `Blocks` finding NEVER disables Next (spec 21.5 rule 4).
    send_ui(
        cx,
        &model,
        UiEvent::PcCheck {
            check: sample_pc_findings(),
        },
    );
    common::click(cx, "first-run-next");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Setup { step: 2 }
    );
}

#[gpui::test]
fn step_2_limit_choices_work_with_click_arrows_back_and_enter(cx: &mut TestAppContext) {
    let (_, _, view, cx) = setup_app(cx, 2);
    let screen = first_run_view(cx, &view);

    let shown = common::tree(cx);
    assert!(shown.contains("\"2/3\""), "status bar data 2/3");
    let limit_help = nodes_matching(cx, "Button", Some("Help: Limit"));
    assert_eq!(limit_help.len(), 1);
    assert_eq!(
        limit_help[0]["aria"]["description"].as_str(),
        Some(TIP_STEP_LIMIT)
    );
    assert_eq!(common::focused_name(cx).as_deref(), Some("Next"));
    assert_eq!(common::count_nodes(cx, "Button", Some("Back")), 1);
    assert_eq!(
        common::count_nodes(cx, "RadioGroup", Some("Discord upload limit")),
        1
    );

    let labels = visible_labels(cx);
    for choice in LIMIT_CHOICES {
        assert!(labels.contains(&choice.size.to_owned()));
        assert!(labels.contains(&choice.name.to_owned()));
        assert!(labels.contains(&choice.detail.to_owned()));
    }
    assert_eq!(
        screen.read_with(cx, |v, _| v.limit()),
        DISCORD_FREE_LIMIT_BYTES
    );

    // Click 50 MB choice.
    common::click(cx, "first-run-choice-1");
    assert_eq!(
        screen.read_with(cx, |v, _| v.limit()),
        DISCORD_NITRO_BASIC_LIMIT_BYTES
    );
    assert_eq!(
        common::focused_name(cx).as_deref(),
        Some("50 MB, Nitro Basic")
    );
    // Enter on a focused radio does not advance the step.
    common::keys(cx, "enter");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Setup { step: 2 }
    );

    // Arrow keys switch between 20 MB and 50 MB and follow focus.
    common::keys(cx, "left");
    assert_eq!(
        screen.read_with(cx, |v, _| v.limit()),
        DISCORD_FREE_LIMIT_BYTES
    );
    assert_eq!(
        common::focused_name(cx).as_deref(),
        Some("20 MB, Discord free")
    );
    common::keys(cx, "right");
    assert_eq!(
        screen.read_with(cx, |v, _| v.limit()),
        DISCORD_NITRO_BASIC_LIMIT_BYTES
    );
    assert_eq!(
        common::focused_name(cx).as_deref(),
        Some("50 MB, Nitro Basic")
    );

    // Back goes to step 1 and focuses Next.
    common::click(cx, "first-run-back");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Setup { step: 1 }
    );
    assert_eq!(common::focused_name(cx).as_deref(), Some("Next"));
    assert!(common::tree(cx).contains("\"1/3\""));
}

#[gpui::test]
fn step_3_key_waiting_blocks_finish_then_received_enables_volume_play_and_finish(
    cx: &mut TestAppContext,
) {
    let (mock, model, view, cx) = setup_app(cx, 1);
    let screen = first_run_view(cx, &view);

    // The model holds the key test, so step 3 shows Waiting.
    cx.update(|_, cx| model.update(cx, |m, _| m.hold_key_tests(true)));
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.navigate(Route::Setup { step: 3 }, window, cx)
        });
    });
    cx.run_until_parked();

    let shown = common::tree(cx);
    assert!(shown.contains("\"3/3\""), "status bar data 3/3");
    let key_help = nodes_matching(cx, "Button", Some("Help: Key"));
    assert_eq!(key_help.len(), 1);
    assert_eq!(
        key_help[0]["aria"]["description"].as_str(),
        Some(tip_step_key("F8", 30).as_str())
    );
    let keycap = nodes_matching(cx, "Label", Some("F8"));
    assert_eq!(keycap.len(), 1);
    assert_eq!(keycap[0]["aria"]["description"].as_str(), Some("Listening"));
    assert!(visible_labels(cx).contains(&"Press F8".to_owned()));
    assert_eq!(common::count_nodes(cx, "Button", Some("Finish")), 1);

    // Finish is disabled while waiting: Enter must not finish.
    common::keys(cx, "enter");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Setup { step: 3 }
    );

    // The hold ends: the test that waited runs, and the mock hears the key.
    cx.update(|_, cx| model.update(cx, |m, _| m.hold_key_tests(false)));
    cx.run_until_parked();

    assert_eq!(
        screen.read_with(cx, |v, _| v.key_state()),
        KeyState::Received
    );
    let keycap = nodes_matching(cx, "Label", Some("F8"));
    assert_eq!(keycap[0]["aria"]["description"].as_str(), Some("Pressed"));
    assert!(visible_labels(cx).contains(&"Received".to_owned()));
    assert_eq!(common::count_nodes(cx, "Slider", Some("Sound volume")), 1);
    assert_eq!(common::count_nodes(cx, "Button", Some("Play sound")), 1);
    assert_eq!(common::count_nodes(cx, "Button", Some("Change key")), 1);
    assert_eq!(common::focused_name(cx).as_deref(), Some("Finish"));

    // Adjust volume slider via keyboard -> writes confirm.volume to config.
    common::click(cx, "first-run-volume");
    let after_click_vol = mock.read_config().expect("config").confirm.volume;
    common::keys(cx, "right");
    let expected = (after_click_vol + 1).min(100);
    assert_eq!(mock.read_config().expect("config").confirm.volume, expected);
    assert!(visible_labels(cx).contains(&expected.to_string()));

    // Play sound goes through RealCall::PlaySaveSound gate -> Not in demo, plays no sound.
    common::click(cx, "first-run-play-sound");
    let snack = model
        .read_with(cx, |m, cx| m.snack(cx).cloned())
        .expect("Not in demo snackbar");
    assert_eq!(snack.text.as_ref(), "Not in demo");
    assert_eq!(snack.detail.as_deref(), Some("Play"));
}

#[gpui::test]
fn step_3_missed_when_recorder_absent_custom_key_and_retry_recovers(cx: &mut TestAppContext) {
    let (_, model, view, cx) = setup_app(cx, 1);
    // Custom key chord and clip length in config.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(
                |c| {
                    c.hotkey.save_vk = 0x78; // F9
                    c.hotkey.save_mods = MOD_CTRL;
                    c.clip.seconds = 120;
                },
                cx,
            );
        });
    });
    cx.run_until_parked();

    // Recorder absent before entering step 3 -> immediately Missed.
    send_ui(cx, &model, UiEvent::Status { status: None });
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.navigate(Route::Setup { step: 3 }, window, cx)
        });
    });
    cx.run_until_parked();

    let screen = first_run_view(cx, &view);
    assert_eq!(screen.read_with(cx, |v, _| v.key_state()), KeyState::Missed);
    let key_help = nodes_matching(cx, "Button", Some("Help: Key"));
    assert_eq!(
        key_help[0]["aria"]["description"].as_str(),
        Some(tip_step_key("Ctrl+F9", 120).as_str())
    );
    let keycap = nodes_matching(cx, "Label", Some("Ctrl+F9"));
    assert_eq!(keycap.len(), 1);
    assert_eq!(keycap[0]["aria"]["description"].as_str(), Some("Listening"));
    assert_eq!(common::count_nodes(cx, "Alert", Some("No key")), 1);
    let no_key_help = nodes_matching(cx, "Button", Some("Help: No key"));
    assert_eq!(no_key_help.len(), 1);
    assert_eq!(
        no_key_help[0]["aria"]["description"].as_str(),
        Some(TIP_NO_KEY)
    );
    assert_eq!(common::count_nodes(cx, "Button", Some("Retry")), 1);
    // Missed does NOT block Finish, and Finish gets focus.
    assert_eq!(common::focused_name(cx).as_deref(), Some("Finish"));

    // Clicking Retry invokes test_hotkey on MockBackend -> Received.
    common::click(cx, "first-run-retry-key");
    assert_eq!(
        screen.read_with(cx, |v, _| v.key_state()),
        KeyState::Received
    );
    assert_eq!(common::count_nodes(cx, "Alert", Some("No key")), 0);
}

#[gpui::test]
fn finish_writes_chosen_limit_opens_library_and_second_start_skips_first_run(
    cx: &mut TestAppContext,
) {
    let dir = std::env::temp_dir().join(format!("fn8-first-run-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let config_path = dir.join("config.toml");

    let mock = Arc::new(MockBackend::with_config_path(
        config_path.clone(),
        Arc::new(RecordingRecycler::new()),
    ));
    assert!(mock.is_first_run().expect("is_first_run"));

    // First start: the start route reads the first run and opens Setup step 1.
    let route = shell::start_route(
        &shell::Launch::default(),
        mock.is_first_run().expect("first"),
    );
    let (_, model, view, window) = common::app_on(cx, Arc::clone(&mock), route, false);
    window.update(|_, cx| cx.set_reduce_motion(false));
    window.run_until_parked();
    assert_eq!(
        view.read_with(window, |app, _| app.route().clone()),
        Route::Setup { step: 1 }
    );
    assert_eq!(common::focused_name(window).as_deref(), Some("Next"));

    // Enter advances step 1 -> step 2.
    common::keys(window, "enter");
    assert_eq!(
        view.read_with(window, |app, _| app.route().clone()),
        Route::Setup { step: 2 }
    );
    assert_eq!(common::focused_name(window).as_deref(), Some("Next"));

    // Choose 50 MB and advance to step 3.
    common::click(window, "first-run-choice-1");
    common::click(window, "first-run-next");
    assert_eq!(
        view.read_with(window, |app, _| app.route().clone()),
        Route::Setup { step: 3 }
    );
    assert_eq!(common::focused_name(window).as_deref(), Some("Finish"));

    // Enter finishes -> complete_first_run(50_000_000), reloads config, opens Library.
    common::keys(window, "enter");
    assert_eq!(
        view.read_with(window, |app, _| app.route().clone()),
        Route::Library
    );
    assert_eq!(
        mock.read_config().expect("config").clip.limit_bytes,
        DISCORD_NITRO_BASIC_LIMIT_BYTES
    );
    assert_eq!(
        model.read_with(window, |m, cx| m
            .config(cx)
            .expect("config")
            .clip
            .limit_bytes),
        DISCORD_NITRO_BASIC_LIMIT_BYTES
    );
    assert!(!mock.is_first_run().expect("is_first_run"));

    // Second start on the same config file: no first run, stays on Library.
    let second_mock = Arc::new(MockBackend::with_config_path(
        config_path.clone(),
        Arc::new(RecordingRecycler::new()),
    ));
    assert!(!second_mock.is_first_run().expect("second is_first_run"));
    let (_, _, second_view, second_window) = common::app_on(cx, second_mock, Route::Library, false);
    assert_eq!(
        second_view.read_with(second_window, |app, _| app.route().clone()),
        Route::Library
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[gpui::test]
fn skip_and_change_key_persist_limit_and_navigate(cx: &mut TestAppContext) {
    // Skip from step 2 persists chosen 50 MB limit and opens Library.
    let (mock, _, view, window) = setup_app(cx, 2);
    common::click(window, "first-run-choice-1");
    common::click(window, "first-run-skip");
    assert_eq!(
        view.read_with(window, |app, _| app.route().clone()),
        Route::Library
    );
    assert_eq!(
        mock.read_config().expect("config").clip.limit_bytes,
        DISCORD_NITRO_BASIC_LIMIT_BYTES
    );

    // Change key from step 3 persists chosen 50 MB limit and opens Settings > Save.
    let (mock2, _, view2, window2) = setup_app(cx, 2);
    common::click(window2, "first-run-choice-1");
    common::click(window2, "first-run-next");
    assert_eq!(
        view2.read_with(window2, |app, _| app.route().clone()),
        Route::Setup { step: 3 }
    );
    common::click(window2, "first-run-change-key");
    assert_eq!(
        view2.read_with(window2, |app, _| app.route().clone()),
        Route::settings(Some("save"))
    );
    assert_eq!(
        mock2.read_config().expect("config").clip.limit_bytes,
        DISCORD_NITRO_BASIC_LIMIT_BYTES
    );
}

#[gpui::test]
fn a_status_change_after_skip_on_step_3_starts_no_key_test(cx: &mut TestAppContext) {
    let (_, model, view, cx) = setup_app(cx, 1);
    let screen = first_run_view(cx, &view);
    // Step 3 waits for the key: the model holds the test.
    cx.update(|_, cx| model.update(cx, |m, _| m.hold_key_tests(true)));
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.navigate(Route::Setup { step: 3 }, window, cx)
        });
    });
    cx.run_until_parked();
    common::click(cx, "first-run-skip");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Library
    );

    // The recorder reports a new status while the Library shows. A key test now would take
    // the next press of the save key from the user.
    let mut changed = fn8_ui::backend::sample_status();
    changed.state = RecorderState::Error;
    send_ui(
        cx,
        &model,
        UiEvent::Status {
            status: Some(changed),
        },
    );
    // The hold ends: a key test that the status change started would now hear the key.
    cx.update(|_, cx| model.update(cx, |m, _| m.hold_key_tests(false)));
    cx.run_until_parked();
    assert_eq!(
        screen.read_with(cx, |v, _| v.key_state()),
        KeyState::Waiting
    );
}

/// The key test of the mock hears no key, then fails (another program holds the key): both
/// show `No key` through the view, and `Retry` that hears the key shows `Received`.
#[gpui::test]
fn a_key_test_with_no_key_or_an_error_shows_no_key_and_retry_hears_the_key(
    cx: &mut TestAppContext,
) {
    let (mock, _, view, cx) = setup_app(cx, 1);
    mock.set_key_test(MockKeyTest::NotPressed);
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.navigate(Route::Setup { step: 3 }, window, cx)
        });
    });
    cx.run_until_parked();
    let screen = first_run_view(cx, &view);
    assert_eq!(screen.read_with(cx, |v, _| v.key_state()), KeyState::Missed);
    assert_eq!(common::count_nodes(cx, "Alert", Some("No key")), 1);
    assert_eq!(common::focused_name(cx).as_deref(), Some("Finish"));

    mock.set_key_test(MockKeyTest::Held);
    common::click(cx, "first-run-retry-key");
    assert_eq!(screen.read_with(cx, |v, _| v.key_state()), KeyState::Missed);
    assert_eq!(common::count_nodes(cx, "Alert", Some("No key")), 1);

    mock.set_key_test(MockKeyTest::Pressed);
    common::click(cx, "first-run-retry-key");
    assert_eq!(
        screen.read_with(cx, |v, _| v.key_state()),
        KeyState::Received
    );
}

/// `Finish` right after 2 changes of `Sound volume` (1 write runs, 1 waits): the backend
/// writes the limit after the newest volume is on the disk, so neither value is lost.
#[gpui::test]
fn finish_after_a_slow_volume_write_keeps_the_chosen_limit(cx: &mut TestAppContext) {
    let (mock, model, view, cx) = setup_app(cx, 2);
    common::click(cx, "first-run-choice-1");
    common::click(cx, "first-run-next");
    assert_eq!(
        first_run_view(cx, &view).read_with(cx, |v, _| v.key_state()),
        KeyState::Received
    );
    // In 1 update: the write of volume 10 starts, the write of 11 waits, and Enter finishes.
    cx.update(|window, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.confirm.volume = 10, cx);
            m.update_config(|c| c.confirm.volume = 11, cx);
        });
        window.dispatch_action(Box::new(Advance), cx);
    });
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Library
    );
    let stored = mock.read_config().expect("config");
    assert_eq!(
        stored.clip.limit_bytes, DISCORD_NITRO_BASIC_LIMIT_BYTES,
        "the limit of Finish stays"
    );
    assert_eq!(stored.confirm.volume, 11, "the newest volume stays");
    assert_eq!(
        model.read_with(cx, |m, cx| m.config(cx).expect("config").clip.limit_bytes),
        DISCORD_NITRO_BASIC_LIMIT_BYTES
    );
}

/// A first start opens Setup at once: the start route reads the first run, so the Library
/// is never built. `--screen` and a second start keep their routes.
#[gpui::test]
fn a_first_start_opens_setup_and_builds_no_other_screen(cx: &mut TestAppContext) {
    let launch = shell::Launch::default();
    assert_eq!(shell::start_route(&launch, true), Route::Setup { step: 1 });
    assert_eq!(shell::start_route(&launch, false), Route::Library);
    let settings = shell::Launch {
        flags: fn8_ui::Flags {
            screen: Some(fn8_types::ipc::Screen::Settings),
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        shell::start_route(&settings, true),
        Route::Setup { step: 1 }
    );
    assert_eq!(shell::start_route(&settings, false), Route::settings(None));

    let fresh = std::env::temp_dir().join(format!("fn8-first-start-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&fresh);
    std::fs::create_dir_all(&fresh).expect("temp dir");
    let first = Arc::new(MockBackend::with_config_path(
        fresh.join("config.toml"),
        Arc::new(RecordingRecycler::new()),
    ));
    let route = shell::start_route(&launch, first.is_first_run().expect("is_first_run"));
    let (_, _, view, window) = common::app_on(cx, first, route, false);
    assert_eq!(
        view.read_with(window, |app, _| app.route().clone()),
        Route::Setup { step: 1 }
    );
    assert!(
        view.read_with(window, |app, _| app
            .screen_view(ScreenId::Library)
            .is_none()),
        "the Library never showed before Setup"
    );
    let _ = std::fs::remove_dir_all(&fresh);
}

#[gpui::test]
fn esc_hides_help_tip_without_leaving_setup_and_enter_on_root_advances(cx: &mut TestAppContext) {
    let (_, _, view, cx) = setup_app(cx, 1);

    // Esc on step 1 does not leave Setup.
    common::keys(cx, "escape");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Setup { step: 1 }
    );

    // Focus the stepper help glyph via Tab -> tooltip opens; Esc hides it and keeps focus.
    common::keys(cx, "tab");
    assert_eq!(common::focused_name(cx).as_deref(), Some("Help: Encoder"));
    assert_eq!(common::count_nodes(cx, "Tooltip", None), 1);
    common::keys(cx, "escape");
    assert_eq!(common::count_nodes(cx, "Tooltip", None), 0);
    assert_eq!(common::focused_name(cx).as_deref(), Some("Help: Encoder"));

    // Focus the screen root itself and press Enter -> Advance action navigates to step 2.
    let root_focus = view
        .read_with(cx, |app, _| app.screen_focus(ScreenId::Setup).cloned())
        .expect("screen focus");
    cx.update(|window, cx| window.focus(&root_focus, cx));
    cx.run_until_parked();
    common::keys(cx, "enter");
    assert_eq!(
        view.read_with(cx, |app, _| app.route().clone()),
        Route::Setup { step: 2 }
    );
}

#[gpui::test]
fn idle_first_run_draws_zero_frames_in_10_s(cx: &mut TestAppContext) {
    let (_, model, view, cx) = setup_app(cx, 1);
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    send_ui(
        cx,
        &model,
        UiEvent::PcCheck {
            check: sample_pc_findings(),
        },
    );

    for step in [1u8, 2, 3] {
        cx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.navigate(Route::Setup { step }, window, cx)
            });
        });
        cx.run_until_parked();
        // Let any initial focus/motion settle.
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        let before = frame_number(cx);
        cx.executor().advance_clock(Duration::from_secs(10));
        cx.run_until_parked();
        assert_eq!(
            frame_number(cx),
            before,
            "step {step} drew frames while idle in 10 s"
        );
    }
}

// ---------- GPU hidden-window pictures ----------

/// Output directory for GPU pictures (`scratch/gpui`).
fn gpu_out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui")
}

/// Options of a hidden window of `width` x `height` device pixels.
fn hidden_window(width: u32, height: u32) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: Point::default(),
            size: size(px(width as f32), px(height as f32)),
        })),
        show: false,
        titlebar: None,
        focus: false,
        ..Default::default()
    }
}

/// Draw `window` until 2 frames paint the same quads, then render to an RGBA image.
async fn settled_picture(
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> gpui::Result<(image::RgbaImage, Vec<gpui::Quad>, Vec<gpui::Underline>)> {
    let mut last: Option<Vec<Bounds<gpui::ScaledPixels>>> = None;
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
    let (image, quads, underlines) = window.update(cx, |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        (
            window.render_to_image(),
            window.painted_quads(),
            window.painted_underlines(),
        )
    })?;
    Ok((image?, quads, underlines))
}

/// Save one shot and validate pixels, scene, and dimensions.
async fn take_shot(
    name: &str,
    width: u32,
    height: u32,
    dark: bool,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> gpui::Result<Vec<String>> {
    let theme_name = if dark { "dark" } else { "light" };
    let (image, quads, underlines) = settled_picture(window, cx).await?;
    let file = format!("{name}-{width}x{height}-{theme_name}");
    image.save(gpu_out_dir().join(format!("{file}.png")))?;
    let failures: Vec<String> =
        shot::hue_failures(image.as_raw(), image.width(), image.height(), &[])
            .into_iter()
            .chain(shot::picture_failures(image.as_raw()))
            .chain(shot::scene_failures(&quads, &underlines))
            .chain(
                ((image.width(), image.height()) != (width, height))
                    .then(|| format!("the picture is {} x {}", image.width(), image.height())),
            )
            .map(|failure| format!("{file}: {failure}"))
            .collect();
    println!("{file}: {} quads, {} failures", quads.len(), failures.len());
    Ok(failures)
}

/// Wait (up to 2 s) until the key test of `view` shows `state`: the mock answers on the
/// background executor.
async fn key_state_is(
    view: &Entity<FirstRunView>,
    state: KeyState,
    cx: &mut AsyncApp,
) -> gpui::Result<()> {
    for _ in 0..100 {
        if cx.update(|cx| view.read(cx).key_state()) == state {
            return Ok(());
        }
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }
    Err(std::io::Error::other(format!("the key test did not show {state:?}")).into())
}

/// Capture all required First Run states at `width` x `height` in `dark` or light theme.
async fn shoot_first_run(
    width: u32,
    height: u32,
    dark: bool,
    all_states: bool,
    cx: &mut AsyncApp,
) -> gpui::Result<Vec<String>> {
    cx.update(|cx| {
        Theme::set(dark, cx);
    });
    let backend = Arc::new(common::themed_mock(dark));
    let mock = Arc::clone(&backend);
    let window: WindowHandle<AppView> = cx
        .update(|cx| {
            let model = cx.new(|cx| AppModel::new(quiet_app(backend), Startup::Quiet, cx));
            cx.open_window(hidden_window(width, height), move |window, cx| {
                cx.new(|cx| AppView::new(model, Route::Setup { step: 1 }, false, window, cx))
            })
        })
        .await?;
    let any: AnyWindowHandle = window.into();
    let mut failures = Vec::new();
    let sized = shell::size_hidden_windows(width, height);
    if sized != 1 {
        failures.push(format!("{sized} hidden windows took the size, not 1"));
    }
    for _ in 0..100 {
        let ready = window.update(cx, |view, _, cx| {
            let m = view.model().read(cx);
            m.config(cx).is_some() && m.status(cx).is_some()
        })?;
        if ready {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }

    let first_run = window
        .update(cx, |view, _, _| {
            view.screen_view(ScreenId::Setup)
                .cloned()
                .and_then(|v| v.downcast::<FirstRunView>().ok())
        })?
        .expect("FirstRunView");

    // Step 1 with PC check findings (always captured, including at 2560 x 1440).
    window.update(cx, |view, _, cx| {
        view.model().update(cx, |m, cx| {
            m.handle_event(
                AppEvent::Ui(UiEvent::PcCheck {
                    check: sample_pc_findings(),
                }),
                cx,
            );
        });
    })?;
    failures.extend(take_shot("first-run-step1-findings", width, height, dark, any, cx).await?);

    if all_states {
        // Step 1 clear (no findings).
        window.update(cx, |view, _, cx| {
            view.model().update(cx, |m, cx| {
                m.handle_event(
                    AppEvent::Ui(UiEvent::PcCheck {
                        check: PcCheck {
                            at_ms: 1,
                            findings: Vec::new(),
                        },
                    }),
                    cx,
                );
            });
        })?;
        failures.extend(take_shot("first-run-step1", width, height, dark, any, cx).await?);

        // Step 1 encoder failed.
        let mut failed = fn8_ui::backend::sample_status();
        failed.state = RecorderState::Error;
        failed.error = Some("Cannot open the NVENC encoder".into());
        window.update(cx, |view, _, cx| {
            view.model().update(cx, |m, cx| {
                m.handle_event(
                    AppEvent::Ui(UiEvent::Status {
                        status: Some(failed),
                    }),
                    cx,
                );
            });
        })?;
        failures.extend(take_shot("first-run-step1-failed", width, height, dark, any, cx).await?);

        // Restore healthy recorder status for steps 2 and 3.
        window.update(cx, |view, _, cx| {
            view.model().update(cx, |m, cx| {
                m.handle_event(
                    AppEvent::Ui(UiEvent::Status {
                        status: Some(fn8_ui::backend::sample_status()),
                    }),
                    cx,
                );
            });
        })?;

        // Step 2: Limit.
        window.update(cx, |view, window, cx| {
            view.navigate(Route::Setup { step: 2 }, window, cx);
        })?;
        failures.extend(take_shot("first-run-step2", width, height, dark, any, cx).await?);

        // Step 3: Waiting (the model holds the key test).
        window.update(cx, |view, window, cx| {
            view.model().update(cx, |m, _| m.hold_key_tests(true));
            view.navigate(Route::Setup { step: 3 }, window, cx);
        })?;
        failures.extend(take_shot("first-run-step3-waiting", width, height, dark, any, cx).await?);

        // Step 3: Missed (the test that waited hears no key).
        mock.set_key_test(MockKeyTest::NotPressed);
        window.update(cx, |view, _, cx| {
            view.model().update(cx, |m, _| m.hold_key_tests(false));
        })?;
        key_state_is(&first_run, KeyState::Missed, cx).await?;
        failures.extend(take_shot("first-run-step3-missed", width, height, dark, any, cx).await?);

        // Step 3: Received (`Retry` hears the key).
        mock.set_key_test(MockKeyTest::Pressed);
        window.update(cx, |_, _, cx| first_run.update(cx, |v, cx| v.test_key(cx)))?;
        key_state_is(&first_run, KeyState::Received, cx).await?;
        failures.extend(take_shot("first-run-step3-received", width, height, dark, any, cx).await?);
    }

    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(failures)
}

/// Hidden-window GPU pictures for all First Run states (dark and light at 1280 x 800,
/// plus step 1 with findings at 2560 x 1440 dark).
///
/// Run: `scripts/low.cmd cargo test -p fn8-app --test screens first_run::gpu_ -- --ignored --nocapture`
#[test]
#[ignore]
fn gpu_first_run_pictures() {
    std::fs::create_dir_all(gpu_out_dir()).expect("scratch/gpui");
    let failures = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let found = Arc::clone(&failures);
    let start = Instant::now();
    gpui_platform::application()
        .with_assets(icons::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            kit::init(cx);
            shell::init(cx);
            let names = cx.text_system().all_font_names();
            Theme::set_font(theme::pick_font(&names), cx);
            cx.spawn(async move |cx| {
                let mut all = Vec::new();
                for dark in [true, false] {
                    match shoot_first_run(1280, 800, dark, true, cx).await {
                        Ok(more) => all.extend(more),
                        Err(error) => all.push(format!("1280x800 dark={dark}: {error:#}")),
                    }
                }
                match shoot_first_run(2560, 1440, true, false, cx).await {
                    Ok(more) => all.extend(more),
                    Err(error) => all.push(format!("2560x1440 dark: {error:#}")),
                }
                println!(
                    "gpu_first_run_pictures: {:.1} s",
                    start.elapsed().as_secs_f32()
                );
                found.lock().expect("failures").extend(all);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    let failures = failures.lock().expect("failures");
    assert!(failures.is_empty(), "{failures:#?}");
}
