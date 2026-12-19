//! The part of the editor for the speakers: the voices and their names.
//!
//! Slot of WP-GP8: until that package fills it, the part draws nothing.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorClip, EditorPart};
use crate::model::AppModel;

/// The part of the editor for the speakers.
pub struct SpeakersPart {
    _model: Entity<AppModel>,
    _clip: Entity<EditorClip>,
}

impl EditorPart for SpeakersPart {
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

impl Render for SpeakersPart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
