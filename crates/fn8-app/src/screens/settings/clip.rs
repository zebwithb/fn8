//! Settings > Clip: the clip length, the limit, the resolution, the copy after a save and the
//! group Advanced (`Settings.svelte`, `current === "Clip"`). The save key is in the section Save.
//!
//! Slot of WP-GP9: until that package fills it, the section shows its title only. The pattern is
//! `capture.rs`.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::Section;
use crate::model::AppModel;
use crate::shell::AppView;

/// The section Clip.
pub struct ClipSection {
    _model: Entity<AppModel>,
}

impl Section for ClipSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self { _model: model }
    }
}

impl Render for ClipSection {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
