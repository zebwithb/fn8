//! The first run (`FirstRun.svelte`, `design/v2/spec.md` section 9): 3 steps on 1 screen, the
//! top bar shows `fn8` and `Setup` only, and the status bar has no Queue and no Keys button.
//!
//! Slot of WP-GP12: until that package fills it, the screen shows its title only. The PC check
//! of step 2 is the part `PartKind::Pc` of the model.

use gpui::{Context, Entity, FocusHandle, IntoElement, ParentElement as _, Render, Window};

use crate::model::AppModel;
use crate::shell::{AppView, Route, Screen, ScreenEntry, ScreenId, screen_root};

/// The entry of the first run in [`crate::shell::SCREENS`]: no tab, no keys.
pub const ENTRY: ScreenEntry =
    ScreenEntry::of::<FirstRunView>(ScreenId::Setup, None, None, "Setup", &[]);

/// The first run screen.
pub struct FirstRunView {
    _model: Entity<AppModel>,
    _app: Entity<AppView>,
    focus: FocusHandle,
    step: u8,
}

impl Screen for FirstRunView {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        focus: FocusHandle,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _model: model,
            _app: app,
            focus,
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
        screen_root("Setup", &self.focus).child(super::slot_title("first-run", "Setup", cx))
    }
}
