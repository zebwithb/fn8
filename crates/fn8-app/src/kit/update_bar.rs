//! The update bar (`UpdateBar.svelte`): `Update ready`, `Install` and its download. WP-GP5
//! and WP-GP11 use it; the state is the part `PartKind::Update` of the model.
//!
//! It draws nothing while no newer version is found. With a version it is the info bar
//! `Update ready` with the version, the notes in the tooltip of the help glyph (5 lines or
//! fewer, [`fn8_view::format::note_lines`]) and `Install`. While the download of `Install`
//! runs, it is `Downloading` with the progress (`12.4/31.8 MB`,
//! [`fn8_view::format::download_text`]) and `Cancel`. `Install` stays off while
//! [`UpdateState::installing`] is true: the model keeps that state from the click until the
//! failure or the cancel (`installing` of the Svelte component), so a screen keeps none.
//!
//! The screen calls `AppModel::install` and the cancel of the model in the callbacks; the bar
//! calls nothing itself.

use std::rc::Rc;

use fn8_view::format::{download_text, note_lines, version_text};
use gpui::{
    App, ElementId, IntoElement, RenderOnce, SharedString, Window, div, prelude::FluentBuilder as _,
};

use super::{Button, ButtonKind, InfoBar, MarkKind, child_id};
use crate::model::shared::UpdateState;

/// The tooltip of `Downloading`.
pub const TIP_DOWNLOAD: &str = "fn8 downloads only the changed files, then checks the signature.";

/// A click callback with no value.
type OnClick = Rc<dyn Fn(&mut Window, &mut App)>;

/// The update bar of an [`UpdateState`].
#[derive(IntoElement)]
pub struct UpdateBar {
    id: ElementId,
    state: UpdateState,
    on_install: OnClick,
    on_cancel: OnClick,
}

impl UpdateBar {
    /// The bar of `state`. `on_install`: `Install`; `on_cancel`: `Cancel` of the download.
    pub fn new(
        id: impl Into<ElementId>,
        state: &UpdateState,
        on_install: impl Fn(&mut Window, &mut App) + 'static,
        on_cancel: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            on_install: Rc::new(on_install),
            on_cancel: Rc::new(on_cancel),
        }
    }

    /// No effect: the bar reads [`UpdateState::installing`] of the model. It stays so that a
    /// screen written for the first form of the bar still builds.
    pub fn installing(self, _installing: bool) -> Self {
        self
    }
}

impl RenderOnce for UpdateBar {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Some(update) = self.state.found.as_ref() else {
            return div().into_any_element();
        };
        let version = version_text(&update.version, Some(&update.sha));
        if let Some(download) = self.state.download {
            let detail = if download.total_bytes > 0 {
                download_text(download.done_bytes, download.total_bytes)
            } else {
                version
            };
            let cancel = self.on_cancel;
            return InfoBar::new(self.id.clone(), MarkKind::Wait, "Downloading")
                .detail(detail)
                .tip(TIP_DOWNLOAD)
                .action(
                    Button::new(child_id(&self.id, "cancel"), "Cancel")
                        .on_click(move |_, window, cx| cancel(window, cx)),
                )
                .into_any_element();
        }
        let lines: Vec<SharedString> = note_lines(&update.notes)
            .into_iter()
            .map(SharedString::from)
            .collect();
        let install = self.on_install;
        let installing = self.state.installing;
        InfoBar::new(self.id.clone(), MarkKind::Info, "Update ready")
            .detail(version)
            .tip_lines(lines)
            .action(
                Button::new(child_id(&self.id, "install"), "Install")
                    .kind(ButtonKind::Primary)
                    .disabled(installing)
                    .when(!installing, |button| {
                        button.on_click(move |_, window, cx| install(window, cx))
                    }),
            )
            .into_any_element()
    }
}
