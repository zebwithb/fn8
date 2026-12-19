//! Settings > App: the theme, the motion, the update and the logs.
//!
//! Slot of WP-GP11: until that package fills it, the section shows its title only. The pattern is
//! `capture.rs`.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::Section;
use crate::model::AppModel;
use crate::shell::AppView;

/// The section App.
pub struct AppSection {
    _model: Entity<AppModel>,
}

impl Section for AppSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self { _model: model }
    }
}

impl Render for AppSection {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
