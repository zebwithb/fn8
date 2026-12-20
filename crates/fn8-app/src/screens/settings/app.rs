//! Settings > App (`Settings.svelte`, the last branch; `design/v2/spec.md` sections 7 and 19):
//! `Startup`, `Theme`, `Motion`, `Preview`, `Config`, `Last F8`, `Logs` with its info bar,
//! `Version` with `Check`, `Online check`, and the update bar.
//!
//! The update, the folder windows and the log export are real calls of the PC: they go through
//! the gate of the model (`Not in demo` in the demo). The row `Last F8` and the texts of the log
//! export come from `fn8_view::logs`. One export runs at a time; a failed one shows its info bar
//! below `Logs` until the next export or until the section hides.

use std::path::PathBuf;
use std::rc::Rc;

use fn8_types::config::Theme;
use fn8_ui::{AppInfo, LogExport, LogExportError};
use fn8_view::format::version_text;
use fn8_view::logs::{
    FOLDER_TITLE, LOGS_TIP, LogExporter, PressMark, press_view, short_path, zip_text,
};
use fn8_view::update_check::{CheckState, check_button};
use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{Section, row, spaced_bar};
use crate::icons::IconName;
use crate::kit::update_bar::UpdateBar;
use crate::kit::{
    Button, Help, Mark, MarkKind, Select, StyleExt as _, Switch, data, text, tip_view,
};
use crate::model::{AppModel, PartKind, RealCall, Snack, SnackAction, local_now};
use crate::shell::AppView;
use crate::theme::{font, size, theme};

/// The help of `Startup`.
pub const TIP_STARTUP: &str = "fn8 starts in the tray with Windows and opens no window.";
/// The help of `Theme`.
pub const TIP_THEME: &str = "Dark is black and light is white.";
/// The help of `Motion`.
pub const TIP_MOTION: &str =
    "Short moves when a state changes, and Windows reduced motion turns them off.";
/// The help of `Preview`.
pub const TIP_PREVIEW: &str =
    "A card plays its clip muted while the pointer rests on it. Motion off stops it.";
/// The help of `Config`.
pub const TIP_CONFIG: &str = "A change applies at once, and fn8 keeps the comments in the file.";
/// The help of `Version` in a development build.
pub const TIP_VERSION_DEV: &str = "Only the installed fn8 updates.";
/// The help of `Version` in an installed build.
pub const TIP_VERSION: &str = "The installed version and its git commit.";
/// The help of `Online check`.
pub const TIP_ONLINE: &str = "Looks for new fn8 releases on GitHub.";
/// The title of `Open` of the row `Logs`.
pub const TITLE_OPEN_LOGS: &str = "Open the log folder";
/// The title of `Export` of the row `Logs`.
pub const TITLE_EXPORT: &str = "Zip the logs to Downloads and copy the zip";
/// The width of `Export` and `Exporting` (`.log-export`): the path does not move.
pub const EXPORT_WIDTH: f32 = 96.0;

/// The values of the status that the section App shows: whether the recorder runs and its last
/// press of the save key (`Last F8`). Another change draws nothing: a press of push to talk,
/// the free disk room, a save of the buffer.
type AppStatus = Option<Option<fn8_types::ipc::KeyPress>>;

fn app_status(model: &Entity<AppModel>, cx: &App) -> AppStatus {
    model
        .read(cx)
        .status(cx)
        .flatten()
        .map(|status| status.last_press.clone())
}

/// The section App.
pub struct AppSection {
    model: Entity<AppModel>,
    /// The version, the commit and the config file (`app_info`).
    info: Option<AppInfo>,
    /// The log folder. `None`: not read yet, or `log_folder` failed: no path, and `Open` is
    /// off (spec section 19.4 rule 7).
    log_folder: Option<PathBuf>,
    /// `Export` and `Retry` of the row `Logs`: one export at a time.
    exporter: LogExporter,
    /// The values of the status that the section draws now.
    shown_status: AppStatus,
    _observe: [Subscription; 3],
}

impl Section for AppSection {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = [
            AppModel::observe(&model, PartKind::Config, cx, |_, cx| cx.notify()),
            AppModel::observe(&model, PartKind::Status, cx, |this, cx| {
                let now = app_status(&this.model, cx);
                if now != this.shown_status {
                    this.shown_status = now;
                    cx.notify();
                }
            }),
            AppModel::observe(&model, PartKind::Update, cx, |_, cx| cx.notify()),
        ];
        let info = model.read(cx).call(cx, |app| app.app_info());
        let folder = model.update(cx, |model, cx| model.log_folder(cx));
        cx.spawn(async move |this, cx| {
            let info = info.await;
            let folder = folder.await;
            this.update(cx, |this, cx| {
                this.info = Some(info);
                match folder {
                    Ok(folder) => this.log_folder = Some(folder),
                    Err(error) => tracing::warn!("{error}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        let shown_status = app_status(&model, cx);
        Self {
            model,
            info: None,
            log_folder: None,
            exporter: LogExporter::new(),
            shown_status,
            _observe: observe,
        }
    }

    fn shown(&mut self, _shown: bool, _window: &mut Window, cx: &mut Context<Self>) {
        // The info bar of a failed export goes away when the user opens a different section
        // or a different screen (spec section 19.6 rule 3), and at the return: an export that
        // failed while another section showed leaves no bar (`Settings.svelte` lines 183 to
        // 186 dismiss at each change of the section).
        if self.exporter.view().failure.is_some() {
            self.exporter.dismiss();
            cx.notify();
        }
    }
}

impl AppSection {
    /// `Export` and `Retry` of the row `Logs`. A click while an export runs does nothing.
    fn export(&mut self, cx: &mut Context<Self>) {
        if !self.exporter.start() {
            return;
        }
        let task = self.model.update(cx, |model, cx| {
            model.real(RealCall::ExportLogs, cx, |app| app.export_logs())
        });
        let Some(task) = task else {
            // The demo: `Not in demo`, and the button is at rest again.
            self.exporter.finish_ok();
            return;
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| this.exported(result, cx)).ok();
        })
        .detach();
    }

    /// The end of an export: the snackbar `Copied` or `Saved` (spec section 19.5), or the
    /// info bar of section 19.6.
    fn exported(&mut self, result: Result<LogExport, LogExportError>, cx: &mut Context<Self>) {
        match result {
            Ok(made) => {
                self.exporter.finish_ok();
                let model = self.model.clone();
                let path = made.path.clone();
                let mut folder = SnackAction::new(
                    "Folder",
                    Rc::new(move |_, cx: &mut App| {
                        let path = path.clone();
                        model.update(cx, |model, cx| model.open_folder(path, cx));
                    }),
                );
                folder.title = Some(FOLDER_TITLE.into());
                let mut snack = Snack::new(
                    Some(IconName::Check),
                    if made.copied { "Copied" } else { "Saved" },
                );
                snack.detail = Some(zip_text(&made).into());
                if made.copied {
                    snack.keys = vec!["Ctrl".into(), "V".into()];
                }
                snack.action = Some(folder);
                self.model
                    .update(cx, |model, cx| model.show_snack(snack, cx));
            }
            Err(error) => self.exporter.finish_err(&error),
        }
        cx.notify();
    }

    /// `Open` of the row `Logs`: File Explorer shows the folder; a failure shows `Failed`.
    fn open_logs(&mut self, cx: &mut Context<Self>) {
        let task = self.model.update(cx, |model, cx| {
            model.real(RealCall::OpenLogFolder, cx, |app| app.open_log_folder())
        });
        let Some(task) = task else {
            return;
        };
        let model = self.model.clone();
        cx.spawn(async move |_, cx| {
            if let Err(error) = task.await {
                tracing::warn!("{error}");
                model.update(cx, |model, cx| {
                    model.show_snack(Snack::new(Some(IconName::Cross), "Failed"), cx);
                });
            }
        })
        .detach();
    }

    /// `Open` of the row `Config`: the config file in the program of `.toml`.
    fn open_config_file(&mut self, cx: &mut Context<Self>) {
        let task = self.model.update(cx, |model, cx| {
            model.real(RealCall::OpenConfig, cx, |app| app.open_config())
        });
        let Some(task) = task else {
            return;
        };
        cx.spawn(async move |_, _| {
            if let Err(error) = task.await {
                tracing::warn!("{error}");
            }
        })
        .detach();
    }

    /// The row `Last F8` (spec section 19.7).
    fn press_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let model = self.model.read(cx);
        let status = model.status(cx).flatten();
        let key = model
            .config(cx)
            .map(|config| config.hotkey.save_chord().label())
            .unwrap_or_default();
        let (now, offset) = local_now();
        let press = press_view(status, now, offset);
        let mark = press.mark.map(|mark| {
            let kind = match mark {
                PressMark::Ok => MarkKind::Ok,
                PressMark::Fail => MarkKind::Fail,
                PressMark::Wait => MarkKind::Wait,
                PressMark::Info => MarkKind::Info,
            };
            Mark::new("press-mark", kind)
        });
        let control = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .children(mark)
            .when_some(press.word, |el, word| el.child(text("press-word", word)))
            .when_some(press.data, |el, value| el.child(data("press-data", value)))
            .when_some(press.time, |el, time| {
                el.child(
                    div()
                        .text_color(c.text_tertiary)
                        .child(data("press-time", time)),
                )
            });
        row(
            "last-press",
            &format!("Last {key}"),
            &press.tip,
            control,
            cx,
        )
    }

    /// The row `Logs` (spec section 19.4) and the info bar of a failed export.
    fn logs_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = theme(cx).colors;
        let running = self.exporter.running();
        let path = self.log_folder.as_ref().map(|folder| {
            let whole: SharedString = folder.display().to_string().into();
            let short = short_path(&whole);
            let shortened = short != whole.as_ref();
            let title = whole.clone();
            div()
                .id("logs-path")
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_color(c.text_secondary)
                .type_style(font::CAPTION)
                // The whole path for a screen reader when the row shows the short one.
                .when(shortened, |el| el.aria_label(whole.clone()))
                .tooltip(move |_, cx| tip_view(title.clone(), cx))
                .child(data("logs-path-text", short))
        });
        let this = cx.entity();
        let open = Button::new("logs-open", "Open")
            .aria("Open log folder")
            .title(TITLE_OPEN_LOGS)
            .disabled(self.log_folder.is_none())
            .on_click(move |_, _, cx| this.update(cx, |section, cx| section.open_logs(cx)));
        let this = cx.entity();
        // Not disabled while the export runs: the focus stays on the button, and the busy
        // button takes no click (spec section 19.4 rule 4); the path does not move.
        let export = Button::new("logs-export", if running { "Exporting" } else { "Export" })
            .aria("Export logs")
            .title(TITLE_EXPORT)
            .busy(running)
            .min_width(px(EXPORT_WIDTH))
            .on_click(move |_, _, cx| this.update(cx, |section, cx| section.export(cx)));
        let control = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .min_w_0()
            .children(path)
            .child(open)
            .child(export);
        let mut rows = vec![
            div()
                .flex()
                .flex_col()
                .debug_selector(|| "logs-row-box".into())
                .child(row("logs", "Logs", LOGS_TIP, control, cx))
                .into_any_element(),
        ];
        if let Some(failure) = self.exporter.view().failure.clone() {
            let this = cx.entity();
            rows.push(
                spaced_bar(
                    "logs-failed-box",
                    crate::kit::InfoBar::new("logs-failed", MarkKind::Error, failure.title)
                        .tip(failure.tip)
                        .action(
                            Button::new("logs-retry", "Retry").on_click(move |_, _, cx| {
                                this.update(cx, |section, cx| section.export(cx));
                            }),
                        ),
                )
                .into_any_element(),
            );
        }
        rows
    }

    /// The row `Version`: the state of the last check, the version and `Check`.
    fn version_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let check = model.update(cx).check.clone();
        let sha = self.info.as_ref().and_then(|info| info.sha.clone());
        let button = check_button(sha.as_deref(), &check);
        let state = match &check {
            CheckState::None => Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_1))
                    .mr(px(size::SPACE_2))
                    .child(Mark::new("check-mark", MarkKind::Ok))
                    .child(text("check-word", "Up to date")),
            ),
            CheckState::Failed { error } => Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_1))
                    .mr(px(size::SPACE_2))
                    .child(Mark::new("check-mark", MarkKind::Warning))
                    .child(text("check-word", "Check failed"))
                    .child(Help::new("check-help", "Check failed", error.clone())),
            ),
            _ => None,
        };
        let version = self
            .info
            .as_ref()
            .map(|info| version_text(&info.version, info.sha.as_deref()))
            .unwrap_or_default();
        let m = self.model.clone();
        let control = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .children(state)
            .child(data("version-text", version))
            .child(
                Button::new("version-check", button.label)
                    .title(button.tip)
                    .disabled(self.info.is_none() || button.disabled)
                    .on_click(move |_, _, cx| {
                        m.update(cx, |model, cx| model.check_update_now(cx));
                    }),
            );
        let tip = if self.info.as_ref().is_some_and(|info| info.sha.is_none()) {
            TIP_VERSION_DEV
        } else {
            TIP_VERSION
        };
        row("version", "Version", tip, control, cx)
    }
}

impl Render for AppSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = div().flex().flex_col();
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return section;
        };
        let c = theme(cx).colors;
        let mut rows: Vec<AnyElement> = Vec::with_capacity(12);

        let m = self.model.clone();
        rows.push(row(
            "startup",
            "Startup",
            TIP_STARTUP,
            Switch::new("startup", "Startup", config.start_with_windows).on_change(
                move |on, _, cx| {
                    let on = *on;
                    m.update(cx, |m, cx| {
                        m.update_config(|c| c.start_with_windows = on, cx)
                    });
                },
            ),
            cx,
        ));

        let m = self.model.clone();
        rows.push(row(
            "theme",
            "Theme",
            TIP_THEME,
            Select::new(
                "theme",
                "Theme",
                vec![
                    (Theme::Dark, "Dark".into()),
                    (Theme::Light, "Light".into()),
                    (Theme::System, "System".into()),
                ],
                config.ui.theme,
            )
            .on_change(move |theme, _, cx| {
                let theme = *theme;
                m.update(cx, |m, cx| m.update_config(|c| c.ui.theme = theme, cx));
            }),
            cx,
        ));

        let m = self.model.clone();
        rows.push(row(
            "motion",
            "Motion",
            TIP_MOTION,
            Switch::new("motion", "Motion", config.ui.motion).on_change(move |on, _, cx| {
                let on = *on;
                m.update(cx, |m, cx| m.update_config(|c| c.ui.motion = on, cx));
            }),
            cx,
        ));

        let m = self.model.clone();
        rows.push(row(
            "preview",
            "Preview",
            TIP_PREVIEW,
            Switch::new("preview", "Preview", config.ui.preview).on_change(move |on, _, cx| {
                let on = *on;
                m.update(cx, |m, cx| m.update_config(|c| c.ui.preview = on, cx));
            }),
            cx,
        ));

        let config_path = self
            .info
            .as_ref()
            .and_then(|info| info.config_path.as_ref())
            .map(|path| SharedString::from(path.display().to_string()));
        let this = cx.entity();
        rows.push(row(
            "config",
            "Config",
            TIP_CONFIG,
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .min_w_0()
                .when_some(config_path.clone(), |el, path| {
                    el.child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION)
                            .child(data("config-path", path)),
                    )
                })
                .child(
                    Button::new("config-open", "Open")
                        .disabled(config_path.is_none())
                        .on_click(move |_, _, cx| {
                            this.update(cx, |section, cx| section.open_config_file(cx));
                        }),
                ),
            cx,
        ));

        rows.push(self.press_row(cx));
        rows.extend(self.logs_rows(cx));
        rows.push(self.version_row(cx));

        let m = self.model.clone();
        rows.push(row(
            "online-check",
            "Online check",
            TIP_ONLINE,
            Switch::new("online-check", "Online check", config.updates.check_online).on_change(
                move |on, _, cx| {
                    let on = *on;
                    m.update(cx, |m, cx| {
                        m.update_config(|c| c.updates.check_online = on, cx)
                    });
                },
            ),
            cx,
        ));

        let update = self.model.read(cx).update(cx).clone();
        if update.found.is_some() {
            let install = self.model.clone();
            let cancel = self.model.clone();
            rows.push(
                spaced_bar(
                    "update-box",
                    UpdateBar::new(
                        "update",
                        &update,
                        move |_, cx| {
                            // A package in a local folder installs at once; the release on
                            // GitHub downloads first (`installUpdate` of `app.svelte.ts`).
                            let online = install
                                .read(cx)
                                .update(cx)
                                .found
                                .as_ref()
                                .map(|found| found.package.is_none());
                            if let Some(online) = online {
                                install.update(cx, |model, cx| model.install(online, cx));
                            }
                        },
                        move |_, cx| cancel.update(cx, |model, cx| model.cancel_install(cx)),
                    ),
                )
                .into_any_element(),
            );
        }
        section.children(rows)
    }
}

#[cfg(test)]
mod tests {
    //! The ends of a log export (spec sections 19.5 and 19.6): the export itself is a real
    //! call that a test never makes, so these tests give the section each result of
    //! `export_logs` and read the snackbar and the info bar.

    use std::sync::Arc;

    use gpui::{AppContext as _, TestAppContext, VisualTestContext};

    use super::*;
    use crate::model::{Startup, quiet_app};
    use crate::screens::settings::SettingsView;
    use crate::shell::{Route, ScreenId};

    fn section(
        cx: &mut TestAppContext,
    ) -> (Entity<AppModel>, Entity<AppSection>, &mut VisualTestContext) {
        crate::shell::pin_windows_motion(Some(false));
        cx.update(|cx| {
            crate::kit::init(cx);
            crate::shell::init(cx);
            // Motion on, as for the owner (`GPUI-SCREENS.md` section 5.6).
            cx.set_reduce_motion(false);
        });
        // The mock backend of `quiet_app` (its default; a screen file names no item of `fn8_ui`
        // outside the list of the gate).
        let model =
            cx.new(|cx| AppModel::new(quiet_app(Arc::new(Default::default())), Startup::Quiet, cx));
        let view_model = model.clone();
        let (view, cx) = cx.add_window_view(move |window, cx| {
            AppView::new(view_model, Route::settings(Some("app")), false, window, cx)
        });
        cx.run_until_parked();
        let section = cx.update(|_, cx| {
            let settings = view
                .read(cx)
                .screen_view(ScreenId::Settings)
                .cloned()
                .and_then(|view| view.downcast::<SettingsView>().ok())
                .expect("Settings");
            settings
                .read(cx)
                .section_of("App")
                .cloned()
                .and_then(|view| view.downcast::<AppSection>().ok())
                .expect("the section App")
        });
        (model, section, cx)
    }

    /// The text, the detail, the keys and the button of a snackbar.
    type Shown = (String, Option<String>, Vec<String>, Option<String>);

    fn snack(model: &Entity<AppModel>, cx: &mut VisualTestContext) -> Option<Shown> {
        cx.update(|_, cx| {
            model.read(cx).snack(cx).map(|snack| {
                (
                    snack.text.to_string(),
                    snack.detail.as_ref().map(ToString::to_string),
                    snack.keys.iter().map(ToString::to_string).collect(),
                    snack.action.as_ref().map(|action| action.label.to_string()),
                )
            })
        })
    }

    fn zip(copied: bool) -> LogExport {
        LogExport {
            path: PathBuf::from(r"C:\Users\Sam\Downloads\fn8-logs-2026-12-07-213004.zip"),
            bytes: 184_000,
            copied,
        }
    }

    #[gpui::test]
    fn a_done_export_shows_copied_or_saved_with_the_zip_and_folder(cx: &mut TestAppContext) {
        let (model, section, cx) = section(cx);
        for (copied, word, keys) in [
            (true, "Copied", vec!["Ctrl", "V"]),
            (false, "Saved", vec![]),
        ] {
            cx.update(|_, cx| {
                section.update(cx, |section, cx| {
                    assert!(section.exporter.start());
                    section.exported(Ok(zip(copied)), cx);
                });
            });
            cx.run_until_parked();
            let (text, detail, shown_keys, action) = snack(&model, cx).expect("a snackbar");
            assert_eq!(text, word);
            assert_eq!(detail.as_deref(), Some(zip_text(&zip(copied)).as_str()));
            assert_eq!(
                detail.as_deref(),
                Some("fn8-logs-2026-12-07-213004.zip · 184 kB")
            );
            assert_eq!(shown_keys, keys);
            assert_eq!(action.as_deref(), Some("Folder"));
            assert!(
                !cx.update(|_, cx| section.read(cx).exporter.running()),
                "at rest again"
            );
        }
    }

    #[gpui::test]
    fn a_failed_export_shows_the_bar_of_its_reason_until_the_section_hides(
        cx: &mut TestAppContext,
    ) {
        let (model, section, cx) = section(cx);
        let reasons = [
            (
                LogExportError::DiskFull,
                fn8_view::logs::log_failure(&LogExportError::DiskFull),
            ),
            (
                LogExportError::NoAccess,
                fn8_view::logs::log_failure(&LogExportError::NoAccess),
            ),
            (
                LogExportError::Other {
                    message: "zip: broken".into(),
                },
                fn8_view::logs::log_failure_message("zip: broken"),
            ),
        ];
        let before = snack(&model, cx);
        for (error, failure) in reasons {
            cx.update(|_, cx| {
                section.update(cx, |section, cx| {
                    assert!(section.exporter.start());
                    section.exported(Err(error), cx);
                });
            });
            cx.run_until_parked();
            let shown = cx.update(|_, cx| section.read(cx).exporter.view().failure.clone());
            assert_eq!(shown.as_ref(), Some(&failure));
            assert!(!cx.update(|_, cx| section.read(cx).exporter.running()));
            cx.simulate_accessibility_activation();
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let tree = cx
                .update(|window, _| window.debug_a11y_tree_json())
                .expect("a tree");
            assert!(
                tree.contains(&format!("\"{}\"", failure.title)),
                "the bar {} shows",
                failure.title
            );
        }
        assert_eq!(
            snack(&model, cx),
            before,
            "a failed export shows no snackbar"
        );
        // Another section: the bar goes away (spec section 19.6 rule 3).
        cx.update(|window, cx| {
            section.update(cx, |section, cx| Section::shown(section, false, window, cx));
        });
        assert_eq!(
            cx.update(|_, cx| section.read(cx).exporter.view().failure.clone()),
            None
        );
    }

    /// Show or hide the section, as Settings does at a change of the section.
    fn shown(section: &Entity<AppSection>, shown: bool, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            section.update(cx, |section, cx| Section::shown(section, shown, window, cx));
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn an_export_that_fails_while_another_section_shows_leaves_no_bar_at_the_return(
        cx: &mut TestAppContext,
    ) {
        let (_, section, cx) = section(cx);
        cx.update(|_, cx| section.update(cx, |section, _| assert!(section.exporter.start())));
        shown(&section, false, cx);
        cx.update(|_, cx| {
            section.update(cx, |section, cx| {
                section.exported(Err(LogExportError::DiskFull), cx);
            });
        });
        shown(&section, true, cx);
        assert_eq!(
            cx.update(|_, cx| section.read(cx).exporter.view().failure.clone()),
            None,
            "no bar at the return (spec section 19.6 rule 3)"
        );
        assert!(!cx.update(|_, cx| section.read(cx).exporter.running()));
    }

    #[gpui::test]
    fn the_bar_of_a_failed_export_has_8_px_above(cx: &mut TestAppContext) {
        let (_, section, cx) = section(cx);
        cx.update(|_, cx| {
            section.update(cx, |section, cx| {
                assert!(section.exporter.start());
                section.exported(Err(LogExportError::NoAccess), cx);
            });
        });
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let row = cx.debug_bounds("logs-row-box").expect("the row Logs");
        let bar = cx.debug_bounds("logs-failed-box").expect("the bar");
        assert_eq!(
            f32::from(bar.top() - row.bottom()),
            size::SPACE_2,
            "the gap between the row Logs and its bar"
        );
    }
}
