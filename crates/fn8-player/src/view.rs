//! The player in GPUI: an entity that owns a [`Playback`], and the element that draws its
//! picture.

use std::path::Path;
use std::sync::Arc;

use gpui::{
    App, AppContext as _, Bounds, Context, Corners, Element, ElementId, Entity, EntityId,
    GlobalElementId, InspectorElementId, LayoutId, Pixels, Refineable as _, Style, StyleRefinement,
    Styled, Subscription, Task, Window, point, relative, size,
};

use crate::PlayerError;
use crate::media::ClipInfo;
use crate::playback::{PlayStats, Playback};
use crate::sound::{SoundOutput, SoundSource};

/// The player of one clip in a GPUI window. Draw it with [`video`].
///
/// Each method that changes the play notifies the entity, and the view that drew the
/// picture last ([`Video`] keeps it): a cached view that draws [`video`] draws the frame of a
/// paused seek and starts the frames of a play with no observer of its own. While the window
/// is hidden, the player pauses (as the Svelte player did on `visibilitychange`).
pub struct Player {
    playback: Playback,
    /// The view that drew the picture last (`window.current_view()` in [`Video`]'s paint).
    view: Option<EntityId>,
    _wake: Task<()>,
    _visibility: Subscription,
}

impl Player {
    /// Opens the clip at `path` for a picture area of `area` (width, height) device pixels,
    /// paused on its first frame. The [`video`] element sets the real area when it draws.
    ///
    /// The open waits for FFmpeg to open and read the clip: on the thread of the window it
    /// stalls the window. A screen that opens a clip while the window draws opens the
    /// [`Playback`] on the background executor and gives it to [`Self::with_playback`].
    pub fn open(
        path: &Path,
        area: (u32, u32),
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Entity<Self>, PlayerError> {
        let playback = Playback::open(path, area)?;
        Ok(Self::with_playback(playback, window, cx))
    }

    /// The player of `playback` in `window`. [`Playback::open`] works on any thread, so the
    /// slow part of [`Self::open`] can run on the background executor:
    ///
    /// ```ignore
    /// let open = cx.background_spawn(async move { Playback::open(&path, area) });
    /// // later, on the thread of the window:
    /// let player = Player::with_playback(open.await?, window, cx);
    /// ```
    pub fn with_playback(playback: Playback, window: &mut Window, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            // The decoder wakes this task when the first frame of a seek is ready; paused,
            // nothing else draws it. Waiting uses no timer.
            let wake = Arc::clone(playback.wake());
            let task = cx.spawn(async move |this, cx| {
                loop {
                    wake.wait().await;
                    if this
                        .update(cx, |player: &mut Player, cx: &mut Context<Player>| {
                            player.changed(cx)
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
            let visibility = cx.observe_window_visibility(window, |this, visibility, _, cx| {
                if !visibility.is_visible() && this.playback.is_playing() {
                    this.playback.pause();
                    this.changed(cx);
                }
            });
            Self {
                playback,
                view: None,
                _wake: task,
                _visibility: visibility,
            }
        })
    }

    /// Notify the player and the view that drew its picture last: a cached view that draws
    /// [`video`] observes nothing, and a notify of the player alone draws it not again.
    fn changed(&self, cx: &mut Context<Self>) {
        cx.notify();
        if let Some(view) = self.view {
            App::notify(cx, view);
        }
    }

    /// The facts of the clip.
    pub fn info(&self) -> &ClipInfo {
        self.playback.info()
    }

    /// The length of the clip in seconds.
    pub fn duration(&self) -> f64 {
        self.playback.duration()
    }

    /// The clip time in seconds.
    pub fn position(&self) -> f64 {
        self.playback.position()
    }

    /// The clip time of the picture on the screen.
    pub fn image_time(&self) -> Option<f64> {
        self.playback.image_time()
    }

    /// True while the clip plays.
    pub fn is_playing(&self) -> bool {
        self.playback.is_playing()
    }

    /// The play rate (1.0 is the normal speed).
    pub fn rate(&self) -> f64 {
        self.playback.rate()
    }

    /// The counts since the player opened, with the dropped frames.
    pub fn stats(&self) -> PlayStats {
        self.playback.stats()
    }

    /// Plays from the current position. At the end of the clip, play starts at 0. The view
    /// that drew the picture last draws again: its paint starts the frames of the play.
    pub fn play(&mut self, cx: &mut Context<Self>) {
        self.playback.play();
        self.changed(cx);
    }

    /// Pauses. The picture and the position stay.
    pub fn pause(&mut self, cx: &mut Context<Self>) {
        self.playback.pause();
        self.changed(cx);
    }

    /// Plays when paused, pauses when playing.
    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.playback.toggle();
        self.changed(cx);
    }

    /// Moves to clip time `seconds`, exact to the frame. Call it for each move of a drag:
    /// the newest seek wins. Paused, the view that drew the picture last draws the frame of
    /// the seek when the decoder has it.
    pub fn seek(&mut self, seconds: f64, cx: &mut Context<Self>) {
        self.playback.seek(seconds);
        self.changed(cx);
    }

    /// Plays the clip again from the start at its end, with no pause (`loop` of the hover
    /// preview of a card, `card_preview.ts`), or stops at the end (`false`, the default).
    pub fn set_looping(&mut self, looping: bool, cx: &mut Context<Self>) {
        self.playback.set_looping(looping);
        self.changed(cx);
    }

    /// Sets the play rate (1.0 is the normal speed).
    pub fn set_rate(&mut self, rate: f64, cx: &mut Context<Self>) {
        self.playback.set_rate(rate);
        cx.notify();
    }

    /// Plays `source` through `output` from the next play on (see [`Playback::set_sound`]).
    pub fn set_sound(
        &mut self,
        source: Box<dyn SoundSource>,
        output: Box<dyn SoundOutput>,
        cx: &mut Context<Self>,
    ) {
        self.playback.set_sound(source, output);
        cx.notify();
    }

    /// Plays no sound from now on.
    pub fn clear_sound(&mut self, cx: &mut Context<Self>) {
        self.playback.clear_sound();
        cx.notify();
    }

    /// Gives each picture of this player back to GPUI while the player stays alive: the image
    /// atlas of the GPU then keeps none of them (up to 5.8 MB for a picture of 1600 x 900).
    /// A screen that keeps a player for later calls it, for example for a clip that is open
    /// and not shown. A player that drops needs no call: GPUI removes a picture by itself when
    /// its last owner drops.
    ///
    /// ```ignore
    /// player.update(cx, |player, cx| player.release_pictures(window, cx));
    /// ```
    ///
    /// `window` is the window that draws the player. The player pauses and holds no picture
    /// after the call (see [`Playback::release`]). GPUI removes a picture at once, except the
    /// picture of the last frame of the window: that one goes when the window draws its next
    /// frame. The call asks the window for that frame, also when a cached view draws the
    /// player (a notify of the player alone draws no cached view again).
    pub fn release_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for picture in self.playback.release() {
            cx.drop_image(picture, Some(window));
        }
        window.refresh();
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn playback(&self) -> &Playback {
        &self.playback
    }

    #[cfg(test)]
    pub(crate) fn playback_mut(&mut self) -> &mut Playback {
        &mut self.playback
    }
}

/// The element that draws the picture of `player` in its box, centered with the aspect
/// ratio of the clip. By default it fills its parent; style it like a `div`.
pub fn video(player: &Entity<Player>) -> Video {
    let mut style = StyleRefinement::default();
    style.size.width = Some(relative(1.).into());
    style.size.height = Some(relative(1.).into());
    Video {
        player: player.clone(),
        style,
        cover: false,
    }
}

/// The element of [`video`].
pub struct Video {
    player: Entity<Player>,
    style: StyleRefinement,
    cover: bool,
}

impl Video {
    /// The picture fills its box and the part outside the box is cut (`object-fit: cover`
    /// of the hover preview of a card, `Thumb.svelte`), in place of the whole picture in the
    /// box with bars (the default, `contain`).
    pub fn cover(mut self) -> Self {
        self.cover = true;
        self
    }
}

impl Styled for Video {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Element for Video {
    type RequestLayoutState = Style;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Style) {
        let mut style = Style::default();
        style.refine(&self.style);
        let layout_id = window.request_layout(style.clone(), [], cx);
        (layout_id, style)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Style,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        style: &mut Style,
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let player = self.player.clone();
        let cover = self.cover;
        style.paint(bounds, window, cx, |window, cx| {
            let scale = window.scale_factor();
            let view = window.current_view();
            let (image, retired, playing, clip) = player.update(cx, |p, _| {
                // A notify of the player draws this view again: a seek or a play from code.
                p.view = Some(view);
                let playback = &mut p.playback;
                let info = playback.info();
                let clip = (info.width, info.height);
                // A cover picture is decoded at the size of the box that it covers.
                let shown = if cover {
                    cover_bounds(bounds, clip)
                } else {
                    bounds
                };
                let area = (
                    (shown.size.width.as_f32() * scale).round().max(1.0) as u32,
                    (shown.size.height.as_f32() * scale).round().max(1.0) as u32,
                );
                playback.set_area(area);
                playback.advance();
                (
                    playback.image(),
                    playback.take_retired(),
                    playback.is_playing(),
                    clip,
                )
            });
            // A picture that left the screen leaves the memory of the GPU at once.
            for old in retired {
                cx.drop_image(old, Some(window));
            }
            if let Some(image) = image {
                // `paint_image` draws the part of the picture inside `bounds`: a cover picture
                // is cut at the box.
                let placed = picture_bounds(bounds, clip, cover);
                if let Err(e) =
                    window.paint_image(bounds, placed, Corners::default(), image, 0, false)
                {
                    tracing::warn!("player picture not drawn: {e}");
                }
            }
            if playing {
                follow(player, view, window);
            }
        });
    }
}

/// While the clip plays, checks at each frame of the window whether a new picture is due,
/// and draws `view` again only then.
fn follow(player: Entity<Player>, view: EntityId, window: &mut Window) {
    window.on_next_frame(move |window, cx| {
        let (playing, due) = player.update(cx, |p, _| {
            let playing = p.playback.is_playing();
            (playing, playing && p.playback.needs_draw())
        });
        if due {
            cx.notify(view);
        } else if playing {
            follow(player, view, window);
        }
    });
}

/// The place of the picture of a clip of `clip` (width, height) in `bounds`: inside it with
/// bars ([`fit_bounds`]), or over it and cut ([`cover_bounds`], `cover`).
pub(crate) fn picture_bounds(
    bounds: Bounds<Pixels>,
    clip: (u32, u32),
    cover: bool,
) -> Bounds<Pixels> {
    if cover {
        cover_bounds(bounds, clip)
    } else {
        fit_bounds(bounds, clip)
    }
}

/// The smallest box with the aspect ratio of `clip` (width, height) that covers `bounds`,
/// centered on it.
fn cover_bounds(bounds: Bounds<Pixels>, clip: (u32, u32)) -> Bounds<Pixels> {
    let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
    let aspect = clip.0.max(1) as f32 / clip.1.max(1) as f32;
    let (cw, ch) = if w / h.max(f32::EPSILON) > aspect {
        (w, w / aspect)
    } else {
        (h * aspect, h)
    };
    Bounds {
        origin: point(
            bounds.origin.x + Pixels::from((w - cw) / 2.0),
            bounds.origin.y + Pixels::from((h - ch) / 2.0),
        ),
        size: size(Pixels::from(cw), Pixels::from(ch)),
    }
}

/// The largest box with the aspect ratio of `clip` (width, height), centered in `bounds`.
fn fit_bounds(bounds: Bounds<Pixels>, clip: (u32, u32)) -> Bounds<Pixels> {
    let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
    let aspect = clip.0.max(1) as f32 / clip.1.max(1) as f32;
    let (fw, fh) = if w / h.max(f32::EPSILON) > aspect {
        (h * aspect, h)
    } else {
        (w, w / aspect)
    };
    Bounds {
        origin: point(
            bounds.origin.x + Pixels::from((w - fw) / 2.0),
            bounds.origin.y + Pixels::from((h - fh) / 2.0),
        ),
        size: size(Pixels::from(fw), Pixels::from(fh)),
    }
}
