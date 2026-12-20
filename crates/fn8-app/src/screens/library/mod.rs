//! The Library (`Library.svelte`, `design/v2/spec.md` sections 5, 16, 20 and 24): the clip
//! cards in a grid with the day headers, the sidebar with the lists, the games and the storage
//! (or the cap meter), the toolbar with the search, the sort and the favorites (or the
//! selection toolbar), the info bars, and the keys of the cards.
//!
//! The state that outlives the screen (the list, the game, the search, the sort, the card with
//! the focus, the order for Prev and Next of the editor, the card to focus after the editor) is
//! the part `PartKind::Library` of the model. The screen reads the clips from the backend each
//! time that this state changes (`refresh`), and after each event of the recorder and the queue
//! that changes the library.
//!
//! The cost (fn8 runs beside a game, and the Library can show on a second monitor): the shell
//! draws the screen with no cache around it (`ScreenEntry::own_cache`), and each card in view
//! is a cached view of its own ([`CardView`]) that draws again only when a value that it shows
//! changes. So a picture of the hover preview draws 1 card. The screen draws again only for a
//! value that it shows: not for each change of the recorder status, each percent of a job of a
//! clip that is not in the grid, or each step of an update download. The clips are shared
//! (`Rc`): a draw copies no clip.
//!
//! The parts of the screen:
//!
//! - this file: the view, its state, the keys and the hover preview;
//! - `actions.rs`: the actions of a card and of a selection (the backend calls);
//! - `render.rs`: the sidebar, the toolbar, the info bars, the grid, the cards and the empty
//!   states;
//! - `preview.rs`: the player of the hover preview and the frame at 1 s.

mod actions;
mod preview;
mod render;

pub use render::CardView;

use preview::{PREVIEW_AREA, Preview, STILL_KEEP, STILL_LOADS, Still, StillError};
use render::CardProps;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use fn8_player::{Playback, Player, PlayerError};
use fn8_types::config::BufferMode;
use fn8_types::events::RecorderState;
use fn8_ui::{
    AppEvent, ClipList, ClipSort, HighlightGame, HighlightsUsage, LibraryClip, QueuedExport,
    StorageUsage, UiEvent, UpdateInfo,
};
use fn8_view::buffer::{NoVideoView, no_video_view};
use fn8_view::card_marks::{CardMark, CardMarkFacts, card_mark, queue_state};
use fn8_view::card_preview::{CardPreview, PREVIEW_DELAY_MS};
use fn8_view::disk::{DiskBarView, disk_bar};
use fn8_view::exports::ExportFollower;
use fn8_view::format::{day_key, day_label, download_text, time_of_day};
use fn8_view::highlights::{LostBar, lost_bar, tabs_shown};
use fn8_view::navigation::{LibraryViewState, resolve_return_focus};
use fn8_view::thumbs::ReadyThumbs;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, RenderImage, SharedString,
    Subscription, Task, WeakEntity, Window, actions,
};

use crate::icons::IconName;
use crate::kit::card::FitFoot;
use crate::kit::{
    GridHandle, InputLook, MenuHandle, THUMB_CACHE_SIZE, TextInput, TextInputEvent, ThumbCache,
};
use crate::model::{AppModel, PartKind, Snack, local_offset_min_at};
use crate::shell::{AppView, Route, Screen, ScreenEntry, ScreenId, screen_key};

/// The name of the screen: its key context and its root.
const NAME: &str = "Library";

/// The keys of the Library with the list `Clips` and no tabs (`keysOf("clips", false)`); the
/// screen sets the keys of its state with [`AppModel::set_screen_keys`] ([`keys_of`]).
const KEYS: &[(&str, &str)] = &[
    ("Enter", "Edit"),
    ("Space", "Select"),
    ("Ctrl+C", "Copy"),
    ("F", "Favorite"),
    ("F2", "Rename"),
    ("Del", "Delete"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+A", "Select all"),
    ("/", "Search"),
    ("Q", "Queue"),
    ("Ctrl+,", "Settings"),
];

/// The entry of the Library in [`crate::shell::SCREENS`]. The screen caches its own parts (the
/// cards): the hover preview draws its card only.
pub const ENTRY: ScreenEntry = ScreenEntry::of::<LibraryView>(
    ScreenId::Library,
    Some("Library"),
    Some("Ctrl+1"),
    "Library",
    KEYS,
)
.own_cache();

/// The grid changes this long after the last key in the search field (`SEARCH_DELAY_MS`).
pub const SEARCH_DELAY: Duration = Duration::from_millis(150);

/// A new card shows its frame this long, and `Copied` stays this long (`CONFIRM_MS`).
pub const CONFIRM: Duration = Duration::from_millis(fn8_view::motion::DUR_CONFIRM_MS as u64);

/// The Keys list of the list `list` (`keysOf` of `Library.svelte`, spec sections 5 and
/// 20.11): `K` and `H` with the 2 lists, and no `F` in the list Highlights.
pub fn keys_of(list: ClipList, tabs: bool) -> Vec<(SharedString, SharedString)> {
    let highlights = list == ClipList::Highlights;
    let mut keys: Vec<(&str, &str)> = vec![("Enter", "Edit"), ("Space", "Select")];
    if highlights {
        keys.push(("K", "Keep"));
    }
    keys.push(("Ctrl+C", "Copy"));
    if !highlights {
        keys.push(("F", "Favorite"));
    }
    keys.extend([
        ("F2", "Rename"),
        ("Del", "Delete"),
        ("Ctrl+Z", "Undo"),
        ("Ctrl+A", "Select all"),
        ("/", "Search"),
    ]);
    if tabs {
        keys.push(("H", "Clips/Highlights"));
    }
    keys.extend([("Q", "Queue"), ("Ctrl+,", "Settings")]);
    keys.into_iter()
        .map(|(key, action)| (key.into(), action.into()))
        .collect()
}

actions!(
    fn8_library,
    [
        /// Enter: open the focused card in the editor.
        Edit,
        /// Space: select the focused card or remove it from the selection.
        ToggleSelect,
        /// Ctrl+C: copy the selection, or the focused card.
        Copy,
        /// K: keep the selection, or the focused card (the list Highlights).
        Keep,
        /// F: favorite the selection, or the focused card (the list Clips).
        Favorite,
        /// F2: rename the focused card.
        Rename,
        /// Del: delete the selection, or the focused card.
        Delete,
        /// Ctrl+A: select each clip of the grid.
        SelectAll,
        /// Ctrl+Z: undo the last delete or keep.
        Undo,
        /// H: the other list.
        SwitchList,
        /// `/` and Ctrl+F: the search field.
        Search,
        /// Esc: clear the selection.
        ClearSelection,
        /// Shift+F10 and the ContextMenu key: the `...` menu of the focused card.
        OpenMenu,
        /// Left: the card before.
        MoveLeft,
        /// Right: the card after.
        MoveRight,
        /// Up: the card above.
        MoveUp,
        /// Down: the card below.
        MoveDown,
        /// Home: the first card.
        MoveFirst,
        /// End: the last card.
        MoveLast,
        /// Shift+Left: select to the card before.
        SelectLeft,
        /// Shift+Right: select to the card after.
        SelectRight,
        /// Shift+Up: select to the card above.
        SelectUp,
        /// Shift+Down: select to the card below.
        SelectDown,
        /// Shift+Home: select to the first card.
        SelectFirst,
        /// Shift+End: select to the last card.
        SelectLast,
        /// Page Up: the grid scrolls up by its height (the focus stays).
        PageUp,
        /// Page Down: the grid scrolls down by its height (the focus stays).
        PageDown,
    ]
);

/// A move of the focus in the grid (`moves` of `onGridKey`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    Left,
    Right,
    Up,
    Down,
    First,
    Last,
}

/// The filter of the last read of the clips: a change of it reads the clips again (the
/// `$effect` of `Library.svelte` line 197).
#[derive(Clone, Debug, PartialEq, Eq)]
struct FilterKey {
    list: ClipList,
    game: Option<String>,
    favorites_only: bool,
    query: String,
    sort: ClipSort,
}

impl FilterKey {
    fn of(library: &LibraryViewState) -> Self {
        Self {
            list: library.list,
            game: library.game.clone(),
            favorites_only: library.favorites_only,
            query: library.query.clone(),
            sort: library.sort,
        }
    }
}

/// A section of the grid: a day with its header (sorted by time), or all cards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DaySection {
    /// The day header (`Today`, `Fri 4 Dec`), or `None` for the sorts by size.
    pub label: Option<String>,
    /// The count of cards of the day.
    pub count: usize,
}

/// The Fit of a card (`fitJobs`): its job, followed in the queue.
struct FitJob {
    /// The clip (for `Export failed` and `Retry`).
    clip: LibraryClip,
    /// The job; `None` while the queue takes it.
    id: Option<u64>,
    follower: ExportFollower,
}

/// The info bar of a recorder in the state `error`, as it shows.
#[derive(Clone, Debug, PartialEq)]
enum ErrorShown {
    /// `No frames` (exclusive full screen).
    NoFrames,
    /// `No video` of the watchdog, with `Retry` (the mode to ask for) and `PC check`.
    NoVideo { bar: NoVideoView, retry: BufferMode },
    /// Another error, with `Retry` and `Details` (the encoder and the error).
    Error {
        title: String,
        encoder: String,
        error: String,
        retry: BufferMode,
    },
}

/// What the Library shows of the recorder status: its info bars. The screen draws again only
/// when it changes: not for a press of the push-to-talk key, each F8 or the free disk space
/// of each status.
#[derive(Clone, Debug, Default, PartialEq)]
struct StatusShown {
    error: Option<ErrorShown>,
    disk: Option<DiskBarView>,
    lost: Option<LostBar>,
}

/// What the Library shows of the update: the bar `Update ready` or `Downloading` with its
/// text (`12.4/31.8 MB`, not each byte of the download).
#[derive(Clone, Debug, Default, PartialEq)]
struct UpdateShown {
    found: Option<UpdateInfo>,
    download: Option<String>,
    installing: bool,
}

/// What the grid shows of the export queue: the mark and the Fit of each card of a job.
type JobsShown = Vec<(usize, Option<CardMark>, Option<FitFoot>)>;

/// The Library screen.
pub struct LibraryView {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    focus: FocusHandle,
    /// The clips of the filter, in the order of the sort (`clips`).
    clips: Vec<Rc<LibraryClip>>,
    /// The clips of the list with no filter, newest first (`all`).
    all: Vec<Rc<LibraryClip>>,
    /// The cap meter and the clips that expire next; `None` until read.
    usage: Option<HighlightsUsage>,
    storage: Option<StorageUsage>,
    /// The first read of the clips ended.
    loaded: bool,
    /// The games with a detector, for the text of the empty list Highlights.
    detectors: Vec<HighlightGame>,
    ready: ReadyThumbs,
    /// The cards of the grid in order (`shown`), the place of each, the offset of the local
    /// time at the date of each (`local_offset_min_at`), and the sections.
    shown: Vec<Rc<LibraryClip>>,
    shown_at: HashMap<PathBuf, usize>,
    shown_offsets: Vec<i32>,
    /// The ID of the cell of each card in the grid (its path).
    shown_keys: Rc<Vec<SharedString>>,
    sections: Vec<DaySection>,
    /// The offset of the local time of each date of a clip that the screen read (1 Windows
    /// call for each clip, not for each draw).
    offsets: HashMap<i64, i32>,
    /// The search text of the cards (`view.query`).
    query: SharedString,
    /// The clips of the list Highlights that the cap takes next (`expiring`).
    expiring: HashSet<PathBuf>,
    selected: HashSet<PathBuf>,
    anchor: Option<PathBuf>,
    renaming: Option<PathBuf>,
    rename: Entity<TextInput>,
    copied: Option<PathBuf>,
    copied_task: Option<Task<()>>,
    /// The cards that show the frame of a new clip, with the count of their flash.
    new_paths: HashMap<PathBuf, u64>,
    flashes: u64,
    fits: HashMap<PathBuf, FitJob>,
    last_deleted: Vec<PathBuf>,
    last_kept: Vec<PathBuf>,
    /// A delete runs: a second delete waits for its reply.
    removing: bool,
    /// Del is down (from its press to its release): its repeats delete nothing more, so a
    /// held Del deletes 1 batch, not card after card.
    delete_down: bool,
    save_error: Option<String>,
    over_notice: Option<LibraryClip>,
    fit_error: Option<LibraryClip>,
    show_details: bool,
    /// The search fields of the 2 lists (`Search clips`, `Search highlights`): 1 text.
    search: Entity<TextInput>,
    search_highlights: Entity<TextInput>,
    search_task: Option<Task<()>>,
    refresh_run: u64,
    /// The new cards and the saved clip of the reads that did not land yet: the read that
    /// lands shows them (a newer read replaces an older one).
    pending_arrivals: Vec<PathBuf>,
    pending_over: Option<PathBuf>,
    filter: Option<FilterKey>,
    grid: GridHandle,
    cache: Entity<ThumbCache>,
    games_focus: FocusHandle,
    games_scroll: gpui::ScrollHandle,
    /// The focus handle of each card, made when the card is first drawn or focused.
    cards: Rc<RefCell<HashMap<PathBuf, FocusHandle>>>,
    /// The view of each card in view.
    card_views: Rc<RefCell<HashMap<PathBuf, Entity<CardView>>>>,
    /// The `...` menu of the card with the focus ring (Shift+F10, the ContextMenu key).
    menu: MenuHandle,
    /// The menu of the ring card opens when that card is in view (Shift+F10 on a card out of
    /// view scrolls to it first).
    menu_due: bool,
    /// The card of the ring that the menu belongs to: a new card of the ring closes it.
    menu_ring: Option<PathBuf>,
    hovered: Option<PathBuf>,
    preview: CardPreview,
    player: Option<Preview>,
    /// The count of the opens of a preview: an open that lands after a newer one, a leave of
    /// the card or of the screen starts nothing.
    preview_opens: u64,
    preview_timer: Option<Task<()>>,
    /// The cards that the grid builds in the frame that draws now.
    building: Rc<RefCell<HashSet<PathBuf>>>,
    /// The cards that the grid built in the last frame: the cards in view.
    in_view: Rc<RefCell<HashSet<PathBuf>>>,
    /// The versions (`file|bytes`) whose video does not play. Each open tries them again.
    broken: HashSet<String>,
    /// The frame at 1 s of each card with no thumbnail, by its version (`Thumb.svelte` line
    /// 52).
    stills: HashMap<String, Still>,
    /// The count of the stills that load now.
    stills_loading: usize,
    /// Set at the leave: the stills that load stop.
    still_stop: Arc<AtomicBool>,
    /// The thumbnail files that did not load (a draw writes them): the card shows its frame
    /// at 1 s.
    failed_thumbs: Rc<RefCell<HashSet<PathBuf>>>,
    /// The done jobs that the screen knows (`doneJobs`).
    done_jobs: Option<HashSet<u64>>,
    /// What the screen shows of the status, the queue and the update.
    status_shown: StatusShown,
    jobs_shown: JobsShown,
    update_shown: UpdateShown,
    /// The screen shows (between `open` and `left`). The shell keeps the view after a leave:
    /// while it is false, the view moves no focus, takes no return to a card, starts no
    /// preview and no timer, and a reply changes the data only.
    shown_now: bool,
    epoch: Instant,
    /// The window of the screen, for a step that needs it after a call with no window.
    window: gpui::AnyWindowHandle,
    /// The count of the renders of the screen view (the tests of the cost).
    renders: u64,
    _subscriptions: Vec<Subscription>,
}

impl Screen for LibraryView {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            let mut input = TextInput::new("Search clips", cx);
            input.set_placeholder("Search");
            input
        });
        let search_highlights = cx.new(|cx| {
            let mut input = TextInput::new("Search highlights", cx);
            input.set_placeholder("Search");
            input
        });
        let rename = cx.new(|cx| {
            let mut input = TextInput::new("Clip title", cx);
            input.set_max_chars(80);
            input.set_look(InputLook::Title, cx);
            input
        });
        let mut subscriptions = vec![
            AppModel::observe_in(&model, PartKind::Library, window, cx, |this, window, cx| {
                this.library_changed(window, cx);
            }),
            AppModel::observe_in(&model, PartKind::Jobs, window, cx, |this, window, cx| {
                this.jobs_changed(window, cx);
            }),
            AppModel::observe_in(&model, PartKind::Config, window, cx, |this, window, cx| {
                if !this.preview_allowed(window, cx) {
                    this.stop_preview(window, cx);
                }
                // The bar `No detection` reads the config too.
                this.status_shown = this.status_shown(cx);
                cx.notify();
            }),
            AppModel::observe(&model, PartKind::Status, cx, |this, cx| {
                let shown = this.status_shown(cx);
                if shown != this.status_shown {
                    this.status_shown = shown;
                    cx.notify();
                }
            }),
            AppModel::observe(&model, PartKind::Update, cx, |this, cx| {
                let shown = this.update_shown(cx);
                if shown != this.update_shown {
                    this.update_shown = shown;
                    cx.notify();
                }
            }),
            cx.subscribe_in(&model, window, |this, _, event: &AppEvent, window, cx| {
                if let AppEvent::Ui(event) = event {
                    this.ui_event(event, window, cx);
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    // The frames at 1 s load only in an active window.
                    this.load_stills(window, cx);
                } else {
                    this.stop_preview(window, cx);
                    // A key that goes up in another window sends no release here.
                    this.delete_down = false;
                }
            }),
            // A hidden window (minimized, the tray) can skip the loss of the focus.
            cx.observe_window_visibility(window, |this, visibility, window, cx| {
                if !visibility.is_visible() {
                    this.stop_preview(window, cx);
                }
            }),
        ];
        for input in [&search, &search_highlights] {
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                |this, _, event: &TextInputEvent, window, cx| this.search_event(event, window, cx),
            ));
        }
        subscriptions.push(cx.subscribe_in(
            &rename,
            window,
            |this, _, event: &TextInputEvent, window, cx| match event {
                TextInputEvent::Submitted(_) => this.finish_rename(true, true, window, cx),
                // A card that scrolled out of view takes its input with it, and an active
                // window then sends the blur: the rename stays (`grid_drawn` gives the focus
                // back when the card is in view again, and saves it when the user goes on
                // elsewhere).
                TextInputEvent::Blurred(_) if this.renaming_out_of_view() => {}
                TextInputEvent::Blurred(_) => this.finish_rename(true, true, window, cx),
                TextInputEvent::Cancelled => this.finish_rename(false, true, window, cx),
                TextInputEvent::Changed(_) => {}
            },
        ));
        let cache = ThumbCache::new(THUMB_CACHE_SIZE, &model, cx);
        let detectors_task = model.read(cx).call(cx, |app| app.highlight_games());
        cx.spawn(async move |this, cx| {
            let found = detectors_task.await;
            this.update(cx, |this, cx| {
                this.detectors = found;
                cx.notify();
            })
            .ok();
        })
        .detach();
        let search_text = model.read(cx).library(cx).search_text.clone();
        for input in [&search, &search_highlights] {
            input.update(cx, |input, cx| input.set_text(search_text.clone(), cx));
        }
        let query = model.read(cx).library(cx).query.clone().into();
        let mut view = Self {
            model,
            app,
            focus,
            clips: Vec::new(),
            all: Vec::new(),
            usage: None,
            storage: None,
            loaded: false,
            detectors: Vec::new(),
            ready: ReadyThumbs::new(),
            shown: Vec::new(),
            shown_at: HashMap::new(),
            shown_offsets: Vec::new(),
            shown_keys: Rc::new(Vec::new()),
            sections: Vec::new(),
            offsets: HashMap::new(),
            query,
            expiring: HashSet::new(),
            selected: HashSet::new(),
            anchor: None,
            renaming: None,
            rename,
            copied: None,
            copied_task: None,
            new_paths: HashMap::new(),
            flashes: 0,
            fits: HashMap::new(),
            last_deleted: Vec::new(),
            last_kept: Vec::new(),
            removing: false,
            delete_down: false,
            save_error: None,
            over_notice: None,
            fit_error: None,
            show_details: false,
            search,
            search_highlights,
            search_task: None,
            refresh_run: 0,
            pending_arrivals: Vec::new(),
            pending_over: None,
            filter: None,
            grid: GridHandle::new(),
            cache,
            games_focus: cx.focus_handle().tab_stop(true),
            games_scroll: gpui::ScrollHandle::new(),
            cards: Rc::new(RefCell::new(HashMap::new())),
            card_views: Rc::new(RefCell::new(HashMap::new())),
            menu: MenuHandle::new(cx),
            menu_due: false,
            menu_ring: None,
            hovered: None,
            preview: CardPreview::new(),
            player: None,
            preview_opens: 0,
            preview_timer: None,
            building: Rc::new(RefCell::new(HashSet::new())),
            in_view: Rc::new(RefCell::new(HashSet::new())),
            broken: HashSet::new(),
            stills: HashMap::new(),
            stills_loading: 0,
            still_stop: Arc::new(AtomicBool::new(false)),
            failed_thumbs: Rc::new(RefCell::new(HashSet::new())),
            done_jobs: None,
            status_shown: StatusShown::default(),
            jobs_shown: Vec::new(),
            update_shown: UpdateShown::default(),
            shown_now: false,
            epoch: cx.background_executor().now(),
            window: window.window_handle(),
            renders: 0,
            _subscriptions: subscriptions,
        };
        view.status_shown = view.status_shown(cx);
        view.update_shown = view.update_shown(cx);
        view
    }

    fn open(&mut self, _route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        self.shown_now = true;
        // `Thumb.svelte` keeps `Broken` and a failed picture for 1 mount: each open tries the
        // files again.
        self.broken.clear();
        self.stills
            .retain(|_, still| !matches!(still, Still::Failed));
        self.failed_thumbs.borrow_mut().clear();
        self.still_stop = Arc::new(AtomicBool::new(false));
        // A search text that waited for its 150 ms at the leave applies now.
        let library = self.library(cx);
        if library.search_text != library.query {
            let text = library.search_text.clone();
            self.update_library(|library| library.query = text, cx);
        }
        self.refresh(Vec::new(), None, window, cx);
    }

    /// The user went to another screen. The shell keeps this view: each notice, the selection
    /// and an open rename go (Svelte unmounts the screen), and nothing of it acts any more.
    fn left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown_now = false;
        self.hovered = None;
        self.stop_preview(window, cx);
        self.menu.close(window, cx);
        self.menu_due = false;
        self.delete_down = false;
        // The frames at 1 s that load stop.
        self.still_stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
        // `Library.svelte` discards an open rename when it unmounts.
        self.finish_rename(false, false, window, cx);
        self.search_task = None;
        // `Library.svelte` loses its undo lists when it unmounts: Ctrl+Z after the return
        // restores nothing of before the leave. The `Undo` of a snackbar carries its own paths.
        self.last_deleted.clear();
        self.last_kept.clear();
        self.save_error = None;
        self.over_notice = None;
        self.fit_error = None;
        self.show_details = false;
        self.copied = None;
        self.copied_task = None;
        self.selected.clear();
        self.anchor = None;
        self.sync_status(cx);
        cx.notify();
    }

    fn bind_keys(cx: &mut App) {
        cx.bind_keys([
            screen_key("enter", Edit, NAME),
            screen_key("space", ToggleSelect, NAME),
            screen_key("ctrl-c", Copy, NAME),
            screen_key("k", Keep, NAME),
            screen_key("f", Favorite, NAME),
            screen_key("f2", Rename, NAME),
            screen_key("delete", Delete, NAME),
            screen_key("ctrl-a", SelectAll, NAME),
            screen_key("ctrl-z", Undo, NAME),
            screen_key("h", SwitchList, NAME),
            screen_key("/", Search, NAME),
            screen_key("ctrl-f", Search, NAME),
            screen_key("escape", ClearSelection, NAME),
            screen_key("shift-f10", OpenMenu, NAME),
            screen_key("menu", OpenMenu, NAME),
            screen_key("left", MoveLeft, NAME),
            screen_key("right", MoveRight, NAME),
            screen_key("up", MoveUp, NAME),
            screen_key("down", MoveDown, NAME),
            screen_key("home", MoveFirst, NAME),
            screen_key("end", MoveLast, NAME),
            screen_key("shift-left", SelectLeft, NAME),
            screen_key("shift-right", SelectRight, NAME),
            screen_key("shift-up", SelectUp, NAME),
            screen_key("shift-down", SelectDown, NAME),
            screen_key("shift-home", SelectFirst, NAME),
            screen_key("shift-end", SelectLast, NAME),
            screen_key("pageup", PageUp, NAME),
            screen_key("pagedown", PageDown, NAME),
        ]);
    }
}

impl LibraryView {
    /// The state of the Library that outlives the screen.
    fn library<'a>(&self, cx: &'a App) -> &'a LibraryViewState {
        self.model.read(cx).library(cx)
    }

    /// Change the state of the Library that outlives the screen.
    fn update_library(&self, change: impl FnOnce(&mut LibraryViewState), cx: &mut App) {
        self.model
            .update(cx, |model, cx| model.update_library(change, cx));
    }

    /// The model of the app.
    pub fn model(&self) -> &Entity<AppModel> {
        &self.model
    }

    /// The first read of the clips ended.
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// The list that shows.
    pub fn list(&self, cx: &App) -> ClipList {
        self.library(cx).list
    }

    /// The 2 tabs show while Save highlights is on or the list Highlights has a clip (spec
    /// section 20.5).
    fn tabs(&self, cx: &App) -> bool {
        let config = self.model.read(cx).config(cx);
        tabs_shown(
            config.map(|config| &config.highlights),
            self.usage.as_ref().map_or(0, |usage| usage.clip_count),
        )
    }

    /// The cards of the grid in order.
    pub fn shown(&self) -> &[Rc<LibraryClip>] {
        &self.shown
    }

    /// The sections of the grid: a day with its header, or all cards with no header.
    pub fn sections(&self) -> &[DaySection] {
        &self.sections
    }

    /// The selected clips, in the order of the grid (`selection`): a copy of each, for an
    /// action.
    pub fn selection(&self) -> Vec<LibraryClip> {
        self.selected_clips()
            .map(|clip| LibraryClip::clone(clip))
            .collect()
    }

    /// The selected clips, in the order of the grid, with no copy.
    fn selected_clips(&self) -> impl Iterator<Item = &Rc<LibraryClip>> {
        self.clips
            .iter()
            .filter(|clip| self.selected.contains(&clip.path))
    }

    /// The path of the card whose title the user renames.
    pub fn renaming(&self) -> Option<&Path> {
        self.renaming.as_deref()
    }

    /// The player of the hover preview that plays.
    pub fn preview_player(&self) -> Option<&Entity<Player>> {
        self.player.as_ref().map(|preview| &preview.player)
    }

    /// The clip of the card that plays its hover preview, and the file that plays
    /// (`file|bytes`).
    pub fn preview_clip(&self) -> Option<(&Path, &str)> {
        self.player
            .as_ref()
            .map(|preview| (preview.path.as_path(), preview.version.as_str()))
    }

    /// The pictures of the thumbnails in their cache.
    pub fn thumb_cache(&self) -> &Entity<ThumbCache> {
        &self.cache
    }

    /// The layout of the grid: its columns and the cards in view.
    pub fn grid(&self) -> &GridHandle {
        &self.grid
    }

    /// The count of the renders of the screen view.
    pub fn renders(&self) -> u64 {
        self.renders
    }

    /// The count of the draws of the card of `path`, while it is in view.
    pub fn card_draws(&self, path: &Path, cx: &App) -> Option<u64> {
        self.card_views
            .borrow()
            .get(path)
            .map(|card| card.read(cx).draws())
    }

    /// The clip that the card of `path` draws, while it is in view (the same clip as the
    /// list of the screen: the card copies none).
    pub fn card_clip(&self, path: &Path, cx: &App) -> Option<Rc<LibraryClip>> {
        self.card_views
            .borrow()
            .get(path)
            .map(|card| card.read(cx).clip())
    }

    /// The focus handle of the card of `path` (made on the first use).
    pub fn card_focus(&self, path: &Path, cx: &mut App) -> FocusHandle {
        card_focus(&self.cards, path, cx)
    }

    /// The time since the screen was made, for the hover preview.
    fn now_ms(&self, cx: &App) -> u64 {
        cx.background_executor()
            .now()
            .saturating_duration_since(self.epoch)
            .as_millis() as u64
    }

    /// The search field of the list that shows.
    fn search_input(&self, cx: &App) -> &Entity<TextInput> {
        match self.list(cx) {
            ClipList::Clips => &self.search,
            ClipList::Highlights => &self.search_highlights,
        }
    }

    /// The state of the Library changed: a new filter reads the clips again; a new card of the
    /// ring closes the menu of the old one.
    fn library_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.library(cx);
        let key = FilterKey::of(library);
        if self.query != library.query.as_str() {
            self.query = library.query.clone().into();
        }
        let ring = library.focus_path.clone();
        if self.filter.as_ref() != Some(&key) && self.filter.is_some() {
            self.refresh(Vec::new(), None, window, cx);
        }
        if ring != self.menu_ring {
            self.menu_ring = ring;
            if self.menu.is_open(cx) {
                self.menu.close(window, cx);
            }
        }
        cx.notify();
    }

    /// The values that the card of `path` shows now; `None` for a card that is not in the
    /// grid. A card view takes them at each change of the screen and draws again only when
    /// they differ.
    fn card_props(&self, path: &Path, cx: &App) -> Option<CardProps> {
        let index = *self.shown_at.get(path)?;
        let clip = &self.shown[index];
        let jobs = self.model.read(cx).jobs(cx);
        let fit = self.fits.get(path).map(|fit| fit_foot(fit, jobs));
        let queue = if fit.is_some() {
            None
        } else {
            queue_state(path, jobs)
        };
        let version = Self::version(clip);
        Some(CardProps {
            index,
            clip: Rc::clone(clip),
            offset_min: self.shown_offsets[index],
            query: self.query.clone(),
            selected: self.selected.contains(path),
            selecting: !self.selected.is_empty(),
            expiring: self.expiring.contains(path),
            is_new: self.new_paths.contains_key(path),
            copied: self.copied.as_deref() == Some(path),
            ring: self.library(cx).focus_path.as_deref() == Some(path),
            hovered: self.hovered.as_deref() == Some(path),
            mark: card_mark(CardMarkFacts {
                broken: self.broken.contains(&version),
                queue,
                edited: clip.edited.is_some(),
            }),
            still: self.still(clip),
            fit,
            rename: (self.renaming.as_deref() == Some(path)).then(|| self.rename.clone()),
            preview: self
                .player
                .as_ref()
                .filter(|preview| preview.path == path)
                .map(|preview| preview.player.clone()),
        })
    }

    /// The info bars of the status that show now.
    fn status_shown(&self, cx: &App) -> StatusShown {
        let model = self.model.read(cx);
        let status = model.status(cx).flatten();
        let error = status
            .filter(|status| status.state == RecorderState::Error)
            .map(|status| {
                let error = status.error.clone().unwrap_or_default();
                if error.to_lowercase().contains("no frames") {
                    return ErrorShown::NoFrames;
                }
                let retry = match status.buffer_mode {
                    BufferMode::Off => BufferMode::On,
                    mode => mode,
                };
                let at_ms = model.error_at(cx).unwrap_or_else(now_unix_ms);
                let at = time_of_day(at_ms, local_offset_min_at(at_ms));
                match no_video_view(Some(status), &at) {
                    Some(bar) => ErrorShown::NoVideo { bar, retry },
                    None => ErrorShown::Error {
                        title: status.error.clone().unwrap_or_else(|| "Error".to_owned()),
                        encoder: status.encoder.clone(),
                        error,
                        retry,
                    },
                }
            });
        let highlights = status.map(|status| &status.highlights);
        let lost_at = highlights
            .and_then(|highlights| highlights.lost.as_ref())
            .map_or(0, |lost| local_offset_min_at(lost.since_ms as i64));
        StatusShown {
            error,
            disk: disk_bar(status),
            lost: lost_bar(
                highlights,
                model.config(cx).map(|config| &config.highlights),
                lost_at,
            ),
        }
    }

    /// The update bar that shows now.
    fn update_shown(&self, cx: &App) -> UpdateShown {
        let state = self.model.read(cx).update(cx);
        UpdateShown {
            found: state.found.clone(),
            download: state.download.map(|download| {
                if download.total_bytes > 0 {
                    download_text(download.done_bytes, download.total_bytes)
                } else {
                    String::new()
                }
            }),
            installing: state.installing,
        }
    }

    /// The marks and the Fits of the cards of the grid that have a job.
    fn jobs_shown(&self, jobs: &[QueuedExport]) -> JobsShown {
        let mut at: Vec<usize> = jobs
            .iter()
            .map(|job| &job.clip_path)
            .chain(self.fits.keys())
            .filter_map(|path| self.shown_at.get(path).copied())
            .collect();
        at.sort_unstable();
        at.dedup();
        at.into_iter()
            .map(|index| {
                let path = &self.shown[index].path;
                let fit = self.fits.get(path).map(|fit| fit_foot(fit, jobs));
                let queue = if fit.is_some() {
                    None
                } else {
                    queue_state(path, jobs)
                };
                let mark = card_mark(CardMarkFacts {
                    broken: false,
                    queue,
                    edited: false,
                });
                (index, mark, fit)
            })
            .collect()
    }

    /// Read the clips, the storage and the cap again (`refresh`). `arrivals`: the cards of new
    /// clips, which show their frame; `over`: a saved clip that shows `Over 20 MB` when it is
    /// over its limit. A newer read keeps them: the read that lands shows them.
    pub fn refresh(
        &mut self,
        arrivals: Vec<PathBuf>,
        over: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh_run += 1;
        let run = self.refresh_run;
        self.pending_arrivals.extend(arrivals);
        if over.is_some() {
            self.pending_over = over;
        }
        let library = self.library(cx);
        let key = FilterKey::of(library);
        let query = library.query.trim().to_owned();
        let filter = fn8_ui::ClipFilter {
            game: library.game.clone(),
            favorites_only: library.favorites_only && library.list == ClipList::Clips,
            query: (!query.is_empty()).then_some(query),
            sort: library.sort,
            list: Some(library.list),
        };
        let everything = fn8_ui::ClipFilter {
            game: None,
            favorites_only: false,
            query: None,
            sort: ClipSort::Newest,
            list: Some(library.list),
        };
        self.filter = Some(key.clone());
        let task = self.model.read(cx).call(cx, move |app| {
            let found = app.list_clips(Some(filter))?;
            let all = app.list_clips(Some(everything))?;
            let usage = app.highlights_usage().ok();
            let storage = app.get_storage_usage()?;
            Ok::<_, String>((found, all, usage, storage))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                if run != this.refresh_run {
                    return;
                }
                let arrivals = std::mem::take(&mut this.pending_arrivals);
                let over = this.pending_over.take();
                match result {
                    Ok((found, all, usage, storage)) => {
                        this.apply(found, all, usage, storage, key.list, arrivals, window, cx);
                        // A reply after the leave sets no notice.
                        if this.shown_now
                            && let Some(over) = over
                            && let Some(clip) = this.all.iter().find(|clip| clip.path == over)
                            && crate::kit::card::is_over(clip)
                        {
                            let at = clip.created_unix_ms;
                            this.over_notice = Some(LibraryClip::clone(clip));
                            // The time of the bar: its offset is read here, not in a draw.
                            this.offsets
                                .entry(at)
                                .or_insert_with(|| local_offset_min_at(at));
                        }
                    }
                    Err(error) => {
                        tracing::warn!("{error}");
                        this.model.update(cx, |model, cx| {
                            model.show_snack(Snack::new(Some(IconName::Cross), "Failed"), cx)
                        });
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Show the answer of a read of the clips (`refresh` after its `await`): the cards, the
    /// counts, the selection that still exists, and the card with the focus (the card of the
    /// editor after a return, else the first card when the focused card is gone).
    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &mut self,
        mut found: Vec<LibraryClip>,
        mut all: Vec<LibraryClip>,
        usage: Option<HighlightsUsage>,
        storage: StorageUsage,
        list: ClipList,
        arrivals: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ready.fill(&mut [&mut found, &mut all]);
        // A new card shows its frame only while the screen shows (`Library.svelte` refreshes
        // with no arrivals when it mounts again).
        if self.shown_now {
            for path in arrivals {
                self.flash(path, cx);
            }
        }
        self.clips = found.into_iter().map(Rc::new).collect();
        self.all = all.into_iter().map(Rc::new).collect();
        self.usage = usage;
        self.storage = Some(storage);
        self.loaded = true;
        let paths: HashSet<&PathBuf> = self.clips.iter().map(|clip| &clip.path).collect();
        self.selected.retain(|path| paths.contains(path));
        let created: HashSet<i64> = self.all.iter().map(|clip| clip.created_unix_ms).collect();
        self.offsets.retain(|at, _| created.contains(at));
        self.recompute(cx);
        let known: HashSet<&PathBuf> = self.all.iter().map(|clip| &clip.path).collect();
        self.cards
            .borrow_mut()
            .retain(|path, _| known.contains(path));
        // A rename whose card left the grid (a search, a filter, the other list) ends with a
        // save, so that no card key stays dead (the blur of `ClipCard.svelte`).
        if self
            .renaming
            .as_ref()
            .is_some_and(|path| !self.shown_at.contains_key(path))
        {
            self.finish_rename(true, false, window, cx);
        }
        let library = self.library(cx);
        let returns = library.return_path.is_some() || library.return_index.is_some();
        // The return to a card waits for the screen: a reply that arrives while another screen
        // shows leaves it for the read of the next open.
        if self.shown_now && returns {
            let visible: Vec<PathBuf> = self.shown.iter().map(|clip| clip.path.clone()).collect();
            let target = resolve_return_focus(
                &visible,
                library.return_path.as_deref(),
                library.return_index,
            )
            .cloned();
            self.update_library(
                |library| {
                    library.return_path = None;
                    library.return_index = None;
                },
                cx,
            );
            self.focus_card(target, window, cx);
        } else if library
            .focus_path
            .as_ref()
            .is_none_or(|path| !self.shown_at.contains_key(path))
        {
            let first = self.shown.first().map(|clip| clip.path.clone());
            self.update_library(|library| library.focus_path = first, cx);
        }
        if let Some(playing) = self.preview.playing()
            && !self.shown_at.contains_key(playing)
        {
            // The card that plays left the list (a search, a delete): its preview stops.
            self.stop_preview(window, cx);
        }
        self.follow_version(window, cx);
        // With Save highlights off and an empty list, the library is the library of section 5.
        if list == ClipList::Highlights && !self.tabs(cx) {
            self.show_list(ClipList::Clips, window, cx);
        }
        if self.library(cx).expires_only && self.expiring.is_empty() {
            self.update_library(|library| library.expires_only = false, cx);
        }
        self.jobs_shown = self.jobs_shown(self.model.read(cx).jobs(cx));
        self.sync_status(cx);
        cx.notify();
    }

    /// The cards of the grid and their sections from the clips and the state (`shown`,
    /// `groups`). The offset of the local time of each date is read once for each clip.
    fn recompute(&mut self, cx: &App) {
        let library = self.library(cx);
        self.expiring = if library.list == ClipList::Highlights {
            self.usage
                .as_ref()
                .map(|usage| usage.expiring.iter().cloned().collect())
                .unwrap_or_default()
        } else {
            HashSet::new()
        };
        // `Expires next` filters only while a clip expires (`visible` of `refresh`): the last
        // kept clip shows the whole list, not `No match`.
        let expires = library.expires_only && !self.expiring.is_empty();
        let grouped = matches!(library.sort, ClipSort::Newest | ClipSort::Oldest);
        self.shown = self
            .clips
            .iter()
            .filter(|clip| !expires || self.expiring.contains(&clip.path))
            .cloned()
            .collect();
        self.shown_at = self
            .shown
            .iter()
            .enumerate()
            .map(|(index, clip)| (clip.path.clone(), index))
            .collect();
        self.shown_keys = Rc::new(
            self.shown
                .iter()
                .map(|clip| SharedString::from(clip.path.display().to_string()))
                .collect(),
        );
        let offsets = &mut self.offsets;
        self.shown_offsets = self
            .shown
            .iter()
            .map(|clip| {
                *offsets
                    .entry(clip.created_unix_ms)
                    .or_insert_with(|| local_offset_min_at(clip.created_unix_ms))
            })
            .collect();
        let now_ms = now_unix_ms();
        let mut sections: Vec<(String, DaySection)> = Vec::new();
        for (clip, &offset) in self.shown.iter().zip(&self.shown_offsets) {
            if !grouped {
                match sections.last_mut() {
                    Some((_, section)) => section.count += 1,
                    None => sections.push((
                        String::new(),
                        DaySection {
                            label: None,
                            count: 1,
                        },
                    )),
                }
                continue;
            }
            // Each clip has the day of its own date (summer or winter time).
            let key = day_key(clip.created_unix_ms, offset);
            match sections.last_mut() {
                Some((last, section)) if *last == key => section.count += 1,
                _ => sections.push((
                    key,
                    DaySection {
                        label: Some(day_label(clip.created_unix_ms, now_ms, offset)),
                        count: 1,
                    },
                )),
            }
        }
        self.sections = sections.into_iter().map(|(_, section)| section).collect();
    }

    /// The status bar and the Keys list of the screen: the clip folder (or the folder of the
    /// list Highlights) as a button, `Select` while a clip is selected, and the keys of the
    /// list.
    fn sync_status(&self, cx: &mut App) {
        let list = self.list(cx);
        let folder = match (list, &self.usage, &self.storage) {
            (ClipList::Highlights, Some(usage), _) => Some(usage.folder.clone()),
            (_, _, Some(storage)) => Some(storage.clip_folder.clone()),
            _ => None,
        };
        let mode = (!self.selected.is_empty()).then(|| SharedString::from("Select"));
        let keys = keys_of(list, self.tabs(cx));
        self.model.update(cx, |model, cx| {
            model.set_screen_folder(ScreenId::Library, folder, cx);
            model.set_screen_mode(ScreenId::Library, mode, cx);
            model.set_screen_keys(ScreenId::Library, Some(keys), cx);
        });
    }

    /// An event of the recorder or the queue (`backend.onEvent` of `Library.svelte`). While
    /// another screen shows, only the picture of a card follows: `open` reads the clips again,
    /// as the Svelte screen does when it mounts.
    fn ui_event(&mut self, event: &UiEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            UiEvent::ClipSaved { .. }
            | UiEvent::HighlightSaved { .. }
            | UiEvent::LibraryChanged
            | UiEvent::RecorderError { .. }
                if !self.shown_now => {}
            UiEvent::ClipSaved { path, .. } => {
                self.refresh(vec![path.clone()], Some(path.clone()), window, cx);
            }
            UiEvent::HighlightSaved { path, .. } => {
                // No snackbar and no sound (spec section 20.8): the new card is the sign.
                self.refresh(vec![path.clone()], None, window, cx);
            }
            UiEvent::RecorderError { message } => {
                self.save_error = Some(message.clone());
                cx.notify();
            }
            UiEvent::ThumbReady { path, thumb } => {
                // The new picture of a card: a list answer on its way can be older.
                self.ready.add(path.clone(), thumb.clone());
                self.failed_thumbs.borrow_mut().remove(thumb);
                let mut changed = false;
                for clip in self.clips.iter_mut().chain(self.all.iter_mut()) {
                    if clip.path == *path {
                        // The frame at 1 s gives way to the picture.
                        if let Some(Still::Ready(image)) = self.stills.remove(&Self::version(clip))
                        {
                            cx.drop_image(image, Some(window));
                        }
                        Rc::make_mut(clip).thumb = Some(thumb.clone());
                        changed = true;
                    }
                }
                if changed {
                    self.recompute(cx);
                    cx.notify();
                }
            }
            UiEvent::LibraryChanged => self.refresh(Vec::new(), None, window, cx),
            _ => {}
        }
    }

    /// The jobs of the queue changed: a job that is done now changes a card (Save) or adds one
    /// (Save as new); a Fit follows its job. The screen draws again only when a card of the
    /// grid shows another mark or another Fit.
    fn jobs_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.clone();
        let jobs = model.read(cx).jobs(cx);
        let mut known_now = HashSet::new();
        let mut fresh = Vec::new();
        for job in jobs {
            if let fn8_ui::ExportState::Done { clip, .. } = &job.state {
                known_now.insert(job.id);
                if self
                    .done_jobs
                    .as_ref()
                    .is_some_and(|known| !known.contains(&job.id))
                {
                    fresh.push(clip.path.clone());
                }
            }
        }
        self.done_jobs = Some(known_now);
        // The card of the result shows the frame of a new clip for 2 s (spec 16.8 rule 6).
        if !fresh.is_empty() && self.shown_now {
            self.refresh(fresh, None, window, cx);
        }
        let jobs = model.read(cx).jobs(cx).to_vec();
        self.follow_fits(&jobs, cx);
        let shown = self.jobs_shown(&jobs);
        if shown != self.jobs_shown {
            self.jobs_shown = shown;
            cx.notify();
        }
    }

    /// Flash the frame of a new clip on the card of `path` for 2 s.
    fn flash(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.flashes += 1;
        let count = self.flashes;
        self.new_paths.insert(path.clone(), count);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CONFIRM).await;
            this.update(cx, |this, cx| {
                if this.new_paths.get(&path) == Some(&count) {
                    this.new_paths.remove(&path);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// H, or a tab: the other list shows, with all its games (`showList`). A rename ends with
    /// a save.
    pub fn show_list(&mut self, next: ClipList, window: &mut Window, cx: &mut Context<Self>) {
        if next == self.list(cx) {
            return;
        }
        self.finish_rename(true, false, window, cx);
        self.update_library(
            |library| {
                library.list = next;
                library.game = None;
                library.expires_only = false;
                library.focus_path = None;
            },
            cx,
        );
        self.selected.clear();
        self.sync_status(cx);
        cx.notify();
    }

    /// Select or unselect the clip of `path` (`toggle`); a newly selected clip of the list
    /// Highlights is touched.
    pub fn toggle(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.selected.remove(path) {
            self.selected.insert(path.to_path_buf());
            if let Some(clip) = self.clips.iter().find(|clip| clip.path == path).cloned() {
                self.touch(&clip, cx);
            }
        }
        self.anchor = Some(path.to_path_buf());
        self.sync_status(cx);
        cx.notify();
    }

    /// Select the range from the anchor to `to` (`selectRange`).
    fn select_range(&mut self, to: &Path, cx: &mut Context<Self>) {
        let Some(&at) = self.shown_at.get(to) else {
            return;
        };
        let from = self
            .anchor
            .as_ref()
            .and_then(|anchor| self.shown_at.get(anchor).copied())
            .unwrap_or(at);
        let range: Vec<Rc<LibraryClip>> = self.shown[from.min(at)..=from.max(at)].to_vec();
        for clip in range {
            if self.selected.insert(clip.path.clone()) {
                self.touch(&clip, cx);
            }
        }
        self.sync_status(cx);
        cx.notify();
    }

    /// Select each card of the grid (Ctrl+A).
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown.clone();
        for clip in &shown {
            if self.selected.insert(clip.path.clone()) {
                self.touch(clip, cx);
            }
        }
        self.sync_status(cx);
        cx.notify();
    }

    /// Clear the selection (Esc, the cross of the selection toolbar).
    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selected.clear();
        self.sync_status(cx);
        cx.notify();
    }

    /// A click on a card (`activate`): Shift selects a range, Ctrl (or a selection) changes
    /// the selection of the card, else the editor opens. A rename of a card out of view ends
    /// with a save first (the blur of its input in `ClipCard.svelte`).
    fn click_card(
        &mut self,
        path: &Path,
        modifiers: gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.renaming.is_some() {
            self.finish_rename(true, false, window, cx);
        }
        self.set_ring(path, cx);
        if modifiers.shift {
            self.select_range(path, cx);
        } else if modifiers.control || modifiers.platform || !self.selected.is_empty() {
            self.toggle(path, cx);
        } else {
            self.edit(path, window, cx);
        }
    }

    /// A click on the select box of a card: the ring moves to the card, and the card is
    /// selected or not (`activate` with Ctrl, `ClipCard.svelte` line 174).
    fn select_click(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.set_ring(path, cx);
        self.toggle(path, cx);
    }

    /// The focus ring goes to the card of `path` (`view.focusPath`).
    fn set_ring(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.library(cx).focus_path.as_deref() != Some(path) {
            let path = path.to_path_buf();
            self.update_library(|library| library.focus_path = Some(path), cx);
        }
    }

    /// The `...` menu of the card of `path` closed with no item (Esc, Tab, a press outside):
    /// the card takes the focus and the ring at once (`onmenuclose` of `Library.svelte` line
    /// 967). A control that the press outside hit takes the focus after it, and keeps it: no
    /// later frame gives the focus back to the card.
    fn menu_closed(&mut self, path: &Path, ran: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !ran && self.shown_now {
            self.set_ring(path, cx);
            let handle = self.card_focus(path, cx);
            window.focus(&handle, cx);
        }
    }

    /// Focus the card of `path` and scroll it into view (`focusCard`), also when it is out of
    /// view: the grid scrolls in the next frame, then the card takes the focus. While another
    /// screen shows, only the card of the focus ring changes.
    pub fn focus_card(
        &mut self,
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = path.clone();
        self.update_library(|library| library.focus_path = focus, cx);
        let Some(path) = path else {
            return;
        };
        if let Some(&index) = self.shown_at.get(&path) {
            self.grid.scroll_to(index);
        }
        cx.notify();
        if !self.shown_now {
            return;
        }
        let handle = self.card_focus(&path, cx);
        window.focus(&handle, cx);
        cx.on_next_frame(window, move |this, window, cx| {
            if this.shown_now && !handle.is_focused(window) {
                window.focus(&handle, cx);
            }
        });
    }

    /// The card that has the focus now (not a control in it), and its index in the grid. While
    /// the root of the screen has the focus (after an open, Ctrl+1, H or a click in a bar), it
    /// is the card with the focus ring: its keys act with no click on a card first.
    fn focused_card(&self, window: &Window, cx: &App) -> Option<(usize, Rc<LibraryClip>)> {
        let card = self
            .cards
            .borrow()
            .iter()
            .find(|(_, handle)| handle.is_focused(window))
            .map(|(path, _)| path.clone());
        let path = match card {
            Some(path) => path,
            None if self.focus.is_focused(window) => self.library(cx).focus_path.clone()?,
            None => return None,
        };
        let index = *self.shown_at.get(&path)?;
        Some((index, Rc::clone(&self.shown[index])))
    }

    /// The arrows, Home and End over the grid (`onGridKey`); `extend`: with Shift, select to
    /// the new card.
    fn move_focus(
        &mut self,
        step: Move,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((at, clip)) = self
            .focused_card(window, cx)
            .filter(|_| self.renaming.is_none())
        else {
            cx.propagate();
            return;
        };
        let last = self.shown.len().saturating_sub(1) as isize;
        let columns = self.grid.columns() as isize;
        let at = at as isize;
        let target = match step {
            Move::Left => at - 1,
            Move::Right => at + 1,
            Move::Up => at - columns,
            Move::Down => at + columns,
            Move::First => 0,
            Move::Last => last,
        }
        .clamp(0, last) as usize;
        let next = self.shown.get(target).map(|clip| clip.path.clone());
        if extend && let Some(next) = &next {
            if self.anchor.is_none() {
                self.anchor = Some(clip.path.clone());
            }
            self.select_range(next, cx);
        }
        self.focus_card(next, window, cx);
    }

    /// The clips of an action of a key: the selection, or the focused card (a copy of each).
    fn targets(&self, window: &Window, cx: &App) -> Vec<LibraryClip> {
        if self.selected.is_empty() {
            self.focused_card(window, cx)
                .map(|(_, clip)| vec![LibraryClip::clone(&clip)])
                .unwrap_or_default()
        } else {
            self.selection()
        }
    }

    /// A text event of a search field: the text applies 150 ms after the last key; Esc removes
    /// the text, a second Esc moves the focus to the grid.
    fn search_event(
        &mut self,
        event: &TextInputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextInputEvent::Changed(text) => {
                let text = text.to_string();
                let both = text.clone();
                self.update_library(|library| library.search_text = text, cx);
                for input in [self.search.clone(), self.search_highlights.clone()] {
                    if *input.read(cx).text() != both.as_str() {
                        let both = both.clone();
                        input.update(cx, |input, cx| input.set_text(both, cx));
                    }
                }
                self.search_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SEARCH_DELAY).await;
                    this.update(cx, |this, cx| {
                        let text = this.library(cx).search_text.clone();
                        if text != this.library(cx).query {
                            this.update_library(|library| library.query = text, cx);
                        }
                    })
                    .ok();
                }));
            }
            TextInputEvent::Cancelled => {
                if self.library(cx).search_text.is_empty() {
                    let path = self.library(cx).focus_path.clone();
                    self.focus_card(path, window, cx);
                } else {
                    self.search_task = None;
                    for input in [self.search.clone(), self.search_highlights.clone()] {
                        input.update(cx, |input, cx| input.set_text("", cx));
                    }
                    self.update_library(
                        |library| {
                            library.search_text.clear();
                            library.query.clear();
                        },
                        cx,
                    );
                }
            }
            TextInputEvent::Submitted(_) | TextInputEvent::Blurred(_) => {}
        }
    }

    /// `Clear` of `No match`: the search, the favorites and the game (`clearFilters`).
    fn clear_filters(&mut self, cx: &mut Context<Self>) {
        self.search_task = None;
        for input in [self.search.clone(), self.search_highlights.clone()] {
            input.update(cx, |input, cx| input.set_text("", cx));
        }
        self.update_library(
            |library| {
                library.search_text.clear();
                library.query.clear();
                library.favorites_only = false;
                library.game = None;
            },
            cx,
        );
    }

    /// Up and Down in the game list: the game before or after (`onGameKey`).
    fn step_game(&mut self, step: isize, cx: &mut Context<Self>) {
        let mut names: Vec<Option<String>> = vec![None];
        names.extend(self.games().into_iter().map(|(name, _)| Some(name)));
        let game = self.library(cx).game.clone();
        let at = names.iter().position(|name| *name == game).unwrap_or(0) as isize;
        let next = (at + step).clamp(0, names.len() as isize - 1) as usize;
        let next = names[next].clone();
        self.update_library(|library| library.game = next, cx);
    }

    /// The games of the list with their counts, most clips first (`games`).
    fn games(&self) -> Vec<(String, usize)> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for clip in &self.all {
            *counts.entry(clip.game.as_str()).or_default() += 1;
        }
        let mut games: Vec<(String, usize)> = counts
            .into_iter()
            .map(|(name, count)| (name.to_owned(), count))
            .collect();
        games.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        games
    }

    // ---------- The hover preview ----------

    /// A preview may play: `Preview` on, motion on, and the window shown and in focus.
    fn preview_allowed(&self, window: &Window, cx: &App) -> bool {
        let on = self
            .model
            .read(cx)
            .config(cx)
            .is_none_or(|config| config.ui.preview);
        on && crate::kit::motion_on(cx) && window.is_window_active() && window.is_visible()
    }

    /// The version of a card (`file|bytes`): a new version gets its own try after `Broken`.
    fn version(clip: &LibraryClip) -> String {
        format!("{}|{}", clip.current_file().display(), clip.bytes)
    }

    /// The pointer enters (`true`) or leaves a card. A hidden screen starts nothing.
    fn hover(&mut self, path: &Path, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shown_now {
            return;
        }
        if on {
            if self.hovered.as_deref() != Some(path) {
                self.hovered = Some(path.to_path_buf());
                cx.notify();
            }
            let broken = self
                .shown_at
                .get(path)
                .is_none_or(|&at| self.broken.contains(&Self::version(&self.shown[at])));
            if broken {
                return;
            }
            let now = self.now_ms(cx);
            let allowed = self.preview_allowed(window, cx);
            self.preview.enter(path.to_path_buf(), now, allowed);
            if self.preview.pending_deadline_ms().is_some() {
                self.preview_timer = Some(cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(PREVIEW_DELAY_MS))
                        .await;
                    this.update_in(cx, |this, window, cx| this.preview_due(window, cx))
                        .ok();
                }));
            }
        } else {
            if self.hovered.as_deref() == Some(path) {
                self.hovered = None;
                cx.notify();
            }
            if self.preview.leave(path) {
                self.end_player(cx);
            }
        }
    }

    /// The hover delay ended: the waiting card starts to play, when the screen shows and the
    /// card is still in view (a scroll in the delay takes it away).
    fn preview_due(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shown_now {
            self.preview.stop();
            return;
        }
        let now = self.now_ms(cx);
        let allowed = self.preview_allowed(window, cx);
        let Some(Some(path)) = self
            .preview
            .tick(now, allowed)
            .map(|p| p.map(Path::to_path_buf))
        else {
            return;
        };
        let clip = self
            .shown_at
            .get(&path)
            .filter(|_| self.in_view.borrow().contains(&path))
            .map(|&at| Rc::clone(&self.shown[at]));
        match clip {
            Some(clip) => self.start_player(&clip, window, cx),
            None => {
                self.preview.leave(&path);
                self.end_player(cx);
            }
        }
    }

    /// The player of the preview opens the current file of `clip` on the background executor
    /// and plays it in a loop ([`Self::preview_opened`]); the window never waits for FFmpeg.
    fn start_player(&mut self, clip: &LibraryClip, window: &mut Window, cx: &mut Context<Self>) {
        self.end_player(cx);
        let open = self.preview_opens;
        let path = clip.path.clone();
        let version = Self::version(clip);
        let file = clip.current_file().to_path_buf();
        let task = cx.background_spawn(async move { Playback::open(&file, PREVIEW_AREA) });
        cx.spawn_in(window, async move |this, cx| {
            let mut opened = Some(task.await);
            let late = this
                .update_in(cx, |this, window, cx| {
                    let opened = opened.take()?;
                    this.preview_opened(open, path, version, opened, window, cx)
                })
                .ok()
                .flatten();
            // A playback that nobody wants (a newer hover, a leave, a closed window) drops
            // off the thread of the window: its drop joins the decoder thread.
            if let Some(playback) = late.or_else(|| opened.and_then(Result::ok)) {
                cx.background_spawn(async move { drop(playback) }).detach();
            }
        })
        .detach();
    }

    /// The open of the preview `open` of the card of `path` ended. While the screen still
    /// wants it (the same open, the card still waits, the screen shows), the card plays it in
    /// a loop; else it gives the playback back to drop off the thread of the window. A file
    /// that does not play marks the card `Broken`.
    fn preview_opened(
        &mut self,
        open: u64,
        path: PathBuf,
        version: String,
        opened: Result<Playback, PlayerError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Playback> {
        let wanted = self.shown_now
            && open == self.preview_opens
            && self.preview.playing() == Some(path.as_path());
        match opened {
            Ok(playback) if wanted => {
                let player = Player::with_playback(playback, window, cx);
                player.update(cx, |player, cx| {
                    player.set_looping(true, cx);
                    player.play(cx);
                });
                self.player = Some(Preview {
                    path,
                    version,
                    player,
                });
                cx.notify();
                None
            }
            Ok(playback) => Some(playback),
            Err(error) => {
                if wanted {
                    tracing::warn!("the preview of a card does not play: {error}");
                    self.preview.leave(&path);
                    // A clip of the demo has no video file: no mark (as the editor of the
                    // demo).
                    if !self.app.read(cx).demo() {
                        self.broken.insert(version);
                    }
                    cx.notify();
                }
                None
            }
        }
    }

    /// The clip that plays has a new file (an export ended during the hover): the preview plays
    /// the new file (`{#key version}` of `Thumb.svelte`).
    fn follow_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = &self.player else {
            return;
        };
        let clip = self
            .shown_at
            .get(&preview.path)
            .map(|&at| Rc::clone(&self.shown[at]));
        if let Some(clip) = clip
            && Self::version(&clip) != preview.version
        {
            self.start_player(&clip, window, cx);
        }
    }

    /// The card of the rename is out of view: its input left the frame with it.
    fn renaming_out_of_view(&self) -> bool {
        self.renaming
            .as_ref()
            .is_some_and(|path| !self.in_view.borrow().contains(path))
    }

    /// The grid of this frame is laid out (`render.rs` calls it after each frame that drew the
    /// grid): the cards it built are the cards in view.
    pub(super) fn grid_drawn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let in_view = Rc::clone(&self.in_view);
        let in_view = in_view.borrow();
        // The views of the cards out of view go (a card that comes back is a new view).
        self.card_views
            .borrow_mut()
            .retain(|path, _| in_view.contains(path));
        // The card that plays scrolled out of view: its preview ends.
        let gone = self
            .player
            .as_ref()
            .is_some_and(|preview| !in_view.contains(&preview.path));
        if gone {
            self.stop_preview(window, cx);
        }
        if let Some(path) = self.renaming.clone() {
            if in_view.contains(&path) {
                // A card that scrolled out of view took the input of its rename out of the
                // frame, and the shell gave the focus to the screen; the rename stayed. Back in
                // view, the input takes the focus again (the input of `ClipCard.svelte` keeps
                // it in the page).
                if self.shown_now && self.focus.is_focused(window) {
                    let focus = self.rename.read(cx).focus_handle(cx);
                    window.focus(&focus, cx);
                }
            } else if self.shown_now
                && window.focused(cx).is_some()
                && !self.focus.is_focused(window)
                && !self.rename.read(cx).focus_handle(cx).is_focused(window)
            {
                // The user went on elsewhere (a game, the search, a card): the rename of the
                // card out of view ends with a save (the blur of its input in Svelte).
                self.finish_rename(true, false, window, cx);
            }
        }
        // Shift+F10 on a card out of view: its menu opens once the card is in view.
        if self.menu_due
            && let Some(ring) = self.library(cx).focus_path.clone()
            && in_view.contains(&ring)
        {
            self.menu_due = false;
            self.menu.open(window, cx);
        }
        drop(in_view);
        self.load_stills(window, cx);
        self.drop_stills(window, cx);
    }

    // ---------- The frame at 1 s of a card with no thumbnail ----------

    /// The card of `clip` shows the frame at 1 s: it has no thumbnail, or its thumbnail file
    /// does not load.
    fn wants_still(&self, clip: &LibraryClip) -> bool {
        clip.thumb
            .as_ref()
            .is_none_or(|thumb| self.failed_thumbs.borrow().contains(thumb))
    }

    /// The frame at 1 s of `clip` when its card shows it and it is ready.
    pub fn still(&self, clip: &LibraryClip) -> Option<Arc<RenderImage>> {
        if !self.wants_still(clip) {
            return None;
        }
        match self.stills.get(&Self::version(clip)) {
            Some(Still::Ready(image)) => Some(Arc::clone(image)),
            _ => None,
        }
    }

    /// The cards in view that show the frame at 1 s load it, at most [`STILL_LOADS`] at a
    /// time, each once for its version (`seen` of `Thumb.svelte`), only while the screen shows
    /// in an active window.
    fn load_stills(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.stills_loading >= STILL_LOADS || !self.shown_now || !window.is_window_active() {
            return;
        }
        let wanted: Vec<(String, PathBuf)> = {
            let in_view = self.in_view.borrow();
            self.shown
                .iter()
                .filter(|clip| in_view.contains(&clip.path) && self.wants_still(clip))
                .map(|clip| (Self::version(clip), clip.current_file().to_path_buf()))
                .filter(|(version, _)| !self.stills.contains_key(version))
                .take(STILL_LOADS - self.stills_loading)
                .collect()
        };
        for (version, file) in wanted {
            self.stills.insert(version.clone(), Still::Loading);
            self.stills_loading += 1;
            let stop = Arc::clone(&self.still_stop);
            let task = cx.background_spawn(async move { preview::still_frame(&file, &stop) });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                this.update(cx, |this, cx| this.still_loaded(version, result, cx))
                    .ok();
            })
            .detach();
        }
    }

    /// A frame at 1 s loaded, or its file does not play: `Broken` (`onbroken` of
    /// `Thumb.svelte`). A clip of a quiet model has no file: no mark for it (`GPUI-KIT.md`
    /// section 3, rule 8), only for a file that exists and does not play. A slow frame marks
    /// nothing; a load that the leave stopped tries again at the next open.
    fn still_loaded(
        &mut self,
        version: String,
        result: Result<Arc<RenderImage>, StillError>,
        cx: &mut Context<Self>,
    ) {
        self.stills_loading = self.stills_loading.saturating_sub(1);
        let still = match result {
            Ok(image) => Still::Ready(image),
            Err(StillError::Stopped) => {
                self.stills.remove(&version);
                // The next draw starts the load again when the Library shows by now.
                if self.shown_now {
                    cx.notify();
                }
                return;
            }
            Err(error) => {
                tracing::warn!("the frame at 1 s of a card does not load: {error:?}");
                let missing = error == StillError::Missing && !self.model.read(cx).is_quiet();
                if error == StillError::Broken || missing {
                    self.broken.insert(version.clone());
                }
                Still::Failed
            }
        };
        self.stills.insert(version, still);
        cx.notify();
    }

    /// Above [`STILL_KEEP`] frames, the frames of the cards out of view leave the GPU.
    fn drop_stills(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ready = self
            .stills
            .values()
            .filter(|still| matches!(still, Still::Ready(_)))
            .count();
        if ready <= STILL_KEEP {
            return;
        }
        let in_view: HashSet<String> = {
            let in_view = self.in_view.borrow();
            self.shown
                .iter()
                .filter(|clip| in_view.contains(&clip.path))
                .map(|clip| Self::version(clip))
                .collect()
        };
        let out: Vec<String> = self
            .stills
            .iter()
            .filter(|(version, still)| {
                matches!(still, Still::Ready(_)) && !in_view.contains(*version)
            })
            .map(|(version, _)| version.clone())
            .collect();
        for version in out {
            if let Some(Still::Ready(image)) = self.stills.remove(&version) {
                cx.drop_image(image, Some(window));
            }
        }
    }

    /// Run `f` with the window after the current update: a step that needs the window after a
    /// call with no window (a snackbar, a reply of the backend).
    pub(super) fn later(
        &self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let handle = self.window;
        cx.spawn(async move |this, cx| {
            cx.update_window(handle, |_, window, cx| {
                this.update(cx, |this, cx| f(this, window, cx)).ok();
            })
            .ok();
        })
        .detach();
    }

    /// Stop each preview that waits or plays (`preview.stop`).
    pub fn stop_preview(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.preview.stop();
        self.preview_timer = None;
        self.end_player(cx);
    }

    /// The player of the preview ends, and an open that runs is no longer wanted. The player
    /// closes the clip when it drops; GPUI frees its pictures then.
    ///
    /// CCR 1: `fn8_player::Player` has no close that gives its `Playback` back, so its drop
    /// joins the decoder thread on the thread of the window (at most the end of 1 decode and
    /// the close of FFmpeg). With `Player::close(&mut self, cx) -> Task<()>` (the join on the
    /// background executor), this function calls it.
    fn end_player(&mut self, cx: &mut Context<Self>) {
        self.preview_opens += 1;
        if let Some(preview) = self.player.take() {
            preview.player.update(cx, |player, cx| player.pause(cx));
            drop(preview);
            cx.notify();
        }
    }
}

/// The Fit of a card in its foot: `Queued`, or the part of its job, to the whole percent that
/// the foot shows.
fn fit_foot(fit: &FitJob, jobs: &[QueuedExport]) -> FitFoot {
    fit.id
        .and_then(|id| jobs.iter().find(|job| job.id == id))
        .map_or(FitFoot::Queued, |job| match job.state {
            fn8_ui::ExportState::Queued => FitFoot::Queued,
            fn8_ui::ExportState::Running {
                done_ms, total_ms, ..
            } if total_ms > 0 => {
                let part = f64::from(done_ms) / f64::from(total_ms);
                FitFoot::Part((part * 100.0).round() / 100.0)
            }
            _ => FitFoot::Part(0.0),
        })
}

/// The focus handle of the card of `path` in `cards`, made on its first use.
fn card_focus(
    cards: &Rc<RefCell<HashMap<PathBuf, FocusHandle>>>,
    path: &Path,
    cx: &mut App,
) -> FocusHandle {
    cards
        .borrow_mut()
        .entry(path.to_path_buf())
        .or_insert_with(|| cx.focus_handle())
        .clone()
}

/// Run `f` on the Library view of `view`, if it still exists.
fn on_view(
    view: &WeakEntity<LibraryView>,
    f: impl Fn(&mut LibraryView, &mut Window, &mut Context<LibraryView>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let view = view.clone();
    move |window, cx| {
        view.update(cx, |this, cx| f(this, window, cx)).ok();
    }
}

/// The time now in ms since 1970 (UTC), for the day headers (`Today`, `Yesterday`).
fn now_unix_ms() -> i64 {
    crate::model::local_now().0
}
