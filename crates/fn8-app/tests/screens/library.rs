//! The tests of the Library (WP-GP5) on the test platform of GPUI: no GPU, no window on the
//! screen. Each app comes from `model::quiet_app` with the mock backend.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use fn8_app::model::AppModel;
use fn8_app::screens::library::{CardPlayer, LibraryView, keys_of};
use fn8_app::shell::{AppView, Route, ScreenId};
use fn8_ui::{
    AppEvent, Backend, ClipFilter, ClipList, EditedVersion, ExportOutput, ExportState,
    ExportTarget, FileFacts, HighlightsUsage, JobKind, LibraryClip, MockBackend, QueuedExport,
    UiEvent,
};
use gpui::{
    AppContext as _, Entity, IntoElement as _, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement as _, Point, ScrollDelta, ScrollEvent, ScrollSource, Styled as _,
    TestAppContext, TouchPhase, VisualTestContext, WindowVisibility, point, px, size,
};

use crate::common;

/// The Library view of the window `view`.
fn library(cx: &mut VisualTestContext, view: &Entity<AppView>) -> Entity<LibraryView> {
    view.read_with(cx, |view, _| view.screen_view(ScreenId::Library).cloned())
        .expect("the library")
        .downcast::<LibraryView>()
        .expect("a library view")
}

/// The window of the app on the Library with `mock`.
fn open(
    cx: &mut TestAppContext,
    mock: Arc<MockBackend>,
) -> (
    Arc<MockBackend>,
    Entity<AppModel>,
    Entity<AppView>,
    Entity<LibraryView>,
    &mut VisualTestContext,
) {
    let (mock, model, view, cx) = common::app_on(cx, mock, Route::Library, false);
    cx.run_until_parked();
    let library = library(cx, &view);
    (mock, model, view, library, cx)
}

/// The clips of the list Clips of the mock, newest first.
fn mock_clips(mock: &MockBackend) -> Vec<LibraryClip> {
    mock.list_clips(&ClipFilter {
        list: Some(ClipList::Clips),
        ..ClipFilter::default()
    })
    .expect("the mock clips")
}

/// The number of the last frame that the window drew (`tests/model.rs`).
fn frame_number(cx: &mut VisualTestContext) -> u64 {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let tree: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    tree["frame"]["frame_number"]
        .as_u64()
        .expect("a frame number")
}

/// The labels of the nodes of `role` in the tree.
fn labels(cx: &mut VisualTestContext, role: &str) -> Vec<String> {
    let tree: serde_json::Value = serde_json::from_str(&common::tree(cx)).expect("JSON");
    tree["nodes"]
        .as_object()
        .into_iter()
        .flat_map(|nodes| nodes.values())
        .filter(|node| node["aria"]["role"].as_str() == Some(role))
        .filter_map(|node| node["aria"]["label"].as_str().map(str::to_owned))
        .collect()
}

/// The names of the cards that the grid built in the last frame.
fn cards(cx: &mut VisualTestContext) -> Vec<String> {
    labels(cx, "ListBoxOption")
        .into_iter()
        .filter(|label| label.contains(" seconds, "))
        .collect()
}

/// Focus the card of `path`.
fn focus(cx: &mut VisualTestContext, library: &Entity<LibraryView>, path: &Path) {
    let path = path.to_path_buf();
    library.update_in(cx, |library, window, cx| {
        library.focus_card(Some(path), window, cx)
    });
    cx.run_until_parked();
}

/// The text of the open snackbar.
fn snack(cx: &mut VisualTestContext, model: &Entity<AppModel>) -> Option<String> {
    model.read_with(cx, |model, cx| {
        model.snack(cx).map(|snack| snack.text.to_string())
    })
}

/// `count` clips of the list Clips: a copy of `base` each 10 min, newest first.
fn many_clips(base: &LibraryClip, count: usize) -> Vec<LibraryClip> {
    (0..count)
        .map(|index| {
            let mut clip = base.clone();
            clip.meta.path = PathBuf::from(format!(
                r"C:\Users\Sam\Videos\fn8\Valorant\clip {index}.mp4"
            ));
            clip.meta.created_unix_ms -= index as i64 * 600_000;
            clip.meta.title = Some(format!("Round {index}"));
            clip
        })
        .collect()
}

/// Show `clips` in the grid as the answer of a read (`LibraryView::apply`).
fn show(
    cx: &mut VisualTestContext,
    library: &Entity<LibraryView>,
    mock: &MockBackend,
    clips: Vec<LibraryClip>,
) {
    let storage = mock.storage_usage().expect("the storage");
    library.update_in(cx, |library, window, cx| {
        library.apply(
            clips.clone(),
            clips,
            None,
            storage,
            ClipList::Clips,
            Vec::new(),
            window,
            cx,
        )
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_grid_shows_each_clip_as_a_card_with_its_day_headers(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    let shown = library.read_with(cx, |library, _| library.shown().len());
    assert_eq!(shown, clips.len(), "a card for each clip of the list Clips");
    let built = cards(cx);
    assert!(!built.is_empty(), "the grid built cards");
    assert!(
        built[0].starts_with("Clutch 1v3 on Ascent, Valorant, 30 seconds, "),
        "the name of a card: {}",
        built[0]
    );
    let sections = library.read_with(cx, |library, _| library.sections().to_vec());
    assert!(sections.len() >= 2, "a header for each day: {sections:?}");
    assert!(sections.iter().all(|section| section.label.is_some()));
    assert_eq!(
        sections.iter().map(|section| section.count).sum::<usize>(),
        clips.len()
    );
    assert!(
        labels(cx, "Heading").len() >= 2,
        "the day headers are drawn"
    );
}

#[gpui::test]
fn five_hundred_clips_build_only_the_rows_in_view_and_an_idle_scroll_draws_nothing(
    cx: &mut TestAppContext,
) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let base = mock_clips(&mock).remove(0);
    show(cx, &library, &mock, many_clips(&base, 500));
    assert_eq!(
        library.read_with(cx, |library, _| library.shown().len()),
        500
    );
    let built = cards(cx).len();
    let in_view = library.read_with(cx, |library, _| library.grid().visible_cards());
    assert!(built > 0 && built < 100, "{built} cards of 500 built");
    assert_eq!(built, in_view, "the grid builds the cards in view only");
    let first = cards(cx);
    // A scroll of the wheel over the grid.
    let at = common::center(cx, "grid");
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-3000.0))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    cx.run_until_parked();
    let after = cards(cx);
    assert!(after.len() < 100, "{} cards after the scroll", after.len());
    assert_ne!(after, first, "other cards show after the scroll");
    // No more input: the window draws nothing.
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    let before = frame_number(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(frame_number(cx), before, "an idle Library drew frames");
}

#[gpui::test]
fn the_library_draws_no_frame_while_nothing_changes(cx: &mut TestAppContext) {
    let (_, model, _, _, cx) = open(cx, Arc::new(MockBackend::new()));
    // Motion is on, as for the owner.
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    let before = frame_number(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(
        frame_number(cx),
        before,
        "an idle Library drew frames in 10 s"
    );
    // The count sees a frame: a change of the model draws.
    cx.update(|_, cx| model.update(cx, |model, cx| model.toggle_keys(cx)));
    cx.run_until_parked();
    assert!(frame_number(cx) > before, "a change draws");
}

#[gpui::test]
fn a_thumbnail_that_arrives_later_shows_on_its_card(cx: &mut TestAppContext) {
    let (mock, model, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let first = mock_clips(&mock).remove(0);
    let folder = std::env::temp_dir().join(format!("fn8-library-thumb-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the temp folder");
    let file = folder.join("thumb.png");
    image::RgbaImage::from_pixel(16, 9, image::Rgba([80, 80, 80, 255]))
        .save(&file)
        .expect("a picture");
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let before = frame_number(cx);
    let cache = library.read_with(cx, |library, _| library.thumb_cache().clone());
    let held = cache.read_with(cx, |cache, _| cache.len());
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(
                AppEvent::Ui(UiEvent::ThumbReady {
                    path: first.path.clone(),
                    thumb: file.clone(),
                }),
                cx,
            )
        })
    });
    cx.run_until_parked();
    let thumb = library.read_with(cx, |library, _| library.shown()[0].thumb.clone());
    std::fs::remove_dir_all(&folder).ok();
    assert_eq!(thumb, Some(file), "the card has the new picture");
    assert!(
        frame_number(cx) > before,
        "the card drew with no other input"
    );
    assert_eq!(
        cache.read_with(cx, |cache, _| cache.len()),
        held + 1,
        "the picture is in the cache of the screen"
    );
}

/// The sample video of the repository: the mock clips have no video file.
fn sample_video() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/mock-public/sample.webm")
}

/// A folder of this test with `names` as copies of the sample video (each its own clip file).
fn sample_copies(test: &str, names: &[&str]) -> (PathBuf, Vec<PathBuf>) {
    let folder = std::env::temp_dir().join(format!("fn8-library-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the temp folder");
    let files = names
        .iter()
        .map(|name| {
            let file = folder.join(name);
            std::fs::copy(sample_video(), &file).expect("a copy of the sample");
            file
        })
        .collect();
    (folder, files)
}

/// The window may play a preview: motion on (as for the owner) and the window in focus.
fn allow_preview(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        cx.set_reduce_motion(false);
        window.activate_window();
    });
    cx.run_until_parked();
}

/// The pointer rests on the card `card` for the delay of the preview.
fn rest_on(cx: &mut VisualTestContext, card: &'static str) {
    let at = common::center(cx, card);
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(
        fn8_view::card_preview::PREVIEW_DELAY_MS,
    ));
    cx.run_until_parked();
}

/// The player of the preview that plays now.
fn playing(
    cx: &mut VisualTestContext,
    library: &Entity<LibraryView>,
) -> Option<Entity<CardPlayer>> {
    library.read_with(cx, |library, _| library.preview_player().cloned())
}

/// Wait (real time: the decoder is a thread of its own) until `player` drew a picture.
fn wait_for_picture(cx: &mut VisualTestContext, player: &Entity<CardPlayer>) {
    for _ in 0..300 {
        if player.read_with(cx, |player, _| player.pictures()) > 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    panic!("the preview drew no picture");
}

/// A player that stopped: its clip is closed, each of its pictures left the atlas, and it
/// decodes and draws no more frame (real time and frames of the window go on).
fn assert_stopped(cx: &mut VisualTestContext, player: &Entity<CardPlayer>, after: &str) {
    let (open, pictures, decoded, frames) = player.read_with(cx, |player, _| {
        (
            player.is_open(),
            player.pictures(),
            player.decoded(),
            player.frames(),
        )
    });
    assert!(!open, "{after}: the player still has its clip open");
    assert_eq!(
        pictures, 0,
        "{after}: pictures of the preview stay on the GPU"
    );
    std::thread::sleep(Duration::from_millis(60));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (decoded_now, frames_now) =
        player.read_with(cx, |player, _| (player.decoded(), player.frames()));
    assert_eq!(
        decoded_now, decoded,
        "{after}: frames decoded after the stop"
    );
    assert_eq!(frames_now, frames, "{after}: frames drawn after the stop");
}

/// The first 2 clips of the mock play `files`, with no thumbnail; the grid shows them.
fn show_playable(
    cx: &mut VisualTestContext,
    library: &Entity<LibraryView>,
    mock: &MockBackend,
    files: &[PathBuf],
) -> Vec<LibraryClip> {
    let mut clips = mock_clips(mock);
    for (clip, file) in clips.iter_mut().zip(files) {
        clip.meta.path = file.clone();
        clip.thumb = None;
    }
    show(cx, library, mock, clips.clone());
    clips
}

#[gpui::test]
fn the_preview_waits_400_ms_plays_1_card_and_its_pictures_leave_the_gpu(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let (folder, files) = sample_copies("preview", &["a.webm", "b.webm"]);
    show_playable(cx, &library, &mock, &files);
    allow_preview(cx);
    // 1. No preview before the delay, then 1 player of the card under the pointer.
    let at = common::center(cx, "card-0");
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(250));
    cx.run_until_parked();
    assert!(
        playing(cx, &library).is_none(),
        "a preview before the delay"
    );
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    let first = playing(cx, &library).expect("the preview of the card plays");
    assert_eq!(
        first.read_with(cx, |player, _| player.path().to_path_buf()),
        files[0]
    );
    wait_for_picture(cx, &first);
    // 2. Another card: the first stops at once, the second plays after the delay.
    let at = common::center(cx, "card-1");
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
    assert!(playing(cx, &library).is_none(), "2 previews at once");
    assert_stopped(cx, &first, "a move to another card");
    cx.executor().advance_clock(Duration::from_millis(
        fn8_view::card_preview::PREVIEW_DELAY_MS,
    ));
    cx.run_until_parked();
    let second = playing(cx, &library).expect("the second card plays");
    assert_eq!(
        second.read_with(cx, |player, _| player.path().to_path_buf()),
        files[1]
    );
    wait_for_picture(cx, &second);
    // 3. The pointer leaves the grid: no preview stays and none comes back.
    let away = common::center(cx, "games");
    cx.simulate_mouse_move(away, None, Modifiers::none());
    cx.run_until_parked();
    assert_stopped(cx, &second, "the leave of the grid");
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    assert!(playing(cx, &library).is_none(), "a preview came back");
    std::fs::remove_dir_all(&folder).ok();
}

#[gpui::test]
fn a_blur_a_hidden_window_motion_off_and_preview_off_stop_the_preview(cx: &mut TestAppContext) {
    let (mock, model, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let (folder, files) = sample_copies("blur", &["a.webm"]);
    show_playable(cx, &library, &mock, &files);
    allow_preview(cx);
    let away = common::center(cx, "games");
    // The window loses the focus.
    rest_on(cx, "card-0");
    let player = playing(cx, &library).expect("the preview plays");
    cx.deactivate_window();
    cx.run_until_parked();
    assert!(playing(cx, &library).is_none());
    assert_stopped(cx, &player, "a blur");
    // The window hides (minimized, the tray) and keeps the focus.
    allow_preview(cx);
    cx.simulate_mouse_move(away, None, Modifiers::none());
    rest_on(cx, "card-0");
    let player = playing(cx, &library).expect("the preview plays again");
    cx.simulate_visibility_change(WindowVisibility::Hidden);
    cx.run_until_parked();
    assert!(playing(cx, &library).is_none());
    assert_stopped(cx, &player, "a hidden window");
    cx.simulate_visibility_change(WindowVisibility::Visible);
    // Motion off, then `Preview` off: the preview stops, and no hover starts one.
    for change in [
        (|config: &mut fn8_types::config::Config| config.ui.motion = false)
            as fn(&mut fn8_types::config::Config),
        |config| config.ui.preview = false,
    ] {
        cx.update(|_, cx| {
            model.update(cx, |model, cx| {
                model.update_config(
                    |config| {
                        config.ui.motion = true;
                        config.ui.preview = true;
                    },
                    cx,
                )
            })
        });
        allow_preview(cx);
        cx.simulate_mouse_move(away, None, Modifiers::none());
        rest_on(cx, "card-0");
        let player = playing(cx, &library).expect("the preview plays");
        cx.update(|_, cx| model.update(cx, |model, cx| model.update_config(change, cx)));
        cx.run_until_parked();
        assert!(playing(cx, &library).is_none());
        assert_stopped(cx, &player, "motion or Preview off");
        cx.simulate_mouse_move(away, None, Modifiers::none());
        rest_on(cx, "card-0");
        assert!(playing(cx, &library).is_none(), "a hover started a preview");
    }
    std::fs::remove_dir_all(&folder).ok();
}

#[gpui::test]
fn a_preview_ends_when_its_card_scrolls_away_also_in_its_delay(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let (folder, files) = sample_copies("scroll", &["a.webm"]);
    let base = mock_clips(&mock).remove(0);
    let mut clips = many_clips(&base, 500);
    clips[0].meta.path = files[0].clone();
    show(cx, &library, &mock, clips);
    allow_preview(cx);
    let wheel = |cx: &mut VisualTestContext, dy: f32| {
        let at = common::center(cx, "grid");
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        });
    };
    rest_on(cx, "card-0");
    let player = playing(cx, &library).expect("the preview plays");
    wait_for_picture(cx, &player);
    // The wheel takes the card out of view: its preview ends in that frame (no other input,
    // no other frame).
    wheel(cx, -3000.0);
    cx.run_until_parked();
    assert!(
        playing(cx, &library).is_none(),
        "the card out of view still plays"
    );
    assert!(
        !player.read_with(cx, |player, _| player.is_open()),
        "the player of the card out of view still has its clip open"
    );
    // Back at the top, the pointer rests on the card, and the wheel takes the card away in the
    // delay: no preview starts.
    wheel(cx, 3000.0);
    cx.run_until_parked();
    let at = common::center(cx, "card-0");
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(200));
    wheel(cx, -3000.0);
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert!(
        playing(cx, &library).is_none(),
        "a card out of view started its preview"
    );
    std::fs::remove_dir_all(&folder).ok();
}

#[gpui::test]
fn the_leave_of_the_library_stops_its_preview_and_a_hidden_library_starts_none(
    cx: &mut TestAppContext,
) {
    let (mock, _, view, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let (folder, files) = sample_copies("leave", &["a.webm", "b.webm"]);
    show_playable(cx, &library, &mock, &files);
    allow_preview(cx);
    rest_on(cx, "card-0");
    let player = playing(cx, &library).expect("the preview plays");
    let second = common::center(cx, "card-1");
    // Settings opens; then, before the next frame, the pointer moves onto the place of card 1
    // (the window still has the hitboxes of the Library).
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.navigate(Route::settings(None), window, cx)
        });
        window.defer(cx, move |window, cx| {
            window.dispatch_event(
                gpui::PlatformInput::MouseMove(MouseMoveEvent {
                    position: second,
                    pressed_button: None,
                    modifiers: Modifiers::none(),
                }),
                cx,
            );
        });
    });
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    assert!(
        playing(cx, &library).is_none(),
        "a hidden Library plays a preview"
    );
    assert_stopped(cx, &player, "the leave of the Library");
    std::fs::remove_dir_all(&folder).ok();
}

#[gpui::test]
fn a_stopped_player_draws_and_decodes_nothing_when_its_element_paints(cx: &mut TestAppContext) {
    let player = cx.update(|cx| {
        CardPlayer::open(
            Path::new("card.mp4"),
            &sample_video(),
            "card.mp4|1".to_owned(),
            (320, 180),
            cx,
        )
        .expect("the sample plays")
    });
    let drawn = player.clone();
    let cx = common::open(cx, move |window, _| {
        let view = window.current_view();
        gpui::div()
            .size(px(320.0))
            .child(fn8_app::screens::library::preview_video(&drawn, view))
            .into_any_element()
    });
    wait_for_picture(cx, &player);
    cx.update(|window, cx| player.update(cx, |player, cx| player.stop(window, cx)));
    // The element stays in the window and paints again: the stopped player starts no loop.
    assert_stopped(cx, &player, "a stop with the element in the window");
}

#[gpui::test]
fn the_preview_follows_the_file_version_of_its_clip(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let (folder, files) = sample_copies("version", &["a.webm", "a.edit.webm"]);
    let mut clips = show_playable(cx, &library, &mock, &files[..1]);
    allow_preview(cx);
    rest_on(cx, "card-0");
    let first = playing(cx, &library).expect("the preview plays");
    // An export ends during the hover: the clip has an edited version in a new file.
    clips[0].edited = Some(EditedVersion {
        path: files[1].clone(),
        up_to_date: true,
        original: FileFacts::of(&clips[0].meta),
        target: Some(ExportTarget::Fit20Mb),
    });
    clips[0].meta.bytes += 1;
    show(cx, &library, &mock, clips);
    let now = playing(cx, &library).expect("the preview plays the new file");
    assert!(
        now.read_with(cx, |player, _| player.version().contains("a.edit.webm")),
        "the preview plays the edited version"
    );
    assert!(
        !first.read_with(cx, |player, _| player.is_open()),
        "the old file stays open"
    );
    std::fs::remove_dir_all(&folder).ok();
}

#[gpui::test]
fn a_card_with_no_thumbnail_shows_its_frame_at_1_s_or_broken(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let (folder, files) = sample_copies("still", &["a.webm"]);
    let garbage = folder.join("garbage.mp4");
    std::fs::write(&garbage, b"not a video").expect("a file that does not play");
    let clips = show_playable(cx, &library, &mock, &[files[0].clone(), garbage]);
    // The frames load on the background executor and in real time.
    for _ in 0..300 {
        if library.read_with(cx, |library, _| library.still(&clips[0]).is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert!(
        library.read_with(cx, |library, _| library.still(&clips[0]).is_some()),
        "the card of a clip with no thumbnail shows the frame at 1 s"
    );
    // A file that does not play: `Broken` with no hover. The clips of the mock have no file:
    // no mark in a quiet model.
    let names = cards(cx);
    let broken: Vec<&String> = names
        .iter()
        .filter(|name| name.ends_with("broken, the file is missing or does not play"))
        .collect();
    assert_eq!(broken.len(), 1, "1 card is Broken: {names:?}");
    assert!(broken[0].starts_with(clips[1].title.as_deref().unwrap_or(&clips[1].game)));
    std::fs::remove_dir_all(&folder).ok();
}

#[gpui::test]
fn a_card_whose_video_does_not_play_shows_broken_after_the_hover(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    // The preview plays only with motion on (as for the owner) and the window in focus.
    cx.update(|window, cx| {
        cx.set_reduce_motion(false);
        window.activate_window();
    });
    cx.run_until_parked();
    let first = mock_clips(&mock).remove(0);
    let at = common::center(cx, "card-0");
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert!(
        library.read_with(cx, |library, _| library.preview_player().is_none()),
        "a clip with no file plays no preview"
    );
    let marks = labels(cx, "Status");
    assert!(
        marks
            .iter()
            .any(|label| label == "broken, the file is missing or does not play"),
        "the mark Broken: {marks:?}"
    );
    let names = cards(cx);
    assert!(
        names.iter().any(
            |name| name.starts_with(first.title.as_deref().unwrap_or_default())
                && name.ends_with("broken, the file is missing or does not play")
        ),
        "the card names its mark: {names:?}"
    );
}

#[gpui::test]
fn the_return_from_the_editor_focuses_the_card_of_that_clip_also_out_of_view(
    cx: &mut TestAppContext,
) {
    let (mock, model, view, library, cx) = open(cx, Arc::new(MockBackend::new()));
    cx.simulate_resize(size(px(900.0), px(420.0)));
    cx.run_until_parked();
    let clips = mock_clips(&mock);
    let last = clips.last().expect("a clip").clone();
    assert!(
        !cards(cx)
            .iter()
            .any(|name| name.starts_with(last.title.as_deref().unwrap_or(&last.game))),
        "the last card is out of view first"
    );
    let order: Vec<PathBuf> = clips.iter().map(|clip| clip.path.clone()).collect();
    let path = last.path.clone();
    cx.update(|window, cx| {
        model.update(cx, |model, cx| model.open_clip_from_list(&path, order, cx));
        view.update(cx, |view, cx| {
            view.navigate(Route::Editor { path: path.clone() }, window, cx)
        });
    });
    cx.run_until_parked();
    cx.update(|window, cx| view.update(cx, |view, cx| view.navigate(Route::Library, window, cx)));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let name = common::focused_name(cx).expect("a focused card");
    assert!(
        name.starts_with(last.title.as_deref().unwrap_or(&last.game)),
        "the card of the clip has the focus: {name}"
    );
    let focus_path = model.read_with(cx, |model, cx| model.library(cx).focus_path.clone());
    assert_eq!(focus_path, Some(last.path.clone()));
    let _ = library;
}

#[gpui::test]
fn the_arrows_space_ctrl_a_and_esc_move_and_select(cx: &mut TestAppContext) {
    let (mock, model, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[0].path);
    common::keys(cx, "right");
    let name = common::focused_name(cx).expect("a focused card");
    assert!(
        name.starts_with("Valorant, 30 seconds"),
        "the next card: {name}"
    );
    common::keys(cx, "space");
    assert_eq!(
        library.read_with(cx, |library, _| library.selection().len()),
        1
    );
    let mode = model.read_with(cx, |model, cx| {
        model.screen_data(cx).modes.get(&ScreenId::Library).cloned()
    });
    assert_eq!(
        mode.as_deref(),
        Some("Select"),
        "the status bar shows SELECT"
    );
    assert!(
        common::tree(cx).contains("\"Selected clips\""),
        "the selection toolbar"
    );
    common::keys(cx, "shift-right");
    assert_eq!(
        library.read_with(cx, |library, _| library.selection().len()),
        2,
        "Shift+Right selects the range"
    );
    common::keys(cx, "ctrl-a");
    assert_eq!(
        library.read_with(cx, |library, _| library.selection().len()),
        clips.len(),
        "Ctrl+A selects each card"
    );
    common::keys(cx, "escape");
    assert!(library.read_with(cx, |library, _| library.selection().is_empty()));
}

#[gpui::test]
fn del_deletes_and_ctrl_z_brings_the_clip_back(cx: &mut TestAppContext) {
    let (mock, model, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[0].path);
    common::keys(cx, "delete");
    assert_eq!(mock_clips(&mock).len(), clips.len() - 1, "the clip went");
    assert_eq!(snack(cx, &model).as_deref(), Some("Deleted"));
    assert_eq!(
        library.read_with(cx, |library, _| library.shown().len()),
        clips.len() - 1
    );
    let name = common::focused_name(cx).expect("a focused card");
    assert!(
        name.starts_with("Valorant, 30 seconds"),
        "the next card has the focus: {name}"
    );
    common::keys(cx, "ctrl-z");
    assert_eq!(mock_clips(&mock).len(), clips.len(), "Undo brought it back");
    assert_eq!(
        library.read_with(cx, |library, _| library.shown().len()),
        clips.len()
    );
}

#[gpui::test]
fn undo_of_the_snackbar_brings_the_clip_back_also_from_another_screen(cx: &mut TestAppContext) {
    let (mock, model, view, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[0].path);
    common::keys(cx, "delete");
    assert_eq!(mock_clips(&mock).len(), clips.len() - 1, "the clip went");
    // The user leaves the Library inside the 8 s of the snackbar: the shell shows the
    // snackbar on each screen, and its button still restores the clip.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.navigate(Route::settings(None), window, cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(snack(cx, &model).as_deref(), Some("Deleted"));
    let undo = model
        .read_with(cx, |model, cx| {
            model.snack(cx).and_then(|snack| snack.action.clone())
        })
        .expect("the Undo button");
    cx.update(|window, cx| (undo.run)(window, cx));
    cx.run_until_parked();
    assert_eq!(mock_clips(&mock).len(), clips.len(), "Undo brought it back");
}

#[gpui::test]
fn f_favorites_the_focused_card_and_ctrl_c_copies_it(cx: &mut TestAppContext) {
    let (mock, model, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    let second = clips[1].clone();
    assert!(!second.favorite);
    focus(cx, &library, &second.path);
    common::keys(cx, "f");
    assert!(
        mock_clips(&mock)
            .iter()
            .any(|clip| clip.path == second.path && clip.favorite),
        "F made a favorite"
    );
    common::keys(cx, "ctrl-c");
    assert_eq!(mock.clipboard(), Some(vec![second.path.clone()]));
    assert_eq!(snack(cx, &model).as_deref(), Some("Copied"));
}

#[gpui::test]
fn f2_renames_the_title_and_enter_saves_it(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[1].path);
    common::keys(cx, "f2");
    assert_eq!(
        library.read_with(cx, |library, _| library.renaming().map(Path::to_path_buf)),
        Some(clips[1].path.clone())
    );
    assert_eq!(common::focused_name(cx).as_deref(), Some("Clip title"));
    cx.simulate_input("Entry frag");
    common::keys(cx, "enter");
    assert!(library.read_with(cx, |library, _| library.renaming().is_none()));
    let title = mock_clips(&mock)
        .into_iter()
        .find(|clip| clip.path == clips[1].path)
        .and_then(|clip| clip.meta.title);
    assert_eq!(title.as_deref(), Some("Entry frag"));
    let name = common::focused_name(cx).expect("the card");
    assert!(
        name.starts_with("Entry frag, Valorant"),
        "the focus is on the card: {name}"
    );
}

#[gpui::test]
fn slash_focuses_the_search_and_the_grid_follows_after_150_ms(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[0].path);
    common::keys(cx, "/");
    assert_eq!(common::focused_name(cx).as_deref(), Some("Search clips"));
    cx.simulate_input("mirage");
    cx.run_until_parked();
    assert_eq!(
        library.read_with(cx, |library, _| library.shown().len()),
        clips.len(),
        "the grid waits 150 ms"
    );
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    let shown: Vec<String> = library.read_with(cx, |library, _| {
        library
            .shown()
            .iter()
            .map(|clip| clip.title.clone().unwrap_or_default())
            .collect()
    });
    assert_eq!(shown, ["Ace on Mirage"]);
    assert!(
        common::tree(cx).contains("\"Mirage\""),
        "the found text is a part of its own"
    );
    common::keys(cx, "escape");
    cx.run_until_parked();
    assert_eq!(
        library.read_with(cx, |library, _| library.shown().len()),
        clips.len(),
        "Esc removed the text"
    );
}

#[gpui::test]
fn a_click_opens_the_editor_and_ctrl_click_selects(cx: &mut TestAppContext) {
    let (mock, _, view, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    let at = common::center(cx, "card-1");
    cx.simulate_click(at, Modifiers::control());
    cx.run_until_parked();
    assert_eq!(
        library.read_with(cx, |library, _| library.selection().len()),
        1
    );
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Library
    );
    cx.simulate_click(at, Modifiers::control());
    cx.run_until_parked();
    assert!(library.read_with(cx, |library, _| library.selection().is_empty()));
    common::click(cx, "card-1");
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Editor {
            path: clips[1].path.clone()
        }
    );
}

#[gpui::test]
fn the_more_menu_has_the_items_of_the_card(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[0].path);
    // The card, then its select box, its star and its `...` button.
    common::keys(cx, "tab tab tab");
    assert_eq!(common::focused_name(cx).as_deref(), Some("More"));
    common::keys(cx, "enter");
    let items = labels(cx, "MenuItem");
    assert_eq!(
        items,
        [
            "Copy",
            "Edit",
            "Select",
            "Unfavorite",
            "Rename",
            "Folder",
            "Delete"
        ],
        "the menu of a favorite that fits"
    );
}

#[gpui::test]
fn the_list_highlights_has_its_tabs_its_cap_meter_and_keep(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    mock.add_listed_clip();
    let (mock, model, _, library, cx) = open(cx, mock);
    assert!(
        common::tree(cx).contains("\"Highlights\""),
        "the list tabs show"
    );
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[0].path);
    common::keys(cx, "h");
    assert_eq!(
        library.read_with(cx, |library, cx| library.list(cx)),
        ClipList::Highlights
    );
    let keys = model.read_with(cx, |model, cx| {
        model.screen_data(cx).keys.get(&ScreenId::Library).cloned()
    });
    assert_eq!(
        keys,
        Some(keys_of(ClipList::Highlights, true)),
        "the keys of the list"
    );
    assert_eq!(
        common::count_nodes(cx, "ProgressIndicator", Some("Highlights")),
        1,
        "the cap meter"
    );
    let names = cards(cx);
    assert_eq!(names.len(), 1, "the 1 clip of the list: {names:?}");
    assert!(names[0].contains("3 KILLS") || names[0].to_lowercase().contains("3 kills"));
    // No click and no focus by hand: after H, K acts on the card of the focus ring.
    common::keys(cx, "k");
    assert_eq!(snack(cx, &model).as_deref(), Some("Kept"));
    assert!(
        mock.list_clips(&ClipFilter {
            list: Some(ClipList::Highlights),
            ..ClipFilter::default()
        })
        .expect("the list")
        .is_empty(),
        "the clip moved to the list Clips"
    );
}

#[gpui::test]
fn an_empty_library_shows_the_save_key_and_its_test(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    for clip in mock_clips(&mock) {
        mock.delete_clip(&clip.path).expect("a delete");
    }
    let (_, _, view, _, cx) = open(cx, mock);
    let tree = common::tree(cx);
    assert!(tree.contains("\"No clips yet\""), "the empty list");
    assert!(tree.contains("\"Help: No clips yet\""), "its help");
    common::click(cx, "test-key");
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Settings {
            section: Some("save".into()),
            test: true,
            change: false,
        }
    );
}

#[gpui::test]
fn a_drag_of_a_card_starts_the_drag_of_the_model_and_opens_no_editor(cx: &mut TestAppContext) {
    let (_, model, view, _, cx) = open(cx, Arc::new(MockBackend::new()));
    let at: Point<gpui::Pixels> = common::center(cx, "card-1");
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Left,
        position: at,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    cx.simulate_event(MouseMoveEvent {
        position: point(at.x + px(12.0), at.y),
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::none(),
    });
    cx.run_until_parked();
    // The quiet model starts no drag of Windows: it says so.
    assert_eq!(snack(cx, &model).as_deref(), Some("Not in demo"));
    cx.simulate_mouse_up(
        point(at.x + px(12.0), at.y),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Library
    );
}

#[gpui::test]
fn each_status_mark_shows_on_its_card(cx: &mut TestAppContext) {
    let (mock, model, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let mut clips = mock_clips(&mock);
    let original = FileFacts::of(&clips[2].meta);
    clips[2].edited = Some(EditedVersion {
        path: clips[2].path.with_extension("edit.mp4"),
        up_to_date: true,
        original,
        target: Some(ExportTarget::Fit20Mb),
    });
    let job = |id: u64, path: &Path, state: ExportState| QueuedExport {
        id,
        clip_path: path.to_path_buf(),
        target: ExportTarget::Fit20Mb,
        keyframe_copy: false,
        output: ExportOutput::Save,
        state,
        added_unix_ms: 0,
        run_now: false,
        kind: JobKind::Export,
    };
    let jobs = vec![
        job(
            1,
            &clips[0].path,
            ExportState::Running {
                done_ms: 12_000,
                total_ms: 30_000,
                step: None,
            },
        ),
        job(2, &clips[1].path, ExportState::Queued),
    ];
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(AppEvent::Ui(UiEvent::Exports { jobs }), cx)
        })
    });
    show(cx, &library, &mock, clips);
    let marks = labels(cx, "Status");
    for spoken in ["export 40 percent done", "export queued", "edited"] {
        assert!(
            marks.iter().any(|label| label == spoken),
            "the mark {spoken}: {marks:?}"
        );
    }
}

/// The clip of the mock that is over its limit (`Ace on Mirage`, 21.3/20 MB).
fn over_clip(mock: &MockBackend) -> LibraryClip {
    mock_clips(mock)
        .into_iter()
        .find(|clip| clip.limit_bytes.is_some_and(|limit| clip.bytes > limit))
        .expect("a clip over its limit")
}

#[gpui::test]
fn a_saved_clip_over_its_limit_shows_over_with_fit(cx: &mut TestAppContext) {
    let (mock, model, _, _, cx) = open(cx, Arc::new(MockBackend::new()));
    let over = over_clip(&mock);
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(
                AppEvent::Ui(UiEvent::ClipSaved {
                    path: over.path.clone(),
                    bytes: over.bytes,
                }),
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert_eq!(
        common::count_nodes(cx, "Alert", Some("Over 20 MB")),
        1,
        "the info bar of the saved clip"
    );
    assert_eq!(
        common::count_nodes(cx, "Button", Some("Fit 20 MB")),
        2,
        "the bar and the card"
    );
}

#[gpui::test]
fn fit_of_a_card_shows_its_job_and_cancel_ends_it(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let over = over_clip(&mock);
    focus(cx, &library, &over.path);
    // The card, its select box, its star, its `...`, then `Fit` of the foot.
    common::keys(cx, "tab tab tab tab");
    assert_eq!(common::focused_name(cx).as_deref(), Some("Fit 20 MB"));
    common::keys(cx, "enter");
    assert_eq!(
        common::count_nodes(cx, "Button", Some("Cancel")),
        1,
        "the foot shows the Fit and Cancel"
    );
    assert_eq!(common::count_nodes(cx, "Button", Some("Fit 20 MB")), 0);
    focus(cx, &library, &over.path);
    common::keys(cx, "tab tab tab tab");
    assert_eq!(common::focused_name(cx).as_deref(), Some("Cancel"));
    common::keys(cx, "enter");
    assert_eq!(
        common::count_nodes(cx, "Button", Some("Fit 20 MB")),
        1,
        "the card shows Fit again"
    );
}

#[gpui::test]
fn folder_of_the_menu_opens_the_folder_through_the_backend(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let first = mock_clips(&mock).remove(0);
    focus(cx, &library, &first.path);
    common::keys(cx, "tab tab tab enter");
    // Copy, Edit, Select, Unfavorite, Rename, Folder.
    common::keys(cx, "down down down down down enter");
    assert_eq!(mock.audit_log().opened_folders, vec![first.path.clone()]);
}

/// The name of a card starts with this: the title, else the game.
fn name_of(clip: &LibraryClip) -> String {
    clip.title.clone().unwrap_or_else(|| clip.game.clone())
}

/// The paths of the selected clips, in the order of the grid.
fn selected(cx: &mut VisualTestContext, library: &Entity<LibraryView>) -> Vec<PathBuf> {
    library.read_with(cx, |library, _| {
        library
            .selection()
            .into_iter()
            .map(|clip| clip.meta.path)
            .collect()
    })
}

/// The jobs of the export queue of the app (a read through the model, as a screen reads).
fn export_jobs(cx: &mut VisualTestContext, model: &Entity<AppModel>) -> Vec<QueuedExport> {
    let found = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&found);
    cx.update(|_, cx| {
        let task = model.read(cx).call(cx, |app| app.export_jobs());
        cx.spawn(async move |_| {
            *slot.borrow_mut() = Some(task.await);
        })
        .detach();
    });
    cx.run_until_parked();
    found.borrow_mut().take().expect("the jobs of the queue")
}

/// A job of the queue of `path` in `state`.
fn job(id: u64, path: &Path, state: ExportState) -> QueuedExport {
    QueuedExport {
        id,
        clip_path: path.to_path_buf(),
        target: ExportTarget::Fit20Mb,
        keyframe_copy: false,
        output: ExportOutput::Save,
        state,
        added_unix_ms: 0,
        run_now: false,
        kind: JobKind::Export,
    }
}

/// The wheel over the grid: `dy` px (negative: down).
fn wheel(cx: &mut VisualTestContext, dy: f32) {
    let at = common::center(cx, "grid");
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
        modifiers: Modifiers::none(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
}

#[gpui::test]
fn a_kept_library_moves_no_focus_while_the_editor_shows_and_esc_back_focuses_its_card(
    cx: &mut TestAppContext,
) {
    let (mock, model, view, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    let target = clips[2].clone();
    let doomed = clips[5].clone();
    let order: Vec<PathBuf> = clips.iter().map(|clip| clip.path.clone()).collect();
    // A delete whose reply arrives while the editor shows.
    library.update_in(cx, |library, window, cx| {
        library.remove(vec![doomed.clone()], window, cx)
    });
    let path = target.path.clone();
    cx.update(|window, cx| {
        model.update(cx, |model, cx| model.open_clip_from_list(&path, order, cx));
        view.update(cx, |view, cx| {
            view.navigate(Route::Editor { path: path.clone() }, window, cx)
        });
    });
    cx.run_until_parked();
    assert_eq!(
        mock_clips(&mock).len(),
        clips.len() - 1,
        "the late delete ran"
    );
    // A job of the queue ends and the recorder saves a clip while the editor shows.
    let send = |cx: &mut VisualTestContext, event: UiEvent| {
        cx.update(|_, cx| {
            model.update(cx, |model, cx| model.handle_event(AppEvent::Ui(event), cx))
        });
        cx.run_until_parked();
    };
    send(
        cx,
        UiEvent::Exports {
            jobs: vec![job(900, &target.path, ExportState::Queued)],
        },
    );
    send(
        cx,
        UiEvent::Exports {
            jobs: vec![job(
                900,
                &target.path,
                ExportState::Done {
                    clip: Box::new(target.clone()),
                    copied: false,
                },
            )],
        },
    );
    send(
        cx,
        UiEvent::ClipSaved {
            path: clips[0].path.clone(),
            bytes: clips[0].bytes,
        },
    );
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Editor {
            path: target.path.clone()
        }
    );
    let focused = common::focused_name(cx).unwrap_or_default();
    assert!(
        !focused.contains(" seconds, "),
        "a card has the focus: {focused}"
    );
    assert_eq!(
        model.read_with(cx, |model, cx| model.library(cx).return_path.clone()),
        Some(target.path.clone()),
        "the hidden Library took the return to the card"
    );
    // Esc back: the card of the clip has the focus, and its keys act.
    cx.update(|window, cx| view.update(cx, |view, cx| view.navigate(Route::Library, window, cx)));
    cx.run_until_parked();
    let name = common::focused_name(cx).expect("a focused card");
    assert!(
        name.starts_with(&name_of(&target)),
        "the card of the clip: {name}"
    );
    common::keys(cx, "right");
    let name = common::focused_name(cx).expect("a focused card");
    assert!(name.starts_with(&name_of(&clips[3])), "Right acts: {name}");
    common::keys(cx, "enter");
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Editor {
            path: clips[3].path.clone()
        },
        "Enter acts"
    );
}

#[gpui::test]
fn the_keys_act_on_the_card_of_the_ring_after_an_open_ctrl_1_and_a_click_in_a_bar(
    cx: &mut TestAppContext,
) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    // After the open: no click on a card.
    common::keys(cx, "space");
    assert_eq!(
        selected(cx, &library),
        [clips[0].path.clone()],
        "after the open"
    );
    common::keys(cx, "escape");
    // After Settings and Ctrl+1.
    common::keys(cx, "ctrl-, ctrl-1");
    common::keys(cx, "right space");
    assert_eq!(
        selected(cx, &library),
        [clips[1].path.clone()],
        "after Ctrl+1"
    );
    common::keys(cx, "escape");
    // After a click in the status bar.
    common::click(cx, "statusbar");
    common::keys(cx, "space");
    assert_eq!(
        selected(cx, &library),
        [clips[1].path.clone()],
        "after a click in a bar"
    );
}

#[gpui::test]
fn the_more_menu_of_a_card_under_the_pointer_stays_open_and_its_item_acts(cx: &mut TestAppContext) {
    let (mock, _, view, _, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    // Card 1 is not the card of the focus ring.
    let card = common::center(cx, "card-1");
    cx.simulate_mouse_move(card, None, Modifiers::none());
    common::click(cx, "card-1-more-button");
    // The shutter of the menu (motion is on, as for the owner).
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    // Copy, Edit, Select, Favorite, Rename, Folder, a line, Delete. The pointer leaves the
    // card for the item.
    let folder = common::center(cx, "card-1-more-menu-item-5");
    cx.simulate_mouse_move(folder, None, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(labels(cx, "MenuItem").len(), 7, "the menu stays open");
    cx.simulate_click(folder, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(mock.audit_log().opened_folders, vec![clips[1].path.clone()]);
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Library
    );
}

#[gpui::test]
fn esc_in_the_more_menu_gives_the_focus_to_the_card(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[0].path);
    common::keys(cx, "tab tab tab enter");
    assert!(!labels(cx, "MenuItem").is_empty(), "the menu is open");
    common::keys(cx, "escape");
    let name = common::focused_name(cx).expect("a focus");
    assert!(name.starts_with(&name_of(&clips[0])), "the card: {name}");
    common::keys(cx, "right");
    let name = common::focused_name(cx).expect("a focus");
    assert!(name.starts_with(&name_of(&clips[1])), "Right acts: {name}");
}

#[gpui::test]
fn a_click_in_the_rename_of_a_title_opens_no_editor(cx: &mut TestAppContext) {
    let (mock, _, view, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[1].path);
    common::keys(cx, "f2");
    common::click(cx, "card-1-rename");
    assert_eq!(
        view.read_with(cx, |view, _| view.route().clone()),
        Route::Library
    );
    assert_eq!(
        library.read_with(cx, |library, _| library.renaming().map(Path::to_path_buf)),
        Some(clips[1].path.clone())
    );
    assert_eq!(common::focused_name(cx).as_deref(), Some("Clip title"));
}

#[gpui::test]
fn a_press_on_a_button_of_a_card_starts_no_drag_and_opens_no_editor(cx: &mut TestAppContext) {
    let (_, model, view, _, cx) = open(cx, Arc::new(MockBackend::new()));
    for button in ["card-1-copy", "card-0-fav"] {
        let at = common::center(cx, button);
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        let moved = point(at.x + px(12.0), at.y + px(12.0));
        cx.simulate_event(MouseMoveEvent {
            position: moved,
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::none(),
        });
        cx.run_until_parked();
        assert_ne!(
            snack(cx, &model).as_deref(),
            Some("Not in demo"),
            "{button}: a drag started"
        );
        cx.simulate_mouse_up(moved, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |view, _| view.route().clone()),
            Route::Library,
            "{button}: the editor opened"
        );
    }
}

#[gpui::test]
fn tab_from_the_focus_card_reaches_the_status_bar_after_the_stops_of_that_card(
    cx: &mut TestAppContext,
) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    // A selection: each card shows its select box; favorites show their star.
    library.update(cx, |library, cx| library.toggle(&clips[3].path, cx));
    focus(cx, &library, &clips[0].path);
    let mut stops = Vec::new();
    for _ in 0..12 {
        common::keys(cx, "tab");
        let name = common::focused_name(cx).unwrap_or_default();
        let end = name == "Open folder";
        stops.push(name);
        if end {
            break;
        }
    }
    // The stops of the focus card of `ClipCard.svelte`: the select box, the star, `...`, the
    // main button; then the status bar.
    assert_eq!(
        stops,
        ["Select", "Unfavorite", "More", "Copy", "Open folder"]
    );
}

#[gpui::test]
fn page_down_and_page_up_scroll_the_grid_and_keep_the_card_of_the_focus(cx: &mut TestAppContext) {
    let (mock, model, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let base = mock_clips(&mock).remove(0);
    let clips = many_clips(&base, 500);
    show(cx, &library, &mock, clips.clone());
    focus(cx, &library, &clips[0].path);
    let top = cards(cx);
    common::keys(cx, "pagedown");
    let down = cards(cx);
    assert!(
        !down.iter().any(|name| name.starts_with("Round 0,")),
        "Page Down scrolled: {down:?}"
    );
    let focus_path = model.read_with(cx, |model, cx| model.library(cx).focus_path.clone());
    assert_eq!(focus_path, Some(clips[0].path.clone()), "the focus stays");
    common::keys(cx, "pagedown");
    let further = cards(cx);
    assert_ne!(further, down, "a second Page Down scrolls on");
    common::keys(cx, "pageup pageup");
    assert_eq!(cards(cx), top, "Page Up scrolls back");
}

#[gpui::test]
fn expires_next_shows_the_whole_list_when_no_clip_expires_any_more(cx: &mut TestAppContext) {
    let mock = Arc::new(MockBackend::new());
    let listed = mock.add_listed_clip();
    let (mock, model, _, library, cx) = open(cx, mock);
    library.update(cx, |library, cx| {
        library.show_list(ClipList::Highlights, cx)
    });
    cx.run_until_parked();
    let highlights = mock
        .list_clips(&ClipFilter {
            list: Some(ClipList::Highlights),
            ..ClipFilter::default()
        })
        .expect("the list");
    let storage = mock.storage_usage().expect("the storage");
    let usage = |expiring: Vec<PathBuf>| HighlightsUsage {
        used_bytes: 18_102_000,
        cap_bytes: 20_000_000,
        clip_count: 1,
        expiring,
        over_count: 0,
        over_bytes: 0,
        folder: PathBuf::from(r"C:\Users\Sam\Videos\fn8\Highlights"),
    };
    let apply = |cx: &mut VisualTestContext, expiring: Vec<PathBuf>| {
        let (highlights, storage, usage) = (highlights.clone(), storage.clone(), usage(expiring));
        library.update_in(cx, |library, window, cx| {
            library.apply(
                highlights.clone(),
                highlights,
                Some(usage),
                storage,
                ClipList::Highlights,
                Vec::new(),
                window,
                cx,
            )
        });
        cx.run_until_parked();
    };
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.update_library(|library| library.expires_only = true, cx)
        })
    });
    apply(cx, vec![listed.clone()]);
    assert_eq!(library.read_with(cx, |library, _| library.shown().len()), 1);
    // The clip expires no more (a keep elsewhere, a larger cap): the whole list shows.
    apply(cx, Vec::new());
    assert_eq!(
        library.read_with(cx, |library, _| library.shown().len()),
        highlights.len(),
        "`No match` with no filter"
    );
}

#[gpui::test]
fn slash_and_ctrl_f_do_nothing_while_clips_are_selected(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[0].path);
    common::keys(cx, "space");
    for key in ["/", "ctrl-f"] {
        common::keys(cx, key);
        let name = common::focused_name(cx).expect("a focus");
        assert!(
            name.starts_with(&name_of(&clips[0])),
            "{key} moved the focus: {name}"
        );
    }
}

#[gpui::test]
fn the_leave_clears_the_notices_the_selection_and_an_open_rename(cx: &mut TestAppContext) {
    let (mock, model, view, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    focus(cx, &library, &clips[0].path);
    common::keys(cx, "space");
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(
                AppEvent::Ui(UiEvent::RecorderError {
                    message: "Disk full".into(),
                }),
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert_eq!(common::count_nodes(cx, "Alert", Some("Save failed")), 1);
    focus(cx, &library, &clips[1].path);
    common::keys(cx, "f2");
    cx.simulate_input("Entry");
    let away = |cx: &mut VisualTestContext, route: Route| {
        cx.update(|window, cx| view.update(cx, |view, cx| view.navigate(route, window, cx)));
        cx.run_until_parked();
    };
    away(cx, Route::settings(None));
    away(cx, Route::Library);
    assert_eq!(common::count_nodes(cx, "Alert", Some("Save failed")), 0);
    assert!(selected(cx, &library).is_empty(), "the selection stayed");
    assert!(library.read_with(cx, |library, _| library.renaming().is_none()));
    let title = mock_clips(&mock)
        .into_iter()
        .find(|clip| clip.path == clips[1].path)
        .and_then(|clip| clip.meta.title);
    assert_eq!(title, clips[1].meta.title, "the leave saved the rename");
}

#[gpui::test]
fn a_scroll_during_a_rename_keeps_the_rename_and_the_place(cx: &mut TestAppContext) {
    let (mock, _, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let base = mock_clips(&mock).remove(0);
    let clips = many_clips(&base, 500);
    show(cx, &library, &mock, clips.clone());
    // Only an active window sends the blur of the input that leaves the frame.
    cx.update(|window, _| window.activate_window());
    focus(cx, &library, &clips[0].path);
    common::keys(cx, "f2");
    wheel(cx, -3000.0);
    cx.run_until_parked();
    assert_eq!(
        library.read_with(cx, |library, _| library.renaming().map(Path::to_path_buf)),
        Some(clips[0].path.clone()),
        "the scroll ended the rename"
    );
    let names = cards(cx);
    assert!(
        !names.iter().any(|name| name.starts_with("Round 0,")),
        "the grid jumped back: {names:?}"
    );
    // Back in view, the input has the focus again: the typed text goes on.
    wheel(cx, 3000.0);
    cx.run_until_parked();
    assert_eq!(common::focused_name(cx).as_deref(), Some("Clip title"));
}

#[gpui::test]
fn fit_of_a_selection_queues_its_clips_in_their_order(cx: &mut TestAppContext) {
    let (mock, model, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let mut clips = mock_clips(&mock);
    for clip in clips.iter_mut().take(6) {
        clip.meta.limit_bytes = Some(1_000_000);
    }
    show(cx, &library, &mock, clips.clone());
    let over: Vec<LibraryClip> = clips[..6].to_vec();
    library.update(cx, |library, cx| library.fit(over.clone(), cx));
    cx.run_until_parked();
    let queued: Vec<PathBuf> = export_jobs(cx, &model)
        .into_iter()
        .map(|job| job.clip_path)
        .collect();
    let order: Vec<PathBuf> = over.iter().map(|clip| clip.path.clone()).collect();
    assert_eq!(
        queued, order,
        "the queue has the clips in the order of the grid"
    );
}

#[gpui::test]
fn the_return_from_the_editor_after_its_clip_went_focuses_the_card_at_its_place(
    cx: &mut TestAppContext,
) {
    let (mock, model, view, _, cx) = open(cx, Arc::new(MockBackend::new()));
    let clips = mock_clips(&mock);
    let order: Vec<PathBuf> = clips.iter().map(|clip| clip.path.clone()).collect();
    let path = clips[3].path.clone();
    cx.update(|window, cx| {
        model.update(cx, |model, cx| model.open_clip_from_list(&path, order, cx));
        view.update(cx, |view, cx| {
            view.navigate(Route::Editor { path: path.clone() }, window, cx)
        });
    });
    cx.run_until_parked();
    // The clip went while the editor showed (a Keep moved it to the list Clips).
    mock.delete_clip(&path).expect("a delete");
    cx.update(|window, cx| view.update(cx, |view, cx| view.navigate(Route::Library, window, cx)));
    cx.run_until_parked();
    let name = common::focused_name(cx).expect("a focused card");
    assert!(
        name.starts_with(&name_of(&clips[4])),
        "the card at the place of the clip: {name}"
    );
}

#[gpui::test]
fn a_fit_that_swapped_the_clipboard_ends_with_copied(cx: &mut TestAppContext) {
    let (mock, model, _, library, cx) = open(cx, Arc::new(MockBackend::new()));
    let over = over_clip(&mock);
    library.update(cx, |library, cx| library.fit(vec![over.clone()], cx));
    cx.run_until_parked();
    let id = export_jobs(cx, &model)
        .into_iter()
        .find(|job| job.clip_path == over.path)
        .expect("the job of the Fit")
        .id;
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(
                AppEvent::Ui(UiEvent::Exports {
                    jobs: vec![job(
                        id,
                        &over.path,
                        ExportState::Done {
                            clip: Box::new(over.clone()),
                            copied: true,
                        },
                    )],
                }),
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert_eq!(snack(cx, &model).as_deref(), Some("Copied"));
}

// ---------- The pictures (GPU, hidden windows) ----------

/// A state of the pictures: its name, its mock, and the change of the screen before it.
type Setup = fn(&Entity<LibraryView>, &MockBackend, &mut gpui::Window, &mut gpui::App);

/// The options of a hidden window of `width` x `height` device pixels (no show, no focus, no
/// caption), as `tests/gpu_shot.rs`.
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

/// A picture after 2 frames in a row paint the same quads (at most 8), with each view drawn
/// again for the picture areas, as `tests/gpu_shot.rs`.
async fn settled_picture(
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

/// 1 picture of the Library in a hidden window: the mock of `make`, the change `setup`, the
/// checks of the look. The file goes to `scratch/gpui/library-<name>-<w>x<h>-<theme>.png`.
async fn picture(
    name: &str,
    make: fn() -> MockBackend,
    setup: Setup,
    (width, height, dark): (u32, u32, bool),
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<Vec<String>> {
    let theme_name = if dark { "dark" } else { "light" };
    cx.update(|cx| {
        fn8_app::theme::Theme::set(dark, cx);
    });
    let mock = make();
    let mut config = mock.read_config().expect("the mock config");
    config.ui.theme = if dark {
        fn8_types::config::Theme::Dark
    } else {
        fn8_types::config::Theme::Light
    };
    mock.write_config(&config).expect("the theme");
    let mock = Arc::new(mock);
    let backend = Arc::clone(&mock);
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
                cx.new(|cx| AppView::new(model, Route::Library, false, window, cx))
            })
        })
        .await?;
    fn8_app::shell::size_hidden_windows(width, height);
    let any: gpui::AnyWindowHandle = window.into();
    // The config and the first read of the clips (at most 3 s).
    for _ in 0..100 {
        let ready = window.update(cx, |view, _, cx| {
            view.model().read(cx).config(cx).is_some()
                && view
                    .screen_view(ScreenId::Library)
                    .cloned()
                    .and_then(|view| view.downcast::<LibraryView>().ok())
                    .is_some_and(|library| library.read(cx).loaded())
        })?;
        if ready {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(30))
            .await;
    }
    let library = window.update(cx, |view, _, _| {
        view.screen_view(ScreenId::Library)
            .cloned()
            .and_then(|view| view.downcast::<LibraryView>().ok())
            .expect("the library")
    })?;
    // Outside an update of the app view: the keys of a state go through the window.
    any.update(cx, |_, window, cx| setup(&library, &mock, window, cx))?;
    // The reads that the change started, and a motion that it started (a menu opens with a
    // shutter: it starts at its first frame, so 1 frame first, then the wait).
    settled_picture(any, cx).await?;
    cx.background_executor()
        .timer(Duration::from_millis(400))
        .await;
    let (image, quads, underlines, areas) = settled_picture(any, cx).await?;
    let file = format!("library-{name}-{width}x{height}-{theme_name}");
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui");
    std::fs::create_dir_all(&out)?;
    image.save(out.join(format!("{file}.png")))?;
    let shot = fn8_app::shot::hue_failures(image.as_raw(), image.width(), image.height(), &areas)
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
        .map(|failure| format!("{file}: {failure}"))
        .collect();
    println!("{file}: {} quads", quads.len());
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(shot)
}

/// The mock with no clip: the empty list.
fn empty_mock() -> MockBackend {
    let mock = MockBackend::new();
    for clip in mock_clips(&mock) {
        mock.delete_clip(&clip.path).expect("a delete");
    }
    mock
}

/// The mock with 1 clip in the list Highlights and its tabs.
fn highlights_mock() -> MockBackend {
    let mock = MockBackend::new();
    mock.add_listed_clip();
    mock
}

/// A state of the pictures: its name, the mock that it needs, and its change.
type State = (&'static str, fn() -> MockBackend, Setup);

/// The states of the pictures (`docs/workplan/WP-GP5.md`, acceptance 5).
fn states() -> Vec<State> {
    vec![
        ("clips", MockBackend::new, |_, _, _, _| {}),
        ("selection", MockBackend::new, |library, mock, _, cx| {
            let clips = mock_clips(mock);
            library.update(cx, |library, cx| {
                for clip in &clips[..3] {
                    library.toggle(&clip.path, cx);
                }
            });
        }),
        ("menu", MockBackend::new, |library, mock, window, cx| {
            let first = mock_clips(mock).remove(0).meta.path;
            library.update(cx, |library, cx| {
                library.focus_card(Some(first), window, cx)
            });
            // The card, its select box, its star, its `...`: Enter opens the menu.
            // A press of the keyboard clicks on the key-up, as Windows sends it.
            for key in ["tab", "tab", "tab", "enter"] {
                let keystroke = gpui::Keystroke::parse(key).expect("a key");
                window.dispatch_keystroke(keystroke.clone(), cx);
                window.dispatch_event(
                    gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
                    cx,
                );
            }
        }),
        ("rename", MockBackend::new, |library, mock, window, cx| {
            let second = mock_clips(mock).remove(1).meta.path;
            library.update(cx, |library, cx| library.start_rename(&second, window, cx));
        }),
        ("empty", empty_mock, |_, _, _, _| {}),
        ("highlights", highlights_mock, |library, _, _, cx| {
            library.update(cx, |library, cx| {
                library.show_list(ClipList::Highlights, cx)
            });
        }),
        ("marks", MockBackend::new, |library, mock, window, cx| {
            let mut clips = mock_clips(mock);
            clips[2].edited = Some(EditedVersion {
                path: clips[2].path.with_extension("edit.mp4"),
                up_to_date: true,
                original: FileFacts::of(&clips[2].meta),
                target: Some(ExportTarget::Fit20Mb),
            });
            let job = |id: u64, path: &Path, state: ExportState| QueuedExport {
                id,
                clip_path: path.to_path_buf(),
                target: ExportTarget::Fit20Mb,
                keyframe_copy: false,
                output: ExportOutput::Save,
                state,
                added_unix_ms: 0,
                run_now: false,
                kind: JobKind::Export,
            };
            let jobs = vec![
                job(
                    1,
                    &clips[0].path,
                    ExportState::Running {
                        done_ms: 12_000,
                        total_ms: 30_000,
                        step: None,
                    },
                ),
                job(2, &clips[1].path, ExportState::Queued),
            ];
            let model = library.read(cx).model().clone();
            model.update(cx, |model, cx| {
                model.handle_event(AppEvent::Ui(UiEvent::Exports { jobs }), cx)
            });
            let storage = mock.storage_usage().expect("the storage");
            library.update(cx, |library, cx| {
                library.apply(
                    clips.clone(),
                    clips,
                    None,
                    storage,
                    ClipList::Clips,
                    Vec::new(),
                    window,
                    cx,
                )
            });
        }),
    ]
}

/// The pictures of the Library on the GPU, in hidden windows only, each run under 60 s: each
/// state dark and light at 1280 x 800, and the list Clips at 2560 x 1440. After the run, read
/// the System log for `nvlddmkm` events before any other GPU run.
///
/// `scripts/low.cmd cargo test -p fn8-app --test screens gpu_library -- --ignored`
#[test]
#[ignore]
fn gpu_library_pictures() {
    let failures = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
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
                let mut all = Vec::new();
                let mut runs = Vec::new();
                for (name, make, setup) in states() {
                    for dark in [true, false] {
                        runs.push((name, make, setup, (1280, 800, dark)));
                    }
                }
                runs.push((
                    "clips",
                    MockBackend::new as fn() -> MockBackend,
                    states()[0].2,
                    (2560, 1440, true),
                ));
                // The pointer on the star of card 4 (a favorite that is not the focus card): the
                // middle of its cell at device px (460, 416) of the picture `clips` at 1280 x 800.
                runs.push((
                    "star-hover",
                    MockBackend::new as fn() -> MockBackend,
                    (|_, _, window, cx| {
                        let scale = window.scale_factor();
                        let position = point(px(460.0 / scale), px(416.0 / scale));
                        window.dispatch_event(
                            gpui::PlatformInput::MouseMove(MouseMoveEvent {
                                position,
                                pressed_button: None,
                                modifiers: Modifiers::none(),
                            }),
                            cx,
                        );
                    }) as Setup,
                    (1280, 800, true),
                ));
                for (name, make, setup, at) in runs {
                    if start.elapsed() > Duration::from_secs(50) {
                        all.push("the run took too long".to_owned());
                        break;
                    }
                    match picture(name, make, setup, at, cx).await {
                        Ok(more) => all.extend(more),
                        Err(error) => all.push(format!("{name}: {error:#}")),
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

/// The CPU time of the draw of 1 wheel step over 500 clips, all selected (Ctrl+A), at 2560 x
/// 1440 in a hidden window (`docs/workplan/WP-GP23.md` item 3): 30 steps down, then the
/// median and the worst draw, printed. A hidden window only, under 60 s; after the run, read
/// the System log for `nvlddmkm` events before any other GPU run.
///
/// `scripts/low.cmd cargo test -p fn8-app --test screens gpu_library_wheel -- --ignored --nocapture`
#[test]
#[ignore]
fn gpu_library_wheel_step_draw_time() {
    let times = Arc::new(std::sync::Mutex::new(Vec::<f64>::new()));
    let found = Arc::clone(&times);
    gpui_platform::application()
        .with_assets(fn8_app::icons::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut gpui::App| {
            fn8_app::kit::init(cx);
            fn8_app::shell::init(cx);
            let names = cx.text_system().all_font_names();
            fn8_app::theme::Theme::set_font(fn8_app::theme::pick_font(&names), cx);
            cx.spawn(async move |cx| {
                let result = wheel_steps(cx).await;
                match result {
                    Ok(steps) => found.lock().expect("the times").extend(steps),
                    Err(error) => println!("the run failed: {error:#}"),
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    let mut times = times.lock().expect("the times").clone();
    assert_eq!(times.len(), 30, "30 wheel steps drew");
    times.sort_by(f64::total_cmp);
    println!(
        "wheel step at 2560 x 1440, 500 clips selected: median {:.2} ms, worst {:.2} ms",
        times[times.len() / 2],
        times[times.len() - 1]
    );
}

/// The 30 wheel steps of [`gpu_library_wheel_step_draw_time`]: the draw time of each, in ms.
async fn wheel_steps(cx: &mut gpui::AsyncApp) -> gpui::Result<Vec<f64>> {
    let (width, height) = (2560, 1440);
    cx.update(|cx| fn8_app::theme::Theme::set(true, cx));
    let mock = Arc::new(MockBackend::new());
    let backend = Arc::clone(&mock);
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
                cx.new(|cx| AppView::new(model, Route::Library, false, window, cx))
            })
        })
        .await?;
    fn8_app::shell::size_hidden_windows(width, height);
    let any: gpui::AnyWindowHandle = window.into();
    for _ in 0..100 {
        let ready = window.update(cx, |view, _, cx| {
            view.screen_view(ScreenId::Library)
                .cloned()
                .and_then(|view| view.downcast::<LibraryView>().ok())
                .is_some_and(|library| library.read(cx).loaded())
        })?;
        if ready {
            break;
        }
        cx.background_executor()
            .timer(Duration::from_millis(30))
            .await;
    }
    let library = window.update(cx, |view, _, _| {
        view.screen_view(ScreenId::Library)
            .cloned()
            .and_then(|view| view.downcast::<LibraryView>().ok())
            .expect("the library")
    })?;
    let base = mock_clips(&mock).remove(0);
    let clips = many_clips(&base, 500);
    let storage = mock.storage_usage().expect("the storage");
    any.update(cx, |_, window, cx| {
        library.update(cx, |library, cx| {
            library.apply(
                clips.clone(),
                clips,
                None,
                storage,
                ClipList::Clips,
                Vec::new(),
                window,
                cx,
            );
            library.select_all(cx);
        });
    })?;
    settled_picture(any, cx).await?;
    // The pointer rests over the grid: the wheel moves the grid.
    any.update(cx, |_, window, cx| {
        let size = window.viewport_size();
        window.dispatch_event(
            gpui::PlatformInput::MouseMove(MouseMoveEvent {
                position: point(size.width * 0.6, size.height * 0.6),
                pressed_button: None,
                modifiers: Modifiers::none(),
            }),
            cx,
        );
        window.draw(cx).clear(cx);
    })?;
    let mut times = Vec::new();
    for _ in 0..30 {
        let ms = any.update(cx, |_, window, cx| {
            let size = window.viewport_size();
            window.dispatch_event(
                gpui::PlatformInput::Scroll(ScrollEvent {
                    position: point(size.width * 0.6, size.height * 0.6),
                    delta: ScrollDelta::Pixels(point(px(0.0), px(-120.0))),
                    modifiers: Modifiers::none(),
                    touch_phase: TouchPhase::Moved,
                    source: ScrollSource::Pointer,
                }),
                cx,
            );
            let start = std::time::Instant::now();
            window.draw(cx).clear(cx);
            start.elapsed().as_secs_f64() * 1000.0
        })?;
        times.push(ms);
        cx.background_executor()
            .timer(Duration::from_millis(16))
            .await;
    }
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(times)
}
