//! The part of the editor for the player of WP-GP1, the filmstrip, the trim handles and the sound lanes.
//!
//! Slot of WP-GP6: until that package fills it, the part draws nothing.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorClip, EditorPart};
use crate::model::AppModel;

/// The part of the editor for the player of WP-GP1, the filmstrip, the trim handles and the sound lanes.
pub struct TimelinePart {
    _model: Entity<AppModel>,
    _clip: Entity<EditorClip>,
}

impl EditorPart for TimelinePart {
    fn new(
        model: Entity<AppModel>,
        clip: Entity<EditorClip>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _model: model,
            _clip: clip,
        }
    }
}

impl Render for TimelinePart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
