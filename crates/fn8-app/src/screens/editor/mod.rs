//! The editor of 1 clip (`Editor.svelte`, `design/v2/spec.md` sections 5, 18 and 24). The
//! screen holds the shared state of the editor ([`EditorState`]) and its parts, each a view in
//! its own file ([`EditorParts`]): the player, the transport, the tools row `Edit` and the
//! timeline ([`timeline`], WP-GP6), the crop frame and the text items over the video
//! ([`video_texts`], WP-GP6), the subtitles over the video ([`video_subs`], WP-GP8), `Keep`
//! and `Copy` of the header ([`save`], WP-GP7), the tab `Export` ([`panel`], WP-GP7), the tab
//! `Subtitles` ([`subtitles`], WP-GP8) and the tools row `Line` of the workspace ([`speakers`],
//! WP-GP8).
//!
//! The layout of this file and its keys belong to WP-GP6: the header (Library, Prev, Next, the
//! title, the facts, the tag, the size badge, then the slot [`EditorParts::save`] with `Keep`
//! and `Copy`, then `More`: `Editor.svelte` lines 1693 to 1712), the player column, the right
//! panel with its 2 tabs, and the status bar data. A part package
//! fills only its own files and changes the shared state only through the methods of
//! [`EditorState`] ([`state`]). A key whose action is in another part is an
//! [`state::EditorOrder`].
//!
//! Each piece of the layout is a view of its own, and only the picture, the time of the
//! transport and the playhead observe the playhead. The shell draws the editor with no cache
//! around it ([`ScreenEntry::own_cache`]), and the editor draws each heavy part as a cached
//! view with a fixed box: the header, the tabs and the tab of the right panel, the tools row
//! and the rows of the timeline. A frame of the player then draws the picture, the transport,
//! the playhead and the glue of the layout only, and an idle editor draws nothing.
//!
//! The base code of this file opens the clip (the card, the hold of a clip of the list
//! Highlights, the stored edits, the transcript) and leaves it (the store of the edits, the
//! end of the hold, the pause). WP-GP6 keeps it.

pub mod panel;
pub mod save;
pub mod speakers;
pub mod state;
pub mod subtitles;
pub mod timeline;
pub mod video_subs;
pub mod video_texts;

pub use state::{
    EditorEvent, EditorOrder, EditorState, Lanes, Playhead, Selection, SpeakerRename, Versions,
    Workspace,
};

use std::path::PathBuf;

use fn8_types::clip::ClipMeta;
use fn8_ui::LibraryClip;
use fn8_view::editor_keys::{EDITOR_KEYS, workspace_keys};
use fn8_view::edits::{
    GainPatch, new_edits, remove_text, split_or_join, step_speed, toggle_remove,
};
use fn8_view::format::{date_text, duration, file_name, format, mb, time_of_day};
use fn8_view::navigation::{Step, neighbor_path};
use fn8_view::speakers::{LineFilter, filtered_lines};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyView, App, AppContext as _, Context, ElementId, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _, Subscription, Window, actions,
    canvas, div, px,
};

use crate::icons::IconName;
use crate::kit::{
    Button, IconButton, InputLook, KindTag, Mark, MarkKind, MenuButton, MenuItem, SizeBadge,
    StyleExt as _, TextInput, TextInputEvent, data, focus_ring, picture_area, text, use_focus,
};
use crate::model::{AppModel, PartKind, Snack, SnackAction};
use crate::shell::{AppView, Route, Screen, ScreenEntry, ScreenId, screen_key, screen_root};
use crate::theme::{font, size, theme};
use timeline::TimelinePart;

/// The entry of the editor in [`crate::shell::SCREENS`]: no tab.
pub const ENTRY: ScreenEntry =
    ScreenEntry::of::<EditorView>(ScreenId::Editor, None, None, "Editor", &EDITOR_KEYS).own_cache();

/// The name of the key context of the editor.
const NAME: &str = "Editor";
/// The longest title of a clip (`maxlength` of the field).
pub const MAX_TITLE: usize = 80;
/// The lowest player in the workspace `Subtitles` (spec section 22.5 rule 6).
pub const PLAYER_MIN_PX: f32 = 160.0;

actions!(
    editor,
    [
        /// Space: play or pause.
        TogglePlay,
        /// Left: the playhead 1 s back.
        SeekBack,
        /// Right: the playhead 1 s on.
        SeekForward,
        /// `,`: 1 frame back.
        FrameBack,
        /// `.`: 1 frame on.
        FrameForward,
        /// I: the start handle at the playhead.
        MarkIn,
        /// O: the end handle at the playhead.
        MarkOut,
        /// S: split at the playhead, or join the split there.
        SplitAt,
        /// X and Delete with a selection: remove the selection, else remove or restore the part.
        RemoveTool,
        /// `[`: a slower speed for the part at the playhead.
        SpeedDown,
        /// `]`: a faster speed.
        SpeedUp,
        /// C: the crop on or off.
        ToggleCrop,
        /// T: a text item at the playhead.
        AddText,
        /// U: the other tab of the right panel.
        ToggleTab,
        /// Up: the line before.
        LineUp,
        /// Down: the line after.
        LineDown,
        /// Enter: type in the selected line.
        EditLine,
        /// Shift+Enter: split the selected line.
        SplitLine,
        /// J: join the selected line with the next one.
        JoinLine,
        /// Shift+1: mute lane 1.
        MuteLane1,
        /// Shift+2: mute lane 2.
        MuteLane2,
        /// Shift+3: mute lane 3.
        MuteLane3,
        /// M: mute the player.
        MutePlayer,
        /// N: the next highlight.
        NextMark,
        /// Shift+N: the previous highlight.
        PrevMark,
        /// K: keep a clip of the list Highlights.
        Keep,
        /// Ctrl+Z.
        Undo,
        /// Ctrl+Y, Ctrl+Shift+Z.
        Redo,
        /// 1: the first target, or speaker 1 in the tab Subtitles.
        Digit1,
        /// 2.
        Digit2,
        /// 3.
        Digit3,
        /// 4.
        Digit4,
        /// 5 (speaker 5 in the tab Subtitles).
        Digit5,
        /// 6.
        Digit6,
        /// 7.
        Digit7,
        /// Ctrl+S, Ctrl+Enter.
        Save,
        /// Ctrl+Shift+S.
        SaveAsNew,
        /// Ctrl+C.
        Copy,
        /// Page Up: the previous clip.
        PrevClip,
        /// Page Down: the next clip.
        NextClip,
        /// Esc: end the typing, clear the selection, then back to the Library.
        Back,
        /// F: favorite.
        Favorite,
        /// F2: rename the title.
        Rename,
        /// Delete: the selection, else the clip.
        Delete,
        /// H: hide the current speaker.
        HideSpeaker,
        /// Shift+H: show only the current speaker.
        ShowOnly,
    ]
);

/// A part of the editor: a view with its own state, built once with the screen.
pub trait EditorPart: gpui::Render + Sized {
    /// The view of the part: the model of the app, the app view (for a route: defer the
    /// navigation, never in `new`), and the shared state of the editor.
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        state: Entity<EditorState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self;
}

fn part<V: EditorPart>(
    model: &Entity<AppModel>,
    app: &Entity<AppView>,
    state: &Entity<EditorState>,
    window: &mut Window,
    cx: &mut Context<EditorView>,
) -> AnyView {
    let (model, app, state) = (model.clone(), app.clone(), state.clone());
    cx.new(|cx| V::new(model, app, state, window, cx)).into()
}

/// The views of the parts of the editor, 1 for each slot of the layout (WP-GP6 places them).
pub struct EditorParts {
    /// The player, the transport, the tools row `Edit` and the timeline (WP-GP6).
    pub timeline: AnyView,
    /// Over the picture box, below the subtitles: the crop frame and the text items (WP-GP6).
    pub video_texts: AnyView,
    /// Over the picture box, on top: the subtitles at the playhead (WP-GP8).
    pub video_subs: AnyView,
    /// At the end of the header: `Keep` and `Copy` (WP-GP7).
    pub save: AnyView,
    /// The tab `Export` of the right panel (WP-GP7).
    pub panel: AnyView,
    /// The tab `Subtitles` of the right panel (WP-GP8).
    pub subtitles: AnyView,
    /// Between the transport and the timeline, in the workspace `Subtitles` only: the tools
    /// row `Line` (WP-GP8).
    pub speakers: AnyView,
}

/// The editor screen.
pub struct EditorView {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    focus: FocusHandle,
    state: Entity<EditorState>,
    parts: EditorParts,
    timeline: Entity<TimelinePart>,
    video_texts: Entity<video_texts::VideoTextsPart>,
    header: Entity<HeaderView>,
    tabs: Entity<TabsView>,
    /// The clip has no file or no card (`missing` of `Editor.svelte`): the screen shows its
    /// empty state.
    missing: bool,
    /// The editor shows (between `open` and `left`).
    shown: bool,
    /// The clip of the list Highlights that the editor holds (`heldPath`).
    held: Option<PathBuf>,
    /// The count of the opens: only the reply of the newest open keeps its hold and shows its
    /// reads (2 opens of 1 path can be in flight).
    opens: u64,
    _subscription: Subscription,
}

impl Screen for EditorView {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| EditorState::new(model.clone(), cx));
        let timeline = {
            let (model, app, state) = (model.clone(), app.clone(), state.clone());
            cx.new(|cx| TimelinePart::new(model, app, state, window, cx))
        };
        let video_texts = {
            let (model, app, state) = (model.clone(), app.clone(), state.clone());
            cx.new(|cx| video_texts::VideoTextsPart::new(model, app, state, window, cx))
        };
        let parts = EditorParts {
            timeline: timeline.clone().into(),
            video_texts: video_texts.clone().into(),
            video_subs: part::<video_subs::VideoSubsPart>(&model, &app, &state, window, cx),
            save: part::<save::SavePart>(&model, &app, &state, window, cx),
            panel: part::<panel::PanelPart>(&model, &app, &state, window, cx),
            subtitles: part::<subtitles::SubtitlesPart>(&model, &app, &state, window, cx),
            speakers: part::<speakers::SpeakersPart>(&model, &app, &state, window, cx),
        };
        let header = {
            let (model, app, state) = (model.clone(), app.clone(), state.clone());
            let save = parts.save.clone();
            let editor = cx.entity().downgrade();
            cx.new(|cx| HeaderView::new(model, app, state, save, editor, window, cx))
        };
        let tabs = cx.new(|cx| TabsView::new(state.clone(), cx));
        // The layout follows the open tab and the workspace; a kept clip moves the hold, the
        // clip of the shell and the route.
        let subscription = cx.subscribe(&state, |this, _, event, cx| match event {
            EditorEvent::Workspace
            | EditorEvent::Loaded
            | EditorEvent::Edits
            | EditorEvent::Picture => {
                this.status(cx);
                cx.notify();
            }
            EditorEvent::Clip | EditorEvent::Card => {
                this.status(cx);
                cx.notify();
            }
            EditorEvent::Moved { from } => this.moved(from, cx),
            _ => {}
        });
        Self {
            model,
            app,
            focus,
            state,
            parts,
            timeline,
            video_texts,
            header,
            tabs,
            missing: false,
            shown: false,
            held: None,
            opens: 0,
            _subscription: subscription,
        }
    }

    fn open(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        let Route::Editor { path } = route else {
            return;
        };
        if path.as_os_str().is_empty() {
            return;
        }
        let path = path.clone();
        self.model
            .update(cx, |model, _| model.set_editor_clip(Some(path.clone())));
        if self.shown && self.state.read(cx).path() == Some(&path) {
            // The same route while the editor shows: nothing to read.
            return;
        }
        if self.shown {
            // Another clip while the editor shows (Prev, Next, the queue, the Library): the
            // rename of the title and the typing of a text item end on the clip that shows
            // (`stepClip`), so their text never lands on the next clip.
            self.end_typing(window, cx);
        }
        // Each open reads the clip again, also the clip that was open last (Svelte builds a
        // new editor at each open): a rename, `Original` or a delete in the Library shows.
        self.shown = true;
        self.timeline.update(cx, |timeline, _| timeline.show());
        self.missing = false;
        self.release(cx);
        self.opens += 1;
        let open = self.opens;
        self.state
            .update(cx, |state, cx| state.open(path.clone(), cx));
        // A store of the edits that waits lands first, then the card, then the hold of a clip
        // of the list Highlights before the editor reads its file (spec 20.3 rule 7, 20.5),
        // then the stored edits and the transcript.
        let read = path.clone();
        let flush = self.model.read(cx).edits_flush();
        let task = self.model.read(cx).call(cx, move |app| {
            if let Err(error) = flush.write(app, &read) {
                tracing::warn!("cannot store the edits before the open: {error}");
            }
            let card = app.get_clip(&read)?;
            let Some(card) = card else {
                return Ok(None);
            };
            let held = listed(&card) && app.hold_clip(&card.meta.path).is_ok();
            if listed(&card) && !held {
                return Ok(None);
            }
            let edits = app.get_clip_edits(&read);
            let transcript = app.clip_transcript(&read);
            Ok(Some((card, held, edits, transcript)))
        });
        cx.spawn(async move |this, cx| {
            let read: fn8_ui::AppResult<_> = task.await;
            this.update(cx, |view, cx| view.opened(&path, open, read, cx))
                .ok();
        })
        .detach();
    }

    fn left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The player stops, the edits are stored now, and the hold ends.
        self.shown = false;
        // A reply of an open that is still in flight shows nothing now (`opened`).
        self.opens += 1;
        self.model
            .update(cx, |model, _| model.set_editor_clip(None));
        // A rename of the title ends with its text (the `onblur` of the field), and a typed text
        // item ends (an empty one goes): a second open must not find the typing.
        self.end_typing(window, cx);
        self.state.update(cx, |state, cx| {
            state.set_playing(false, cx);
            state.flush(cx).detach();
        });
        // The player, its sound, its pictures, the timers of the timeline and a drag in work go.
        self.timeline
            .update(cx, |timeline, cx| timeline.left(window, cx));
        self.video_texts.update(cx, |part, _| part.left(window));
        self.release(cx);
    }

    fn bind_keys(cx: &mut App) {
        cx.bind_keys([
            screen_key("space", TogglePlay, NAME),
            screen_key("left", SeekBack, NAME),
            screen_key("right", SeekForward, NAME),
            screen_key(",", FrameBack, NAME),
            screen_key(".", FrameForward, NAME),
            screen_key("i", MarkIn, NAME),
            screen_key("shift-i", MarkIn, NAME),
            screen_key("o", MarkOut, NAME),
            screen_key("shift-o", MarkOut, NAME),
            screen_key("s", SplitAt, NAME),
            screen_key("shift-s", SplitAt, NAME),
            screen_key("x", RemoveTool, NAME),
            screen_key("shift-x", RemoveTool, NAME),
            screen_key("[", SpeedDown, NAME),
            screen_key("]", SpeedUp, NAME),
            screen_key("c", ToggleCrop, NAME),
            screen_key("shift-c", ToggleCrop, NAME),
            screen_key("t", AddText, NAME),
            screen_key("shift-t", AddText, NAME),
            screen_key("u", ToggleTab, NAME),
            screen_key("shift-u", ToggleTab, NAME),
            screen_key("up", LineUp, NAME),
            screen_key("down", LineDown, NAME),
            screen_key("enter", EditLine, NAME),
            screen_key("shift-enter", SplitLine, NAME),
            screen_key("j", JoinLine, NAME),
            screen_key("shift-j", JoinLine, NAME),
            // Shift+1 to Shift+3: Windows sends the shifted character of the key with no Shift
            // (`!`, `@`, `#` on a US layout), and the test platform sends `shift-1`.
            screen_key("shift-1", MuteLane1, NAME),
            screen_key("!", MuteLane1, NAME),
            screen_key("shift-2", MuteLane2, NAME),
            screen_key("@", MuteLane2, NAME),
            screen_key("shift-3", MuteLane3, NAME),
            screen_key("#", MuteLane3, NAME),
            screen_key("m", MutePlayer, NAME),
            screen_key("shift-m", MutePlayer, NAME),
            screen_key("n", NextMark, NAME),
            screen_key("shift-n", PrevMark, NAME),
            screen_key("k", Keep, NAME),
            screen_key("shift-k", Keep, NAME),
            screen_key("ctrl-z", Undo, NAME),
            screen_key("ctrl-y", Redo, NAME),
            screen_key("ctrl-shift-z", Redo, NAME),
            screen_key("1", Digit1, NAME),
            screen_key("2", Digit2, NAME),
            screen_key("3", Digit3, NAME),
            screen_key("4", Digit4, NAME),
            screen_key("5", Digit5, NAME),
            screen_key("6", Digit6, NAME),
            screen_key("7", Digit7, NAME),
            screen_key("ctrl-s", Save, NAME),
            screen_key("ctrl-enter", Save, NAME),
            screen_key("ctrl-shift-s", SaveAsNew, NAME),
            screen_key("ctrl-c", Copy, NAME),
            screen_key("pageup", PrevClip, NAME),
            screen_key("pagedown", NextClip, NAME),
            screen_key("escape", Back, NAME),
            screen_key("f", Favorite, NAME),
            screen_key("shift-f", Favorite, NAME),
            screen_key("f2", Rename, NAME),
            screen_key("delete", Delete, NAME),
            screen_key("h", HideSpeaker, NAME),
            screen_key("shift-h", ShowOnly, NAME),
        ]);
    }
}

/// The reply of the reads of an open: the card, the hold, the stored edits, the transcript.
type Opened = Option<(
    LibraryClip,
    bool,
    fn8_ui::AppResult<Option<fn8_types::edit::ClipEdits>>,
    fn8_ui::AppResult<Option<fn8_types::edit::Transcript>>,
)>;

/// The clip is in the list Highlights (`isListed`).
fn listed(card: &LibraryClip) -> bool {
    card.highlight
        .as_ref()
        .is_some_and(|highlight| highlight.listed)
}

impl EditorView {
    /// The shared state of the editor.
    pub fn state(&self) -> &Entity<EditorState> {
        &self.state
    }

    /// The views of the parts, for the layout.
    pub fn parts(&self) -> &EditorParts {
        &self.parts
    }

    /// The part of the player and the timeline.
    pub fn timeline(&self) -> &Entity<TimelinePart> {
        &self.timeline
    }

    /// The header of the editor.
    pub fn header(&self) -> &Entity<HeaderView> {
        &self.header
    }

    /// The clip has no file or no card: the screen shows its empty state.
    pub fn missing(&self) -> bool {
        self.missing
    }

    /// The reads of the open number `open_id` of `path` ended. A reply of an older open (the
    /// user left, or opened another clip or the same clip again before it came) releases its
    /// hold and shows nothing, so 2 opens of 1 path in flight end with 1 hold.
    fn opened(
        &mut self,
        path: &std::path::Path,
        open_id: u64,
        read: fn8_ui::AppResult<Opened>,
        cx: &mut Context<Self>,
    ) {
        // Only the newest open of the editor that still shows takes the reply: a reply after a
        // leave starts no player, no filmstrip and no waveform read for a hidden editor.
        let open = open_id == self.opens
            && self.shown
            && self.state.read(cx).path().map(PathBuf::as_path) == Some(path);
        let Ok(Some((card, held, edits, transcript))) = read else {
            if open {
                self.missing = true;
                cx.notify();
            }
            return;
        };
        if held {
            if open && self.shown {
                self.held = Some(card.meta.path.clone());
            } else {
                // The user left or opened a clip again before the hold came back.
                let held = card.meta.path.clone();
                self.model
                    .read(cx)
                    .call(cx, move |app| app.release_clip(&held))
                    .detach();
            }
        }
        if !open {
            return;
        }
        let model = self.model.clone();
        self.state.update(cx, |state, cx| {
            state.set_card(card, cx);
            match edits {
                Ok(edits) => state.set_loaded(path, edits, cx),
                Err(error) => model.update(cx, |model, cx| model.fail(&error, cx)),
            }
            match transcript {
                Ok(transcript) => state.set_transcript(transcript, cx),
                Err(error) => tracing::warn!("cannot read the transcript: {error}"),
            }
        });
        // The layout of the workspace that fn8 remembers (spec section 22.4 rule 6).
        let stored = self
            .model
            .read(cx)
            .config(cx)
            .map(|config| config.ui.subtitles_workspace.clone());
        if let Some(stored) = stored {
            self.state.update(cx, |state, cx| {
                state.set_lanes(
                    Lanes {
                        unfolded_speakers: stored.unfolded_speakers.clone(),
                        clip_unfolded: stored.clip_lanes_unfolded,
                    },
                    cx,
                );
            });
        }
    }

    /// `Keep` moved the open clip from `from` ([`EditorEvent::Moved`]): the hold, the clip of
    /// the shell and the route follow the new path (`heldPath = kept.path` and the address of
    /// `keepNow`, `Editor.svelte` lines 1050 to 1055).
    fn moved(&mut self, from: &std::path::Path, cx: &mut Context<Self>) {
        let Some(to) = self.state.read(cx).path().cloned() else {
            return;
        };
        if self.held.as_deref() == Some(from) {
            // The backend holds the new path after its move (`ClipHolds::resume`).
            self.held = Some(to.clone());
        }
        if self.shown {
            let shown = to.clone();
            self.model
                .update(cx, |model, _| model.set_editor_clip(Some(shown)));
            self.app
                .update(cx, |app, _| app.replace_route(Route::Editor { path: to }));
        }
        self.status(cx);
    }

    /// End the hold of the held clip.
    fn release(&mut self, cx: &mut Context<Self>) {
        if let Some(held) = self.held.take() {
            self.model
                .read(cx)
                .call(cx, move |app| app.release_clip(&held))
                .detach();
        }
    }

    /// The data item, the word and the Keys list of the status bar: the file name of the clip
    /// (with `Highlights\` for a clip of the list, spec section 20.7 rule 8), `Subtitles` in the
    /// workspace, and the keys of the tab `Subtitles`.
    fn status(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let path = state.card().map(|card| {
            let name = file_name(&card.meta.path.to_string_lossy()).to_owned();
            if listed(card) {
                format!("Highlights\\{name}")
            } else {
                name
            }
        });
        let mode = state
            .in_workspace()
            .then(|| SharedString::from("Subtitles"));
        let keys = (state.workspace() == Workspace::Subtitles).then(|| {
            workspace_keys()
                .into_iter()
                .map(|(key, label)| (SharedString::from(key), SharedString::from(label)))
                .collect()
        });
        self.model.update(cx, |model, cx| {
            model.set_screen_data(ScreenId::Editor, path.map(SharedString::from), cx);
            model.set_screen_mode(ScreenId::Editor, mode, cx);
            model.set_screen_keys(ScreenId::Editor, keys, cx);
        });
    }

    /// Typing of a text field of the editor (the title): the keys of the editor wait
    /// (`renaming` of `onWindowKey`).
    fn blocked(&self, cx: &App) -> bool {
        self.header.read(cx).renaming
    }

    /// The edits rule `rule` at the playhead, as 1 step.
    fn at_playhead(
        &mut self,
        cx: &mut Context<Self>,
        rule: impl FnOnce(&fn8_types::edit::ClipEdits, f64, f64) -> Option<fn8_types::edit::ClipEdits>,
    ) {
        self.state.update(cx, |state, cx| {
            let Some(edits) = state.edits() else {
                return;
            };
            let frame = 1000.0 / f64::from(state.clip().map_or(60, |clip| clip.fps).max(1));
            let next = rule(edits, state.playhead_ms(cx), frame);
            state.commit(next, None, cx);
        });
    }

    /// The playhead by `ms` (Left, Right, `,` and `.`).
    fn seek_by(&mut self, ms: f64, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let at = state.playhead_ms(cx);
            state.seek(at + ms, cx);
        });
    }

    /// The length of a frame of the clip in ms.
    fn frame(&self, cx: &App) -> f64 {
        1000.0
            / f64::from(
                self.state
                    .read(cx)
                    .clip()
                    .map_or(60, |clip| clip.fps)
                    .max(1),
            )
    }

    /// The selected line, if any.
    fn selected_line(&self, cx: &App) -> Option<usize> {
        match self.state.read(cx).selection() {
            Selection::Line(index) => Some(index),
            _ => None,
        }
    }

    /// The rename of the title and the typing of a text item or a line end (`finishRename`,
    /// `endTyping`, `endTypingLine`): a typed title is stored, and a text item with no text
    /// goes.
    fn end_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.header.update(cx, |header, cx| {
            header.finish_rename(true, false, window, cx)
        });
        video_texts::end_typing(&self.state, cx);
    }

    /// Prev or Next (Page Up, Page Down, the buttons): the typing ends, then the neighbor clip
    /// of the order of the Library opens (spec section 24).
    fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.model.read(cx).library(cx);
        if neighbor_path(&library.editor_order, library.editor_index, step).is_none() {
            return;
        }
        self.end_typing(window, cx);
        let Some(path) = self.model.update(cx, |model, cx| model.step_clip(step, cx)) else {
            return;
        };
        self.app.update(cx, |app, cx| {
            app.navigate(Route::Editor { path }, window, cx)
        });
    }

    /// Esc (`onWindowKey`): a drag of a bar to another speaker lane ends with the bar at its
    /// place (`onkeydown` of `Timeline.svelte`); else end the typing, then clear the selection
    /// (a text item, a line, a speaker), then back to the Library.
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .timeline
            .update(cx, |timeline, cx| timeline.cancel_move(window, cx))
        {
            return;
        }
        let state = self.state.read(cx);
        if state.clip().is_some() {
            if state.editing() {
                video_texts::end_typing(&self.state, cx);
                return;
            }
            if state.selection() != Selection::None {
                self.state
                    .update(cx, |state, cx| state.select(Selection::None, cx));
                return;
            }
            if state.chosen_speaker().is_some() {
                self.state
                    .update(cx, |state, cx| state.choose_speaker(None, cx));
                return;
            }
        }
        self.app
            .update(cx, |app, cx| app.navigate(Route::Library, window, cx));
    }

    /// Up and Down (`onWindowKey`): the line before or after in the list, also across speakers;
    /// with a filter, in the list of the filter.
    fn step_line(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(selected) = self.selected_line(cx) else {
            return;
        };
        let state = self.state.read(cx);
        let listed = filtered_lines(
            state.edits().and_then(|edits| edits.subtitles.as_ref()),
            state.line_filter(),
        );
        let Some(at) = listed.iter().position(|index| *index == selected) else {
            return;
        };
        let next = if down {
            listed.get(at + 1)
        } else {
            at.checked_sub(1).and_then(|at| listed.get(at))
        };
        if let Some(next) = next.copied() {
            select_line(&self.state, next, cx);
        }
    }

    /// N and Shift+N: the playhead to the next or the previous highlight.
    fn jump_mark(&mut self, next: bool, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let mut times: Vec<f64> = state
            .card()
            .and_then(|card| card.highlight.as_ref())
            .map(|highlight| {
                highlight
                    .marks
                    .iter()
                    .map(|mark| f64::from(mark.at_ms))
                    .collect()
            })
            .unwrap_or_default();
        times.sort_by(f64::total_cmp);
        let at = state.playhead_ms(cx);
        let found = if next {
            times.into_iter().find(|ms| *ms > at + 1.0)
        } else {
            times.into_iter().rev().find(|ms| *ms < at - 1.0)
        };
        if let Some(ms) = found {
            self.state.update(cx, |state, cx| state.seek(ms, cx));
        }
    }

    /// X and Delete with a selection (`removeTool`): the selected line, the selected text item,
    /// else the part at the playhead is removed or restored.
    fn remove_tool(&mut self, cx: &mut Context<Self>) {
        let selection = self.state.read(cx).selection();
        self.state.update(cx, |state, cx| match selection {
            Selection::Line(index) => {
                let next = state
                    .edits()
                    .and_then(|edits| fn8_view::subtitles::remove_line(edits, index));
                state.commit(next, None, cx);
                state.select(Selection::None, cx);
            }
            Selection::Text(index) => {
                let next = state.edits().and_then(|edits| remove_text(edits, index));
                state.commit(next, None, cx);
                state.select(Selection::None, cx);
            }
            Selection::None => {
                let next = state
                    .edits()
                    .and_then(|edits| toggle_remove(edits, state.playhead_ms(cx)));
                state.commit(next, None, cx);
            }
        });
    }

    /// Shift+1 to Shift+3: mute lane `index` or turn it on.
    fn mute_lane(&mut self, index: usize, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let Some(lane) = timeline::lanes_of(state).get(index).copied() else {
                return;
            };
            let next = state.edits().and_then(|edits| {
                let muted = match lane {
                    timeline::Lane::Mix => edits.mix_muted,
                    timeline::Lane::Track(id) => fn8_view::edits::track_mix(edits, id).muted,
                };
                timeline::set_lane(
                    edits,
                    lane,
                    GainPatch {
                        gain_db: None,
                        muted: Some(!muted),
                    },
                )
            });
            state.commit(next, None, cx);
        });
    }

    /// 1 to 7 (`onWindowKey`): in the tab `Subtitles`, the speaker of the selected line (only in
    /// the workspace); else 1 to 4 choose the target.
    fn digit(&mut self, digit: u8, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        if state.clip().is_none() {
            return;
        }
        if state.workspace() == Workspace::Subtitles {
            if state.in_workspace() {
                self.state.update(cx, |state, cx| {
                    state.order(EditorOrder::MoveLine(digit), cx)
                });
            }
        } else if (1..=4).contains(&digit) {
            self.state.update(cx, |state, cx| {
                state.order(EditorOrder::Target(usize::from(digit - 1)), cx);
            });
        }
    }

    /// U (`toggleTab`): the other tab of the right panel; the typing of a line ends. From
    /// `Export`, a clip with no subtitles also starts them ([`EditorOrder::StartSubtitles`],
    /// run by WP-GP8 with its own conditions).
    fn toggle_tab(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            if state.workspace() == Workspace::Subtitles {
                state.set_editing(false, cx);
                state.set_workspace(Workspace::Export, cx);
            } else {
                state.set_workspace(Workspace::Subtitles, cx);
                let none = state.edits().is_some_and(|edits| edits.subtitles.is_none());
                if none {
                    state.order(EditorOrder::StartSubtitles, cx);
                }
            }
        });
    }

    /// Delete with no selection (`remove`): the clip goes to the Recycle Bin, the Library
    /// opens, and the snackbar `Deleted` has `Undo` for 8 s.
    fn delete_clip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        delete_clip(&self.model, &self.app, &self.state, window, cx);
    }

    /// Run a key of the editor while no text field of the header takes the keys.
    fn key(&mut self, cx: &mut Context<Self>, run: impl FnOnce(&mut Self, &mut Context<Self>)) {
        if self.blocked(cx) || self.state.read(cx).clip().is_none() {
            return;
        }
        run(self, cx);
    }
}

/// Select subtitle line `index` (`selectLine`, spec section 18.9): the playhead moves to its
/// start when it is outside the line. A line that the filter of the list does not show sets
/// the filter to `All` (spec section 22.12 rule 5).
// CCR 12: a copy of `speakers::select_line` of WP-GP8; the integrator keeps 1 copy at the join.
pub fn select_line(state: &Entity<EditorState>, index: usize, cx: &mut App) {
    state.update(cx, |state, cx| {
        let Some(subtitles) = state.edits().and_then(|edits| edits.subtitles.as_ref()) else {
            return;
        };
        let Some(line) = subtitles.lines.get(index) else {
            return;
        };
        let (start, end) = (f64::from(line.start_ms), f64::from(line.end_ms));
        let shown = filtered_lines(Some(subtitles), state.line_filter()).contains(&index);
        if state.editing() && state.selection() != Selection::Line(index) {
            state.set_editing(false, cx);
        }
        state.select(Selection::Line(index), cx);
        state.choose_speaker(None, cx);
        if !shown {
            state.set_line_filter(LineFilter::All, cx);
        }
        let at = state.playhead_ms(cx);
        if at < start || at >= end {
            state.seek(start, cx);
        }
    });
}

/// Start the typing in the selected line (`typeLine(true)`): the tab `Subtitles` shows it.
pub fn type_line(state: &Entity<EditorState>, cx: &mut App) {
    state.update(cx, |state, cx| {
        if !matches!(state.selection(), Selection::Line(_)) {
            return;
        }
        state.set_workspace(Workspace::Subtitles, cx);
        state.set_editing(true, cx);
    });
}

/// `Favorite` (F, the menu `More`): the favorite mark of the original turns on or off.
fn set_favorite(model: &Entity<AppModel>, state: &Entity<EditorState>, cx: &mut App) {
    let Some(clip) = state.read(cx).clip().cloned() else {
        return;
    };
    let task = model
        .read(cx)
        .call(cx, move |app| app.set_favorite(&clip.path, !clip.favorite));
    update_card(model, state, task, cx);
}

/// The card that a call of the backend gives goes to the state; a failure shows `Failed`.
fn update_card(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    task: gpui::Task<fn8_ui::AppResult<LibraryClip>>,
    cx: &mut App,
) {
    let (model, state) = (model.downgrade(), state.downgrade());
    cx.spawn(async move |cx| match task.await {
        Ok(card) => {
            state
                .update(cx, |state, cx| state.update_card(card, cx))
                .ok();
        }
        Err(_) => {
            model
                .update(cx, |model, cx| {
                    model.show_snack(Snack::new(Some(IconName::Cross), "Failed"), cx);
                })
                .ok();
        }
    })
    .detach();
}

/// `Delete` (`remove`): the clip goes to the Recycle Bin, the Library opens, and the snackbar
/// `Deleted` has `Undo` for 8 s, which brings the clip back and opens it again.
fn delete_clip(
    model: &Entity<AppModel>,
    app: &Entity<AppView>,
    state: &Entity<EditorState>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(gone) = state.read(cx).clip().map(|clip| clip.path.clone()) else {
        return;
    };
    let delete = gone.clone();
    let task = model.read(cx).call(cx, move |app| app.delete_clip(&delete));
    let (model, app) = (model.clone(), app.clone());
    let window = window.window_handle();
    cx.spawn(async move |cx| {
        let deleted = task.await;
        cx.update(|cx| {
            if deleted.is_err() {
                model.update(cx, |model, cx| {
                    model.show_snack(Snack::new(Some(IconName::Cross), "Failed"), cx);
                });
                return;
            }
            let undo_model = model.clone();
            let undo_app = app.clone();
            let restore = gone.clone();
            let run: crate::model::SnackRun = std::rc::Rc::new(move |window, cx| {
                let restore = restore.clone();
                let task = undo_model.read(cx).call(cx, {
                    let restore = restore.clone();
                    move |app| app.undo_delete(&restore)
                });
                let app = undo_app.clone();
                let handle = window.window_handle();
                cx.spawn(async move |cx| {
                    if task.await.is_ok() {
                        handle
                            .update(cx, |_, window, cx| {
                                app.update(cx, |app, cx| {
                                    app.navigate(Route::Editor { path: restore }, window, cx);
                                });
                            })
                            .ok();
                    }
                })
                .detach();
            });
            // The Library opens only while the editor still shows the deleted clip: a reply
            // after a leave or after another clip opened moves no screen (the clip is gone, so
            // the snackbar with `Undo` still shows).
            let shown = app.read(cx).route() == &Route::Editor { path: gone.clone() };
            if shown {
                window
                    .update(cx, |_, window, cx| {
                        app.update(cx, |app, cx| app.navigate(Route::Library, window, cx));
                    })
                    .ok();
            }
            model.update(cx, |model, cx| {
                let mut snack = Snack::new(None, "Deleted");
                snack.undo = true;
                let mut action = SnackAction::new("Undo", run);
                action.hint = Some("Ctrl+Z".into());
                snack.action = Some(action);
                model.show_snack(snack, cx);
            });
        });
    })
    .detach();
}

/// The facts of the clip under the title: the game, the day and the time, the length and the
/// format (`.editor-meta`). `now_ms` and `offset_min` are the time now and the offset of the
/// local time ([`crate::model::local_now`]).
pub fn meta_text(clip: &ClipMeta, now_ms: i64, offset: i32) -> String {
    format!(
        "{} · {}, {} · {} · {}",
        clip.game,
        date_text(clip.created_unix_ms, now_ms, offset),
        time_of_day(clip.created_unix_ms, offset),
        duration(clip.duration_ms),
        format(clip.width, clip.height, clip.fps)
    )
}

impl Render for EditorView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let state = self.state.read(cx);
        let empty = self.missing || state.clip().is_none();
        let workspace = state.in_workspace();
        let export_tab = state.workspace() == Workspace::Export;
        let picture = state.picture_size();
        let aspect = state.clip().map_or(16.0 / 9.0, |clip| {
            clip.width.max(1) as f32 / clip.height.max(1) as f32
        });
        let root = screen_root(NAME, &self.focus)
            .flex()
            .flex_col()
            .on_action(cx.listener(|this, _: &Back, window, cx| {
                if !this.blocked(cx) {
                    this.back(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevClip, window, cx| {
                if !this.blocked(cx) && !this.state.read(cx).editing() {
                    this.step(Step::Prev, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextClip, window, cx| {
                if !this.blocked(cx) && !this.state.read(cx).editing() {
                    this.step(Step::Next, window, cx);
                }
            }));
        if empty {
            let library = self.app.clone();
            return root.child(
                div()
                    .id("editor-empty")
                    .flex()
                    .flex_1()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(size::SPACE_3))
                    .when(self.missing, |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(size::SPACE_2))
                                .text_color(c.text_secondary)
                                .child(Mark::new("no-clip-mark", MarkKind::Info))
                                .child(text("no-clip", "No clip")),
                        )
                        .child(
                            Button::new("no-clip-library", "Library").on_click(
                                move |_, window, cx| {
                                    library.update(cx, |app, cx| {
                                        app.navigate(Route::Library, window, cx);
                                    });
                                },
                            ),
                        )
                    }),
            );
        }
        let tab = if export_tab {
            self.parts.panel.clone()
        } else {
            self.parts.subtitles.clone()
        };
        let timeline = self.timeline.read(cx);
        let (picture_view, transport, tools) =
            (timeline.picture(), timeline.transport(), timeline.tools());
        let full = || StyleRefinement::default().size_full();
        // The cached parts with a fixed box: a frame of the player draws none of them.
        let row = |height: f32| {
            StyleRefinement::default()
                .flex_none()
                .w_full()
                .h(px(height))
        };
        let (measure_state, measure_model) = (self.state.clone(), self.model.clone());
        let player = div()
            .id("player")
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .border(px(size::LINE))
            .border_color(c.stroke)
            .bg(c.video_bg)
            .child(
                canvas(
                    move |bounds, window, cx| {
                        // The picture box: the video picture with no letterbox (spec section
                        // 13.4 rule 11).
                        let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                        let width = w.min(h * aspect).floor().max(0.0);
                        let size = gpui::size(px(width), px((width / aspect).floor()));
                        if measure_state.read(cx).picture_size() != size {
                            let state = measure_state.clone();
                            window.defer(cx, move |_, cx| {
                                state.update(cx, |state, cx| state.set_picture_size(size, cx));
                            });
                        }
                        // The player keeps 160 px (spec section 22.5 rule 6): an unfold that
                        // makes it lower folds the speaker lane that the user unfolded first.
                        let state = measure_state.read(cx);
                        if h < PLAYER_MIN_PX
                            && state.in_workspace()
                            && !state.lanes().unfolded_speakers.is_empty()
                        {
                            let mut lanes = state.lanes().clone();
                            lanes.unfolded_speakers.remove(0);
                            let (state, model) = (measure_state.clone(), measure_model.clone());
                            window.defer(cx, move |_, cx| {
                                timeline::set_layout(&model, &state, lanes, cx);
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                // The picture box takes no room in the layout: the player row gets the height
                // that the transport, the tools and the timeline leave.
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .id("picture")
                            .relative()
                            .flex_none()
                            .w(picture.width)
                            .h(picture.height)
                            .child(picture_view.cached(full()))
                            .child(
                                self.parts
                                    .video_texts
                                    .clone()
                                    .cached(full().absolute().top_0().left_0()),
                            )
                            .child(
                                self.parts
                                    .video_subs
                                    .clone()
                                    .cached(full().absolute().top_0().left_0()),
                            )
                            .child(picture_area()),
                    ),
            );
        let main = div()
            .id("editor-main")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap(px(size::SPACE_2))
            .px(px(size::SPACE_4))
            .py(px(size::SPACE_3))
            .child(player)
            .child(transport)
            .child(
                if workspace {
                    self.parts.speakers.clone()
                } else {
                    tools
                }
                .cached(row(size::CONTROL_HEIGHT)),
            )
            .child(self.parts.timeline.clone());
        let panel = div()
            .id("editor-panel")
            .role(Role::Complementary)
            .aria_label(if export_tab { "Export" } else { "Subtitles" })
            .flex()
            .flex_col()
            .flex_none()
            .w(px(size::PANEL_WIDTH))
            .min_h_0()
            .border_l(px(size::LINE))
            .border_color(c.stroke)
            .bg(c.surface)
            .child(AnyView::from(self.tabs.clone()).cached(row(size::CONTROL_HEIGHT)))
            .child(
                // `.panel`: 12 px above and below the tab and 16 px at each side; the tabs sit
                // in the padding above (`margin` of `.panel-tabs`).
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .px(px(size::SPACE_4))
                    .py(px(size::SPACE_3))
                    .child(
                        div()
                            .id("panel-content")
                            .debug_selector(|| "panel-content".into())
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .child(tab.cached(full())),
                    ),
            );
        with_keys(root, cx)
            .child(AnyView::from(self.header.clone()).cached(row(size::TOOLBAR_HEIGHT)))
            .child(div().flex().flex_1().min_h_0().child(main).child(panel))
    }
}

/// The keys of the editor, bound on its root.
fn with_keys(
    root: gpui::Stateful<gpui::Div>,
    cx: &mut Context<EditorView>,
) -> gpui::Stateful<gpui::Div> {
    root.on_action(cx.listener(|this, _: &TogglePlay, _, cx| {
        this.key(cx, |this, cx| {
            this.timeline
                .update(cx, |timeline, cx| timeline.toggle_play(cx));
        });
    }))
    .on_action(
        cx.listener(|this, _: &SeekBack, _, cx| this.key(cx, |this, cx| this.seek_by(-1000.0, cx))),
    )
    .on_action(
        cx.listener(|this, _: &SeekForward, _, cx| {
            this.key(cx, |this, cx| this.seek_by(1000.0, cx))
        }),
    )
    .on_action(cx.listener(|this, _: &FrameBack, _, cx| {
        this.key(cx, |this, cx| {
            let frame = this.frame(cx);
            this.seek_by(-frame, cx);
        });
    }))
    .on_action(cx.listener(|this, _: &FrameForward, _, cx| {
        this.key(cx, |this, cx| {
            let frame = this.frame(cx);
            this.seek_by(frame, cx);
        });
    }))
    .on_action(cx.listener(|this, _: &MarkIn, _, cx| {
        this.key(cx, |this, cx| {
            this.state.update(cx, |state, cx| {
                let Some(edits) = state.edits() else {
                    return;
                };
                let end = f64::from(edits.end_ms);
                let start = (state.playhead_ms(cx) + 0.5).floor().min(end - 1000.0);
                let next = fn8_view::edits::set_handles(edits, start, end);
                state.commit(next, Some("handles"), cx);
            });
        });
    }))
    .on_action(cx.listener(|this, _: &MarkOut, _, cx| {
        this.key(cx, |this, cx| {
            this.state.update(cx, |state, cx| {
                let Some(edits) = state.edits() else {
                    return;
                };
                let start = f64::from(edits.start_ms);
                let end = (state.playhead_ms(cx) + 0.5).floor().max(start + 1000.0);
                let next = fn8_view::edits::set_handles(edits, start, end);
                state.commit(next, Some("handles"), cx);
            });
        });
    }))
    .on_action(cx.listener(|this, _: &SplitAt, _, cx| {
        this.key(cx, |this, cx| this.at_playhead(cx, split_or_join));
    }))
    .on_action(
        cx.listener(|this, _: &RemoveTool, _, cx| this.key(cx, |this, cx| this.remove_tool(cx))),
    )
    .on_action(cx.listener(|this, _: &SpeedDown, _, cx| {
        this.key(cx, |this, cx| {
            this.at_playhead(cx, |e, ms, _| step_speed(e, ms, -1))
        });
    }))
    .on_action(cx.listener(|this, _: &SpeedUp, _, cx| {
        this.key(cx, |this, cx| {
            this.at_playhead(cx, |e, ms, _| step_speed(e, ms, 1))
        });
    }))
    .on_action(cx.listener(|this, _: &ToggleCrop, _, cx| {
        this.key(cx, |this, cx| {
            let on = this
                .state
                .read(cx)
                .edits()
                .is_some_and(|edits| edits.crop_9x16.is_none());
            timeline::crop_on(&this.state, on, cx);
        });
    }))
    .on_action(cx.listener(|this, _: &AddText, window, cx| {
        if this.blocked(cx) || this.state.read(cx).clip().is_none() {
            return;
        }
        video_texts::add_text(&this.state, window, cx);
    }))
    .on_action(
        cx.listener(|this, _: &ToggleTab, _, cx| this.key(cx, |this, cx| this.toggle_tab(cx))),
    )
    .on_action(
        cx.listener(|this, _: &LineUp, _, cx| this.key(cx, |this, cx| this.step_line(false, cx))),
    )
    .on_action(
        cx.listener(|this, _: &LineDown, _, cx| this.key(cx, |this, cx| this.step_line(true, cx))),
    )
    .on_action(cx.listener(|this, _: &EditLine, _, cx| {
        this.key(cx, |this, cx| type_line(&this.state, cx));
    }))
    .on_action(cx.listener(|this, _: &SplitLine, _, cx| {
        this.key(cx, |this, cx| {
            if this.selected_line(cx).is_some() {
                this.state
                    .update(cx, |state, cx| state.order(EditorOrder::SplitLine, cx));
            }
        });
    }))
    .on_action(cx.listener(|this, _: &JoinLine, _, cx| {
        this.key(cx, |this, cx| {
            if this.selected_line(cx).is_some() {
                this.state
                    .update(cx, |state, cx| state.order(EditorOrder::JoinLine, cx));
            }
        });
    }))
    .on_action(
        cx.listener(|this, _: &MuteLane1, _, cx| this.key(cx, |this, cx| this.mute_lane(0, cx))),
    )
    .on_action(
        cx.listener(|this, _: &MuteLane2, _, cx| this.key(cx, |this, cx| this.mute_lane(1, cx))),
    )
    .on_action(
        cx.listener(|this, _: &MuteLane3, _, cx| this.key(cx, |this, cx| this.mute_lane(2, cx))),
    )
    .on_action(cx.listener(|this, _: &MutePlayer, _, cx| {
        this.key(cx, |this, cx| {
            this.timeline
                .update(cx, |timeline, cx| timeline.toggle_mute(cx));
        });
    }))
    .on_action(
        cx.listener(|this, _: &NextMark, _, cx| this.key(cx, |this, cx| this.jump_mark(true, cx))),
    )
    .on_action(
        cx.listener(|this, _: &PrevMark, _, cx| this.key(cx, |this, cx| this.jump_mark(false, cx))),
    )
    .on_action(cx.listener(|this, _: &Keep, _, cx| {
        this.key(cx, |this, cx| {
            if this.state.read(cx).card().is_some_and(listed) {
                this.state
                    .update(cx, |state, cx| state.order(EditorOrder::Keep, cx));
            }
        });
    }))
    .on_action(cx.listener(|this, _: &Undo, _, cx| {
        this.key(cx, |this, cx| {
            this.state.update(cx, |state, cx| {
                state.undo(cx);
            });
        });
    }))
    .on_action(cx.listener(|this, _: &Redo, _, cx| {
        this.key(cx, |this, cx| {
            this.state.update(cx, |state, cx| {
                state.redo(cx);
            });
        });
    }))
    .on_action(cx.listener(|this, _: &Digit1, _, cx| this.key(cx, |this, cx| this.digit(1, cx))))
    .on_action(cx.listener(|this, _: &Digit2, _, cx| this.key(cx, |this, cx| this.digit(2, cx))))
    .on_action(cx.listener(|this, _: &Digit3, _, cx| this.key(cx, |this, cx| this.digit(3, cx))))
    .on_action(cx.listener(|this, _: &Digit4, _, cx| this.key(cx, |this, cx| this.digit(4, cx))))
    .on_action(cx.listener(|this, _: &Digit5, _, cx| this.key(cx, |this, cx| this.digit(5, cx))))
    .on_action(cx.listener(|this, _: &Digit6, _, cx| this.key(cx, |this, cx| this.digit(6, cx))))
    .on_action(cx.listener(|this, _: &Digit7, _, cx| this.key(cx, |this, cx| this.digit(7, cx))))
    .on_action(cx.listener(|this, _: &Save, _, cx| {
        this.key(cx, |this, cx| {
            this.state
                .update(cx, |state, cx| state.order(EditorOrder::Save, cx))
        });
    }))
    .on_action(cx.listener(|this, _: &SaveAsNew, _, cx| {
        this.key(cx, |this, cx| {
            this.state
                .update(cx, |state, cx| state.order(EditorOrder::SaveAsNew, cx));
        });
    }))
    .on_action(cx.listener(|this, _: &Copy, _, cx| {
        this.key(cx, |this, cx| {
            this.state
                .update(cx, |state, cx| state.order(EditorOrder::Copy, cx))
        });
    }))
    .on_action(cx.listener(|this, _: &Favorite, _, cx| {
        this.key(cx, |this, cx| set_favorite(&this.model, &this.state, cx));
    }))
    .on_action(cx.listener(|this, _: &Rename, window, cx| {
        if this.blocked(cx) || this.state.read(cx).clip().is_none() {
            return;
        }
        this.header
            .update(cx, |header, cx| header.start_rename(window, cx));
    }))
    .on_action(cx.listener(|this, _: &Delete, window, cx| {
        if this.blocked(cx) || this.state.read(cx).clip().is_none() {
            return;
        }
        if this.state.read(cx).selection() == Selection::None {
            this.delete_clip(window, cx);
        } else {
            this.remove_tool(cx);
        }
    }))
    .on_action(cx.listener(|this, _: &HideSpeaker, _, cx| {
        this.key(cx, |this, cx| {
            if this.state.read(cx).in_workspace() {
                this.state.update(cx, |state, cx| {
                    state.order(EditorOrder::HideSpeaker { only: false }, cx);
                });
            }
        });
    }))
    .on_action(cx.listener(|this, _: &ShowOnly, _, cx| {
        this.key(cx, |this, cx| {
            if this.state.read(cx).in_workspace() {
                this.state.update(cx, |state, cx| {
                    state.order(EditorOrder::HideSpeaker { only: true }, cx);
                });
            }
        });
    }))
}

// ---------- The header ----------

/// The header of the editor (`.editor-header`): Library, Prev, Next, the title with its rename,
/// the facts, the tag of a highlight, the size badge, the slot `save` (`Keep`, `Copy`) and the
/// menu `More`. It draws again only when the clip, its card or the order of the Library
/// changes.
pub struct HeaderView {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    state: Entity<EditorState>,
    /// The editor, for Prev and Next: they end the typing as the keys do (`stepClip`).
    editor: gpui::WeakEntity<EditorView>,
    save: AnyView,
    input: Entity<TextInput>,
    renaming: bool,
    title_focus: Option<FocusHandle>,
    /// The draws of the header so far: a frame of the player draws none.
    renders: u64,
    _subscriptions: Vec<Subscription>,
}

impl HeaderView {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        state: Entity<EditorState>,
        save: AnyView,
        editor: gpui::WeakEntity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new("Clip title", cx);
            input.set_max_chars(MAX_TITLE);
            // CCR 2: the editor title needs the heading look of the kit (28 px, the subtitle
            // type, at most 60 % wide); the bare look in a frame of 28 px is the nearest.
            input.set_look(InputLook::Bare(16.0), cx);
            input
        });
        let subscriptions = vec![
            cx.subscribe(&state, |_, _, event, cx| {
                if matches!(
                    event,
                    EditorEvent::Clip | EditorEvent::Card | EditorEvent::Moved { .. }
                ) {
                    cx.notify();
                }
            }),
            AppModel::observe(&model, PartKind::Library, cx, |_, cx| cx.notify()),
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                TextInputEvent::Submitted(_) => this.finish_rename(true, true, window, cx),
                TextInputEvent::Cancelled => this.finish_rename(false, true, window, cx),
                TextInputEvent::Blurred(_) => this.finish_rename(true, false, window, cx),
                TextInputEvent::Changed(_) => {}
            }),
        ];
        Self {
            model,
            app,
            state,
            editor,
            save,
            input,
            renaming: false,
            title_focus: None,
            renders: 0,
            _subscriptions: subscriptions,
        }
    }

    /// The draws of the header so far.
    pub fn draws(&self) -> u64 {
        self.renders
    }

    /// The user types the title now.
    pub fn renaming(&self) -> bool {
        self.renaming
    }

    /// F2 and a click on the title (`renaming = true`): the field has the title, selected.
    pub fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(clip) = self.state.read(cx).clip().cloned() else {
            return;
        };
        if self.renaming {
            return;
        }
        self.renaming = true;
        self.input.update(cx, |input, cx| {
            input.set_placeholder(clip.game.clone());
            input.set_text(clip.title.clone().unwrap_or_default(), cx);
            input.select_all(cx);
        });
        let focus = self.input.focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// The end of the rename (`finishRename`): `save` stores a new title (an empty title is
    /// none); `refocus` gives the title the focus again.
    pub fn finish_rename(
        &mut self,
        save: bool,
        refocus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.renaming {
            return;
        }
        self.renaming = false;
        cx.notify();
        let Some(clip) = self.state.read(cx).clip().cloned() else {
            return;
        };
        let typed = self.input.read(cx).text().trim().to_owned();
        let title = (!typed.is_empty()).then_some(typed);
        if save && title != clip.title {
            let task = self
                .model
                .read(cx)
                .call(cx, move |app| app.set_title(&clip.path, title));
            update_card(&self.model, &self.state, task, cx);
        }
        if refocus && let Some(focus) = self.title_focus.clone() {
            window.focus(&focus, cx);
        }
    }
}

impl Render for HeaderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let c = theme(cx).colors;
        let state = self.state.read(cx);
        let header = div()
            .id("editor-header")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .w_full()
            .h(px(size::TOOLBAR_HEIGHT))
            .px(px(size::SPACE_4))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .whitespace_nowrap();
        let (Some(clip), card) = (state.clip().cloned(), state.card().cloned()) else {
            return header;
        };
        let library = self.model.read(cx).library(cx);
        let prev = neighbor_path(&library.editor_order, library.editor_index, Step::Prev).is_some();
        let next = neighbor_path(&library.editor_order, library.editor_index, Step::Next).is_some();
        let (now_ms, offset) = crate::model::local_now();
        let shown_title: SharedString = clip
            .title
            .clone()
            .unwrap_or_else(|| clip.game.clone())
            .into();
        let back_app = self.app.clone();
        let (prev_editor, next_editor) = (self.editor.clone(), self.editor.clone());
        let heading = if self.renaming {
            div()
                .flex()
                .items_center()
                .flex_none()
                .max_w(gpui::relative(0.6))
                .h(px(size::CONTROL_HEIGHT))
                .type_style(font::SUBTITLE)
                .child(self.input.clone())
                .into_any_element()
        } else {
            let id = ElementId::Name("editor-title".into());
            let focus = use_focus(&id, window, cx);
            self.title_focus = Some(focus.clone());
            let ring = focus_ring(&focus, 0.0, crate::kit::Look::Rest, window, cx);
            let entity = cx.entity().downgrade();
            let focused = focus.is_focused(window) && window.last_input_was_keyboard();
            // CCR 3: a button with the look of a heading (`.editor-title-btn`) is not in the
            // kit; this is the local control until the kit has one.
            div()
                .id(id)
                .debug_selector(|| "editor-title".into())
                .role(Role::Button)
                .aria_label(SharedString::from(format!("Rename {shown_title}")))
                .track_focus(&focus.tab_stop(true))
                .key_context(crate::kit::PRESS)
                .relative()
                .flex_none()
                .max_w(gpui::relative(0.6))
                .overflow_hidden()
                .type_style(font::SUBTITLE)
                .cursor_pointer()
                .when(focused, |el| el.underline())
                .hover(|style| style.underline())
                .tooltip(|_, cx| crate::kit::tip_view("Rename (F2)".into(), cx))
                .on_click(move |_, window, cx| {
                    entity
                        .update(cx, |header, cx| header.start_rename(window, cx))
                        .ok();
                })
                .on_key_down({
                    let entity = cx.entity().downgrade();
                    move |event, window, cx| {
                        if matches!(crate::kit::key(event), Some("enter" | "space")) {
                            cx.stop_propagation();
                            entity
                                .update(cx, |header, cx| header.start_rename(window, cx))
                                .ok();
                        }
                    }
                })
                .child(data("editor-title-text", shown_title.clone()))
                .children(ring)
                .into_any_element()
        };
        let badge = match card.as_ref().filter(|card| card.edited.is_some()) {
            Some(card) => {
                let badge =
                    crate::model::SnackBadge::of(card.meta.bytes, card.meta.limit_bytes, true);
                SizeBadge::new("editor-size", badge.text, badge.over)
                    .edited(true)
                    .title(format!("Edited version. Original: {} MB.", mb(clip.bytes)))
            }
            None => {
                let badge = crate::model::SnackBadge::of(clip.bytes, clip.limit_bytes, false);
                SizeBadge::new("editor-size", badge.text, badge.over)
            }
        };
        let tag = card.as_ref().and_then(fn8_view::highlights::card_label);
        let favorite_word = if clip.favorite {
            "Unfavorite"
        } else {
            "Favorite"
        };
        let (fav_model, fav_state) = (self.model.clone(), self.state.clone());
        let rename = cx.entity().downgrade();
        let (folder_model, folder_path) = (self.model.clone(), clip.path.clone());
        let reset_state = self.state.clone();
        let (delete_model, delete_app, delete_state) =
            (self.model.clone(), self.app.clone(), self.state.clone());
        let items = vec![
            Some(
                MenuItem::new(favorite_word, move |_, cx| {
                    set_favorite(&fav_model, &fav_state, cx)
                })
                .hint("F"),
            ),
            Some(
                MenuItem::new("Rename", move |window, cx| {
                    rename
                        .update(cx, |header, cx| header.start_rename(window, cx))
                        .ok();
                })
                .hint("F2"),
            ),
            Some(MenuItem::new("Folder", move |_, cx| {
                let folder = folder_path.clone();
                folder_model.update(cx, |model, cx| model.open_folder(folder, cx));
            })),
            Some(MenuItem::new("Reset edits", move |_, cx| {
                reset_state.update(cx, |state, cx| {
                    let next = state
                        .clip()
                        .map(|clip| new_edits(clip.duration_ms, &state.tracks()));
                    state.commit(next, None, cx);
                });
            })),
            None,
            Some(
                MenuItem::new("Delete", move |window, cx| {
                    delete_clip(&delete_model, &delete_app, &delete_state, window, cx);
                })
                .hint("Del"),
            ),
        ];
        header
            .child(
                IconButton::new("editor-back", IconName::Back, "Library")
                    .title("Library (Esc)")
                    .on_click(move |_, window, cx| {
                        back_app.update(cx, |app, cx| app.navigate(Route::Library, window, cx));
                    }),
            )
            .child(
                Button::new("editor-prev", "Prev")
                    .hint("PgUp")
                    .title("Previous clip (PageUp)")
                    .disabled(!prev)
                    .on_click(move |_, window, cx| {
                        prev_editor
                            .update(cx, |editor, cx| editor.step(Step::Prev, window, cx))
                            .ok();
                    }),
            )
            .child(
                Button::new("editor-next", "Next")
                    .hint("PgDn")
                    .title("Next clip (PageDown)")
                    .disabled(!next)
                    .on_click(move |_, window, cx| {
                        next_editor
                            .update(cx, |editor, cx| editor.step(Step::Next, window, cx))
                            .ok();
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_baseline()
                    .gap(px(size::SPACE_3))
                    .min_w_0()
                    .mx(px(size::SPACE_2))
                    .child(heading)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION)
                            .child(data("editor-meta", meta_text(&clip, now_ms, offset))),
                    ),
            )
            .children(tag.map(|tag| KindTag::new("editor-tag", tag)))
            .child(badge)
            .child(self.save.clone())
            .child(MenuButton::new("editor-more", "More", items).end())
    }
}

// ---------- The tabs of the right panel ----------

/// The 2 tabs of the right panel (`.panel-tabs`, `Editor.svelte` lines 2064 to 2066): `Export`
/// and `Subtitles`, 28 px high with no count, in the group `Panel`. Each tab is a button with
/// its own Tab stop and the tip of its key; Left and Right reach the screen (they seek).
pub struct TabsView {
    state: Entity<EditorState>,
    _subscription: Subscription,
}

impl TabsView {
    fn new(state: Entity<EditorState>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(&state, |_, _, event, cx| {
            if matches!(event, EditorEvent::Workspace | EditorEvent::Clip) {
                cx.notify();
            }
        });
        Self {
            state,
            _subscription: subscription,
        }
    }
}

impl Render for TabsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let workspace = self.state.read(cx).workspace();
        // CCR 8: the kit has no panel tabs (28 px, no count, the group name `Panel`, a tip for
        // each tab); this is the local control until the kit has one.
        let tabs = [
            (Workspace::Export, "Export", "Export (U)"),
            (Workspace::Subtitles, "Subtitles", "Subtitles (U)"),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (tab, name, tip))| {
            let id = ElementId::Name(format!("panel-tabs-tab-{index}").into());
            let selector = id.to_string();
            let focus = use_focus(&id, window, cx);
            let ring = focus_ring(&focus, 0.0, crate::kit::Look::Rest, window, cx);
            let selected = tab == workspace;
            let (click_state, key_state) = (self.state.clone(), self.state.clone());
            div()
                .id(id)
                .debug_selector(move || selector)
                .role(Role::Tab)
                .aria_label(name)
                .aria_selected(selected)
                .track_focus(&focus.tab_stop(true))
                .key_context(crate::kit::PRESS)
                .relative()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .min_w_0()
                .when(index > 0, |el| el.border_l(px(size::LINE)))
                .border_color(c.stroke)
                .type_style(font::BODY)
                .whitespace_nowrap()
                .cursor_pointer()
                .when(!selected, |el| {
                    el.text_color(c.text_secondary)
                        .hover(|s| s.bg(c.surface_hover).text_color(c.text))
                })
                .when(selected, |el| {
                    el.text_color(c.text).font_weight(gpui::FontWeight::BOLD)
                })
                .tooltip(move |_, cx| crate::kit::tip_view(tip.into(), cx))
                .on_click(move |_, _, cx| {
                    click_state.update(cx, |state, cx| state.set_workspace(tab, cx));
                })
                .on_key_down(move |event, _, cx| {
                    if matches!(crate::kit::key(event), Some("enter" | "space")) {
                        cx.stop_propagation();
                        key_state.update(cx, |state, cx| state.set_workspace(tab, cx));
                    }
                })
                .child(text(
                    ElementId::Name(format!("panel-tabs-name-{index}").into()),
                    name,
                ))
                .child(
                    // The line under the selected tab, in the text color.
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(size::LINE_STRONG))
                        .when(selected, |el| el.bg(c.text)),
                )
                .children(ring)
        });
        div()
            .id("panel-tabs")
            .role(Role::TabList)
            .aria_label("Panel")
            .flex()
            .flex_none()
            .w_full()
            .h(px(size::CONTROL_HEIGHT))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .children(tabs)
    }
}
