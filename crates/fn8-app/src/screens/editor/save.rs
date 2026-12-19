//! The part of the editor at the end of the header: `Keep` of a clip of the list Highlights and
//! `Copy` with what it gives (the original, the edited version, or a Save with a copy; spec
//! sections 16.5 and 20.7). It shares the versions of the clip with the tab `Export`
//! ([`super::panel`]) through [`EditorState::versions`].
//!
//! Slot of WP-GP7: until that package fills it, the part draws nothing. It reads and changes the
//! shared state of the editor only through [`EditorState`].

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorPart, EditorState};
use crate::model::AppModel;
use crate::shell::AppView;

/// The part of the editor for `Keep` and `Copy` at the end of the header.
pub struct SavePart {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    _state: Entity<EditorState>,
}

impl EditorPart for SavePart {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        state: Entity<EditorState>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _model: model,
            _app: app,
            _state: state,
        }
    }
}

impl Render for SavePart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
