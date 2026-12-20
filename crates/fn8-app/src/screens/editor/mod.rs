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

// The clip player of WP-GP6 (`fn8-player`): a dependency of the crate already, so the package
// needs no change of `Cargo.toml`.
use fn8_player as _;
use fn8_ui::LibraryClip;
use fn8_view::editor_keys::EDITOR_KEYS;
use gpui::{
    AnyView, AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement as _,
    Render, Styled as _, Subscription, Window,
};

use crate::model::AppModel;
use crate::shell::{AppView, Route, Screen, ScreenEntry, ScreenId, screen_root};

/// The entry of the editor in [`crate::shell::SCREENS`]: no tab.
pub const ENTRY: ScreenEntry =
    ScreenEntry::of::<EditorView>(ScreenId::Editor, None, None, "Editor", &EDITOR_KEYS);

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
        let parts = EditorParts {
            timeline: part::<timeline::TimelinePart>(&model, &app, &state, window, cx),
            video_texts: part::<video_texts::VideoTextsPart>(&model, &app, &state, window, cx),
            video_subs: part::<video_subs::VideoSubsPart>(&model, &app, &state, window, cx),
            save: part::<save::SavePart>(&model, &app, &state, window, cx),
            panel: part::<panel::PanelPart>(&model, &app, &state, window, cx),
            subtitles: part::<subtitles::SubtitlesPart>(&model, &app, &state, window, cx),
            speakers: part::<speakers::SpeakersPart>(&model, &app, &state, window, cx),
        };
        // The layout follows the open tab and the workspace; a kept clip moves the hold, the
        // clip of the shell and the route.
        let subscription = cx.subscribe(&state, |this, _, event, cx| match event {
            EditorEvent::Workspace | EditorEvent::Loaded | EditorEvent::Edits => cx.notify(),
            EditorEvent::Moved { from } => this.moved(from, cx),
            _ => {}
        });
        Self {
            model,
            app,
            focus,
            state,
            parts,
            missing: false,
            shown: false,
            held: None,
            opens: 0,
            _subscription: subscription,
        }
    }

    fn open(&mut self, route: &Route, _window: &mut Window, cx: &mut Context<Self>) {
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
        // Each open reads the clip again, also the clip that was open last (Svelte builds a
        // new editor at each open): a rename, `Original` or a delete in the Library shows.
        self.shown = true;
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

    fn left(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        // The player stops, the edits are stored now, and the hold ends.
        self.shown = false;
        self.model
            .update(cx, |model, _| model.set_editor_clip(None));
        self.state.update(cx, |state, cx| {
            state.set_playing(false, cx);
            state.flush(cx).detach();
        });
        self.release(cx);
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
        let open =
            open_id == self.opens && self.state.read(cx).path().map(PathBuf::as_path) == Some(path);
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
}

impl Render for EditorView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let tab = if state.workspace() == Workspace::Export {
            self.parts.panel.clone()
        } else {
            self.parts.subtitles.clone()
        };
        let parts = &self.parts;
        screen_root("Editor", &self.focus)
            .flex()
            .flex_col()
            .child(super::slot_title("editor", "Editor", cx))
            .child(parts.save.clone())
            .child(parts.timeline.clone())
            .child(parts.video_texts.clone())
            .child(parts.video_subs.clone())
            .children(state.in_workspace().then(|| parts.speakers.clone()))
            .child(tab)
    }
}
