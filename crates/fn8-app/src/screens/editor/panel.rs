//! The part of the editor for the tab `Export` of the right panel: the targets and their
//! predicted sizes, the fields of Custom, Smooth, the info bars, and the buttons Save, Save as
//! new, Quick cut and Original (spec sections 15 and 16). It shares the versions of the clip
//! with the Copy of the header ([`super::save`]) through [`EditorState::versions`].
//!
//! Slot of WP-GP7: until that package fills it, the part draws nothing. It reads and changes the
//! shared state of the editor only through [`EditorState`].

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorPart, EditorState};
use crate::model::AppModel;
use crate::shell::AppView;

/// The part of the editor for the tab `Export` of the right panel.
pub struct PanelPart {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    _state: Entity<EditorState>,
}

impl EditorPart for PanelPart {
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

impl Render for PanelPart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
