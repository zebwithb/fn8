//! The part of the editor for the player of WP-GP1 and the parts under it: the picture (the
//! video frames of `fn8-player`), the transport (play, the time, the length, mute, the volume),
//! the tools row `Edit`, and the timeline with the filmstrip, the trim handles, the splits,
//! the text and subtitle bars, the speaker lanes and the sound lanes.
//!
//! Slot of WP-GP6: until that package fills it, the part draws nothing. It reads and changes the
//! shared state of the editor only through [`EditorState`].

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorPart, EditorState};
use crate::model::AppModel;
use crate::shell::AppView;

/// The part of the editor for the player, the transport, the tools row `Edit` and the timeline.
pub struct TimelinePart {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    _state: Entity<EditorState>,
}

impl EditorPart for TimelinePart {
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

impl Render for TimelinePart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
