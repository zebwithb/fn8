//! The tests of Settings > Clip, Audio, Save (WP-GP9): each row writes its value, the rows that
//! depend on other values, the key recorder, the tests of the keys, and the lease of the mic
//! meter. Each app comes from the mock backend: no microphone, no recorder, no sound.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fn8_app::kit::key_recorder::{key_vk, mods_of, mouse_button_vk, reserved_key_name};
use fn8_app::model::{AppModel, Startup};
use fn8_app::screens::settings::{
    AppSection, ClipSection, GamesSection, HighlightsSection, KeyRowsState, SaveSection,
    SectionOrder, SettingsView,
};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_types::budget::Resolution;
use fn8_types::config::{
    AudioSource, Config, EncodeProfile, EncoderSpeed, KeyChord, MOD_ALT, MOD_CTRL, MOD_SHIFT,
    MOD_WIN, SizeMode, VK_F8, VK_XBUTTON1, VK_XBUTTON2,
};
use fn8_types::ipc::Status;
use fn8_ui::mic_level::{MeterRun, MicWatch};
use fn8_ui::types::{MicHealth, RunningProgram};
use fn8_ui::{AppEvent, AppState, Backend, MockBackend, UiEvent};
use fn8_view::format::{KeyRole, held_mods_label};
use gpui::{
    AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    NavigationDirection, PlatformInput, TestAppContext, VisualTestContext, WindowVisibility, point,
    px, size,
};

use crate::common::{self, center, click, count_nodes, keys, tree};

#[gpui::test]
fn the_sections_open(cx: &mut TestAppContext) {
    for slug in ["clip", "audio", "save"] {
        let (_, _, _, cx) = common::app(cx, Route::settings(Some(slug)), false);
        let title = slug.replace('-', " ").to_uppercase();
        assert!(common::tree(cx).contains(&format!("\"{title}\"")), "{slug}");
    }
}

// ---------- Helpers ----------

/// The window of the app on Settings > `slug`, high enough for each row.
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
    let (mock, model, view, cx) =
        common::app_on(cx, Arc::new(mock), Route::settings(Some(slug)), false);
    cx.simulate_resize(size(px(1280.0), px(2400.0)));
    cx.run_until_parked();
    (mock, model, view, cx)
}

/// A mock whose config `change` changed.
fn mock_with(change: impl FnOnce(&mut Config)) -> MockBackend {
    let mock = MockBackend::new();
    let mut config = mock.read_config().expect("the mock config");
    change(&mut config);
    mock.write_config(&config).expect("the mock writes");
    mock
}

/// The config of the mock after each write ended.
fn config(cx: &mut VisualTestContext, mock: &MockBackend) -> Config {
    cx.run_until_parked();
    mock.read_config().expect("the mock config")
}

/// The nodes of the accessibility tree.
fn nodes(cx: &mut VisualTestContext) -> Vec<serde_json::Value> {
    let tree: serde_json::Value = serde_json::from_str(&tree(cx)).expect("JSON");
    tree["nodes"]
        .as_object()
        .map(|nodes| nodes.values().cloned().collect())
        .unwrap_or_default()
}

/// The tip of the help glyph of `subject`.
fn tip(cx: &mut VisualTestContext, subject: &str) -> String {
    let label = format!("Help: {subject}");
    let nodes = nodes(cx);
    nodes
        .iter()
        .find(|node| node["aria"]["label"].as_str() == Some(&label))
        .and_then(|node| node["aria"]["description"].as_str().map(str::to_owned))
        .unwrap_or_else(|| {
            let labels: Vec<&str> = nodes
                .iter()
                .filter_map(|node| node["aria"]["label"].as_str())
                .collect();
            panic!("no help glyph {subject} in {labels:?}")
        })
}

/// Let a menu open or close: its motion and the next frame.
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// Open the select or menu `button` and click its item `item`.
fn pick(cx: &mut VisualTestContext, button: &'static str, item: &'static str) {
    click(cx, button);
    settle(cx);
    click(cx, item);
    settle(cx);
}

/// A node with this label or this value shows.
fn shows(cx: &mut VisualTestContext, text: &str) -> bool {
    nodes(cx).iter().any(|node| {
        node["aria"]["label"].as_str() == Some(text) || node["aria"]["value"].as_str() == Some(text)
    })
}

/// The number of the last frame of the window (the tree counts each frame while it is
/// active). It draws nothing itself.
fn frame_number(cx: &mut VisualTestContext) -> u64 {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let tree: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    tree["frame"]["frame_number"].as_u64().expect("a frame")
}

/// The frames that the window draws in 10 s of the test clock with no input.
fn idle_frames(cx: &mut VisualTestContext) -> u64 {
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    let before = frame_number(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    frame_number(cx) - before
}

/// Navigate the window of `view` to `route`.
fn go(cx: &mut VisualTestContext, view: &Entity<AppView>, route: Route) {
    cx.update(|window, cx| view.update(cx, |app, cx| app.navigate(route, window, cx)));
    cx.run_until_parked();
}

/// The model takes the recorder status `status` (the event of the backend).
fn send_status(cx: &mut VisualTestContext, model: &Entity<AppModel>, status: Status) {
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.handle_event(
                AppEvent::Ui(UiEvent::Status {
                    status: Some(status),
                }),
                cx,
            )
        })
    });
    cx.run_until_parked();
}

/// The section `name` of the Settings of `view` as `S`, once Settings built it.
fn section_of<S: 'static>(
    cx: &mut VisualTestContext,
    view: &Entity<AppView>,
    name: &str,
) -> Option<Entity<S>> {
    view.read_with(cx, |view, cx| {
        view.screen_view(ScreenId::Settings)
            .cloned()
            .and_then(|settings| settings.downcast::<SettingsView>().ok())
            .and_then(|settings| settings.read(cx).section_of(name).cloned())
    })
    .and_then(|section| section.downcast::<S>().ok())
}

/// The section Save of the Settings of `view` (Settings built it).
fn save_section(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<SaveSection> {
    section_of(cx, view, "Save").expect("the section Save")
}

/// The state of the key rows of the Settings of `view`.
fn key_rows(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<KeyRowsState> {
    view.read_with(cx, |view, cx| {
        view.screen_view(ScreenId::Settings)
            .cloned()
            .and_then(|settings| settings.downcast::<SettingsView>().ok())
            .map(|settings| settings.read(cx).key_rows().clone())
    })
    .expect("Settings")
}

/// The screen of the route of `view`.
fn screen(cx: &mut VisualTestContext, view: &Entity<AppView>) -> ScreenId {
    view.read_with(cx, |view, _| view.route().screen())
}

/// The count of the predictions of the output format that Clip and Save started.
fn predictions(cx: &mut VisualTestContext, view: &Entity<AppView>) -> u64 {
    let clip = section_of::<ClipSection>(cx, view, "Clip")
        .map_or(0, |clip| clip.read_with(cx, |clip, _| clip.predictions()));
    let save = section_of::<SaveSection>(cx, view, "Save")
        .map_or(0, |save| save.read_with(cx, |save, _| save.predictions()));
    clip + save
}

// ---------- Clip ----------

#[gpui::test]
fn each_row_of_clip_writes_its_value(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, MockBackend::new(), "clip");
    pick(cx, "length", "length-menu-item-0");
    assert_eq!(config(cx, &mock).clip.seconds, 15, "Length");
    click(cx, "limit-segment-1");
    assert_eq!(config(cx, &mock).clip.limit_bytes, 50_000_000, "Limit");
    click(cx, "resolution-segment-2");
    assert_eq!(config(cx, &mock).clip.resolution, Resolution::P1080);
    click(cx, "profile-segment-1");
    assert_eq!(config(cx, &mock).clip.profile, EncodeProfile::Sharp);
    click(cx, "auto-copy");
    assert!(!config(cx, &mock).clip.copy_to_clipboard, "Auto copy");
    click(cx, "advanced");
    assert!(config(cx, &mock).advanced.enabled, "Advanced");

    click(cx, "size-segment-1");
    assert_eq!(config(cx, &mock).advanced.size_mode, SizeMode::Bitrate);
    click(cx, "number-Bitrate in Mbps");
    keys(cx, "ctrl-a 4 5 enter");
    assert_eq!(config(cx, &mock).advanced.video_bitrate, 45_000_000);
    click(cx, "floor-segment-1");
    // The floor of the AV1 profile (`Sharp`).
    assert_eq!(config(cx, &mock).advanced.min_bits_per_pixel, Some(0.035));
    click(cx, "number-Floor in bits per pixel");
    keys(cx, "ctrl-a 0 . 0 5 enter");
    assert_eq!(config(cx, &mock).advanced.min_bits_per_pixel, Some(0.05));
    click(cx, "floor-segment-0");
    assert_eq!(config(cx, &mock).advanced.min_bits_per_pixel, None);
    click(cx, "max-fps-advanced-segment-2");
    assert_eq!(config(cx, &mock).capture.max_fps, 120, "Max FPS");
    pick(cx, "audio-bitrate", "audio-bitrate-menu-item-0");
    assert_eq!(config(cx, &mock).audio.bitrate, 96_000, "Audio bitrate");
    click(cx, "speed-segment-0");
    assert_eq!(config(cx, &mock).advanced.encoder_speed, EncoderSpeed::Fast);
    pick(cx, "gpu", "gpu-menu-item-1");
    assert_eq!(
        config(cx, &mock).advanced.gpu.as_deref(),
        Some("NVIDIA GeForce RTX 4070"),
        "GPU"
    );
    click(cx, "size-segment-2");
    assert_eq!(config(cx, &mock).advanced.size_mode, SizeMode::Quality);
    click(cx, "quality");
    keys(cx, "end");
    assert_eq!(config(cx, &mock).advanced.quality, 100, "Quality");
    assert_eq!(
        tip(cx, "Floor"),
        "Quality has no bitrate, so the floor does not apply."
    );
    // With Size Quality, Limit has no limit.
    assert!(shows(cx, "No limit"));
}

#[gpui::test]
fn a_disabled_gpu_and_a_disabled_floor_take_no_click(cx: &mut TestAppContext) {
    let mock = mock_with(|c| {
        c.advanced.enabled = true;
        c.advanced.size_mode = SizeMode::Quality;
    });
    let (mock, _, _, cx) = open(cx, mock, "clip");
    click(cx, "floor-segment-1");
    assert_eq!(config(cx, &mock).advanced.min_bits_per_pixel, None);
    // Intel UHD Graphics 770 has no H.264 encoder of fn8: its item is disabled.
    click(cx, "gpu");
    settle(cx);
    assert!(tree(cx).contains("Intel UHD Graphics 770"));
    click(cx, "gpu-menu-item-4");
    assert_eq!(config(cx, &mock).advanced.gpu, None);
}

#[gpui::test]
fn with_advanced_off_its_rows_are_gone_and_the_limit_ends_at_50(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, MockBackend::new(), "clip");
    for name in ["Size", "Floor", "Speed", "GPU", "Encoder", "Audio bitrate"] {
        assert!(!shows(cx, name), "{name} shows with Advanced off");
    }
    assert!(!shows(cx, "Limit in MB"), "no field before Custom");
    click(cx, "limit-segment-2");
    click(cx, "number-Limit in MB");
    keys(cx, "ctrl-a 8 0 enter");
    assert_eq!(config(cx, &mock).clip.limit_bytes, 50_000_000);
    keys(cx, "ctrl-a 3 3 enter");
    assert_eq!(config(cx, &mock).clip.limit_bytes, 33_000_000);
    assert!(tip(cx, "Limit").starts_with("Discord free is 20 MB"));

    click(cx, "advanced");
    for name in ["Size", "Floor", "Speed", "GPU", "Encoder", "Audio bitrate"] {
        assert!(shows(cx, name), "{name} with Advanced on");
    }
    click(cx, "number-Limit in MB");
    keys(cx, "ctrl-a 8 0 0 enter");
    assert_eq!(
        config(cx, &mock).clip.limit_bytes,
        800_000_000,
        "up to 10,000 MB"
    );
    click(cx, "advanced");
    // Advanced off again: the field shows at most 50, and the config keeps its value
    // (`Config::clip_encode` caps it).
    let shown = cx.debug_bounds("number-Limit in MB").map(|_| ()).is_some();
    assert!(shown);
    assert!(shows(cx, "50"), "the field shows 50");
    assert_eq!(
        config(cx, &mock).clip.limit_bytes,
        800_000_000,
        "the config keeps 800 MB"
    );
}

#[gpui::test]
fn the_output_format_no_av1_and_the_encoder_line_follow_the_status(cx: &mut TestAppContext) {
    let mock = mock_with(|c| c.advanced.enabled = true);
    let (_, model, _, cx) = open(cx, mock, "clip");
    // The mock predicts an output format: the row Resolution shows it.
    assert!(
        nodes(cx).iter().any(|n| n["aria"]["value"]
            .as_str()
            .is_some_and(|v| v.contains(" fps") && v.contains(" x "))),
        "the output format"
    );
    assert!(tip(cx, "Profile").starts_with("How fn8 encodes each clip, now at video"));
    assert!(!shows(cx, "No AV1"));
    let mut status = fn8_ui::backend::sample_status();
    status.encoder = "h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps".into();
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.handle_event(
                AppEvent::Ui(UiEvent::Status {
                    status: Some(status),
                }),
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert!(shows(cx, "No AV1"));
    assert_eq!(
        tip(cx, "Encoder"),
        "This graphics card has no AV1 encoder, so fn8 uses H.264."
    );
    let mut status = fn8_ui::backend::sample_status();
    status.state = fn8_types::events::RecorderState::Error;
    status.error = Some("No video encoder on this GPU".into());
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.handle_event(
                AppEvent::Ui(UiEvent::Status {
                    status: Some(status),
                }),
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert!(shows(cx, "No video encoder on this GPU"));
    assert_eq!(
        tip(cx, "Encoder"),
        "This graphics card has no video encoder, so select a different GPU."
    );
}

#[gpui::test]
fn a_saved_gpu_that_is_gone_shows_missing(cx: &mut TestAppContext) {
    let mock = mock_with(|c| {
        c.advanced.enabled = true;
        c.advanced.gpu = Some("Old Card".into());
    });
    let (_, _, _, cx) = open(cx, mock, "clip");
    assert!(shows(cx, "Missing"));
    assert_eq!(
        tip(cx, "GPU"),
        "This graphics card is not connected, so fn8 uses Auto."
    );
}

// ---------- Audio ----------

#[gpui::test]
fn each_row_of_audio_writes_its_value(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, MockBackend::new(), "audio");
    pick(cx, "mic-device", "mic-device-menu-item-1");
    let devices = mock.list_input_devices().expect("devices");
    assert_eq!(
        config(cx, &mock).audio.microphone_device.as_deref(),
        Some(devices[0].id.as_str()),
        "Mic device"
    );
    click(cx, "noise-filter");
    assert!(config(cx, &mock).audio.noise_suppression, "Noise filter");
    click(cx, "loudness");
    assert!(
        !config(cx, &mock).audio.normalize,
        "Loudness (on in the mock)"
    );
    click(cx, "balance");
    assert!(config(cx, &mock).audio.balance, "Balance");
    click(cx, "discord-voice");
    assert!(!config(cx, &mock).audio.discord_voice, "Discord voice");
    click(cx, "audio-source-segment-1");
    assert_eq!(config(cx, &mock).audio.source, AudioSource::System);
    assert_eq!(
        tip(cx, "Discord voice"),
        "System audio already has the voice chat."
    );
    click(cx, "discord-voice");
    assert!(
        !config(cx, &mock).audio.discord_voice,
        "Discord voice is off with System"
    );
    click(cx, "microphone");
    assert!(!config(cx, &mock).audio.microphone, "Microphone");
    // With Microphone off, the device, the noise filter and push to talk do nothing.
    click(cx, "noise-filter");
    assert!(config(cx, &mock).audio.noise_suppression);
    click(cx, "talk-key-change");
    assert!(!shows(cx, "Cancel push to talk"));
    assert_eq!(
        tip(cx, "Push to talk"),
        "Microphone is off, so clips have no voice."
    );
}

#[gpui::test]
fn with_balance_on_loudness_is_disabled_with_its_help(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, mock_with(|c| c.audio.normalize = false), "audio");
    assert!(!config(cx, &mock).audio.normalize, "Loudness is off");
    assert_eq!(
        tip(cx, "Loudness"),
        "fn8 sets each saved clip to a common loudness."
    );
    click(cx, "balance");
    assert_eq!(
        tip(cx, "Loudness"),
        "Balance already sets the loudness of each clip."
    );
    click(cx, "loudness");
    assert!(!config(cx, &mock).audio.normalize, "a disabled Loudness");
}

#[gpui::test]
fn push_to_talk_takes_a_key_turns_off_and_tests(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, MockBackend::new(), "audio");
    assert!(!shows(cx, "Push to talk off"), "no Off with no key");
    click(cx, "talk-key-change");
    assert_eq!(
        tip(cx, "Push to talk"),
        "Press a key, Ctrl and a key, or a mouse side button."
    );
    keys(cx, "v");
    let audio = config(cx, &mock).audio;
    assert_eq!((audio.push_to_talk_vk, audio.push_to_talk_mods), (0x56, 0));
    assert!(!shows(cx, "Game key"), "push to talk may be a letter alone");
    click(cx, "talk-test");
    assert!(shows(cx, "V works"));
    // The save key F8: push to talk on F8 is refused.
    click(cx, "talk-key-change");
    keys(cx, "ctrl-f8");
    assert!(shows(cx, "Same key"));
    assert_eq!(
        tip(cx, "Same key"),
        "The save key already uses this key, so pick a different one."
    );
    assert_eq!(config(cx, &mock).audio.push_to_talk_vk, 0x56);
    click(cx, "talk-off");
    assert_eq!(config(cx, &mock).audio.push_to_talk_vk, 0);
}

// ---------- The mic meter ----------

/// A meter of a test: it counts the starts and the stops and opens no microphone.
struct FakeRun(Arc<AtomicUsize>);

impl MeterRun for FakeRun {
    fn is_finished(&self) -> bool {
        false
    }
}

impl Drop for FakeRun {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// The sender of the level events of the fake meter.
type Emit = Arc<Mutex<Option<Box<dyn Fn(UiEvent) + Send + Sync>>>>;

/// The meter of a test: the starts, the stops and the sender of its events.
struct Meter {
    starts: Arc<AtomicUsize>,
    stops: Arc<AtomicUsize>,
    emit: Emit,
}

impl Meter {
    fn running(&self) -> bool {
        self.starts.load(Ordering::SeqCst) > self.stops.load(Ordering::SeqCst)
    }

    fn send(&self, health: MicHealth, peak_db: i8) {
        let emit = self.emit.lock().expect("the sender");
        (emit.as_ref().expect("a sender"))(UiEvent::MicLevel { health, peak_db });
    }
}

/// The app on Settings > Audio with a fake mic meter.
fn meter_app(
    cx: &mut TestAppContext,
) -> (
    Meter,
    Entity<AppModel>,
    Entity<AppView>,
    &mut VisualTestContext,
) {
    common::init(cx);
    let starts = Arc::new(AtomicUsize::new(0));
    let stops = Arc::new(AtomicUsize::new(0));
    let emit: Emit = Arc::new(Mutex::new(None));
    let (count, dropped, slot) = (Arc::clone(&starts), Arc::clone(&stops), Arc::clone(&emit));
    let app = AppState::with_mic(Arc::new(MockBackend::new()), None, move |send| {
        *slot.lock().expect("the sender") = Some(send);
        MicWatch::new(Box::new(move |_, _| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(FakeRun(Arc::clone(&dropped))) as Box<dyn MeterRun>)
        }))
    });
    let model = cx.new(|cx| AppModel::new(app, Startup::Quiet, cx));
    let view_model = model.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        AppView::new(
            view_model,
            Route::settings(Some("audio")),
            false,
            window,
            cx,
        )
    });
    cx.run_until_parked();
    (
        Meter {
            starts,
            stops,
            emit,
        },
        model,
        view,
        cx,
    )
}

#[gpui::test]
fn the_mic_meter_runs_only_while_the_section_audio_shows(cx: &mut TestAppContext) {
    let (meter, model, view, cx) = meter_app(cx);
    assert!(meter.running(), "Audio shows: the meter runs");
    click(cx, "section-capture");
    assert!(!meter.running(), "another section stops it");
    click(cx, "section-audio");
    assert!(meter.running(), "back to Audio");
    go(cx, &view, Route::Library);
    assert!(!meter.running(), "leaving Settings stops it");
    go(cx, &view, Route::settings(Some("audio")));
    assert!(meter.running());
    // The window hides: the app closes the stream at once, and the next ask opens none.
    cx.update(|_, cx| model.read(cx).set_window_shown(false));
    assert!(!meter.running(), "a hidden window stops it");
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    assert!(!meter.running(), "no ask opens it while the window hides");
    cx.update(|_, cx| model.read(cx).set_window_shown(true));
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    assert!(meter.running(), "the next ask opens it again");
    // Microphone off stops it.
    click(cx, "microphone");
    assert!(!meter.running(), "Microphone off");
}

#[gpui::test]
fn the_mic_level_shows_each_state_and_a_still_level_draws_no_frame(cx: &mut TestAppContext) {
    let (meter, _, _, cx) = meter_app(cx);
    assert!(shows(cx, "Reconnecting"), "no reading yet");
    meter.send(MicHealth::Open, -9);
    cx.run_until_parked();
    assert!(shows(cx, "-9 dB"), "the number of the peak mark");
    meter.send(MicHealth::Open, -1);
    cx.run_until_parked();
    assert!(shows(cx, "-1 dB, loud"));
    assert!(shows(cx, "Loud"));
    assert_eq!(
        tip(cx, "Mic level"),
        "The voice is near the limit and can distort, so lower the gain of the microphone."
    );
    for (health, word) in [
        (MicHealth::Muted, "Muted"),
        (MicHealth::Reopening, "Reconnecting"),
        (MicHealth::Failed, "Cannot open"),
    ] {
        meter.send(health, -60);
        cx.run_until_parked();
        assert!(shows(cx, word), "{word}");
    }
    // A still level: the same reading each 100 ms draws no frame.
    meter.send(MicHealth::Open, -20);
    cx.run_until_parked();
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let before = frame_number(cx);
    for _ in 0..30 {
        meter.send(MicHealth::Open, -20);
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    assert_eq!(frame_number(cx), before, "a still level drew frames");
    meter.send(MicHealth::Open, -3);
    cx.run_until_parked();
    assert_eq!(frame_number(cx), before + 1, "a new level draws 1 frame");
}

#[gpui::test]
fn the_mic_level_is_held_with_push_to_talk_up(cx: &mut TestAppContext) {
    let (meter, model, _, cx) = meter_app(cx);
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(|c| c.audio.push_to_talk_vk = 0x56, cx)
        })
    });
    let mut status = fn8_ui::backend::sample_status();
    status.mic_held = true;
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.handle_event(
                AppEvent::Ui(UiEvent::Status {
                    status: Some(status),
                }),
                cx,
            )
        })
    });
    cx.run_until_parked();
    meter.send(MicHealth::Open, -9);
    cx.run_until_parked();
    assert!(shows(cx, "Held"));
    assert!(!shows(cx, "-9 dB"));
}

// ---------- Save and the key recorder ----------

#[gpui::test]
fn the_recorder_hears_a_chord_ends_on_esc_and_takes_each_key(cx: &mut TestAppContext) {
    let (mock, model, view, cx) = open(cx, MockBackend::new(), "save");
    assert!(shows(cx, "F8"), "the save key is F8 by default");
    click(cx, "save-key-change");
    assert!(shows(cx, "Cancel"), "Cancel while it listens");
    assert_eq!(
        tip(cx, "Key"),
        "Press a key, Ctrl and a key, or a mouse side button."
    );
    keys(cx, "ctrl-shift-f9");
    let hotkey = config(cx, &mock).hotkey;
    assert_eq!(
        (hotkey.save_vk, hotkey.save_mods),
        (0x78, MOD_CTRL | MOD_SHIFT)
    );
    assert!(shows(cx, "Ctrl+Shift+F9"));
    assert!(!shows(cx, "Cancel"), "the listening ended");

    // Esc ends with no change.
    click(cx, "save-key-change");
    keys(cx, "escape");
    assert!(!shows(cx, "Cancel"));
    assert_eq!(config(cx, &mock).hotkey.save_vk, 0x78);

    // `?`, Ctrl+1 and Q act not while it listens. `?` is no key of the recorder: it listens
    // on. Ctrl+1 is the new key, and the window stays on Settings. Q is a key, with its
    // warning.
    click(cx, "save-key-change");
    keys(cx, "?");
    let popups = cx.update(|_, cx| model.read(cx).popups(cx));
    assert!(!popups.keys, "? opened the Keys list");
    assert!(shows(cx, "Cancel"), "still listening");
    keys(cx, "ctrl-1");
    assert_eq!(
        screen(cx, &view),
        ScreenId::Settings,
        "Ctrl+1 opened the Library"
    );
    let hotkey = config(cx, &mock).hotkey;
    assert_eq!((hotkey.save_vk, hotkey.save_mods), (0x31, MOD_CTRL));
    click(cx, "save-key-change");
    keys(cx, "q");
    let popups = cx.update(|_, cx| model.read(cx).popups(cx));
    assert!(!popups.queue, "Q opened the queue");
    assert_eq!(config(cx, &mock).hotkey.save_vk, 0x51);
    assert!(shows(cx, "Game key"));
    assert_eq!(
        tip(cx, "Game key"),
        "Games and chat use this key, so a function key or Ctrl is safer."
    );

    // A refused key shows its text and the recorder keeps listening.
    click(cx, "save-key-change");
    assert!(!shows(cx, "Game key"), "a start clears the notices");
    keys(cx, "enter");
    assert!(shows(cx, "Key not permitted"));
    assert!(shows(cx, "Enter"));
    assert_eq!(
        tip(cx, "Key not permitted"),
        "Esc, Enter, Space and Tab control the UI, so fn8 cannot use them."
    );
    keys(cx, "tab");
    assert!(shows(cx, "Tab"), "Tab is refused too");
    assert!(shows(cx, "Cancel"), "still listening");

    // A mouse side button anywhere in the window.
    let at = point(px(900.0), px(700.0));
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Navigate(NavigationDirection::Back),
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        button: MouseButton::Navigate(NavigationDirection::Back),
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
    });
    cx.run_until_parked();
    assert_eq!(config(cx, &mock).hotkey.save_vk, VK_XBUTTON1);
    assert!(shows(cx, "Mouse 4"));
}

#[gpui::test]
fn the_long_key_is_refused_on_the_save_key_and_sets_its_length(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, MockBackend::new(), "save");
    assert!(!shows(cx, "Long key off"));
    assert_eq!(tip(cx, "Long length"), "Set a long key first.");
    click(cx, "long-length-segment-0");
    assert_eq!(
        config(cx, &mock).clip.long_seconds,
        120,
        "disabled with no long key"
    );
    click(cx, "long-key-recorder-change");
    keys(cx, "f8");
    assert!(shows(cx, "Same key"));
    assert_eq!(config(cx, &mock).hotkey.long_vk, 0);
    click(cx, "long-key-recorder-change");
    keys(cx, "f9");
    assert_eq!(config(cx, &mock).hotkey.long_vk, 0x78);
    assert!(tip(cx, "Long length").starts_with("About "));
    click(cx, "long-length-segment-0");
    assert_eq!(config(cx, &mock).clip.long_seconds, 60);
    click(cx, "long-test");
    assert!(shows(cx, "F9 works"));
    click(cx, "long-off");
    assert_eq!(config(cx, &mock).hotkey.long_vk, 0);
}

#[gpui::test]
fn sound_and_volume_write_and_play_sound_is_gated(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = open(cx, MockBackend::new(), "save");
    click(cx, "sound");
    assert!(!config(cx, &mock).confirm.sound, "Sound");
    click(cx, "volume");
    keys(cx, "home");
    assert_eq!(config(cx, &mock).confirm.volume, 0, "Volume");
    click(cx, "play-sound");
    let snack = cx.update(|_, cx| model.read(cx).snack(cx).map(|snack| snack.text.to_string()));
    assert_eq!(snack.as_deref(), Some("Not in demo"), "no sound in a test");
}

#[gpui::test]
fn the_orders_of_a_route_test_and_change_the_save_key(cx: &mut TestAppContext) {
    let (mock, _, view, cx) = open(cx, MockBackend::new(), "clip");
    go(
        cx,
        &view,
        Route::Settings {
            section: Some("save".into()),
            test: true,
            change: false,
        },
    );
    assert!(shows(cx, "F8 works"), "the test of the save key ran");
    go(cx, &view, Route::Library);
    go(
        cx,
        &view,
        Route::Settings {
            section: Some("save".into()),
            test: false,
            change: true,
        },
    );
    let save = save_section(cx, &view);
    assert_eq!(
        save.read_with(cx, |s, _| s.orders().to_vec()),
        vec![SectionOrder::Test, SectionOrder::Change]
    );
    assert!(
        shows(cx, "Cancel"),
        "the order Change: the recorder listens"
    );
    keys(cx, "f10");
    assert_eq!(config(cx, &mock).hotkey.save_vk, 0x79);
}

#[gpui::test]
fn a_recorder_ends_when_the_focus_or_the_section_leaves_not_with_the_window(
    cx: &mut TestAppContext,
) {
    let (mock, _, view, cx) = open(cx, MockBackend::new(), "save");
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    // The window loses the focus: the recorder keeps listening (`KeyRecorder.svelte`), and the
    // next key after the window is back counts.
    click(cx, "save-key-change");
    cx.deactivate_window();
    assert!(shows(cx, "Cancel"), "still listening");
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    keys(cx, "f11");
    assert_eq!(config(cx, &mock).hotkey.save_vk, 0x7A);
    // A click on a control that takes the focus: no key reaches the recorder, so it ends.
    click(cx, "save-key-change");
    click(cx, "sound");
    assert!(!config(cx, &mock).confirm.sound, "the click acted");
    assert!(!shows(cx, "Cancel"), "the focus left");
    // Another section ends it. The window is inactive while the section changes, so no
    // focus out ends it: only the hide of the section does.
    click(cx, "long-key-recorder-change");
    cx.deactivate_window();
    go(cx, &view, Route::settings(Some("clip")));
    go(cx, &view, Route::settings(Some("save")));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert!(!shows(cx, "Cancel long key"), "another section ends it");
    keys(cx, "f12");
    assert_eq!(config(cx, &mock).hotkey.long_vk, 0, "no key after it ended");
}

#[gpui::test]
fn each_section_draws_no_frame_while_idle(cx: &mut TestAppContext) {
    for slug in ["clip", "audio", "save"] {
        let (_, _, _, cx) = common::app(cx, Route::settings(Some(slug)), false);
        assert_eq!(idle_frames(cx), 0, "{slug} drew frames while idle");
    }
}

// ---------- The fix round (WP-GP9F) ----------

/// A running program that also uses F8.
fn medal() -> RunningProgram {
    RunningProgram {
        exe: "Medal.exe".into(),
        window: true,
    }
}

#[gpui::test]
fn f8_clash_reads_the_programs_once_for_each_open_and_each_new_role(cx: &mut TestAppContext) {
    let (_, model, view, cx) = open(cx, MockBackend::new(), "save");
    let save = save_section(cx, &view);
    let reads = |cx: &mut VisualTestContext| save.read_with(cx, |s, _| s.clash_reads());
    assert_eq!(
        reads(cx),
        1,
        "1 read at the open of Save (F8 is the save key)"
    );
    for volume in 0..10 {
        cx.update(|_, cx| {
            model.update(cx, |m, cx| {
                m.update_config(|c| c.confirm.volume = volume * 10, cx)
            })
        });
        cx.run_until_parked();
    }
    for restarts in 1..=10 {
        let mut status = fn8_ui::backend::sample_status();
        status.mic_held = restarts % 2 == 1;
        status.buffer_restarts = restarts;
        send_status(cx, &model, status);
    }
    assert_eq!(
        reads(cx),
        1,
        "10 config changes and 10 status changes read nothing"
    );
    // The window is on another screen: nothing reads.
    go(cx, &view, Route::Library);
    send_status(cx, &model, fn8_ui::backend::sample_status());
    assert_eq!(reads(cx), 1);
    go(cx, &view, Route::settings(Some("save")));
    assert_eq!(reads(cx), 2, "1 read for the new open");
    // The long key takes F8 after the save key left it: 1 read for the new role.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.update_config(
                |c| {
                    c.hotkey.save_vk = 0x78;
                    c.hotkey.long_vk = VK_F8;
                },
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert_eq!(reads(cx), 3, "1 read for the long key");
}

#[gpui::test]
fn a_late_clash_result_for_an_old_role_shows_no_bar(cx: &mut TestAppContext) {
    let (_, model, view, cx) = open(cx, MockBackend::new(), "save");
    let save = save_section(cx, &view);
    // The result of the read for the save key on F8: the bar shows under Key.
    cx.update(|_, cx| {
        save.update(cx, |s, cx| {
            s.clash_result(KeyRole::Save, Ok(vec![medal()]), cx)
        })
    });
    cx.run_until_parked();
    assert!(shows(cx, "F8 clash"));
    assert_eq!(
        tip(cx, "F8 clash"),
        "Medal is running and also uses F8, so change the key in one program."
    );
    // The key changes to F9; then the read for F8 ends late: no bar under the new key.
    cx.update(|_, cx| model.update(cx, |m, cx| m.update_config(|c| c.hotkey.save_vk = 0x78, cx)));
    cx.run_until_parked();
    assert!(!shows(cx, "F8 clash"), "the bar went with the key");
    cx.update(|_, cx| {
        save.update(cx, |s, cx| {
            s.clash_result(KeyRole::Save, Ok(vec![medal()]), cx)
        })
    });
    cx.run_until_parked();
    assert!(
        !shows(cx, "F8 clash"),
        "a late result showed F8 clash under F9"
    );
}

#[gpui::test]
fn the_floor_field_is_disabled_at_the_first_open_with_size_quality(cx: &mut TestAppContext) {
    let mock = mock_with(|c| {
        c.advanced.enabled = true;
        c.advanced.size_mode = SizeMode::Quality;
        c.advanced.min_bits_per_pixel = Some(0.05);
    });
    // Settings > Save first: the config is read before the section Clip exists, so no
    // change of the config follows its first open.
    let (mock, _, view, cx) = open(cx, mock, "save");
    go(cx, &view, Route::settings(Some("clip")));
    click(cx, "number-Floor in bits per pixel");
    keys(cx, "ctrl-a 0 . 1 enter");
    assert_eq!(
        config(cx, &mock).advanced.min_bits_per_pixel,
        Some(0.05),
        "a disabled field took input"
    );
}

#[gpui::test]
fn save_predicts_again_after_a_new_profile(cx: &mut TestAppContext) {
    let (_, _, view, cx) = open(cx, mock_with(|c| c.hotkey.long_vk = 0x78), "save");
    go(cx, &view, Route::settings(Some("clip")));
    click(cx, "profile-segment-2");
    let before = predictions(cx, &view);
    go(cx, &view, Route::settings(Some("save")));
    assert_eq!(
        predictions(cx, &view) - before,
        1,
        "Save predicts the memory of the long key for the new profile"
    );
}

#[gpui::test]
fn a_left_press_that_brings_the_window_back_ends_the_listening(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, MockBackend::new(), "save");
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    click(cx, "save-key-change");
    let at = center(cx, "sound");
    cx.deactivate_window();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    // The click on Sound brings the window back. GPUI tells no focus out for it: the frame
    // before it was inactive.
    cx.simulate_click(at, Modifiers::none());
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert!(!config(cx, &mock).confirm.sound, "the click acted");
    assert!(!shows(cx, "Cancel"), "the recorder still listens");
    keys(cx, "f11");
    assert_eq!(
        config(cx, &mock).hotkey.save_vk,
        VK_F8,
        "no key after it ended"
    );
}

#[gpui::test]
fn the_mic_meter_asks_only_while_the_window_is_visible(cx: &mut TestAppContext) {
    let (meter, model, _, cx) = meter_app(cx);
    assert!(meter.running());
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    cx.run_until_parked();
    assert!(!meter.running(), "a hidden window stops it");
    // The app would open the stream for an ask now: the row asks nothing while the window
    // is hidden.
    cx.update(|_, cx| model.read(cx).set_window_shown(true));
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    assert!(
        !meter.running(),
        "the row asked while the window was hidden"
    );
    cx.update(|_, cx| model.read(cx).set_window_shown(false));
    // The window shows again: an ask at once, with no wait for the next 5 s.
    cx.simulate_visibility_change(WindowVisibility::Visible);
    cx.run_until_parked();
    assert!(meter.running(), "no ask at once when the window showed");
}

#[gpui::test]
fn one_key_test_runs_at_a_time_across_save_and_audio(cx: &mut TestAppContext) {
    let (_, _, view, cx) = open(cx, mock_with(|c| c.audio.push_to_talk_vk = 0x56), "save");
    let save = save_section(cx, &view);
    let rows = key_rows(cx, &view);
    go(cx, &view, Route::settings(Some("audio")));
    let at = center(cx, "talk-test");
    // The test of the save key runs, and the user clicks `Test` of push to talk before it
    // ends (1 update: the test of the mock has not ended).
    cx.update(|window, cx| {
        save.update(cx, |s, cx| s.test_key(KeyRole::Save, window, cx));
        assert_eq!(rows.read(cx).testing(), Some(KeyRole::Save));
        for input in [
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::none(),
                click_count: 1,
                first_mouse: false,
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::none(),
                click_count: 1,
            }),
        ] {
            window.dispatch_event(input, cx);
        }
    });
    cx.run_until_parked();
    assert!(!shows(cx, "V works"), "a second key test ran");
    let (testing, notice) = rows.read_with(cx, |rows, _| {
        (
            rows.testing(),
            rows.notice(KeyRole::Save).map(|n| n.title.clone()),
        )
    });
    assert_eq!(testing, None);
    assert_eq!(notice, Some("F8 works".to_owned()));
    // After the test, `Test` of push to talk works.
    click(cx, "talk-test");
    assert!(shows(cx, "V works"));
}

#[gpui::test]
fn the_state_of_settings_goes_when_the_user_leaves(cx: &mut TestAppContext) {
    let (_, _, view, cx) = open(cx, mock_with(|c| c.audio.push_to_talk_vk = 0x56), "clip");
    // `Custom` stays while Settings shows, and goes with a leave.
    click(cx, "limit-segment-2");
    assert!(shows(cx, "Limit in MB"));
    go(cx, &view, Route::settings(Some("save")));
    go(cx, &view, Route::settings(Some("clip")));
    assert!(shows(cx, "Limit in MB"), "another section keeps Custom");
    go(cx, &view, Route::Library);
    go(cx, &view, Route::settings(Some("clip")));
    assert!(!shows(cx, "Limit in MB"), "Custom outlived the leave");
    // The notice of a key row goes with a leave.
    go(cx, &view, Route::settings(Some("save")));
    click(cx, "save-key-change");
    keys(cx, "q");
    assert!(shows(cx, "Game key"));
    go(cx, &view, Route::Library);
    go(cx, &view, Route::settings(Some("save")));
    assert!(!shows(cx, "Game key"), "the notice outlived the leave");
    // A test that ends after the leave shows nothing.
    let save = save_section(cx, &view);
    cx.update(|window, cx| {
        save.update(cx, |s, cx| s.test_key(KeyRole::Save, window, cx));
        view.update(cx, |app, cx| app.navigate(Route::Library, window, cx));
    });
    cx.run_until_parked();
    go(cx, &view, Route::settings(Some("save")));
    assert!(!shows(cx, "Q works"), "a late test showed its notice");
    // A start of a recorder in Save clears the notice of push to talk.
    go(cx, &view, Route::settings(Some("audio")));
    click(cx, "talk-test");
    assert!(shows(cx, "V works"));
    go(cx, &view, Route::settings(Some("save")));
    click(cx, "save-key-change");
    keys(cx, "escape");
    go(cx, &view, Route::settings(Some("audio")));
    assert!(
        !shows(cx, "V works"),
        "a start in Save kept the notice of push to talk"
    );
}

/// The top bar draws a frame for each status change (`shell/top_bar.rs`), so the count of the
/// frames cannot show the section: the test counts the notifies of the section Save.
#[gpui::test]
fn a_status_change_that_save_does_not_show_draws_nothing_in_it(cx: &mut TestAppContext) {
    let (_, model, view, cx) = open(cx, MockBackend::new(), "save");
    let save = save_section(cx, &view);
    let notifies = Rc::new(Cell::new(0u32));
    let count = Rc::clone(&notifies);
    let _observer = cx.update(|_, cx| cx.observe(&save, move |_, _| count.set(count.get() + 1)));
    for restarts in 1..=10 {
        let mut status = fn8_ui::backend::sample_status();
        status.buffer_restarts = restarts;
        status.mic_held = restarts % 2 == 1;
        send_status(cx, &model, status);
    }
    assert_eq!(
        notifies.get(),
        0,
        "10 status changes that Save does not show"
    );
    // The recorder stops: `Test` turns off, so the section draws.
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.handle_event(AppEvent::Ui(UiEvent::Status { status: None }), cx)
        })
    });
    cx.run_until_parked();
    assert!(notifies.get() > 0, "a shown change drew nothing");
}

#[gpui::test]
fn hidden_sections_start_no_prediction(cx: &mut TestAppContext) {
    let (_, model, view, cx) = open(cx, MockBackend::new(), "clip");
    go(cx, &view, Route::settings(Some("save")));
    go(cx, &view, Route::Library);
    let before = predictions(cx, &view);
    for step in 0..10u32 {
        let mut status = fn8_ui::backend::sample_status();
        status.encoder = format!("h264_nvenc {}x900 60 fps 4.94 Mbps", 1600 + 2 * step);
        send_status(cx, &model, status);
        cx.update(|_, cx| {
            model.update(cx, |m, cx| {
                m.update_config(|c| c.clip.seconds = 30 + step, cx)
            })
        });
        cx.run_until_parked();
    }
    assert_eq!(
        predictions(cx, &view) - before,
        0,
        "a hidden section predicted"
    );
    go(cx, &view, Route::settings(Some("clip")));
    assert_eq!(
        predictions(cx, &view) - before,
        1,
        "the open of Clip predicts once"
    );
}

#[gpui::test]
fn a_cold_start_on_the_route_of_the_key_test_runs_the_test(cx: &mut TestAppContext) {
    let route = Route::Settings {
        section: Some("save".into()),
        test: true,
        change: false,
    };
    let (_, _, _, cx) = common::app(cx, route, false);
    assert!(shows(cx, "F8 works"), "the test of the tray did not run");
}

#[gpui::test]
fn low_quality_shows_with_each_of_its_3_tips(cx: &mut TestAppContext) {
    // A fixed resolution and a small limit: the limit that the resolution needs.
    let (_, _, _, cx) = open(
        cx,
        mock_with(|c| {
            c.clip.limit_bytes = 1_000_000;
            c.clip.seconds = 300;
            c.clip.resolution = Resolution::P1080;
        }),
        "clip",
    );
    assert!(shows(cx, "Low quality"));
    let fixed = tip(cx, "Low quality");
    assert!(
        fixed.starts_with("1080p needs ")
            && fixed.ends_with(" MB for 5 min, so use Auto or a higher limit."),
        "{fixed}"
    );
    // Auto: the length is long for the limit.
    let (_, _, _, cx) = open(
        cx,
        mock_with(|c| {
            c.clip.limit_bytes = 1_000_000;
            c.clip.seconds = 300;
        }),
        "clip",
    );
    assert_eq!(
        tip(cx, "Low quality"),
        "5 min is long for 1 MB, so use a shorter length or a higher limit."
    );
    // A fixed bitrate.
    let (_, _, _, cx) = open(
        cx,
        mock_with(|c| {
            c.advanced.enabled = true;
            c.advanced.size_mode = SizeMode::Bitrate;
            c.advanced.video_bitrate = 1_000_000;
            c.clip.resolution = Resolution::P2160;
        }),
        "clip",
    );
    assert_eq!(
        tip(cx, "Low quality"),
        "1.00 Mbps is low for this picture, so use a smaller resolution or a higher bitrate."
    );
}

#[gpui::test]
fn buffer_restarts_shows_after_a_change_that_restarts_the_buffer(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open(cx, MockBackend::new(), "clip");
    click(cx, "auto-copy");
    assert!(!shows(cx, "Buffer restarts"), "Auto copy restarts nothing");
    pick(cx, "length", "length-menu-item-0");
    assert!(shows(cx, "Buffer restarts"));
    assert_eq!(
        tip(cx, "Buffer restarts"),
        "The buffer starts again with the new settings."
    );
}

#[gpui::test]
fn the_recorder_shows_the_held_modifiers_takes_mouse_5_and_refuses_space(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, MockBackend::new(), "save");
    click(cx, "save-key-change");
    cx.simulate_modifiers_change(Modifiers {
        control: true,
        shift: true,
        ..Modifiers::none()
    });
    cx.run_until_parked();
    assert!(
        shows(cx, &held_mods_label(MOD_CTRL | MOD_SHIFT)),
        "the held modifiers"
    );
    cx.simulate_modifiers_change(Modifiers::none());
    keys(cx, "space");
    assert!(shows(cx, "Key not permitted"));
    assert!(shows(cx, "Space"));
    assert!(shows(cx, "Cancel"), "still listening");
    let at = point(px(900.0), px(700.0));
    for down in [true, false] {
        let button = MouseButton::Navigate(NavigationDirection::Forward);
        if down {
            cx.simulate_event(MouseDownEvent {
                button,
                position: at,
                modifiers: Modifiers::none(),
                click_count: 1,
                first_mouse: false,
            });
        } else {
            cx.simulate_event(MouseUpEvent {
                button,
                position: at,
                modifiers: Modifiers::none(),
                click_count: 1,
            });
        }
    }
    cx.run_until_parked();
    assert_eq!(config(cx, &mock).hotkey.save_vk, VK_XBUTTON2);
    assert!(shows(cx, "Mouse 5"));
}

#[gpui::test]
fn question_mark_and_q_act_again_after_the_listening_ends(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "save");
    click(cx, "save-key-change");
    keys(cx, "escape");
    keys(cx, "q");
    assert!(
        cx.update(|_, cx| model.read(cx).popups(cx)).queue,
        "Q opens the queue"
    );
    keys(cx, "q");
    click(cx, "save-key-change");
    keys(cx, "escape");
    keys(cx, "?");
    assert!(
        cx.update(|_, cx| model.read(cx).popups(cx)).keys,
        "? opens the Keys list"
    );
}

#[gpui::test]
fn the_mic_meter_stops_and_asks_again_at_a_new_device_and_filter(cx: &mut TestAppContext) {
    let (meter, _, _, cx) = meter_app(cx);
    let counts = |meter: &Meter| {
        (
            meter.starts.load(Ordering::SeqCst),
            meter.stops.load(Ordering::SeqCst),
        )
    };
    let (starts, stops) = counts(&meter);
    assert!(meter.running());
    pick(cx, "mic-device", "mic-device-menu-item-1");
    assert_eq!(counts(&meter), (starts + 1, stops + 1), "a new device");
    assert!(meter.running());
    click(cx, "noise-filter");
    assert_eq!(counts(&meter), (starts + 2, stops + 2), "the noise filter");
    assert!(meter.running());
}

#[gpui::test]
fn the_live_level_has_no_status_with_an_empty_name(cx: &mut TestAppContext) {
    let (meter, _, _, cx) = meter_app(cx);
    meter.send(MicHealth::Muted, -60);
    cx.run_until_parked();
    assert_eq!(
        count_nodes(cx, "Status", Some("Muted")),
        1,
        "the role of the word"
    );
    meter.send(MicHealth::Open, -9);
    cx.run_until_parked();
    assert!(shows(cx, "-9 dB"));
    assert_eq!(
        count_nodes(cx, "Status", Some("")),
        0,
        "a status with an empty name"
    );
}

// ---------- The second round (WP-GP19) ----------

#[gpui::test]
fn the_mark_key_row_sets_tests_and_clears_its_key(cx: &mut TestAppContext) {
    let (mock, _, _, cx) = open(cx, MockBackend::new(), "save");
    // Off at first: the keycap says `Off`, so no button `Off` and no test.
    assert!(!shows(cx, "Mark key off"), "no Off with no key");
    assert_eq!(
        tip(cx, "Mark key"),
        "This key marks the moment, and the editor shows a mark there. The game also receives it."
    );
    click(cx, "mark-test");
    assert!(!shows(cx, "F8 works"), "Test with no mark key");
    click(cx, "mark-key-recorder-change");
    assert_eq!(
        tip(cx, "Mark key"),
        "Press a key, Ctrl and a key, or a mouse side button."
    );
    keys(cx, "ctrl-f9");
    let hotkey = config(cx, &mock).hotkey;
    assert_eq!((hotkey.bookmark_vk, hotkey.bookmark_mods), (0x78, MOD_CTRL));
    assert!(!shows(cx, "Game key"), "a function key is no game key");
    // The test of the backend for the mark key.
    click(cx, "mark-test");
    let label = KeyChord::new(0x78, MOD_CTRL).label();
    assert!(
        shows(cx, &format!("{label} works")),
        "the test of the mark key"
    );
    // A letter alone: the warning of a game key, as for the save key.
    click(cx, "mark-key-recorder-change");
    keys(cx, "m");
    assert!(shows(cx, "Game key"));
    assert_eq!(config(cx, &mock).hotkey.bookmark_vk, 0x4D);
    click(cx, "mark-off");
    let hotkey = config(cx, &mock).hotkey;
    assert_eq!((hotkey.bookmark_vk, hotkey.bookmark_mods), (0, 0));
    assert!(!shows(cx, "Mark key off"));
    assert!(!shows(cx, "Game key"), "Off clears the notice of the row");
}

#[gpui::test]
fn each_of_the_4_key_rows_refuses_the_key_of_another_row(cx: &mut TestAppContext) {
    let (mock, _, view, cx) = open(
        cx,
        mock_with(|c| {
            c.hotkey.long_vk = 0x79;
            c.hotkey.bookmark_vk = 0x78;
            c.audio.push_to_talk_vk = 0x56;
        }),
        "save",
    );
    let same = |other: &str| format!("{other} already uses this key, so pick a different one.");
    for (recorder, press, other) in [
        ("save-key-change", "f9", "The mark key"),
        ("long-key-recorder-change", "f9", "The mark key"),
        ("mark-key-recorder-change", "f8", "The save key"),
        ("mark-key-recorder-change", "f10", "The long key"),
        // Push to talk clashes on its main key, whatever the modifiers.
        ("mark-key-recorder-change", "ctrl-v", "Push to talk"),
    ] {
        click(cx, recorder);
        keys(cx, press);
        assert!(shows(cx, "Same key"), "{recorder} {press}");
        assert_eq!(tip(cx, "Same key"), same(other), "{recorder} {press}");
    }
    let hotkey = config(cx, &mock).hotkey;
    assert_eq!(
        (hotkey.save_vk, hotkey.long_vk, hotkey.bookmark_vk),
        (VK_F8, 0x79, 0x78),
        "a refused key changed a row"
    );
    go(cx, &view, Route::settings(Some("audio")));
    click(cx, "talk-key-change");
    keys(cx, "shift-f9");
    assert_eq!(tip(cx, "Same key"), same("The mark key"));
    assert_eq!(config(cx, &mock).audio.push_to_talk_vk, 0x56);
}

/// Count the draws of the section `name` of type `S` for 10 status changes that it does not
/// show (the buffer restarts, a press and a release of push to talk), then for 1 that it shows
/// (the recorder stops).
fn status_draws<S: 'static>(cx: &mut TestAppContext, slug: &str, name: &str) -> (u32, u32) {
    let (_, model, view, cx) = open(cx, MockBackend::new(), slug);
    let section = section_of::<S>(cx, &view, name).expect("the section");
    let notifies = Rc::new(Cell::new(0u32));
    let count = Rc::clone(&notifies);
    let _observer = cx.update(|_, cx| cx.observe(&section, move |_, _| count.set(count.get() + 1)));
    for restarts in 1..=10 {
        let mut status = fn8_ui::backend::sample_status();
        status.buffer_restarts = restarts;
        status.mic_held = restarts % 2 == 1;
        send_status(cx, &model, status);
    }
    let hidden = notifies.get();
    cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.handle_event(AppEvent::Ui(UiEvent::Status { status: None }), cx)
        })
    });
    cx.run_until_parked();
    (hidden, notifies.get() - hidden)
}

#[gpui::test]
fn games_highlights_and_app_draw_only_for_the_status_values_that_they_show(
    cx: &mut TestAppContext,
) {
    let draws = [
        ("Games", status_draws::<GamesSection>(cx, "games", "Games")),
        (
            "Highlights",
            status_draws::<HighlightsSection>(cx, "highlights", "Highlights"),
        ),
        ("App", status_draws::<AppSection>(cx, "app", "App")),
    ];
    let faults: Vec<String> = draws
        .iter()
        .filter(|(_, (hidden, shown))| *hidden > 0 || *shown == 0)
        .map(|(name, (hidden, shown))| {
            format!("{name}: {hidden} draws for 10 values that it does not show, {shown} for 1 that it shows")
        })
        .collect();
    assert!(faults.is_empty(), "{faults:#?}");
}

/// The data item of Settings in the status bar is `fn8 <version>` of `app_info` (`version.json`
/// of an installed app; a test build has none, so the version of the development build).
#[gpui::test]
fn the_status_bar_shows_the_version_of_app_info(cx: &mut TestAppContext) {
    let (_, model, _, cx) = open(cx, MockBackend::new(), "clip");
    let data = cx.update(|_, cx| {
        model
            .read(cx)
            .screen_data(cx)
            .data
            .get(&ScreenId::Settings)
            .cloned()
    });
    assert_eq!(
        data.as_deref(),
        Some(format!("fn8 {}", fn8_ui::DEV_VERSION).as_str())
    );
}

// ---------- The map of the keys ----------

#[test]
fn the_key_map_has_each_key_of_the_svelte_map() {
    for n in 1..=24u16 {
        assert_eq!(key_vk(&format!("f{n}")), Some((0x6F + n, 0)), "F{n}");
    }
    assert_eq!(key_vk("f0"), None);
    assert_eq!(key_vk("f25"), None);
    assert_eq!(key_vk("f65535"), None, "no overflow");
    for c in 'a'..='z' {
        assert_eq!(
            key_vk(&c.to_string()),
            Some((u16::from(c.to_ascii_uppercase() as u8), 0)),
            "{c}"
        );
    }
    for c in '0'..='9' {
        assert_eq!(key_vk(&c.to_string()), Some((u16::from(c as u8), 0)), "{c}");
    }
    // Shift and a digit: GPUI gives the shifted character of a US layout.
    assert_eq!(key_vk("!"), Some((0x31, MOD_SHIFT)));
    assert_eq!(key_vk(")"), Some((0x30, MOD_SHIFT)));
    assert_eq!(key_vk("insert"), Some((0x2D, 0)));
    assert_eq!(key_vk("delete"), Some((0x2E, 0)));
    for ignored in [
        "up",
        "home",
        "backspace",
        "/",
        ",",
        "shift",
        "escape",
        "enter",
    ] {
        assert_eq!(key_vk(ignored), None, "{ignored}");
    }
    assert_eq!(reserved_key_name("enter"), Some("Enter"));
    assert_eq!(reserved_key_name("space"), Some("Space"));
    assert_eq!(reserved_key_name("tab"), Some("Tab"));
    assert_eq!(reserved_key_name("f8"), None);
    assert_eq!(
        mouse_button_vk(MouseButton::Navigate(NavigationDirection::Back)),
        Some(VK_XBUTTON1)
    );
    assert_eq!(
        mouse_button_vk(MouseButton::Navigate(NavigationDirection::Forward)),
        Some(VK_XBUTTON2)
    );
    assert_eq!(mouse_button_vk(MouseButton::Left), None);
    assert_eq!(mouse_button_vk(MouseButton::Right), None);
    let all = Modifiers {
        control: true,
        alt: true,
        shift: true,
        platform: true,
        function: false,
    };
    assert_eq!(mods_of(&all), MOD_CTRL | MOD_ALT | MOD_SHIFT | MOD_WIN);
    assert_eq!(mods_of(&Modifiers::none()), 0);
    assert_eq!(KeyChord::new(VK_F8, MOD_CTRL).label(), "Ctrl+F8");
}

// ---------- The pictures (GPU) ----------

/// A step of the picture run: its name and what it changes in the window.
type Step = (&'static str, fn(&GpuApp, &mut gpui::Window, &mut gpui::App));

/// The window of a picture run: the view, the model and the fake mic meter.
struct GpuApp {
    view: Entity<AppView>,
    model: Entity<AppModel>,
    meter: Meter,
}

impl GpuApp {
    fn go(&self, route: Route, window: &mut gpui::Window, cx: &mut gpui::App) {
        self.view
            .update(cx, |app, cx| app.navigate(route, window, cx));
    }

    fn config(&self, cx: &mut gpui::App, change: impl FnOnce(&mut Config)) {
        self.model.update(cx, |m, cx| m.update_config(change, cx));
    }
}

/// The states of the pictures, in order (each step keeps what the steps before it changed).
const STEPS: [Step; 13] = [
    ("clip", |app, window, cx| {
        app.go(Route::settings(Some("clip")), window, cx)
    }),
    ("clip-advanced", |app, _, cx| {
        app.config(cx, |c| c.advanced.enabled = true)
    }),
    ("audio-reconnecting", |app, window, cx| {
        app.go(Route::settings(Some("audio")), window, cx)
    }),
    ("audio-live", |app, _, _| {
        app.meter.send(MicHealth::Open, -9)
    }),
    ("audio-loud", |app, _, _| {
        app.meter.send(MicHealth::Open, -1)
    }),
    ("audio-muted", |app, _, _| {
        app.meter.send(MicHealth::Muted, -60)
    }),
    ("audio-cannot-open", |app, _, _| {
        app.meter.send(MicHealth::Failed, -60)
    }),
    ("audio-balance", |app, _, cx| {
        app.meter.send(MicHealth::Open, -20);
        app.config(cx, |c| c.audio.balance = true)
    }),
    ("audio-held", |app, _, cx| {
        app.config(cx, |c| c.audio.push_to_talk_vk = 0x56);
        let mut status = fn8_ui::backend::sample_status();
        status.mic_held = true;
        app.model.update(cx, |m, cx| {
            m.handle_event(
                AppEvent::Ui(UiEvent::Status {
                    status: Some(status),
                }),
                cx,
            )
        });
    }),
    ("audio-off", |app, _, cx| {
        app.config(cx, |c| c.audio.microphone = false)
    }),
    ("save", |app, window, cx| {
        app.go(Route::settings(Some("save")), window, cx)
    }),
    // The row `Mark key` with a key: `Off` and `Test` show (WP-GP19, spec section 26.1).
    ("save-mark", |app, _, cx| {
        app.config(cx, |c| {
            c.hotkey.bookmark_vk = 0x78;
            c.hotkey.bookmark_mods = MOD_CTRL;
        })
    }),
    ("save-listening", |app, window, cx| {
        app.go(
            Route::Settings {
                section: Some("save".into()),
                test: false,
                change: true,
            },
            window,
            cx,
        )
    }),
];

/// The options of a hidden window: no show, no focus, no caption.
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

/// Draw 16 frames 16 ms apart (256 ms, longer than the motion of a switch, 150 ms) and stop
/// after the 12th once 2 frames in a row paint the same quads, draw each view once more, then
/// read the picture back with its quads, underlines and picture areas.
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
    for frame in 0..16 {
        cx.background_executor()
            .timer(Duration::from_millis(16))
            .await;
        let quads: Vec<_> = window.update(cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            window.painted_quads().iter().map(|q| q.bounds).collect()
        })?;
        if frame >= 12 && last.as_ref() == Some(&quads) {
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

/// Each step in 1 hidden window of `width` x `height` with the theme `dark`; `only`: the
/// steps to draw (`None`: all).
async fn shoot(
    width: u32,
    height: u32,
    dark: bool,
    only: Option<&[&str]>,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<Vec<String>> {
    use fn8_app::shot;
    let theme_name = if dark { "dark" } else { "light" };
    cx.update(|cx| fn8_app::theme::Theme::set(dark, cx));
    let starts = Arc::new(AtomicUsize::new(0));
    let stops = Arc::new(AtomicUsize::new(0));
    let emit: Emit = Arc::new(Mutex::new(None));
    let (count, dropped, slot) = (Arc::clone(&starts), Arc::clone(&stops), Arc::clone(&emit));
    let backend = Arc::new(common::themed_mock(dark));
    let app = AppState::with_mic(backend, None, move |send| {
        *slot.lock().expect("the sender") = Some(send);
        MicWatch::new(Box::new(move |_, _| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(FakeRun(Arc::clone(&dropped))) as Box<dyn MeterRun>)
        }))
    });
    let model = cx.update(|cx| cx.new(|cx| AppModel::new(app, Startup::Quiet, cx)));
    let view_model = model.clone();
    let window: gpui::WindowHandle<AppView> = cx
        .update(|cx| {
            cx.open_window(hidden(width, height), move |window, cx| {
                cx.new(|cx| AppView::new(view_model, Route::Library, false, window, cx))
            })
        })
        .await?;
    let any: gpui::AnyWindowHandle = window.into();
    fn8_app::shell::size_hidden_windows(width, height);
    for _ in 0..100 {
        let ready = window.update(cx, |view, _, cx| view.model().read(cx).config(cx).is_some())?;
        if ready {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(30))
            .await;
    }
    let view = window.update(cx, |_, _, cx| cx.entity())?;
    let app = GpuApp {
        view,
        model,
        meter: Meter {
            starts,
            stops,
            emit,
        },
    };
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui");
    std::fs::create_dir_all(&out)?;
    let mut failures = Vec::new();
    for (name, step) in STEPS {
        any.update(cx, |_, window, cx| step(&app, window, cx))?;
        if only.is_some_and(|only| !only.contains(&name)) {
            continue;
        }
        let (image, quads, underlines, areas) = settled(any, cx).await?;
        let picture = format!("gp9-{name}-{width}x{height}-{theme_name}");
        image.save(out.join(format!("{picture}.png")))?;
        let found: Vec<String> =
            shot::hue_failures(image.as_raw(), image.width(), image.height(), &areas)
                .into_iter()
                .chain(shot::picture_failures(image.as_raw()))
                .chain(shot::scene_failures_in(&quads, &underlines, &areas))
                .map(|failure| format!("{picture}: {failure}"))
                .collect();
        println!("{picture}: {} quads, {} failures", quads.len(), found.len());
        failures.extend(found);
    }
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(failures)
}

/// The pictures of WP-GP9 in hidden windows on the GPU, under 60 s: each state of
/// [`STEPS`] dark and light at 1280 x 800, or `clip-advanced` dark at 2560 x 1440 with
/// `FN8_GP9_GPU_SIZE=2560`. The files go to `scratch/gpui/gp9-<state>-<size>-<theme>.png`.
///
/// `scripts/low.cmd cargo test -p fn8-app --test screens -- --ignored gpu_gp9`
#[test]
#[ignore]
fn gpu_gp9_settings_pictures() {
    let large = std::env::var("FN8_GP9_GPU_SIZE").is_ok_and(|size| size == "2560");
    let failures = Arc::new(Mutex::new(Vec::<String>::new()));
    let found = Arc::clone(&failures);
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
                let runs: Vec<(u32, u32, bool, Option<&[&str]>)> = if large {
                    vec![(2560, 1440, true, Some(&["clip-advanced"]))]
                } else {
                    vec![(1280, 800, true, None), (1280, 800, false, None)]
                };
                let mut all = Vec::new();
                for (width, height, dark, only) in runs {
                    match shoot(width, height, dark, only, cx).await {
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
