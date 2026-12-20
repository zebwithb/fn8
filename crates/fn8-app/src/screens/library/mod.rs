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
//! The parts of the screen:
//!
//! - this file: the view, its state, the keys and the hover preview;
//! - `actions.rs`: the actions of a card and of a selection (the backend calls);
//! - `render.rs`: the sidebar, the toolbar, the info bars, the grid and the empty states;
//! - `preview.rs`: the player of the hover preview.

mod actions;
mod preview;
mod render;

pub use preview::{CardPlayer, PreviewVideo, preview_video};
use preview::{STILL_KEEP, STILL_LOADS, Still, StillError};

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fn8_ui::{
    AppEvent, ClipList, ClipSort, HighlightGame, HighlightsUsage, LibraryClip, StorageUsage,
    UiEvent,
};
use fn8_view::card_preview::{CardPreview, PREVIEW_DELAY_MS};
use fn8_view::exports::ExportFollower;
use fn8_view::format::{day_key, day_label};
use fn8_view::highlights::tabs_shown;
use fn8_view::navigation::{LibraryViewState, resolve_return_focus};
use fn8_view::thumbs::ReadyThumbs;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, RenderImage, SharedString,
    Subscription, Task, WeakEntity, Window, actions,
};

use crate::icons::IconName;
use crate::kit::{GridHandle, InputLook, THUMB_CACHE_SIZE, TextInput, TextInputEvent, ThumbCache};
use crate::model::{AppModel, PartKind, Snack};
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

/// The entry of the Library in [`crate::shell::SCREENS`].
pub const ENTRY: ScreenEntry = ScreenEntry::of::<LibraryView>(
    ScreenId::Library,
    Some("Library"),
    Some("Ctrl+1"),
    "Library",
    KEYS,
);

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

/// The Library screen.
pub struct LibraryView {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    focus: FocusHandle,
    /// The clips of the filter, in the order of the sort (`clips`).
    clips: Vec<LibraryClip>,
    /// The clips of the list with no filter, newest first (`all`).
    all: Vec<LibraryClip>,
    /// The cap meter and the clips that expire next; `None` until read.
    usage: Option<HighlightsUsage>,
    storage: Option<StorageUsage>,
    /// The first read of the clips ended.
    loaded: bool,
    /// The games with a detector, for the text of the empty list Highlights.
    detectors: Vec<HighlightGame>,
    ready: ReadyThumbs,
    /// The cards of the grid in order (`shown`), and their sections.
    shown: Rc<Vec<LibraryClip>>,
    sections: Vec<DaySection>,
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
    save_error: Option<String>,
    over_notice: Option<LibraryClip>,
    fit_error: Option<LibraryClip>,
    show_details: bool,
    /// The search fields of the 2 lists (`Search clips`, `Search highlights`): 1 text.
    search: Entity<TextInput>,
    search_highlights: Entity<TextInput>,
    search_task: Option<Task<()>>,
    refresh_run: u64,
    filter: Option<FilterKey>,
    grid: GridHandle,
    cache: Entity<ThumbCache>,
    games_focus: FocusHandle,
    games_scroll: gpui::ScrollHandle,
    /// The focus handle of each card, made when the card is first drawn or focused.
    cards: Rc<RefCell<HashMap<PathBuf, FocusHandle>>>,
    hovered: Option<PathBuf>,
    preview: CardPreview,
    player: Option<Entity<CardPlayer>>,
    preview_timer: Option<Task<()>>,
    /// The cards that the grid builds in the frame that draws now.
    building: Rc<RefCell<HashSet<PathBuf>>>,
    /// The cards that the grid built in the last frame: the cards in view.
    in_view: Rc<RefCell<HashSet<PathBuf>>>,
    /// The versions (`file|bytes`) whose video does not play.
    broken: HashSet<String>,
    /// The frame at 1 s of each card with no thumbnail, by its version (`Thumb.svelte` line
    /// 52).
    stills: HashMap<String, Still>,
    /// The count of the stills that load now.
    stills_loading: usize,
    /// The done jobs that the screen knows (`doneJobs`).
    done_jobs: Option<HashSet<u64>>,
    /// The screen shows (between `open` and `left`). The shell keeps the view after a leave:
    /// while it is false, the view moves no focus, takes no return to a card, starts no
    /// preview and no timer, and a reply changes the data only.
    shown_now: bool,
    epoch: Instant,
    /// The window of the screen, for a step that needs it after a call with no window.
    window: gpui::AnyWindowHandle,
    offset_min: i32,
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
                cx.notify();
            }),
            AppModel::observe(&model, PartKind::Status, cx, |_, cx| cx.notify()),
            AppModel::observe(&model, PartKind::Update, cx, |_, cx| cx.notify()),
            cx.subscribe_in(&model, window, |this, _, event: &AppEvent, window, cx| {
                if let AppEvent::Ui(event) = event {
                    this.ui_event(event, window, cx);
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.stop_preview(window, cx);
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
                TextInputEvent::Submitted(_) => this.finish_rename(true, window, cx),
                // A card that scrolled out of view takes its input with it, and an active
                // window then sends the blur: the rename stays (`grid_drawn` gives the focus
                // back when the card is in view again).
                TextInputEvent::Blurred(_) if this.renaming_out_of_view() => {}
                TextInputEvent::Blurred(_) => this.finish_rename(true, window, cx),
                TextInputEvent::Cancelled => this.finish_rename(false, window, cx),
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
        Self {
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
            shown: Rc::new(Vec::new()),
            sections: Vec::new(),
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
            save_error: None,
            over_notice: None,
            fit_error: None,
            show_details: false,
            search,
            search_highlights,
            search_task: None,
            refresh_run: 0,
            filter: None,
            grid: GridHandle::new(),
            cache,
            games_focus: cx.focus_handle().tab_stop(true),
            games_scroll: gpui::ScrollHandle::new(),
            cards: Rc::new(RefCell::new(HashMap::new())),
            hovered: None,
            preview: CardPreview::new(),
            player: None,
            preview_timer: None,
            building: Rc::new(RefCell::new(HashSet::new())),
            in_view: Rc::new(RefCell::new(HashSet::new())),
            broken: HashSet::new(),
            stills: HashMap::new(),
            stills_loading: 0,
            done_jobs: None,
            shown_now: false,
            epoch: cx.background_executor().now(),
            window: window.window_handle(),
            offset_min: crate::model::local_offset_min(),
            _subscriptions: subscriptions,
        }
    }

    fn open(&mut self, _route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        self.shown_now = true;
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
        // `Library.svelte` discards an open rename when it unmounts.
        self.finish_rename(false, window, cx);
        self.search_task = None;
        // `Library.svelte` loses its undo lists when it unmounts: Ctrl+Z after the return
        // restores nothing of before the leave.
        self.last_deleted.clear();
        self.last_kept.clear();
        self.save_error = None;
        self.over_notice = None;
        self.fit_error = None;
        self.show_details = false;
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
    pub fn shown(&self) -> &[LibraryClip] {
        &self.shown
    }

    /// The sections of the grid: a day with its header, or all cards with no header.
    pub fn sections(&self) -> &[DaySection] {
        &self.sections
    }

    /// The selected clips, in the order of the grid (`selection`).
    pub fn selection(&self) -> Vec<LibraryClip> {
        self.clips
            .iter()
            .filter(|clip| self.selected.contains(&clip.path))
            .cloned()
            .collect()
    }

    /// The path of the card whose title the user renames.
    pub fn renaming(&self) -> Option<&Path> {
        self.renaming.as_deref()
    }

    /// The card that plays its hover preview, with its player.
    pub fn preview_player(&self) -> Option<&Entity<CardPlayer>> {
        self.player.as_ref()
    }

    /// The pictures of the thumbnails in their cache.
    pub fn thumb_cache(&self) -> &Entity<ThumbCache> {
        &self.cache
    }

    /// The layout of the grid: its columns and the cards in view.
    pub fn grid(&self) -> &GridHandle {
        &self.grid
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

    /// The state of the Library changed: a new filter reads the clips again.
    fn library_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = FilterKey::of(self.library(cx));
        if self.filter.as_ref() != Some(&key) && self.filter.is_some() {
            self.refresh(Vec::new(), None, window, cx);
        }
        cx.notify();
    }

    /// Read the clips, the storage and the cap again (`refresh`). `arrivals`: the cards of new
    /// clips, which show their frame; `over`: a saved clip that shows `Over 20 MB` when it is
    /// over its limit.
    pub fn refresh(
        &mut self,
        arrivals: Vec<PathBuf>,
        over: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh_run += 1;
        let run = self.refresh_run;
        let library = self.library(cx).clone();
        let key = FilterKey::of(&library);
        self.filter = Some(key.clone());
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
                match result {
                    Ok((found, all, usage, storage)) => {
                        this.apply(found, all, usage, storage, key.list, arrivals, window, cx);
                        if let Some(over) = over
                            && let Some(clip) = this.all.iter().find(|clip| clip.path == over)
                            && crate::kit::card::is_over(clip)
                        {
                            this.over_notice = Some(clip.clone());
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
        self.clips = found;
        self.all = all;
        self.usage = usage;
        self.storage = Some(storage);
        self.loaded = true;
        let paths: HashSet<&PathBuf> = self.clips.iter().map(|clip| &clip.path).collect();
        self.selected.retain(|path| paths.contains(path));
        self.recompute(cx);
        let visible: Vec<PathBuf> = self.shown.iter().map(|clip| clip.path.clone()).collect();
        let known: HashSet<&PathBuf> = self.all.iter().map(|clip| &clip.path).collect();
        self.cards
            .borrow_mut()
            .retain(|path, _| known.contains(path));
        let library = self.library(cx).clone();
        // The return to a card waits for the screen: a reply that arrives while another screen
        // shows leaves it for the read of the next open.
        if self.shown_now && (library.return_path.is_some() || library.return_index.is_some()) {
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
            .is_none_or(|path| !visible.contains(path))
        {
            let first = visible.first().cloned();
            self.update_library(|library| library.focus_path = first, cx);
        }
        if let Some(playing) = self.preview.playing()
            && !visible.iter().any(|path| path == playing)
        {
            // The card that plays left the list (a search, a delete): its preview stops.
            self.stop_preview(window, cx);
        }
        self.follow_version(window, cx);
        // With Save highlights off and an empty list, the library is the library of section 5.
        if list == ClipList::Highlights && !self.tabs(cx) {
            self.show_list(ClipList::Clips, cx);
        }
        if library.expires_only && self.expiring.is_empty() {
            self.update_library(|library| library.expires_only = false, cx);
        }
        self.sync_status(cx);
        cx.notify();
    }

    /// The cards of the grid and their sections from the clips and the state (`shown`,
    /// `groups`).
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
        let shown: Vec<LibraryClip> = if expires {
            self.clips
                .iter()
                .filter(|clip| self.expiring.contains(&clip.path))
                .cloned()
                .collect()
        } else {
            self.clips.clone()
        };
        let grouped = matches!(library.sort, ClipSort::Newest | ClipSort::Oldest);
        let now_ms = now_unix_ms();
        let mut sections: Vec<(String, DaySection)> = Vec::new();
        for clip in &shown {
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
            let key = day_key(clip.created_unix_ms, self.offset_min);
            match sections.last_mut() {
                Some((last, section)) if *last == key => section.count += 1,
                _ => sections.push((
                    key,
                    DaySection {
                        label: Some(day_label(clip.created_unix_ms, now_ms, self.offset_min)),
                        count: 1,
                    },
                )),
            }
        }
        self.sections = sections.into_iter().map(|(_, section)| section).collect();
        self.shown = Rc::new(shown);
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
                let mut changed = false;
                for clip in self.clips.iter_mut().chain(self.all.iter_mut()) {
                    if clip.path == *path {
                        // The frame at 1 s gives way to the picture.
                        if let Some(Still::Ready(image)) = self.stills.remove(&Self::version(clip))
                        {
                            cx.drop_image(image, Some(window));
                        }
                        clip.thumb = Some(thumb.clone());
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
    /// (Save as new); a Fit follows its job.
    fn jobs_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let jobs = self.model.read(cx).jobs(cx).to_vec();
        let done: Vec<&fn8_ui::QueuedExport> = jobs
            .iter()
            .filter(|job| matches!(job.state, fn8_ui::ExportState::Done { .. }))
            .collect();
        let known = self
            .done_jobs
            .replace(done.iter().map(|job| job.id).collect());
        if let Some(known) = known {
            // The card of the result shows the frame of a new clip for 2 s (spec 16.8 rule 6).
            let fresh: Vec<PathBuf> = done
                .iter()
                .filter(|job| !known.contains(&job.id))
                .filter_map(|job| match &job.state {
                    fn8_ui::ExportState::Done { clip, .. } => Some(clip.path.clone()),
                    _ => None,
                })
                .collect();
            if !fresh.is_empty() && self.shown_now {
                self.refresh(fresh, None, window, cx);
            }
        }
        self.follow_fits(&jobs, cx);
        cx.notify();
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

    /// H, or a tab: the other list shows, with all its games (`showList`).
    pub fn show_list(&mut self, next: ClipList, cx: &mut Context<Self>) {
        if next == self.list(cx) {
            return;
        }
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
        let flat: Vec<PathBuf> = self.shown.iter().map(|clip| clip.path.clone()).collect();
        let Some(at) = flat.iter().position(|path| path == to) else {
            return;
        };
        let from = self
            .anchor
            .as_ref()
            .and_then(|anchor| flat.iter().position(|path| path == anchor))
            .unwrap_or(at);
        let range: Vec<LibraryClip> = self.shown[from.min(at)..=from.max(at)].to_vec();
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
        let shown = Rc::clone(&self.shown);
        for clip in shown.iter() {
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
    /// the selection of the card, else the editor opens.
    fn click_card(
        &mut self,
        path: &Path,
        modifiers: gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = path.to_path_buf();
        self.update_library(|library| library.focus_path = Some(focus), cx);
        if modifiers.shift {
            self.select_range(path, cx);
        } else if modifiers.control || modifiers.platform || !self.selected.is_empty() {
            self.toggle(path, cx);
        } else {
            self.edit(path, window, cx);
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
        if let Some(index) = self.shown.iter().position(|clip| clip.path == path) {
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
    fn focused_card(&self, window: &Window, cx: &App) -> Option<(usize, LibraryClip)> {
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
        let index = self.shown.iter().position(|clip| clip.path == path)?;
        Some((index, self.shown[index].clone()))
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

    /// The clips of an action of a key: the selection, or the focused card.
    fn targets(&self, window: &Window, cx: &App) -> Vec<LibraryClip> {
        if self.selected.is_empty() {
            self.focused_card(window, cx)
                .map(|(_, clip)| vec![clip])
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
                .shown
                .iter()
                .find(|clip| clip.path == path)
                .is_none_or(|clip| self.broken.contains(&Self::version(clip)));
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
                self.end_player(window, cx);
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
            .shown
            .iter()
            .find(|clip| clip.path == path && self.in_view.borrow().contains(&clip.path))
            .cloned();
        match clip {
            Some(clip) => self.start_player(&clip, window, cx),
            None => {
                self.preview.leave(&path);
                self.end_player(window, cx);
            }
        }
    }

    /// The player of the preview opens the current file of `clip` and plays; a file that does
    /// not play marks the card `Broken`.
    fn start_player(&mut self, clip: &LibraryClip, window: &mut Window, cx: &mut Context<Self>) {
        self.end_player(window, cx);
        let version = Self::version(clip);
        match CardPlayer::open(&clip.path, clip.current_file(), version, (640, 360), cx) {
            Ok(player) => self.player = Some(player),
            Err(error) => {
                tracing::warn!("the preview of a card does not play: {error}");
                self.preview.leave(&clip.path);
                // A clip of the demo has no video file: no mark (as the editor of the demo).
                if !self.app.read(cx).demo() {
                    self.broken.insert(Self::version(clip));
                }
            }
        }
        cx.notify();
    }

    /// The clip that plays has a new file (an export ended during the hover): the preview plays
    /// the new file (`{#key version}` of `Thumb.svelte`).
    fn follow_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(player) = &self.player else {
            return;
        };
        let (path, version) = {
            let player = player.read(cx);
            (player.path().to_path_buf(), player.version().to_owned())
        };
        let clip = self.shown.iter().find(|clip| clip.path == path).cloned();
        if let Some(clip) = clip
            && Self::version(&clip) != version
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
        // The card that plays scrolled out of view: its preview ends.
        let gone = self
            .player
            .as_ref()
            .is_some_and(|player| !self.in_view.borrow().contains(player.read(cx).path()));
        if gone {
            self.stop_preview(window, cx);
        }
        // A card that scrolls out of view takes the input of its rename out of the frame, and
        // the shell gives the focus to the screen; the rename stays. Back in view, the input
        // takes the focus again (the input of `ClipCard.svelte` keeps it in the page).
        if self.shown_now
            && self.focus.is_focused(window)
            && let Some(path) = &self.renaming
            && self.in_view.borrow().contains(path)
        {
            let focus = self.rename.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        }
        self.load_stills(cx);
        self.drop_stills(window, cx);
    }

    // ---------- The frame at 1 s of a card with no thumbnail ----------

    /// The frame at 1 s of `clip` when it has no thumbnail and it is ready.
    pub fn still(&self, clip: &LibraryClip) -> Option<Arc<RenderImage>> {
        if clip.thumb.is_some() {
            return None;
        }
        match self.stills.get(&Self::version(clip)) {
            Some(Still::Ready(image)) => Some(Arc::clone(image)),
            _ => None,
        }
    }

    /// The cards in view with no thumbnail load their frame at 1 s, at most [`STILL_LOADS`]
    /// at a time, each once for its version (`seen` of `Thumb.svelte`).
    fn load_stills(&mut self, cx: &mut Context<Self>) {
        if self.stills_loading >= STILL_LOADS {
            return;
        }
        let wanted: Vec<LibraryClip> = {
            let in_view = self.in_view.borrow();
            self.shown
                .iter()
                .filter(|clip| clip.thumb.is_none() && in_view.contains(&clip.path))
                .filter(|clip| !self.stills.contains_key(&Self::version(clip)))
                .take(STILL_LOADS - self.stills_loading)
                .cloned()
                .collect()
        };
        for clip in wanted {
            let version = Self::version(&clip);
            self.stills.insert(version.clone(), Still::Loading);
            self.stills_loading += 1;
            let file = clip.current_file().to_path_buf();
            let task = cx.background_spawn(async move { preview::still_frame(&file) });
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
    /// section 3, rule 8), only for a file that exists and does not play.
    fn still_loaded(
        &mut self,
        version: String,
        result: Result<Arc<RenderImage>, StillError>,
        cx: &mut Context<Self>,
    ) {
        self.stills_loading = self.stills_loading.saturating_sub(1);
        let still = match result {
            Ok(image) => Still::Ready(image),
            Err(error) => {
                tracing::warn!("the frame at 1 s of a card does not load: {error:?}");
                if error == StillError::Broken || !self.model.read(cx).is_quiet() {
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
                .map(Self::version)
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

    /// Page Up and Page Down: the grid scrolls by about its height; the focus stays (the
    /// scroll of the page in the Svelte screen).
    ///
    /// CCR 6: the grid has no scroll by a page; with `GridHandle::scroll_page(up)` in
    /// `kit/grid.rs`, this function calls it. Until then the screen scrolls to the card a page
    /// of rows beyond the cards in view.
    fn scroll_page(&mut self, down: bool, cx: &mut Context<Self>) {
        let (first, last) = {
            let in_view = self.in_view.borrow();
            let mut at = self
                .shown
                .iter()
                .enumerate()
                .filter(|(_, clip)| in_view.contains(&clip.path))
                .map(|(index, _)| index);
            let Some(first) = at.next() else {
                return;
            };
            (first, at.next_back().unwrap_or(first))
        };
        let columns = self.grid.columns();
        // The rows in view less the 1 that is cut: about the height of the grid.
        let rows = (last - first + 1)
            .div_ceil(columns)
            .saturating_sub(1)
            .max(1);
        let target = if down {
            (last + rows * columns).min(self.shown.len().saturating_sub(1))
        } else {
            first.saturating_sub(rows * columns)
        };
        self.grid.scroll_to(target);
        cx.notify();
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
    pub fn stop_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preview.stop();
        self.preview_timer = None;
        self.end_player(window, cx);
    }

    /// The player of the preview ends; its pictures leave the GPU.
    fn end_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(player) = self.player.take() {
            player.update(cx, |player, cx| player.stop(window, cx));
            cx.notify();
        }
    }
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
