//! Settings > Save: the save key with its test and its change, the long key, the save sound and
//! its volume (`Settings.svelte`, `current === "Save"`).
//!
//! Slot of WP-GP9: until that package fills it, the section shows its title only. The pattern is
//! `capture.rs`. The orders of a route (`Route::Settings { test, change }`: the tray of the
//! recorder, a PC check finding) reach this section once each through [`Section::order`]; the
//! slot keeps them until WP-GP9 starts the test or the change from them.

use gpui::{Context, Entity, IntoElement, Render, Window, div};

use super::{Section, SectionOrder};
use crate::model::AppModel;
use crate::shell::AppView;

/// The section Save.
pub struct SaveSection {
    _model: Entity<AppModel>,
    orders: Vec<SectionOrder>,
    shown: bool,
}

impl SaveSection {
    /// The orders that the section got, oldest first.
    pub fn orders(&self) -> &[SectionOrder] {
        &self.orders
    }

    /// The section shows ([`Section::shown`]): the key recorder of WP-GP9 listens only then.
    pub fn is_shown(&self) -> bool {
        self.shown
    }
}

impl Section for SaveSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _model: model,
            orders: Vec::new(),
            shown: false,
        }
    }

    fn order(&mut self, order: SectionOrder, _window: &mut Window, _cx: &mut Context<Self>) {
        self.orders.push(order);
    }

    fn shown(&mut self, shown: bool, _window: &mut Window, _cx: &mut Context<Self>) {
        self.shown = shown;
    }
}

impl Render for SaveSection {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
