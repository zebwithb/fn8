//! The look of the Library (`Library.svelte` lines 717 to 998): the sidebar (the list tabs, the
//! games, the storage or the cap meter), the toolbar or the selection toolbar, the info bars,
//! the grid of the cards with its day headers, and the empty states.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use fn8_types::config::BufferMode;
use fn8_types::events::RecorderState;
use fn8_ui::{ClipList, ClipSort, ExportState, LibraryClip, QueuedExport};
use fn8_view::buffer::no_video_view;
use fn8_view::card_marks::{CardMarkFacts, card_mark, queue_state};
use fn8_view::disk::disk_bar;
use fn8_view::format::{clip_length, limit_mb, mb, storage_text, time_of_day};
use fn8_view::highlights::{empty_tip, lost_bar, turn_off};
use gpui::{
    AnyElement, App, Context, ElementId, Entity, EntityId, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Render, RenderImage, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, canvas, div,
    prelude::FluentBuilder as _, px,
};

use super::preview::{CardPlayer, Still, preview_video};
use super::{DaySection, LibraryView, NAME, card_focus, now_unix_ms};
use crate::icons::IconName;
use crate::kit::bars::{CapMeter, DiskBar, ProgressBar};
use crate::kit::card::{
    CARD_TEXT_HEIGHT, ClipCard, DAY_HEADER_HEIGHT, DayHeader, FitFoot, is_over,
};
use crate::kit::keycap::Keycap;
use crate::kit::lost_bar::LostBar;
use crate::kit::update_bar::UpdateBar;
use crate::kit::{
    Button, ButtonKind, GridSection, Help, Icon, IconButton, InfoBar, ListTabs, Mark, MarkKind,
    ScrollArea, Select, SizeBadge, StyleExt as _, TextInput, VirtualGrid, data, text,
};
use crate::shell::{Route, screen_root};
use crate::theme::{font, size, theme};

/// The help of `Storage` with a cap.
pub const TIP_CAP: &str =
    "Over the cap, fn8 moves the oldest clips to the Recycle Bin, but favorites stay.";
/// The help of `Storage` with no cap.
pub const TIP_NO_CAP: &str = "No storage cap is set, so fn8 never deletes clips.";
/// The help of the info bar `No frames`.
pub const TIP_NO_FRAMES: &str =
    "Set the game to borderless mode, because exclusive full screen can stop the capture.";
/// The help of the info bar of a recorder error.
pub const TIP_ERROR: &str = "fn8 cannot save clips now, but your saved clips are safe.";
/// The help of `Save failed`.
pub const TIP_SAVE_FAILED: &str =
    "fn8 cannot write to the clip folder, but the buffer is still on.";
/// The help of `Export failed`.
pub const TIP_EXPORT_FAILED: &str =
    "The encoder returned an error, and the original clip did not change.";
/// The help of `Over 20 MB`.
pub const TIP_OVER: &str =
    "Discord rejects this clip, but Fit makes a smaller copy and keeps the original.";

/// The sorts of the toolbar.
const SORTS: [(ClipSort, &str); 4] = [
    (ClipSort::Newest, "Newest"),
    (ClipSort::Oldest, "Oldest"),
    (ClipSort::Largest, "Largest"),
    (ClipSort::Smallest, "Smallest"),
];

/// What each card of 1 frame needs: the state of the screen at the time of the render.
struct CardCtx {
    view: WeakEntity<LibraryView>,
    view_id: EntityId,
    shown: Rc<Vec<LibraryClip>>,
    selected: HashSet<PathBuf>,
    hovered: Option<PathBuf>,
    focus_path: Option<PathBuf>,
    renaming: Option<(PathBuf, Entity<TextInput>)>,
    copied: Option<PathBuf>,
    new_paths: HashSet<PathBuf>,
    expiring: HashSet<PathBuf>,
    query: SharedString,
    fits: HashMap<PathBuf, FitFoot>,
    jobs: Vec<QueuedExport>,
    broken: HashSet<String>,
    /// The frames at 1 s of the cards with no thumbnail, by version.
    stills: HashMap<String, std::sync::Arc<RenderImage>>,
    cards: Rc<RefCell<HashMap<PathBuf, FocusHandle>>>,
    player: Option<Entity<CardPlayer>>,
    /// The cards that the grid builds in this frame.
    building: Rc<RefCell<HashSet<PathBuf>>>,
    offset_min: i32,
}

impl CardCtx {
    /// Run `f` on the view for a callback of a card.
    fn on(
        &self,
        f: impl Fn(&mut LibraryView, &mut Window, &mut Context<LibraryView>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        super::on_view(&self.view, f)
    }

    /// The card of `index` of the grid.
    fn card(&self, index: usize, cx: &mut App) -> AnyElement {
        let Some(clip) = self.shown.get(index).cloned() else {
            return div().into_any_element();
        };
        let path = clip.path.clone();
        self.building.borrow_mut().insert(path.clone());
        let focus = card_focus(&self.cards, &path, cx);
        let fit = self.fits.get(&path).copied();
        let queue = if fit.is_some() {
            None
        } else {
            queue_state(&path, &self.jobs)
        };
        let version = LibraryView::version(&clip);
        let mark = card_mark(CardMarkFacts {
            broken: self.broken.contains(&version),
            queue,
            edited: clip.edited.is_some(),
        });
        let still = clip
            .thumb
            .is_none()
            .then(|| self.stills.get(&version).cloned())
            .flatten();
        let preview = self
            .player
            .as_ref()
            .filter(|player| player.read(cx).path() == path)
            .map(|player| preview_video(player, self.view_id).into_any_element());
        let rename = self
            .renaming
            .as_ref()
            .filter(|(renaming, _)| *renaming == path)
            .map(|(_, input)| input.clone());
        let menu = LibraryView::menu_for(&clip, &self.view);
        let view = self.view.clone();
        let click_path = path.clone();
        let p = path.clone();
        let on_select = self.on(move |this, _, cx| this.toggle(&p, cx));
        let c = clip.clone();
        let on_favorite =
            self.on(move |this, window, cx| this.favorite(vec![c.clone()], window, cx));
        let p = path.clone();
        let on_copy = self.on(move |this, _, cx| this.copy(vec![p.clone()], cx));
        let c = clip.clone();
        let on_keep = self.on(move |this, window, cx| this.keep(vec![c.clone()], window, cx));
        let c = clip.clone();
        let on_fit = self.on(move |this, _, cx| this.fit(vec![c.clone()], cx));
        let p = path.clone();
        let on_cancel = self.on(move |this, _, cx| this.cancel_fit(&p, cx));
        let p = path.clone();
        let on_drag = self.on(move |this, window, cx| this.drag(&p, window, cx));
        let hover_view = self.view.clone();
        let hover_path = path.clone();
        ClipCard::new(
            ElementId::Name(format!("card-{index}").into()),
            clip,
            focus,
            self.offset_min,
        )
        .query(self.query.clone())
        .selected(self.selected.contains(&path))
        .selecting(!self.selected.is_empty())
        .expiring(self.expiring.contains(&path))
        .is_new(self.new_paths.contains(&path))
        .copied(self.copied.as_ref() == Some(&path))
        .focus_card(self.focus_path.as_ref() == Some(&path))
        .hovered(self.hovered.as_ref() == Some(&path))
        .mark(mark)
        .still(still)
        .fit(fit)
        .rename(rename)
        .preview(preview)
        .menu(menu)
        .on_click(move |event, window, cx| {
            let modifiers = event.modifiers();
            view.update(cx, |this, cx| {
                this.click_card(&click_path, modifiers, window, cx)
            })
            .ok();
        })
        .on_select(on_select)
        .on_favorite(on_favorite)
        .on_copy(on_copy)
        .on_keep(on_keep)
        .on_fit(on_fit)
        .on_cancel_fit(on_cancel)
        .on_drag(on_drag)
        .on_hover(move |on, window, cx| {
            hover_view
                .update(cx, |this, cx| this.hover(&hover_path, on, window, cx))
                .ok();
        })
        .into_any_element()
    }
}

impl Render for LibraryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        screen_root(NAME, &self.focus)
            .on_action(cx.listener(Self::on_edit))
            .on_action(cx.listener(Self::on_toggle))
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(Self::on_keep))
            .on_action(cx.listener(Self::on_favorite))
            .on_action(cx.listener(Self::on_rename))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_select_all))
            .on_action(cx.listener(Self::on_undo))
            .on_action(cx.listener(Self::on_switch_list))
            .on_action(cx.listener(Self::on_search))
            .on_action(cx.listener(Self::on_clear))
            .on_action(cx.listener(Self::on_left))
            .on_action(cx.listener(Self::on_right))
            .on_action(cx.listener(Self::on_up))
            .on_action(cx.listener(Self::on_down))
            .on_action(cx.listener(Self::on_first))
            .on_action(cx.listener(Self::on_last))
            .on_action(cx.listener(Self::on_select_left))
            .on_action(cx.listener(Self::on_select_right))
            .on_action(cx.listener(Self::on_select_up))
            .on_action(cx.listener(Self::on_select_down))
            .on_action(cx.listener(Self::on_select_first))
            .on_action(cx.listener(Self::on_select_last))
            .on_action(cx.listener(Self::on_page_up))
            .on_action(cx.listener(Self::on_page_down))
            .flex()
            .flex_row()
            .min_h_0()
            .child(self.sidebar(window, cx))
            .child(self.main_area(window, cx))
    }
}

impl LibraryView {
    /// The sidebar (`.sidebar`): the list tabs, the games, the storage or the cap meter.
    fn sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let list = self.list(cx);
        let tabs = self.tabs(cx);
        let view = cx.weak_entity();
        let lists = tabs.then(|| {
            let clips = self.storage.as_ref().map_or(0, |s| s.clip_count);
            let highlights = self.usage.as_ref().map_or(0, |u| u.clip_count);
            ListTabs::new(
                "lists",
                vec![
                    (ClipList::Clips, "Clips".into(), clips.to_string().into()),
                    (
                        ClipList::Highlights,
                        "Highlights".into(),
                        highlights.to_string().into(),
                    ),
                ],
                list,
            )
            .on_select(move |next, _, cx| {
                let next = *next;
                view.update(cx, |this, cx| this.show_list(next, cx)).ok();
            })
        });
        let bottom = match (&self.usage, &self.storage) {
            (Some(usage), _) if list == ClipList::Highlights => {
                CapMeter::new("cap", usage.used_bytes, usage.cap_bytes).into_any_element()
            }
            (_, Some(storage)) => {
                let tip = if storage.cap_bytes.is_some() {
                    TIP_CAP
                } else {
                    TIP_NO_CAP
                };
                div()
                    .id("storage")
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .mt_auto()
                    .px(px(size::SPACE_4))
                    .py(px(size::SPACE_3))
                    .border_t(px(size::LINE))
                    .border_color(c.stroke)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(size::SPACE_2))
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION_STRONG)
                            .child(text("storage-label", "STORAGE"))
                            .child(Help::new("storage-help", "Storage", tip).up()),
                    )
                    .child(data(
                        "storage-text",
                        storage_text(storage.used_bytes, storage.cap_bytes),
                    ))
                    .when_some(storage.cap_bytes, |el, cap| {
                        let percent = if cap > 0 {
                            (storage.used_bytes as f64 / cap as f64 * 100.0).min(100.0)
                        } else {
                            0.0
                        };
                        el.child(ProgressBar::new("storage-bar", "Storage", percent))
                    })
                    .into_any_element()
            }
            _ => div().into_any_element(),
        };
        div()
            .id("sidebar")
            .role(Role::Group)
            .aria_label(if tabs { "Lists and games" } else { "Games" })
            .flex()
            .flex_col()
            .flex_none()
            .w(px(size::SIDEBAR_WIDTH))
            .h_full()
            .border_r(px(size::LINE))
            .border_color(c.stroke)
            .bg(c.surface)
            .children(lists)
            .child(self.games_list(window, cx))
            .child(bottom)
            .into_any_element()
    }

    /// The game list (`.sidebar-section`): `All games` and each game, most clips first. 1 Tab
    /// stop; Up and Down move.
    fn games_list(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let current = self.library(cx).game.clone();
        let mut rows: Vec<(Option<String>, usize)> = vec![(None, self.all.len())];
        rows.extend(
            self.games()
                .into_iter()
                .map(|(name, count)| (Some(name), count)),
        );
        let ring_focus = self.games_focus.clone();
        let items: Vec<AnyElement> = rows
            .into_iter()
            .enumerate()
            .map(|(index, (game, count))| {
                let on = game == current;
                let name: SharedString = game
                    .clone()
                    .unwrap_or_else(|| "All games".to_owned())
                    .into();
                let label = match &game {
                    Some(name) => data(("game-name", index), name.clone()).into_any_element(),
                    None => text("game-all", "All games").into_any_element(),
                };
                let ring = on
                    .then(|| {
                        crate::kit::focus_ring(&ring_focus, 0.0, crate::kit::Look::Rest, window, cx)
                    })
                    .flatten();
                let focus = self.games_focus.clone();
                let view = cx.weak_entity();
                let id = ElementId::NamedInteger("game".into(), index as u64);
                div()
                    .id(id.clone())
                    .debug_selector(|| id.to_string())
                    .role(Role::ListBoxOption)
                    .aria_label(name)
                    .aria_selected(on)
                    .relative()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(size::SPACE_2))
                    .h(px(size::CONTROL_HEIGHT))
                    .pl(px(size::SPACE_4 - size::LINE_STRONG))
                    .pr(px(size::SPACE_4))
                    .border_l(px(size::LINE_STRONG))
                    .border_color(if on {
                        c.text
                    } else {
                        crate::kit::transparent()
                    })
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .map(|el| {
                        if on {
                            el.bg(c.selected)
                                .text_color(c.text)
                                .font_weight(gpui::FontWeight::BOLD)
                        } else {
                            el.text_color(c.text_secondary)
                                .hover(|s| s.bg(c.surface_hover).text_color(c.text))
                        }
                    })
                    .on_click(move |_, window, cx| {
                        window.focus(&focus, cx);
                        let game = game.clone();
                        view.update(cx, |this, cx| {
                            this.update_library(|library| library.game = game, cx)
                        })
                        .ok();
                    })
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(label),
                    )
                    .child(
                        div()
                            .text_color(c.text_tertiary)
                            .type_style(font::CAPTION)
                            .font_weight(gpui::FontWeight::NORMAL)
                            .child(data(("game-count", index), count.to_string())),
                    )
                    .children(ring)
                    .into_any_element()
            })
            .collect();
        let view = cx.weak_entity();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .pt(px(size::SPACE_3))
            .pb(px(size::SPACE_1))
            .child(
                div()
                    .px(px(size::SPACE_4))
                    .pb(px(size::SPACE_1))
                    .text_color(c.text_secondary)
                    .type_style(font::CAPTION_STRONG)
                    .child(text("games-label", "GAMES")),
            )
            .child(
                ScrollArea::new("games-scroll")
                    .track(&self.games_scroll)
                    .child(
                        div()
                            .id("games")
                            .debug_selector(|| "games".to_owned())
                            .role(Role::ListBox)
                            .aria_label("Games")
                            .key_context(crate::kit::CONTROL)
                            .track_focus(&self.games_focus)
                            .flex()
                            .flex_col()
                            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                                let step = match crate::kit::key(event) {
                                    Some("down") => 1,
                                    Some("up") => -1,
                                    _ => return,
                                };
                                cx.stop_propagation();
                                view.update(cx, |this, cx| this.step_game(step, cx)).ok();
                            })
                            .children(items),
                    ),
            )
            .into_any_element()
    }

    /// The main part (`.library-main`): the toolbar, the info bars and the grid, or an empty
    /// list.
    fn main_area(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let list = self.list(cx);
        let main = div()
            .id("library-main")
            .role(Role::Group)
            .aria_label(if list == ClipList::Highlights {
                "Highlights"
            } else {
                "Clips"
            })
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full();
        if self.loaded && self.all.is_empty() {
            let empty = if list == ClipList::Highlights {
                self.empty_highlights(cx)
            } else {
                self.empty_clips(cx)
            };
            return main
                .children(self.disk_bar(cx))
                .child(empty)
                .when(list == ClipList::Highlights, |el| {
                    el.children(self.lost_bar(cx))
                })
                .into_any_element();
        }
        main.child(self.toolbar(cx))
            .children(self.status_bars(cx))
            .children(self.disk_bar(cx))
            .children(self.lost_bar(cx))
            .children(self.update_bar(cx))
            .child(self.grid_area(window, cx))
            .into_any_element()
    }

    /// An info bar of the main part: 12 px above it, 16 px at the sides.
    fn bar_box(bar: impl IntoElement) -> AnyElement {
        div()
            .flex_none()
            .mt(px(size::SPACE_3))
            .mx(px(size::SPACE_4))
            .child(bar)
            .into_any_element()
    }

    /// `Disk low` or `Disk full`.
    fn disk_bar(&self, cx: &App) -> Option<AnyElement> {
        let status = self.model.read(cx).status(cx).flatten();
        let view = disk_bar(status)?;
        let app = self.app.clone();
        Some(Self::bar_box(DiskBar::new(
            "disk",
            view,
            move |window, cx| {
                app.update(cx, |app, cx| {
                    app.navigate(Route::settings(Some("storage")), window, cx)
                });
            },
        )))
    }

    /// `No detection` of the highlights.
    fn lost_bar(&self, cx: &App) -> Option<AnyElement> {
        let model = self.model.read(cx);
        let status = model.status(cx).flatten();
        let view = lost_bar(
            status.map(|status| &status.highlights),
            model.config(cx).map(|config| &config.highlights),
            self.offset_min,
        )?;
        let model = self.model.clone();
        Some(Self::bar_box(LostBar::new(
            "lost",
            view,
            move |game, _, cx| {
                let game = game.to_owned();
                model.update(cx, |model, cx| {
                    model.update_config(
                        |config| config.highlights = turn_off(&config.highlights, &game),
                        cx,
                    )
                });
            },
        )))
    }

    /// `Update ready` or `Downloading`.
    fn update_bar(&self, cx: &App) -> Option<AnyElement> {
        let state = self.model.read(cx).update(cx).clone();
        let online = state.found.as_ref()?.package.is_none();
        let (install, cancel) = (self.model.clone(), self.model.clone());
        Some(Self::bar_box(UpdateBar::new(
            "update",
            &state,
            move |_, cx| install.update(cx, |model, cx| model.install(online, cx)),
            move |_, cx| cancel.update(cx, |model, cx| model.cancel_install(cx)),
        )))
    }

    /// The info bars of the recorder, a save, a Fit and a clip over its limit, in the order of
    /// `Library.svelte` (the first that applies).
    fn status_bars(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = theme(cx).colors;
        let model = self.model.read(cx);
        let status = model.status(cx).flatten().cloned();
        let error_at = model.error_at(cx);
        let view = cx.weak_entity();
        if let Some(status) = status.filter(|status| status.state == RecorderState::Error) {
            let error = status.error.clone().unwrap_or_default();
            if error.to_lowercase().contains("no frames") {
                return vec![Self::bar_box(
                    InfoBar::new("no-frames", MarkKind::Warning, "No frames").tip(TIP_NO_FRAMES),
                )];
            }
            let at = time_of_day(error_at.unwrap_or_else(now_unix_ms), self.offset_min);
            let mode = match status.buffer_mode {
                BufferMode::Off => BufferMode::On,
                mode => mode,
            };
            let retry = {
                let view = view.clone();
                Button::new("retry", "Retry")
                    .kind(ButtonKind::Primary)
                    .on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| this.retry(mode, cx)).ok();
                    })
            };
            if let Some(bar) = no_video_view(Some(&status), &at) {
                let app = self.app.clone();
                let model = self.model.clone();
                return vec![Self::bar_box(
                    InfoBar::new("no-video", MarkKind::Error, bar.title)
                        .title_is_data()
                        .detail(bar.detail)
                        .tip(bar.tip)
                        .action(retry)
                        .action(Button::new("pc-check", "PC check").on_click(
                            move |_, window, cx| {
                                app.update(cx, |app, cx| {
                                    app.navigate(Route::settings(Some("pc-check")), window, cx)
                                });
                                model.update(cx, |model, cx| model.run_pc_check(cx));
                            },
                        )),
                )];
            }
            let details = {
                let view = view.clone();
                Button::new("details", "Details")
                    .expanded(self.show_details)
                    .on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| {
                            this.show_details = !this.show_details;
                            cx.notify();
                        })
                        .ok();
                    })
            };
            let title = status.error.clone().unwrap_or_else(|| "Error".to_owned());
            let mut bars = vec![Self::bar_box(
                InfoBar::new("recorder-error", MarkKind::Error, title)
                    .title_is_data()
                    .tip(TIP_ERROR)
                    .action(retry)
                    .action(details),
            )];
            if self.show_details {
                bars.push(
                    div()
                        .id("details")
                        .flex_none()
                        .mt(px(size::SPACE_2))
                        .mx(px(size::SPACE_4))
                        .py(px(size::SPACE_2))
                        .px(px(size::SPACE_3))
                        .border(px(size::LINE))
                        .border_color(c.stroke_control)
                        .bg(c.surface)
                        .text_color(c.text_secondary)
                        .type_style(font::CAPTION)
                        .child(data("details-encoder", status.encoder.clone()))
                        .child(data("details-error", error))
                        .into_any_element(),
                );
            }
            return bars;
        }
        if let Some(message) = &self.save_error {
            let app = self.app.clone();
            return vec![Self::bar_box(
                InfoBar::new("save-failed", MarkKind::Error, "Save failed")
                    .detail(message.clone())
                    .tip(TIP_SAVE_FAILED)
                    .action(
                        Button::new("change-folder", "Change folder")
                            .kind(ButtonKind::Primary)
                            .on_click(move |_, window, cx| {
                                app.update(cx, |app, cx| {
                                    app.navigate(Route::settings(Some("storage")), window, cx)
                                });
                            }),
                    ),
            )];
        }
        if let Some(failed) = self.fit_error.clone() {
            return vec![Self::bar_box(
                InfoBar::new("export-failed", MarkKind::Error, "Export failed")
                    .tip(TIP_EXPORT_FAILED)
                    .action(Button::new("fit-retry", "Retry").on_click(move |_, _, cx| {
                        let failed = failed.clone();
                        view.update(cx, |this, cx| this.fit(vec![failed], cx)).ok();
                    })),
            )];
        }
        if let Some(over) = self.over_notice.clone() {
            let limit = limit_mb(over.limit_bytes.unwrap_or(0));
            let detail = format!(
                "{} · {} · {} MB",
                over.game,
                time_of_day(over.created_unix_ms, self.offset_min),
                mb(over.bytes)
            );
            return vec![Self::bar_box(
                InfoBar::new("over", MarkKind::Warning, format!("Over {limit} MB"))
                    .detail(detail)
                    .tip(TIP_OVER)
                    .action(
                        Button::new("over-fit", "Fit")
                            .kind(ButtonKind::Primary)
                            .aria(format!("Fit {limit} MB"))
                            .on_click(move |_, _, cx| {
                                let over = over.clone();
                                view.update(cx, |this, cx| this.fit(vec![over], cx)).ok();
                            }),
                    ),
            )];
        }
        Vec::new()
    }

    /// `Retry` of an error bar: ask the recorder for the mode that the user selected again
    /// (`On` after an `Off`), which restarts the buffer.
    fn retry(&mut self, mode: BufferMode, cx: &mut Context<Self>) {
        let task = self
            .model
            .read(cx)
            .call(cx, move |app| app.set_buffer_mode(mode));
        let model = self.model.clone();
        cx.spawn(async move |_, cx| {
            let result = task.await;
            model.update(cx, |model, cx| {
                if result.is_ok() {
                    model.refresh_status(cx);
                }
            });
        })
        .detach();
    }

    /// The toolbar (`.toolbar`), or the selection toolbar while a clip is selected.
    fn toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let list = self.list(cx);
        let bar = div()
            .id("toolbar")
            .role(Role::Toolbar)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .h(px(size::TOOLBAR_HEIGHT))
            .px(px(size::SPACE_4))
            .border_b(px(size::LINE))
            .whitespace_nowrap();
        if !self.selected.is_empty() {
            return self
                .selection_toolbar(bar, list, cx)
                .border_color(c.text)
                .bg(c.selected)
                .into_any_element();
        }
        let library = self.library(cx).clone();
        let view = cx.weak_entity();
        let search = div()
            .flex()
            .items_center()
            .gap(px(size::SPACE_2))
            .child(
                div()
                    .text_color(c.text_tertiary)
                    .type_style(font::CAPTION)
                    .child(data("search-key", "/")),
            )
            .child(div().w(px(240.0)).child(self.search_input(cx).clone()));
        let sorts = SORTS
            .iter()
            .map(|(sort, name)| (*sort, SharedString::from(*name)))
            .collect();
        let sort_view = view.clone();
        let sort =
            Select::new("sort", "Sort", sorts, library.sort).on_change(move |sort, _, cx| {
                let sort = *sort;
                sort_view
                    .update(cx, |this, cx| {
                        this.update_library(|library| library.sort = sort, cx)
                    })
                    .ok();
            });
        let filter = if list == ClipList::Clips {
            let count = self
                .all
                .iter()
                .filter(|clip| clip.favorite)
                .filter(|clip| library.game.as_ref().is_none_or(|game| clip.game == *game))
                .count();
            let on = library.favorites_only;
            let view = view.clone();
            Some(
                Button::new("favorites", count.to_string())
                    .icon(if on {
                        IconName::Star
                    } else {
                        IconName::StarOff
                    })
                    .pressed(on)
                    .aria("Favorites only")
                    .title("Favorites only")
                    .on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| {
                            this.update_library(|library| library.favorites_only = !on, cx)
                        })
                        .ok();
                    })
                    .into_any_element(),
            )
        } else if !self.expiring.is_empty() {
            let on = library.expires_only;
            let view = view.clone();
            Some(
                Button::new("expires", "Expires next")
                    .pressed(on)
                    .title("Only the clips that expire next")
                    .extra(data("expires-count", self.expiring.len().to_string()))
                    .on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| {
                            this.update_library(|library| library.expires_only = !on, cx);
                            this.recompute(cx);
                            cx.notify();
                        })
                        .ok();
                    })
                    .into_any_element(),
            )
        } else {
            None
        };
        let count = (!library.query.trim().is_empty() || library.expires_only).then(|| {
            div()
                .flex()
                .items_center()
                .ml_auto()
                .px(px(size::SPACE_2))
                .text_color(c.text_secondary)
                .type_style(font::CAPTION)
                .child(data(
                    "found-count",
                    format!("{}/{}", self.shown.len(), self.all.len()),
                ))
        });
        bar.aria_label(if list == ClipList::Highlights {
            "Highlights"
        } else {
            "Clips"
        })
        .border_color(c.stroke)
        .child(search)
        .child(sort)
        .children(filter)
        .children(count)
        .into_any_element()
    }

    /// The selection toolbar (`.toolbar--selection`): the count, the size, then the actions
    /// of the list.
    fn selection_toolbar(
        &self,
        bar: gpui::Stateful<gpui::Div>,
        list: ClipList,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let c = theme(cx).colors;
        let selection = self.selection();
        let bytes: u64 = selection.iter().map(|clip| clip.bytes).sum();
        let over: Vec<LibraryClip> = selection.iter().filter(|c| is_over(c)).cloned().collect();
        let view = cx.weak_entity();
        let count = div()
            .flex()
            .items_center()
            .gap(px(size::SPACE_2))
            .h(px(size::CONTROL_HEIGHT))
            .px(px(size::SPACE_3))
            .bg(c.inv)
            .text_color(c.on_inv)
            .type_style(font::BODY_STRONG)
            .child(data("selected-count", selection.len().to_string()))
            .child(text("selected-word", "selected"));
        let size_text = div()
            .px(px(size::SPACE_2))
            .text_color(c.text_secondary)
            .type_style(font::CAPTION)
            .child(data("selected-size", format!("{} MB", mb(bytes))));
        let act =
            |f: fn(&mut LibraryView, Vec<LibraryClip>, &mut Window, &mut Context<LibraryView>)| {
                let view = view.clone();
                move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    view.update(cx, |this, cx| {
                        let selection = this.selection();
                        f(this, selection, window, cx);
                    })
                    .ok();
                }
            };
        let copy = {
            let view = view.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                view.update(cx, |this, cx| {
                    let paths = this
                        .selection()
                        .into_iter()
                        .map(|clip| clip.meta.path)
                        .collect();
                    this.copy(paths, cx);
                })
                .ok();
            }
        };
        let delete = IconButton::new("delete-selection", IconName::Bin, "Delete")
            .title("Delete (Del)")
            .on_click(act(LibraryView::remove));
        let clear = {
            let view = view.clone();
            IconButton::new("clear-selection", IconName::Cross, "Clear selection")
                .quiet()
                .title("Clear selection (Esc)")
                .on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| this.clear_selection(cx)).ok();
                })
        };
        let end = div().flex().items_center().gap(px(size::SPACE_2)).ml_auto();
        let bar = bar
            .aria_label("Selected clips")
            .child(count)
            .child(size_text);
        if list == ClipList::Highlights {
            return bar
                .child(
                    Button::new("keep-selection", "Keep")
                        .kind(ButtonKind::Primary)
                        .hint("K")
                        .on_click(act(LibraryView::keep)),
                )
                .child(
                    Button::new("copy-selection", "Copy")
                        .hint("Ctrl+C")
                        .on_click(copy),
                )
                .child(delete)
                .child(end.child(clear));
        }
        let all_favorite = selection.iter().all(|clip| clip.favorite);
        let favorite_name = if all_favorite {
            "Unfavorite"
        } else {
            "Favorite"
        };
        let fit_view = view.clone();
        bar.when(!over.is_empty(), |el| {
            el.child(
                SizeBadge::new("selection-over", over.len().to_string(), Some(true))
                    .title("Clips over their limit"),
            )
        })
        .child(
            Button::new("copy-selection", "Copy")
                .kind(ButtonKind::Primary)
                .hint("Ctrl+C")
                .on_click(copy),
        )
        .child(
            IconButton::new(
                "favorite-selection",
                if all_favorite {
                    IconName::Star
                } else {
                    IconName::StarOff
                },
                favorite_name,
            )
            .title(format!("{favorite_name} (F)"))
            .on_click(act(LibraryView::favorite)),
        )
        .child(
            Button::new("fit-selection", "Fit")
                .title("Fit each selected clip that is over its limit")
                .disabled(over.is_empty())
                .on_click(move |_, _, cx| {
                    fit_view
                        .update(cx, |this, cx| {
                            let over = this.selection().into_iter().filter(is_over).collect();
                            this.fit(over, cx);
                        })
                        .ok();
                }),
        )
        .child(delete)
        .child(end.child(clear))
    }

    /// The grid (`.clip-scroll`): `No match`, the day headers and the cards.
    fn grid_area(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let list = self.list(cx);
        let library = self.library(cx).clone();
        let no_match = (self.loaded && self.shown.is_empty()).then(|| {
            let view = cx.weak_entity();
            div()
                .flex()
                .items_center()
                .gap(px(size::SPACE_2))
                .py(px(size::SPACE_6))
                .text_color(c.text_secondary)
                .child(Mark::new("no-match-mark", MarkKind::Info))
                .child(text("no-match", "No match"))
                .child(
                    Button::new("clear-filters", "Clear").on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| this.clear_filters(cx)).ok();
                    }),
                )
        });
        let sections: Vec<GridSection> = self
            .sections
            .iter()
            .map(|section| match section.label {
                Some(_) => GridSection::with_header(section.count),
                None => GridSection::plain(section.count),
            })
            .collect();
        let headers: Rc<Vec<DaySection>> = Rc::new(self.sections.clone());
        let jobs = self.model.read(cx).jobs(cx).to_vec();
        let fits = self
            .fits
            .iter()
            .map(|(path, fit)| {
                let foot = fit
                    .id
                    .and_then(|id| jobs.iter().find(|job| job.id == id))
                    .map_or(FitFoot::Queued, |job| match job.state {
                        ExportState::Queued => FitFoot::Queued,
                        ExportState::Running {
                            done_ms, total_ms, ..
                        } if total_ms > 0 => {
                            FitFoot::Part(f64::from(done_ms) / f64::from(total_ms))
                        }
                        _ => FitFoot::Part(0.0),
                    });
                (path.clone(), foot)
            })
            .collect();
        let ctx = Rc::new(CardCtx {
            view: cx.weak_entity(),
            view_id: cx.entity_id(),
            shown: Rc::clone(&self.shown),
            selected: self.selected.clone(),
            hovered: self.hovered.clone(),
            focus_path: library.focus_path.clone(),
            renaming: self
                .renaming
                .clone()
                .map(|path| (path, self.rename.clone())),
            copied: self.copied.clone(),
            new_paths: self.new_paths.keys().cloned().collect(),
            expiring: self.expiring.clone(),
            query: library.query.clone().into(),
            fits,
            jobs,
            broken: self.broken.clone(),
            stills: self
                .stills
                .iter()
                .filter_map(|(version, still)| match still {
                    Still::Ready(image) => Some((version.clone(), image.clone())),
                    _ => None,
                })
                .collect(),
            cards: Rc::clone(&self.cards),
            player: self.player.clone(),
            building: Rc::clone(&self.building),
            offset_min: self.offset_min,
        });
        let paths: Rc<Vec<SharedString>> = Rc::new(
            self.shown
                .iter()
                .map(|clip| clip.path.display().to_string().into())
                .collect(),
        );
        let _ = window;
        // After the grid laid out its rows in this frame: the cards it built are the cards in
        // view. The preview of a card that scrolled away ends in this frame, not 1 render late.
        let (building, in_view, view) = (
            Rc::clone(&self.building),
            Rc::clone(&self.in_view),
            cx.weak_entity(),
        );
        let after_grid = canvas(
            move |_, window, cx| {
                let built = std::mem::take(&mut *building.borrow_mut());
                *in_view.borrow_mut() = built;
                let view = view.clone();
                window.defer(cx, move |window, cx| {
                    view.update(cx, |this, cx| this.grid_drawn(window, cx)).ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        let grid = VirtualGrid::new("grid", sections, self.cache.clone(), move |index, _, cx| {
            ctx.card(index, cx)
        })
        .header(DAY_HEADER_HEIGHT, move |section, _, _| {
            let day = headers.get(section);
            DayHeader::new(
                ElementId::NamedInteger("day".into(), section as u64),
                day.and_then(|day| day.label.clone()).unwrap_or_default(),
                day.map_or(0, |day| day.count),
            )
            .into_any_element()
        })
        .card_extra(CARD_TEXT_HEIGHT)
        .key(move |index| {
            ElementId::Name(
                paths
                    .get(index)
                    .cloned()
                    .unwrap_or_else(|| format!("card-{index}").into()),
            )
        })
        .track(&self.grid);
        div()
            .id("clip-scroll")
            .role(Role::ListBox)
            .aria_label(if list == ClipList::Highlights {
                "Highlights"
            } else {
                "Clips"
            })
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .pl(px(size::SPACE_4))
            .pr(px(size::SPACE_4))
            .pb(px(size::SPACE_4))
            .children(no_match)
            .child(grid)
            .child(after_grid)
            .into_any_element()
    }

    /// The empty list Clips (spec section 5.8): the large save key, `No clips yet` and `Test`.
    fn empty_clips(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let config = self.model.read(cx).config(cx);
        let key = config.map_or_else(
            || "F8".to_owned(),
            |config| config.hotkey.save_chord().label(),
        );
        let seconds = config.map_or(30, |config| config.clip.seconds);
        let tip = format!(
            "Press {key} in a game to save the last {} here.",
            clip_length(seconds)
        );
        let app = self.app.clone();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(size::SPACE_4))
            .child(Keycap::new("empty-key", key.clone()).hero())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .text_color(c.text_secondary)
                    .child(text("empty-line", "No clips yet"))
                    .child(Help::new("empty-help", "No clips yet", tip)),
            )
            .child(
                Button::new("test-key", format!("Test {key}")).on_click(move |_, window, cx| {
                    app.update(cx, |app, cx| {
                        app.navigate(
                            Route::Settings {
                                section: Some("save".into()),
                                test: true,
                                change: false,
                            },
                            window,
                            cx,
                        )
                    });
                }),
            )
            .into_any_element()
    }

    /// The empty list Highlights: the symbol of a highlight, `No highlights yet` and its help.
    fn empty_highlights(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(size::SPACE_4))
            .child(Icon::new(IconName::Highlight, c.text_tertiary).size(64.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .text_color(c.text_secondary)
                    .child(text("empty-line", "No highlights yet"))
                    .child(Help::new(
                        "empty-help",
                        "No highlights yet",
                        empty_tip(&self.detectors),
                    )),
            )
            .into_any_element()
    }
}
