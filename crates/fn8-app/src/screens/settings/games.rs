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

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use fn8_types::config::{Config, EncodeProfile, GameOverride, GamesConfig};
use fn8_ui::{GameProgram, GameScan};
use fn8_view::buffer::{NowKind, now_view};
use fn8_view::format::{clip_length, file_name, folder_of};
use fn8_view::games::{
    Lists, Row, add_folder, add_game, entry_fits, ignore, index_rows, is_empty_override, lists_of,
    matches, new_games_in, override_of, remove_entry, remove_folder, restore, set_entry, set_game,
    set_override,
};
use fn8_view::icon::Icon as ViewIcon;
use gpui::{
    Anchor, App, AppContext as _, Context, ElementId, Entity, FocusHandle, Focusable as _,
    FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, WeakEntity, Window, anchored, deferred, div, point,
    prelude::FluentBuilder as _, px,
};

use super::{Section, fill_list, row};
use crate::icons::IconName;
use crate::kit::{
    self, Button, Help, Icon, IconButton, InfoBar, KindTag, Mark, MarkKind, ScrollArea, Segment,
    Segmented, Select, StyleExt as _, Switch, TextInput, TextInputEvent, data, text,
};
use crate::model::{AppModel, PartKind, RealCall, Snack, SnackAction, SnackRun};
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

// CCR 3: the lengths and the profiles of Settings > Clip (`LENGTHS`, `PROFILES` of
// `Settings.svelte`) also make the rows of WP-GP9; they belong in `fn8_view`. Until then the
// panel of a game keeps this copy.
/// The lengths of the row `Length` of Settings > Clip, in seconds.
pub const LENGTHS: [u32; 9] = [15, 30, 45, 60, 90, 120, 180, 240, 300];
/// The profiles with their words (`PROFILES` of `Settings.svelte`).
pub const PROFILES: [(EncodeProfile, &str); 3] = [
    (EncodeProfile::Fluid, "Fluid"),
    (EncodeProfile::Sharp, "Sharp"),
    (EncodeProfile::Classic, "Classic"),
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

/// The word of a profile.
fn profile_word(profile: EncodeProfile) -> &'static str {
    PROFILES
        .iter()
        .find(|(value, _)| *value == profile)
        .map_or("Fluid", |(_, word)| word)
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

// CCR 5: the symbol of a state of the recorder (`fn8_view::icon::Icon`) is a private function
// of `shell/top_bar.rs`; it belongs in `icons.rs` (`impl From<ViewIcon> for IconName`).
/// The symbol of `icon`.
pub(super) fn view_icon(icon: ViewIcon) -> IconName {
    match icon {
        ViewIcon::StateOff => IconName::StateOff,
        ViewIcon::StateAuto => IconName::StateAuto,
        ViewIcon::StateBuffering => IconName::StateBuffering,
        ViewIcon::StateSaving => IconName::StateSaving,
        ViewIcon::StateError => IconName::StateError,
        ViewIcon::Bang => IconName::Bang,
        ViewIcon::Info => IconName::Info,
    }
}

// CCR 4: the path rule of the index (`fn8_games::paths::normalize`: no case, `/` is `\`, no
// end separator) is not public in `fn8_view`; the missing folders need it. Until
// `fn8_view::games::normalize` exists, this copy follows it for drive paths.
/// A path for a comparison: no case, `\` for `/`, no repeated or trailing separator.
pub fn normalize(path: &str) -> String {
    let plain = path.trim().trim_matches('"').replace('/', "\\");
    let mut out = String::with_capacity(plain.len());
    let mut after_separator = false;
    for ch in plain.chars() {
        if ch == '\\' {
            if !after_separator {
                out.push('\\');
            }
            after_separator = true;
        } else {
            out.extend(ch.to_lowercase());
            after_separator = false;
        }
    }
    while out.ends_with('\\') {
        out.pop();
    }
    out
}

/// The focus handles of the switches of a list, by the key of the row: the list moves the
/// focus with the arrow keys.
pub(super) type SwitchFocus = Rc<RefCell<HashMap<String, FocusHandle>>>;

// CCR 1: a kit `Switch` has no `with_focus` (as `Button` has), so a list cannot move the focus
// to the switch of another row and cannot make the list 1 Tab stop. Until the kit adds it,
// this wrapper reads the focus handle that the switch keeps under its ID: it asks for it at the
// same place in the element tree as the switch, so `kit::use_focus` finds the same state.
/// A kit switch of a row of a list, whose focus handle the list keeps.
#[derive(IntoElement)]
pub(super) struct ListSwitch {
    id: ElementId,
    switch: Switch,
    key: String,
    handles: SwitchFocus,
    focus_now: bool,
}

impl ListSwitch {
    /// The switch `switch` with the ID `id` of the row `key`; `focus_now`: it takes the focus
    /// after this frame.
    pub(super) fn new(
        id: ElementId,
        switch: Switch,
        key: String,
        handles: &SwitchFocus,
        focus_now: bool,
    ) -> Self {
        Self {
            id,
            switch,
            key,
            handles: Rc::clone(handles),
            focus_now,
        }
    }
}

impl RenderOnce for ListSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // A component renders inside the name of its type (`request_layout_component` of
        // GPUI 0.3.0), so the switch reads its state 1 level deeper than this wrapper.
        let focus = window.with_id(ElementId::from(std::any::type_name::<Switch>()), |window| {
            kit::use_focus(&self.id, window, cx)
        });
        self.handles
            .borrow_mut()
            .insert(self.key.clone(), focus.clone());
        if self.focus_now {
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        self.switch
    }
}

/// An item of a [`LocalMenu`]: its word, data after it, a tooltip and its action.
#[derive(Clone)]
struct LocalItem {
    label: SharedString,
    detail: Option<SharedString>,
    title: Option<SharedString>,
    run: SnackRun,
}

impl LocalItem {
    fn new(label: impl Into<SharedString>, run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self {
            label: label.into(),
            detail: None,
            title: None,
            run: Rc::new(run),
        }
    }
}

/// The open state of a [`LocalMenu`].
#[derive(Clone)]
struct MenuOpen {
    items: Vec<Option<LocalItem>>,
    active: usize,
    up: bool,
}

impl MenuOpen {
    fn new(items: Vec<Option<LocalItem>>, up: bool) -> Self {
        let active = items.iter().position(Option::is_some).unwrap_or(0);
        Self { items, active, up }
    }

    /// The next item that is no separator, `step` from the active one (no wrap).
    fn step(&mut self, step: isize) {
        let reachable: Vec<usize> = (0..self.items.len())
            .filter(|&index| self.items[index].is_some())
            .collect();
        let Some(at) = reachable.iter().position(|&index| index == self.active) else {
            return;
        };
        let next = (at as isize + step).clamp(0, reachable.len() as isize - 1) as usize;
        self.active = reachable[next];
    }
}

// CCR 2: the kit menu opens only from its `...` button (`MenuButton`) or a select: `Add game` is
// a button with words, and `A` and Shift+F10 open a menu from a key. Until the kit has a menu of
// a button with words that a key opens, this local menu has the look and the keys of the kit
// menu: Up, Down, Home, End, Enter, Space, Esc and Tab, a press outside closes it.
/// A menu that the section opens below or above its opener.
#[derive(IntoElement)]
struct LocalMenu {
    id: ElementId,
    aria: SharedString,
    open: MenuOpen,
    focus: FocusHandle,
    section: WeakEntity<GamesSection>,
}

/// The opener of the open menu.
#[derive(Clone, Debug, PartialEq, Eq)]
enum MenuOf {
    /// `Add game`.
    Add,
    /// `More` of the row with this key.
    More(String),
}

impl RenderOnce for LocalMenu {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let items = Rc::new(self.open.items.clone());
        let active = self.open.active;
        let keys_section = self.section.clone();
        let out_section = self.section.clone();
        let rows = items.iter().enumerate().map(|(index, item)| {
            let Some(item) = item else {
                return div()
                    .id(kit::child_id(&self.id, format!("separator-{index}")))
                    .flex_none()
                    .h(px(size::LINE))
                    .my(px(size::SPACE_1))
                    .bg(c.stroke)
                    .into_any_element();
            };
            let current = index == active;
            let item_id = kit::child_id(&self.id, format!("item-{index}"));
            let selector = format!("{}-item-{index}", self.id);
            let run = Rc::clone(&item.run);
            let section = self.section.clone();
            let hover_section = self.section.clone();
            let title = item.title.clone();
            div()
                .id(item_id.clone())
                .role(Role::MenuItem)
                .aria_label(item.label.clone())
                .on_click(move |_, window, cx| {
                    section
                        .update(cx, |section, cx| section.close_menu(true, window, cx))
                        .ok();
                    run(window, cx);
                })
                .debug_selector(move || selector.clone())
                .flex()
                .flex_none()
                .items_center()
                .gap(px(size::SPACE_2))
                .h(px(size::CONTROL_HEIGHT))
                .px(px(size::SPACE_3))
                .cursor_pointer()
                .whitespace_nowrap()
                .on_mouse_move(move |_, _, cx| {
                    hover_section
                        .update(cx, |section, cx| section.set_menu_active(index, cx))
                        .ok();
                })
                .map(|el| {
                    if current {
                        el.bg(c.inv).text_color(c.on_inv)
                    } else {
                        el.text_color(c.text)
                    }
                })
                .when_some(title, |el, title| {
                    el.tooltip(move |_, cx| kit::tip_view(title.clone(), cx))
                })
                .child(data(kit::child_id(&item_id, "label"), item.label.clone()))
                .children(item.detail.clone().map(|detail| {
                    div()
                        .text_color(if current { c.on_inv } else { c.text_tertiary })
                        .child(data(kit::child_id(&item_id, "detail"), detail))
                }))
                .into_any_element()
        });
        let menu = div()
            .id(self.id.clone())
            .role(Role::Menu)
            .aria_label(self.aria.clone())
            .key_context(kit::KEY_CAPTURE)
            .track_focus(&self.focus)
            .occlude()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let Some(pressed) = kit::key(event) else {
                    return;
                };
                let handled = keys_section
                    .update(cx, |section, cx| section.menu_key(pressed, window, cx))
                    .unwrap_or(false);
                if handled {
                    cx.stop_propagation();
                }
            })
            .on_mouse_down_out(move |_, window, cx| {
                out_section
                    .update(cx, |section, cx| section.close_menu(false, window, cx))
                    .ok();
            })
            .flex()
            .flex_col()
            .min_w(px(168.0))
            .max_w(px(size::SETTINGS_MAX_WIDTH))
            .py(px(size::SPACE_1))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.surface_raised)
            .type_style(font::BODY)
            .children(rows);
        let (place, anchor, offset) = if self.open.up {
            (
                div().absolute().top_0().right_0(),
                Anchor::BottomRight,
                -size::SPACE_1,
            )
        } else {
            (
                div().absolute().bottom_0().right_0(),
                Anchor::TopRight,
                size::SPACE_1,
            )
        };
        place.size_0().child(
            deferred(
                anchored()
                    .anchor(anchor)
                    .offset(point(px(0.0), px(offset)))
                    .child(menu),
            )
            .with_priority(1),
        )
    }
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
    /// The open menu and its opener.
    menu: Option<(MenuOf, MenuOpen)>,
    /// The programs of `Add game` are being read.
    menu_loading: bool,
    /// The row whose settings show in the place of the index.
    panel: Option<String>,
    list: ScrollHandle,
    /// The index asked for 1 more frame to know its height.
    asked_height: bool,
    switches: SwitchFocus,
    add_focus: FocusHandle,
    menu_focus: FocusHandle,
    back_focus: FocusHandle,
    folder_focus: HashMap<String, FocusHandle>,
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
            AppModel::observe(&model, PartKind::Status, cx, |_, cx| cx.notify()),
            cx.subscribe_in(&search, _window, Self::on_search),
        ];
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
            menu: None,
            menu_loading: false,
            panel: None,
            list: ScrollHandle::new(),
            asked_height: false,
            switches: Rc::new(RefCell::new(HashMap::new())),
            add_focus: cx.focus_handle(),
            menu_focus: cx.focus_handle(),
            back_focus: cx.focus_handle(),
            folder_focus: HashMap::new(),
            shown: false,
            _subscriptions: subscriptions,
        }
    }

    fn shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = shown;
        if shown {
            // `onMount` of `GamesSection.svelte`: the scan runs each time the section opens.
            self.rescan(cx);
            return;
        }
        // The Svelte section ends when it hides: its search, filter, menu and panel end too.
        self.menu = None;
        self.panel = None;
        self.off_only = false;
        self.off_shown.clear();
        self.query = SharedString::default();
        self.search.update(cx, |input, cx| input.set_text("", cx));
        let _ = window;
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
            .filter(|row| {
                matches(row, &self.query)
                    && (!self.off_only || !row.on || self.off_shown.contains(&row.key))
            })
            .collect()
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
        self.model.update(cx, |model, cx| {
            let flush = model.config_flush();
            // The tuple runs the write first, then the scan; the sample scan of a quiet model
            // follows in the same statement (the gate of `AppModel::real`).
            model
                .real(RealCall::ScanGames, cx, move |app| {
                    (flush.flush(app), app.scan_games()).1
                })
                .unwrap_or_else(|| model.scan_games(cx))
        })
    }

    /// Read the games again (`rescan`): when the section opens and after each change of
    /// `games.folders`. A failed scan keeps the last one.
    fn rescan(&mut self, cx: &mut Context<Self>) {
        let task = self.scan_task(cx);
        cx.spawn(async move |this, cx| {
            let scan = task.await;
            this.update(cx, |this, cx| this.scanned(scan, cx)).ok();
        })
        .detach();
    }

    /// The scan `scan` arrived.
    fn scanned(
        &mut self,
        scan: Result<GameScan, String>,
        cx: &mut Context<Self>,
    ) -> Option<GameScan> {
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
        self.save(remove_entry(&games, &entry), false, cx);
        self.offer_undo("Removed", row.name.clone(), before, cx);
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
        self.save(change.games, false, cx);
        self.flash(vec![change.row], true, cx);
        self.offer_undo("Ignored", change.name, before, cx);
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

    /// The menu `Add game`: the programs with a window, a separator, `Browse…`.
    fn open_add_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() || self.menu_loading {
            return;
        }
        self.menu_loading = true;
        // The real programs with a window, or the sample programs of a quiet model.
        let task = self.model.update(cx, |model, cx| {
            model
                .real(RealCall::GamePrograms, cx, |app| app.game_programs())
                .unwrap_or_else(|| model.game_programs(cx))
        });
        cx.spawn_in(window, async move |this, cx| {
            let programs = task.await.unwrap_or_else(|error| {
                tracing::warn!("the programs of Add game: {error}");
                Vec::new()
            });
            this.update_in(cx, |this, window, cx| {
                this.show_add_menu(programs, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn show_add_menu(
        &mut self,
        programs: Vec<GameProgram>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu_loading = false;
        if !self.shown {
            return;
        }
        let this = cx.weak_entity();
        let mut items: Vec<Option<LocalItem>> = programs
            .into_iter()
            .map(|program| {
                let path = program.path.to_string_lossy().into_owned();
                let this = this.clone();
                let run_path = path.clone();
                let mut item = LocalItem::new(program.exe, move |_, cx| {
                    this.update(cx, |this, cx| this.add_program(&run_path, cx))
                        .ok();
                });
                item.detail = Some(file_name(folder_of(&path)).to_owned().into());
                item.title = Some(path.into());
                Some(item)
            })
            .collect();
        if !items.is_empty() {
            items.push(None);
        }
        let browse = this.clone();
        items.push(Some(LocalItem::new("Browse…", move |window, cx| {
            browse.update(cx, |this, cx| this.browse(window, cx)).ok();
        })));
        self.menu = Some((MenuOf::Add, MenuOpen::new(items, false)));
        window.focus(&self.menu_focus, cx);
        cx.notify();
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
            if let Some(focus) = self.folder_focus.get(&normalize(&folder.to_string_lossy())) {
                window.focus(focus, cx);
            }
            return;
        };
        let before = self.scan.clone().unwrap_or(GameScan {
            games: Vec::new(),
            missing_folders: Vec::new(),
        });
        self.save(next, false, cx);
        let task = self.scan_task(cx);
        cx.spawn(async move |this, cx| {
            let scan = task.await;
            this.update(cx, |this, cx| {
                let after = this.scanned(scan, cx);
                let found: Vec<String> = after
                    .as_ref()
                    .map(|after| {
                        new_games_in(&before, after, &folder)
                            .iter()
                            .map(|game| format!("game:{}", game.id))
                            .collect()
                    })
                    .unwrap_or_default();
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
        self.save(remove_folder(&games, folder), false, cx);
        self.rescan(cx);
        self.offer_undo("Removed", folder.display().to_string(), before, cx);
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
                    if let Some(key) = self.tab_key(cx) {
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

    /// The row whose switch is the Tab stop of the index.
    fn tab_key(&self, cx: &App) -> Option<String> {
        let shown = self.shown_rows(cx);
        shown
            .iter()
            .find(|row| Some(&row.key) == self.focus_key.as_ref())
            .or_else(|| shown.iter().find(|row| !row.locked))
            .map(|row| row.key.clone())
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

    /// Give the focus to the switch of the row `key`, after it shows.
    fn focus_row(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_key = Some(key.to_owned());
        self.scroll_to_key(key, cx);
        match self.switches.borrow().get(key) {
            Some(focus) if self.visible_now(key, cx) => window.focus(focus, cx),
            _ => self.focus_next = Some(key.to_owned()),
        }
        cx.notify();
    }

    /// The row `key` is built in the current window of the index.
    fn visible_now(&self, key: &str, cx: &App) -> bool {
        let shown = self.shown_rows(cx);
        let (first, last) = self.window_of(shown.len());
        shown[first..last].iter().any(|row| row.key == key)
    }

    /// The range of the rows of `total` that the index builds: the rows in view.
    fn window_of(&self, total: usize) -> (usize, usize) {
        let view = f32::from(self.list.bounds().size.height);
        if view <= 0.0 {
            return (0, total.min(FIRST_ROWS));
        }
        let scrolled = -f32::from(self.list.offset().y);
        let first = ((scrolled / ROW_PX).floor().max(0.0) as usize).min(total);
        let last = (((scrolled + view) / ROW_PX).ceil() as usize).min(total);
        (first, last.max(first))
    }

    /// A key on the switch of the row at `at` of the index (`onListKey`).
    fn list_key(
        &mut self,
        at: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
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
        // A switch of a scan game while `Auto start` is off takes no focus (CCR 1): the keys
        // move over the rows whose switch can have it.
        let open: Vec<usize> = (0..shown.len()).filter(|&i| !shown[i].locked).collect();
        let place = open.iter().position(|&i| i >= at).unwrap_or(0);
        let target = match (key, modifiers.shift) {
            ("down", false) => Some((place + 1).min(open.len().saturating_sub(1))),
            ("up", false) => Some(place.saturating_sub(1)),
            ("home", false) => Some(0),
            ("end", false) => Some(open.len().saturating_sub(1)),
            ("pagedown", false) => {
                let goal = at + page;
                Some(open.iter().rposition(|&i| i <= goal).unwrap_or(place))
            }
            ("pageup", false) => {
                let goal = at.saturating_sub(page);
                Some(open.iter().position(|&i| i >= goal).unwrap_or(place))
            }
            _ => None,
        };
        if let Some(target) = target {
            if let Some(&index) = open.get(target) {
                let key = shown[index].key.clone();
                self.focus_row(&key, window, cx);
            }
            return true;
        }
        if key == "delete" && !modifiers.shift && row.entry.is_some() {
            self.remove(&row.key, window, cx);
            return true;
        }
        if (key == "f10" && modifiers.shift) || key == "menu" {
            self.open_more(&row.key, at, window, cx);
            return true;
        }
        false
    }

    /// The menu `More` of the row `key` at `at`: below the row, above it in the lower half of
    /// the index. A second press closes it.
    fn open_more(&mut self, key: &str, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(&self.menu, Some((MenuOf::More(open), _)) if open == key) {
            self.close_menu(false, window, cx);
            return;
        }
        let view = f32::from(self.list.bounds().size.height);
        let scrolled = -f32::from(self.list.offset().y);
        let bottom = (at as f32 + 1.0) * ROW_PX - scrolled;
        let up = view > 0.0 && bottom > view / 2.0;
        let this = cx.weak_entity();
        let row_key = key.to_owned();
        let item = LocalItem::new("Settings", move |window, cx| {
            this.update(cx, |this, cx| this.open_panel(&row_key, window, cx))
                .ok();
        });
        self.menu = Some((
            MenuOf::More(key.to_owned()),
            MenuOpen::new(vec![Some(item)], up),
        ));
        window.focus(&self.menu_focus, cx);
        cx.notify();
    }

    /// Close the open menu. `chosen`: an item ran; else the focus goes back to the opener.
    fn close_menu(&mut self, chosen: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((which, _)) = self.menu.take() else {
            return;
        };
        if !chosen {
            match which {
                MenuOf::Add => window.focus(&self.add_focus, cx),
                MenuOf::More(key) => self.focus_row(&key, window, cx),
            }
        }
        cx.notify();
    }

    fn set_menu_active(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some((_, open)) = self.menu.as_mut()
            && open.active != index
            && open.items.get(index).is_some_and(Option::is_some)
        {
            open.active = index;
            cx.notify();
        }
    }

    /// A key of the open menu: `true` when the menu took it.
    fn menu_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((_, open)) = self.menu.as_mut() else {
            return false;
        };
        match key {
            "down" => open.step(1),
            "up" => open.step(-1),
            "home" => open.step(-(open.items.len() as isize)),
            "end" => open.step(open.items.len() as isize),
            "enter" | "space" => {
                let run = open
                    .items
                    .get(open.active)
                    .cloned()
                    .flatten()
                    .map(|item| item.run);
                self.close_menu(true, window, cx);
                // The action updates this section: it runs after this update.
                if let Some(run) = run {
                    window.defer(cx, move |window, cx| run(window, cx));
                }
                return true;
            }
            "escape" => {
                self.close_menu(false, window, cx);
                return true;
            }
            "tab" => {
                self.close_menu(false, window, cx);
                return false;
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// The settings of the row `key` show in the place of the head and of the index.
    pub fn open_panel(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_key = Some(key.to_owned());
        self.panel = Some(key.to_owned());
        // CCR 6: `GameSettings.svelte` gives the focus to the select `Length`; a kit select
        // has no `with_focus`, so the focus goes to `Index`, 3 Tab stops before it.
        window.focus(&self.back_focus, cx);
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
        let icon = Icon::new(view_icon(now.icon), c.text);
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
            cells.push(
                div()
                    .id(cell_id.clone())
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(size::SPACE_1))
                    .h(px(size::CONTROL_HEIGHT))
                    .pl(px(size::SPACE_2))
                    .border(px(size::LINE))
                    .border_color(c.stroke_control)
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
        let open = matches!(self.menu, Some((MenuOf::Add, _)));
        let add_this = this.clone();
        let add = Button::new("add-game", "Add game")
            .icon(IconName::Plus)
            .hint("A")
            .title("Add a program as a game (A)")
            .pressed(open)
            .expanded(open)
            .with_focus(self.add_focus.clone())
            .on_click(move |_, window, cx| {
                add_this
                    .update(cx, |this, cx| {
                        if matches!(this.menu, Some((MenuOf::Add, _))) {
                            this.close_menu(false, window, cx);
                        } else {
                            this.open_add_menu(window, cx);
                        }
                    })
                    .ok();
            });
        let menu = match &self.menu {
            Some((MenuOf::Add, open)) => Some(LocalMenu {
                id: "add-game-menu".into(),
                aria: "Add game".into(),
                open: open.clone(),
                focus: self.menu_focus.clone(),
                section: this.clone(),
            }),
            _ => None,
        };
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
                    .child(div().relative().flex_none().child(add).children(menu)),
            )
            .into_any_element()
    }

    fn render_empty(&self, matched: bool, cx: &mut Context<Self>) -> gpui::AnyElement {
        let base = div()
            .id("game-empty")
            .flex()
            .items_center()
            .gap(px(size::SPACE_2))
            .py(px(size::SPACE_4))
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
        let c = theme(cx).colors;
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
        let (first, last) = self.window_of(total);
        let focus_next = self.focus_next.take();
        let query = self.query.trim().to_lowercase();
        self.switches.borrow_mut().clear();
        let mut rows = Vec::with_capacity(last - first);
        for (at, row) in shown.iter().enumerate().take(last).skip(first) {
            rows.push(self.render_row(at, row, config, &query, focus_next.as_deref(), cx));
        }
        if let Some(key) = focus_next
            && !shown[first..last].iter().any(|row| row.key == key)
        {
            self.focus_next = Some(key);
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
                .border_t(px(size::LINE))
                .border_color(c.stroke)
                .child(ScrollArea::new("game-scroll").track(&self.list).child(list)),
        )
        .into_any_element()
    }

    fn render_row(
        &self,
        at: usize,
        row: &Row,
        config: &Config,
        query: &str,
        focus_next: Option<&str>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme(cx).colors;
        let this = cx.weak_entity();
        let id = SharedString::from(format!("game-{}", row.key));
        let new = self.new_keys.contains(&row.key);
        let own = override_of(&config.games, row).cloned();
        let title: SharedString = row.title.clone().into();
        let name_color = if row.on { c.text } else { c.text_tertiary };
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
                .title(format!("Remove {}", row.name))
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| this.remove(&key, window, cx))
                        .ok();
                })
                .into_any_element()
            }
            None => div().flex_none().w(px(24.0)).into_any_element(),
        };
        let toggle_row = row.clone();
        let toggle_this = this.clone();
        let switch_id: ElementId = SharedString::from(format!("{id}-switch")).into();
        let switch = Switch::new(switch_id.clone(), format!("Record {}", row.name), row.on)
            .disabled(row.locked)
            .on_change(move |_, _, cx| {
                toggle_this
                    .update(cx, |this, cx| this.toggle(&toggle_row, cx))
                    .ok();
            });
        let switch = ListSwitch::new(
            switch_id,
            switch,
            row.key.clone(),
            &self.switches,
            focus_next == Some(row.key.as_str()),
        );
        let more_open = matches!(&self.menu, Some((MenuOf::More(key), _)) if key == &row.key);
        let more_this = this.clone();
        let more_key = row.key.clone();
        let more = IconButton::new(
            SharedString::from(format!("{id}-more")),
            IconName::More,
            format!("More for {}", row.name),
        )
        .quiet()
        .title("More (Shift+F10)")
        .expanded(more_open)
        .on_click(move |_, window, cx| {
            more_this
                .update(cx, |this, cx| this.open_more(&more_key, at, window, cx))
                .ok();
        });
        let menu = match &self.menu {
            Some((MenuOf::More(key), open)) if key == &row.key => Some(LocalMenu {
                id: SharedString::from(format!("{id}-more-menu")).into(),
                aria: format!("More for {}", row.name).into(),
                open: open.clone(),
                focus: self.menu_focus.clone(),
                section: this.clone(),
            }),
            _ => None,
        };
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
            .gap(px(size::SPACE_2))
            .px(px(size::SPACE_2))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .when(new, |el| {
                el.border(px(size::LINE_STRONG)).border_color(c.text)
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
                    .text_color(c.text_secondary)
                    .type_style(font::CAPTION)
                    .child(text(SharedString::from(format!("{id}-source")), row.source)),
            )
            .child(remove)
            .child(switch)
            .child(div().relative().flex_none().child(more).children(menu))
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
                            .with_focus(self.back_focus.clone())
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
        let length = Select::new("game-length", "Length", lengths, own.clip_seconds).on_change(
            move |value, _, cx| {
                let mut next = length_own.clone();
                next.clip_seconds = *value;
                length_set(next, cx)
            },
        );
        let profiles: Vec<Segment<Option<EncodeProfile>>> =
            std::iter::once(Segment::new(None, "Default"))
                .chain(
                    PROFILES
                        .iter()
                        .map(|&(profile, word)| Segment::new(Some(profile), word)),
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
            .border_t(px(size::LINE))
            .border_color(c.stroke)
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
        let shown = self.shown_rows(cx);
        let off = rows.iter().filter(|row| !row.on).count();
        let section = section
            .child(self.render_auto_start(&games, cx))
            .child(self.render_now(cx))
            .child(self.render_folders(&games, cx));
        if let Some(row) = self.panel_row(cx) {
            return section.child(self.render_panel(&row, &config, cx));
        }
        if self.panel.is_some() {
            // The row of the panel went away.
            self.panel = None;
        }
        let section = section.child(self.render_head(&games, rows.len(), shown.len(), off, cx));
        if self.scan.is_some() && rows.is_empty() {
            return section.child(self.render_empty(true, cx));
        }
        if self.scan.is_some() && shown.is_empty() {
            return section.child(self.render_empty(false, cx));
        }
        let index = self.render_index(&config, &shown, window, cx);
        section.child(index)
    }
}
