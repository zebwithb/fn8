//! Settings > Save: the folder, the save sound and the copy after a save.
//!
//! Slot of WP-GP9: until that package fills it, the section shows its title only. The pattern is
//! `capture.rs`.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::Section;
use crate::model::AppModel;
use crate::shell::AppView;

/// The section Save.
pub struct SaveSection {
    _model: Entity<AppModel>,
}

impl Section for SaveSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self { _model: model }
    }
}

impl Render for SaveSection {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
