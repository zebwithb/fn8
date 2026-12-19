//! The part of the editor for the subtitles: the lines, the style and the color wheel.
//!
//! Slot of WP-GP8: until that package fills it, the part draws nothing.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorClip, EditorPart};
use crate::model::AppModel;

/// The part of the editor for the subtitles.
pub struct SubtitlesPart {
    _model: Entity<AppModel>,
    _clip: Entity<EditorClip>,
}

impl EditorPart for SubtitlesPart {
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

impl Render for SubtitlesPart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
