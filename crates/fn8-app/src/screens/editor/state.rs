//! The state of the editor that 2 or more of its parts read or write (`Editor.svelte`): the
//! clip and its card, the stored edits with their undo and redo steps, the playhead, play and
//! pause, the seek order, the open workspace, the selection and its edit mode, the target of
//! the export, the versions of the clip, the transcript, the speakers, the lanes, the size of
//! the picture and the orders of the keys. `docs/workplan/GPUI-KIT.md` section 3 has the table
//! of the values, with the package that writes each one and the packages that read it.
//!
//! [`EditorState`] is 1 entity for each editor; each part gets it in
//! [`super::EditorPart::new`]. Each change goes through 1 method of it: the method changes the
//! value, notifies, and sends 1 [`EditorEvent`], so each part hears it
//! (`cx.subscribe(&state, ...)` or `cx.observe(&state, ...)`). An edit is a new
//! [`ClipEdits`] from a rule of `fn8_view` (`edits`, `subtitles`, `speakers`), given to
//! [`EditorState::commit`]: 1 commit is 1 undo step (changes with the same key in 800 ms make 1
//! step, `fn8_view::edits::EditHistory`).
//!
//! Two values are not in this rule:
//!
//! - The playhead is an entity of its own ([`Playhead`], [`EditorState::playhead`]). It moves
//!   with each frame of the player, so only a part that draws it observes it; the state does
//!   not notify for it, and a part that does not draw it draws no frame while a clip plays.
//! - A key of the editor whose action belongs to another part (Ctrl+C, K, J, ...) is an
//!   [`EditorOrder`]: WP-GP6 binds the keys on the root of the screen and calls
//!   [`EditorState::order`]; the part of the action hears [`EditorEvent::Order`].
//!
//! The state stores the edits with the clip 400 ms after the last change ([`SAVE_DELAY`]), as
//! the Svelte app does; [`EditorState::flush`] stores them now and gives a task that ends when
//! they are on the disk. The editor stores when the user leaves it, and the end of the app
//! writes each change that no store wrote ([`EditsFlush`]).
//!
//! The player (`fn8-player`, WP-GP6) is no part of the state: the state holds the order
//! ([`EditorState::seek`], [`EditorState::set_playing`]) and the player follows it and reports
//! its clock with [`EditorState::set_playhead`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use fn8_subtitles::VoiceInfo;
use fn8_types::clip::ClipMeta;
use fn8_types::edit::{ClipEdits, Transcript};
use fn8_types::tracks::TrackId;
use fn8_ui::types::ExportTarget;
use fn8_ui::{AppResult, AppState, ExportPrediction, LibraryClip};
use fn8_view::edits::{EditHistory, for_export, new_edits, track_mix};
use fn8_view::speakers::LineFilter;
use fn8_view::versions::{RenderKey, render_key};
use gpui::{AppContext as _, Context, Entity, EventEmitter, Pixels, Size, Task};

use crate::model::AppModel;

/// The edits wait this long after the last change before the state stores them.
pub const SAVE_DELAY: Duration = Duration::from_millis(400);

/// The open workspace: the tab of the right panel (spec section 18.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Workspace {
    /// The export panel (a clip opens with it).
    #[default]
    Export,
    /// The subtitles and the speakers.
    Subtitles,
}

/// The 1 thing that is selected (spec section 18.9 rule 4): a text item or a subtitle line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Selection {
    /// Nothing.
    #[default]
    None,
    /// The text item at this index of `edits.texts`.
    Text(usize),
    /// The subtitle line at this index of `edits.subtitles.lines`.
    Line(usize),
}

/// The lanes of the timeline in the workspace `Subtitles` (`ui.subtitles_workspace`): the
/// unfolded speaker lanes in the order of the unfold, and the video and the sound lanes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lanes {
    /// The numbers of the unfolded speakers.
    pub unfolded_speakers: Vec<u8>,
    /// The video and the sound lanes are unfolded.
    pub clip_unfolded: bool,
}

/// Where the user types the name of a speaker (spec section 22.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenamePlace {
    /// In its lane of the timeline (WP-GP6).
    Lane,
    /// In the speaker part of the tab `Subtitles` (WP-GP8).
    Panel,
}

/// The speaker whose name the user types, and where (`renamingSpeaker` of `Editor.svelte`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeakerRename {
    /// The number of the speaker.
    pub speaker: u8,
    /// The lane or the panel.
    pub place: RenamePlace,
}

/// A Save job that Copy waits for (spec section 16.5 rule 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyWait {
    /// The ID of the Save job.
    pub id: u64,
    /// The job has no copy of its own, so the editor copies at its end.
    pub window: bool,
}

/// The versions of the clip that the export panel and the Copy of the header share
/// (`Editor.svelte`: `loadedEdits`, `rendered`, `jobKeys`, `copyWait`, the prediction of the
/// selected target and `alreadyFits`): the facts of `fn8_view::versions::save_state`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Versions {
    /// The stored edits when the editor opened, for exports: the edits of a Save job that
    /// this editor did not add.
    pub loaded_edits: Option<ClipEdits>,
    /// The key of the edited version, or `None` when the clip has none or its render is not
    /// known. A load sets it from the card: the key of the stored edits and the target of an
    /// edited version that is up to date (`Editor.svelte` line 1456).
    pub rendered: Option<RenderKey>,
    /// The key of each Save job that this editor added: the edits and the target of its click.
    pub job_keys: HashMap<u64, RenderKey>,
    /// The Save job that Copy waits for.
    pub copy_wait: Option<CopyWait>,
    /// The predicted export of the selected target (`prediction` of `Editor.svelte`): the
    /// export panel (WP-GP7) writes it, the header and Save read it.
    pub prediction: Option<ExportPrediction>,
    /// The selected Fit target gives the clip as it is (`alreadyFits`, `Editor.svelte` lines
    /// 354 to 357): the panel writes it with the prediction, and `Copy` of the header reads it
    /// (`asIs` of `saveState`, line 368).
    pub already_fits: bool,
}

/// An order of a key of the editor for the part whose action it is (`onWindowKey` of
/// `Editor.svelte`). WP-GP6 binds each key of `EDITOR_KEYS` on the root of the screen; for a
/// key of this list it calls [`EditorState::order`], and the part of the action hears
/// [`EditorEvent::Order`] and runs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorOrder {
    /// Ctrl+S, Ctrl+Enter: Save (WP-GP7).
    Save,
    /// Ctrl+Shift+S: Save as new (WP-GP7).
    SaveAsNew,
    /// Ctrl+C: Copy (WP-GP7).
    Copy,
    /// K: Keep (WP-GP7).
    Keep,
    /// 1 to 4 outside the tab `Subtitles`: the target at this index, 0 to 3 (WP-GP7).
    Target(usize),
    /// Shift+Enter: split the selected line (WP-GP8).
    SplitLine,
    /// J: join the selected line with the next one (WP-GP8).
    JoinLine,
    /// H: hide the current speaker; Shift+H (`only`): show only it (WP-GP8).
    HideSpeaker {
        /// Shift+H.
        only: bool,
    },
    /// 1 to 7 in the tab `Subtitles`: move the selected line to this speaker (WP-GP8).
    MoveLine(u8),
    /// U on the tab `Export` of a clip with no subtitles: start the subtitles job, after the
    /// workspace changed to `Subtitles` (`toggleTab` of `Editor.svelte`). WP-GP6 sends it,
    /// and WP-GP8 runs it with its own conditions (the model, a job that runs).
    StartSubtitles,
}

/// What changed in the [`EditorState`]. Each method sends 1 event.
#[derive(Clone, Debug, PartialEq)]
pub enum EditorEvent {
    /// Another clip opened (or its facts arrived). A part ends each drag in work here: the
    /// next clip starts with no drag (the drag of the timeline, of a text item and of the
    /// block of the subtitles).
    Clip,
    /// The user left the editor ([`EditorState::leave`]): another screen shows. The shell
    /// keeps the editor and its parts, so a part stops each observer, task and timer that acts
    /// for the screen, and clears its notices and flags, until the next [`EditorEvent::Clip`]
    /// of an open. [`EditorState::shown`] is `false` from then on.
    Left,
    /// The open clip moved to a new path (`Keep` of a clip of the list Highlights): the state,
    /// the card and the store of the edits have the new path; the edits and the undo steps
    /// stay. `from` is the old path. The base code of the editor moves its hold and the clip of
    /// the shell.
    Moved {
        /// The old path.
        from: PathBuf,
    },
    /// The card of the clip changed (a Save, a Keep, an Original).
    Card,
    /// The stored edits of the clip were read.
    Loaded,
    /// The edits changed: a commit, an undo or a redo.
    Edits,
    /// The player must go to this time (ms): a click, a key, a selected line.
    Seek(f64),
    /// Play or pause.
    Playing(bool),
    /// The open workspace changed.
    Workspace,
    /// The selection changed.
    Selection,
    /// The edit mode of the selected item changed.
    Editing,
    /// The lanes changed.
    Lanes,
    /// The target of the export changed.
    Target,
    /// The pointer or the focus went on or off Quick cut.
    QuickCut,
    /// The font with the pointer in the font list changed.
    PreviewFont,
    /// The transcript of the clip changed.
    Transcript,
    /// The speaker that the user chose by its name changed.
    Speaker,
    /// The filter of the list of the lines changed.
    LineFilter,
    /// The speaker whose name the user types changed.
    Rename,
    /// The `More` menu of the current speaker opened or closed.
    SpeakerMenu,
    /// The list of the voices that fn8 remembers changed.
    Voices,
    /// The word before the caret in a typed line changed.
    Caret,
    /// The size of the picture changed.
    Picture,
    /// The versions of the clip changed.
    Versions,
    /// A key of the editor for the part of its action.
    Order(EditorOrder),
}

/// The playhead of the editor in ms: an entity of its own, so that a frame of the player
/// draws only the parts that observe it (`cx.observe(state.read(cx).playhead(), ...)`).
#[derive(Debug, Default)]
pub struct Playhead {
    ms: f64,
}

impl Playhead {
    /// The playhead in ms.
    pub fn ms(&self) -> f64 {
        self.ms
    }

    fn set(&mut self, ms: f64, cx: &mut Context<Self>) {
        if self.ms != ms {
            self.ms = ms;
            cx.notify();
        }
    }
}

/// The stores of the edits: the newest edits of each clip that no store wrote, and the order of
/// the writes. The model keeps 1 ([`AppModel::edits_flush`]); the end of the app writes each
/// change that waits ([`EditsFlush::flush`]).
///
/// The state lock is held only for a copy; the write lock is held around each write, so 2
/// writes of 1 clip never cross and an older write never lands after a newer one.
#[derive(Debug, Default)]
pub struct EditsFlush {
    state: Mutex<FlushEdits>,
    io: Mutex<()>,
}

#[derive(Debug, Default)]
struct FlushEdits {
    generation: u64,
    /// The newest edits of each clip that a store must write (`None`: no edits).
    newest: HashMap<PathBuf, (u64, Option<ClipEdits>)>,
    /// The generation of the last write of each clip.
    written: HashMap<PathBuf, u64>,
    /// The clips whose stored edits a subtitles job writes now ([`EditorState::hold_store`]):
    /// no store writes them, so older edits never replace the lines of the job.
    held: std::collections::HashSet<PathBuf>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

impl EditsFlush {
    /// The edits of `path` changed to `stored` (the thread of the window).
    fn changed(&self, path: &Path, stored: Option<ClipEdits>) {
        let mut state = lock(&self.state);
        state.generation += 1;
        let generation = state.generation;
        state
            .newest
            .insert(path.to_path_buf(), (generation, stored));
    }

    /// The clip at `from` moved to `to` (`Keep`): a change that waits for its store and a hold
    /// of the store go to the new path (the thread of the window).
    fn moved(&self, from: &Path, to: &Path) {
        let mut state = lock(&self.state);
        if let Some(pending) = state.newest.remove(from) {
            state.newest.insert(to.to_path_buf(), pending);
        }
        if let Some(written) = state.written.remove(from) {
            state.written.insert(to.to_path_buf(), written);
        }
        if state.held.remove(from) {
            state.held.insert(to.to_path_buf());
        }
    }

    /// Hold (`true`) or free the stores of `path` (the thread of the window).
    fn hold(&self, path: &Path, held: bool) {
        let mut state = lock(&self.state);
        if held {
            state.held.insert(path.to_path_buf());
        } else {
            state.held.remove(path);
        }
    }

    /// Drop the change of `path` that waits and its hold: the editor left a clip during a hold,
    /// and the lines of the job stay as the job wrote them.
    fn discard(&self, path: &Path) {
        let mut state = lock(&self.state);
        state.newest.remove(path);
        state.held.remove(path);
    }

    /// Write the newest edits of `path` that no write stored (the background executor).
    pub fn write(&self, app: &AppState, path: &Path) -> AppResult<()> {
        self.write_with(path, |path, edits| app.set_clip_edits(path, edits))
    }

    fn write_with(
        &self,
        path: &Path,
        write: impl FnOnce(&Path, Option<&ClipEdits>) -> AppResult<()>,
    ) -> AppResult<()> {
        let _io = lock(&self.io);
        let pending = {
            let state = lock(&self.state);
            if state.held.contains(path) {
                return Ok(());
            }
            let written = state.written.get(path).copied().unwrap_or(0);
            state
                .newest
                .get(path)
                .filter(|(generation, _)| *generation > written)
                .cloned()
        };
        let Some((generation, stored)) = pending else {
            return Ok(());
        };
        write(path, stored.as_ref())?;
        let mut state = lock(&self.state);
        state.written.insert(path.to_path_buf(), generation);
        if state
            .newest
            .get(path)
            .is_some_and(|(newest, _)| *newest <= generation)
        {
            state.newest.remove(path);
        }
        Ok(())
    }

    /// The count of the clips with a change that no write stored.
    pub fn waiting(&self) -> usize {
        lock(&self.state).newest.len()
    }

    /// The app ends: write each change that no write stored, except the changes of a held
    /// clip. Waits for a write in flight. Returns the count of the clips that it wrote.
    pub fn flush(&self, app: &AppState) -> usize {
        let paths: Vec<PathBuf> = {
            let state = lock(&self.state);
            state
                .newest
                .keys()
                .filter(|path| !state.held.contains(*path))
                .cloned()
                .collect()
        };
        paths
            .iter()
            .filter(|path| match self.write(app, path) {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!("cannot store the edits at the end: {error}");
                    false
                }
            })
            .count()
    }
}

/// The shared state of 1 editor. See the module doc.
pub struct EditorState {
    model: Entity<AppModel>,
    flush: std::sync::Arc<EditsFlush>,
    path: Option<PathBuf>,
    card: Option<LibraryClip>,
    clip: Option<ClipMeta>,
    edits: Option<ClipEdits>,
    history: EditHistory,
    playhead: Entity<Playhead>,
    playing: bool,
    seeks: u64,
    workspace: Workspace,
    selection: Selection,
    editing: bool,
    lanes: Lanes,
    target: Option<ExportTarget>,
    quick_cut_shown: bool,
    preview_font: Option<String>,
    transcript: Option<Transcript>,
    chosen_speaker: Option<u8>,
    line_filter: LineFilter,
    rename: Option<SpeakerRename>,
    speaker_menu: bool,
    voices: Vec<VoiceInfo>,
    caret_word: Option<usize>,
    picture: Size<Pixels>,
    versions: Versions,
    started: Option<Instant>,
    store: Option<Task<()>>,
    held: bool,
    opens: u64,
    /// The editor shows: from [`Self::open`] to [`Self::leave`].
    shown: bool,
    /// Up by 1 at each change of the edits ([`Self::edits_revision`]).
    edits_revision: u64,
}

impl EventEmitter<EditorEvent> for EditorState {}

/// Set `field` to `value`. `true`: it changed.
fn change<T: PartialEq>(field: &mut T, value: T) -> bool {
    if *field == value {
        return false;
    }
    *field = value;
    true
}

impl EditorState {
    /// The state of an editor with no clip.
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        let flush = model.read(cx).edits_flush();
        Self {
            model,
            flush,
            path: None,
            card: None,
            clip: None,
            edits: None,
            history: EditHistory::default(),
            playhead: cx.new(|_| Playhead::default()),
            playing: false,
            seeks: 0,
            workspace: Workspace::default(),
            selection: Selection::None,
            editing: false,
            lanes: Lanes::default(),
            target: None,
            quick_cut_shown: false,
            preview_font: None,
            transcript: None,
            chosen_speaker: None,
            line_filter: LineFilter::All,
            rename: None,
            speaker_menu: false,
            voices: Vec::new(),
            caret_word: None,
            picture: Size::default(),
            versions: Versions::default(),
            started: None,
            store: None,
            held: false,
            opens: 0,
            shown: false,
            edits_revision: 0,
        }
    }

    /// The path of the open clip.
    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    /// The count of the opens ([`Self::open`]). A reply that comes late compares it with its
    /// value at the call: it is the same clip of the same open, also after a `Keep` changed
    /// the path.
    pub fn opens(&self) -> u64 {
        self.opens
    }

    /// The editor shows: `true` from [`Self::open`] to [`Self::leave`]. The shell keeps the
    /// editor and its parts after a leave, so an observer, a task or a reply of a part acts
    /// only while this is true. It reads no state of the app view.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// The user left the editor (`EditorView::left`): [`Self::shown`] is `false`, and the
    /// parts hear [`EditorEvent::Left`]. It draws nothing (no notify): the editor does not
    /// show. A second leave does nothing.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        if change(&mut self.shown, false) {
            cx.emit(EditorEvent::Left);
        }
    }

    /// The revision of the edits: up by 1 at each change of the edits (a commit, an undo, a
    /// redo, the load of the stored edits, an open). A part that keeps a measure of the edits
    /// keys it by this value, never by its own count of the events: an observer of the
    /// playhead can run between a change and its [`EditorEvent::Edits`].
    pub fn edits_revision(&self) -> u64 {
        self.edits_revision
    }

    /// The card of the clip (`card` of `Editor.svelte`): the facts of its current version, its
    /// edited version (`edited`), the target of its last export (`last_target`) and its place
    /// in the list Highlights. The editor edits the original ([`Self::clip`]).
    pub fn card(&self) -> Option<&LibraryClip> {
        self.card.as_ref()
    }

    /// The facts of the original of the open clip, once read.
    pub fn clip(&self) -> Option<&ClipMeta> {
        self.clip.as_ref()
    }

    /// The length of the clip in ms (1 before its facts arrive).
    pub fn duration_ms(&self) -> u32 {
        self.clip.as_ref().map_or(1, |clip| clip.duration_ms.max(1))
    }

    /// The sound tracks of the clip, in the order of the editor (Game, Discord, Music, Mic).
    pub fn tracks(&self) -> Vec<TrackId> {
        let order = [
            TrackId::Game,
            TrackId::Discord,
            TrackId::Music,
            TrackId::Mic,
        ];
        order
            .into_iter()
            .filter(|id| {
                self.clip
                    .as_ref()
                    .is_some_and(|clip| clip.tracks.iter().any(|track| track.id == *id))
            })
            .collect()
    }

    /// The edits, once the stored edits were read.
    pub fn edits(&self) -> Option<&ClipEdits> {
        self.edits.as_ref()
    }

    /// Ctrl+Z has a step.
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Ctrl+Y has a step.
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// The playhead: observe it in a part that draws it.
    pub fn playhead(&self) -> &Entity<Playhead> {
        &self.playhead
    }

    /// The playhead in ms.
    pub fn playhead_ms(&self, cx: &gpui::App) -> f64 {
        self.playhead.read(cx).ms()
    }

    /// The player plays.
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// The count of the seek orders so far.
    pub fn seeks(&self) -> u64 {
        self.seeks
    }

    /// The open workspace (the tab of the right panel).
    pub fn workspace(&self) -> Workspace {
        self.workspace
    }

    /// The workspace `Subtitles` of spec section 22.4: the tab `Subtitles` of a clip with
    /// subtitles.
    pub fn in_workspace(&self) -> bool {
        self.workspace == Workspace::Subtitles
            && self
                .edits
                .as_ref()
                .is_some_and(|edits| edits.subtitles.is_some())
    }

    /// The selection.
    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// The user types in the selected item: the words of a text item or of a line
    /// (`editingText`, `editingLine`).
    pub fn editing(&self) -> bool {
        self.editing
    }

    /// The lanes of the workspace `Subtitles`.
    pub fn lanes(&self) -> &Lanes {
        &self.lanes
    }

    /// The target of the export (`Source`, a Fit target, or the Custom target with its fields),
    /// once the card is known.
    pub fn target(&self) -> Option<&ExportTarget> {
        self.target.as_ref()
    }

    /// The pointer or the keyboard focus is on Quick cut: the timeline shows its range
    /// hatched (spec section 16.7 rule 6).
    pub fn quick_cut_shown(&self) -> bool {
        self.quick_cut_shown
    }

    /// The font with the pointer in the open font list: the subtitles over the video show it
    /// (spec section 18.8 rule 5).
    pub fn preview_font(&self) -> Option<&str> {
        self.preview_font.as_deref()
    }

    /// What the speech model found for the clip, kept outside the edits; `None`: no job ended
    /// for it.
    pub fn transcript(&self) -> Option<&Transcript> {
        self.transcript.as_ref()
    }

    /// The speaker that the user chose by its name, with no selected line (spec section 22.6).
    pub fn chosen_speaker(&self) -> Option<u8> {
        self.chosen_speaker
    }

    /// The filter of the list of the lines (spec section 22.12): it stays until the user
    /// changes it or the editor opens another clip.
    pub fn line_filter(&self) -> LineFilter {
        self.line_filter
    }

    /// The speaker whose name the user types, and where.
    pub fn rename(&self) -> Option<SpeakerRename> {
        self.rename
    }

    /// The `More` menu of the current speaker is open (its lane or the panel opened it).
    pub fn speaker_menu(&self) -> bool {
        self.speaker_menu
    }

    /// The voices that fn8 remembers, for the list below a name.
    pub fn voices(&self) -> &[VoiceInfo] {
        &self.voices
    }

    /// The word before the caret while the user types a line: the place of `Split`.
    pub fn caret_word(&self) -> Option<usize> {
        self.caret_word
    }

    /// The size of the picture box in px (the layout of WP-GP6 measures it): the size of the
    /// text items and the subtitles over the video.
    pub fn picture_size(&self) -> Size<Pixels> {
        self.picture
    }

    /// The versions of the clip (the facts of the state of Save and of Copy).
    pub fn versions(&self) -> &Versions {
        &self.versions
    }

    fn changed(&mut self, event: EditorEvent, cx: &mut Context<Self>) {
        cx.emit(event);
        cx.notify();
    }

    /// Open the clip at `path`: the edits of the clip before are stored now (during a hold the
    /// change that waits goes, so the lines of the job stay), and the clip starts with no card,
    /// no edits, no history, the playhead at 0, the workspace `Export`, no selection, no target
    /// and no transcript. The lanes, the voices and the size of the picture stay. The same
    /// path opens again (the editor reads the clip again at each open).
    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.held
            && let Some(old) = self.path.as_deref()
        {
            self.flush.discard(old);
        }
        self.flush(cx).detach();
        let lanes = std::mem::take(&mut self.lanes);
        let voices = std::mem::take(&mut self.voices);
        let picture = self.picture;
        let started = self.started;
        let playhead = self.playhead.clone();
        let workspace = self.workspace;
        let opens = self.opens + 1;
        let edits_revision = self.edits_revision + 1;
        *self = Self {
            path: Some(path),
            lanes,
            voices,
            picture,
            started,
            opens,
            shown: true,
            edits_revision,
            ..Self::new(self.model.clone(), cx)
        };
        self.playhead = playhead;
        self.playhead
            .update(cx, |playhead, cx| playhead.set(0.0, cx));
        self.changed(EditorEvent::Clip, cx);
        // The workspace starts again at `Export`: a part that draws only for `Workspace` (the
        // tabs of the panel, in a cache of their own) hears that it changed.
        if workspace != self.workspace {
            cx.emit(EditorEvent::Workspace);
        }
    }

    /// The card of the clip arrived: its original becomes the clip
    /// (`fn8_view::exports::original_meta`), and the first target is the target of its
    /// edited version, of its last export, or the Fit target of its limit (spec section 16.4).
    /// A card of another clip changes nothing.
    pub fn set_card(&mut self, card: LibraryClip, cx: &mut Context<Self>) {
        if self.path.as_ref() != Some(&card.meta.path) {
            return;
        }
        if self.target.is_none() {
            self.target = Some(
                card.edited
                    .as_ref()
                    .and_then(|edited| edited.target)
                    .or(card.last_target)
                    .unwrap_or(ExportTarget::for_limit(card.meta.limit_bytes)),
            );
        }
        let first = self.clip.is_none();
        self.clip = Some(fn8_view::exports::original_meta(&card));
        self.card = Some(card);
        if first {
            self.changed(EditorEvent::Clip, cx);
        }
        self.changed(EditorEvent::Card, cx);
    }

    /// The facts of the clip arrived with no card (a test).
    pub fn set_clip(&mut self, clip: ClipMeta, cx: &mut Context<Self>) {
        if self.path.as_ref() != Some(&clip.path) {
            return;
        }
        self.clip = Some(clip);
        self.changed(EditorEvent::Clip, cx);
    }

    /// The stored edits of the clip at `path` were read (`None`: the clip has none): no undo
    /// step and no store. Stored edits that are not valid give new edits; a lane that the
    /// stored edits do not name plays as recorded. A read of a clip that is no longer open
    /// changes nothing.
    pub fn set_loaded(&mut self, path: &Path, edits: Option<ClipEdits>, cx: &mut Context<Self>) {
        if self.path.as_deref() != Some(path) {
            return;
        }
        let duration = self.duration_ms();
        let tracks = self.tracks();
        let edits = match edits {
            Some(stored) if stored.validate(duration).is_ok() => ClipEdits {
                tracks: tracks.iter().map(|id| track_mix(&stored, *id)).collect(),
                ..stored
            },
            _ => new_edits(duration, &tracks),
        };
        self.versions.loaded_edits = Some(for_export(&edits).into_owned());
        // The edited version is the render of the stored edits: its key, for the state
        // `saved` (`Editor.svelte` line 1456).
        self.versions.rendered = self
            .card
            .as_ref()
            .and_then(|card| card.edited.as_ref())
            .filter(|edited| edited.up_to_date)
            .and_then(|edited| edited.target)
            .map(|target| render_key(self.versions.loaded_edits.as_ref(), duration, target));
        self.edits = Some(edits);
        self.edits_revision += 1;
        self.changed(EditorEvent::Loaded, cx);
    }

    /// Make `next` the edits with 1 undo step (`key`: changes with the same key in 800 ms make
    /// 1 step: a drag, a slider, typing). `None` (the rule changed nothing) does nothing.
    /// Returns `true` when the edits changed.
    pub fn commit(
        &mut self,
        next: Option<ClipEdits>,
        key: Option<&str>,
        cx: &mut Context<Self>,
    ) -> bool {
        let (Some(next), Some(current)) = (next, self.edits.as_ref()) else {
            return false;
        };
        if *current == next {
            return false;
        }
        let now = self.clock_ms(cx);
        let before = self
            .edits
            .replace(next)
            .unwrap_or_else(|| ClipEdits::new(1));
        self.history.push(before, key, now);
        self.after_step(cx);
        true
    }

    /// Ctrl+Z. `false`: no step.
    pub fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(current) = self.edits.clone() else {
            return false;
        };
        let Some(before) = self.history.undo(&current) else {
            return false;
        };
        self.step_to(before, cx);
        true
    }

    /// Ctrl+Y. `false`: no step.
    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(current) = self.edits.clone() else {
            return false;
        };
        let Some(after) = self.history.redo(&current) else {
            return false;
        };
        self.step_to(after, cx);
        true
    }

    /// The edits of a step of Undo or Redo. The selected line stays selected: it is found by its
    /// words and its track; with no such line, the place stays. A text item that is gone ends
    /// the selection (`stepTo` of `Editor.svelte`). The typing of a text item ends.
    fn step_to(&mut self, next: ClipEdits, cx: &mut Context<Self>) {
        let line = match self.selection {
            Selection::Line(index) => self
                .edits
                .as_ref()
                .and_then(|edits| edits.subtitles.as_ref())
                .and_then(|subtitles| subtitles.lines.get(index))
                .map(|line| (line.text(), line.track)),
            _ => None,
        };
        let lines = next
            .subtitles
            .as_ref()
            .map(|subtitles| subtitles.lines.as_slice())
            .unwrap_or_default();
        let selection = match self.selection {
            Selection::Text(index) if index >= next.texts.len() => Selection::None,
            Selection::Line(index) => match line.and_then(|(words, track)| {
                lines
                    .iter()
                    .position(|line| line.text() == words && line.track == track)
            }) {
                Some(same) => Selection::Line(same),
                None if index < lines.len() => Selection::Line(index),
                None => Selection::None,
            },
            other => other,
        };
        self.edits = Some(next);
        let selected = selection != self.selection;
        self.selection = selection;
        let ended = matches!(self.selection, Selection::Text(_)) && self.editing;
        if ended {
            self.editing = false;
        }
        // `Edits` goes first: a part that keeps a measure of the edits has the new one before
        // it hears of the selection. With `Selection` first, a part read the new lines with
        // the places of the old ones (an undo of a split of the last line: an index past the
        // end).
        self.after_step(cx);
        if selected {
            cx.emit(EditorEvent::Selection);
        }
        if ended {
            cx.emit(EditorEvent::Editing);
        }
    }

    /// After a change of the edits: the event, the change for the end of the app, and the
    /// store after [`SAVE_DELAY`].
    fn after_step(&mut self, cx: &mut Context<Self>) {
        self.edits_revision += 1;
        self.changed(EditorEvent::Edits, cx);
        self.record();
        self.store = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SAVE_DELAY).await;
                // A subtitles job writes its lines: the store waits (spec section 18.12 rule 4).
                let held = this.update(cx, |state, cx| {
                    if state.held {
                        return true;
                    }
                    let task = state.flush(cx);
                    cx.background_spawn(async move {
                        if let Err(error) = task.await {
                            tracing::warn!("cannot store the edits: {error}");
                        }
                    })
                    .detach();
                    false
                });
                if !matches!(held, Ok(true)) {
                    return;
                }
            }
        }));
    }

    /// Keep the edits for the stores: valid edits with a change, `None` for no change, and
    /// nothing for edits that are not valid (`Editor.svelte`).
    fn record(&self) {
        let (Some(path), Some(edits)) = (self.path.as_ref(), self.edits.as_ref()) else {
            return;
        };
        let duration = self.duration_ms();
        let export = for_export(edits).into_owned();
        if export.validate(duration).is_err() {
            return;
        }
        let stored = fn8_ui::types::has_edits(&export, duration).then_some(export);
        self.flush.changed(path, stored);
    }

    /// Store the edits that wait for [`SAVE_DELAY`] now (`flushEdits` of `Editor.svelte`): the
    /// task ends when they are on the disk (at once with no change). Save, Save as new, Copy,
    /// Keep, Start subtitles and Split voices await it before their backend call.
    pub fn flush(&mut self, cx: &mut Context<Self>) -> Task<AppResult<()>> {
        self.store = None;
        let Some(path) = self.path.clone() else {
            return Task::ready(Ok(()));
        };
        let flush = std::sync::Arc::clone(&self.flush);
        self.model
            .read(cx)
            .call(cx, move |app| flush.write(app, &path))
    }

    /// Hold the stores while a subtitles job writes its lines into the stored edits, and end
    /// the hold when the editor has read them (`syncingSubtitles`, spec section 18.12 rule 4):
    /// the timed store, [`Self::flush`], the store at a leave and the end of the app write
    /// nothing for the clip during a hold, so older edits never replace the lines of the job.
    pub fn hold_store(&mut self, held: bool) {
        self.held = held;
        if let Some(path) = self.path.as_deref() {
            self.flush.hold(path, held);
        }
    }

    /// The player reports its clock: the playhead moves (no seek). Only the observers of the
    /// playhead hear it.
    pub fn set_playhead(&mut self, ms: f64, cx: &mut Context<Self>) {
        self.playhead
            .update(cx, |playhead, cx| playhead.set(ms, cx));
    }

    /// Go to `ms` (clamped to the clip): the playhead moves at once and the player gets the
    /// order ([`EditorEvent::Seek`]).
    pub fn seek(&mut self, ms: f64, cx: &mut Context<Self>) {
        let at = ms.clamp(0.0, f64::from(self.duration_ms()));
        self.playhead
            .update(cx, |playhead, cx| playhead.set(at, cx));
        self.seeks += 1;
        cx.emit(EditorEvent::Seek(at));
    }

    /// Play or pause.
    pub fn set_playing(&mut self, playing: bool, cx: &mut Context<Self>) {
        if change(&mut self.playing, playing) {
            self.changed(EditorEvent::Playing(playing), cx);
        }
    }

    /// Open the workspace `workspace`.
    pub fn set_workspace(&mut self, workspace: Workspace, cx: &mut Context<Self>) {
        if change(&mut self.workspace, workspace) {
            self.changed(EditorEvent::Workspace, cx);
        }
    }

    /// Select `selection` (the 1 selected thing). A new selection ends the typing.
    pub fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        if change(&mut self.selection, selection) {
            if self.editing {
                self.editing = false;
                cx.emit(EditorEvent::Editing);
            }
            self.changed(EditorEvent::Selection, cx);
        }
    }

    /// Start or end the typing in the selected item. With no selection it stays off.
    pub fn set_editing(&mut self, editing: bool, cx: &mut Context<Self>) {
        let editing = editing && self.selection != Selection::None;
        if change(&mut self.editing, editing) {
            self.changed(EditorEvent::Editing, cx);
        }
    }

    /// Set the lanes of the workspace `Subtitles`.
    pub fn set_lanes(&mut self, lanes: Lanes, cx: &mut Context<Self>) {
        if change(&mut self.lanes, lanes) {
            self.changed(EditorEvent::Lanes, cx);
        }
    }

    /// A Save, a Keep, an Original, a Favorite or a rename changed the card of the clip
    /// (WP-GP6, WP-GP7): the card and the clip (its original) follow (`card = updated; clip =
    /// originalOf(updated)` of `Editor.svelte`). A card of another path changes nothing: a
    /// `Keep` that moved the clip calls [`Self::moved`].
    pub fn update_card(&mut self, card: LibraryClip, cx: &mut Context<Self>) {
        if self.path.as_ref() != Some(&card.meta.path) {
            return;
        }
        let clip = fn8_view::exports::original_meta(&card);
        let clip_changed = change(&mut self.clip, Some(clip));
        if change(&mut self.card, Some(card)) || clip_changed {
            self.changed(EditorEvent::Card, cx);
        }
    }

    /// `Keep` moved the open clip from `from` to the path of `card` (`keepNow` of
    /// `Editor.svelte`): the path, the card, the clip and the key of the stored edits follow;
    /// the edits, the undo steps, the selection and the versions stay. The next store, Save
    /// and the end of the hold use the new path. Sends [`EditorEvent::Moved`], then
    /// [`EditorEvent::Card`]. A `from` that is not the open clip changes nothing.
    pub fn moved(&mut self, from: &Path, card: LibraryClip, cx: &mut Context<Self>) {
        if self.path.as_deref() != Some(from) {
            return;
        }
        let to = card.meta.path.clone();
        self.flush.moved(from, &to);
        self.path = Some(to);
        self.clip = Some(fn8_view::exports::original_meta(&card));
        self.card = Some(card);
        cx.emit(EditorEvent::Moved {
            from: from.to_path_buf(),
        });
        self.changed(EditorEvent::Card, cx);
    }

    /// Set the target of the export (WP-GP7).
    pub fn set_target(&mut self, target: ExportTarget, cx: &mut Context<Self>) {
        if change(&mut self.target, Some(target)) {
            self.changed(EditorEvent::Target, cx);
        }
    }

    /// The pointer or the keyboard focus went on (`true`) or off Quick cut (WP-GP7).
    pub fn set_quick_cut_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if change(&mut self.quick_cut_shown, shown) {
            self.changed(EditorEvent::QuickCut, cx);
        }
    }

    /// The font with the pointer in the font list (`None`: the list closed) (WP-GP8).
    pub fn set_preview_font(&mut self, font: Option<String>, cx: &mut Context<Self>) {
        if change(&mut self.preview_font, font) {
            self.changed(EditorEvent::PreviewFont, cx);
        }
    }

    /// The transcript of the clip was read (the editor at the open, WP-GP8 after a job).
    pub fn set_transcript(&mut self, transcript: Option<Transcript>, cx: &mut Context<Self>) {
        if change(&mut self.transcript, transcript) {
            self.changed(EditorEvent::Transcript, cx);
        }
    }

    /// Choose the speaker `speaker` by its name (a lane of WP-GP6, the panel of WP-GP8).
    pub fn choose_speaker(&mut self, speaker: Option<u8>, cx: &mut Context<Self>) {
        if change(&mut self.chosen_speaker, speaker) {
            self.changed(EditorEvent::Speaker, cx);
        }
    }

    /// Set the filter of the list of the lines (WP-GP8).
    pub fn set_line_filter(&mut self, filter: LineFilter, cx: &mut Context<Self>) {
        if change(&mut self.line_filter, filter) {
            self.changed(EditorEvent::LineFilter, cx);
        }
    }

    /// Start (`Some`) or end the typing of the name of a speaker.
    pub fn set_rename(&mut self, rename: Option<SpeakerRename>, cx: &mut Context<Self>) {
        if change(&mut self.rename, rename) {
            self.changed(EditorEvent::Rename, cx);
        }
    }

    /// Open or close the `More` menu of the current speaker.
    pub fn set_speaker_menu(&mut self, open: bool, cx: &mut Context<Self>) {
        if change(&mut self.speaker_menu, open) {
            self.changed(EditorEvent::SpeakerMenu, cx);
        }
    }

    /// The voices that fn8 remembers were read (WP-GP8 when the workspace opens).
    pub fn set_voices(&mut self, voices: Vec<VoiceInfo>, cx: &mut Context<Self>) {
        if change(&mut self.voices, voices) {
            self.changed(EditorEvent::Voices, cx);
        }
    }

    /// The word before the caret in the typed line (WP-GP8).
    pub fn set_caret_word(&mut self, word: Option<usize>, cx: &mut Context<Self>) {
        if change(&mut self.caret_word, word) {
            self.changed(EditorEvent::Caret, cx);
        }
    }

    /// The layout measured the picture box (WP-GP6).
    pub fn set_picture_size(&mut self, size: Size<Pixels>, cx: &mut Context<Self>) {
        if change(&mut self.picture, size) {
            self.changed(EditorEvent::Picture, cx);
        }
    }

    /// Change the versions of the clip (WP-GP7: a Save job, its end, a Copy that waits).
    pub fn update_versions(&mut self, update: impl FnOnce(&mut Versions), cx: &mut Context<Self>) {
        let mut next = self.versions.clone();
        update(&mut next);
        if change(&mut self.versions, next) {
            self.changed(EditorEvent::Versions, cx);
        }
    }

    /// A key of the editor for the part of its action ([`EditorOrder`]): the state changes
    /// nothing and notifies nobody.
    pub fn order(&mut self, order: EditorOrder, cx: &mut Context<Self>) {
        cx.emit(EditorEvent::Order(order));
    }

    /// The ms since the first change, for the merge of the undo steps.
    fn clock_ms(&mut self, cx: &Context<Self>) -> u64 {
        let now = cx.background_executor().now();
        let started = *self.started.get_or_insert(now);
        now.saturating_duration_since(started).as_millis() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_store_never_lands_after_a_newer_one() {
        let flush = EditsFlush::default();
        let path = Path::new("C:/Users/Sam/Videos/fn8/Valorant.mp4");
        let mut first = ClipEdits::new(30_000);
        first.start_ms = 1000;
        let mut second = first.clone();
        second.start_ms = 2000;
        flush.changed(path, Some(first));
        flush.changed(path, Some(second));
        let written = std::cell::RefCell::new(Vec::new());
        let write = |_: &Path, edits: Option<&ClipEdits>| {
            written.borrow_mut().push(edits.map(|e| e.start_ms));
            Ok(())
        };
        flush.write_with(path, write).expect("a write");
        // The task of the first change runs after the second one wrote: nothing to write.
        flush.write_with(path, write).expect("no write");
        assert_eq!(*written.borrow(), vec![Some(2000)]);
        assert_eq!(flush.waiting(), 0);
    }

    #[test]
    fn a_failed_store_waits_for_the_end_of_the_app() {
        let flush = EditsFlush::default();
        let path = Path::new("C:/Users/Sam/Videos/fn8/Valorant.mp4");
        flush.changed(path, None);
        let failed = flush.write_with(path, |_, _| Err("the disk is full".to_owned()));
        assert!(failed.is_err());
        assert_eq!(flush.waiting(), 1, "the change waits");
    }

    #[test]
    fn keep_during_a_hold_of_the_store_moves_the_hold_to_the_new_path() {
        let flush = EditsFlush::default();
        let (from, to) = (
            Path::new("C:/Users/Sam/Videos/fn8/Highlights/Valorant.mp4"),
            Path::new("C:/Users/Sam/Videos/fn8/Valorant/Valorant.mp4"),
        );
        // A job wrote its lines; the editor holds the store while it reads them, and an older
        // change waits. `Keep` moves the clip.
        flush.changed(from, Some(ClipEdits::new(30_000)));
        flush.hold(from, true);
        flush.moved(from, to);
        let written = std::cell::RefCell::new(Vec::new());
        let write = |path: &Path, _: Option<&ClipEdits>| {
            written.borrow_mut().push(path.to_path_buf());
            Ok(())
        };
        flush.write_with(to, write).expect("no write");
        assert!(
            written.borrow().is_empty(),
            "a store wrote older edits over the lines of the job at the new path"
        );
        // The hold ends at the new path (`hold_store(false)` after `moved`): no hold stays.
        flush.hold(to, false);
        assert!(
            lock(&flush.state).held.is_empty(),
            "the old path stays held"
        );
        flush.write_with(to, write).expect("a write");
        assert_eq!(*written.borrow(), vec![to.to_path_buf()]);
    }
}
