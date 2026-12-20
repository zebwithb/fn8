//! The tabs of a panel (`.panel-tabs`, `Editor.svelte` lines 2064 to 2066): the tabs `Export`
//! and `Subtitles` of the right panel of the editor. 28 px high with no count, in a group with
//! a name that the screen gives. Each tab has its own Tab stop and a tooltip with its key;
//! a click, Enter and Space choose it. Left and Right are keys of the screen (the editor
//! seeks): the tabs do not take them. [`super::ListTabs`] are the 44 px tabs with counts of
//! the Library.

use std::rc::Rc;

use gpui::{
    App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{Look, StyleExt as _, child_id, focus_ring, text, tip_view, use_focus};
use crate::theme::{font, size, theme};

/// A select callback.
type OnSelect<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// The tabs of a panel: each tab a value, a name and a tooltip.
#[derive(IntoElement)]
pub struct PanelTabs<T: Clone + PartialEq + 'static> {
    id: ElementId,
    group: SharedString,
    tabs: Vec<(T, SharedString, SharedString)>,
    value: T,
    on_select: Option<OnSelect<T>>,
    look: Look,
}

impl<T: Clone + PartialEq + 'static> PanelTabs<T> {
    /// The tabs (value, name, tooltip) of the group `group` (the name of the tab list for a
    /// screen reader, for example `Panel`) with the selected `value`.
    pub fn new(
        id: impl Into<ElementId>,
        group: impl Into<SharedString>,
        tabs: Vec<(T, SharedString, SharedString)>,
        value: T,
    ) -> Self {
        Self {
            id: id.into(),
            group: group.into(),
            tabs,
            value,
            on_select: None,
            look: Look::Rest,
        }
    }

    /// The tab that the user chose (a click, Enter or Space). It runs also for the tab that is
    /// selected already.
    pub fn on_select(mut self, f: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// A state of the gallery (the focus ring on the selected tab) with no key.
    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for PanelTabs<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let tabs: Vec<_> = self
            .tabs
            .into_iter()
            .enumerate()
            .map(|(index, (value, name, tip))| {
                let id = child_id(&self.id, format!("tab-{index}"));
                let focus = use_focus(&id, window, cx);
                let selected = value == self.value;
                let look = if selected { self.look } else { Look::Rest };
                let ring = focus_ring(&focus, 0.0, look, window, cx);
                let click = self.on_select.clone();
                div()
                    .id(id.clone())
                    .debug_selector(|| id.to_string())
                    .role(Role::Tab)
                    .aria_label(name.clone())
                    .aria_selected(selected)
                    .track_focus(&focus.tab_stop(true))
                    .key_context(super::PRESS)
                    .relative()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .min_w_0()
                    .when(index > 0, |el| el.border_l(px(size::LINE)))
                    .border_color(c.stroke)
                    .type_style(font::BODY)
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .when(!selected, |el| {
                        el.text_color(c.text_secondary)
                            .hover(|s| s.bg(c.surface_hover).text_color(c.text))
                    })
                    .when(selected, |el| {
                        el.text_color(c.text).font_weight(FontWeight::BOLD)
                    })
                    .tooltip(move |_, cx| tip_view(tip.clone(), cx))
                    .on_click(move |_, window, cx| {
                        if let Some(on_select) = click.as_ref() {
                            on_select(&value, window, cx);
                        }
                    })
                    .child(text(child_id(&id, "name"), name))
                    .child(
                        // The line under the selected tab, in the text color.
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(size::LINE_STRONG))
                            .when(selected, |el| el.bg(c.text)),
                    )
                    .children(ring)
            })
            .collect();
        div()
            .id(self.id.clone())
            .role(Role::TabList)
            .aria_label(self.group)
            .flex()
            .flex_none()
            .w_full()
            .h(px(size::CONTROL_HEIGHT))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .children(tabs)
    }
}
