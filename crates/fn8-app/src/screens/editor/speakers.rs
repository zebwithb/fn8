//! The part of the editor for the tools row `Line` of the workspace `Subtitles` (spec section
//! 22.7): the actions of the selected line and 1 cell for each speaker.
//!
//! Slot of WP-GP8: until that package fills it, the part draws nothing. It reads and changes the
//! shared state of the editor only through [`EditorState`].

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorPart, EditorState};
use crate::model::AppModel;
use crate::shell::AppView;

/// The part of the editor for the tools row `Line` of the workspace `Subtitles`.
pub struct SpeakersPart {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    _state: Entity<EditorState>,
}

impl EditorPart for SpeakersPart {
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

impl Render for SpeakersPart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
