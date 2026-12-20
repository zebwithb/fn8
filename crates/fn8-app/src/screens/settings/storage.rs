//! Settings > Storage (`Settings.svelte`, `current === "Storage"`): the clip folder with
//! `Change` and `Open`, the storage cap with its switch, and the bar `Disk low` or `Disk full`
//! of the drive of the clip folder (`DiskBar.svelte`, `fn8_view::disk`). Each change writes the
//! config.

use std::path::PathBuf;

use fn8_view::disk::disk_bar;
use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window, div, px,
};

use super::{Section, row};
use crate::icons::IconName;
use crate::kit::Button;
use crate::kit::bars::DiskBar;
use crate::kit::number::{NumberField, NumberFieldEvent, NumberSpec};
use crate::kit::{Switch, data};
use crate::model::{AppModel, PartKind, Snack};
use crate::shell::{AppView, Route};
use crate::theme::size;

/// The help of the row Folder.
pub const TIP_FOLDER: &str = "New clips go here, and fn8 does not move old clips.";
/// The help of the row Cap with a cap.
pub const TIP_CAP: &str =
    "Over the cap, fn8 moves the oldest clips to the Recycle Bin, but favorites stay.";
/// The help of the row Cap with no cap.
pub const TIP_NO_CAP: &str = "No storage cap is set, so fn8 never deletes clips.";
/// 1 GB = 1,000,000,000 bytes.
pub const GB: u64 = 1_000_000_000;
/// The cap that the switch `Cap` sets, and the value that the field shows with no cap.
pub const DEFAULT_CAP: u64 = 50 * GB;

/// The cap in GB that the field shows for `cap_bytes`.
pub fn cap_gb(cap_bytes: Option<u64>) -> f64 {
    (cap_bytes.unwrap_or(DEFAULT_CAP) as f64 / GB as f64).round()
}

/// The section Storage.
pub struct StorageSection {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    /// The clip folder of the backend (`storageFolder`): the folder with no folder set.
    folder: SharedString,
    cap: Entity<NumberField>,
    /// The field is disabled (no cap).
    cap_off: bool,
    _subscriptions: Vec<Subscription>,
}

impl Section for StorageSection {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let cap_bytes = model
            .read(cx)
            .config(cx)
            .and_then(|config| config.storage.cap_bytes);
        let spec = NumberSpec::new("Cap in GB", "GB")
            .range(1.0, None)
            .fallback(cap_gb(None));
        let cap = cx.new(|cx| {
            let mut field = NumberField::new(spec, cap_gb(cap_bytes), window, cx);
            field.set_disabled(cap_bytes.is_none(), window, cx);
            field
        });
        let field_model = model.clone();
        let subscriptions = vec![
            AppModel::observe_in(&model, PartKind::Config, window, cx, |this, window, cx| {
                this.follow_config(window, cx)
            }),
            AppModel::observe(&model, PartKind::Status, cx, |_, cx| cx.notify()),
            cx.subscribe(&cap, move |_, _, event: &NumberFieldEvent, cx| {
                let NumberFieldEvent::Changed(value) = event;
                let gb = value.round().max(1.0) as u64;
                field_model.update(cx, |model, cx| {
                    model.update_config(
                        |config| {
                            if config.storage.cap_bytes.is_some() {
                                config.storage.cap_bytes = Some(gb * GB);
                            }
                        },
                        cx,
                    )
                });
            }),
        ];
        let usage = model.read(cx).call(cx, |app| app.backend().storage_usage());
        cx.spawn(async move |this, cx| match usage.await {
            Ok(usage) => {
                this.update(cx, |this, cx| {
                    this.folder = usage.clip_folder.display().to_string().into();
                    cx.notify();
                })
                .ok();
            }
            Err(error) => tracing::warn!("the storage usage: {error}"),
        })
        .detach();
        Self {
            model,
            app,
            folder: SharedString::default(),
            cap,
            cap_off: cap_bytes.is_none(),
            _subscriptions: subscriptions,
        }
    }
}

impl StorageSection {
    /// The config changed: the field shows its cap, and it is off with no cap.
    fn follow_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cap_bytes = self
            .model
            .read(cx)
            .config(cx)
            .and_then(|config| config.storage.cap_bytes);
        let off = cap_bytes.is_none();
        self.cap.update(cx, |field, cx| {
            field.set_value(cap_gb(cap_bytes), cx);
        });
        if off != self.cap_off {
            self.cap_off = off;
            self.cap
                .update(cx, |field, cx| field.set_disabled(off, window, cx));
        }
        cx.notify();
    }

    /// The folder that the row shows: the folder of the config, else the folder of the backend.
    fn shown_folder(&self, cx: &gpui::App) -> SharedString {
        self.model
            .read(cx)
            .config(cx)
            .and_then(|config| config.storage.folder.as_ref())
            .map_or_else(
                || self.folder.clone(),
                |folder| folder.display().to_string().into(),
            )
    }

    /// `Change`: the folder picker of the model from the folder of the row (`changeFolder`).
    fn change_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start = (!self.folder.is_empty()).then(|| PathBuf::from(self.folder.as_ref()));
        let Some(task) = self
            .model
            .update(cx, |model, cx| model.choose_folder(start, window, cx))
        else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let Ok(Some(folder)) = task.await else {
                return;
            };
            this.update(cx, |this, cx| this.folder_chosen(folder, cx))
                .ok();
        })
        .detach();
    }

    /// The picker gave `folder`: new clips go there.
    pub fn folder_chosen(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.folder = folder.display().to_string().into();
        self.model.update(cx, |model, cx| {
            model.update_config(|config| config.storage.folder = Some(folder), cx);
            model.show_snack(Snack::new(Some(IconName::Info), "Folder changed"), cx);
        });
        cx.notify();
    }
}

impl Render for StorageSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = div().flex().flex_col();
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return section;
        };
        let status = self.model.read(cx).status(cx).flatten().cloned();
        let folder = self.shown_folder(cx);
        let this = cx.weak_entity();
        let open_model = self.model.clone();
        let open_folder = folder.clone();
        let folder_row = row(
            "folder",
            "Folder",
            TIP_FOLDER,
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(data("folder-path", folder)),
                )
                .child(
                    Button::new("folder-change", "Change").on_click(move |_, window, cx| {
                        this.update(cx, |this, cx| this.change_folder(window, cx))
                            .ok();
                    }),
                )
                .child(
                    Button::new("folder-open", "Open").on_click(move |_, _, cx| {
                        let folder = PathBuf::from(open_folder.as_ref());
                        open_model.update(cx, |model, cx| model.open_folder(folder, cx));
                    }),
                ),
            cx,
        );
        let cap_bytes = config.storage.cap_bytes;
        let switch_model = self.model.clone();
        let cap_row = row(
            "cap",
            "Cap",
            if cap_bytes.is_none() {
                TIP_NO_CAP
            } else {
                TIP_CAP
            },
            div()
                .flex()
                .items_center()
                .gap(px(size::SPACE_2))
                .child(self.cap.clone())
                .child(Switch::new("cap", "Cap", cap_bytes.is_some()).on_change(
                    move |on, _, cx| {
                        let cap = on.then_some(DEFAULT_CAP);
                        switch_model.update(cx, |model, cx| {
                            model.update_config(|config| config.storage.cap_bytes = cap, cx)
                        });
                    },
                )),
            cx,
        );
        let app = self.app.clone();
        // The brief of WP-GP10 asks for the bar of the drive here too; `Settings.svelte` shows
        // it in the Library only, and `Storage` then opens this section again.
        let disk = disk_bar(status.as_ref()).map(|view| {
            DiskBar::new("storage-disk", view, move |window, cx| {
                app.update(cx, |app, cx| {
                    app.navigate(Route::settings(Some("storage")), window, cx)
                });
            })
        });
        section.children(disk).child(folder_row).child(cap_row)
    }
}
