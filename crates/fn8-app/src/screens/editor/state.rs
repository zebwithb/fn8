//! The state of the editor that 2 or more of its parts read or write (`Editor.svelte`): the
//! clip, the stored edits with their undo and redo steps, the playhead, play and pause, the
//! seek order, the open workspace, the selection, the tracks and the lanes of the speakers.
//!
//! [`EditorState`] is 1 entity for each editor; each part gets it in
//! [`super::EditorPart::new`]. Each change goes through 1 method of it: the method changes the
//! value, notifies, and sends 1 [`EditorEvent`], so each part hears it
//! (`cx.subscribe(&state, ...)` or `cx.observe(&state, ...)`). An edit is a new
//! [`ClipEdits`] from a rule of `fn8_view` (`edits`, `subtitles`, `speakers`), given to
//! [`EditorState::commit`]: 1 commit is 1 undo step (changes with the same key in 800 ms make 1
//! step, `fn8_view::edits::EditHistory`). The state stores the edits with the clip 400 ms after
//! the last change, as the Svelte app does.
//!
//! The player (`fn8-player`, WP-GP6) is no part of the state: the state holds the order
//! ([`EditorState::seek`], [`EditorState::set_playing`]) and the player follows it and reports
//! its clock with [`EditorState::set_playhead`].

use std::path::PathBuf;
use std::time::{Duration, Instant};

use fn8_types::clip::ClipMeta;
use fn8_types::edit::ClipEdits;
use fn8_types::tracks::TrackId;
use fn8_view::edits::{EditHistory, for_export, new_edits};
use gpui::{Context, Entity, EventEmitter, Task};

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

/// What changed in the [`EditorState`]. Each method sends 1 event.
#[derive(Clone, Debug, PartialEq)]
pub enum EditorEvent {
    /// Another clip opened (or its facts arrived).
    Clip,
    /// The stored edits of the clip were read.
    Loaded,
    /// The edits changed: a commit, an undo or a redo.
    Edits,
    /// The playhead moved with the player.
    Playhead,
    /// The player must go to this time (ms): a click, a key, a selected line.
    Seek(f64),
    /// Play or pause.
    Playing(bool),
    /// The open workspace changed.
    Workspace,
    /// The selection changed.
    Selection,
    /// The lanes changed.
    Lanes,
}

/// The shared state of 1 editor. See the module doc.
pub struct EditorState {
    model: Entity<AppModel>,
    path: Option<PathBuf>,
    clip: Option<ClipMeta>,
    edits: Option<ClipEdits>,
    history: EditHistory,
    playhead_ms: f64,
    playing: bool,
    seeks: u64,
    workspace: Workspace,
    selection: Selection,
    lanes: Lanes,
    started: Option<Instant>,
    store: Option<Task<()>>,
}

impl EventEmitter<EditorEvent> for EditorState {}

impl EditorState {
    /// The state of an editor with no clip.
    pub fn new(model: Entity<AppModel>) -> Self {
        Self {
            model,
            path: None,
            clip: None,
            edits: None,
            history: EditHistory::default(),
            playhead_ms: 0.0,
            playing: false,
            seeks: 0,
            workspace: Workspace::default(),
            selection: Selection::None,
            lanes: Lanes::default(),
            started: None,
            store: None,
        }
    }

    /// The path of the open clip.
    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    /// The facts of the open clip, once read.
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

    /// The playhead in ms.
    pub fn playhead_ms(&self) -> f64 {
        self.playhead_ms
    }

    /// The player plays.
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// The count of the seek orders so far.
    pub fn seeks(&self) -> u64 {
        self.seeks
    }

    /// The open workspace.
    pub fn workspace(&self) -> Workspace {
        self.workspace
    }

    /// The selection.
    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// The lanes of the workspace `Subtitles`.
    pub fn lanes(&self) -> &Lanes {
        &self.lanes
    }

    fn changed(&mut self, event: EditorEvent, cx: &mut Context<Self>) {
        cx.emit(event);
        cx.notify();
    }

    /// Open the clip at `path`: a new clip starts with no edits, no history, the playhead at
    /// 0, the workspace `Export` and no selection. The same path changes nothing.
    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.path.as_ref() == Some(&path) {
            return;
        }
        self.store_now(cx);
        *self = Self {
            path: Some(path),
            started: self.started,
            ..Self::new(self.model.clone())
        };
        self.changed(EditorEvent::Clip, cx);
    }

    /// The facts of the clip arrived.
    pub fn set_clip(&mut self, clip: ClipMeta, cx: &mut Context<Self>) {
        if self.path.as_ref() != Some(&clip.path) {
            return;
        }
        self.clip = Some(clip);
        self.changed(EditorEvent::Clip, cx);
    }

    /// The stored edits of the clip were read (`None`: the clip has none): no undo step and no
    /// store.
    pub fn set_loaded(&mut self, edits: Option<ClipEdits>, cx: &mut Context<Self>) {
        let edits = edits.unwrap_or_else(|| new_edits(self.duration_ms(), &self.tracks()));
        self.edits = Some(edits);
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
    /// the selection (`stepTo` of `Editor.svelte`).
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
        if selection != self.selection {
            self.selection = selection;
            cx.emit(EditorEvent::Selection);
        }
        self.after_step(cx);
    }

    /// After a change of the edits: the event, and the store after [`SAVE_DELAY`].
    fn after_step(&mut self, cx: &mut Context<Self>) {
        self.changed(EditorEvent::Edits, cx);
        self.store = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |state, cx| state.store_now(cx)).ok();
        }));
    }

    /// Store the edits with the clip now: valid edits with a change, `None` for no change, and
    /// nothing for edits that are not valid (`Editor.svelte`).
    fn store_now(&mut self, cx: &mut Context<Self>) {
        if self.store.take().is_none() {
            return;
        }
        let (Some(path), Some(edits)) = (self.path.clone(), self.edits.as_ref()) else {
            return;
        };
        let duration = self.duration_ms();
        let export = for_export(edits).into_owned();
        if export.validate(duration).is_err() {
            return;
        }
        let stored = fn8_ui::types::has_edits(&export, duration).then_some(export);
        let task = self
            .model
            .read(cx)
            .call(cx, move |app| app.set_clip_edits(&path, stored.as_ref()));
        let model = self.model.clone();
        cx.spawn(async move |_, cx| {
            if let Err(error) = task.await {
                tracing::warn!("cannot store the edits: {error}");
                model.update(cx, |model, cx| model.fail(&error, cx));
            }
        })
        .detach();
    }

    /// The player reports its clock: the playhead moves (no seek).
    pub fn set_playhead(&mut self, ms: f64, cx: &mut Context<Self>) {
        if self.playhead_ms != ms {
            self.playhead_ms = ms;
            self.changed(EditorEvent::Playhead, cx);
        }
    }

    /// Go to `ms` (clamped to the clip): the playhead moves at once and the player gets the
    /// order ([`EditorEvent::Seek`]).
    pub fn seek(&mut self, ms: f64, cx: &mut Context<Self>) {
        let at = ms.clamp(0.0, f64::from(self.duration_ms()));
        self.playhead_ms = at;
        self.seeks += 1;
        self.changed(EditorEvent::Seek(at), cx);
    }

    /// Play or pause.
    pub fn set_playing(&mut self, playing: bool, cx: &mut Context<Self>) {
        if self.playing != playing {
            self.playing = playing;
            self.changed(EditorEvent::Playing(playing), cx);
        }
    }

    /// Open the workspace `workspace`.
    pub fn set_workspace(&mut self, workspace: Workspace, cx: &mut Context<Self>) {
        if self.workspace != workspace {
            self.workspace = workspace;
            self.changed(EditorEvent::Workspace, cx);
        }
    }

    /// Select `selection` (the 1 selected thing).
    pub fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        if self.selection != selection {
            self.selection = selection;
            self.changed(EditorEvent::Selection, cx);
        }
    }

    /// Set the lanes of the workspace `Subtitles`.
    pub fn set_lanes(&mut self, lanes: Lanes, cx: &mut Context<Self>) {
        if self.lanes != lanes {
            self.lanes = lanes;
            self.changed(EditorEvent::Lanes, cx);
        }
    }

    /// The ms since the first change, for the merge of the undo steps.
    fn clock_ms(&mut self, cx: &Context<Self>) -> u64 {
        let now = cx.background_executor().now();
        let started = *self.started.get_or_insert(now);
        now.saturating_duration_since(started).as_millis() as u64
    }
}
