//! The level meter of the microphone (`MicLevel.svelte`, `design/v2/spec.md` section 25): the
//! state word with its mark, `Loud`, the number of the peak mark, and the bar of 30 cells of
//! 2 dB from -60 dB at the left to 0 dB at the right.
//!
//! It only draws the [`MicView`] of `fn8_view::mic_level` (the state, the lit cells, the peak
//! mark): the row `Mic level` of Settings > Audio keeps the stream, the ballistics and the
//! lease, and draws the meter again only when its view changes (section 25.7: the bar is data,
//! not an animation, so it has no motion).
//!
//! The look (`components.css`, `.mic-meter`): a frame in `--stroke-control` on `--bg`, dashed
//! while no sound comes; each cell 6 x 12 px on `--sunken`, a lit cell and the peak mark in
//! `--text`, the last 3 cells hatched while they are not lit. The text at the left has a fixed
//! width of 136 px, so a state word or `Loud` never moves the bar.

use fn8_view::mic_level::{MIC_CELLS, MIC_FLOOR_DB, MIC_HOT, MicMark, MicState, MicView};
use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::hatch::Hatch;
use super::{Mark, MarkKind, StyleExt as _, child_id, data, text};
use crate::theme::{font, size, theme};

/// The width of a cell of the bar.
pub const CELL_WIDTH: f32 = 6.0;
/// The height of a cell of the bar.
pub const CELL_HEIGHT: f32 = 12.0;
/// The gap between 2 cells and the padding of the frame.
const GAP: f32 = 2.0;
/// The width of the text at the left of the bar (`.mic-text`).
pub const TEXT_WIDTH: f32 = 136.0;
/// The width of the number (`.mic-readout`: 6 characters, `-60 dB`).
const READOUT_WIDTH: f32 = 46.0;

/// The mark of a state of the meter.
pub fn mark_kind(mark: MicMark) -> MarkKind {
    match mark {
        MicMark::Warning => MarkKind::Warning,
        MicMark::Wait => MarkKind::Wait,
        MicMark::Fail => MarkKind::Fail,
    }
}

/// The meter of 1 [`MicView`]: the text and the bar.
#[derive(IntoElement)]
pub struct MicLevel {
    id: ElementId,
    view: MicView,
}

impl MicLevel {
    /// The meter `id` that shows `view`.
    pub fn new(id: impl Into<ElementId>, view: MicView) -> Self {
        Self {
            id: id.into(),
            view,
        }
    }
}

impl RenderOnce for MicLevel {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let view = self.view;
        let live = view.state == MicState::Live;
        // The status word: no name while the level is live (it has no word then), and `Held`
        // in the secondary gray (`[data-mic="held"] .mic-state`).
        let state = div()
            .id(child_id(&self.id, "state"))
            .role(Role::Status)
            .when(!view.word.is_empty(), |el| {
                el.aria_label(SharedString::from(view.word))
            })
            .when(view.state == MicState::Held, |el| {
                el.text_color(c.text_secondary)
            })
            .flex()
            .items_center()
            .gap(px(6.0))
            .whitespace_nowrap()
            .children(
                view.mark
                    .map(|mark| Mark::new(child_id(&self.id, "mark"), mark_kind(mark))),
            )
            .when(!view.word.is_empty(), |el| {
                el.child(text(child_id(&self.id, "word"), view.word))
            });
        let loud = view.loud.then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(20.0))
                .px(px(6.0))
                .bg(c.inv)
                .text_color(c.on_inv)
                .type_style(font::CAPTION_STRONG)
                .child(text(child_id(&self.id, "loud"), "Loud"))
        });
        let readout = view.readout.clone().map(|readout| {
            div()
                .flex()
                .flex_none()
                .justify_end()
                .w(px(READOUT_WIDTH))
                .text_color(c.text_secondary)
                .type_style(font::CAPTION)
                .whitespace_nowrap()
                .child(data(child_id(&self.id, "readout"), readout))
        });
        let words = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(px(6.0))
            .w(px(TEXT_WIDTH))
            .child(state)
            .children(loud)
            .children(readout);
        let cells = (1..=MIC_CELLS).map(|cell| {
            let lit = cell <= view.lit || (cell == view.peak_cell && cell > view.lit);
            let hot = cell > MIC_CELLS - MIC_HOT;
            div()
                .relative()
                .flex_none()
                .w(px(CELL_WIDTH))
                .h(px(CELL_HEIGHT))
                .bg(if lit { c.text } else { c.sunken })
                .when(hot && !lit, |el| {
                    el.child(
                        Hatch::new()
                            .clear()
                            .line(c.text_tertiary)
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    )
                })
        });
        let meter = div()
            .id(child_id(&self.id, "meter"))
            .role(Role::Meter)
            .aria_label("Mic level")
            .aria_numeric_value(f64::from(view.value_now))
            .aria_min_numeric_value(f64::from(MIC_FLOOR_DB))
            .aria_max_numeric_value(0.0)
            .aria_value(view.value_text.clone())
            .flex()
            .flex_none()
            .gap(px(GAP))
            .p(px(GAP))
            .border(px(size::LINE))
            .border_color(c.stroke_control)
            .bg(c.bg)
            .when(!live, |el| el.border_dashed())
            .children(cells);
        div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(words)
            .child(meter)
    }
}
