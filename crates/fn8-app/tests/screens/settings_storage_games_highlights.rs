//! The tests of Settings > Storage, Games, Highlights (WP-GP10).
//!
//! Each test builds the window of the app on a quiet model (`common::app_on`): the mock
//! backend, no microphone, no picker, no real call. The texts come from `fn8_view` or from the
//! Svelte files (`GamesSection.svelte`, `GameSettings.svelte`, `HighlightsSection.svelte`,
//! `Settings.svelte`).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use fn8_app::model::AppModel;
use fn8_app::screens::settings::{GamesSection, SettingsView};
use fn8_app::shell::{AppView, Route};
use fn8_types::config::{Config, GameOverride};
use fn8_types::highlight::{DetectionState, HighlightsStatus, LostDetection, LostReason};
use fn8_types::ipc::Status;
use fn8_ui::types::UiEvent;
use fn8_ui::{AppEvent, Backend, GameScan, MockBackend};
use gpui::{
    AppContext as _, Entity, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point,
    px, size,
};
use serde_json::Value;

use crate::common::{self, app_on, click, focused_name, keys, tree};

// ---------- Helpers ----------

/// The nodes of the accessibility tree.
fn nodes(cx: &mut VisualTestContext) -> Vec<Value> {
    let tree: Value = serde_json::from_str(&tree(cx)).expect("JSON");
    tree["nodes"]
        .as_object()
        .map(|nodes| nodes.values().cloned().collect())
        .unwrap_or_default()
}

/// The nodes with `role` (and `label`).
fn find(cx: &mut VisualTestContext, role: &str, label: Option<&str>) -> Vec<Value> {
    nodes(cx)
        .into_iter()
        .filter(|node| {
            node["aria"]["role"].as_str() == Some(role)
                && label.is_none_or(|label| node["aria"]["label"].as_str() == Some(label))
        })
        .collect()
}

/// The count of the nodes with `role` and `label`.
fn count(cx: &mut VisualTestContext, role: &str, label: &str) -> usize {
    find(cx, role, Some(label)).len()
}

/// The labels of the rows of the index (`Hades II, Steam`).
fn index_rows(cx: &mut VisualTestContext) -> Vec<String> {
    find(cx, "ListItem", None)
        .into_iter()
        .filter_map(|node| node["aria"]["label"].as_str().map(str::to_owned))
        .collect()
}

/// The visible texts of the window (the labels and the values of the text nodes).
fn texts(cx: &mut VisualTestContext) -> Vec<String> {
    find(cx, "Label", None)
        .into_iter()
        .filter_map(|node| {
            node["aria"]["value"]
                .as_str()
                .or_else(|| node["aria"]["label"].as_str())
                .map(str::to_owned)
        })
        .collect()
}

/// The state of the switch named `label`: `true` for on.
fn switch_on(cx: &mut VisualTestContext, label: &str) -> bool {
    let found = find(cx, "Switch", Some(label));
    assert_eq!(found.len(), 1, "1 switch {label}");
    let aria = &found[0]["aria"];
    let toggled = aria["toggled"].to_string().to_lowercase();
    assert!(
        toggled.contains("true") || toggled.contains("false"),
        "the switch {label} has a state: {aria}"
    );
    toggled.contains("true")
}

/// The config of the window.
fn config(model: &Entity<AppModel>, cx: &mut VisualTestContext) -> Config {
    model.read_with(cx, |model, cx| model.config(cx).cloned().expect("a config"))
}

/// The number of the last frame that the window drew.
fn frame_number(cx: &mut VisualTestContext) -> u64 {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("an accessibility tree");
    let tree: Value = serde_json::from_str(&json).expect("JSON");
    tree["frame"]["frame_number"]
        .as_u64()
        .expect("a frame number")
}

/// Send the recorder status `status` to the model.
fn send_status(model: &Entity<AppModel>, cx: &mut VisualTestContext, status: Status) {
    cx.update(|_, cx| {
        model.update(cx, |model, cx| {
            model.handle_event(
                AppEvent::Ui(UiEvent::Status {
                    status: Some(status),
                }),
                cx,
            )
        });
    });
    cx.run_until_parked();
}

/// Open `route` in the window `view`.
fn go(cx: &mut VisualTestContext, view: &Entity<AppView>, route: Route) {
    cx.update(|window, cx| view.update(cx, |app, cx| app.navigate(route, window, cx)));
    cx.run_until_parked();
}

/// Let the motion of a menu end: its shutter (150 ms) and the next frame.
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// The window of the app at 1280 x 800 on the section `slug`, with the config of `config` and
/// the scan `scan` (`None`: the sample scan of the mock).
fn section<'a>(
    cx: &'a mut TestAppContext,
    slug: &str,
    scan: Option<GameScan>,
    change: impl FnOnce(&mut Config),
) -> (
    Arc<MockBackend>,
    Entity<AppModel>,
    Entity<AppView>,
    &'a mut VisualTestContext,
) {
    let mock = MockBackend::new();
    let mut config = mock.read_config().expect("the mock config");
    change(&mut config);
    mock.write_config(&config).expect("the mock writes");
    let (mock, model, view, cx) = app_on(cx, Arc::new(mock), Route::Library, false);
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    if let Some(scan) = scan {
        cx.update(|_, cx| model.update(cx, |model, _| model.set_sample_games(Ok(scan))));
    }
    go(cx, &view, Route::settings(Some(slug)));
    (mock, model, view, cx)
}

/// A scan of `count` games of a folder, named `Game 001` and up.
fn many_games(count: usize) -> GameScan {
    let template = fn8_ui::backend::sample_game_scan().games[0].clone();
    let games = (1..=count)
        .map(|n| {
            let mut game = template.clone();
            game.id = format!("steam:{n}");
            game.name = format!("Game {n:03}");
            game.folder = PathBuf::from(format!(r"D:\SteamLibrary\steamapps\common\Game {n:03}"));
            game
        })
        .collect();
    GameScan {
        games,
        missing_folders: Vec::new(),
    }
}

// ---------- The sections ----------

#[gpui::test]
fn the_sections_open(cx: &mut TestAppContext) {
    for slug in ["storage", "games", "highlights"] {
        let (_, _, _, cx) = common::app(cx, fn8_app::shell::Route::settings(Some(slug)), false);
        let title = slug.replace('-', " ").to_uppercase();
        assert!(common::tree(cx).contains(&format!("\"{title}\"")), "{slug}");
    }
}

// ---------- Games ----------

#[gpui::test]
fn the_index_of_200_games_builds_the_rows_in_view_and_idles_after_a_scroll(
    cx: &mut TestAppContext,
) {
    let (_, _, _, cx) = section(cx, "games", Some(many_games(200)), |config| {
        config.games.allow.clear();
    });
    let rows = index_rows(cx);
    assert!(
        (10..=24).contains(&rows.len()),
        "the index built {} rows of 200",
        rows.len()
    );
    assert!(rows.contains(&"Game 001, Folder".to_owned()), "{rows:?}");
    assert!(tree(cx).contains("\"200\""), "the count of the index");
    // The list fills the pane down to the status bar: the rows that it built reach the bar
    // (a list of the least height, 160 px, would build 5 rows).
    let first = cx.debug_bounds("game-row-0").expect("the first row");
    let bar = cx.debug_bounds("statusbar").expect("the status bar");
    let end = first.top() + px(rows.len() as f32 * 32.0);
    assert!(
        end >= bar.top() - px(1.0),
        "the built rows end at {end:?}, the status bar starts at {:?}",
        bar.top()
    );
    // The wheel scrolls the index, not the pane.
    let at = common::center(cx, "game-row-2");
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-1600.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let rows = index_rows(cx);
    assert!(
        !rows.contains(&"Game 001, Folder".to_owned()),
        "the first row left the view"
    );
    assert!(
        rows.contains(&"Game 060, Folder".to_owned()),
        "a row 1600 px down shows: {rows:?}"
    );
    assert!(rows.len() <= 24, "after the scroll: {} rows", rows.len());
    // Idle after the scroll: 0 frames in 10 s of the test clock.
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    let before = frame_number(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(frame_number(cx), before, "the idle index drew frames");
}

#[gpui::test]
fn each_switch_names_its_game_and_its_state(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |config| {
        config.games.deny = vec![r"D:\SteamLibrary\steamapps\common\Hades II".into()];
        config.games.allow = vec!["osu!.exe".into()];
    });
    assert!(!switch_on(cx, "Record Hades II"), "Hades II is off");
    assert!(switch_on(cx, "Record Valorant"));
    assert!(switch_on(cx, "Record osu!.exe"));
    assert_eq!(count(cx, "ListItem", "Hades II, Steam"), 1);
    assert_eq!(count(cx, "ListItem", "osu!.exe, Added"), 1);
    assert_eq!(count(cx, "List", "Index"), 1);
    // The count, and `Off` with the count of the rows that are off.
    assert!(tree(cx).contains("\"11\""));
    click(cx, "games-off");
    assert_eq!(index_rows(cx), vec!["Hades II, Steam".to_owned()]);
    assert!(tree(cx).contains("\"1/11\""));
    // A row that the user turns on stays while `Off` is pressed.
    click(cx, "game-game:steam:1145350-switch");
    assert!(switch_on(cx, "Record Hades II"));
    assert!(config(&model, cx).games.deny.is_empty());
    assert_eq!(index_rows(cx), vec!["Hades II, Steam".to_owned()]);
}

#[gpui::test]
fn add_game_from_the_menu_adds_the_program_and_shows_its_row(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |config| config.games.allow.clear());
    keys(cx, "a");
    assert_eq!(count(cx, "Menu", "Add game"), 1, "A opens the menu");
    for item in ["blender.exe", "Code.exe", "PathOfExile.exe", "Browse…"] {
        assert_eq!(count(cx, "MenuItem", item), 1, "the item {item}");
    }
    keys(cx, "down enter");
    assert_eq!(count(cx, "Menu", "Add game"), 0, "the menu closed");
    let program = r"C:\Program Files\Microsoft VS Code\Code.exe";
    assert_eq!(config(&model, cx).games.allow, vec![program.to_owned()]);
    assert_eq!(count(cx, "ListItem", "Code.exe, Added"), 1);
    assert!(switch_on(cx, "Record Code.exe"));
    // Esc closes the menu, and the focus goes back to `Add game`.
    keys(cx, "a");
    keys(cx, "escape");
    assert_eq!(count(cx, "Menu", "Add game"), 0);
    assert_eq!(focused_name(cx).as_deref(), Some("Add game"));
    // `Browse…` uses the picker of the model: a quiet model opens none.
    click(cx, "add-game");
    keys(cx, "end enter");
    assert!(tree(cx).contains("Not in demo"));
    assert_eq!(config(&model, cx).games.allow.len(), 1);
}

#[gpui::test]
fn ignore_turns_the_recorded_game_off_and_ctrl_z_undoes_it(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |_| {});
    // The mock records Valorant (`sample_status`).
    assert_eq!(count(cx, "Button", "Ignore Valorant"), 1);
    click(cx, "ignore");
    assert_eq!(
        config(&model, cx).games.deny,
        vec![r"C:\Riot Games\Valorant".to_owned()]
    );
    assert!(!switch_on(cx, "Record Valorant"));
    let text = tree(cx);
    assert!(text.contains("\"Ignored\"") && text.contains("Undo"));
    keys(cx, "ctrl-z");
    assert!(config(&model, cx).games.deny.is_empty(), "Ctrl+Z undid it");
    assert!(switch_on(cx, "Record Valorant"));
    // The undo ends with its snackbar: a second Ctrl+Z changes nothing.
    click(cx, "ignore");
    cx.executor().advance_clock(Duration::from_secs(9));
    cx.run_until_parked();
    keys(cx, "ctrl-z");
    assert_eq!(config(&model, cx).games.deny.len(), 1);
}

#[gpui::test]
fn remove_and_del_take_an_added_program_away_with_undo(cx: &mut TestAppContext) {
    let own = GameOverride {
        microphone: Some(false),
        ..Default::default()
    };
    let (_, model, _, cx) = section(cx, "games", None, move |config| {
        config.games.allow = vec!["osu!.exe".into(), "game.exe".into()];
        config.games.overrides.insert("osu!.exe".into(), own);
    });
    click(cx, "game-entry:osu!.exe-remove");
    let games = config(&model, cx).games;
    assert_eq!(games.allow, vec!["game.exe".to_owned()]);
    assert!(
        !games.overrides.contains_key("osu!.exe"),
        "its settings go too: {games:?}"
    );
    assert!(tree(cx).contains("\"Removed\""));
    keys(cx, "ctrl-z");
    let games = config(&model, cx).games;
    assert_eq!(
        games.allow,
        vec!["osu!.exe".to_owned(), "game.exe".to_owned()]
    );
    assert!(
        games.overrides.contains_key("osu!.exe"),
        "Undo gives the settings back"
    );
    // Del on the switch of the row.
    click(cx, "game-entry:game.exe-switch");
    keys(cx, "delete");
    assert_eq!(config(&model, cx).games.allow, vec!["osu!.exe".to_owned()]);
    // The focus goes to the row in its place.
    assert!(focused_name(cx).is_some_and(|name| name.starts_with("Record ")));
}

#[gpui::test]
fn the_arrows_move_in_the_index_and_shift_f10_opens_more(cx: &mut TestAppContext) {
    let (_, _, _, cx) = section(cx, "games", None, |_| {});
    // A click on the switch turns Celeste off and gives the switch the focus.
    click(cx, "game-game:folder:d:\\games\\celeste-switch");
    assert!(!switch_on(cx, "Record Celeste"));
    assert_eq!(focused_name(cx).as_deref(), Some("Record Celeste"));
    keys(cx, "down");
    assert_eq!(focused_name(cx).as_deref(), Some("Record Counter-Strike 2"));
    keys(cx, "end");
    assert_eq!(focused_name(cx).as_deref(), Some("Record Valorant"));
    keys(cx, "home");
    assert_eq!(focused_name(cx).as_deref(), Some("Record Celeste"));
    keys(cx, "space");
    assert!(switch_on(cx, "Record Celeste"), "Space turns it on again");
    keys(cx, "shift-f10");
    assert_eq!(count(cx, "Menu", "More for Celeste"), 1);
    keys(cx, "escape");
    assert_eq!(count(cx, "Menu", "More for Celeste"), 0);
    assert_eq!(focused_name(cx).as_deref(), Some("Record Celeste"));
}

#[gpui::test]
fn a_game_gets_its_own_settings_in_its_panel(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |_| {});
    click(cx, "game-game:folder:d:\\games\\celeste-more-button");
    // The shutter of the menu ends before a click on its item (`GPUI-KIT.md`, Motion).
    settle(cx);
    click(cx, "game-game:folder:d:\\games\\celeste-more-menu-item-0");
    assert_eq!(count(cx, "Group", "Settings of Celeste"), 1);
    assert_eq!(
        count(cx, "List", "Index"),
        0,
        "the panel replaces the index"
    );
    let text = tree(cx);
    assert!(text.contains("Default is 30 s, the length in Clip."));
    assert!(text.contains("Default is Fluid, the profile in Clip."));
    // `Microphone` Off.
    let off = find(cx, "RadioButton", Some("Off"));
    assert!(!off.is_empty(), "the cells of Microphone");
    click(cx, "game-microphone-segment-1");
    let games = config(&model, cx).games;
    let own = games
        .overrides
        .get(r"D:\Games\Celeste")
        .cloned()
        .expect("the settings of Celeste");
    assert_eq!(own.microphone, Some(false));
    // Esc closes the panel and gives the focus back to the switch of its row; the arrows go
    // on from there. The row has the tag `Custom`.
    keys(cx, "escape");
    assert_eq!(count(cx, "Group", "Settings of Celeste"), 0);
    assert_eq!(focused_name(cx).as_deref(), Some("Record Celeste"));
    keys(cx, "down");
    assert_eq!(focused_name(cx).as_deref(), Some("Record Counter-Strike 2"));
    assert!(texts(cx).contains(&"CUSTOM".to_owned()), "{:?}", texts(cx));
    // `Reset` takes each row back to `Default`.
    click(cx, "game-game:folder:d:\\games\\celeste-more-button");
    keys(cx, "enter");
    click(cx, "game-panel-reset");
    assert!(
        !config(&model, cx)
            .games
            .overrides
            .contains_key(r"D:\Games\Celeste")
    );
}

#[gpui::test]
fn a_new_profile_of_the_recorded_game_restarts_the_buffer_and_other_changes_do_not(
    cx: &mut TestAppContext,
) {
    let (_, model, _, cx) = section(cx, "games", None, |_| {});
    let own = |model: &Entity<AppModel>, cx: &mut VisualTestContext, path: &str| {
        config(model, cx)
            .games
            .overrides
            .get(path)
            .cloned()
            .unwrap_or_default()
    };
    let restarts = |model: &Entity<AppModel>, cx: &mut VisualTestContext| {
        model.read_with(cx, |model, cx| model.buffer_restarts(cx))
    };
    // The microphone of the recorded game (the mock records Valorant): no restart.
    click(cx, "game-game:riot:valorant.live-more-button");
    keys(cx, "enter");
    click(cx, "game-microphone-segment-1");
    assert_eq!(
        own(&model, cx, r"C:\Riot Games\Valorant").microphone,
        Some(false)
    );
    assert!(!restarts(&model, cx), "the microphone restarts no buffer");
    assert!(!tree(cx).contains("Buffer restarts"));
    // The profile of a game that does not record: no restart.
    keys(cx, "escape");
    click(cx, "game-game:folder:d:\\games\\celeste-more-button");
    keys(cx, "enter");
    click(cx, "game-profile-segment-2");
    assert_eq!(
        own(&model, cx, r"D:\Games\Celeste").profile,
        Some(fn8_types::config::EncodeProfile::Sharp)
    );
    assert!(!restarts(&model, cx), "another game restarts no buffer");
    // The profile of the recorded game: `Buffer restarts`.
    keys(cx, "escape");
    click(cx, "game-game:riot:valorant.live-more-button");
    keys(cx, "enter");
    click(cx, "game-profile-segment-2");
    assert_eq!(
        own(&model, cx, r"C:\Riot Games\Valorant").profile,
        Some(fn8_types::config::EncodeProfile::Sharp)
    );
    assert!(tree(cx).contains("Buffer restarts"));
    assert!(restarts(&model, cx));
}

#[gpui::test]
fn the_search_finds_names_and_sources_and_esc_clears_it(cx: &mut TestAppContext) {
    let (_, _, _, cx) = section(cx, "games", None, |_| {});
    keys(cx, "/");
    assert_eq!(focused_name(cx).as_deref(), Some("Search games"));
    keys(cx, "h a");
    assert_eq!(index_rows(cx), vec!["Hades II, Steam".to_owned()]);
    // The mock has 10 scan games and the added program `osu!.exe`.
    assert!(tree(cx).contains("\"1/11\""), "{:?}", texts(cx));
    keys(cx, "escape");
    assert_eq!(index_rows(cx).len(), 11, "Esc clears the search");
    keys(cx, "ctrl-f r i o t");
    assert_eq!(
        index_rows(cx),
        vec![
            "League of Legends, Riot".to_owned(),
            "Valorant, Riot".to_owned()
        ],
        "the search finds a source"
    );
    keys(cx, "x");
    assert!(tree(cx).contains("No match"));
    click(cx, "game-clear");
    assert_eq!(index_rows(cx).len(), 11);
}

#[gpui::test]
fn no_games_and_a_missing_folder_show_their_states(cx: &mut TestAppContext) {
    let scan = GameScan {
        games: Vec::new(),
        missing_folders: vec![PathBuf::from(r"E:\Itch")],
    };
    let (_, model, _, cx) = section(cx, "games", Some(scan), |config| {
        config.games.folders = vec![PathBuf::from(r"E:\Itch")];
        config.games.allow.clear();
        config.games.overrides.clear();
    });
    let text = tree(cx);
    assert!(text.contains("No games"), "{:?}", texts(cx));
    assert!(text.contains("fn8 cannot open E:\\\\Itch, so its games are not in the index"));
    assert_eq!(count(cx, "Image", "Missing"), 1, "the warning mark");
    // The cross of the folder removes it, with `Undo`.
    assert_eq!(count(cx, "Button", r"Remove E:\Itch"), 1);
    click(cx, "folder-0-remove");
    assert!(config(&model, cx).games.folders.is_empty());
    keys(cx, "ctrl-z");
    assert_eq!(config(&model, cx).games.folders.len(), 1);
    // `Add folder` uses the picker of the model: a quiet model opens none.
    click(cx, "add-folder");
    assert!(tree(cx).contains("Not in demo"));
}

#[gpui::test]
fn the_keys_of_games_act_also_from_the_section_list_and_not_in_another_section(
    cx: &mut TestAppContext,
) {
    let (_, _, _, cx) = section(cx, "games", None, |_| {});
    click(cx, "section-games");
    keys(cx, "a");
    assert_eq!(count(cx, "Menu", "Add game"), 1, "A from the section list");
    keys(cx, "escape");
    keys(cx, "?");
    assert!(tree(cx).contains("\"Shift+F10\""), "the Keys list of Games");
    keys(cx, "escape");
    click(cx, "section-storage");
    keys(cx, "a");
    assert_eq!(count(cx, "Menu", "Add game"), 0, "A in Storage");
}

#[gpui::test]
fn auto_start_off_locks_the_scan_games(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |config| {
        config.games.allow = vec!["osu!.exe".into()];
    });
    click(cx, "auto-start");
    assert!(!config(&model, cx).games.auto_arm);
    let text = tree(cx);
    assert!(text.contains("Auto start is off, so only an added program that is on starts"));
    // The switch of a scan game takes no click; an added program keeps its switch.
    click(cx, "game-game:riot:valorant.live-switch");
    assert!(config(&model, cx).games.deny.is_empty());
    click(cx, "game-entry:osu!.exe-switch");
    assert_eq!(config(&model, cx).games.deny, vec!["osu!.exe".to_owned()]);
}

#[gpui::test]
fn games_idles_with_no_input(cx: &mut TestAppContext) {
    let (_, _, _, cx) = section(cx, "games", None, |_| {});
    cx.simulate_accessibility_activation();
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    let before = frame_number(cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(frame_number(cx), before, "Games drew frames while idle");
}

// ---------- Highlights ----------

#[gpui::test]
fn highlights_off_has_2_rows_and_the_first_use_opens_the_help_of_reads(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "highlights", None, |_| {});
    assert!(!switch_on(cx, "Save highlights"), "off by default");
    assert_eq!(find(cx, "Switch", Some("Kill")).len(), 0);
    assert!(tree(cx).contains("Own recording only"));
    click(cx, "save-highlights");
    assert!(config(&model, cx).highlights.enabled);
    assert_eq!(focused_name(cx).as_deref(), Some("Help: Reads"));
    for kind in ["Kill", "Multi-kill", "Ace", "Clutch", "Death"] {
        assert_eq!(count(cx, "Switch", kind), 1, "the kind {kind}");
    }
    assert_eq!(count(cx, "List", "Games with highlights"), 1);
    assert!(switch_on(cx, "Highlights in Valorant"));
    // The second use opens no help.
    click(cx, "save-highlights");
    click(cx, "save-highlights");
    assert_ne!(focused_name(cx).as_deref(), Some("Help: Reads"));
    // A game switch writes `games_off`.
    click(cx, "highlight-Overwatch 2-switch");
    assert_eq!(
        config(&model, cx).highlights.games_off,
        vec!["Overwatch 2".to_owned()]
    );
    assert_eq!(count(cx, "ListItem", "Overwatch 2, off"), 1);
}

#[gpui::test]
fn no_detection_shows_with_turn_off(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "highlights", None, |config| {
        config.highlights.enabled = true;
    });
    send_status(&model, cx, lost_status());
    let text = tree(cx);
    assert!(text.contains("No detection"));
    // The time is local: the PC of the owner and the CI have other time zones.
    let now = config(&model, cx);
    let expected = fn8_view::highlights::lost_bar(
        Some(&lost_status().highlights),
        Some(&now.highlights),
        fn8_app::model::local_offset_min(),
    )
    .expect("the bar")
    .detail;
    assert!(text.contains(&expected), "{expected}: {:?}", texts(cx));
    assert_eq!(
        count(cx, "ListItem", "Valorant, no detection"),
        1,
        "{:?}",
        index_rows(cx)
    );
    assert_eq!(count(cx, "Button", "Turn off"), 1);
    click(cx, "highlights-lost-turn-off");
    assert_eq!(
        config(&model, cx).highlights.games_off,
        vec!["Valorant".to_owned()]
    );
}

// ---------- Storage ----------

#[gpui::test]
fn storage_shows_the_folder_the_cap_and_no_disk_bar(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = section(cx, "storage", None, |config| {
        config.storage.cap_bytes = None;
    });
    let text = tree(cx);
    assert!(text.contains("No storage cap is set, so fn8 never deletes clips."));
    assert!(!switch_on(cx, "Cap"));
    click(cx, "cap");
    assert_eq!(config(&model, cx).storage.cap_bytes, Some(50_000_000_000));
    assert!(tree(cx).contains("Over the cap, fn8 moves the oldest clips"));
    // `Open` opens the folder through the backend; `Change` uses the picker of the model.
    click(cx, "folder-open");
    assert_eq!(mock.audit_log().opened_folders.len(), 1);
    click(cx, "folder-change");
    assert!(tree(cx).contains("Not in demo"));
    // The bar of the drive shows in the Library only (`Settings.svelte` has none here).
    let mut status = fn8_ui::backend::sample_status();
    status.disk.state = fn8_types::ipc::DiskState::Low;
    send_status(&model, cx, status);
    assert!(!tree(cx).contains("Disk low"));
}

#[gpui::test]
fn the_storage_cap_takes_its_largest_value_and_never_wraps(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "storage", None, |config| {
        config.storage.cap_bytes = Some(50_000_000_000);
    });
    // 1 GB more than a cap of bytes in a `u64` can hold: the field takes its largest value, the
    // largest whole GB that the config file holds (a TOML integer is an `i64`).
    click(cx, "number-Cap in GB");
    keys(cx, "ctrl-a 1 8 4 4 6 7 4 4 0 7 4 enter");
    assert!(!model.read_with(cx, |model, cx| model.config_not_saved(cx)));
    let cap = config(&model, cx).storage.cap_bytes.expect("a cap");
    assert_eq!(cap, 9_223_372_036_000_000_000);
    // An empty field gives 50 GB (`valueAsNumber || 50`).
    click(cx, "number-Cap in GB");
    keys(cx, "ctrl-a backspace enter");
    assert_eq!(config(&model, cx).storage.cap_bytes, Some(50_000_000_000));
}

#[gpui::test]
fn the_highlights_cap_follows_the_svelte_rules(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "highlights", None, |config| {
        config.highlights.enabled = true;
        config.highlights.cap_bytes = 10_000_000_000;
    });
    // An empty field is 0, and `setCap` makes it the least cap: 1 GB.
    click(cx, "number-Cap in GB");
    keys(cx, "ctrl-a backspace enter");
    assert_eq!(config(&model, cx).highlights.cap_bytes, 1_000_000_000);
    // A cap above 100 GB is 100 GB.
    click(cx, "number-Cap in GB");
    keys(cx, "ctrl-a 1 5 0 enter");
    assert_eq!(config(&model, cx).highlights.cap_bytes, 100_000_000_000);
}

#[gpui::test]
fn highlights_and_storage_idle_with_no_input(cx: &mut TestAppContext) {
    for slug in ["highlights", "storage"] {
        let (_, _, _, cx) = section(cx, slug, None, |config| {
            config.highlights.enabled = true;
        });
        cx.simulate_accessibility_activation();
        cx.executor().advance_clock(Duration::from_secs(10));
        cx.run_until_parked();
        let before = frame_number(cx);
        cx.executor().advance_clock(Duration::from_secs(10));
        cx.run_until_parked();
        assert_eq!(frame_number(cx), before, "{slug} drew frames while idle");
    }
}

// ---------- The fixes of WP-GP10F: Games ----------

#[gpui::test]
fn a_second_click_on_add_game_closes_its_menu(cx: &mut TestAppContext) {
    let (_, _, _, cx) = section(cx, "games", None, |_| {});
    click(cx, "add-game");
    assert_eq!(count(cx, "Menu", "Add game"), 1);
    click(cx, "add-game");
    assert_eq!(
        count(cx, "Menu", "Add game"),
        0,
        "the second click closes it"
    );
    // The same for `More`, after the close motion of `Add game`: its menu covers the `...`
    // of the first row while it runs.
    settle(cx);
    click(cx, "game-game:folder:d:\\games\\celeste-more-button");
    assert_eq!(count(cx, "Menu", "More for Celeste"), 1);
    click(cx, "game-game:folder:d:\\games\\celeste-more-button");
    assert_eq!(count(cx, "Menu", "More for Celeste"), 0);
}

#[gpui::test]
fn up_in_the_menu_goes_on_to_the_last_item(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |config| config.games.allow.clear());
    // The first item is active; Up goes on to `Browse…`, whose picker a quiet model blocks.
    keys(cx, "a up enter");
    assert!(tree(cx).contains("Not in demo"));
    assert!(
        config(&model, cx).games.allow.is_empty(),
        "no program added"
    );
}

#[gpui::test]
fn shift_f10_then_del_removes_nothing_behind_the_menu(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |config| {
        config.games.allow = vec!["osu!.exe".into()];
    });
    click(cx, "game-entry:osu!.exe-switch");
    click(cx, "game-entry:osu!.exe-switch");
    keys(cx, "shift-f10");
    assert_eq!(count(cx, "Menu", "More for osu!.exe"), 1);
    keys(cx, "delete pagedown");
    assert_eq!(config(&model, cx).games.allow, vec!["osu!.exe".to_owned()]);
    assert_eq!(count(cx, "Menu", "More for osu!.exe"), 1, "the menu stays");
    keys(cx, "escape a");
    assert_eq!(count(cx, "Menu", "Add game"), 1, "A opens Add game");
}

#[gpui::test]
fn more_then_a_scroll_then_a_opens_add_game(cx: &mut TestAppContext) {
    let (_, _, _, cx) = section(cx, "games", Some(many_games(200)), |config| {
        config.games.allow.clear();
    });
    click(cx, "game-game:steam:1-more-button");
    assert_eq!(count(cx, "Menu", "More for Game 001"), 1);
    let at = common::center(cx, "game-row-8");
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-1600.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert_eq!(count(cx, "Menu", "More for Game 001"), 0, "its row left");
    keys(cx, "a");
    assert_eq!(count(cx, "Menu", "Add game"), 1, "A opens Add game");
}

#[gpui::test]
fn the_index_is_1_tab_stop(cx: &mut TestAppContext) {
    let (_, _, _, cx) = section(cx, "games", None, |config| {
        config.games.allow = vec!["osu!.exe".into()];
        config.games.deny.clear();
    });
    keys(cx, "/ tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Add game"));
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Record Celeste"));
    keys(cx, "tab");
    let next = focused_name(cx).unwrap_or_default();
    for inside in ["Record ", "Remove ", "More for "] {
        assert!(
            !next.starts_with(inside),
            "a second Tab stop in the index: {next}"
        );
    }
    // Back in the index, the row with the focus is the Tab stop.
    keys(cx, "shift-tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Record Celeste"));
    keys(cx, "end shift-tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Add game"));
    keys(cx, "tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Record Valorant"));
}

#[gpui::test]
fn a_locked_switch_keeps_the_focus_and_takes_no_change(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |config| {
        config.games.auto_arm = false;
        config.games.allow.clear();
    });
    keys(cx, "/ tab tab");
    assert_eq!(focused_name(cx).as_deref(), Some("Record Celeste"));
    keys(cx, "space down");
    assert!(
        config(&model, cx).games.deny.is_empty(),
        "Space changes nothing"
    );
    assert_eq!(focused_name(cx).as_deref(), Some("Record Counter-Strike 2"));
    keys(cx, "shift-f10");
    assert_eq!(count(cx, "Menu", "More for Counter-Strike 2"), 1);
}

#[gpui::test]
fn no_key_of_the_lists_acts_behind_the_keys_list(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |config| {
        config.games.allow = vec!["osu!.exe".into()];
    });
    // 2 clicks: the switch of the row has the focus, and the program is on again.
    click(cx, "game-entry:osu!.exe-switch");
    click(cx, "game-entry:osu!.exe-switch");
    keys(cx, "?");
    assert!(model.read_with(cx, |model, cx| model.popups(cx).keys));
    keys(cx, "delete shift-f10 down");
    assert_eq!(config(&model, cx).games.allow, vec!["osu!.exe".to_owned()]);
    assert_eq!(count(cx, "Menu", "More for osu!.exe"), 0);
    assert_eq!(focused_name(cx).as_deref(), Some("Record osu!.exe"));
}

#[gpui::test]
fn no_arrow_of_the_highlights_list_acts_behind_the_keys_list(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "highlights", None, |config| {
        config.highlights.enabled = true;
    });
    click(cx, "highlight-Overwatch 2-switch");
    click(cx, "highlight-Overwatch 2-switch");
    let first = focused_name(cx);
    assert_eq!(first.as_deref(), Some("Highlights in Overwatch 2"));
    keys(cx, "?");
    assert!(model.read_with(cx, |model, cx| model.popups(cx).keys));
    keys(cx, "up");
    assert_eq!(focused_name(cx), first);
    keys(cx, "escape up");
    assert_eq!(
        focused_name(cx).as_deref(),
        Some("Highlights in Valorant"),
        "Up moves after the Keys list closed"
    );
}

#[gpui::test]
fn a_failed_write_shows_no_removed(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("fn8-app-gp10f-{}", std::process::id()));
    std::fs::remove_dir_all(&folder).ok();
    std::fs::create_dir_all(&folder).expect("the temp folder");
    let file = folder.join("config.toml");
    let mock =
        MockBackend::with_config_path(file.clone(), Arc::new(fn8_ui::RecordingRecycler::new()));
    let mut config_file = mock.read_config().expect("the default config");
    config_file.games.allow = vec!["osu!.exe".into(), "game.exe".into()];
    mock.write_config(&config_file).expect("the first file");
    let (_, model, view, cx) = app_on(cx, Arc::new(mock), Route::Library, false);
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    go(cx, &view, Route::settings(Some("games")));
    // The detail of the snackbar that shows.
    let snack_detail = |model: &Entity<AppModel>, cx: &mut VisualTestContext| {
        model.read_with(cx, |model, cx| {
            model
                .snack(cx)
                .and_then(|snack| snack.detail.clone())
                .map(|detail| detail.to_string())
        })
    };
    // A write that works shows `Removed`.
    click(cx, "game-entry:game.exe-remove");
    assert!(tree(cx).contains("\"Removed\""));
    assert_eq!(snack_detail(&model, cx).as_deref(), Some("game.exe"));
    assert_eq!(config(&model, cx).games.allow, vec!["osu!.exe".to_owned()]);
    // Another program holds the file: the write fails (its `.part` file is a folder).
    std::fs::create_dir_all(file.with_extension("toml.part")).expect("the blocking folder");
    click(cx, "game-entry:osu!.exe-remove");
    assert!(model.read_with(cx, |model, cx| model.config_not_saved(cx)));
    assert_ne!(
        snack_detail(&model, cx).as_deref(),
        Some("osu!.exe"),
        "Removed of a write that failed"
    );
    std::fs::remove_dir_all(&folder).ok();
}

// ---------- The second round (WP-GP19) ----------

/// The section `name` of the Settings of `view` as `S` (Settings built it).
fn section_of<S: 'static>(
    cx: &mut VisualTestContext,
    view: &Entity<AppView>,
    name: &str,
) -> Entity<S> {
    view.read_with(cx, |view, cx| {
        view.screen_view(fn8_app::shell::ScreenId::Settings)
            .cloned()
            .and_then(|settings| settings.downcast::<SettingsView>().ok())
            .and_then(|settings| settings.read(cx).section_of(name).cloned())
    })
    .and_then(|section| section.downcast::<S>().ok())
    .expect("the section")
}

/// The text and the detail of the snackbar.
fn snack(model: &Entity<AppModel>, cx: &mut VisualTestContext) -> Option<String> {
    model.read_with(cx, |model, cx| {
        model.snack(cx).map(|snack| {
            format!(
                "{} {}",
                snack.text,
                snack.detail.clone().unwrap_or_default()
            )
        })
    })
}

#[gpui::test]
fn a_folder_that_cannot_hold_games_is_refused(cx: &mut TestAppContext) {
    let (_, model, view, cx) = section(cx, "games", None, |_| {});
    let games = section_of::<GamesSection>(cx, &view, "Games");
    let before = config(&model, cx).games.folders;
    cx.update(|window, cx| {
        games.update(cx, |games, cx| {
            games.folder_picked(PathBuf::from(r"C:\Windows"), false, window, cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(snack(&model, cx).as_deref(), Some("Not a game folder "));
    assert_eq!(config(&model, cx).games.folders, before);
}

#[gpui::test]
fn a_folder_in_the_list_gets_the_focus(cx: &mut TestAppContext) {
    let (_, model, view, cx) = section(cx, "games", None, |config| {
        config.games.folders = vec![PathBuf::from(r"D:\Games")];
    });
    let games = section_of::<GamesSection>(cx, &view, "Games");
    cx.update(|window, cx| {
        games.update(cx, |games, cx| {
            games.folder_picked(PathBuf::from(r"d:\games\"), true, window, cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(focused_name(cx).as_deref(), Some(r"Remove D:\Games"));
    assert_eq!(
        config(&model, cx).games.folders,
        vec![PathBuf::from(r"D:\Games")]
    );
    assert_eq!(snack(&model, cx), None);
}

/// A kept section: the check of a folder that ends after the user left Games moves no focus
/// into the hidden section (AREA review, finding 4).
#[gpui::test]
fn a_folder_check_that_ends_after_the_leave_moves_no_focus(cx: &mut TestAppContext) {
    let (_, _, view, cx) = section(cx, "games", None, |config| {
        config.games.folders = vec![PathBuf::from(r"D:\Games")];
    });
    let games = section_of::<GamesSection>(cx, &view, "Games");
    go(cx, &view, Route::Library);
    // The focus right after the reply, in the same update: the next frame of the shell gives a
    // focus on an element that does not draw back to the screen, which would hide the move.
    let kept = cx.update(|window, cx| {
        let before = window.focused(cx);
        games.update(cx, |games, cx| {
            games.folder_picked(PathBuf::from(r"d:\games\"), true, window, cx)
        });
        window.focused(cx) == before
    });
    assert!(kept, "the focus moved into a hidden section");
}

#[gpui::test]
fn the_panel_of_a_game_opens_with_the_focus_on_length(cx: &mut TestAppContext) {
    let (_, _, _, cx) = section(cx, "games", None, |_| {});
    click(cx, "game-game:folder:d:\\games\\celeste-more-button");
    keys(cx, "enter");
    assert_eq!(count(cx, "Group", "Settings of Celeste"), 1);
    assert_eq!(focused_name(cx).as_deref(), Some("Length"));
}

/// With motion on, as for the owner: `A` opens `Add game` after the read of its programs, and
/// Shift+F10 opens `More` of a row; each menu shows after its shutter.
#[gpui::test]
fn with_motion_on_the_menus_of_games_open(cx: &mut TestAppContext) {
    let (_, _, _, cx) = section(cx, "games", None, |_| {});
    cx.update(|_, cx| cx.set_reduce_motion(false));
    keys(cx, "a");
    settle(cx);
    assert_eq!(count(cx, "Menu", "Add game"), 1, "A");
    keys(cx, "escape");
    settle(cx);
    assert_eq!(count(cx, "Menu", "Add game"), 0, "Esc");
    click(cx, "game-game:folder:d:\\games\\celeste-switch");
    keys(cx, "shift-f10");
    settle(cx);
    assert_eq!(count(cx, "Menu", "More for Celeste"), 1, "Shift+F10");
}

/// The decision of the integrator: `Removed` shows also when the user left Games before the
/// write ended (Svelte shows it: its snackbar is global).
#[gpui::test]
fn removed_shows_also_after_a_leave_before_the_write_ended(cx: &mut TestAppContext) {
    let (_, model, view, cx) = section(cx, "games", None, |config| {
        config.games.allow = vec!["osu!.exe".into()];
    });
    let games = section_of::<GamesSection>(cx, &view, "Games");
    cx.update(|window, cx| {
        games.update(cx, |games, cx| games.remove("entry:osu!.exe", window, cx));
        view.update(cx, |app, cx| app.navigate(Route::Library, window, cx));
    });
    cx.run_until_parked();
    assert_eq!(snack(&model, cx).as_deref(), Some("Removed osu!.exe"));
    assert!(config(&model, cx).games.allow.is_empty());
}

/// A leave of Games ends the place in the index: the next open starts at the top (Svelte
/// builds the section again).
#[gpui::test]
fn the_index_starts_at_the_top_after_a_leave(cx: &mut TestAppContext) {
    let (_, _, view, cx) = section(cx, "games", Some(many_games(200)), |config| {
        config.games.allow.clear();
    });
    let at = common::center(cx, "game-row-8");
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(-1600.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("game-row-0").is_none(),
        "the index scrolled"
    );
    go(cx, &view, Route::Library);
    go(cx, &view, Route::settings(Some("games")));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("game-row-0").is_some(),
        "the index kept its place after a leave"
    );
}

/// `Change` of Storage with a picked folder (the answer of a quiet picker): the config gets
/// it, `Folder changed` shows, and `Open` opens it.
#[gpui::test]
fn change_of_storage_takes_the_picked_folder(cx: &mut TestAppContext) {
    let (mock, model, _, cx) = section(cx, "storage", None, |_| {});
    let folder = PathBuf::from(r"D:\Clips");
    cx.update(|_, cx| model.update(cx, |model, _| model.set_sample_pick(Some(folder.clone()))));
    click(cx, "folder-change");
    assert_eq!(config(&model, cx).storage.folder.as_ref(), Some(&folder));
    assert_eq!(snack(&model, cx).as_deref(), Some("Folder changed "));
    click(cx, "folder-open");
    assert_eq!(mock.audit_log().opened_folders.last(), Some(&folder));
}

/// `Browse…` of `Add game` with a picked program (the answer of a quiet picker): its row
/// shows, added and on.
#[gpui::test]
fn browse_adds_the_picked_program(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |config| config.games.allow.clear());
    let program = PathBuf::from(r"D:\Tools\Celeste64.exe");
    cx.update(|_, cx| model.update(cx, |model, _| model.set_sample_pick(Some(program.clone()))));
    keys(cx, "a end enter");
    assert_eq!(
        config(&model, cx).games.allow,
        vec![program.to_string_lossy().into_owned()]
    );
    assert_eq!(count(cx, "ListItem", "Celeste64.exe, Added"), 1);
    assert!(switch_on(cx, "Record Celeste64.exe"));
}

/// A failed write of `Save highlights` opens no tip of `Reads`: the first use counts only
/// after a good write (`if (!(await save(..)) || !on) return` of `setEnabled`).
#[gpui::test]
fn a_failed_write_of_save_highlights_opens_no_tip(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("fn8-app-gp19-{}", std::process::id()));
    std::fs::remove_dir_all(&folder).ok();
    std::fs::create_dir_all(&folder).expect("the temp folder");
    let file = folder.join("config.toml");
    let mock =
        MockBackend::with_config_path(file.clone(), Arc::new(fn8_ui::RecordingRecycler::new()));
    mock.write_config(&mock.read_config().expect("the default config"))
        .expect("the first file");
    let (_, model, view, cx) = app_on(cx, Arc::new(mock), Route::Library, false);
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    go(cx, &view, Route::settings(Some("highlights")));
    // Another program holds the file: the write fails (its `.part` file is a folder).
    std::fs::create_dir_all(file.with_extension("toml.part")).expect("the blocking folder");
    click(cx, "save-highlights");
    assert!(model.read_with(cx, |model, cx| model.config_not_saved(cx)));
    assert_ne!(
        focused_name(cx).as_deref(),
        Some("Help: Reads"),
        "the tip of Reads opened after a failed write"
    );
    std::fs::remove_dir_all(&folder).ok();
}

// ---------- The GPU: pictures in hidden windows (`--ignored`) ----------

/// The longest time of the pictures: under the 60 s of the GPU rule of the owner.
const GPU_BUDGET: Duration = Duration::from_secs(45);

/// A state of a picture: the section, the change of the config, the scan and the status, and
/// the keys that the picture presses after the section opened.
struct Shot {
    name: &'static str,
    slug: &'static str,
    config: fn(&mut Config),
    scan: Option<fn() -> GameScan>,
    status: Option<fn() -> Status>,
    keys: &'static [&'static str],
}

/// The settings of the pictures of Games: a folder, an added program, a game with its own
/// settings.
fn games_config(config: &mut Config) {
    config.games.folders = vec![PathBuf::from(r"D:\Games")];
    config.games.allow = vec![r"D:\Games\osu!\osu!.exe".into()];
    config.games.deny = vec![r"D:\SteamLibrary\steamapps\common\Hades II".into()];
    let own = GameOverride {
        clip_seconds: Some(60),
        microphone: Some(false),
        ..Default::default()
    };
    config
        .games
        .overrides
        .insert(r"D:\Games\Celeste".into(), own);
}

/// The scan of a folder on a drive that is not connected.
fn missing_scan() -> GameScan {
    let mut scan = fn8_ui::backend::sample_game_scan();
    scan.missing_folders = vec![PathBuf::from(r"E:\Itch")];
    scan
}

/// The settings of the picture of a missing folder.
fn missing_config(config: &mut Config) {
    games_config(config);
    config.games.folders.push(PathBuf::from(r"E:\Itch"));
}

/// The status with `No detection` in Valorant.
fn lost_status() -> Status {
    let mut status = fn8_ui::backend::sample_status();
    status.highlights = HighlightsStatus {
        state: DetectionState::Lost,
        lost: Some(LostDetection {
            game: "Valorant".into(),
            reason: LostReason::PictureShape,
            since_ms: 1_796_675_405_000,
        }),
    };
    status
}

/// The states of the brief (acceptance 5).
const SHOTS: &[Shot] = &[
    Shot {
        name: "games",
        slug: "games",
        config: games_config,
        scan: None,
        status: None,
        keys: &[],
    },
    Shot {
        name: "games-add",
        slug: "games",
        config: games_config,
        scan: None,
        status: None,
        keys: &["a"],
    },
    Shot {
        name: "games-panel",
        slug: "games",
        config: games_config,
        scan: None,
        status: None,
        // `Add game`, Esc, Tab to the switch of the first row, Shift+F10, `Settings`.
        keys: &["a", "escape", "tab", "shift-f10", "enter"],
    },
    Shot {
        name: "games-missing",
        slug: "games",
        config: missing_config,
        scan: Some(missing_scan),
        status: None,
        keys: &[],
    },
    Shot {
        name: "highlights-off",
        slug: "highlights",
        config: |_| {},
        scan: None,
        status: None,
        keys: &[],
    },
    Shot {
        name: "highlights-on",
        slug: "highlights",
        config: |config| config.highlights.enabled = true,
        scan: None,
        status: None,
        keys: &[],
    },
    Shot {
        name: "highlights-lost",
        slug: "highlights",
        config: |config| config.highlights.enabled = true,
        scan: None,
        status: Some(lost_status),
        keys: &[],
    },
    Shot {
        name: "storage",
        slug: "storage",
        config: |_| {},
        scan: None,
        status: None,
        keys: &[],
    },
];

/// The options of a hidden window of `width` x `height` (no show, no focus, no caption).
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

/// Wait `ms` on the clock of the app.
async fn pause(cx: &mut gpui::AsyncApp, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}

/// Draw until 2 frames in a row paint the same quads (at most 12), then read the picture. A
/// hidden window gets no frame callback, so a motion (the shutter of a kit menu, the pill of a
/// switch) moves only in a draw of each view: with `last_draw`, the shutter of a menu (150 ms)
/// ends first and a refresh draws each view at its end.
async fn settled(
    window: gpui::AnyWindowHandle,
    last_draw: bool,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<(image::RgbaImage, Vec<gpui::Quad>, Vec<gpui::Underline>)> {
    let mut last: Option<Vec<gpui::Bounds<gpui::ScaledPixels>>> = None;
    for _ in 0..12 {
        pause(cx, 16).await;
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
    if last_draw {
        pause(cx, 160).await;
    }
    let (image, quads, underlines) = window.update(cx, |_, window, cx| {
        if last_draw {
            window.refresh();
            window.draw(cx).clear(cx);
        }
        (
            window.render_to_image(),
            window.painted_quads(),
            window.painted_underlines(),
        )
    })?;
    Ok((image?, quads, underlines))
}

/// Draw `shot` in a hidden window of `width` x `height`, save the picture and check its look.
async fn shoot(
    shot: &Shot,
    width: u32,
    height: u32,
    dark: bool,
    cx: &mut gpui::AsyncApp,
) -> gpui::Result<Vec<String>> {
    let theme_name = if dark { "dark" } else { "light" };
    cx.update(|cx| fn8_app::theme::Theme::set(dark, cx));
    let mock = common::themed_mock(dark);
    let mut config = mock.read_config().expect("the mock config");
    (shot.config)(&mut config);
    mock.write_config(&config).expect("the mock writes");
    let backend = Arc::new(mock);
    let scan = shot.scan.map(|scan| scan());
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
            if let Some(scan) = scan {
                model.update(cx, |model, _| model.set_sample_games(Ok(scan)));
            }
            cx.open_window(hidden(width, height), move |window, cx| {
                cx.new(|cx| AppView::new(model, Route::Library, false, window, cx))
            })
        })
        .await?;
    fn8_app::shell::size_hidden_windows(width, height);
    for _ in 0..100 {
        let ready = window.update(cx, |view, _, cx| view.model().read(cx).config(cx).is_some())?;
        if ready {
            break;
        }
        pause(cx, 30).await;
    }
    window.update(cx, |view, window, cx| {
        let model = view.model().clone();
        model.update(cx, |model, cx| model.close_snack(cx));
        if let Some(status) = shot.status.map(|status| status()) {
            model.update(cx, |model, cx| {
                model.handle_event(
                    AppEvent::Ui(UiEvent::Status {
                        status: Some(status),
                    }),
                    cx,
                )
            });
        }
        view.navigate(route, window, cx);
    })?;
    let any: gpui::AnyWindowHandle = window.into();
    settled(any, false, cx).await?;
    for key in shot.keys {
        // The untyped handle: a key handler may update the root view.
        any.update(cx, |_, window, cx| {
            window.dispatch_keystroke(gpui::Keystroke::parse(key).expect("a key"), cx);
        })?;
        settled(any, false, cx).await?;
    }
    let (image, quads, underlines) = settled(any, true, cx).await?;
    let name = format!("settings-{}-{width}x{height}-{theme_name}", shot.name);
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui");
    std::fs::create_dir_all(&out)?;
    image.save(out.join(format!("{name}.png")))?;
    let found: Vec<String> =
        fn8_app::shot::hue_failures(image.as_raw(), image.width(), image.height(), &[])
            .into_iter()
            .chain(fn8_app::shot::picture_failures(image.as_raw()))
            .chain(fn8_app::shot::scene_failures(&quads, &underlines))
            .map(|failure| format!("{name}: {failure}"))
            .collect();
    println!("{name}: {} quads, {} failures", quads.len(), found.len());
    any.update(cx, |_, window, _| window.remove_window())?;
    Ok(found)
}

/// The GPU run: hidden windows only, under 60 s. Each state of [`SHOTS`] dark and light at
/// 1280 x 800, and `games` dark at 2560 x 1440. The pictures go to
/// `scratch/gpui/settings-<state>-<width>x<height>-<theme>.png`.
///
/// `scripts/low.cmd cargo test -p fn8-app --test screens -- --ignored gpu_settings_storage`
#[test]
#[ignore]
fn gpu_settings_storage_games_highlights_pictures() {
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
                let mut runs: Vec<(&Shot, u32, u32, bool)> = Vec::new();
                for shot in SHOTS {
                    runs.push((shot, 1280, 800, true));
                    runs.push((shot, 1280, 800, false));
                }
                runs.push((&SHOTS[0], 2560, 1440, true));
                for (shot, width, height, dark) in runs {
                    if start.elapsed() > GPU_BUDGET {
                        all.push("the run took too long".to_owned());
                        break;
                    }
                    match shoot(shot, width, height, dark, cx).await {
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
