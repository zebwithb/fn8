//! The first run (`FirstRun.svelte`, `design/v2/spec.md` section 9): 3 steps on 1 screen, the
//! top bar shows `fn8` and `Setup` only, and the status bar has no Queue and no Keys button.
//!
//! Slot of WP-GP12: until that package fills it, the screen shows its title only.

use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _,
    Window, div,
};

use crate::model::AppModel;
use crate::shell::{AppView, Route, Screen, ScreenEntry, ScreenId};

/// The entry of the first run in [`crate::shell::SCREENS`]: no tab, no keys.
pub const ENTRY: ScreenEntry =
    ScreenEntry::of::<FirstRunView>(ScreenId::Setup, None, None, "Setup", &[]);

/// The first run screen.
pub struct FirstRunView {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    step: u8,
}

impl Screen for FirstRunView {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _model: model,
            _app: app,
            step: 1,
        }
    }

    fn open(&mut self, route: &Route, _window: &mut Window, cx: &mut Context<Self>) {
        if let Route::Setup { step } = route {
            self.step = (*step).clamp(1, 3);
            cx.notify();
        }
    }
}

impl FirstRunView {
    /// The step of the first run: 1, 2 or 3.
    pub fn step(&self) -> u8 {
        self.step
    }
}

impl Render for FirstRunView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("first-run")
            .size_full()
            .child(super::slot_title("first-run", "Setup", cx))
    }
}
