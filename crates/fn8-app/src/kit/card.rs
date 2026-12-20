//! The parts of a clip card of the Library (`ClipCard.svelte`, `Thumb.svelte`,
//! `Highlight.svelte`, `design/v2/spec.md` section 5.5): the card itself ([`ClipCard`]) with
//! its thumbnail, the cells on the picture (the select box, the status mark, `EXPIRES NEXT`,
//! the star, the `...` menu, the label of a highlight, the length), the title or its rename,
//! the data line and the foot (the size badge and the main button, or the Fit in progress),
//! and the day header of the grid ([`DayHeader`]).
//!
//! The card draws its state; the screen owns the selection, the focus, the actions and the
//! hover preview, and gives them as values and callbacks. The texts come from `fn8-view` and
//! the functions of this file ([`card_label`], [`card_title`], [`found_parts`]).

use std::rc::Rc;
use std::sync::Arc;

use fn8_ui::LibraryClip;
use fn8_view::card_marks::{CardMark, mark_spoken, mark_text};
use fn8_view::format::{duration, file_name, format as clip_format, limit_mb, mb, time_of_day};
use fn8_view::highlights::card_label as highlight_label;
use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, ParentElement as _,
    Pixels, Point, RenderImage, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Toggled, Window, div, img, prelude::FluentBuilder as _, px,
    relative, svg,
};

use super::bars::ProgressBar;
use super::{
    Button, ButtonKind, Icon, Mark, MarkKind, MenuButton, MenuHandle, MenuItem, SizeBadge,
    StyleExt as _, TextInput, Thumb, child_id, data, picture_area, text, tip_view, use_focus,
};
use crate::icons::IconName;
use crate::model::SnackBadge;
use crate::theme::{font, size, theme};

/// The height of a card below its 16:9 picture: the body (8 px, a title of 20 px, a data line
/// of 16 px), the foot (8 px, a badge of 24 px, 10 px) and the 2 lines of the border.
pub const CARD_TEXT_HEIGHT: f32 = 8.0 + 20.0 + 16.0 + 8.0 + 24.0 + 10.0 + 2.0 * size::LINE;

/// The height of a day header of the grid (`.day-header`).
pub const DAY_HEADER_HEIGHT: f32 = 40.0;

/// The size of a cell on the picture (`.thumb-cell`).
const CELL: f32 = 22.0;

/// The hover group of the star cell: its symbol follows the inverse fill of the cell.
const STAR_GROUP: &str = "card-star";

/// A press moves this far (px) before it starts the drag of the card out of the window.
pub const DRAG_START: f32 = 4.0;

/// A callback of a card with no value.
pub type OnCard = Rc<dyn Fn(&mut Window, &mut App)>;
/// The click on a card: the event has the modifiers (Ctrl, Shift).
pub type OnCardClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
/// The pointer enters (`true`) or leaves (`false`) a card.
pub type OnCardHover = Rc<dyn Fn(bool, &mut Window, &mut App)>;
/// The `...` menu of a card closed: `true` after an item ran.
pub type OnCardMenuClose = Rc<dyn Fn(bool, &mut Window, &mut App)>;
/// The maker of the items of the `...` menu of a card.
pub type CardMenu = Rc<dyn Fn() -> Vec<Option<MenuItem>>>;

/// The Fit of a card in its foot (`fit` of `ClipCard.svelte`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FitFoot {
    /// The export waits in the queue: `Queued`.
    Queued,
    /// The part of the export that is done, from 0 to 1.
    Part(f64),
}

/// The parts of `text` around the first place of `query` (not case-sensitive): before, found,
/// after (`Highlight.svelte`). `None`: no query, or the text does not have it.
pub fn found_parts<'a>(text: &'a str, query: &str) -> Option<(&'a str, &'a str, &'a str)> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    // The place in the lower-case text maps back by the characters, so a letter that changes
    // its length in lower case never cuts a character.
    let mut lower = String::new();
    let mut starts = Vec::new();
    for (at, c) in text.char_indices() {
        starts.push((lower.len(), at));
        lower.extend(c.to_lowercase());
    }
    let found = lower.find(&needle)?;
    let end = found + needle.len();
    let start = starts
        .iter()
        .find(|(low, _)| *low >= found)
        .map(|(_, at)| *at)?;
    let stop = starts
        .iter()
        .find(|(low, _)| *low >= end)
        .map_or(text.len(), |(_, at)| *at);
    Some((&text[..start], &text[start..stop], &text[stop..]))
}

/// The name of a card for a screen reader (`label` of `ClipCard.svelte`): the title, the game,
/// the label of a highlight, the length, the size against the limit, the edited version, the
/// status mark and `expires next`.
pub fn card_label(clip: &LibraryClip, mark: Option<CardMark>, expiring: bool) -> String {
    let mut label = String::new();
    if let Some(title) = clip.title.as_deref().filter(|title| !title.is_empty()) {
        label.push_str(title);
        label.push_str(", ");
    }
    label.push_str(&clip.game);
    label.push_str(", ");
    if let Some(highlight) = highlight_label(clip) {
        label.push_str(&highlight);
        label.push_str(", ");
    }
    let seconds = (f64::from(clip.duration_ms) / 1000.0).round();
    label.push_str(&format!("{seconds} seconds, "));
    match clip.limit_bytes {
        None => label.push_str(&format!("{} megabytes", mb(clip.bytes))),
        Some(limit) => {
            label.push_str(&format!(
                "{} of {} megabytes",
                mb(clip.bytes),
                limit_mb(limit)
            ));
            if clip.bytes > limit {
                label.push_str(", over the limit");
            }
        }
    }
    if clip.edited.is_some() {
        label.push_str(", edited");
    }
    if let Some(mark) = mark.filter(|mark| *mark != CardMark::Edited) {
        label.push_str(", ");
        label.push_str(&mark_spoken(mark));
    }
    if expiring {
        label.push_str(", expires next");
    }
    label
}

/// The tooltip of a card (`cardTitle` of `ClipCard.svelte`): the file, its format and, for an
/// edited version, the size of the original (spec section 16.8).
pub fn card_title(clip: &LibraryClip) -> String {
    let path = clip.path.display().to_string();
    let mut title = format!(
        "{} · {}",
        file_name(&path),
        clip_format(clip.width, clip.height, clip.fps)
    );
    if let Some(edited) = &clip.edited {
        title.push_str(&format!(
            " · Edited, original {} MB",
            mb(edited.original.bytes)
        ));
    }
    title
}

/// The clip is in the list `Highlights` (`isListed` of `highlights.ts`): no star, and `Keep`
/// is its main button.
pub fn is_listed(clip: &LibraryClip) -> bool {
    clip.highlight
        .as_ref()
        .is_some_and(|highlight| highlight.listed)
}

/// The clip is over its limit. A clip with no limit (Bitrate or Quality) is never over.
pub fn is_over(clip: &LibraryClip) -> bool {
    clip.limit_bytes.is_some_and(|limit| clip.bytes > limit)
}

/// The symbol of each status mark (`MARK_ICONS` of `ClipCard.svelte`).
fn mark_icon(mark: CardMark) -> IconName {
    match mark {
        CardMark::Broken => IconName::Cross,
        CardMark::Export { .. } => IconName::Play,
        CardMark::Queued => IconName::More,
        CardMark::Edited => IconName::Edit,
    }
}

/// A text with the found part of a search inverse (`Highlight.svelte`, `mark` of the design).
/// Each part is data.
pub fn found_text(id: impl Into<ElementId>, text: &str, query: &str, cx: &App) -> Div {
    let id = id.into();
    let c = theme(cx).colors;
    let row = div().flex().min_w_0().overflow_hidden().whitespace_nowrap();
    match found_parts(text, query) {
        None => row.child(data(child_id(&id, "text"), text.to_owned())),
        Some((before, found, after)) => row
            .when(!before.is_empty(), |el| {
                el.child(data(child_id(&id, "before"), before.to_owned()))
            })
            .child(
                div()
                    .flex_none()
                    .bg(c.inv)
                    .text_color(c.on_inv)
                    .child(data(child_id(&id, "found"), found.to_owned())),
            )
            .when(!after.is_empty(), |el| {
                el.child(data(child_id(&id, "after"), after.to_owned()))
            }),
    }
}

/// A cell on the picture (`.thumb-cell`): the scrim, the caption type, 22 px high.
fn cell(cx: &App) -> Div {
    let c = theme(cx).colors;
    div()
        .absolute()
        .flex()
        .items_center()
        .justify_center()
        .min_w(px(CELL))
        .h(px(CELL))
        .px(px(size::SPACE_1))
        .bg(c.scrim)
        .text_color(c.on_scrim)
        .type_style(font::CAPTION)
}

/// The state of a press on a card: where it started, and whether it became a drag.
#[derive(Clone, Copy, Default)]
struct Press {
    start: Option<Point<Pixels>>,
    dragged: bool,
}

/// One clip card. Build it with [`ClipCard::new`] and the builder methods, in a cell of a
/// [`super::VirtualGrid`] (the cell has the size of the card).
#[derive(IntoElement)]
pub struct ClipCard {
    id: ElementId,
    clip: Rc<LibraryClip>,
    focus: FocusHandle,
    query: SharedString,
    offset_min: i32,
    selected: bool,
    selecting: bool,
    expiring: bool,
    is_new: bool,
    copied: bool,
    focus_card: bool,
    hovered: bool,
    mark: Option<CardMark>,
    still: Option<Arc<RenderImage>>,
    fit: Option<FitFoot>,
    rename: Option<Entity<TextInput>>,
    preview: Option<AnyElement>,
    menu: Option<CardMenu>,
    menu_handle: Option<MenuHandle>,
    on_menu_close: Option<OnCardMenuClose>,
    on_click: Option<OnCardClick>,
    on_press: Option<OnCard>,
    on_select: Option<OnCard>,
    on_favorite: Option<OnCard>,
    on_copy: Option<OnCard>,
    on_keep: Option<OnCard>,
    on_fit: Option<OnCard>,
    on_cancel_fit: Option<OnCard>,
    on_hover: Option<OnCardHover>,
    on_drag: Option<OnCard>,
    on_thumb_failed: Option<Rc<dyn Fn()>>,
}

impl ClipCard {
    /// The card of `clip` with the ID `id` and the focus handle `focus` (the screen focuses a
    /// card from its keys). `offset_min`: the offset of the local time at the date of the clip
    /// (`model::local_offset_min_at`), for the time of the clip. The card shares the clip of
    /// the screen: it copies none of it.
    pub fn new(
        id: impl Into<ElementId>,
        clip: Rc<LibraryClip>,
        focus: FocusHandle,
        offset_min: i32,
    ) -> Self {
        Self {
            id: id.into(),
            clip,
            focus,
            query: SharedString::default(),
            offset_min,
            selected: false,
            selecting: false,
            expiring: false,
            is_new: false,
            copied: false,
            focus_card: false,
            hovered: false,
            mark: None,
            still: None,
            fit: None,
            rename: None,
            preview: None,
            menu: None,
            menu_handle: None,
            on_menu_close: None,
            on_click: None,
            on_press: None,
            on_select: None,
            on_favorite: None,
            on_copy: None,
            on_keep: None,
            on_fit: None,
            on_cancel_fit: None,
            on_hover: None,
            on_drag: None,
            on_thumb_failed: None,
        }
    }

    /// The text of the search: its found part is inverse in the title and the game.
    pub fn query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }

    /// The card is selected (`aria-selected`, the frame, the inverse select box).
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// A clip of the grid is selected: each card shows its select box.
    pub fn selecting(mut self, selecting: bool) -> Self {
        self.selecting = selecting;
        self
    }

    /// The cap of the list Highlights takes the clip next: a dashed frame and `EXPIRES NEXT`.
    pub fn expiring(mut self, expiring: bool) -> Self {
        self.expiring = expiring;
        self
    }

    /// A new clip or a new version: the frame of 2 px for 2 s.
    pub fn is_new(mut self, is_new: bool) -> Self {
        self.is_new = is_new;
        self
    }

    /// The main button shows `Copied` for 2 s after a copy.
    pub fn copied(mut self, copied: bool) -> Self {
        self.copied = copied;
        self
    }

    /// The card is the Tab stop of the grid (`is-focus`): its ring and its cells show.
    pub fn focus_card(mut self, focus_card: bool) -> Self {
        self.focus_card = focus_card;
        self
    }

    /// The pointer rests on the card: its cells show.
    pub fn hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    /// The status mark of the card ([`fn8_view::card_marks::card_mark`]).
    pub fn mark(mut self, mark: Option<CardMark>) -> Self {
        self.mark = mark;
        self
    }

    /// The frame at 1 s of a card with no thumbnail (`Thumb.svelte` line 52): it shows over
    /// the empty picture.
    pub fn still(mut self, still: Option<Arc<RenderImage>>) -> Self {
        self.still = still;
        self
    }

    /// The Fit of the card: its foot shows the job and `Cancel`.
    pub fn fit(mut self, fit: Option<FitFoot>) -> Self {
        self.fit = fit;
        self
    }

    /// The rename of the title: the input replaces line 1.
    pub fn rename(mut self, input: Option<Entity<TextInput>>) -> Self {
        self.rename = input;
        self
    }

    /// The hover preview over the picture (drawn while it plays).
    pub fn preview(mut self, preview: Option<AnyElement>) -> Self {
        self.preview = preview;
        self
    }

    /// The items of the `...` menu (`None`: a separator), made by `items` only when the card
    /// shows its `...` (on hover, on the focus card, with the focus in the card): a draw of
    /// the other cards makes no item.
    pub fn menu(mut self, items: impl Fn() -> Vec<Option<MenuItem>> + 'static) -> Self {
        self.menu = Some(Rc::new(items));
        self
    }

    /// The open state of the `...` menu lives in `handle` (the card with the focus ring:
    /// Shift+F10 and the ContextMenu key open it from code). `None`: the menu keeps its own.
    pub fn menu_handle(mut self, handle: Option<MenuHandle>) -> Self {
        self.menu_handle = handle;
        self
    }

    /// The `...` menu closed: `true` after an item ran; `false` after Esc, Tab, a press
    /// outside or a click on `...` (`onmenuclose` of `Library.svelte` line 967).
    pub fn on_menu_close(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu_close = Some(Rc::new(f));
        self
    }

    /// A click of the mouse on the card (not on a control of the card). A click of the
    /// keyboard is not given: the screen binds Enter and Space itself.
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// A press of any mouse button that gives the focus to the card itself (not to a control
    /// of the card): also a press that ends off the card and the press of a drag (`onfocus` of
    /// `ClipCard.svelte` line 152). The screen moves the focus ring with it.
    pub fn on_press(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(f));
        self
    }

    /// The select box: select the clip or remove it from the selection.
    pub fn on_select(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// The star.
    pub fn on_favorite(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_favorite = Some(Rc::new(f));
        self
    }

    /// `Copy` of the foot.
    pub fn on_copy(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_copy = Some(Rc::new(f));
        self
    }

    /// `Keep` of the foot (a clip of the list Highlights).
    pub fn on_keep(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_keep = Some(Rc::new(f));
        self
    }

    /// `Fit` of the foot (a clip over its limit).
    pub fn on_fit(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_fit = Some(Rc::new(f));
        self
    }

    /// `Cancel` of a Fit in progress.
    pub fn on_cancel_fit(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_cancel_fit = Some(Rc::new(f));
        self
    }

    /// The pointer enters or leaves the card.
    pub fn on_hover(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Rc::new(f));
        self
    }

    /// A press on the card moved [`DRAG_START`] px: the drag of the clip out of the window
    /// starts. Not during a rename.
    pub fn on_drag(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_drag = Some(Rc::new(f));
        self
    }

    /// The thumbnail file of the clip does not load (a deleted file): the screen shows the
    /// frame at 1 s in its place (`onerror` of `Thumb.svelte`). It is called in a draw: the
    /// screen keeps the fact and acts after the frame.
    pub fn on_thumb_failed(mut self, f: impl Fn() + 'static) -> Self {
        self.on_thumb_failed = Some(Rc::new(f));
        self
    }

    /// Stop a press on a cell of the card: it is no press on the card (no click, no drag).
    /// The cell takes the focus as a press on a control does.
    fn own_press(focus: FocusHandle) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        move |_, window, cx| {
            window.focus(&focus, cx);
            cx.stop_propagation();
        }
    }

    /// The select box (`.thumb-select`): a check box. A Tab stop only in the focus card
    /// (`tabindex={inner}` of `ClipCard.svelte` line 119).
    fn select_cell(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let c = theme(cx).colors;
        let id = child_id(&self.id, "select");
        let focus = use_focus(&id, window, cx);
        let ring = super::focus_ring(&focus, 0.0, super::Look::Rest, window, cx);
        let on_select = self.on_select.clone();
        let (bg, fg) = if self.selected {
            (c.inv, c.on_inv)
        } else {
            (c.scrim, c.on_scrim)
        };
        cell(cx)
            .id(id.clone())
            .debug_selector(|| id.to_string())
            .role(Role::CheckBox)
            .aria_label("Select")
            .aria_toggled(if self.selected {
                Toggled::True
            } else {
                Toggled::False
            })
            .key_context(super::PRESS)
            .track_focus(&focus.clone().tab_stop(self.focus_card))
            .cursor_pointer()
            .top_0()
            .left_0()
            .bg(bg)
            .text_color(fg)
            .on_mouse_down(MouseButton::Left, Self::own_press(focus.clone()))
            .when_some(on_select, |el, on_select| {
                el.on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    on_select(window, cx);
                })
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(12.0))
                    .border(px(size::LINE))
                    .border_color(if self.selected { c.inv } else { c.on_scrim })
                    .when(self.selected, |el| {
                        el.bg(c.inv)
                            .child(Icon::new(IconName::Check, c.on_inv).size(12.0))
                    }),
            )
            .children(ring)
            .into_any_element()
    }

    /// The status mark (`.thumb-status`): a symbol and 1 word; `Export` has the bar of its part.
    fn mark_cell(&self, mark: CardMark, left: f32, cx: &App) -> AnyElement {
        let c = theme(cx).colors;
        let (bg, fg) = if mark == CardMark::Broken {
            // Theme-independent: the mark sits on the black empty picture in both themes.
            (c.on_scrim, c.video_bg)
        } else {
            (c.scrim, c.on_scrim)
        };
        let id = child_id(&self.id, "mark");
        let tip: SharedString = mark_text(mark).into();
        let part = match mark {
            CardMark::Export { percent } => Some(f32::from(percent) / 100.0),
            _ => None,
        };
        cell(cx)
            .id(id.clone())
            .debug_selector(|| id.to_string())
            .role(Role::Status)
            .aria_label(SharedString::from(mark_spoken(mark)))
            .top_0()
            .left(px(left))
            .gap(px(size::SPACE_1))
            .px(px(6.0))
            .bg(bg)
            .text_color(fg)
            .type_style(font::CAPTION_STRONG)
            .whitespace_nowrap()
            .tooltip(move |_, cx| tip_view(tip.clone(), cx))
            .child(Icon::new(mark_icon(mark), fg).size(12.0))
            .child(data(child_id(&id, "word"), mark_text(mark).to_uppercase()))
            .when_some(part, |el, part| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .bottom_0()
                        .h(px(size::LINE_STRONG))
                        .w(relative(part))
                        .bg(fg),
                )
            })
            .into_any_element()
    }

    /// The star (`.thumb-fav`). A Tab stop only in the focus card. On hover the cell turns
    /// inverse and its symbol with it (`button.thumb-cell:hover` of `components.css`).
    fn star_cell(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let c = theme(cx).colors;
        let id = child_id(&self.id, "fav");
        let focus = use_focus(&id, window, cx);
        let ring = super::focus_ring(&focus, 0.0, super::Look::Rest, window, cx);
        let on_favorite = self.on_favorite.clone();
        let favorite = self.clip.favorite;
        let name: SharedString = if favorite { "Unfavorite" } else { "Favorite" }.into();
        let tip: SharedString = format!("{name} (F)").into();
        let icon = if favorite {
            IconName::Star
        } else {
            IconName::StarOff
        };
        cell(cx)
            .id(id.clone())
            .debug_selector(|| id.to_string())
            .group(STAR_GROUP)
            .role(Role::Button)
            .aria_label(name)
            .aria_toggled(if favorite {
                Toggled::True
            } else {
                Toggled::False
            })
            .key_context(super::PRESS)
            .track_focus(&focus.clone().tab_stop(self.focus_card))
            .cursor_pointer()
            .top_0()
            .right_0()
            .hover(|s| s.bg(c.inv).text_color(c.on_inv))
            .tooltip(move |_, cx| tip_view(tip.clone(), cx))
            .on_mouse_down(MouseButton::Left, Self::own_press(focus.clone()))
            .child(
                svg()
                    .path(icon.asset())
                    .flex_none()
                    .size(px(12.0))
                    .text_color(c.on_scrim)
                    .group_hover(STAR_GROUP, |s| s.text_color(c.on_inv)),
            )
            .when_some(on_favorite, |el, on_favorite| {
                el.on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    on_favorite(window, cx);
                })
            })
            .children(ring)
            .into_any_element()
    }

    /// The `...` menu of the kit at the bottom left of the picture (`.thumb-more`, the cell
    /// look, the menu `Clip`). A press on it is no press on the card: no click of the card and
    /// no drag. A Tab stop only in the focus card. Its close goes to the screen
    /// ([`ClipCard::on_menu_close`]): after a close with no item, the card takes the focus.
    fn more_cell(&self) -> AnyElement {
        let on_close = self.on_menu_close.clone();
        div()
            .id(child_id(&self.id, "more-cell"))
            .absolute()
            .bottom_0()
            .left_0()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                MenuButton::new(
                    child_id(&self.id, "more"),
                    "More",
                    self.menu.as_ref().map(|items| items()).unwrap_or_default(),
                )
                .cell()
                .menu_name("Clip")
                .tab_stop(self.focus_card)
                .when_some(self.menu_handle.as_ref(), |menu, handle| menu.track(handle))
                .when_some(on_close, |menu, on_close| {
                    menu.on_close(move |ran, window, cx| on_close(ran, window, cx))
                }),
            )
            .into_any_element()
    }

    /// The cells at the bottom right: the label of a highlight and the length.
    fn end_cells(&self, cx: &App) -> AnyElement {
        let length = cell(cx).relative().child(data(
            child_id(&self.id, "length"),
            duration(self.clip.duration_ms),
        ));
        div()
            .absolute()
            .right_0()
            .bottom_0()
            .flex()
            .gap(px(size::LINE))
            .when_some(highlight_label(&self.clip), |el, label| {
                el.child(
                    cell(cx)
                        .relative()
                        .px(px(6.0))
                        .type_style(font::CAPTION_STRONG)
                        .whitespace_nowrap()
                        .child(data(child_id(&self.id, "label"), label.to_uppercase())),
                )
            })
            .child(length)
            .into_any_element()
    }

    /// The cells on the picture, in the order of `ClipCard.svelte`. They show on hover, on the
    /// focus card, and while the focus is in the card (`.clip-card:focus-within .thumb-cell`
    /// of `app.css` line 136): an open `...` menu keeps its cell when the pointer goes onto it.
    fn cells(&self, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let c = theme(cx).colors;
        let shows = self.hovered || self.focus_card || self.focus.contains_focused(window, cx);
        let select_shows = shows || self.selecting || self.selected;
        let mut cells = Vec::new();
        if select_shows {
            cells.push(self.select_cell(window, cx));
        }
        if let Some(mark) = self.mark {
            let left = if select_shows { CELL + size::LINE } else { 0.0 };
            cells.push(self.mark_cell(mark, left, cx));
        }
        if self.expiring {
            cells.push(
                cell(cx)
                    .top_0()
                    .right_0()
                    .px(px(6.0))
                    .border(px(size::LINE))
                    .border_dashed()
                    .border_color(c.on_scrim)
                    .type_style(font::CAPTION_STRONG)
                    .whitespace_nowrap()
                    .child(text(child_id(&self.id, "expires"), "EXPIRES NEXT"))
                    .into_any_element(),
            );
        }
        if !is_listed(&self.clip) && (shows || self.clip.favorite) {
            cells.push(self.star_cell(window, cx));
        }
        if shows {
            cells.push(self.more_cell());
        }
        cells.push(self.end_cells(cx));
        cells
    }

    /// Line 1 and line 2 (`.card-body`).
    fn body(&self, cx: &App) -> AnyElement {
        let c = theme(cx).colors;
        let time = time_of_day(self.clip.created_unix_ms, self.offset_min);
        let title = self.clip.title.clone().filter(|title| !title.is_empty());
        let line1 = match &self.rename {
            // A press in the input places its caret: it is no press on the card
            // (`event.stopPropagation()` of `ClipCard.svelte` line 239).
            Some(input) => div()
                .id(child_id(&self.id, "rename"))
                .debug_selector({
                    let id = child_id(&self.id, "rename");
                    move || id.to_string()
                })
                .h(px(20.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(input.clone())
                .into_any_element(),
            None => found_text(
                child_id(&self.id, "title"),
                title.as_deref().unwrap_or(&self.clip.game),
                &self.query,
                cx,
            )
            .h(px(20.0))
            .type_style(font::BODY_STRONG)
            .into_any_element(),
        };
        let line2 = match title {
            Some(_) => div()
                .flex()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(found_text(
                    child_id(&self.id, "game"),
                    &self.clip.game,
                    &self.query,
                    cx,
                ))
                .child(data(child_id(&self.id, "time"), format!(" · {time}"))),
            None => div().child(data(child_id(&self.id, "time"), time)),
        };
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .pt(px(size::SPACE_2))
            .px(px(10.0))
            .child(line1)
            .child(
                line2
                    .h(px(16.0))
                    .text_color(c.text_secondary)
                    .type_style(font::CAPTION),
            )
            .into_any_element()
    }

    /// A button of the foot (`.card-foot .btn`): 24 px high with the body type
    /// (`Button::compact`); its click is no click of the card. A Tab stop only in the focus
    /// card (`tabindex={inner}` of `ClipCard.svelte` line 119).
    fn foot_button(&self, name: &str, label: &str, on: Option<OnCard>) -> Button {
        Button::new(child_id(&self.id, name.to_owned()), label.to_owned())
            .compact()
            .tab_stop(self.focus_card)
            .when_some(on, |button, on| {
                button.on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    on(window, cx);
                })
            })
    }

    /// The foot (`.card-foot`): the size badge and the main button, or the Fit in progress.
    fn foot(&self) -> AnyElement {
        let row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(size::SPACE_2))
            .h(px(24.0 + size::SPACE_2 + 10.0))
            .pt(px(size::SPACE_2))
            .pb(px(10.0))
            .px(px(10.0));
        let fit_name = format!("Fit {} MB", limit_mb(self.clip.limit_bytes.unwrap_or(0)));
        if let Some(fit) = self.fit {
            let progress = match fit {
                FitFoot::Queued => div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .type_style(font::CAPTION)
                    .child(Mark::new(child_id(&self.id, "fit-wait"), MarkKind::Wait))
                    .child(text(child_id(&self.id, "queued"), "Queued")),
                FitFoot::Part(part) => {
                    let percent = (part * 100.0).round().clamp(0.0, 100.0);
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(size::SPACE_2))
                        .type_style(font::CAPTION)
                        .child(data(child_id(&self.id, "percent"), format!("{percent}%")))
                        .child(
                            ProgressBar::new(child_id(&self.id, "fit-bar"), fit_name, percent)
                                .flex_1(),
                        )
                }
            };
            return row
                .child(progress)
                .child(Self::own_button(self.foot_button(
                    "cancel-fit",
                    "Cancel",
                    self.on_cancel_fit.clone(),
                )))
                .into_any_element();
        }
        let badge = SnackBadge::of(
            self.clip.bytes,
            self.clip.limit_bytes,
            self.clip.edited.is_some(),
        );
        let main = if is_listed(&self.clip) {
            self.foot_button("keep", "Keep", self.on_keep.clone())
                .title("Keep (K)")
        } else if is_over(&self.clip) {
            self.foot_button("fit", "Fit", self.on_fit.clone())
                .kind(ButtonKind::Primary)
                .aria(fit_name.clone())
                .title(fit_name)
        } else if self.copied {
            // `Copied` is a confirmation: its click does nothing.
            self.foot_button("copied", "Copied", Some(Rc::new(|_, _| {})))
                .icon(IconName::Check)
        } else {
            self.foot_button("copy", "Copy", self.on_copy.clone())
        };
        row.child(
            SizeBadge::new(child_id(&self.id, "size"), badge.text, badge.over).edited(badge.edited),
        )
        .child(Self::own_button(main))
        .into_any_element()
    }

    /// A button of the foot in a box that keeps its press from the card: a press on it starts
    /// no drag of the card, and its release off the button opens no editor.
    fn own_button(button: Button) -> Div {
        div()
            .flex_none()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(button)
    }
}

impl RenderOnce for ClipCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let label = card_label(&self.clip, self.mark, self.expiring);
        // The tooltip text is made when the tooltip shows, not at each draw.
        let tip_clip = Rc::clone(&self.clip);
        let press =
            window.use_keyed_state(child_id(&self.id, "press"), cx, |_, _| Press::default());
        let cells = self.cells(window, cx);
        let body = self.body(cx);
        let foot = self.foot();
        let framed = self.selected || self.is_new;
        let (border, bg) = if framed {
            (c.text, if self.selected { c.selected } else { c.surface })
        } else if self.hovered {
            (c.stroke_control, c.surface_hover)
        } else if self.expiring {
            (c.stroke_control, c.surface)
        } else {
            (c.stroke, c.surface)
        };
        // A click in the rename is no click on the card.
        let on_click = self.on_click.clone().filter(|_| self.rename.is_none());
        let on_hover = self.on_hover.clone();
        let on_press = self.on_press.clone();
        let on_drag = self.on_drag.clone().filter(|_| self.rename.is_none());
        let press_down = press.clone();
        let press_move = press.clone();
        let press_click = press;
        let picture = self.clip.thumb.clone().map(|thumb| {
            let failed = self.on_thumb_failed.clone();
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .overflow_hidden()
                .child(
                    img(thumb)
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .with_fallback(move || {
                            if let Some(failed) = failed.as_ref() {
                                failed();
                            }
                            div().into_any_element()
                        }),
                )
        });
        let thumb = div()
            .relative()
            .w_full()
            .flex_none()
            // The box and its fill; the picture lies over it so that a file that does not load
            // tells the screen (`onerror` of `Thumb.svelte`).
            .child(Thumb::new(None))
            .children(picture)
            .when_some(self.still, |el, still| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .overflow_hidden()
                        .child(img(still).size_full().object_fit(ObjectFit::Cover)),
                )
            })
            .when_some(self.preview, |el, preview| {
                el.child(div().absolute().top_0().left_0().size_full().child(preview))
            })
            .children(cells)
            .child(picture_area());
        let id = self.id.clone();
        div()
            .id(self.id.clone())
            .debug_selector(|| id.to_string())
            .role(Role::ListBoxOption)
            .aria_label(SharedString::from(label))
            .aria_selected(self.selected)
            .track_focus(&self.focus.clone().tab_stop(self.focus_card))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .border(px(size::LINE))
            .when(self.expiring && !framed, |el| el.border_dashed())
            .border_color(border)
            .bg(bg)
            .cursor_pointer()
            .tooltip(move |_, cx| tip_view(card_title(&tip_clip).into(), cx))
            .when_some(on_hover, |el, on_hover| {
                el.on_hover(move |hovered, window, cx| on_hover(*hovered, window, cx))
            })
            .when_some(on_press, |el, on_press| {
                // A press that a control of the card took (a button, the rename) gives the
                // focus to that control, not to the card: the ring stays.
                el.on_any_mouse_down(move |_, window, cx| {
                    if !window.default_prevented() {
                        on_press(window, cx);
                    }
                })
            })
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
                press_down.update(cx, |press, _| {
                    *press = Press {
                        start: Some(event.position),
                        dragged: false,
                    }
                });
            })
            .when_some(on_drag, |el, on_drag| {
                el.on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                    let state = *press_move.read(cx);
                    let Some(start) = state.start else {
                        return;
                    };
                    if event.pressed_button != Some(MouseButton::Left) {
                        press_move.update(cx, |press, _| press.start = None);
                        return;
                    }
                    let moved = event.position - start;
                    let far = f32::from(moved.x).hypot(f32::from(moved.y)) >= DRAG_START;
                    if far {
                        press_move.update(cx, |press, _| {
                            press.start = None;
                            press.dragged = true;
                        });
                        on_drag(window, cx);
                    }
                })
            })
            .when_some(on_click, |el, on_click| {
                el.on_click(move |event, window, cx| {
                    let dragged = press_click.read(cx).dragged;
                    press_click.update(cx, |press, _| *press = Press::default());
                    if event.is_keyboard() || dragged {
                        return;
                    }
                    on_click(event, window, cx);
                })
            })
            .child(thumb)
            .child(body)
            .child(foot)
            .when(framed, |el| {
                // The frame of 2 px: the border and 1 px outside it.
                el.child(
                    div()
                        .absolute()
                        .top(px(-2.0 * size::LINE))
                        .left(px(-2.0 * size::LINE))
                        .right(px(-2.0 * size::LINE))
                        .bottom(px(-2.0 * size::LINE))
                        .border(px(size::LINE))
                        .border_color(c.text),
                )
            })
            .when(self.focus_card, |el| {
                // `.clip-card.is-focus`: the ring of 2 px, 2 px outside the card.
                let out = px(-(size::LINE + 4.0));
                el.child(
                    div()
                        .absolute()
                        .top(out)
                        .left(out)
                        .right(out)
                        .bottom(out)
                        .border(px(size::LINE_STRONG))
                        .border_color(c.focus),
                )
            })
    }
}

/// The header of a day in the grid (`.day-header`): the day, its count of clips, and a line
/// to the right edge.
#[derive(IntoElement)]
pub struct DayHeader {
    id: ElementId,
    label: SharedString,
    count: usize,
}

impl DayHeader {
    /// The header of the day `label` (`Today`, `Fri 4 Dec`) with `count` clips.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, count: usize) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            count,
        }
    }
}

impl RenderOnce for DayHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        div()
            .id(self.id.clone())
            .role(Role::Heading)
            .aria_label(self.label.clone())
            .flex()
            .items_center()
            .gap(px(size::SPACE_3))
            .h(px(DAY_HEADER_HEIGHT))
            .child(
                div()
                    .text_color(c.text)
                    .type_style(font::CAPTION_STRONG)
                    .child(data(child_id(&self.id, "label"), self.label.to_uppercase())),
            )
            .child(
                div()
                    .text_color(c.text_tertiary)
                    .type_style(font::CAPTION)
                    .child(data(child_id(&self.id, "count"), self.count.to_string())),
            )
            .child(div().flex_1().h(px(size::LINE)).bg(c.stroke))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_found_part_is_not_case_sensitive() {
        assert_eq!(
            found_parts("Clutch on Ascent", "ASC"),
            Some(("Clutch on ", "Asc", "ent"))
        );
        assert_eq!(found_parts("Valorant", "  "), None);
        assert_eq!(found_parts("Valorant", "apex"), None);
        // A letter that changes its length in lower case keeps the parts on characters.
        assert_eq!(
            found_parts("İstanbul ace", "ace"),
            Some(("İstanbul ", "ace", ""))
        );
    }
}
