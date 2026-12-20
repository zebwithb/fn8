//! Settings > Games (`GamesSection.svelte`, `GameSettings.svelte`, `design/v2/spec.md` section
//! 14): `Auto start`, `Now` with `Ignore`, `Folders` with `Add folder`, and the index: the 1
//! list of the games that fn8 knows, with the search, `Off`, `Add game` and the settings of
//! each game. The rules of the lists are `fn8_view::games`; each change writes the config.
//!
//! The index fills the pane down to the status bar ([`Section::FILL`]) and scrolls by itself.
//! It builds only the rows in view: a list of 200 games builds about 20 rows.
//!
//! The keys of the section ([`Section::key`]): `A` opens `Add game`, `/` and Ctrl+F go to the
//! search, Ctrl+Z is the `Undo` of the snackbar. In the index: Up, Down, Home, End, Page Up and
//! Page Down move the focus, Del removes an added program, Shift+F10 opens `More`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use fn8_types::config::{BufferMode, Config, EncodeProfile, GameOverride, GamesConfig};
use fn8_types::events::RecorderState;
use fn8_ui::{GameProgram, GameScan};
use fn8_view::buffer::{NowKind, now_view};
use fn8_view::clip::{LENGTHS, PROFILES, profile_word};
use fn8_view::format::{clip_length, file_name, folder_of};
use fn8_view::games::{
    Lists, Row, add_folder, add_game, entry_fits, ignore, index_rows, is_empty_override, lists_of,
    matches, new_games_in, normalize, override_of, remove_entry, remove_folder, restore, set_entry,
    set_game, set_override,
};
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render, Role,
    ScrollHandle, SharedString, Size, StatefulInteractiveElement as _, Styled as _, Subscription,
    Task, Window, div, point, prelude::FluentBuilder as _, px,
};

use super::{Section, fill_list, row};
use crate::icons::IconName;
use crate::kit::{
    self, Button, Help, Icon, IconButton, InfoBar, KindTag, Mark, MarkKind, MenuButton, MenuHandle,
    MenuItem, ScrollArea, Segment, Segmented, Select, StyleExt as _, Switch, TextInput,
    TextInputEvent, data, text,
};
use crate::model::{AppModel, PartKind, RealCall, Snack, SnackAction};
use crate::shell::AppView;
use crate::theme::{font, motion, size, theme};

/// The help of `Auto start`.
pub const TIP_AUTO_START: &str =
    "The buffer starts when a game window has focus and stays on until the game closes.";
/// The help of `Folders` while each folder is there.
pub const TIP_FOLDERS: &str =
    "Folders with games that have no launcher: each folder inside is one game.";
/// The help of `Index` while `Auto start` is on.
pub const TIP_INDEX: &str = "Games from your launchers, folders and programs: a game that is on starts the buffer in each window size.";
/// The help of `Index` while `Auto start` is off.
pub const TIP_INDEX_AUTO_OFF: &str =
    "Auto start is off, so only an added program that is on starts the buffer.";
/// The help of `No games`.
pub const TIP_NO_GAMES: &str = "fn8 found no launcher game, so add a folder or a program, and a fullscreen program still starts the buffer.";
/// The help of the head of the settings of 1 game.
pub const TIP_FIT: &str =
    "The size limit and Advanced stay the same for each game, so each clip still fits Discord.";
/// The help of the info bar `Buffer restarts`.
pub const TIP_RESTARTS: &str = "The buffer starts again with the new settings.";

/// The height of 1 row of the index (spec section 14.3).
pub const ROW_PX: f32 = 32.0;
/// The rows that the index builds before it knows its height (the first frame): more than a
/// pane of 2560 x 1440 shows.
const FIRST_ROWS: usize = 48;
/// The width of the source of a row (spec section 14.3).
const SOURCE_WIDTH: f32 = 80.0;
/// The widest path of a folder cell (spec section 14.7).
const FOLDER_WIDTH: f32 = 240.0;
/// The width of the search field.
const SEARCH_WIDTH: f32 = 160.0;

/// The Keys list while the section shows (`GAMES_KEYS` of `GamesSection.svelte`, spec section
/// 14.11 and 14.15).
pub const KEYS: &[(&str, &str)] = &[
    ("Tab", "Next"),
    ("Up/Down", "Move"),
    ("Space", "On/Off"),
    ("Del", "Remove"),
    ("Shift+F10", "More"),
    ("A", "Add game"),
    ("/", "Search"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+1", "Library"),
];

/// The help of `Folders`: which folders are missing (`foldersTip` of `GamesSection.svelte`).
pub fn folders_tip(gone: &[&str]) -> String {
    match gone {
        [one] => format!(
            "fn8 cannot open {one}, so its games are not in the index until the drive is back."
        ),
        [] => TIP_FOLDERS.to_owned(),
        many => format!(
            "fn8 cannot open {} folders, so their games are not in the index until the drives are back.",
            many.len()
        ),
    }
}

/// The tooltip of the tag `Custom`: the settings that the game changes (`ownText`).
pub fn own_text(own: &GameOverride) -> String {
    let mut parts = Vec::new();
    if let Some(seconds) = own.clip_seconds {
        parts.push(clip_length(seconds));
    }
    if let Some(profile) = own.profile {
        parts.push(profile_word(profile).to_owned());
    }
    if let Some(on) = own.microphone {
        parts.push(format!("Mic {}", if on { "on" } else { "off" }));
    }
    if let Some(on) = own.discord_voice {
        parts.push(format!("Discord {}", if on { "on" } else { "off" }));
    }
    format!("Custom settings: {}", parts.join(", "))
}

/// The text of the snackbar `Folder added`: `3 games`.
pub fn games_count(count: usize) -> String {
    format!("{count} {}", if count == 1 { "game" } else { "games" })
}

/// The values of the status that the section Games shows (`Now`: the symbol of the state, the
/// game, `Desktop` or `Auto`; `Ignore` reads the program). Another change draws nothing: a
/// press of push to talk, the free disk room, the last press.
type GamesStatus = Option<(RecorderState, BufferMode, Option<String>, Option<PathBuf>)>;

fn games_status(model: &Entity<AppModel>, cx: &App) -> GamesStatus {
    model
        .read(cx)
        .status(cx)
        .flatten()
        .map(|s| (s.state, s.buffer_mode, s.game.clone(), s.game_path.clone()))
}

/// The section Games.
pub struct GamesSection {
    model: Entity<AppModel>,
    /// The last scan of the games (`None`: not read yet).
    scan: Option<GameScan>,
    search: Entity<TextInput>,
    query: SharedString,
    off_only: bool,
    /// The rows that were off when `Off` was pressed: a row that the user turns on stays.
    off_shown: HashSet<String>,
    /// The row whose switch has the focus of the index.
    focus_key: Option<String>,
    /// The row whose switch takes the focus in the next frame.
    focus_next: Option<String>,
    /// The rows with the frame of a new row, for 2 s.
    new_keys: HashSet<String>,
    flash: Option<Task<()>>,
    /// The lists before the last action with `Undo`, and the ID of its snackbar.
    undo: Option<(Lists, u64)>,
    /// The menu `Add game` and its items of the last read of the programs.
    add_menu: MenuHandle,
    add_items: Vec<Option<MenuItem>>,
    /// The menu `More` of each row, by its key (1 handle serves 1 menu).
    row_menus: HashMap<String, MenuHandle>,
    /// The programs of `Add game` are being read.
    menu_loading: bool,
    /// The count of the reads of the programs of `Add game` and of the leaves: the programs of
    /// an older read open no menu.
    menu_reads: u64,
    /// The row whose settings show in the place of the index.
    panel: Option<String>,
    list: ScrollHandle,
    /// The index asked for 1 more frame to know its height.
    asked_height: bool,
    /// The size of the window at the last frame of the index: after a change the index asks
    /// for 1 more frame, in which the list knows its new height.
    viewport: Size<Pixels>,
    /// The focus handle of the switch of each row, by its key.
    switches: HashMap<String, FocusHandle>,
    /// The rows that the last frame of the index built.
    built: HashSet<String>,
    /// The count of the scans: a scan that is older than the newest changes nothing.
    scans: u64,
    /// The select `Length` of the panel of a game: the panel opens with the focus on it.
    length_focus: FocusHandle,
    folder_focus: HashMap<String, FocusHandle>,
    /// The values of the status that the section draws now.
    shown_status: GamesStatus,
    shown: bool,
    _subscriptions: Vec<Subscription>,
}

impl Section for GamesSection {
    const KEYS: Option<&'static [(&'static str, &'static str)]> = Some(KEYS);
    const FILL: bool = true;

    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            let mut input = TextInput::new("Search games", cx);
            input.set_placeholder("Search");
            input
        });
        let subscriptions = vec![
            AppModel::observe(&model, PartKind::Config, cx, |_, cx| cx.notify()),
            AppModel::observe(&model, PartKind::Status, cx, |this, cx| {
                let now = games_status(&this.model, cx);
                if this.shown && now != this.shown_status {
                    this.shown_status = now;
                    cx.notify();
                }
            }),
            cx.subscribe_in(&search, _window, Self::on_search),
        ];
        let shown_status = games_status(&model, cx);
        Self {
            model,
            scan: None,
            search,
            query: SharedString::default(),
            off_only: false,
            off_shown: HashSet::new(),
            focus_key: None,
            focus_next: None,
            new_keys: HashSet::new(),
            flash: None,
            undo: None,
            add_menu: MenuHandle::new(cx),
            add_items: Vec::new(),
            row_menus: HashMap::new(),
            menu_loading: false,
            menu_reads: 0,
            panel: None,
            list: ScrollHandle::new(),
            asked_height: false,
            viewport: Size::default(),
            switches: HashMap::new(),
            built: HashSet::new(),
            scans: 0,
            length_focus: cx.focus_handle(),
            folder_focus: HashMap::new(),
            shown_status,
            shown: false,
            _subscriptions: subscriptions,
        }
    }

    fn shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = shown;
        if shown {
            // `onMount` of `GamesSection.svelte`: the scan runs each time the section opens.
            self.shown_status = games_status(&self.model, cx);
            self.rescan(cx);
            cx.notify();
            return;
        }
        // The Svelte section ends when it hides: its search, filter, menus, panel, frames of
        // new rows, the row with the focus, the scroll place and the reads that run end too. A
        // reply that comes later changes nothing.
        self.close_menus(None, window, cx);
        if self.add_menu.is_open(cx) {
            self.add_menu.close(window, cx);
        }
        self.menu_loading = false;
        self.menu_reads += 1;
        self.scans += 1;
        self.panel = None;
        self.focus_key = None;
        self.focus_next = None;
        self.list.set_offset(point(px(0.0), px(0.0)));
        self.flash = None;
        self.new_keys.clear();
        self.off_only = false;
        self.off_shown.clear();
        self.query = SharedString::default();
        self.search.update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    fn key(
        &mut self,
        event: &KeyDownEvent,
        typing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // The panel of a game shows in the place of the head of the index: its keys are off.
        if self.panel_row(cx).is_some() {
            return false;
        }
        let modifiers = event.keystroke.modifiers;
        let ctrl = modifiers.control || modifiers.platform;
        let key = event.keystroke.key.as_str();
        if !ctrl && !modifiers.alt && !typing && key == "a" {
            self.open_add_menu(window, cx);
        } else if (key == "/" && !typing && !ctrl) || (ctrl && key == "f") {
            let focus = self.search.focus_handle(cx);
            window.focus(&focus, cx);
        } else if ctrl && key == "z" && !typing && self.undo_ready(cx) {
            self.undo(cx);
        } else {
            return false;
        }
        true
    }
}

impl GamesSection {
    /// The games config of the window.
    fn games(&self, cx: &App) -> Option<GamesConfig> {
        self.model
            .read(cx)
            .config(cx)
            .map(|config| config.games.clone())
    }

    /// The rows of the index, sorted by name (`indexRows`).
    pub fn rows(&self, cx: &App) -> Vec<Row> {
        match (&self.scan, self.model.read(cx).config(cx)) {
            (Some(scan), Some(config)) => index_rows(&config.games, scan),
            _ => Vec::new(),
        }
    }

    /// The rows that the search and `Off` show (`shown` of `GamesSection.svelte`).
    pub fn shown_rows(&self, cx: &App) -> Vec<Row> {
        self.rows(cx)
            .into_iter()
            .filter(|row| self.is_shown(row))
            .collect()
    }

    /// The search and `Off` show `row`.
    fn is_shown(&self, row: &Row) -> bool {
        matches(row, &self.query)
            && (!self.off_only || !row.on || self.off_shown.contains(&row.key))
    }

    /// The row of the open panel, while it exists.
    fn panel_row(&self, cx: &App) -> Option<Row> {
        let key = self.panel.as_ref()?;
        self.rows(cx).into_iter().find(|row| &row.key == key)
    }

    /// Write `games` (`save` of `GamesSection.svelte`).
    fn save(&self, games: GamesConfig, restarts: bool, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            if restarts {
                model.update_config_restarting(|config| config.games = games, cx);
            } else {
                model.update_config(|config| config.games = games, cx);
            }
        });
    }

    /// The scan of the games: the real scan after the newest config is on the disk (the scan
    /// reads `games.folders` from the file), or the sample scan of a quiet model.
    fn scan_task(&self, cx: &mut Context<Self>) -> Task<Result<GameScan, String>> {
        self.model.update(cx, |model, cx| model.scan_games(cx))
    }

    /// Read the games again (`rescan`): when the section opens and after each change of
    /// `games.folders`. A failed scan keeps the last one; a scan that is older than the
    /// newest, or that ends after the user left the section, changes nothing.
    fn rescan(&mut self, cx: &mut Context<Self>) {
        self.scans += 1;
        let scan_id = self.scans;
        let task = self.scan_task(cx);
        cx.spawn(async move |this, cx| {
            let scan = task.await;
            this.update(cx, |this, cx| this.scanned(scan_id, scan, cx))
                .ok();
        })
        .detach();
    }

    /// The scan `scan_id` arrived with `scan`. `None`: it changed nothing (an older scan, or
    /// the section is hidden).
    fn scanned(
        &mut self,
        scan_id: u64,
        scan: Result<GameScan, String>,
        cx: &mut Context<Self>,
    ) -> Option<GameScan> {
        if scan_id != self.scans || !self.shown {
            return None;
        }
        match scan {
            Ok(scan) => self.scan = Some(scan),
            Err(error) => {
                tracing::warn!("the scan of the games failed: {error}");
                if self.scan.is_none() {
                    self.scan = Some(GameScan {
                        games: Vec::new(),
                        missing_folders: Vec::new(),
                    });
                }
            }
        }
        cx.notify();
        self.scan.clone()
    }

    /// Write `games`, then run `then` when the write landed and the games of the window still
    /// pass `check` (`if (!(await save(...))) return` of `GamesSection.svelte`): a failed write
    /// shows no `Removed`, `Ignored` or `Folder added`, and neither does an `Undo` or another
    /// change of the same lists before the write ended.
    fn save_then(
        &self,
        games: GamesConfig,
        check: impl FnOnce(&GamesConfig) -> bool + 'static,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let written = self.model.update(cx, |model, cx| {
            model.update_config_task(|config| config.games = games, cx)
        });
        cx.spawn(async move |this, cx| {
            if !written.await {
                return;
            }
            this.update(cx, |this, cx| {
                if this.games(cx).is_some_and(|games| check(&games)) {
                    then(this, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The frame of a new row for 2 s ([`motion::CONFIRM`]); the index scrolls to the first.
    fn flash(&mut self, keys: Vec<String>, scroll: bool, cx: &mut Context<Self>) {
        if scroll && let Some(first) = keys.first() {
            self.scroll_to_key(first, cx);
        }
        self.new_keys.extend(keys);
        self.flash = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(motion::CONFIRM).await;
            this.update(cx, |this, cx| {
                this.new_keys.clear();
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The snackbar with `Undo` (8 s): `Undo` and Ctrl+Z set the 3 lists of `before` again.
    fn offer_undo(&mut self, text: &str, detail: String, before: Lists, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let mut action = SnackAction::new(
            "Undo",
            Rc::new(move |_, cx| {
                this.update(cx, |this, cx| this.undo(cx)).ok();
            }),
        );
        action.hint = Some("Ctrl+Z".into());
        let mut snack = Snack::new(None, text.to_owned());
        snack.detail = Some(detail.into());
        snack.undo = true;
        snack.action = Some(action);
        let id = self.model.update(cx, |model, cx| {
            model.show_snack(snack, cx);
            model.snack_id(cx)
        });
        self.undo = Some((before, id));
    }

    /// The snackbar of the last `Undo` of this section still shows.
    fn undo_ready(&self, cx: &App) -> bool {
        let model = self.model.read(cx);
        self.undo.as_ref().is_some_and(|(_, id)| {
            *id == model.snack_id(cx) && model.snack(cx).is_some_and(|snack| snack.undo)
        })
    }

    /// `Undo`: the lists before the last action. The scan runs again when the folders change.
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let Some((before, _)) = self.undo.take() else {
            return;
        };
        let Some(games) = self.games(cx) else {
            return;
        };
        let folders_changed = before.folders != games.folders;
        self.save(restore(&games, &before), false, cx);
        if folders_changed {
            self.rescan(cx);
        }
    }

    /// A click on the switch of `row` (`toggle`).
    fn toggle(&mut self, row: &Row, cx: &mut Context<Self>) {
        if row.locked {
            return;
        }
        let Some(games) = self.games(cx) else {
            return;
        };
        let next = match (&row.game, &row.entry) {
            (Some(game), _) => set_game(&games, game, !row.on),
            (None, Some(entry)) => set_entry(&games, entry, !row.on),
            (None, None) => return,
        };
        self.save(next, false, cx);
    }

    /// Remove the added program of `row`, with `Undo`; the focus goes to the row in its place.
    pub fn remove(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown_rows(cx);
        let Some(at) = shown.iter().position(|row| row.key == key) else {
            return;
        };
        let row = &shown[at];
        let (Some(entry), Some(games)) = (row.entry.clone(), self.games(cx)) else {
            return;
        };
        let before = lists_of(&games);
        let next = remove_entry(&games, &entry);
        // A program that is off is only in `deny`: the check reads both lists.
        let (allow, deny) = (next.allow.clone(), next.deny.clone());
        let name = row.name.clone();
        // The snackbar shows also when the user left Games before the write ended: Svelte
        // shows it, its snackbar is global (a decision of the integrator).
        self.save_then(
            next,
            move |games| games.allow == allow && games.deny == deny,
            move |this, cx| this.offer_undo("Removed", name, before, cx),
            cx,
        );
        let after = self.shown_rows(cx);
        self.focus_key = after
            .get(at.min(after.len().saturating_sub(1)))
            .map(|row| row.key.clone());
        if let Some(key) = self.focus_key.clone() {
            self.focus_row(&key, window, cx);
        }
    }

    /// `Ignore` of the program that fn8 records now.
    pub fn ignore_now(&mut self, cx: &mut Context<Self>) {
        let program = self
            .model
            .read(cx)
            .status(cx)
            .flatten()
            .and_then(|status| status.game_path.clone());
        let (Some(program), Some(scan), Some(games)) = (program, self.scan.clone(), self.games(cx))
        else {
            return;
        };
        let before = lists_of(&games);
        let change = ignore(&games, &scan, &program.to_string_lossy());
        let deny = change.games.deny.clone();
        let (row, name) = (change.row, change.name);
        self.save_then(
            change.games,
            move |games| games.deny == deny,
            move |this, cx| {
                // The frame of the row only while the index shows.
                if this.shown {
                    this.flash(vec![row], true, cx);
                }
                this.offer_undo("Ignored", name, before, cx);
            },
            cx,
        );
    }

    /// `Add game` with `program`: the row of the program shows with its frame and the focus.
    pub fn add_program(&mut self, program: &str, cx: &mut Context<Self>) {
        let (Some(scan), Some(games)) = (self.scan.clone(), self.games(cx)) else {
            return;
        };
        let change = add_game(&games, &scan, program);
        if change.games.allow != games.allow || change.games.deny != games.deny {
            self.save(change.games, false, cx);
        }
        self.query = SharedString::default();
        self.search.update(cx, |input, cx| input.set_text("", cx));
        self.off_only = false;
        self.off_shown.clear();
        self.focus_key = Some(change.row.clone());
        self.flash(vec![change.row], true, cx);
    }

    /// The menu `Add game`: the programs with a window, a separator, `Browse…`. An open `More`
    /// menu closes first.
    fn open_add_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.add_menu.is_open(cx) || self.menu_loading {
            return;
        }
        self.close_menus(None, window, cx);
        self.menu_loading = true;
        self.menu_reads += 1;
        let read = self.menu_reads;
        // The real programs with a window, or the sample programs of a quiet model.
        let task = self.model.update(cx, |model, cx| model.game_programs(cx));
        cx.spawn_in(window, async move |this, cx| {
            let programs = task.await.unwrap_or_else(|error| {
                tracing::warn!("the programs of Add game: {error}");
                Vec::new()
            });
            this.update_in(cx, |this, window, cx| {
                this.show_add_menu(read, programs, window, cx)
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The programs of the read `read` arrived: the menu opens, unless the user left the
    /// section, a newer read runs or the panel of a game shows in the place of `Add game`.
    fn show_add_menu(
        &mut self,
        read: u64,
        programs: Vec<GameProgram>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if read != self.menu_reads || !self.shown {
            return;
        }
        self.menu_loading = false;
        if self.panel.is_some() {
            return;
        }
        let this = cx.weak_entity();
        let mut items: Vec<Option<MenuItem>> = programs
            .into_iter()
            .map(|program| {
                let path = program.path.to_string_lossy().into_owned();
                let this = this.clone();
                let run_path = path.clone();
                let item = MenuItem::new(program.exe, move |_, cx| {
                    this.update(cx, |this, cx| this.add_program(&run_path, cx))
                        .ok();
                })
                .detail(file_name(folder_of(&path)).to_owned())
                .title(path);
                Some(item)
            })
            .collect();
        if !items.is_empty() {
            items.push(None);
        }
        let browse = this.clone();
        items.push(Some(MenuItem::new("Browse…", move |window, cx| {
            browse.update(cx, |this, cx| this.browse(window, cx)).ok();
        })));
        self.add_items = items;
        self.add_menu.open(window, cx);
        cx.notify();
    }

    /// Close the `More` menu of each row but `keep` (1 menu at a time: `kit::MenuHandle` closes
    /// no other menu).
    fn close_menus(&mut self, keep: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        for (key, handle) in &self.row_menus {
            if Some(key.as_str()) != keep && handle.is_open(cx) {
                handle.close(window, cx);
            }
        }
    }

    /// A draw of the index: the `More` menu of a row that the draw does not build (the row left
    /// the view, the search or the panel hid it) closes after this frame. A focus during a draw
    /// does not hold, so the close waits for the end of the draw.
    fn close_hidden_menus(&self, built: &[Row], window: &mut Window, cx: &mut Context<Self>) {
        for (key, handle) in &self.row_menus {
            if handle.is_open(cx) && !built.iter().any(|row| &row.key == key) {
                let handle = handle.clone();
                window.defer(cx, move |window, cx| handle.close(window, cx));
            }
        }
    }

    /// `Browse…`: the file picker of the model, then `Add game` with its program.
    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self
            .model
            .update(cx, |model, cx| model.choose_program(window, cx))
        else {
            return;
        };
        cx.spawn(async move |this, cx| {
            if let Ok(Some(program)) = task.await {
                this.update(cx, |this, cx| {
                    this.add_program(&program.to_string_lossy(), cx)
                })
                .ok();
            }
        })
        .detach();
    }

    /// `Add folder`: the folder picker of the model, then the check of the folder.
    fn add_folder_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self
            .model
            .update(cx, |model, cx| model.choose_folder(None, window, cx))
        else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Some(folder)) = task.await else {
                return;
            };
            let check = folder.clone();
            let Ok(Some(checked)) = this.update(cx, |this, cx| {
                this.model.update(cx, |model, cx| {
                    model.real(RealCall::CheckGameFolder, cx, move |app| {
                        app.check_game_folder(&check)
                    })
                })
            }) else {
                return;
            };
            let can_hold_games = checked.await;
            this.update_in(cx, |this, window, cx| {
                this.folder_picked(folder, can_hold_games, window, cx)
            })
            .ok();
        })
        .detach();
    }

    /// The folder picker gave `folder`, and the check of the backend says if it can hold
    /// games: a folder that cannot is refused (`Not a game folder`), a folder in the list gets
    /// the focus, a new one is added and the snackbar gives the count of its games.
    pub fn folder_picked(
        &mut self,
        folder: PathBuf,
        can_hold_games: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !can_hold_games {
            self.model.update(cx, |model, cx| {
                model.show_snack(Snack::new(Some(IconName::Cross), "Not a game folder"), cx)
            });
            return;
        }
        let Some(games) = self.games(cx) else {
            return;
        };
        let Some(next) = add_folder(&games, folder.clone()) else {
            // A kept section moves no focus while it does not show.
            if !self.shown {
                return;
            }
            if let Some(focus) = self.folder_focus.get(&normalize(&folder.to_string_lossy())) {
                window.focus(focus, cx);
            }
            return;
        };
        let before = self.scan.clone().unwrap_or(GameScan {
            games: Vec::new(),
            missing_folders: Vec::new(),
        });
        let folders = next.folders.clone();
        self.save_then(
            next,
            move |games| games.folders == folders,
            move |this, cx| {
                if this.shown {
                    this.scan_new_folder(before, folder, cx);
                }
            },
            cx,
        );
    }

    /// The folder `folder` is in the config on the disk: the scan runs again, the new games
    /// get the frame of a new row, and the snackbar `Folder added` gives their count.
    fn scan_new_folder(&mut self, before: GameScan, folder: PathBuf, cx: &mut Context<Self>) {
        self.scans += 1;
        let scan_id = self.scans;
        let task = self.scan_task(cx);
        cx.spawn(async move |this, cx| {
            let scan = task.await;
            this.update(cx, |this, cx| {
                let Some(after) = this.scanned(scan_id, scan, cx) else {
                    return;
                };
                let found: Vec<String> = new_games_in(&before, &after, &folder)
                    .iter()
                    .map(|game| format!("game:{}", game.id))
                    .collect();
                let count = found.len();
                this.flash(found, true, cx);
                let mut snack = Snack::new(Some(IconName::Check), "Folder added");
                snack.detail = Some(games_count(count).into());
                this.model
                    .update(cx, |model, cx| model.show_snack(snack, cx));
            })
            .ok();
        })
        .detach();
    }

    /// The cross of the folder `folder`: it goes with `Undo`; the scan runs again.
    fn remove_folder_now(&mut self, folder: &Path, cx: &mut Context<Self>) {
        let Some(games) = self.games(cx) else {
            return;
        };
        let before = lists_of(&games);
        let next = remove_folder(&games, folder);
        let folders = next.folders.clone();
        let name = folder.display().to_string();
        self.save_then(
            next,
            move |games| games.folders == folders,
            move |this, cx| this.offer_undo("Removed", name, before, cx),
            cx,
        );
        self.rescan(cx);
    }

    /// `Off`: only the rows that are off (and those that the user turns on while it is
    /// pressed).
    fn set_off_only(&mut self, on: bool, cx: &mut Context<Self>) {
        self.off_only = on;
        self.off_shown.clear();
        if on {
            self.off_shown = self
                .rows(cx)
                .into_iter()
                .filter(|row| !row.on)
                .map(|row| row.key)
                .collect();
        }
        cx.notify();
    }

    fn on_search(
        &mut self,
        input: &Entity<TextInput>,
        event: &TextInputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextInputEvent::Changed(text) => {
                self.query = text.clone();
                cx.notify();
            }
            // Esc clears the text, then a second Esc goes to the index.
            TextInputEvent::Cancelled => {
                if self.query.is_empty() {
                    let shown = self.shown_rows(cx);
                    if let Some(key) = self.tab_key(&shown) {
                        self.focus_row(&key, window, cx);
                    }
                } else {
                    self.query = SharedString::default();
                    input.update(cx, |input, cx| input.set_text("", cx));
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    /// The row whose switch is the Tab stop of the index (`tabKey`): the row with the focus,
    /// else the first row.
    fn tab_key(&self, shown: &[Row]) -> Option<String> {
        shown
            .iter()
            .find(|row| Some(&row.key) == self.focus_key.as_ref())
            .or_else(|| shown.first())
            .map(|row| row.key.clone())
    }

    /// The focus handle of the switch of the row `key`.
    fn switch_focus(&mut self, key: &str, cx: &mut Context<Self>) -> FocusHandle {
        self.switches
            .entry(key.to_owned())
            .or_insert_with(|| cx.focus_handle())
            .clone()
    }

    /// Scroll the index so that the row `key` shows.
    fn scroll_to_key(&mut self, key: &str, cx: &mut Context<Self>) {
        let shown = self.shown_rows(cx);
        if let Some(at) = shown.iter().position(|row| row.key == key) {
            self.scroll_to_index(at);
        }
        cx.notify();
    }

    fn scroll_to_index(&self, at: usize) {
        let view = f32::from(self.list.bounds().size.height);
        if view <= 0.0 {
            return;
        }
        let top = at as f32 * ROW_PX;
        let scrolled = -f32::from(self.list.offset().y);
        let next = if top < scrolled {
            top
        } else if top + ROW_PX > scrolled + view {
            top + ROW_PX - view
        } else {
            return;
        };
        let offset = self.list.offset();
        self.list.set_offset(point(offset.x, px(-next.max(0.0))));
    }

    /// Give the focus to the switch of the row `key`: now when the last frame of the index
    /// built it and it stays in view, else in the frame that builds it.
    fn focus_row(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_key = Some(key.to_owned());
        self.scroll_to_key(key, cx);
        if self.built.contains(key) && self.visible_now(key, cx) {
            let focus = self.switch_focus(key, cx);
            window.focus(&focus, cx);
        } else {
            self.focus_next = Some(key.to_owned());
        }
        cx.notify();
    }

    /// The row `key` is built in the current window of the index.
    fn visible_now(&self, key: &str, cx: &App) -> bool {
        let shown = self.shown_rows(cx);
        let (first, last) = self.window_of(shown.len());
        shown[first..last].iter().any(|row| row.key == key)
    }

    /// The range of the rows of `total` that the index builds: the rows in view. The offset of
    /// the list counts at most up to its end: GPUI clamps it in the frame after a list got
    /// shorter (a search from a scrolled place), and notifies nobody.
    fn window_of(&self, total: usize) -> (usize, usize) {
        let view = f32::from(self.list.bounds().size.height);
        if view <= 0.0 {
            return (0, total.min(FIRST_ROWS));
        }
        let end = (total as f32 * ROW_PX - view).max(0.0);
        let scrolled = (-f32::from(self.list.offset().y)).clamp(0.0, end);
        let first = ((scrolled / ROW_PX).floor() as usize).min(total);
        let last = (((scrolled + view) / ROW_PX).ceil() as usize).min(total);
        (first, last.max(first))
    }

    /// A key on the switch of the row at `at` of the index (`onListKey`). No key acts while the
    /// Keys list or the queue is open.
    fn list_key(
        &mut self,
        at: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let popups = self.model.read(cx).popups(cx);
        if popups.keys || popups.queue {
            return false;
        }
        let shown = self.shown_rows(cx);
        let Some(row) = shown.get(at).cloned() else {
            return false;
        };
        let modifiers = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if modifiers.control || modifiers.alt || modifiers.platform {
            return false;
        }
        let view = f32::from(self.list.bounds().size.height).max(ROW_PX);
        let page = ((view / ROW_PX).floor() as usize).saturating_sub(1).max(1);
        // Each row takes the focus: a locked switch keeps it (`aria-disabled`).
        let last = shown.len().saturating_sub(1);
        let target = match (key, modifiers.shift) {
            ("down", false) => Some((at + 1).min(last)),
            ("up", false) => Some(at.saturating_sub(1)),
            ("home", false) => Some(0),
            ("end", false) => Some(last),
            ("pagedown", false) => Some((at + page).min(last)),
            ("pageup", false) => Some(at.saturating_sub(page)),
            _ => None,
        };
        if let Some(target) = target {
            let key = shown[target].key.clone();
            self.focus_row(&key, window, cx);
            return true;
        }
        if key == "delete" && !modifiers.shift && row.entry.is_some() {
            self.remove(&row.key, window, cx);
            return true;
        }
        if (key == "f10" && modifiers.shift) || key == "menu" {
            self.open_more(&row.key, window, cx);
            return true;
        }
        false
    }

    /// The menu `More` of the row `key` (Shift+F10, the ContextMenu key, a click on its `...`):
    /// a second press closes it. Each other menu closes first.
    fn open_more(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.row_menu(key, cx);
        if handle.is_open(cx) {
            handle.close(window, cx);
            return;
        }
        self.close_menus(Some(key), window, cx);
        if self.add_menu.is_open(cx) {
            self.add_menu.close(window, cx);
        }
        handle.open(window, cx);
    }

    /// The menu handle of the `More` of the row `key`.
    fn row_menu(&mut self, key: &str, cx: &mut Context<Self>) -> MenuHandle {
        self.row_menus
            .entry(key.to_owned())
            .or_insert_with(|| MenuHandle::new(cx))
            .clone()
    }

    /// The settings of the row `key` show in the place of the head and of the index, with the
    /// focus on the select `Length` (`GameSettings.svelte`).
    pub fn open_panel(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_key = Some(key.to_owned());
        self.panel = Some(key.to_owned());
        window.focus(&self.length_focus, cx);
        cx.notify();
    }

    /// `Index` or Esc: the panel closes, and the switch of its row gets the focus.
    pub fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = self.panel.take() {
            self.focus_row(&key, window, cx);
        }
        cx.notify();
    }

    /// Write `own` for the game of `row`. A new length or profile of the game that records now
    /// starts the buffer again (`Buffer restarts`), as the same change in Settings > Clip does.
    fn set_own(&mut self, row: &Row, own: GameOverride, cx: &mut Context<Self>) {
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return;
        };
        let before = override_of(&config.games, row).cloned().unwrap_or_default();
        let program = self
            .model
            .read(cx)
            .status(cx)
            .flatten()
            .and_then(|status| status.game_path.clone());
        let recording =
            program.is_some_and(|program| entry_fits(&row.title, &program.to_string_lossy()));
        let (seconds, profile) = (config.clip.seconds, config.clip.profile);
        let rebuilds = before.clip_seconds.unwrap_or(seconds)
            != own.clip_seconds.unwrap_or(seconds)
            || before.profile.unwrap_or(profile) != own.profile.unwrap_or(profile);
        self.save(
            set_override(&config.games, row, &own),
            recording && rebuilds,
            cx,
        );
    }

    fn render_auto_start(&self, games: &GamesConfig, cx: &Context<Self>) -> gpui::AnyElement {
        let model = self.model.clone();
        row(
            "auto-start",
            "Auto start",
            TIP_AUTO_START,
            Switch::new("auto-start", "Auto start", games.auto_arm).on_change(move |on, _, cx| {
                let on = *on;
                model.update(cx, |model, cx| {
                    model.update_config(|config| config.games.auto_arm = on, cx)
                });
            }),
            cx,
        )
    }

    fn render_now(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme(cx).colors;
        let status = self.model.read(cx).status(cx).flatten().cloned();
        let now = now_view(status.as_ref());
        let icon = Icon::new(IconName::from(now.icon), c.text);
        let control = div()
            .flex()
            .items_center()
            .gap(px(size::SPACE_2))
            .child(icon);
        let control = match (&now.game, now.kind) {
            (Some(game), _) => {
                let this = cx.weak_entity();
                let disabled = status.as_ref().and_then(|s| s.game_path.as_ref()).is_none()
                    || self.scan.is_none();
                control.child(data("now-game", game.clone())).child(
                    Button::new("ignore", "Ignore")
                        .aria(format!("Ignore {game}"))
                        .title(format!("Ignore {game}: fn8 never records it"))
                        .disabled(disabled)
                        .on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.ignore_now(cx)).ok();
                        }),
                )
            }
            (None, NowKind::Desktop) => control.child(KindTag::new("now-desktop", "Desktop")),
            (None, _) => control.child(text("now-none", "None")),
        };
        row("now", "Now", now.tip, control, cx)
    }

    fn render_folders(&mut self, games: &GamesConfig, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme(cx).colors;
        let missing: HashSet<String> = self
            .scan
            .as_ref()
            .map(|scan| {
                scan.missing_folders
                    .iter()
                    .map(|folder| normalize(&folder.to_string_lossy()))
                    .collect()
            })
            .unwrap_or_default();
        // Each text 1 time: a file that the user edits by hand can have a folder 2 times.
        let mut seen = HashSet::new();
        let folders: Vec<PathBuf> = games
            .folders
            .iter()
            .filter(|folder| seen.insert(folder.to_string_lossy().into_owned()))
            .cloned()
            .collect();
        let gone: Vec<String> = folders
            .iter()
            .map(|folder| folder.to_string_lossy().into_owned())
            .filter(|folder| missing.contains(&normalize(folder)))
            .collect();
        let gone_refs: Vec<&str> = gone.iter().map(String::as_str).collect();
        let tip = folders_tip(&gone_refs);
        let mut cells = Vec::with_capacity(folders.len() + 1);
        let mut handles = HashMap::new();
        for (index, folder) in folders.into_iter().enumerate() {
            let shown = folder.to_string_lossy().into_owned();
            let norm = normalize(&shown);
            let is_gone = missing.contains(&norm);
            let focus = self
                .folder_focus
                .get(&norm)
                .cloned()
                .unwrap_or_else(|| cx.focus_handle());
            handles.insert(norm, focus.clone());
            let title: SharedString = if is_gone {
                format!("{shown} is missing").into()
            } else {
                shown.clone().into()
            };
            let this = cx.weak_entity();
            let remove = folder.clone();
            let cell_id = SharedString::from(format!("folder-{index}"));
            // `.exe`: caption type; the path of a missing folder in the secondary color, with
            // the mark at the left edge of its cell.
            cells.push(
                div()
                    .id(cell_id.clone())
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(size::SPACE_1))
                    .h(px(size::CONTROL_HEIGHT))
                    .when(!is_gone, |el| el.pl(px(size::SPACE_2)))
                    .border(px(size::LINE))
                    .border_color(c.stroke_control)
                    .type_style(font::CAPTION)
                    .tooltip(move |_, cx| kit::tip_view(title.clone(), cx))
                    .when(is_gone, |el| {
                        el.child(
                            Mark::new(
                                SharedString::from(format!("{cell_id}-missing")),
                                MarkKind::Warning,
                            )
                            .label("Missing"),
                        )
                    })
                    .child(
                        div()
                            .max_w(px(FOLDER_WIDTH))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .when(is_gone, |el| el.text_color(c.text_secondary))
                            .child(data(
                                SharedString::from(format!("{cell_id}-path")),
                                shown.clone(),
                            )),
                    )
                    .child(
                        IconButton::new(
                            SharedString::from(format!("{cell_id}-remove")),
                            IconName::Cross,
                            format!("Remove {shown}"),
                        )
                        .quiet()
                        .with_focus(focus)
                        .on_click(move |_, _, cx| {
                            this.update(cx, |this, cx| this.remove_folder_now(&remove, cx))
                                .ok();
                        }),
                    )
                    .into_any_element(),
            );
        }
        self.folder_focus = handles;
        let this = cx.weak_entity();
        cells.push(
            Button::new("add-folder", "Add folder")
                .icon(IconName::Plus)
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| this.add_folder_now(window, cx))
                        .ok();
                })
                .into_any_element(),
        );
        row(
            "folders",
            "Folders",
            &tip,
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap(px(6.0))
                .children(cells),
            cx,
        )
    }

    fn render_head(
        &self,
        games: &GamesConfig,
        rows: usize,
        shown: usize,
        off: usize,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme(cx).colors;
        let filtered = !self.query.trim().is_empty() || self.off_only;
        let count = if filtered {
            format!("{shown}/{rows}")
        } else {
            rows.to_string()
        };
        let tip = if games.auto_arm {
            TIP_INDEX
        } else {
            TIP_INDEX_AUTO_OFF
        };
        let this = cx.weak_entity();
        let off_button = (off > 0 || self.off_only).then(|| {
            let this = this.clone();
            let on = !self.off_only;
            Button::new("games-off", "Off")
                .aria("Off only")
                .title("Off only")
                .pressed(self.off_only)
                .extra(data("games-off-count", off.to_string()))
                .on_click(move |_, _, cx| {
                    this.update(cx, |this, cx| this.set_off_only(on, cx)).ok();
                })
        });
        let add_this = this.clone();
        // `Add game` opens its menu after the read of the programs (`open_with`); the menu sits
        // at the right edge of the button (`end`, `GamesSection.svelte` line 440).
        let add_area = MenuButton::new("add-game", "Add game", self.add_items.clone())
            .word(
                Button::new("add-game", "Add game")
                    .icon(IconName::Plus)
                    .hint("A")
                    .title("Add a program as a game (A)"),
            )
            .end()
            .track(&self.add_menu)
            .open_with(move |window, cx| {
                add_this
                    .update(cx, |this, cx| this.open_add_menu(window, cx))
                    .ok();
            });
        let search = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_1))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_w(px(16.0))
                    .h(px(16.0))
                    .border(px(size::LINE))
                    .border_color(c.stroke_control)
                    .text_color(c.text_secondary)
                    .type_style(font::CAPTION)
                    .child(text("games-search-key", "/")),
            )
            .child(div().w(px(SEARCH_WIDTH)).child(self.search.clone()));
        div()
            .id("game-head")
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(size::SPACE_3))
            .h(px(size::TOOLBAR_HEIGHT))
            .border_b(px(size::LINE))
            .border_color(c.stroke_control)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .child(text("index-name", "Index"))
                    .child(Help::new("index-help", "Index", tip))
                    .child(
                        div()
                            .text_color(c.text_secondary)
                            .child(data("index-count", count)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .children(off_button)
                    .child(search)
                    .child(add_area),
            )
            .into_any_element()
    }

    fn render_empty(&self, matched: bool, cx: &mut Context<Self>) -> gpui::AnyElement {
        // `.game-empty`: in the middle, in the secondary color.
        let base = div()
            .id("game-empty")
            .flex()
            .items_center()
            .justify_center()
            .gap(px(size::SPACE_2))
            .py(px(size::SPACE_4))
            .text_color(theme(cx).colors.text_secondary)
            .child(Mark::new("game-empty-mark", MarkKind::Info));
        if matched {
            return base
                .child(text("game-empty-text", "No games"))
                .child(Help::new("game-empty-help", "No games", TIP_NO_GAMES))
                .into_any_element();
        }
        let this = cx.weak_entity();
        base.child(text("game-empty-text", "No match"))
            .child(
                Button::new("game-clear", "Clear").on_click(move |_, _, cx| {
                    this.update(cx, |this, cx| {
                        this.query = SharedString::default();
                        this.search.update(cx, |input, cx| input.set_text("", cx));
                        this.set_off_only(false, cx);
                    })
                    .ok();
                }),
            )
            .into_any_element()
    }

    fn render_index(
        &mut self,
        config: &Config,
        shown: &[Row],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let total = shown.len();
        if f32::from(self.list.bounds().size.height) <= 0.0 {
            // The first frame builds [`FIRST_ROWS`]; the next frame knows the height and
            // builds the rows in view only.
            if !self.asked_height {
                self.asked_height = true;
                cx.on_next_frame(window, |_, _, cx| cx.notify());
            }
        } else {
            self.asked_height = false;
        }
        // A new size of the window (a maximize): the list gets its new height in this frame,
        // so the index draws again after it and builds the rows that now fit. A notify in a
        // draw is lost, so it comes after this frame (the pattern of `kit/scroll.rs`).
        let viewport = window.viewport_size();
        if viewport != self.viewport {
            self.viewport = viewport;
            let view = cx.entity_id();
            cx.defer(move |cx| cx.notify(view));
        }
        let (first, last) = self.window_of(total);
        // A `More` menu is drawn in its row: a row that left the view closes its menu (after
        // this frame), so `Add game` and the keys stay alive.
        self.close_hidden_menus(&shown[first..last], window, cx);
        let focus_next = self.focus_next.take();
        let tab_key = self.tab_key(shown);
        let tab_key = tab_key
            .filter(|key| shown[first..last].iter().any(|row| &row.key == key))
            .or_else(|| shown.get(first).map(|row| row.key.clone()));
        let query = self.query.trim().to_lowercase();
        self.built.clear();
        let mut rows = Vec::with_capacity(last - first);
        for (at, row) in shown.iter().enumerate().take(last).skip(first) {
            let tab_stop = tab_key.as_deref() == Some(row.key.as_str());
            rows.push(self.render_row(at, row, config, &query, tab_stop, cx));
            self.built.insert(row.key.clone());
        }
        if let Some(key) = focus_next {
            if self.built.contains(&key) {
                let focus = self.switch_focus(&key, cx);
                window.defer(cx, move |window, cx| window.focus(&focus, cx));
            } else {
                self.focus_next = Some(key);
            }
        }
        let list = div()
            .id("game-list")
            .role(Role::List)
            .aria_label("Index")
            .debug_selector(|| "game-list".to_owned())
            .relative()
            .w_full()
            .h(px(total as f32 * ROW_PX))
            .children(rows);
        fill_list(
            div()
                .flex()
                .flex_col()
                .size_full()
                .child(ScrollArea::new("game-scroll").track(&self.list).child(list)),
        )
        .into_any_element()
    }

    fn render_row(
        &mut self,
        at: usize,
        row: &Row,
        config: &Config,
        query: &str,
        tab_stop: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme(cx).colors;
        let this = cx.weak_entity();
        let id = SharedString::from(format!("game-{}", row.key));
        let new = self.new_keys.contains(&row.key);
        let own = override_of(&config.games, row).cloned();
        let title: SharedString = row.title.clone().into();
        // A game that does not start the buffer: it is off, or `Auto start` is off.
        let name_color = if row.on && !row.locked {
            c.text
        } else {
            c.text_tertiary
        };
        // The name with the found text inverse.
        let lower = row.name.to_lowercase();
        let found = (!query.is_empty())
            .then(|| lower.find(query))
            .flatten()
            .filter(|&at| {
                row.name.is_char_boundary(at) && row.name.is_char_boundary(at + query.len())
            });
        let (before, mark, after) = match found {
            Some(start) => (
                &row.name[..start],
                &row.name[start..start + query.len()],
                &row.name[start + query.len()..],
            ),
            None => (row.name.as_str(), "", ""),
        };
        let name = div()
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_color(name_color)
            .when(!before.is_empty(), |el| {
                el.child(data(
                    kit::child_id(&id.clone().into(), "name"),
                    before.to_owned(),
                ))
            })
            .when(!mark.is_empty(), |el| {
                el.child(div().bg(c.inv).text_color(c.on_inv).child(data(
                    kit::child_id(&id.clone().into(), "found"),
                    mark.to_owned(),
                )))
            })
            .when(!after.is_empty(), |el| {
                el.child(data(
                    kit::child_id(&id.clone().into(), "after"),
                    after.to_owned(),
                ))
            });
        let custom = own.map(|own| {
            let tip: SharedString = own_text(&own).into();
            div()
                .id(SharedString::from(format!("{id}-custom")))
                .flex_none()
                .tooltip(move |_, cx| kit::tip_view(tip.clone(), cx))
                .child(KindTag::new(
                    SharedString::from(format!("{id}-tag")),
                    "Custom",
                ))
        });
        let remove = match &row.entry {
            Some(_) => {
                let this = this.clone();
                let key = row.key.clone();
                IconButton::new(
                    SharedString::from(format!("{id}-remove")),
                    IconName::Cross,
                    format!("Remove {}", row.name),
                )
                .quiet()
                .tab_stop(false)
                .title(format!("Remove {}", row.name))
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| this.remove(&key, window, cx))
                        .ok();
                })
                .into_any_element()
            }
            // The room of `Remove` (an icon button), so that the switches are in 1 column.
            None => div()
                .flex_none()
                .w(px(size::CONTROL_HEIGHT))
                .into_any_element(),
        };
        let toggle_row = row.clone();
        let toggle_this = this.clone();
        let toggle_key = row.key.clone();
        let switch = Switch::new(
            SharedString::from(format!("{id}-switch")),
            format!("Record {}", row.name),
            row.on,
        )
        .locked(row.locked)
        .tab_stop(tab_stop)
        .with_focus(self.switch_focus(&row.key, cx))
        .on_change(move |_, _, cx| {
            toggle_this
                .update(cx, |this, cx| {
                    this.focus_key = Some(toggle_key.clone());
                    this.toggle(&toggle_row, cx);
                })
                .ok();
        });
        let handle = self.row_menu(&row.key, cx);
        let panel_this = this.clone();
        let panel_key = row.key.clone();
        let open_this = this.clone();
        let open_key = row.key.clone();
        let close_this = this.clone();
        let close_key = row.key.clone();
        let more_area = MenuButton::new(
            SharedString::from(format!("{id}-more")),
            format!("More for {}", row.name),
            vec![Some(MenuItem::new("Settings", move |window, cx| {
                panel_this
                    .update(cx, |this, cx| this.open_panel(&panel_key, window, cx))
                    .ok();
            }))],
        )
        .quiet()
        .title("More (Shift+F10)")
        .tab_stop(false)
        .end()
        .track(&handle)
        // 1 menu at a time: the other menus close first.
        .open_with(move |window, cx| {
            open_this
                .update(cx, |this, cx| this.open_more(&open_key, window, cx))
                .ok();
        })
        // Esc, Tab or a press outside: the switch of the row gets the focus (`closeMore`).
        .on_close(move |ran, window, cx| {
            if !ran {
                close_this
                    .update(cx, |this, cx| this.focus_row(&close_key, window, cx))
                    .ok();
            }
        });
        let key_this = this.clone();
        div()
            .id(id.clone())
            .role(Role::ListItem)
            .aria_label(format!("{}, {}", row.name, row.source))
            .debug_selector(|| format!("game-row-{at}"))
            .absolute()
            .top(px(at as f32 * ROW_PX))
            .left_0()
            .right_0()
            .h(px(ROW_PX))
            .flex()
            .items_center()
            .gap(px(size::SPACE_3))
            .px(px(size::SPACE_2))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            // `.game.is-new`: an outline inside the row, so the content does not move.
            .when(new, |el| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .left_0()
                        .border(px(size::LINE_STRONG))
                        .border_color(c.text),
                )
            })
            .tooltip(move |_, cx| kit::tip_view(title.clone(), cx))
            .on_key_down(move |event, window, cx| {
                let taken = key_this
                    .update(cx, |this, cx| this.list_key(at, event, window, cx))
                    .unwrap_or(false);
                if taken {
                    cx.stop_propagation();
                }
            })
            .child(name)
            .children(custom)
            .child(
                div()
                    .flex_none()
                    .w(px(SOURCE_WIDTH))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_color(c.text_tertiary)
                    .type_style(font::CAPTION)
                    .child(text(SharedString::from(format!("{id}-source")), row.source)),
            )
            .child(remove)
            .child(switch)
            .child(more_area)
            .into_any_element()
    }

    fn render_panel(&self, row: &Row, config: &Config, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme(cx).colors;
        let own = override_of(&config.games, row).cloned().unwrap_or_default();
        let this = cx.weak_entity();
        let set = {
            let this = this.clone();
            let row = row.clone();
            Rc::new(move |own: GameOverride, cx: &mut App| {
                this.update(cx, |this, cx| this.set_own(&row, own, cx)).ok();
            })
        };
        let back_this = this.clone();
        let reset = Rc::clone(&set);
        let head = div()
            .id("game-panel-head")
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(size::TOOLBAR_HEIGHT))
            .border_b(px(size::LINE))
            .border_color(c.stroke_control)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .min_w_0()
                    .child(
                        Button::new("game-panel-back", "Index")
                            .icon(IconName::Back)
                            .title("Back to the index (Esc)")
                            .on_click(move |_, window, cx| {
                                back_this
                                    .update(cx, |this, cx| this.close_panel(window, cx))
                                    .ok();
                            }),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(data("game-panel-name", row.name.clone())),
                    )
                    .child(Help::new("game-panel-help", "Game settings", TIP_FIT)),
            )
            .child(
                Button::new("game-panel-reset", "Reset")
                    .title("Default for each row")
                    .disabled(is_empty_override(&own))
                    .on_click(move |_, _, cx| reset(GameOverride::default(), cx)),
            );
        let seconds = config.clip.seconds;
        let lengths: Vec<(Option<u32>, SharedString)> = std::iter::once((None, "Default".into()))
            .chain(
                LENGTHS
                    .iter()
                    .map(|&s| (Some(s), SharedString::from(clip_length(s)))),
            )
            .collect();
        let length_set = Rc::clone(&set);
        let length_own = own.clone();
        let length = Select::new("game-length", "Length", lengths, own.clip_seconds)
            .with_focus(self.length_focus.clone())
            .on_change(move |value, _, cx| {
                let mut next = length_own.clone();
                next.clip_seconds = *value;
                length_set(next, cx)
            });
        let profiles: Vec<Segment<Option<EncodeProfile>>> =
            std::iter::once(Segment::new(None, "Default"))
                .chain(
                    PROFILES
                        .iter()
                        .map(|&(profile, word, _)| Segment::new(Some(profile), word)),
                )
                .collect();
        let profile_set = Rc::clone(&set);
        let profile_own = own.clone();
        let profile = Segmented::new("game-profile", "Profile", profiles, Some(own.profile))
            .on_change(move |value, _, cx| {
                let mut next = profile_own.clone();
                next.profile = *value;
                profile_set(next, cx)
            });
        let choice = |id: &'static str,
                      aria: &'static str,
                      value: Option<bool>,
                      field: fn(&mut GameOverride, Option<bool>)| {
            let set = Rc::clone(&set);
            let own = own.clone();
            Segmented::new(
                id,
                aria,
                vec![
                    Segment::new(None, "Default"),
                    Segment::new(Some(false), "Off"),
                    Segment::new(Some(true), "On"),
                ],
                Some(value),
            )
            .on_change(move |value, _, cx| {
                let mut next = own.clone();
                field(&mut next, *value);
                set(next, cx);
            })
        };
        let word = |on: bool| if on { "On" } else { "Off" };
        let close_this = this.clone();
        div()
            .id("game-panel")
            .role(Role::Group)
            .aria_label(format!("Settings of {}", row.name))
            .flex()
            .flex_col()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if kit::key(event) == Some("escape") {
                    cx.stop_propagation();
                    close_this
                        .update(cx, |this, cx| this.close_panel(window, cx))
                        .ok();
                }
            })
            .child(head)
            .child(super::row(
                "game-length",
                "Length",
                &format!("Default is {}, the length in Clip.", clip_length(seconds)),
                length,
                cx,
            ))
            .child(super::row(
                "game-profile",
                "Profile",
                &format!(
                    "Default is {}, the profile in Clip.",
                    profile_word(config.clip.profile)
                ),
                profile,
                cx,
            ))
            .child(super::row(
                "game-microphone",
                "Microphone",
                &format!(
                    "Default is {}, the switch in Audio.",
                    word(config.audio.microphone)
                ),
                choice("game-microphone", "Microphone", own.microphone, |o, v| {
                    o.microphone = v
                }),
                cx,
            ))
            .child(super::row(
                "game-discord",
                "Discord voice",
                &format!(
                    "Default is {}, the switch in Audio.",
                    word(config.audio.discord_voice)
                ),
                choice(
                    "game-discord",
                    "Discord voice",
                    own.discord_voice,
                    |o, v| o.discord_voice = v,
                ),
                cx,
            ))
            .when(self.model.read(cx).buffer_restarts(cx), |el| {
                el.child(
                    InfoBar::new("game-restarts", MarkKind::Info, "Buffer restarts")
                        .tip(TIP_RESTARTS),
                )
            })
            .into_any_element()
    }
}

impl Render for GamesSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = div().flex().flex_col().flex_1();
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return section;
        };
        let games = config.games.clone();
        let rows = self.rows(cx);
        // 1 sort of the rows for each frame: the index, `Off` and the panel read the same rows.
        let shown: Vec<Row> = rows
            .iter()
            .filter(|row| self.is_shown(row))
            .cloned()
            .collect();
        let off = rows.iter().filter(|row| !row.on).count();
        let section = section
            .child(self.render_auto_start(&games, cx))
            .child(self.render_now(cx))
            .child(self.render_folders(&games, cx));
        let panel_row = self
            .panel
            .as_ref()
            .and_then(|key| rows.iter().find(|row| &row.key == key).cloned());
        if let Some(row) = panel_row {
            // The index and its head are not drawn: no switch of it has a place, and no menu.
            self.built.clear();
            self.close_hidden_menus(&[], window, cx);
            if self.add_menu.is_open(cx) {
                let add = self.add_menu.clone();
                window.defer(cx, move |window, cx| add.close(window, cx));
            }
            return section.child(self.render_panel(&row, &config, cx));
        }
        if self.panel.is_some() {
            // The row of the panel went away.
            self.panel = None;
        }
        let section = section.child(self.render_head(&games, rows.len(), shown.len(), off, cx));
        if self.scan.is_some() && shown.is_empty() {
            self.built.clear();
            self.close_hidden_menus(&[], window, cx);
            return section.child(self.render_empty(rows.is_empty(), cx));
        }
        let index = self.render_index(&config, &shown, window, cx);
        section.child(index)
    }
}

/// The tests that read the inner state of the section (the count of the scans, the frames of
/// new rows, the rows that a frame built, the scroll handle): the tests through the window
/// are in `tests/screens/settings_storage_games_highlights.rs`.
#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use fn8_types::config::GameOverride;
    use fn8_view::format::clip_length;
    use gpui::{Entity, TestAppContext, VisualTestContext};

    use super::{GameScan, GamesSection, own_text};
    use crate::screens::settings::Section as _;
    use crate::screens::settings::test_app::section_with;

    /// The section Games of the sample app.
    fn games(cx: &mut TestAppContext) -> (&mut VisualTestContext, Entity<GamesSection>) {
        let (cx, _, section) = section_with::<GamesSection>(cx, "games", "Games", |_| {});
        (cx, section)
    }

    #[gpui::test]
    fn a_new_folder_frames_its_new_games(cx: &mut TestAppContext) {
        let (cx, section) = games(cx);
        // The scan after the add finds 1 game in the new folder.
        let mut after = sample_scan(&section, cx);
        let mut game = after.games[0].clone();
        game.id = r"folder:e:\itch\celeste 64".into();
        game.name = "Celeste 64".into();
        game.folder = PathBuf::from(r"E:\Itch\Celeste 64");
        after.games.push(game);
        cx.update(|window, cx| {
            section.update(cx, |section, cx| {
                section
                    .model
                    .update(cx, |model, _| model.set_sample_games(Ok(after)));
                section.folder_picked(PathBuf::from(r"E:\Itch"), true, window, cx)
            })
        });
        cx.run_until_parked();
        let (snack, folders) = section.read_with(cx, |section, cx| {
            let snack = section.model.read(cx).snack(cx).map(|snack| {
                format!(
                    "{} {}",
                    snack.text,
                    snack.detail.clone().unwrap_or_default()
                )
            });
            (snack, section.games(cx).expect("a config").folders)
        });
        assert_eq!(snack.as_deref(), Some("Folder added 1 game"));
        assert!(folders.contains(&PathBuf::from(r"E:\Itch")));
        let framed = section.read_with(cx, |section, _| section.new_keys.clone());
        assert!(
            framed.contains(r"game:folder:e:\itch\celeste 64"),
            "{framed:?}"
        );
    }

    /// A kept section: the programs of `Add game` that arrive after the user left and came back
    /// open no menu, and a scan of an older read changes nothing.
    #[gpui::test]
    fn the_replies_after_a_leave_change_nothing(cx: &mut TestAppContext) {
        let (cx, section) = games(cx);
        cx.update(|window, cx| {
            section.update(cx, |section, cx| {
                section.open_add_menu(window, cx);
                section.shown(false, window, cx);
                section.shown(true, window, cx);
            })
        });
        cx.run_until_parked();
        assert!(
            section.read_with(cx, |section, cx| !section.add_menu.is_open(cx)),
            "the menu of the first visit opened"
        );
        cx.update(|_, cx| {
            section.update(cx, |section, cx| {
                let old = section.scans;
                section.scans += 1;
                let empty = GameScan {
                    games: Vec::new(),
                    missing_folders: Vec::new(),
                };
                assert!(section.scanned(old, Ok(empty), cx).is_none());
                assert!(
                    section
                        .scan
                        .as_ref()
                        .is_some_and(|scan| !scan.games.is_empty())
                );
            })
        });
    }

    /// The scan of the samples that the section read.
    fn sample_scan(section: &Entity<GamesSection>, cx: &mut VisualTestContext) -> GameScan {
        section.read_with(cx, |section, _| section.scan.clone().expect("a scan"))
    }

    /// A scan of `count` games of a folder like the first game of `sample`, named `Game 001`
    /// and up.
    fn many_games(sample: &GameScan, count: usize) -> GameScan {
        let template = sample.games[0].clone();
        let games = (1..=count)
            .map(|n| {
                let mut game = template.clone();
                game.id = format!("steam:{n}");
                game.name = format!("Game {n:03}");
                game
            })
            .collect();
        GameScan {
            games,
            missing_folders: Vec::new(),
        }
    }

    /// The index after a search from a scrolled place builds the rows of the search, with no
    /// key or pointer event after the change (GPUI clamps the offset and notifies nobody).
    #[gpui::test]
    fn the_index_after_a_shrink_builds_its_rows(cx: &mut TestAppContext) {
        let (cx, section) = games(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        let many = many_games(&sample_scan(&section, cx), 60);
        cx.update(|_, cx| {
            section.update(cx, |section, cx| {
                section.scan = Some(many);
                let at = gpui::point(gpui::px(0.0), gpui::px(-1500.0));
                section.list.set_offset(at);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            section.update(cx, |section, cx| {
                // `Game 005` and `Game 050` to `Game 059`.
                section.query = "05".into();
                cx.notify();
            })
        });
        cx.run_until_parked();
        assert_eq!(section.read_with(cx, |section, _| section.built.len()), 11);
    }

    /// The index after a maximize builds the rows that now fit, with no key or pointer event.
    #[gpui::test]
    fn the_index_after_a_resize_builds_the_rows_that_fit(cx: &mut TestAppContext) {
        let (cx, section) = games(cx);
        cx.simulate_resize(gpui::size(gpui::px(1280.0), gpui::px(800.0)));
        let many = many_games(&sample_scan(&section, cx), 200);
        cx.update(|_, cx| {
            section.update(cx, |section, cx| {
                section.scan = Some(many);
                cx.notify();
            })
        });
        cx.run_until_parked();
        let small = section.read_with(cx, |section, _| section.built.len());
        cx.simulate_resize(gpui::size(gpui::px(2560.0), gpui::px(1440.0)));
        cx.run_until_parked();
        let (large, view) = section.read_with(cx, |section, _| {
            (
                section.built.len(),
                f32::from(section.list.bounds().size.height),
            )
        });
        assert!(
            large as f32 >= view / super::ROW_PX && large > small,
            "{large} rows in {view} px after the maximize, {small} before"
        );
    }

    #[test]
    fn the_title_of_custom_names_each_own_setting() {
        let own = GameOverride {
            clip_seconds: Some(60),
            microphone: Some(false),
            discord_voice: Some(true),
            ..Default::default()
        };
        assert_eq!(
            own_text(&own),
            format!("Custom settings: {}, Mic off, Discord on", clip_length(60))
        );
    }
}
