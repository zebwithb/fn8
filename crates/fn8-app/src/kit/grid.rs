//! The grid of the clip cards (`.clip-grid`): it draws only the rows in view, so 500 or more
//! cards cost no more than one screen. The thumbnails come through [`ThumbCache`], a cache of
//! [`THUMB_CACHE_SIZE`] pictures that drops the oldest one from the GPU atlas.

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, ElementId, Entity, ImageCache, ImageCacheError,
    ImageCacheItem, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
    RenderImage, RenderOnce, Resource, Styled as _, StyledImage as _, UniformListScrollHandle,
    Window, canvas, div, img, prelude::FluentBuilder as _, px, uniform_list,
};

use super::child_id;
use crate::theme::{size, theme};

/// The pictures that the cache keeps: 8 rows of 6 cards on a screen of 2560 x 1440, twice.
pub const THUMB_CACHE_SIZE: usize = 96;

/// The count of columns of cards of `min` px with `gap` px between them in `width` px
/// (`repeat(auto-fill, minmax(min, 1fr))`). At least 1.
pub fn grid_columns(width: f32, min: f32, gap: f32) -> usize {
    (((width + gap) / (min + gap)).floor() as usize).max(1)
}

/// A bounded image cache: the last [`THUMB_CACHE_SIZE`] (or another capacity) pictures that a
/// view drew. The oldest picture leaves the cache and the atlas of the window.
pub struct ThumbCache {
    capacity: usize,
    /// The hashes of the resources, the newest first.
    order: VecDeque<u64>,
    items: std::collections::HashMap<u64, ImageCacheItem>,
}

impl ThumbCache {
    /// A new cache of `capacity` pictures.
    pub fn new(capacity: usize, cx: &mut App) -> Entity<Self> {
        let cache = cx.new(|_| Self {
            capacity: capacity.max(1),
            order: VecDeque::new(),
            items: std::collections::HashMap::new(),
        });
        cx.observe_release(&cache, |cache, cx| {
            for (_, item) in std::mem::take(&mut cache.items) {
                if let Some(Ok(image)) = item.get() {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        cache
    }

    /// The count of pictures in the cache.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// The cache is empty.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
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
        if let Some(item) = self.items.get(&hash) {
            if let Some(at) = self.order.iter().position(|h| *h == hash) {
                self.order.remove(at);
            }
            self.order.push_front(hash);
            return item.use_image(window);
        }
        while self.items.len() >= self.capacity {
            let Some(oldest) = self.order.pop_back() else {
                break;
            };
            if let Some(item) = self.items.remove(&oldest)
                && let Some(Ok(image)) = item.get()
            {
                cx.drop_image(image, Some(window));
            }
        }
        let item = ImageCacheItem::new(resource, cx);
        let result = item.use_image(window);
        self.items.insert(hash, item);
        self.order.push_front(hash);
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

/// The function that draws the item of an index.
type RenderItem = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// A grid of `count` items that draws only the rows in view, with the scroll bar of the
/// design. Each row has the same height. The columns follow the width: cards of at least
/// `--card-min-width` with `--space-3` between them.
#[derive(IntoElement)]
pub struct VirtualGrid {
    id: ElementId,
    count: usize,
    cache: Entity<ThumbCache>,
    scroll: Option<UniformListScrollHandle>,
    render_item: RenderItem,
}

impl VirtualGrid {
    /// A grid of `count` items; `render_item` draws the item of an index. The pictures in the
    /// items go through `cache`.
    pub fn new(
        id: impl Into<ElementId>,
        count: usize,
        cache: Entity<ThumbCache>,
        render_item: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            count,
            cache,
            scroll: None,
            render_item: Rc::new(render_item),
        }
    }

    /// Use `handle` to scroll to a row from outside.
    pub fn track(mut self, handle: &UniformListScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }
}

impl RenderOnce for VirtualGrid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let width = window
            .use_keyed_state(child_id(&self.id, "width"), cx, |_, _| {
                Rc::new(Cell::new(0.0f32))
            })
            .read(cx)
            .clone();
        let scroll = match self.scroll {
            Some(handle) => handle,
            None => window
                .use_keyed_state(child_id(&self.id, "scroll"), cx, |_, _| {
                    UniformListScrollHandle::new()
                })
                .read(cx)
                .clone(),
        };
        let gap = size::SPACE_3;
        let columns = grid_columns(width.get(), size::CARD_MIN_WIDTH, gap);
        let rows = self.count.div_ceil(columns);
        let count = self.count;
        let render_item = Rc::clone(&self.render_item);
        let list = uniform_list(
            child_id(&self.id, "rows"),
            rows,
            move |range, window, cx| {
                range
                    .map(|row| {
                        let first = row * columns;
                        let cells = (first..first + columns).map(|index| {
                            let cell = div().flex_1().min_w_0();
                            if index < count {
                                cell.child(render_item(index, window, cx))
                            } else {
                                cell
                            }
                        });
                        div()
                            .flex()
                            .gap(px(gap))
                            .pb(px(gap))
                            .children(cells)
                            .into_any_element()
                    })
                    .collect()
            },
        )
        .track_scroll(&scroll)
        .flex_1()
        .h_full();
        let measure = Rc::clone(&width);
        let base = scroll.0.borrow().base_handle.clone();
        div()
            .image_cache(self.cache.clone())
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .size_full()
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        canvas(
                            move |bounds, window, _| {
                                let now = f32::from(bounds.size.width);
                                if (now - measure.get()).abs() > 0.5 {
                                    // A new width: draw once more with the new columns.
                                    measure.set(now);
                                    window.request_animation_frame();
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(list),
            )
            .child(super::scroll::bar(&self.id, base, window, cx))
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
}
