//! The lost bar (`LostBar.svelte`, `design/v2/spec.md` section 20.6): the info bar
//! `No detection`. fn8 records a game with a detector and cannot read its picture. It shows
//! while the status of the highlights has a loss, also after the game closed. WP-GP5 and
//! WP-GP10 use it.
//!
//! The data comes from [`fn8_view::highlights::lost_bar`]: the game and the time in the detail,
//! the reason in the tooltip. Its 1 button `Turn off` gives the game to the callback; the
//! screen adds it to `games_off` with [`fn8_view::highlights::turn_off`].

use std::rc::Rc;

use fn8_view::highlights::LostBar as LostBarView;
use gpui::{App, ElementId, IntoElement, RenderOnce, Window};

use super::{Button, InfoBar, MarkKind, child_id};

/// The title of the bar.
pub const TITLE: &str = "No detection";

/// A callback with the game of the bar.
type OnTurnOff = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// The info bar `No detection`.
#[derive(IntoElement)]
pub struct LostBar {
    id: ElementId,
    view: LostBarView,
    on_turn_off: OnTurnOff,
}

impl LostBar {
    /// The bar of `view`; `on_turn_off` gets the game of `Turn off`.
    pub fn new(
        id: impl Into<ElementId>,
        view: LostBarView,
        on_turn_off: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            view,
            on_turn_off: Rc::new(on_turn_off),
        }
    }
}

impl RenderOnce for LostBar {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let on_turn_off = self.on_turn_off;
        let game = self.view.game;
        InfoBar::new(self.id.clone(), MarkKind::Warning, TITLE)
            .detail(self.view.detail)
            .tip(self.view.tip)
            .action(
                Button::new(child_id(&self.id, "turn-off"), "Turn off")
                    .on_click(move |_, window, cx| on_turn_off(&game, window, cx)),
            )
    }
}
