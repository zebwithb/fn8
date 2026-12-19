//! The part of the editor for the tab `Subtitles` of the right panel (`SubtitlesPanel.svelte`):
//! the state of the job and of the model, the list of the lines and its filter, the typing of a
//! line, the style with the font list and the color wheel, and the current speaker with its
//! name, its `More` menu and the voice split.
//!
//! Slot of WP-GP8: until that package fills it, the part draws nothing. It reads and changes the
//! shared state of the editor only through [`EditorState`].

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorPart, EditorState};
use crate::model::AppModel;
use crate::shell::AppView;

/// The part of the editor for the tab `Subtitles` of the right panel.
pub struct SubtitlesPart {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    _state: Entity<EditorState>,
}

impl EditorPart for SubtitlesPart {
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

impl Render for SubtitlesPart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
