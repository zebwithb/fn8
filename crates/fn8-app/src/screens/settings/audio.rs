//! Settings > Audio: the sound sources, the microphone and its level.
//!
//! Slot of WP-GP9: until that package fills it, the section shows its title only. The pattern is
//! `capture.rs`.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::Section;
use crate::model::AppModel;
use crate::shell::AppView;

/// The section Audio.
pub struct AudioSection {
    _model: Entity<AppModel>,
}

impl Section for AudioSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self { _model: model }
    }
}

impl Render for AudioSection {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
