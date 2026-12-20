//! The findings of the PC check (`PcFindings.svelte`). WP-GP11 and WP-GP12 use them.
//!
//! One line for each finding, the worst level first ([`fn8_view::pc_check::sort_findings`],
//! `design/v2/spec.md` section 21.4): the mark of its level, the name and the detail (shortened
//! to [`NAME_LIMIT`] and [`DETAIL_LIMIT`] characters, with the whole text in the tooltip and
//! for a screen reader), a help glyph with the fix, and 1 button or none
//! ([`fn8_view::pc_check::finding_action`]). The first run shows no buttons (section 21.5).
//! A button tells its [`FindingAction`] through the callback; the screen opens Settings > Save
//! or the page of the Windows settings.

use std::rc::Rc;

use fn8_ui::{FindingLevel, PcFinding};
use fn8_view::pc_check::{
    DETAIL_LIMIT, FindingAction, LEVELS, LevelMeta, LevelStyle, NAME_LIMIT, finding_action,
    shorten, sort_findings,
};
use gpui::{
    App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{Button, Help, Mark, MarkKind, StyleExt as _, child_id, data, tip_view};
use crate::theme::{font, size, theme};

/// The fix of a finding with no fix: the level says that no action is necessary.
pub const NO_FIX: &str = "No action is necessary.";

/// The height of 1 line (`.pc-finding`).
pub const ROW_HEIGHT: f32 = 36.0;
/// The width of the column of the names (`.pc-name`).
pub const NAME_WIDTH: f32 = 168.0;

/// A callback of the button of a finding.
type OnAction = Rc<dyn Fn(&FindingAction, &mut Window, &mut App)>;

/// The level of `finding` (`Info` for a level that the list does not know, as `LEVELS[2]`).
fn level(finding: &PcFinding) -> &'static LevelMeta {
    LEVELS
        .iter()
        .find(|meta| meta.level == finding.level)
        .unwrap_or(&LEVELS[2])
}

/// The kit mark of a level: the symbol and the fill of `LevelMeta::icon` and
/// `LevelMeta::style` (`Blocks` the error triangle on inverse fill, `May affect` `!` on the mid
/// gray fill, `Info` `i`). The row `Found` of Settings > PC check takes it for its level cells.
pub fn mark_kind(meta: &LevelMeta) -> MarkKind {
    match meta.level {
        FindingLevel::Blocks => MarkKind::Error,
        FindingLevel::MayAffect => MarkKind::Warning,
        FindingLevel::Info => MarkKind::Info,
    }
}

/// The list of the findings.
#[derive(IntoElement)]
pub struct Findings {
    id: ElementId,
    findings: Vec<PcFinding>,
    buttons: bool,
    sub: bool,
    on_action: Option<OnAction>,
}

impl Findings {
    /// The list of `findings` (in any order: it shows the worst level first).
    pub fn new(id: impl Into<ElementId>, findings: &[PcFinding]) -> Self {
        Self {
            id: id.into(),
            findings: sort_findings(findings),
            buttons: true,
            sub: false,
            on_action: None,
        }
    }

    /// No buttons (the first run, `design/v2/spec.md` section 21.5).
    pub fn no_buttons(mut self) -> Self {
        self.buttons = false;
        self
    }

    /// The list below the line `PC check` of the first run (`.pc-sub`): a line above it, more
    /// padding, no line below the last finding.
    pub fn sub(mut self) -> Self {
        self.sub = true;
        self
    }

    /// The action of a button of a finding (`Change key`, `Open`).
    pub fn on_action(
        mut self,
        f: impl Fn(&FindingAction, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_action = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Findings {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let count = self.findings.len();
        let rows = self.findings.iter().enumerate().map(|(index, finding)| {
            let meta = level(finding);
            let id = child_id(&self.id, format!("{}:{}", finding.id, finding.name));
            let last = index + 1 == count;
            let mark = Mark::new(child_id(&id, "mark"), mark_kind(meta)).label(meta.word);
            let name = shorten(&finding.name, NAME_LIMIT);
            let detail = shorten(&finding.detail, DETAIL_LIMIT);
            let whole_name: SharedString = finding.name.clone().into();
            let whole_detail: SharedString = finding.detail.clone().into();
            let action = self.buttons.then(|| finding_action(finding)).flatten();
            let on_action = self.on_action.clone();
            div()
                .id(id.clone())
                .role(Role::ListItem)
                .aria_label(whole_name.clone())
                .aria_description(whole_detail.clone())
                .flex()
                .items_center()
                .gap(px(size::SPACE_3))
                .h(px(ROW_HEIGHT))
                .px(px(if self.sub {
                    size::SPACE_3
                } else {
                    size::SPACE_2
                }))
                .when(!(self.sub && last), |el| {
                    el.border_b(px(size::LINE)).border_color(c.stroke)
                })
                .whitespace_nowrap()
                .hover(|s| s.bg(c.surface_hover))
                .child(mark)
                .child(
                    div()
                        .id(child_id(&id, "name"))
                        .flex_none()
                        .w(px(NAME_WIDTH))
                        .overflow_hidden()
                        .when(meta.style == LevelStyle::Inverse, |el| {
                            el.font_weight(FontWeight::BOLD)
                        })
                        .tooltip({
                            let whole = whole_name.clone();
                            move |_, cx| tip_view(whole.clone(), cx)
                        })
                        .child(data(child_id(&id, "name-text"), name)),
                )
                .child(
                    div()
                        .id(child_id(&id, "detail"))
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_color(c.text_secondary)
                        .type_style(font::CAPTION)
                        .tooltip({
                            let whole = whole_detail.clone();
                            move |_, cx| tip_view(whole.clone(), cx)
                        })
                        .child(data(child_id(&id, "detail-text"), detail)),
                )
                .child(
                    Help::new(
                        child_id(&id, "help"),
                        whole_name,
                        finding.fix.clone().unwrap_or_else(|| NO_FIX.to_owned()),
                    )
                    .end(),
                )
                .when_some(action, |el, action| {
                    let (aria, title) = match action {
                        FindingAction::Key { aria, title, .. }
                        | FindingAction::Windows { aria, title, .. } => (aria, title),
                    };
                    el.child(
                        div().flex_none().child(
                            Button::new(child_id(&id, "action"), action.label())
                                .aria(aria)
                                .title(title)
                                .on_click(move |_, window, cx| {
                                    if let Some(on_action) = on_action.as_ref() {
                                        on_action(&action, window, cx);
                                    }
                                }),
                        ),
                    )
                })
        });
        div()
            .id(self.id.clone())
            .role(Role::List)
            .aria_label("Findings")
            .flex()
            .flex_col()
            .when(self.sub, |el| {
                el.border_t(px(size::LINE)).border_color(c.stroke)
            })
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_of_each_level_has_the_symbol_and_the_fill_of_the_level() {
        for meta in &LEVELS {
            let kind = mark_kind(meta);
            assert_eq!(kind.parts().0.name(), meta.icon.name(), "{}", meta.word);
            let fill = match kind {
                MarkKind::Error => LevelStyle::Inverse,
                MarkKind::Warning => LevelStyle::Mid,
                _ => LevelStyle::Plain,
            };
            assert_eq!(fill, meta.style, "{}", meta.word);
        }
    }
}
