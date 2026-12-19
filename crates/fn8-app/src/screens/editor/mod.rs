//! The editor of 1 clip (`Editor.svelte`, `design/v2/spec.md` sections 5, 18 and 24). The
//! screen holds the shared state of the editor ([`EditorState`]) and its parts, each a view in
//! its own file: the player and the timeline ([`timeline`], WP-GP6), the export panel
//! ([`panel`], WP-GP7), the save of a version ([`save`], WP-GP7), the subtitles
//! ([`subtitles`], WP-GP8) and the speakers ([`speakers`], WP-GP8). The layout of this file
//! belongs to WP-GP6; a part package fills only its own files and changes the shared state only
//! through the methods of [`EditorState`] ([`state`]).

pub mod panel;
pub mod save;
pub mod speakers;
pub mod state;
pub mod subtitles;
pub mod timeline;

pub use state::{EditorEvent, EditorState, Lanes, Selection, Workspace};

// The clip player of WP-GP6 (`fn8-player`): a dependency of the crate already, so the package
// needs no change of `Cargo.toml`.
use fn8_player as _;
use fn8_view::editor_keys::EDITOR_KEYS;
use gpui::{
    AnyView, AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement as _,
    Render, Styled as _, Window,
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

/// The editor screen.
pub struct EditorView {
    model: Entity<AppModel>,
    focus: FocusHandle,
    state: Entity<EditorState>,
    parts: Vec<AnyView>,
}

impl Screen for EditorView {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|_| EditorState::new(model.clone()));
        let parts = vec![
            part::<timeline::TimelinePart>(&model, &app, &state, window, cx),
            part::<panel::PanelPart>(&model, &app, &state, window, cx),
            part::<save::SavePart>(&model, &app, &state, window, cx),
            part::<subtitles::SubtitlesPart>(&model, &app, &state, window, cx),
            part::<speakers::SpeakersPart>(&model, &app, &state, window, cx),
        ];
        Self {
            model,
            focus,
            state,
            parts,
        }
    }

    fn open(&mut self, route: &Route, _window: &mut Window, cx: &mut Context<Self>) {
        let Route::Editor { path } = route else {
            return;
        };
        if self.state.read(cx).path() == Some(path) || path.as_os_str().is_empty() {
            return;
        }
        let path = path.clone();
        self.state
            .update(cx, |state, cx| state.open(path.clone(), cx));
        // The facts of the clip, then its stored edits.
        let task = self.model.read(cx).call(cx, move |app| {
            (app.get_clip(&path), app.get_clip_edits(&path))
        });
        let state = self.state.clone();
        let model = self.model.clone();
        cx.spawn(async move |_, cx| {
            let (clip, edits) = task.await;
            state.update(cx, |state, cx| {
                if let Ok(Some(clip)) = clip {
                    state.set_clip(clip.meta, cx);
                }
                match edits {
                    Ok(edits) => state.set_loaded(edits, cx),
                    Err(error) => model.update(cx, |model, cx| model.fail(&error, cx)),
                }
            });
        })
        .detach();
    }

    fn left(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        // The player stops when the user leaves the editor.
        self.state
            .update(cx, |state, cx| state.set_playing(false, cx));
    }
}

impl EditorView {
    /// The shared state of the editor.
    pub fn state(&self) -> &Entity<EditorState> {
        &self.state
    }
}

impl Render for EditorView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        screen_root("Editor", &self.focus)
            .flex()
            .flex_col()
            .child(super::slot_title("editor", "Editor", cx))
            .children(self.parts.iter().cloned())
    }
}
