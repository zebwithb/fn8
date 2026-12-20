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
/// Each method that changes the play notifies the entity, so that the views that read it
/// draw again. While the window is hidden, the player pauses (as the Svelte player did on
/// `visibilitychange`).
pub struct Player {
    playback: Playback,
    _wake: Task<()>,
    _visibility: Subscription,
}

impl Player {
    /// Opens the clip at `path` for a picture area of `area` (width, height) device pixels,
    /// paused on its first frame. The [`video`] element sets the real area when it draws.
    pub fn open(
        path: &Path,
        area: (u32, u32),
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Entity<Self>, PlayerError> {
        let playback = Playback::open(path, area)?;
        Ok(Self::with_playback(playback, window, cx))
    }

    pub(crate) fn with_playback(
        playback: Playback,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            // The decoder wakes this task when the first frame of a seek is ready; paused,
            // nothing else draws it. Waiting uses no timer.
            let wake = Arc::clone(playback.wake());
            let task = cx.spawn(async move |this, cx| {
                loop {
                    wake.wait().await;
                    if this
                        .update(cx, |_: &mut Player, cx: &mut Context<Player>| cx.notify())
                        .is_err()
                    {
                        break;
                    }
                }
            });
            let visibility = cx.observe_window_visibility(window, |this, visibility, _, cx| {
                if !visibility.is_visible() && this.playback.is_playing() {
                    this.playback.pause();
                    cx.notify();
                }
            });
            Self {
                playback,
                _wake: task,
                _visibility: visibility,
            }
        })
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

    /// Plays from the current position. At the end of the clip, play starts at 0.
    pub fn play(&mut self, cx: &mut Context<Self>) {
        self.playback.play();
        cx.notify();
    }

    /// Pauses. The picture and the position stay.
    pub fn pause(&mut self, cx: &mut Context<Self>) {
        self.playback.pause();
        cx.notify();
    }

    /// Plays when paused, pauses when playing.
    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.playback.toggle();
        cx.notify();
    }

    /// Moves to clip time `seconds`, exact to the frame. Call it for each move of a drag:
    /// the newest seek wins.
    pub fn seek(&mut self, seconds: f64, cx: &mut Context<Self>) {
        self.playback.seek(seconds);
        cx.notify();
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

    /// Gives each picture of this player back to GPUI: the image atlas of the GPU keeps none
    /// of them. A screen calls it just before it drops the player, because a dropped player
    /// cannot reach the atlas: each picture that it leaves there stays until the window
    /// clears it, up to 5.8 MB of GPU memory for each opened clip at 1600 x 900.
    ///
    /// The editor calls it in the update where it closes the clip, and the Library when the
    /// preview of a card ends. With the player in `self.player: Option<Entity<Player>>` of
    /// the screen:
    ///
    /// ```ignore
    /// if let Some(player) = self.player.take() {
    ///     player.update(cx, |player, cx| player.release_pictures(window, cx));
    /// }
    /// ```
    ///
    /// `window` is the window that draws the player. The player pauses and holds no picture
    /// after the call (see [`Playback::release`]). GPUI removes a picture at once, except the
    /// picture of the last frame of the window: that one goes when the window draws its next
    /// frame, which this call asks for.
    pub fn release_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for picture in self.playback.release() {
            cx.drop_image(picture, Some(window));
        }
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
    }
}

/// The element of [`video`].
pub struct Video {
    player: Entity<Player>,
    style: StyleRefinement,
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
        style.paint(bounds, window, cx, |window, cx| {
            let scale = window.scale_factor();
            let area = (
                (bounds.size.width.as_f32() * scale).round().max(1.0) as u32,
                (bounds.size.height.as_f32() * scale).round().max(1.0) as u32,
            );
            let (image, retired, playing, clip) = player.update(cx, |p, _| {
                let playback = &mut p.playback;
                playback.set_area(area);
                playback.advance();
                let info = playback.info();
                let clip = (info.width, info.height);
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
                let fitted = fit_bounds(bounds, clip);
                if let Err(e) =
                    window.paint_image(bounds, fitted, Corners::default(), image, 0, false)
                {
                    tracing::warn!("player picture not drawn: {e}");
                }
            }
            if playing {
                follow(player, window.current_view(), window);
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
