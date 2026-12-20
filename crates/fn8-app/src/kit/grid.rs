//! The grid of the clip cards (`.clip-grid`) with its sections (the day headers of the
//! Library): it lays out and draws only the rows in view, so 500 or more cards cost no more
//! than one screen. The thumbnails come through [`ThumbCache`].
//!
//! The grid knows its width in the frame that it draws, so the first frame already has the
//! right columns and each card has its final width and height: a card is a 16:9 picture plus
//! [`VirtualGrid::card_extra`] px below it. Each cell has the ID of [`VirtualGrid::key`], so the
//! controls in a card keep their own state.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use fn8_ui::{AppEvent, UiEvent};
use gpui::{
    AnyElement, App, AppContext as _, AvailableSpace, Bounds, ContentMask, DispatchPhase, Element,
    ElementId, Entity, EntityId, GlobalElementId, Hitbox, HitboxBehavior, ImageCache,
    ImageCacheError, ImageCacheItem, InspectorElementId, InteractiveElement as _, IntoElement,
    LayoutId, ObjectFit, ParentElement as _, Pixels, RenderImage, RenderOnce, Resource,
    ScrollEvent, Style, Styled as _, StyledImage as _, Window, div, img, point,
    prelude::FluentBuilder as _, px, relative, size,
};

use super::child_id;
use super::scroll::{Scrolled, key_scroll};
use crate::model::AppModel;
use crate::theme::{size as tokens, theme};

/// The least count of pictures that the cache keeps: 8 rows of 6 cards on a screen of
/// 2560 x 1440, twice. The cache keeps at least 2 times the cards in view.
pub const THUMB_CACHE_SIZE: usize = 96;
/// The most bytes of decoded pictures that the cache keeps outside the current frame: 64 MB,
/// about 69 pictures of 640 x 360 (921,600 bytes each). At 3840 x 2160 (140 cards in view)
/// 2 times the cards in view would be 258 MB; with this limit the pictures use at most the
/// 129 MB of the cards in view plus 64 MB. The cache keeps each picture of the current frame.
pub const THUMB_CACHE_BYTES: usize = 64_000_000;

/// The count of columns of cards of `min` px with `gap` px between them in `width` px
/// (`repeat(auto-fill, minmax(min, 1fr))`). At least 1.
pub fn grid_columns(width: f32, min: f32, gap: f32) -> usize {
    (((width + gap) / (min + gap)).floor() as usize).max(1)
}

/// One picture of the cache.
struct Entry {
    resource: Resource,
    item: ImageCacheItem,
    /// The frame of the grid that used it last.
    frame: u64,
    /// The order of use: the smallest is the oldest.
    stamp: u64,
}

impl Entry {
    /// The bytes of the decoded picture (0 while it loads or after it failed).
    fn bytes(&self) -> usize {
        match self.item.get() {
            Some(Ok(image)) => (0..image.frame_count())
                .filter_map(|frame| image.as_bytes(frame).map(<[u8]>::len))
                .sum(),
            _ => 0,
        }
    }
}

/// A bounded image cache for the pictures of the cards. It keeps at least [`THUMB_CACHE_SIZE`]
/// pictures, and 2 times the cards that the grid shows, at most [`THUMB_CACHE_BYTES`] of
/// decoded pictures out of view. It never drops a picture that the current frame of the grid
/// uses. A picture that failed to load stays out of the count until the backend sends
/// `ThumbReady` for its file: then it loads again, and the view that drew the grid draws again
/// (also a cached view). The key of a picture is its resource (the path), not only its hash.
pub struct ThumbCache {
    base: usize,
    max_bytes: usize,
    frame: u64,
    visible: usize,
    clock: u64,
    loaded: HashMap<u64, Vec<Entry>>,
    failed: HashMap<u64, Vec<(Resource, ImageCacheItem)>>,
    /// The views that drew a grid with this cache: a notify of the cache is no notify of a
    /// cached view, so [`ThumbCache::forget`] notifies them.
    views: Vec<EntityId>,
    _ready: gpui::Subscription,
}

impl ThumbCache {
    /// A new cache of at least `base` pictures and at most [`THUMB_CACHE_BYTES`]. It loads a
    /// picture again after the event `ThumbReady` of `model` for its file.
    pub fn new(base: usize, model: &Entity<AppModel>, cx: &mut App) -> Entity<Self> {
        Self::with_bytes(base, THUMB_CACHE_BYTES, model, cx)
    }

    /// [`ThumbCache::new`] with a limit of `max_bytes` of decoded pictures out of view.
    pub fn with_bytes(
        base: usize,
        max_bytes: usize,
        model: &Entity<AppModel>,
        cx: &mut App,
    ) -> Entity<Self> {
        let cache = cx.new(|cx| Self {
            base: base.max(1),
            max_bytes,
            frame: 0,
            visible: 0,
            clock: 0,
            loaded: HashMap::new(),
            failed: HashMap::new(),
            views: Vec::new(),
            _ready: cx.subscribe(model, |cache: &mut Self, _, event: &AppEvent, cx| {
                if let AppEvent::Ui(UiEvent::ThumbReady { thumb, .. }) = event {
                    cache.forget(thumb, cx);
                }
            }),
        });
        cx.observe_release(&cache, |cache, cx| {
            for (_, entries) in std::mem::take(&mut cache.loaded) {
                for entry in entries {
                    if let Some(Ok(image)) = entry.item.get() {
                        cx.drop_image(image, None);
                    }
                }
            }
        })
        .detach();
        cache
    }

    /// The count of pictures in the cache (loaded or loading; not the failed ones).
    pub fn len(&self) -> usize {
        self.loaded.values().map(Vec::len).sum()
    }

    /// The cache is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The bytes of the decoded pictures in the cache.
    pub fn bytes(&self) -> usize {
        self.loaded.values().flatten().map(Entry::bytes).sum()
    }

    /// The bytes of the decoded pictures that the current frame does not use.
    pub fn bytes_out_of_view(&self) -> usize {
        self.loaded
            .values()
            .flatten()
            .filter(|entry| entry.frame < self.frame)
            .map(Entry::bytes)
            .sum()
    }

    /// The count of pictures that it keeps now: at least the base, and 2 times the cards in
    /// view.
    pub fn capacity(&self) -> usize {
        self.base.max(2 * self.visible)
    }

    /// The grid of the view `view` starts a frame with `visible` cards in view.
    fn begin_frame(&mut self, visible: usize, view: EntityId) {
        self.frame += 1;
        self.visible = visible;
        if !self.views.contains(&view) {
            self.views.push(view);
        }
    }

    /// The grid laid out its cards: drop the oldest pictures out of view above the count and
    /// the bytes.
    fn end_frame(&mut self, window: &mut Window, cx: &mut App) {
        while (self.len() > self.capacity() || self.bytes_out_of_view() > self.max_bytes)
            && self.evict_one(window, cx)
        {}
    }

    /// Drop the picture of `path` (loaded or failed): its next use loads it again, and each
    /// view that drew a grid with the cache draws again. A path that the cache does not hold
    /// (a card out of view, another screen) notifies nobody.
    pub fn forget(&mut self, path: &Path, cx: &mut gpui::Context<Self>) {
        let resource = Resource::Path(Arc::from(path));
        let hash = gpui::hash(&resource);
        let mut removed = false;
        if let Some(failed) = self.failed.get_mut(&hash) {
            let before = failed.len();
            failed.retain(|(r, _)| *r != resource);
            removed |= failed.len() != before;
        }
        if let Some(entries) = self.loaded.get_mut(&hash) {
            entries.retain(|entry| {
                let keep = entry.resource != resource;
                if !keep {
                    removed = true;
                    if let Some(Ok(image)) = entry.item.get() {
                        cx.drop_image(image, None);
                    }
                }
                keep
            });
        }
        if !removed {
            return;
        }
        cx.notify();
        for view in self.views.clone() {
            let app: &mut App = cx;
            app.notify(view);
        }
    }

    /// Drop the oldest picture that the current frame does not use. `false`: each picture is in
    /// use.
    fn evict_one(&mut self, window: &mut Window, cx: &mut App) -> bool {
        let frame = self.frame;
        let oldest = self
            .loaded
            .iter()
            .flat_map(|(hash, entries)| {
                entries
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry.frame < frame)
                    .map(move |(at, entry)| (entry.stamp, *hash, at))
            })
            .min();
        let Some((_, hash, at)) = oldest else {
            return false;
        };
        if let Some(entries) = self.loaded.get_mut(&hash) {
            let entry = entries.remove(at);
            if let Some(Ok(image)) = entry.item.get() {
                cx.drop_image(image, Some(window));
            }
            if entries.is_empty() {
                self.loaded.remove(&hash);
            }
        }
        true
    }
}

impl ImageCache for ThumbCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let hash = gpui::hash(resource);
        self.clock += 1;
        if let Some(failed) = self.failed.get(&hash)
            && let Some((_, item)) = failed.iter().find(|(r, _)| r == resource)
        {
            return item.get();
        }
        let (frame, stamp) = (self.frame, self.clock);
        if let Some(entries) = self.loaded.get_mut(&hash)
            && let Some(at) = entries.iter().position(|entry| entry.resource == *resource)
        {
            let entry = &mut entries[at];
            entry.frame = frame;
            entry.stamp = stamp;
            let result = entry.item.use_image(window);
            if matches!(result, Some(Err(_))) {
                // A failed load is not kept in the count; `ThumbReady` loads it again.
                let entry = entries.remove(at);
                self.failed
                    .entry(hash)
                    .or_default()
                    .push((entry.resource, entry.item));
            }
            return result;
        }
        while self.len() >= self.capacity() && self.evict_one(window, cx) {}
        let item = ImageCacheItem::new(resource, cx);
        let result = item.use_image(window);
        self.loaded.entry(hash).or_default().push(Entry {
            resource: resource.clone(),
            item,
            frame,
            stamp,
        });
        result
    }
}

/// The picture of a card (`.thumb`): 16:9, the video background while it loads or when the
/// clip has none.
#[derive(IntoElement)]
pub struct Thumb {
    path: Option<PathBuf>,
}

impl Thumb {
    /// The picture at `path` (a cached JPEG of the backend), or none.
    pub fn new(path: Option<PathBuf>) -> Self {
        Self { path }
    }
}

impl RenderOnce for Thumb {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        div()
            .relative()
            .w_full()
            .aspect_ratio(16.0 / 9.0)
            .overflow_hidden()
            .bg(c.video_bg)
            .when_some(self.path, |el, path| {
                el.child(img(path).size_full().object_fit(ObjectFit::Cover))
            })
    }
}

/// One section of a grid: an optional header row (a day) and its cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSection {
    /// The section starts with a header row.
    pub header: bool,
    /// The count of cards of the section.
    pub count: usize,
}

impl GridSection {
    /// A section with a header row and `count` cards.
    pub fn with_header(count: usize) -> Self {
        Self {
            header: true,
            count,
        }
    }

    /// A section of `count` cards with no header.
    pub fn plain(count: usize) -> Self {
        Self {
            header: false,
            count,
        }
    }
}

/// One row of the layout.
#[derive(Clone, Copy, Debug)]
enum Row {
    /// The header of a section.
    Header(usize),
    /// The cards `first..end` (indexes over all sections).
    Cards(usize, usize),
}

/// The layout and the scroll position of a grid. Keep it in the view to scroll to a card from
/// the keys: [`GridHandle::columns`] and [`GridHandle::scroll_to`].
#[derive(Clone, Default)]
pub struct GridHandle(Rc<RefCell<GridState>>);

#[derive(Default)]
struct GridState {
    offset: f32,
    view: Bounds<Pixels>,
    content: f32,
    columns: usize,
    visible: usize,
    /// The top and the height of each card of the last layout, by index.
    cards: Vec<(f32, f32)>,
    pending: Option<usize>,
}

impl GridHandle {
    /// A new handle.
    pub fn new() -> Self {
        Self::default()
    }

    /// The count of columns of the last frame (at least 1): Up and Down move by it.
    pub fn columns(&self) -> usize {
        self.0.borrow().columns.max(1)
    }

    /// The count of cards in view in the last frame.
    pub fn visible_cards(&self) -> usize {
        self.0.borrow().visible
    }

    /// Scroll the card `index` into view in the next frame. Draw the view again after it.
    pub fn scroll_to(&self, index: usize) {
        self.0.borrow_mut().pending = Some(index);
    }

    /// Page Down (`down`) or Page Up: scroll by the height of the grid less 1 line, by the
    /// rule of [`super::ScrollArea`] (`scroll::key_scroll`). `true` when the grid moved; draw
    /// the view again after it. It drops a scroll to a card that waits for the next frame.
    pub fn scroll_page(&self, down: bool) -> bool {
        let before = Scrolled::scrolled(self);
        let view = f32::from(Scrolled::view(self).size.height);
        let key = if down { "pagedown" } else { "pageup" };
        let Some(next) = key_scroll(key, before, view, Scrolled::max(self)) else {
            return false;
        };
        if (next - before).abs() < 0.5 {
            return false;
        }
        let mut state = self.0.borrow_mut();
        state.pending = None;
        state.offset = next;
        true
    }
}

impl Scrolled for GridHandle {
    fn view(&self) -> Bounds<Pixels> {
        self.0.borrow().view
    }

    fn max(&self) -> f32 {
        let state = self.0.borrow();
        (state.content - f32::from(state.view.size.height)).max(0.0)
    }

    fn scrolled(&self) -> f32 {
        self.0.borrow().offset
    }

    fn scroll_to(&self, y: f32) {
        let max = Scrolled::max(self);
        self.0.borrow_mut().offset = y.clamp(0.0, max);
    }
}

/// The function that draws the item of an index.
type RenderItem = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;
/// The function that gives the ID of the cell of an index.
type Key = Rc<dyn Fn(usize) -> ElementId>;

/// A grid of cards in sections that lays out and draws only the rows in view, with the scroll
/// bar of the design. Cards are at least `--card-min-width` wide with `--space-3` between them.
#[derive(IntoElement)]
pub struct VirtualGrid {
    id: ElementId,
    sections: Vec<GridSection>,
    cache: Entity<ThumbCache>,
    handle: Option<GridHandle>,
    render_item: RenderItem,
    render_header: Option<RenderItem>,
    header_height: f32,
    card_extra: f32,
    key: Option<Key>,
}

impl VirtualGrid {
    /// A grid of `sections`; `render_item` draws the card of an index (counted over all
    /// sections). The pictures in the cards go through `cache`.
    pub fn new(
        id: impl Into<ElementId>,
        sections: Vec<GridSection>,
        cache: Entity<ThumbCache>,
        render_item: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            sections,
            cache,
            handle: None,
            render_item: Rc::new(render_item),
            render_header: None,
            header_height: tokens::CONTROL_HEIGHT,
            card_extra: 0.0,
            key: None,
        }
    }

    /// The header row of a section: `height` px, drawn by `render` with the section index.
    pub fn header(
        mut self,
        height: f32,
        render: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.header_height = height;
        self.render_header = Some(Rc::new(render));
        self
    }

    /// The height of a card below its 16:9 picture (the title and the data lines).
    pub fn card_extra(mut self, height: f32) -> Self {
        self.card_extra = height;
        self
    }

    /// The ID of the cell of an index, for example from the path of the clip. Without it, the
    /// ID is the index.
    pub fn key(mut self, key: impl Fn(usize) -> ElementId + 'static) -> Self {
        self.key = Some(Rc::new(key));
        self
    }

    /// Use `handle` to scroll to a card from outside.
    pub fn track(mut self, handle: &GridHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
}

impl RenderOnce for VirtualGrid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = match self.handle.clone() {
            Some(handle) => handle,
            None => window
                .use_keyed_state(child_id(&self.id, "grid"), cx, |_, _| GridHandle::new())
                .read(cx)
                .clone(),
        };
        let bar = super::scroll::bar(&self.id, handle.clone(), None, window, cx);
        let id = self.id.clone();
        let cache = self.cache.clone();
        let key: Key = self.key.clone().unwrap_or_else(|| {
            let id = id.clone();
            Rc::new(move |index| child_id(&id, format!("card-{index}")))
        });
        div()
            .image_cache(self.cache.clone())
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .size_full()
            .child(GridBody {
                sections: self.sections,
                handle,
                cache,
                render_item: self.render_item,
                render_header: self.render_header,
                header_height: self.header_height,
                card_extra: self.card_extra,
                key,
            })
            .child(bar)
    }
}

/// The part of the grid that lays out the rows.
struct GridBody {
    sections: Vec<GridSection>,
    handle: GridHandle,
    cache: Entity<ThumbCache>,
    render_item: RenderItem,
    render_header: Option<RenderItem>,
    header_height: f32,
    card_extra: f32,
    key: Key,
}

/// The rows of one frame and the hitbox for the wheel.
struct GridPaint {
    rows: Vec<AnyElement>,
    hitbox: Hitbox,
}

/// The rows of `sections` for `columns`, with the top of each row, its height, and the total
/// height.
fn lay_out(
    sections: &[GridSection],
    columns: usize,
    header_height: f32,
    card_height: f32,
    gap: f32,
) -> (Vec<(f32, f32, Row)>, f32) {
    let mut rows = Vec::new();
    let mut y = 0.0;
    let mut first = 0;
    for (index, section) in sections.iter().enumerate() {
        if section.header {
            rows.push((y, header_height, Row::Header(index)));
            y += header_height;
        }
        let end = first + section.count;
        let mut start = first;
        while start < end {
            let stop = (start + columns).min(end);
            rows.push((y, card_height + gap, Row::Cards(start, stop)));
            y += card_height + gap;
            start = stop;
        }
        first = end;
    }
    (rows, y)
}

impl Element for GridBody {
    type RequestLayoutState = ();
    type PrepaintState = GridPaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            size: gpui::Size {
                width: gpui::Length::Auto,
                height: relative(1.).into(),
            },
            min_size: gpui::Size {
                width: px(0.0).into(),
                height: px(0.0).into(),
            },
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> GridPaint {
        let gap = tokens::SPACE_3;
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        let columns = grid_columns(width, tokens::CARD_MIN_WIDTH, gap);
        let card_width = ((width - gap * (columns as f32 - 1.0)) / columns as f32).max(0.0);
        let card_height = card_width * 9.0 / 16.0 + self.card_extra;
        let (rows, content) = lay_out(
            &self.sections,
            columns,
            self.header_height,
            card_height,
            gap,
        );
        let offset = {
            let mut state = self.handle.0.borrow_mut();
            state.view = bounds;
            state.content = content;
            state.columns = columns;
            state.cards.clear();
            for (top, _, row) in &rows {
                if let Row::Cards(first, end) = row {
                    for _ in *first..*end {
                        state.cards.push((*top, card_height));
                    }
                }
            }
            let max = (content - height).max(0.0);
            if let Some(index) = state.pending.take()
                && let Some(&(top, card)) = state.cards.get(index)
            {
                if top < state.offset {
                    state.offset = top;
                } else if top + card > state.offset + height {
                    state.offset = top + card - height;
                }
            }
            state.offset = state.offset.clamp(0.0, max);
            state.offset
        };
        let shown: Vec<(f32, f32, Row)> = rows
            .into_iter()
            .filter(|(top, row_height, _)| top + row_height > offset && *top < offset + height)
            .collect();
        let visible = shown
            .iter()
            .map(|(_, _, row)| match row {
                Row::Cards(first, end) => end - first,
                Row::Header(_) => 0,
            })
            .sum();
        self.handle.0.borrow_mut().visible = visible;
        let view = window.current_view();
        self.cache
            .update(cx, |cache, _| cache.begin_frame(visible, view));
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let mask = ContentMask { bounds };
        let mut elements = Vec::with_capacity(shown.len());
        window.with_content_mask(Some(mask), |window| {
            for (top, row_height, row) in shown {
                let mut element = match row {
                    Row::Header(section) => div()
                        .id(ElementId::NamedInteger("header".into(), section as u64))
                        .size_full()
                        .children(
                            self.render_header
                                .as_ref()
                                .map(|render| render(section, window, cx)),
                        )
                        .into_any_element(),
                    Row::Cards(first, end) => div()
                        .flex()
                        .gap(px(gap))
                        .children((first..end).map(|index| {
                            div()
                                .id((self.key)(index))
                                .flex_none()
                                .w(px(card_width))
                                .h(px(card_height))
                                .child((self.render_item)(index, window, cx))
                        }))
                        .into_any_element(),
                };
                let space = size(
                    AvailableSpace::Definite(bounds.size.width),
                    AvailableSpace::Definite(px(row_height)),
                );
                element.layout_as_root(space, window, cx);
                element.prepaint_at(
                    point(bounds.left(), bounds.top() + px(top - offset)),
                    window,
                    cx,
                );
                elements.push(element);
            }
        });
        self.cache
            .update(cx, |cache, cx| cache.end_frame(window, cx));
        GridPaint {
            rows: elements,
            hitbox,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        paint: &mut GridPaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for row in &mut paint.rows {
                row.paint(window, cx);
            }
        });
        let hitbox = paint.hitbox.clone();
        let handle = self.handle.clone();
        let view = window.current_view();
        let line = window.line_height();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
                return;
            }
            let delta = f32::from(event.delta.pixel_delta(line).y);
            let before = handle.scrolled();
            Scrolled::scroll_to(&handle, before - delta);
            if handle.scrolled() != before {
                // The grid moved: the scroll area around it keeps its place.
                cx.stop_propagation();
                cx.notify(view);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_follow_the_width() {
        assert_eq!(grid_columns(0.0, 240.0, 12.0), 1);
        assert_eq!(grid_columns(491.0, 240.0, 12.0), 1);
        assert_eq!(grid_columns(492.0, 240.0, 12.0), 2);
        // 2560 px less the sidebar and the paddings.
        assert_eq!(grid_columns(2560.0 - 208.0 - 32.0 - 10.0, 240.0, 12.0), 9);
    }

    #[test]
    fn sections_lay_out_headers_and_rows() {
        let sections = [GridSection::with_header(5), GridSection::with_header(2)];
        let (rows, total) = lay_out(&sections, 3, 28.0, 100.0, 12.0);
        let kinds: Vec<String> = rows
            .iter()
            .map(|(_, _, row)| match row {
                Row::Header(section) => format!("h{section}"),
                Row::Cards(first, end) => format!("{first}..{end}"),
            })
            .collect();
        assert_eq!(kinds, ["h0", "0..3", "3..5", "h1", "5..7"]);
        assert_eq!(total, 28.0 * 2.0 + 112.0 * 3.0);
    }
}
