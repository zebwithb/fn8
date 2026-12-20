//! The look of the Library (`Library.svelte` lines 717 to 998): the sidebar (the list tabs, the
//! games, the storage or the cap meter), the toolbar or the selection toolbar, the info bars,
//! the grid of the cards with its day headers, and the empty states.
//!
//! Each card in view is a [`CardView`]: a cached view that takes the values it shows
//! ([`CardProps`]) at each change of the screen and draws again only when they differ, so a
//! picture of the hover preview, a hover or a percent of a job draws 1 card, not the grid. A
//! render reads the state of the screen in place: it copies no clip, no selection and no job
//! list.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use fn8_player::{Player, video};
use fn8_types::config::BufferMode;
use fn8_ui::{ClipList, ClipSort, LibraryClip};
use fn8_view::card_marks::CardMark;
use fn8_view::format::{clip_length, limit_mb, mb, storage_text, time_of_day};
use fn8_view::highlights::{empty_tip, turn_off};
use gpui::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, RenderImage,
    Role, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled as _,
    Subscription, WeakEntity, Window, canvas, div, prelude::FluentBuilder as _, px,
};

use super::{DaySection, ErrorShown, LibraryView, NAME, card_focus};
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
    MenuHandle, ScrollArea, Select, SizeBadge, StyleExt as _, TextInput, VirtualGrid, data, text,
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

/// The values that 1 card shows (`LibraryView::card_props`). Two values are equal when the
/// card would draw the same: the clip, the pictures and the entities compare by identity.
#[derive(Clone)]
pub(super) struct CardProps {
    pub(super) index: usize,
    pub(super) clip: Rc<LibraryClip>,
    pub(super) offset_min: i32,
    pub(super) query: SharedString,
    pub(super) selected: bool,
    pub(super) selecting: bool,
    pub(super) expiring: bool,
    pub(super) is_new: bool,
    pub(super) copied: bool,
    pub(super) ring: bool,
    pub(super) hovered: bool,
    pub(super) mark: Option<CardMark>,
    pub(super) still: Option<Arc<RenderImage>>,
    pub(super) fit: Option<FitFoot>,
    pub(super) rename: Option<Entity<TextInput>>,
    pub(super) preview: Option<Entity<Player>>,
}

impl PartialEq for CardProps {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
            && Rc::ptr_eq(&self.clip, &other.clip)
            && self.offset_min == other.offset_min
            && self.query == other.query
            && self.selected == other.selected
            && self.selecting == other.selecting
            && self.expiring == other.expiring
            && self.is_new == other.is_new
            && self.copied == other.copied
            && self.ring == other.ring
            && self.hovered == other.hovered
            && self.mark == other.mark
            && match (&self.still, &other.still) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (a, b) => a.is_none() && b.is_none(),
            }
            && self.fit == other.fit
            && self.rename == other.rename
            && self.preview == other.preview
    }
}

/// 1 card of the grid, a cached view: it follows the screen and draws again only when a value
/// that it shows changes. The picture of its hover preview draws this view only.
pub struct CardView {
    library: WeakEntity<LibraryView>,
    path: Rc<Path>,
    focus: FocusHandle,
    /// The menu of the card with the focus ring (Shift+F10).
    menu: MenuHandle,
    /// The thumbnail files that did not load (the screen loads the frame at 1 s for them).
    failed_thumbs: Rc<RefCell<HashSet<PathBuf>>>,
    props: CardProps,
    draws: u64,
    _follow: Subscription,
}

impl CardView {
    /// The view of the card of `path` with `props`.
    fn new(
        library: &Entity<LibraryView>,
        path: Rc<Path>,
        focus: FocusHandle,
        menu: MenuHandle,
        failed_thumbs: Rc<RefCell<HashSet<PathBuf>>>,
        props: CardProps,
        cx: &mut Context<Self>,
    ) -> Self {
        let follow = cx.observe(library, |card, library, cx| {
            if let Some(props) = library.read(cx).card_props(&card.path, cx)
                && props != card.props
            {
                card.props = props;
                cx.notify();
            }
        });
        Self {
            library: library.downgrade(),
            path,
            focus,
            menu,
            failed_thumbs,
            props,
            draws: 0,
            _follow: follow,
        }
    }

    /// The count of the draws of the card.
    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// The clip that the card draws (the clip of the list of the screen).
    pub fn clip(&self) -> Rc<LibraryClip> {
        Rc::clone(&self.props.clip)
    }

    /// A callback of the card on the Library.
    fn on(
        &self,
        f: impl Fn(&mut LibraryView, &mut Window, &mut Context<LibraryView>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) + 'static {
        super::on_view(&self.library, f)
    }
}

impl Render for CardView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        let props = &self.props;
        let clip = &props.clip;
        let path = &self.path;
        let p = path.clone();
        let on_click = {
            let view = self.library.clone();
            move |event: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                let modifiers = event.modifiers();
                view.update(cx, |this, cx| this.click_card(&p, modifiers, window, cx))
                    .ok();
            }
        };
        let p = path.clone();
        let on_press = self.on(move |this, _, cx| this.set_ring(&p, cx));
        let p = path.clone();
        let on_select = self.on(move |this, _, cx| this.select_click(&p, cx));
        let c = Rc::clone(clip);
        let on_favorite = self
            .on(move |this, window, cx| this.favorite(vec![LibraryClip::clone(&c)], window, cx));
        let p = path.clone();
        let on_copy = self.on(move |this, _, cx| this.copy(vec![p.to_path_buf()], cx));
        let c = Rc::clone(clip);
        let on_keep =
            self.on(move |this, window, cx| this.keep(vec![LibraryClip::clone(&c)], window, cx));
        let c = Rc::clone(clip);
        let on_fit = self.on(move |this, _, cx| this.fit(vec![LibraryClip::clone(&c)], cx));
        let p = path.clone();
        let on_cancel = self.on(move |this, _, cx| this.cancel_fit(&p, cx));
        let p = path.clone();
        let on_drag = self.on(move |this, window, cx| this.drag(&p, window, cx));
        let hover = {
            let view = self.library.clone();
            let p = path.clone();
            move |on: bool, window: &mut Window, cx: &mut App| {
                view.update(cx, |this, cx| this.hover(&p, on, window, cx))
                    .ok();
            }
        };
        let closed = {
            let view = self.library.clone();
            let p = path.clone();
            move |ran: bool, window: &mut Window, cx: &mut App| {
                view.update(cx, |this, cx| this.menu_closed(&p, ran, window, cx))
                    .ok();
            }
        };
        let failed = {
            let failed = Rc::clone(&self.failed_thumbs);
            let c = Rc::clone(clip);
            move || {
                if let Some(thumb) = &c.thumb {
                    failed.borrow_mut().insert(thumb.clone());
                }
            }
        };
        ClipCard::new(
            ElementId::Name(format!("card-{}", props.index).into()),
            Rc::clone(clip),
            self.focus.clone(),
            props.offset_min,
        )
        .query(props.query.clone())
        .selected(props.selected)
        .selecting(props.selecting)
        .expiring(props.expiring)
        .is_new(props.is_new)
        .copied(props.copied)
        .focus_card(props.ring)
        .hovered(props.hovered)
        .mark(props.mark)
        .still(props.still.clone())
        .fit(props.fit)
        .rename(props.rename.clone())
        .preview(
            props
                .preview
                .as_ref()
                .map(|player| video(player).cover().into_any_element()),
        )
        .menu({
            let (c, view) = (Rc::clone(clip), self.library.clone());
            move || LibraryView::menu_for(&c, &view)
        })
        .menu_handle(props.ring.then(|| self.menu.clone()))
        .on_menu_close(closed)
        .on_click(on_click)
        .on_press(on_press)
        .on_select(on_select)
        .on_favorite(on_favorite)
        .on_copy(on_copy)
        .on_keep(on_keep)
        .on_fit(on_fit)
        .on_cancel_fit(on_cancel)
        .on_drag(on_drag)
        .on_hover(hover)
        .on_thumb_failed(failed)
    }
}

impl Render for LibraryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        screen_root(NAME, &self.focus)
            .on_action(cx.listener(Self::on_edit))
            .on_action(cx.listener(Self::on_toggle))
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(Self::on_keep))
            .on_action(cx.listener(Self::on_favorite))
            .on_action(cx.listener(Self::on_rename))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_open_menu))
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
            .capture_key_up(
                cx.listener(|this, event: &gpui::KeyUpEvent, _, _| this.on_key_up(event)),
            )
            .flex()
            .flex_row()
            .min_h_0()
            .child(self.sidebar(window, cx))
            .child(self.main_area(cx))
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
            .on_select(move |next, window, cx| {
                let next = *next;
                view.update(cx, |this, cx| this.show_list(next, window, cx))
                    .ok();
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
    fn main_area(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
                .children(self.disk_bar())
                .child(empty)
                .when(list == ClipList::Highlights, |el| {
                    el.children(self.lost_bar())
                })
                .into_any_element();
        }
        main.child(self.toolbar(cx))
            .children(self.status_bars(cx))
            .children(self.disk_bar())
            .children(self.lost_bar())
            .children(self.update_bar(cx))
            .child(self.grid_area(cx))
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
    fn disk_bar(&self) -> Option<AnyElement> {
        let view = self.status_shown.disk.clone()?;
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
    fn lost_bar(&self) -> Option<AnyElement> {
        let view = self.status_shown.lost.clone()?;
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
        let online = self.update_shown.found.as_ref()?.package.is_none();
        let state = self.model.read(cx).update(cx);
        let (install, cancel) = (self.model.clone(), self.model.clone());
        Some(Self::bar_box(UpdateBar::new(
            "update",
            state,
            move |_, cx| install.update(cx, |model, cx| model.install(online, cx)),
            move |_, cx| cancel.update(cx, |model, cx| model.cancel_install(cx)),
        )))
    }

    /// The info bars of the recorder, a save, a Fit and a clip over its limit, in the order of
    /// `Library.svelte` (the first that applies).
    fn status_bars(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = theme(cx).colors;
        let view = cx.weak_entity();
        let retry_button = |retry: BufferMode| {
            let view = view.clone();
            Button::new("retry", "Retry")
                .kind(ButtonKind::Primary)
                .on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| this.retry(retry, cx)).ok();
                })
        };
        match &self.status_shown.error {
            Some(ErrorShown::NoFrames) => {
                return vec![Self::bar_box(
                    InfoBar::new("no-frames", MarkKind::Warning, "No frames").tip(TIP_NO_FRAMES),
                )];
            }
            Some(ErrorShown::NoVideo { bar, retry }) => {
                let app = self.app.clone();
                let model = self.model.clone();
                return vec![Self::bar_box(
                    InfoBar::new("no-video", MarkKind::Error, bar.title.clone())
                        .title_is_data()
                        .detail(bar.detail.clone())
                        .tip(bar.tip.clone())
                        .action(retry_button(*retry))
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
            Some(ErrorShown::Error {
                title,
                encoder,
                error,
                retry,
            }) => {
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
                let mut bars = vec![Self::bar_box(
                    InfoBar::new("recorder-error", MarkKind::Error, title.clone())
                        .title_is_data()
                        .tip(TIP_ERROR)
                        .action(retry_button(*retry))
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
                            .child(data("details-encoder", encoder.clone()))
                            .child(data("details-error", error.clone()))
                            .into_any_element(),
                    );
                }
                return bars;
            }
            None => {}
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
            let at = over.created_unix_ms;
            let detail = format!(
                "{} · {} · {} MB",
                over.game,
                time_of_day(at, self.offset_of(at)),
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

    /// The offset of the local time at `unix_ms`: from the clips that the screen read, else
    /// read now.
    fn offset_of(&self, unix_ms: i64) -> i32 {
        self.offsets
            .get(&unix_ms)
            .copied()
            .unwrap_or_else(|| crate::model::local_offset_min_at(unix_ms))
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
        let view = cx.weak_entity();
        let library = self.library(cx);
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
            let game = library.game.as_deref();
            let count = self
                .all
                .iter()
                .filter(|clip| clip.favorite)
                .filter(|clip| game.is_none_or(|game| clip.game == game))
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
    /// of the list. It counts the selected clips in place.
    fn selection_toolbar(
        &self,
        bar: gpui::Stateful<gpui::Div>,
        list: ClipList,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let c = theme(cx).colors;
        let (mut count, mut bytes, mut over, mut all_favorite) = (0usize, 0u64, 0usize, true);
        for clip in self.selected_clips() {
            count += 1;
            bytes += clip.bytes;
            over += usize::from(is_over(clip));
            all_favorite &= clip.favorite;
        }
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
            .child(data("selected-count", count.to_string()))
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
                        .selected_clips()
                        .map(|clip| clip.meta.path.clone())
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
        let favorite_name = if all_favorite {
            "Unfavorite"
        } else {
            "Favorite"
        };
        let fit_view = view.clone();
        bar.when(over > 0, |el| {
            el.child(
                SizeBadge::new("selection-over", over.to_string(), Some(true))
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
                .disabled(over == 0)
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

    /// The grid (`.clip-scroll`): `No match`, the day headers and the cards. Each card in view
    /// is its cached [`CardView`].
    fn grid_area(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let list = self.list(cx);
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
        let view = cx.weak_entity();
        let headers = view.clone();
        let card = {
            let view = view.clone();
            let views = Rc::clone(&self.card_views);
            let building = Rc::clone(&self.building);
            let cards = Rc::clone(&self.cards);
            let failed = Rc::clone(&self.failed_thumbs);
            let menu = self.menu.clone();
            move |index: usize, _: &mut Window, cx: &mut App| -> AnyElement {
                let Some(library) = view.upgrade() else {
                    return div().into_any_element();
                };
                let Some(path) = library
                    .read(cx)
                    .shown
                    .get(index)
                    .map(|clip| clip.path.clone())
                else {
                    return div().into_any_element();
                };
                building.borrow_mut().insert(path.clone());
                let known = views.borrow().get(&path).cloned();
                let card = match known {
                    Some(card) => card,
                    None => {
                        let Some(props) = library.read(cx).card_props(&path, cx) else {
                            return div().into_any_element();
                        };
                        let focus = card_focus(&cards, &path, cx);
                        let (menu, failed) = (menu.clone(), Rc::clone(&failed));
                        let card = cx.new(|cx| {
                            CardView::new(
                                &library,
                                Rc::from(path.as_path()),
                                focus,
                                menu,
                                failed,
                                props,
                                cx,
                            )
                        });
                        views.borrow_mut().insert(path, card.clone());
                        card
                    }
                };
                card.cached(StyleRefinement::default().size_full())
                    .into_any_element()
            }
        };
        let key = {
            let keys = Rc::clone(&self.shown_keys);
            move |index: usize| {
                ElementId::Name(
                    keys.get(index)
                        .cloned()
                        .unwrap_or_else(|| format!("card-{index}").into()),
                )
            }
        };
        // After the grid laid out its rows in this frame: the cards it built are the cards in
        // view. The preview of a card that scrolled away ends in this frame, not 1 render late.
        let (building, in_view) = (Rc::clone(&self.building), Rc::clone(&self.in_view));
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
        let grid = VirtualGrid::new("grid", sections, self.cache.clone(), card)
            .header(DAY_HEADER_HEIGHT, move |section, _, cx| {
                let day = headers.upgrade().and_then(|library| {
                    library
                        .read(cx)
                        .sections
                        .get(section)
                        .map(|day: &DaySection| (day.label.clone().unwrap_or_default(), day.count))
                });
                let (label, count) = day.unwrap_or_default();
                DayHeader::new(
                    ElementId::NamedInteger("day".into(), section as u64),
                    label,
                    count,
                )
                .into_any_element()
            })
            .card_extra(CARD_TEXT_HEIGHT)
            .key(key)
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
