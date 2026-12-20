//! The part of the editor over the video for the edits on the picture (`Editor.svelte`, the
//! picture box): the crop frame with its shades, and the text item at the playhead with its
//! drag, its typing and its tools (`S`, `M`, `L`, `Remove text`).
//!
//! Slot of WP-GP6: until that package fills it, the part draws nothing. WP-GP6 draws it over
//! the picture box, in the size of [`EditorState::picture_size`], below the subtitles
//! ([`super::video_subs`]). It reads and changes the shared state of the editor only through
//! [`EditorState`].

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorPart, EditorState};
use crate::model::AppModel;
use crate::shell::AppView;

/// The part of the editor over the video for the crop frame and the text items.
pub struct VideoTextsPart {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    _state: Entity<EditorState>,
}

impl EditorPart for VideoTextsPart {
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

impl Render for VideoTextsPart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
