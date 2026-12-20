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
use fn8_app::shell::{AppView, Route};
use fn8_types::config::{Config, GameOverride};
use fn8_types::highlight::{HighlightsStatus, LostDetection, LostReason};
use fn8_types::ipc::{DiskState, DiskStatus, Status};
use fn8_ui::types::UiEvent;
use fn8_ui::{AppEvent, Backend, GameScan, MockBackend};
use gpui::{
    Entity, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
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

/// A scan of `count` games from Steam, named `Game 001` and up.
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
    let (_, _, _, cx) = section(cx, "games", Some(many_games(200)), |_| {});
    let rows = index_rows(cx);
    assert!(
        (10..=24).contains(&rows.len()),
        "the index built {} rows of 200",
        rows.len()
    );
    assert!(rows.contains(&"Game 001, Steam".to_owned()));
    assert!(tree(cx).contains("\"200\""), "the count of the index");
    // The list fills the pane down to the status bar.
    let list = cx.debug_bounds("game-row-0").expect("the first row");
    let bar = cx.debug_bounds("statusbar").expect("the status bar");
    assert!(list.top() < bar.top());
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
        !rows.contains(&"Game 001, Steam".to_owned()),
        "the first row left the view"
    );
    assert!(
        rows.contains(&"Game 060, Steam".to_owned()),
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
    let (_, model, _, cx) = section(cx, "games", None, |_| {});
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
    let mut own = GameOverride::default();
    own.microphone = Some(false);
    let (_, model, _, cx) = section(cx, "games", None, move |config| {
        config.games.allow = vec!["osu!.exe".into(), "game.exe".into()];
        config.games.overrides.insert("osu!.exe".into(), own);
    });
    click(cx, "game-entry:osu!.exe-remove");
    let games = config(&model, cx).games;
    assert_eq!(games.allow, vec!["game.exe".to_owned()]);
    assert!(games.overrides.is_empty(), "its settings go too");
    assert!(tree(cx).contains("\"Removed\""));
    keys(cx, "ctrl-z");
    let games = config(&model, cx).games;
    assert_eq!(games.allow, vec!["osu!.exe".to_owned(), "game.exe".to_owned()]);
    assert_eq!(games.overrides.len(), 1, "Undo gives the settings back");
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
    click(cx, "game-game:folder:d:\\games\\celeste-more");
    click(cx, "game-game:folder:d:\\games\\celeste-more-menu-item-0");
    assert_eq!(count(cx, "Group", "Settings of Celeste"), 1);
    assert_eq!(count(cx, "List", "Index"), 0, "the panel replaces the index");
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
    // Esc closes the panel; the row has the tag `Custom` with its settings in the title.
    keys(cx, "escape");
    assert_eq!(count(cx, "Group", "Settings of Celeste"), 0);
    assert!(tree(cx).to_lowercase().contains("custom"));
    // `Reset` takes each row back to `Default`.
    click(cx, "game-game:folder:d:\\games\\celeste-more");
    keys(cx, "enter");
    click(cx, "game-panel-reset");
    assert!(config(&model, cx).games.overrides.is_empty());
}

#[gpui::test]
fn a_new_length_of_the_recorded_game_restarts_the_buffer(cx: &mut TestAppContext) {
    let (_, model, _, cx) = section(cx, "games", None, |_| {});
    click(cx, "game-game:riot:valorant.live-more");
    keys(cx, "enter");
    click(cx, "game-profile-segment-2");
    assert_eq!(
        config(&model, cx)
            .games
            .overrides
            .get(r"C:\Riot Games\Valorant")
            .and_then(|own| own.profile),
        Some(fn8_types::config::EncodeProfile::Sharp)
    );
    assert!(tree(cx).contains("Buffer restarts"));
    assert!(model.read_with(cx, |model, cx| model.buffer_restarts(cx)));
}

#[gpui::test]
fn the_search_finds_names_and_sources_and_esc_clears_it(cx: &mut TestAppContext) {
    let (_, _, _, cx) = section(cx, "games", None, |_| {});
    keys(cx, "/");
    assert_eq!(focused_name(cx).as_deref(), Some("Search games"));
    keys(cx, "h a");
    assert_eq!(index_rows(cx), vec!["Hades II, Steam".to_owned()]);
    assert!(tree(cx).contains("\"1/10\""));
    keys(cx, "escape");
    assert_eq!(index_rows(cx).len(), 10, "Esc clears the search");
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
    assert_eq!(index_rows(cx).len(), 10);
}

#[gpui::test]
fn no_games_and_a_missing_folder_show_their_states(cx: &mut TestAppContext) {
    let scan = GameScan {
        games: Vec::new(),
        missing_folders: vec![PathBuf::from(r"E:\Itch")],
    };
    let (_, model, _, cx) = section(cx, "games", Some(scan), |config| {
        config.games.folders = vec![PathBuf::from(r"E:\Itch")];
    });
    let text = tree(cx);
    assert!(text.contains("No games"));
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
    keys(cx, "shift-/");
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
fn highlights_off_has_2_rows_and_the_first_use_opens_the_help_of_reads(
    cx: &mut TestAppContext,
) {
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
    let mut status = fn8_ui::backend::sample_status();
    status.highlights = HighlightsStatus {
        lost: Some(LostDetection {
            game: "Valorant".into(),
            reason: LostReason::PictureShape,
            since_ms: 1_796_675_405_000,
        }),
        ..Default::default()
    };
    send_status(&model, cx, status);
    let text = tree(cx);
    assert!(text.contains("No detection"));
    assert!(text.contains("Valorant · 20:30"));
    assert_eq!(count(cx, "ListItem", "Valorant, no detection"), 1);
    assert_eq!(count(cx, "Button", "Turn off"), 1);
    click(cx, "highlights-lost-turn-off");
    assert_eq!(
        config(&model, cx).highlights.games_off,
        vec!["Valorant".to_owned()]
    );
}

// ---------- Storage ----------

#[gpui::test]
fn storage_shows_the_folder_the_cap_and_a_low_disk(cx: &mut TestAppContext) {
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
    // A low disk.
    let mut status = fn8_ui::backend::sample_status();
    status.disk = DiskStatus {
        state: DiskState::Low,
        free_bytes: 3_200_000_000,
    };
    send_status(&model, cx, status);
    let text = tree(cx);
    assert!(text.contains("Disk low"), "the disk bar");
    assert!(text.contains("3.2 GB"));
}
