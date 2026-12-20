//! The hover preview of a card (`card_preview.ts`, `Thumb.svelte`, WP-MD3): while the pointer
//! rests on a card for [`fn8_view::card_preview::PREVIEW_DELAY_MS`], its picture plays the clip
//! muted from the start, in a loop. Only 1 card plays at a time
//! ([`fn8_view::card_preview::CardPreview`]).
//!
//! The player decodes on the CPU (`fn8-player`). It opens no sound output: the preview is
//! muted. When the preview ends, each picture that it drew leaves the image atlas of the GPU.
//!
//! CCR 2: `fn8_player::Player` keeps its last picture in the atlas when it drops (it has no
//! release of its picture), so this file draws a [`Playback`] with its own element and drops
//! the pictures itself ([`CardPlayer::stop`]). With `Player::release(window, cx)` in
//! `fn8-player`, this file uses `Player` and `fn8_player::video`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fn8_player::{Playback, PlayerError};
use gpui::{
    App, AppContext as _, Bounds, Corners, Element, ElementId, Entity, EntityId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, RenderImage, Style, Window, point, size,
};

/// The player of the card that plays its preview.
pub struct CardPlayer {
    /// The clip of the card (the original: the key of the preview).
    path: PathBuf,
    playback: Playback,
    /// The pictures that the element drew: each leaves the atlas at the end.
    drawn: Vec<Arc<RenderImage>>,
    /// The count of the frames that drew the preview.
    frames: u64,
}

impl CardPlayer {
    /// Open the file `file` of the card of `path` for a picture of `area` device pixels, and
    /// play it. An error: the video of the card does not play (`Broken`).
    pub fn open(
        path: &Path,
        file: &Path,
        area: (u32, u32),
        cx: &mut App,
    ) -> Result<Entity<Self>, PlayerError> {
        let mut playback = Playback::open(file, area)?;
        playback.play();
        let path = path.to_path_buf();
        Ok(cx.new(|_| Self {
            path,
            playback,
            drawn: Vec::new(),
            frames: 0,
        }))
    }

    /// The clip of the card that plays.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The count of the frames that drew the preview.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The pictures of the preview that are in the atlas of the GPU now.
    pub fn pictures(&self) -> usize {
        self.drawn.len()
    }

    /// The end of the preview: the player stops, and each picture that it drew leaves the
    /// image atlas of the GPU.
    pub fn stop(&mut self, window: &mut Window, cx: &mut App) {
        self.playback.pause();
        self.drawn.extend(self.playback.take_retired());
        for image in self.drawn.drain(..) {
            cx.drop_image(image, Some(window));
        }
    }
}

/// The element that draws the picture of a [`CardPlayer`] over the thumbnail, with the aspect
/// ratio of the clip filled (`object-fit: cover` of the picture). It draws nothing until the
/// first frame is decoded: until then the thumbnail stays visible.
pub struct PreviewVideo {
    player: Entity<CardPlayer>,
    view: EntityId,
}

/// The preview of `player`; `view` draws again when a new frame is due.
pub fn preview_video(player: &Entity<CardPlayer>, view: EntityId) -> PreviewVideo {
    PreviewVideo {
        player: player.clone(),
        view,
    }
}

impl Element for PreviewVideo {
    type RequestLayoutState = ();
    type PrepaintState = ();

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
        let mut style = Style::default();
        style.size.width = gpui::relative(1.).into();
        style.size.height = gpui::relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let scale = window.scale_factor();
        let area = (
            (f32::from(bounds.size.width) * scale).round().max(1.0) as u32,
            (f32::from(bounds.size.height) * scale).round().max(1.0) as u32,
        );
        let (image, retired, playing, clip) = self.player.update(cx, |player, _| {
            let playback = &mut player.playback;
            playback.set_area(area);
            playback.advance();
            // The loop of the preview: at the end, it plays from the start.
            if !playback.is_playing() {
                playback.seek(0.0);
                playback.play();
            }
            let info = playback.info();
            let clip = (info.width, info.height);
            let image = playback.image();
            player.frames += 1;
            (image, playback.take_retired(), playback.is_playing(), clip)
        });
        // A picture that left the screen leaves the memory of the GPU at once.
        for old in retired {
            self.player.update(cx, |player, _| {
                player.drawn.retain(|i| !Arc::ptr_eq(i, &old))
            });
            cx.drop_image(old, Some(window));
        }
        if let Some(image) = image {
            self.player.update(cx, |player, _| {
                if !player.drawn.iter().any(|i| Arc::ptr_eq(i, &image)) {
                    player.drawn.push(Arc::clone(&image));
                }
            });
            let cover = cover_bounds(bounds, clip);
            window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                if let Err(error) =
                    window.paint_image(cover, cover, Corners::default(), image, 0, false)
                {
                    tracing::warn!("preview picture not drawn: {error}");
                }
            });
        }
        if playing {
            follow(self.player.clone(), self.view, window);
        }
    }
}

/// While the preview plays, checks at each frame of the window whether a new picture is due,
/// and draws `view` again only then.
fn follow(player: Entity<CardPlayer>, view: EntityId, window: &mut Window) {
    window.on_next_frame(move |window, cx| {
        let (playing, due) = player.update(cx, |player, _| {
            let playback = &mut player.playback;
            let playing = playback.is_playing();
            (playing, playing && playback.needs_draw())
        });
        if due {
            cx.notify(view);
        } else if playing {
            follow(player, view, window);
        }
    });
}

/// The box with the aspect ratio of `clip` (width, height) that covers `bounds`, centered.
fn cover_bounds(bounds: Bounds<Pixels>, clip: (u32, u32)) -> Bounds<Pixels> {
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let aspect = clip.0.max(1) as f32 / clip.1.max(1) as f32;
    let (fw, fh) = if w / h.max(f32::EPSILON) > aspect {
        (w, w / aspect)
    } else {
        (h * aspect, h)
    };
    Bounds {
        origin: point(
            bounds.origin.x + Pixels::from((w - fw) / 2.0),
            bounds.origin.y + Pixels::from((h - fh) / 2.0),
        ),
        size: size(Pixels::from(fw), Pixels::from(fh)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::px;

    #[test]
    fn a_picture_of_another_shape_covers_the_box() {
        let bounds = Bounds {
            origin: point(px(10.0), px(20.0)),
            size: size(px(160.0), px(90.0)),
        };
        // 4:3 in a 16:9 box: as wide as the box, higher, centered.
        let cover = cover_bounds(bounds, (400, 300));
        assert_eq!(cover.size.width, px(160.0));
        assert_eq!(cover.size.height, px(120.0));
        assert_eq!(cover.origin.y, px(5.0));
        // The same shape: the box itself.
        assert_eq!(cover_bounds(bounds, (1600, 900)), bounds);
    }
}
