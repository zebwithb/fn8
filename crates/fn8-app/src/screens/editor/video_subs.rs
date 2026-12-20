//! The part of the editor over the video for the subtitles (`VideoSubs.svelte`): the lines at
//! the playhead in their style, the font of [`EditorState::preview_font`], a click that selects
//! a line, a double click that types it, and the drag of the position.
//!
//! Slot of WP-GP8: until that package fills it, the part draws nothing. WP-GP6 draws it over
//! the picture box, in the size of [`EditorState::picture_size`], above the text items
//! ([`super::video_texts`]). It reads and changes the shared state of the editor only through
//! [`EditorState`]; it observes the playhead ([`EditorState::playhead`]) to draw the lines of
//! the current time.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorPart, EditorState};
use crate::model::AppModel;
use crate::shell::AppView;

/// The part of the editor over the video for the subtitles.
pub struct VideoSubsPart {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    _state: Entity<EditorState>,
}

impl EditorPart for VideoSubsPart {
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

impl Render for VideoSubsPart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
