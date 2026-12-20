//! Settings > Subtitles: the speech model, the voices and Auto subtitles.
//!
//! Slot of WP-GP11: until that package fills it, the section shows its title only. The pattern is
//! `capture.rs`.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::Section;
use crate::model::AppModel;
use crate::shell::AppView;

/// The section Subtitles.
pub struct SubtitlesSection {
    _model: Entity<AppModel>,
}

impl Section for SubtitlesSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self { _model: model }
    }
}

impl Render for SubtitlesSection {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
