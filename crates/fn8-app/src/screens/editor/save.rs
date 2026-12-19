//! The part of the editor for the save of an edited version and the revert.
//!
//! Slot of WP-GP7: until that package fills it, the part draws nothing.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{EditorClip, EditorPart};
use crate::model::AppModel;

/// The part of the editor for the save of an edited version and the revert.
pub struct SavePart {
    _model: Entity<AppModel>,
    _clip: Entity<EditorClip>,
}

impl EditorPart for SavePart {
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

impl Render for SavePart {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
