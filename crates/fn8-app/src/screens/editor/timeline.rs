//! The part of the editor for the player of WP-GP1 and the parts under it (`Editor.svelte`,
//! `Timeline.svelte`, `GainSlider.svelte`, `player.ts`, `audio.ts`): the picture (the video
//! frames of `fn8-player`), the transport (play, the time, the length, mute, the volume), the
//! tools row `Edit`, and the timeline with the ruler, the highlights, the text and subtitle bars,
//! the speaker lanes of the workspace `Subtitles`, the filmstrip, the trim handles, the splits,
//! the removed parts, the speed parts and the sound lanes with their waveform, volume and mute.
//!
//! Each piece is a view of its own: [`PictureView`] (the video), [`TransportView`] (the time),
//! [`ToolsView`] (the tools row), the rows of the timeline and its playhead. Only the picture,
//! the transport and the playhead observe the playhead, and the state sends no event for a
//! frame of the player. GPUI 0.3 still draws each view again whose descendant changed, and
//! each cached view inside it (`prepaint_view` sets `refreshing`): a frame of the player draws
//! the editor once. The layout of the editor (`mod.rs`) places the picture, the transport and
//! the tools row; this view ([`TimelinePart`]) is the timeline.
//!
//! The player follows the shared state: `playing`, the event `Seek`, the edits (a removed part
//! is skipped, each part plays at its speed: the rule of `player.ts`), and it writes the
//! playhead. The sound is a [`MixSound`] of the decoded tracks (`decode_track` of the backend)
//! with the volume and the mute of each lane; the output opens on the first play with sound,
//! never in `--demo`. A clip with no video file (each clip of the mock) has no player: the
//! picture box is empty and the rest of the editor works.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use fn8_player::{Player, SoundFormat, SoundSource, WasapiOutput, video};
use fn8_types::edit::{ClipEdits, MIN_LINE_MS, Speed, VoiceTrack};
use fn8_types::highlight::HighlightKind;
use fn8_types::tracks::{LEVEL_FLOOR_DB, TrackId};
use fn8_ui::types::SpeakerChange;
use fn8_view::audio::StretchCache;
use fn8_view::edits::{
    Drag as EditDrag, GainPatch, OutputSegment, SPEEDS, can_toggle_remove, clip_to_output,
    crop_frame, for_export, is_kept, join_split, move_split, move_text_time, output_segments,
    output_to_clip, part_index_at, removed_ms, set_crop, set_handles, set_mix, set_speed,
    set_track, speed_parts, split_near, split_or_join, splits_of, text_index_at, track_mix,
};
use fn8_view::format::{clock, seconds};
use fn8_view::speakers::{lane_speakers, next_of_speaker, previous_of_speaker};
use fn8_view::subtitles::move_line_time;
use fn8_view::waveform::{COLUMN_PX, WAVE_FLOOR_DB, db_text, gain_text, kept_peak_db};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, DispatchPhase, ElementId, Entity, FontWeight,
    HitboxBehavior, HitboxId, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, ParentElement as _, Pixels, Render, RenderImage, Role,
    SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled as _, StyledImage as _,
    Subscription, Task, WeakEntity, Window, canvas, div, fill, img, point, px, relative, size,
};

use super::{EditorEvent, EditorPart, EditorState, Selection};
use crate::icons::IconName;
use crate::kit::speaker_name::{SpeakerName, SpeakerNameEvent};
use crate::kit::{
    Button, Help, Icon, IconButton, Segment, Segmented, Slider, StyleExt as _, child_id, data,
    focus_ring, key, picture_area, text, tip_view, use_focus,
};
use crate::model::{AppModel, PartKind};
use crate::shell::AppView;
use crate::theme::{font, size, theme};

/// The shortest selection (`MIN_LENGTH_MS` of `Timeline.svelte`).
const MIN_LENGTH_MS: f64 = 1_000.0;
/// A dragged handle goes to a whole second within this distance, unless Alt is down.
const MAGNET_PX: f32 = 6.0;
/// A pointer that moves less than this on a split is a click, not a drag.
const CLICK_PX: f32 = 3.0;
/// The frames of the filmstrip.
pub const FRAMES: usize = 12;
/// The size of a picture of the filmstrip.
const FRAME_SIZE: (u32, u32) = (160, 90);
/// The height of a folded speaker lane and of an unfolded one (`.tl-row--speaker`).
const SPEAKER_LANE: f32 = 24.0;
const SPEAKER_LANE_UNFOLDED: f32 = 44.0;
/// In an unfolded speaker lane: the bars and the ends keep their height at the top, and the
/// voice is the lowest 20 px (`.tl-row--speaker.is-unfolded .sub-bar`, `.sub-end`, `.spk-wave`).
const UNFOLDED_BAR: f32 = 19.0;
const UNFOLDED_END: f32 = 23.0;
const VOICE_HEIGHT: f32 = 20.0;
/// The video row in the workspace with the video and the sound lanes folded.
const FOLDED_VIDEO_HEIGHT: f32 = 20.0;
/// The new waveforms wait this long after the last change of the lane width.
const LEVELS_DELAY_MS: u64 = 150;
/// The volume of the player when the editor opens (`volume` of `Editor.svelte`).
const START_VOLUME: u8 = 70;
/// The ceiling of the limiter of the player: -1 dBFS (`fn8_media::LIMIT_CEILING`).
const LIMIT_CEILING: f32 = 0.891_250_9;

/// The help of the head `Tracks`.
pub const TIP_TRACKS: &str =
    "Each lane shows one sound track, with its volume and its peak level in dB.";
/// The help of the head `Tracks` of an old clip.
pub const TIP_TRACKS_OLD: &str =
    "This clip has only the mixed sound, because an older fn8 version saved it.";
/// The help of the head `Speakers` of the workspace.
pub const TIP_SPEAKERS: &str =
    "Each lane has the lines of one speaker, and the keys 1 to 7 move the selected line.";
/// The help of the tool `Speed`.
pub const TIP_SPEED: &str =
    "The speed applies to the part at the playhead, and the sound keeps its pitch.";
/// The help of the tool `Crop`.
pub const TIP_CROP: &str =
    "9:16 is the vertical format for TikTok and Shorts, and a drag moves the frame.";

/// The word of a speed: `0.5x`, `1x`, `2x`, `4x`.
pub fn speed_text(speed: Speed) -> &'static str {
    match speed {
        Speed::Half => "0.5x",
        Speed::Normal => "1x",
        Speed::Double => "2x",
        Speed::Quadruple => "4x",
    }
}

/// A sound lane of the timeline: a track of the clip, or the `Mix` lane of an old clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    /// A track.
    Track(TrackId),
    /// The mixed sound of a clip that has no tracks.
    Mix,
}

/// The sound lanes of the open clip, in the order of the editor (`lanes` of `Editor.svelte`).
pub fn lanes_of(state: &EditorState) -> Vec<Lane> {
    if state.clip().is_none() {
        return Vec::new();
    }
    let tracks = state.tracks();
    if tracks.is_empty() {
        vec![Lane::Mix]
    } else {
        tracks.into_iter().map(Lane::Track).collect()
    }
}

/// The name of lane `lane` (the title of its track, or `Mix`).
fn lane_name(state: &EditorState, lane: Lane) -> SharedString {
    match lane {
        Lane::Mix => "Mix".into(),
        Lane::Track(id) => state
            .clip()
            .and_then(|clip| clip.tracks.iter().find(|track| track.id == id))
            .map_or_else(
                || format!("{id:?}").into(),
                |track| track.title.clone().into(),
            ),
    }
}

/// The volume and the mute of lane `lane` in `edits`.
fn lane_mix(edits: &ClipEdits, lane: Lane) -> (i8, bool) {
    match lane {
        Lane::Mix => (edits.mix_gain_db, edits.mix_muted),
        Lane::Track(id) => {
            let mix = track_mix(edits, id);
            (mix.gain_db, mix.muted)
        }
    }
}

/// The edits with a new volume or mute of lane `lane` (`setLane` of `Editor.svelte`).
pub fn set_lane(edits: &ClipEdits, lane: Lane, patch: GainPatch) -> Option<ClipEdits> {
    match lane {
        Lane::Mix => set_mix(edits, patch),
        Lane::Track(id) => set_track(edits, id, patch),
    }
}

/// The length of a frame of the open clip in ms.
fn frame_ms(state: &EditorState) -> f64 {
    1000.0 / f64::from(state.clip().map_or(60, |clip| clip.fps).max(1))
}

/// The JavaScript `Math.round` (a half rounds up).
fn round_js(value: f64) -> f64 {
    (value + 0.5).floor()
}

// ---------- The media of the clip: the player, the volume, the waveforms, the filmstrip ----------

/// The media of the open clip that the pieces of the part show: the player, the volume and the
/// mute of the player, the waveform of each lane and the pictures of the filmstrip.
#[derive(Default)]
pub struct Media {
    player: Option<Entity<Player>>,
    file: Option<PathBuf>,
    volume: u8,
    muted: bool,
    columns: usize,
    levels: HashMap<Lane, (usize, Vec<(f32, f32)>)>,
    frames: Vec<Arc<RenderImage>>,
    /// Raised at each change that the rows of the timeline show (the waveforms, the
    /// filmstrip, the width of the lanes): a change of the volume draws no row.
    rows: u64,
}

impl Media {
    /// The player of the clip, when its file opened.
    pub fn player(&self) -> Option<&Entity<Player>> {
        self.player.as_ref()
    }

    /// The file of the clip that the player opened, or tried to open.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// The volume of the player (0 to 100).
    pub fn volume(&self) -> u8 {
        self.volume
    }

    /// The player is muted (M).
    pub fn muted(&self) -> bool {
        self.muted
    }

    /// The waveform of lane `lane` at the width of the lanes, once read.
    pub fn levels(&self, lane: Lane) -> Option<&[(f32, f32)]> {
        self.levels
            .get(&lane)
            .filter(|(columns, _)| *columns == self.columns)
            .map(|(_, levels)| levels.as_slice())
    }

    /// The pictures of the filmstrip, once decoded.
    pub fn frames(&self) -> &[Arc<RenderImage>] {
        &self.frames
    }
}

// ---------- The sound of the player ----------

/// The settings of the sound that change while it plays: the kept segments of the edits, the
/// linear gain of each lane, the volume of the player.
#[derive(Clone, Debug, Default)]
pub struct MixControl {
    /// The kept segments of the export, in the order of the clip.
    pub segments: Vec<OutputSegment>,
    /// The linear gain of each lane: the gain of the saved mix, the volume and the mute of the
    /// lane (`fn8_view::audio::lane_gain`).
    pub gains: Vec<f32>,
    /// The volume of the player (0 when muted).
    pub volume: f32,
}

/// The decoded sound of 1 lane.
pub struct LaneSound {
    /// The samples of each channel.
    pub channels: Vec<Vec<f32>>,
    /// The clip time of the first sample in ms.
    pub start_ms: f64,
    /// Samples per second.
    pub sample_rate: u32,
}

/// The sound of the player (`startMix` of `audio.ts`): the lanes on the time line of the clip,
/// each part at its speed with its pitch kept (the stretched copies of `fn8_view::audio`), a
/// removed part silent, the gain of each lane, a limiter at -1 dBFS and the volume of the
/// player. The player moves it with `seek` (the editor seeks over a removed part).
pub struct MixSound {
    control: Arc<Mutex<MixControl>>,
    lanes: Vec<LaneSound>,
    cache: StretchCache,
    sample_rate: u32,
    /// The clip time of the next sample in ms.
    at_ms: f64,
    /// The rate of the clock of the player.
    rate: f64,
    /// The gain of the limiter.
    limit: f32,
}

impl MixSound {
    /// The sound of `lanes` with the settings `control`.
    pub fn new(lanes: Vec<LaneSound>, control: Arc<Mutex<MixControl>>) -> Self {
        let sample_rate = lanes.first().map_or(48_000, |lane| lane.sample_rate.max(1));
        Self {
            control,
            lanes,
            cache: StretchCache::default(),
            sample_rate,
            at_ms: 0.0,
            rate: 1.0,
            limit: 1.0,
        }
    }
}

impl SoundSource for MixSound {
    fn format(&self) -> SoundFormat {
        SoundFormat {
            sample_rate: self.sample_rate,
            channels: 2,
        }
    }

    fn seek(&mut self, seconds: f64, rate: f64) {
        self.at_ms = seconds * 1000.0;
        self.rate = if rate > 0.0 { rate } else { 1.0 };
    }

    fn fill(&mut self, samples: &mut [f32]) {
        samples.fill(0.0);
        let control = match self.control.lock() {
            Ok(control) => control.clone(),
            Err(poison) => poison.into_inner().clone(),
        };
        let frames = samples.len() / 2;
        let out_rate = f64::from(self.sample_rate);
        let mut done = 0;
        while done < frames {
            let segment = control
                .segments
                .iter()
                .find(|s| self.at_ms >= f64::from(s.start_ms) && self.at_ms < f64::from(s.end_ms))
                .copied();
            let Some(segment) = segment else {
                // A removed part or the time outside the handles: silence until the editor
                // seeks to the next kept part.
                self.at_ms += (frames - done) as f64 * self.rate * 1000.0 / out_rate;
                break;
            };
            let speed = segment.speed.factor();
            let step_ms = speed * 1000.0 / out_rate;
            let left = ((f64::from(segment.end_ms) - self.at_ms) / step_ms)
                .ceil()
                .max(1.0) as usize;
            let count = left.min(frames - done);
            for (index, lane) in self.lanes.iter().enumerate() {
                let gain = control.gains.get(index).copied().unwrap_or(0.0);
                if gain == 0.0 || lane.channels.is_empty() {
                    continue;
                }
                let lane_rate = f64::from(lane.sample_rate.max(1));
                let (source, first): (&[Vec<f32>], f64) = if segment.speed == Speed::Normal {
                    (
                        &lane.channels,
                        (self.at_ms - lane.start_ms) * lane_rate / 1000.0,
                    )
                } else {
                    let part = self.cache.get(
                        index,
                        &lane.channels,
                        lane.start_ms,
                        lane.sample_rate,
                        &segment,
                    );
                    (
                        part,
                        (self.at_ms - f64::from(segment.start_ms)) / speed * lane_rate / 1000.0,
                    )
                };
                // One output frame moves this far in the samples of the source.
                let step = lane_rate / out_rate;
                for frame in 0..count {
                    let at = first + frame as f64 * step;
                    if at < 0.0 {
                        continue;
                    }
                    let at = at as usize;
                    let left = source[0].get(at).copied().unwrap_or(0.0);
                    let right = source
                        .get(1)
                        .and_then(|channel| channel.get(at).copied())
                        .unwrap_or(left);
                    let out = 2 * (done + frame);
                    samples[out] += left * gain;
                    samples[out + 1] += right * gain;
                }
            }
            self.at_ms += count as f64 * step_ms;
            done += count;
        }
        // CCR 4: the limiter of the export is `fn8_media::limit`, which `fn8-app` cannot use;
        // this limiter keeps each sample at or below the same ceiling (instant attack, a
        // release of about 80 ms), then the volume of the player applies.
        let release = 1.0 - (-1.0 / (0.08 * out_rate)).exp() as f32;
        let (frames, _) = samples.as_chunks_mut::<2>();
        for [left, right] in frames {
            let peak = left.abs().max(right.abs());
            let need = if peak > LIMIT_CEILING {
                LIMIT_CEILING / peak
            } else {
                1.0
            };
            self.limit = if need < self.limit {
                need
            } else {
                self.limit + (1.0 - self.limit) * release
            };
            let gain = self.limit.min(need) * control.volume;
            *left *= gain;
            *right *= gain;
        }
    }
}

// ---------- The geometry and the drags of the timeline ----------

/// What a press on the timeline drags.
#[derive(Clone, Debug)]
enum Drag {
    /// The start handle.
    Start,
    /// The end handle.
    End,
    /// The playhead; `offset` is the pointer minus the playhead in px.
    Playhead { offset: f32 },
    /// The split at `at`.
    Split { at: u32, x: f32, moved: bool },
    /// A text bar.
    Text {
        index: usize,
        mode: EditDrag,
        offset_ms: f64,
    },
    /// A subtitle bar.
    Line {
        index: usize,
        mode: EditDrag,
        offset_ms: f64,
        from: u8,
        start_ms: u32,
    },
}

/// The shared geometry of the rows and the playhead: the bounds of the bodies (the time axis),
/// the bounds of each speaker lane, the drag in progress and the hitbox that takes the pointer.
#[derive(Default)]
struct Geometry {
    over: Cell<Bounds<Pixels>>,
    lanes: RefCell<Vec<(u8, Bounds<Pixels>)>>,
    drag: RefCell<Option<Drag>>,
    /// A drag of a bar to a different lane: the line and the speaker of the lane below.
    moving: Cell<Option<(usize, u8)>>,
    capture: Cell<Option<HitboxId>>,
    /// The split with the pointer on it: its cross shows.
    hover: Cell<Option<u32>>,
    /// The split whose cross has the pointer: the cross stays while the pointer leaves the
    /// pin for it (the cross sits above the pin).
    hover_remove: Cell<Option<u32>>,
    /// The bar of a speaker lane that takes the focus at the next draw (Left, Right).
    focus_bar: Cell<Option<usize>>,
}

impl Geometry {
    /// The clip time at `x`: frame steps, and the magnet to whole seconds
    /// (`msAt` of `Timeline.svelte`).
    fn ms_at(&self, x: Pixels, magnet: bool, duration: f64, frame_ms: f64) -> f64 {
        let area = self.over.get();
        let width = f64::from(f32::from(area.size.width)).max(1.0);
        let raw = f64::from(f32::from(x - area.origin.x)) / width * duration;
        let mut ms = round_js(raw / frame_ms) * frame_ms;
        let second = round_js(raw / 1000.0) * 1000.0;
        if magnet && (raw - second).abs() / duration * width <= f64::from(MAGNET_PX) {
            ms = second;
        }
        round_js(ms).clamp(0.0, duration)
    }

    /// The x of clip time `ms`.
    fn x_of(&self, ms: f64, duration: f64) -> Pixels {
        let area = self.over.get();
        area.origin.x + area.size.width * (ms / duration.max(1.0)).clamp(0.0, 1.0) as f32
    }

    /// The speaker of the lane at `y`, or `None`.
    fn lane_at(&self, position: gpui::Point<Pixels>) -> Option<u8> {
        self.lanes
            .borrow()
            .iter()
            .find(|(_, bounds)| bounds.contains(&position))
            .map(|(speaker, _)| *speaker)
    }

    /// Start the drag `drag` and take the pointer.
    fn grab(&self, drag: Drag, window: &mut Window) {
        *self.drag.borrow_mut() = Some(drag);
        if let Some(id) = self.capture.get() {
            window.capture_pointer(id);
        }
    }
}

/// The position of clip time `ms` in a body, as a part of its width.
fn share(ms: f64, duration: f64) -> f32 {
    (ms.clamp(0.0, duration) / duration.max(1.0)) as f32
}

// ---------- The part ----------

/// The part of the editor for the player, the transport, the tools row `Edit` and the
/// timeline. Its view is the timeline; [`TimelinePart::picture`], [`TimelinePart::transport`]
/// and [`TimelinePart::tools`] are the other pieces for the layout of the editor.
pub struct TimelinePart {
    model: Entity<AppModel>,
    state: Entity<EditorState>,
    media: Entity<Media>,
    picture: Entity<PictureView>,
    transport: Entity<TransportView>,
    tools: Entity<ToolsView>,
    rows: Entity<RowsView>,
    head: Entity<PlayheadView>,
    /// The geometry of the rows, the playhead and the drags.
    geometry: Rc<Geometry>,
    sound: Option<Arc<Mutex<MixControl>>>,
    /// The tracks of the sound with the gain of their saved mix in dB.
    files: Vec<(TrackId, f64)>,
    player_changed: Option<Subscription>,
    /// Raised at each close of the media (a leave, another clip): a reply of an older call
    /// changes nothing.
    generation: u64,
    decoding: bool,
    following: bool,
    /// The index of the frame of the last playhead that the player wrote (NaN: none).
    emitted: f64,
    /// The time line (start, end, parts) of the last start of the play: an edit restarts the
    /// play only when it changes (`setEdits` of `player.ts`), not for a volume or a text.
    played: Option<(u32, u32, Vec<fn8_types::edit::Part>)>,
    levels: Option<Task<()>>,
    filmstrip: Option<Task<()>>,
    /// The stop flag of the filmstrip decode that runs: a leave and another clip set it.
    filmstrip_stop: Option<Arc<AtomicBool>>,
    /// The editor shows (from its open to its leave): a reply or an event of the state that
    /// comes while it is hidden starts no player and no play.
    shown: bool,
    _subscriptions: Vec<Subscription>,
}

impl EditorPart for TimelinePart {
    fn new(
        model: Entity<AppModel>,
        _app: Entity<AppView>,
        state: Entity<EditorState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let media = cx.new(|_| Media {
            volume: START_VOLUME,
            ..Media::default()
        });
        let geometry = Rc::new(Geometry::default());
        let part = cx.entity().downgrade();
        let picture = cx.new(|cx| PictureView::new(media.clone(), part.clone(), cx));
        let transport =
            cx.new(|cx| TransportView::new(state.clone(), media.clone(), part.clone(), cx));
        let tools = cx.new(|cx| ToolsView::new(state.clone(), cx));
        let rows = cx.new(|cx| {
            RowsView::new(
                model.clone(),
                state.clone(),
                media.clone(),
                part.clone(),
                Rc::clone(&geometry),
                cx,
            )
        });
        let head = cx.new(|cx| PlayheadView::new(state.clone(), Rc::clone(&geometry), cx));
        let subscriptions = vec![
            cx.subscribe_in(&state, window, |this, _, event, window, cx| {
                this.on_state(event, window, cx);
            }),
            cx.observe(&media, |this, _, cx| this.sync_sound(cx)),
        ];
        Self {
            model,
            state,
            media,
            picture,
            transport,
            tools,
            rows,
            head,
            geometry,
            sound: None,
            files: Vec::new(),
            player_changed: None,
            generation: 0,
            decoding: false,
            following: false,
            emitted: f64::NAN,
            played: None,
            levels: None,
            filmstrip: None,
            filmstrip_stop: None,
            shown: false,
            _subscriptions: subscriptions,
        }
    }
}

impl TimelinePart {
    /// The picture of the player, for the picture box of the layout.
    pub fn picture(&self) -> AnyView {
        self.picture.clone().into()
    }

    /// The transport row (play, the time, the length, mute, the volume).
    pub fn transport(&self) -> AnyView {
        self.transport.clone().into()
    }

    /// The tools row `Edit`.
    pub fn tools(&self) -> AnyView {
        self.tools.clone().into()
    }

    /// The sound of the player is set (the decoded tracks): the output opens at the next play.
    pub fn has_sound(&self) -> bool {
        self.sound.is_some()
    }

    /// The media of the clip (the player, the volume, the waveforms, the filmstrip).
    pub fn media(&self) -> &Entity<Media> {
        &self.media
    }

    /// The draws of the rows of the timeline, of the tools row and of the picture so far: a
    /// frame of the player draws none of them (the picture draws its frames through the player).
    pub fn draws(&self, cx: &App) -> (u64, u64, u64) {
        (
            self.rows.read(cx).renders.get(),
            self.tools.read(cx).renders.get(),
            self.picture.read(cx).renders,
        )
    }

    /// Space and the button `Play` (`togglePlay`): play from the playhead, or pause. With no
    /// player (a clip with no video file) nothing happens.
    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if self.media.read(cx).player.is_none() {
            return;
        }
        self.decode_tracks(cx);
        let playing = self.state.read(cx).playing();
        self.state
            .update(cx, |state, cx| state.set_playing(!playing, cx));
    }

    /// M and the button `Mute`: mute or unmute the player (not the export).
    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.media.update(cx, |media, cx| {
            media.muted = !media.muted;
            cx.notify();
        });
    }

    /// The volume of the player (the slider of the transport).
    pub fn set_volume(&mut self, volume: u8, cx: &mut Context<Self>) {
        self.media.update(cx, |media, cx| {
            if media.volume != volume {
                media.volume = volume;
                cx.notify();
            }
        });
    }

    /// The editor was left: the player and the pictures of the filmstrip go (they leave the
    /// memory of the GPU), so a hidden editor decodes nothing; a drag in work ends, so a press
    /// after the next open moves nothing of it.
    pub fn left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = false;
        self.close_media(Some(window), cx);
        let dragged = self.geometry.drag.borrow_mut().take().is_some();
        self.geometry.moving.set(None);
        self.geometry.hover.set(None);
        self.geometry.hover_remove.set(None);
        if dragged {
            window.release_pointer();
        }
    }

    /// The editor opens a clip: the part shows from now on, until [`Self::left`].
    pub fn show(&mut self) {
        self.shown = true;
    }

    /// The stop flag of the last filmstrip decode: set once the decode must stop (a leave or
    /// another clip).
    pub fn filmstrip_stop(&self) -> Option<Arc<AtomicBool>> {
        self.filmstrip_stop.clone()
    }

    /// Esc during a drag of a bar to another speaker lane (`onkeydown` of `Timeline.svelte`):
    /// the drag ends and the bar stays at its place. `false`: no such drag.
    pub fn cancel_move(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.geometry.moving.take().is_none() {
            return false;
        }
        *self.geometry.drag.borrow_mut() = None;
        window.release_pointer();
        self.rows.update(cx, |_, cx| cx.notify());
        true
    }

    /// Open the player on `file` (the file of the open clip) for the picture box, and start the
    /// pictures of the filmstrip. A file that does not open leaves the picture box empty: a
    /// log line, no error for the user.
    pub fn open_player(&mut self, file: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.state.read(cx).picture_size();
        let area = (
            (f32::from(area.width).round() as u32).max(320),
            (f32::from(area.height).round() as u32).max(180),
        );
        let player = match Player::open(file, area, window, cx) {
            Ok(player) => Some(player),
            Err(error) => {
                tracing::info!("the player has no picture for the clip: {error}");
                None
            }
        };
        let opened = player.is_some();
        self.media.update(cx, |media, cx| {
            media.player = player;
            media.file = Some(file.to_path_buf());
            cx.notify();
        });
        if let Some(player) = self.media.read(cx).player.clone() {
            self.player_changed = Some(cx.observe(&player, |this, _, cx| this.player_changed(cx)));
        }
        if opened {
            // A new player of the same clip (`Keep` moved it) shows the frame at the playhead.
            let at = self.state.read(cx).playhead_ms(cx);
            if at > 0.0
                && let Some(player) = self.media.read(cx).player.clone()
            {
                player.update(cx, |player, cx| player.seek(at / 1000.0, cx));
            }
            self.read_filmstrip(file.to_path_buf(), cx);
        }
    }

    /// The player and its media go (another clip, or the editor was left). Each reply of a call
    /// that started before is dropped (`generation`).
    fn close_media(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        self.generation += 1;
        // The player stops here: the frame callback of its element keeps the entity alive, so
        // a player dropped while it plays would go on decoding for a hidden editor.
        if let Some(player) = self.media.read(cx).player.clone() {
            player.update(cx, |player, cx| {
                player.pause(cx);
                player.clear_sound(cx);
            });
        }
        // The filmstrip decode stops at its next frame and closes the file.
        if let Some(stop) = self.filmstrip_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        let frames = self.media.update(cx, |media, cx| {
            media.player = None;
            media.file = None;
            media.levels.clear();
            media.rows += 1;
            cx.notify();
            std::mem::take(&mut media.frames)
        });
        if let Some(window) = window {
            for frame in frames {
                cx.drop_image(frame, Some(window));
            }
        }
        self.sound = None;
        self.player_changed = None;
        self.decoding = false;
        self.following = false;
        self.filmstrip = None;
        self.levels = None;
        self.played = None;
        if self.state.read(cx).playing() {
            self.state
                .update(cx, |state, cx| state.set_playing(false, cx));
        }
    }

    /// An event of the shared state.
    fn on_state(&mut self, event: &EditorEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            EditorEvent::Clip | EditorEvent::Moved { .. } => {
                // A reply that lands after a leave (a late `Keep`) opens no player for a hidden
                // editor.
                if !self.shown {
                    return;
                }
                let state = self.state.read(cx);
                let wanted = state
                    .clip()
                    .is_some()
                    .then(|| state.path().cloned())
                    .flatten();
                let open = self.media.read(cx).file.clone();
                if wanted != open {
                    let frames = std::mem::take(
                        &mut self
                            .media
                            .update(cx, |media, _| std::mem::take(&mut media.frames)),
                    );
                    for frame in frames {
                        cx.drop_image(frame, Some(window));
                    }
                    self.close_media(None, cx);
                    if matches!(event, EditorEvent::Clip) {
                        // Each clip starts at the volume 70, not muted (`volume` of
                        // `Editor.svelte`); `Keep` keeps them.
                        self.media.update(cx, |media, cx| {
                            media.volume = START_VOLUME;
                            media.muted = false;
                            cx.notify();
                        });
                    }
                    if let Some(file) = wanted {
                        self.open_player(&file, window, cx);
                    }
                }
                self.request_levels(cx);
            }
            EditorEvent::Playing(true) => {
                self.start(self.state.read(cx).playhead_ms(cx), window, cx)
            }
            EditorEvent::Playing(false) => {
                if let Some(player) = self.media.read(cx).player.clone() {
                    player.update(cx, |player, cx| player.pause(cx));
                }
                self.following = false;
            }
            EditorEvent::Seek(ms) => {
                let ms = *ms;
                if self.state.read(cx).playing() {
                    self.start(ms, window, cx);
                } else if let Some(player) = self.media.read(cx).player.clone() {
                    player.update(cx, |player, cx| player.seek(ms / 1000.0, cx));
                }
            }
            EditorEvent::Edits | EditorEvent::Loaded => {
                self.sync_sound(cx);
                let state = self.state.read(cx);
                let moved = state.edits().is_some_and(|edits| {
                    self.played.as_ref().is_none_or(|(start, end, parts)| {
                        (*start, *end, parts.as_slice())
                            != (edits.start_ms, edits.end_ms, edits.parts.as_slice())
                    })
                });
                if state.playing() && moved {
                    // A change of the time line starts the play again at the playhead; a
                    // volume, a mute, a text or a crop plays on (`setEdits` of `player.ts`).
                    let at = state.playhead_ms(cx);
                    self.start(at, window, cx);
                }
            }
            _ => {}
        }
    }

    /// The player itself paused (the window hid) or played: the state follows.
    fn player_changed(&mut self, cx: &mut Context<Self>) {
        let Some(player) = self.media.read(cx).player.clone() else {
            return;
        };
        let (playing, position) = {
            let player = player.read(cx);
            (player.is_playing(), player.position())
        };
        let state = self.state.read(cx);
        if !playing && state.playing() && !self.following {
            let end = state
                .edits()
                .map_or(f64::from(state.duration_ms()), |e| f64::from(e.end_ms));
            if position * 1000.0 < end - frame_ms(state) {
                self.state
                    .update(cx, |state, cx| state.set_playing(false, cx));
            }
        }
    }

    /// Play from clip time `from_ms` (`play` of `player.ts`): outside the export, or at its end,
    /// the play starts at the first kept part; the player seeks there with the speed of its
    /// part.
    fn start(&mut self, from_ms: f64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shown {
            return;
        }
        let Some(player) = self.media.read(cx).player.clone() else {
            return;
        };
        let Some(raw) = self.state.read(cx).edits() else {
            return;
        };
        self.played = Some((raw.start_ms, raw.end_ms, raw.parts.clone()));
        let edits = for_export(raw).into_owned();
        let total = f64::from(edits.output_ms());
        let mut out = clip_to_output(&edits, from_ms);
        let later = edits
            .kept_segments()
            .iter()
            .any(|segment| from_ms < f64::from(segment.end_ms));
        if out >= total - 50.0 || !later {
            out = 0.0;
        }
        let Some((ms, speed)) = output_to_clip(&edits, out) else {
            return;
        };
        player.update(cx, |player, cx| {
            player.seek(ms / 1000.0, cx);
            player.set_rate(speed.factor(), cx);
            player.play(cx);
        });
        self.emitted = f64::NAN;
        self.emit(ms, cx);
        if !self.following {
            self.following = true;
            follow(cx.entity().downgrade(), window);
        }
    }

    /// The playhead moves to `ms` (no seek): once for each frame of the clip, when the player
    /// shows that frame (a frame is due half a frame before its time, the rule of the player),
    /// so the picture and the playhead change in the same draw of the window.
    fn emit(&mut self, ms: f64, cx: &mut Context<Self>) {
        let frame = match self.media.read(cx).player() {
            Some(player) => player.read(cx).info().frame_seconds() * 1000.0,
            None => frame_ms(self.state.read(cx)),
        };
        let index = (ms / frame.max(1.0)).round();
        if index == self.emitted {
            return;
        }
        self.emitted = index;
        self.state
            .update(cx, |state, cx| state.set_playhead(ms, cx));
    }

    /// 1 frame of the window while the clip plays (`follow` of `player.ts`): skip a removed
    /// part, set the speed of the part, loop at the end, and move the playhead. `false`: stop.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.following {
            return false;
        }
        let Some(player) = self.media.read(cx).player.clone() else {
            self.following = false;
            return false;
        };
        if !self.state.read(cx).playing() {
            self.following = false;
            return false;
        }
        let (playing, ms, rate) = {
            let player = player.read(cx);
            (
                player.is_playing(),
                player.position() * 1000.0,
                player.rate(),
            )
        };
        let Some(edits) = self.state.read(cx).edits().cloned() else {
            return true;
        };
        if !playing || ms >= f64::from(edits.end_ms) {
            if !playing && ms < f64::from(edits.end_ms) - frame_ms(self.state.read(cx)) {
                // The window hid: the player paused.
                self.following = false;
                self.state
                    .update(cx, |state, cx| state.set_playing(false, cx));
                return false;
            }
            self.following = false;
            self.start(f64::from(edits.start_ms), window, cx);
            return false;
        }
        if !is_kept(&edits, ms) {
            match output_to_clip(&edits, clip_to_output(&edits, ms)) {
                Some((next, speed)) => {
                    player.update(cx, |player, cx| {
                        player.seek(next / 1000.0, cx);
                        player.set_rate(speed.factor(), cx);
                    });
                    self.emit(next, cx);
                }
                None => {
                    self.following = false;
                    self.start(f64::from(edits.start_ms), window, cx);
                    return false;
                }
            }
            return true;
        }
        let speed = edits.parts[part_index_at(&edits, ms)].speed.factor();
        if speed != rate {
            player.update(cx, |player, cx| player.set_rate(speed, cx));
        }
        self.emit(ms, cx);
        true
    }

    /// The tracks of the clip for the sound (`startTrackDecode`): once, on the first play. A
    /// quiet model (a test, a picture, `--demo`) decodes nothing: its sound output never opens.
    fn decode_tracks(&mut self, cx: &mut Context<Self>) {
        if self.decoding || self.model.read(cx).is_quiet() {
            return;
        }
        let state = self.state.read(cx);
        let (Some(path), tracks) = (state.path().cloned(), state.tracks()) else {
            return;
        };
        if tracks.is_empty() {
            // CCR 5: an old clip plays its mixed sound in the Svelte app; the backend has no
            // decode of the mixed sound of a clip, so an old clip plays with no sound.
            return;
        }
        self.decoding = true;
        let task = self.model.read(cx).call(cx, move |app| {
            Ok(tracks
                .iter()
                .map(|id| (*id, app.decode_track(&path, *id)))
                .collect::<Vec<_>>())
        });
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let decoded: fn8_ui::AppResult<_> = task.await;
            this.update(cx, |this, cx| {
                // The editor was left, or another clip opened, while the tracks decoded.
                if this.generation != generation {
                    return;
                }
                let tracks = usable_tracks(decoded.unwrap_or_default());
                if !tracks.is_empty() {
                    this.set_sound(tracks, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The decoded tracks arrived: the player plays them from the next play on.
    fn set_sound(
        &mut self,
        tracks: Vec<(TrackId, fn8_ui::types::TrackAudio)>,
        cx: &mut Context<Self>,
    ) {
        let Some(player) = self.media.read(cx).player.clone() else {
            return;
        };
        // The guard of the sound output: a quiet model never opens it.
        if self.model.read(cx).is_quiet() {
            return;
        }
        let mut files = Vec::with_capacity(tracks.len());
        let lanes = tracks
            .into_iter()
            .map(|(id, audio)| {
                files.push((id, audio.gain_db));
                LaneSound {
                    channels: fn8_view::audio::deinterleave(&audio),
                    start_ms: audio.start_ms,
                    sample_rate: audio.sample_rate,
                }
            })
            .collect();
        let control = Arc::new(Mutex::new(MixControl::default()));
        self.sound = Some(Arc::clone(&control));
        self.files = files;
        self.sync_sound(cx);
        let sound = MixSound::new(lanes, control);
        player.update(cx, |player, cx| {
            player.set_sound(Box::new(sound), Box::new(WasapiOutput), cx);
        });
    }

    /// The edits, the lanes and the volume go to the sound that plays.
    fn sync_sound(&mut self, cx: &mut Context<Self>) {
        let Some(control) = self.sound.as_ref() else {
            return;
        };
        let state = self.state.read(cx);
        let Some(edits) = state.edits() else {
            return;
        };
        let media = self.media.read(cx);
        let next = MixControl {
            segments: output_segments(&for_export(edits)),
            gains: self
                .files
                .iter()
                .map(|(id, file_gain)| {
                    let mix = track_mix(edits, *id);
                    fn8_view::audio::lane_gain(*file_gain, f64::from(mix.gain_db), mix.muted) as f32
                })
                .collect(),
            volume: if media.muted {
                0.0
            } else {
                f32::from(media.volume) / 100.0
            },
        };
        match control.lock() {
            Ok(mut control) => *control = next,
            Err(poison) => *poison.into_inner() = next,
        }
    }

    /// The width of the lanes changed: the waveforms of that width, after the resize settles.
    fn set_columns(&mut self, columns: usize, cx: &mut Context<Self>) {
        if self.media.read(cx).columns == columns {
            return;
        }
        self.media.update(cx, |media, cx| {
            media.columns = columns;
            media.rows += 1;
            cx.notify();
        });
        self.request_levels(cx);
    }

    /// Read the waveforms of the lanes at the width of the lanes (`levelsTimer`).
    fn request_levels(&mut self, cx: &mut Context<Self>) {
        let columns = self.media.read(cx).columns;
        let state = self.state.read(cx);
        let Some(path) = state.path().cloned() else {
            return;
        };
        if columns == 0 || state.clip().is_none() {
            return;
        }
        let wanted: Vec<Lane> = lanes_of(state)
            .into_iter()
            .filter(|lane| self.media.read(cx).levels(*lane).is_none())
            .collect();
        if wanted.is_empty() {
            return;
        }
        let model = self.model.clone();
        self.levels = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(LEVELS_DELAY_MS))
                .await;
            let task = cx.update(|cx| {
                model.read(cx).call(cx, move |app| {
                    wanted
                        .into_iter()
                        .map(|lane| {
                            let read = match lane {
                                Lane::Mix => app.mix_levels(&path, columns),
                                Lane::Track(id) => app.track_levels(&path, id, columns),
                            };
                            (lane, read)
                        })
                        .collect::<Vec<_>>()
                })
            });
            let read = task.await;
            this.update(cx, |this, cx| {
                this.media.update(cx, |media, cx| {
                    for (lane, levels) in read {
                        match levels {
                            Ok(levels) => {
                                media.levels.insert(lane, (columns, levels));
                            }
                            Err(error) => tracing::warn!("cannot read a waveform: {error}"),
                        }
                    }
                    media.rows += 1;
                    cx.notify();
                });
            })
            .ok();
        }));
    }

    /// The 12 pictures of the filmstrip, on whole seconds (`Timeline.svelte`): decoded on the
    /// CPU by a player with no window, on the background executor. A leave or another clip
    /// stops the decode at its next frame ([`Self::filmstrip_stop`]).
    fn read_filmstrip(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        let duration = f64::from(self.state.read(cx).duration_ms());
        let stop = Arc::new(AtomicBool::new(false));
        if let Some(old) = self.filmstrip_stop.replace(Arc::clone(&stop)) {
            old.store(true, Ordering::Relaxed);
        }
        let read = cx.background_spawn(async move { filmstrip(&file, duration, &stop) });
        self.filmstrip = Some(cx.spawn(async move |this, cx| {
            let frames = read.await;
            this.update(cx, |this, cx| {
                this.media.update(cx, |media, cx| {
                    media.frames = frames;
                    media.rows += 1;
                    cx.notify();
                });
            })
            .ok();
        }));
    }
}

/// The decoded tracks that the sound plays (`startTrackDecode`): a track that does not decode
/// is left out with a log line, and the other tracks play.
pub fn usable_tracks(
    decoded: Vec<(TrackId, fn8_ui::AppResult<fn8_ui::types::TrackAudio>)>,
) -> Vec<(TrackId, fn8_ui::types::TrackAudio)> {
    decoded
        .into_iter()
        .filter_map(|(id, audio)| match audio {
            Ok(audio) => Some((id, audio)),
            Err(error) => {
                tracing::warn!("cannot decode the track {id:?} for the player: {error}");
                None
            }
        })
        .collect()
}

/// The pictures of the filmstrip of `file`: [`FRAMES`] frames at whole seconds. It ends at
/// the next frame once `stop` is set, and closes the file.
pub fn filmstrip(file: &Path, duration_ms: f64, stop: &AtomicBool) -> Vec<Arc<RenderImage>> {
    if stop.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let Ok(mut playback) = fn8_player::Playback::open(file, FRAME_SIZE) else {
        return Vec::new();
    };
    let last = (playback.duration() - 0.05).floor().max(0.0);
    let mut frames = Vec::with_capacity(FRAMES);
    for index in 0..FRAMES {
        if stop.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let wanted = (index as f64 + 0.5) * duration_ms / FRAMES as f64 / 1000.0;
        playback.seek(round_js(wanted).min(last));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !playback.advance()
            && std::time::Instant::now() < deadline
            && !stop.load(Ordering::Relaxed)
        {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        if let Some(image) = playback.image() {
            frames.push(image);
        }
    }
    frames
}

/// Follow the player at each frame of the window while it plays.
fn follow(part: WeakEntity<TimelinePart>, window: &mut Window) {
    window.on_next_frame(move |window, cx| {
        let go = part
            .update(cx, |part, cx| part.tick(window, cx))
            .unwrap_or(false);
        if go {
            follow(part, window);
        }
    });
}

/// The height of the video row: 20 px in the workspace `Subtitles` with the video and the sound
/// lanes folded (`.timeline--workspace[data-clip-lanes="folded"]`), else the filmstrip.
fn video_height(state: &EditorState) -> f32 {
    if state.in_workspace() && !state.lanes().clip_unfolded {
        FOLDED_VIDEO_HEIGHT
    } else {
        size::FILMSTRIP_HEIGHT
    }
}

/// The height of the rows of the timeline with the room of the handle labels below them: each
/// row has a constant height (`workspaceTop` of `Timeline.svelte`), so the rows draw as a
/// cached view with a fixed box.
pub fn rows_height(state: &EditorState) -> f32 {
    let Some(edits) = state.edits() else {
        return 0.0;
    };
    let workspace = state.in_workspace();
    let marks = state
        .card()
        .and_then(|card| card.highlight.as_ref())
        .is_some_and(|highlight| !highlight.marks.is_empty());
    let lines = edits
        .subtitles
        .as_ref()
        .is_some_and(|subtitles| !subtitles.lines.is_empty());
    let text_rows = [marks, !edits.texts.is_empty(), lines && !workspace]
        .into_iter()
        .filter(|shown| *shown)
        .count() as f32;
    let speakers: f32 = if workspace {
        let unfolded = &state.lanes().unfolded_speakers;
        lane_speakers(edits.subtitles.as_ref())
            .iter()
            .map(|speaker| {
                if unfolded.contains(&speaker.number) {
                    SPEAKER_LANE_UNFOLDED
                } else {
                    SPEAKER_LANE
                }
            })
            .sum()
    } else {
        0.0
    };
    let sound = if !workspace || state.lanes().clip_unfolded {
        lanes_of(state).len() as f32 * size::LANE_HEIGHT
    } else {
        0.0
    };
    size::RULER_HEIGHT
        + text_rows * size::LANE_TEXT_HEIGHT
        + speakers
        + video_height(state)
        + sound
        + size::HANDLE_LABEL_ROOM
}

impl Render for TimelinePart {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let height = rows_height(self.state.read(cx));
        div()
            .id("timeline")
            .debug_selector(|| "timeline".into())
            .relative()
            .flex_none()
            .w_full()
            .h(px(height))
            // The rows draw only when what they show changes, never for a frame of the player.
            .child(
                AnyView::from(self.rows.clone())
                    .cached(StyleRefinement::default().w_full().h(px(height))),
            )
            .child(
                AnyView::from(self.head.clone()).cached(
                    StyleRefinement::default()
                        .absolute()
                        .top_0()
                        .bottom(px(size::HANDLE_LABEL_ROOM))
                        .left(px(size::LANE_HEAD_WIDTH + size::HANDLE_WIDTH))
                        .right(px(size::HANDLE_WIDTH)),
                ),
            )
    }
}

// ---------- The picture ----------

/// The picture of the player in the picture box: the current frame, or nothing for a clip
/// with no video file. It draws for each new frame of the player only: while the clip plays
/// the player asks for the draw of each frame, and a change of the player (a picture after a
/// paused seek, play, pause) draws it again.
pub struct PictureView {
    media: Entity<Media>,
    part: WeakEntity<TimelinePart>,
    renders: u64,
    /// The observer of the player that the picture shows. The view is cached: a notify of the
    /// player alone draws no cached view, so the picture after a paused seek needs it.
    following: Option<(gpui::EntityId, Subscription)>,
    _observe: Subscription,
}

impl PictureView {
    fn new(media: Entity<Media>, part: WeakEntity<TimelinePart>, cx: &mut Context<Self>) -> Self {
        // Only a new player draws the picture again (its frames draw through the player): a
        // volume or a waveform changes nothing here.
        let observe = cx.observe(&media, |this: &mut Self, media, cx| {
            let player = media.read(cx).player.clone();
            let id = player.as_ref().map(Entity::entity_id);
            if id != this.following.as_ref().map(|(id, _)| *id) {
                this.following = player.map(|player| {
                    let observe = cx.observe(&player, |_, _, cx| cx.notify());
                    (player.entity_id(), observe)
                });
                cx.notify();
            }
        });
        Self {
            media,
            part,
            renders: 0,
            following: None,
            _observe: observe,
        }
    }
}

impl Render for PictureView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        let player = self.media.read(cx).player.clone();
        let part = self.part.clone();
        // A press on the video plays or pauses (`<video onclick={togglePlay}>`); the crop frame
        // and a text item over it take their own presses.
        div()
            .id("picture-video")
            .size_full()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                part.update(cx, |part, cx| part.toggle_play(cx)).ok();
            })
            .children(player.map(|player| video(&player)))
    }
}

// ---------- The transport ----------

/// The transport row: play, the playhead and the length of the clip, the length of the
/// export, mute and the volume of the player.
pub struct TransportView {
    state: Entity<EditorState>,
    media: Entity<Media>,
    part: WeakEntity<TimelinePart>,
    _subscriptions: Vec<Subscription>,
}

impl TransportView {
    fn new(
        state: Entity<EditorState>,
        media: Entity<Media>,
        part: WeakEntity<TimelinePart>,
        cx: &mut Context<Self>,
    ) -> Self {
        let playhead = state.read(cx).playhead().clone();
        let subscriptions = vec![
            cx.observe(&playhead, |_, _, cx| cx.notify()),
            cx.subscribe(&state, |_, _, event, cx| {
                if matches!(
                    event,
                    EditorEvent::Playing(_)
                        | EditorEvent::Edits
                        | EditorEvent::Loaded
                        | EditorEvent::Clip
                ) {
                    cx.notify();
                }
            }),
            cx.observe(&media, |_, _, cx| cx.notify()),
        ];
        Self {
            state,
            media,
            part,
            _subscriptions: subscriptions,
        }
    }
}

/// The tooltip of the export length (`lengthTitle` of `Editor.svelte`).
pub fn length_title(edits: &ClipEdits) -> String {
    let mut lines = vec![
        format!("Export: {}.", seconds(edits.output_ms())),
        format!(
            "Selection: {} to {}.",
            clock(edits.start_ms),
            clock(edits.end_ms)
        ),
    ];
    let gone = removed_ms(edits);
    if gone > 0 {
        lines.push(format!("Removed: {}.", seconds(gone)));
    }
    let fast = speed_parts(edits).len();
    if fast > 0 {
        lines.push(format!(
            "Speed: {fast} {}.",
            if fast == 1 { "part" } else { "parts" }
        ));
    }
    lines.join(" ")
}

impl Render for TransportView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let state = self.state.read(cx);
        let playing = state.playing();
        let playhead = state.playhead_ms(cx);
        let duration = state.duration_ms();
        let edits = state
            .edits()
            .cloned()
            .unwrap_or_else(|| ClipEdits::new(duration));
        let output = edits.output_ms();
        let title = length_title(&edits);
        let media = self.media.read(cx);
        let (volume, muted) = (media.volume, media.muted);
        let play_part = self.part.clone();
        let mute_part = self.part.clone();
        let volume_part = self.part.clone();
        div()
            .id("transport")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .h(px(size::CONTROL_HEIGHT))
            .whitespace_nowrap()
            .child(
                IconButton::new(
                    "play",
                    if playing {
                        IconName::Pause
                    } else {
                        IconName::Play
                    },
                    if playing { "Pause" } else { "Play" },
                )
                .title(if playing {
                    "Pause (Space)"
                } else {
                    "Play (Space)"
                })
                .on_click(move |_, _, cx| {
                    play_part.update(cx, |part, cx| part.toggle_play(cx)).ok();
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .px(px(size::SPACE_2))
                    .text_color(c.text_secondary)
                    .child(
                        div()
                            .text_color(c.text)
                            .font_weight(FontWeight::BOLD)
                            .child(data("time", clock(playhead.max(0.0) as u32))),
                    )
                    .child(data("length", format!(" / {}", clock(duration)))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .ml_auto()
                    .text_color(c.text_secondary)
                    .type_style(font::CAPTION)
                    .child(
                        div()
                            .id("output")
                            .tooltip(move |_, cx| tip_view(title.clone().into(), cx))
                            .child(data("output-length", seconds(output))),
                    )
                    .child(
                        IconButton::new(
                            "mute",
                            if muted {
                                IconName::Muted
                            } else {
                                IconName::Volume
                            },
                            if muted { "Unmute" } else { "Mute" },
                        )
                        .quiet()
                        .title(if muted { "Unmute (M)" } else { "Mute (M)" })
                        .on_click(move |_, _, cx| {
                            mute_part.update(cx, |part, cx| part.toggle_mute(cx)).ok();
                        }),
                    )
                    .child(
                        Slider::new("volume", "Player volume", volume)
                            .small()
                            .on_change(move |value, _, cx| {
                                volume_part
                                    .update(cx, |part, cx| part.set_volume(*value, cx))
                                    .ok();
                            }),
                    ),
            )
    }
}

// ---------- The tools row `Edit` ----------

/// What the tools row shows of the part at the playhead: it draws again only when this
/// changes, not for each frame of the player.
#[derive(Clone, Copy, Debug, PartialEq)]
struct AtPlayhead {
    split: bool,
    removed: bool,
    can_remove: bool,
    speed: Speed,
}

/// The tools row `Edit` (`.tools`): Split or Join, Remove or Restore, the speed of the part at
/// the playhead, the crop, Text and Undo.
pub struct ToolsView {
    state: Entity<EditorState>,
    at: Option<AtPlayhead>,
    renders: Rc<Cell<u64>>,
    _subscriptions: Vec<Subscription>,
}

impl ToolsView {
    fn new(state: Entity<EditorState>, cx: &mut Context<Self>) -> Self {
        let playhead = state.read(cx).playhead().clone();
        let subscriptions = vec![
            cx.observe(&playhead, |this, _, cx| {
                let at = this.at_playhead(cx);
                if at != this.at {
                    this.at = at;
                    cx.notify();
                }
            }),
            cx.subscribe(&state, |this, _, event, cx| {
                if matches!(
                    event,
                    EditorEvent::Edits
                        | EditorEvent::Loaded
                        | EditorEvent::Clip
                        | EditorEvent::Selection
                ) {
                    this.at = this.at_playhead(cx);
                    cx.notify();
                }
            }),
        ];
        Self {
            state,
            at: None,
            renders: Rc::new(Cell::new(0)),
            _subscriptions: subscriptions,
        }
    }

    fn at_playhead(&self, cx: &App) -> Option<AtPlayhead> {
        let state = self.state.read(cx);
        let edits = state.edits()?;
        let ms = state.playhead_ms(cx);
        let part = edits.parts[part_index_at(edits, ms)];
        Some(AtPlayhead {
            split: split_near(edits, ms, frame_ms(state)).is_some(),
            removed: part.removed,
            can_remove: can_toggle_remove(edits, ms),
            speed: part.speed,
        })
    }
}

/// Commit the rule `rule` on the edits of `state` at the playhead, with the key `key`.
fn commit_at(
    state: &Entity<EditorState>,
    key: Option<&'static str>,
    rule: impl FnOnce(&ClipEdits, f64, f64) -> Option<ClipEdits>,
    cx: &mut App,
) {
    state.update(cx, |state, cx| {
        let Some(edits) = state.edits() else {
            return;
        };
        let next = rule(edits, state.playhead_ms(cx), frame_ms(state));
        state.commit(next, key, cx);
    });
}

/// The half width of text item `index` as a part of the picture width (`textHalfWidth`).
pub fn text_half_width(edits: &ClipEdits, index: usize, width: u32, height: u32) -> f64 {
    edits.texts.get(index).map_or(0.0, |text| {
        text.text.chars().count() as f64
            * CHAR_WIDTH
            * text.size.height_fraction()
            * f64::from(height)
            / f64::from(width.max(1))
            / 2.0
    })
}

/// A Cascadia Mono character is about this part of its font size wide.
pub const CHAR_WIDTH: f64 = 0.6;

/// Turn the crop on or off (C, the tool `Crop`: `setCropOn`).
pub fn crop_on(state: &Entity<EditorState>, on: bool, cx: &mut App) {
    state.update(cx, |state, cx| {
        let (Some(edits), Some(clip)) = (state.edits(), state.clip()) else {
            return;
        };
        let (width, height) = (clip.width, clip.height);
        let crop = on.then(|| edits.crop_9x16.unwrap_or(0.5));
        let next = set_crop(edits, crop, width, height, |index| {
            text_half_width(edits, index, width, height)
        });
        state.commit(next, None, cx);
    });
}

impl Render for ToolsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let c = theme(cx).colors;
        if self.at.is_none() {
            self.at = self.at_playhead(cx);
        }
        let at = self.at.unwrap_or(AtPlayhead {
            split: false,
            removed: false,
            can_remove: false,
            speed: Speed::Normal,
        });
        let state = self.state.read(cx);
        let crop = state.edits().and_then(|edits| edits.crop_9x16).is_some();
        let can_undo = state.can_undo();
        let (s1, s2, s3, s4, s5, s6) = (
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
        );
        let hint = |id: &'static str, keys: &'static str| {
            div()
                .text_color(c.text_tertiary)
                .type_style(font::CAPTION)
                .child(data(id, keys))
        };
        let label = |id: &'static str, word: &'static str| {
            div()
                .text_color(c.text_secondary)
                .type_style(font::CAPTION_STRONG)
                .child(text(id, word.to_uppercase()))
        };
        let split_word = if at.split { "Join" } else { "Split" };
        let remove_word = if at.removed { "Restore" } else { "Remove" };
        div()
            .id("tools")
            .role(Role::Toolbar)
            .aria_label("Edit")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .w_full()
            .h(px(size::CONTROL_HEIGHT))
            .whitespace_nowrap()
            .child(
                Button::new("tool-split", split_word)
                    .hint("S")
                    .title(format!("{split_word} at the playhead (S)"))
                    .on_click(move |_, _, cx| commit_at(&s1, None, split_or_join, cx)),
            )
            .child(
                Button::new("tool-remove", remove_word)
                    .hint("X")
                    .title(format!("{remove_word} this part (X)"))
                    .disabled(!at.can_remove)
                    .on_click(move |_, _, cx| {
                        commit_at(
                            &s2,
                            None,
                            |e, ms, _| fn8_view::edits::toggle_remove(e, ms),
                            cx,
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .ml(px(size::SPACE_2))
                    .child(label("speed-label", "Speed"))
                    .child(Help::new("help-speed", "Speed", TIP_SPEED))
                    .child(
                        Segmented::new(
                            "speed",
                            "Speed of this part",
                            SPEEDS
                                .iter()
                                .map(|speed| Segment::new(*speed, speed_text(*speed)))
                                .collect(),
                            Some(at.speed),
                        )
                        .disabled(at.removed)
                        .on_change(move |speed, _, cx| {
                            let speed = *speed;
                            commit_at(&s3, None, move |e, ms, _| set_speed(e, ms, speed), cx);
                        }),
                    )
                    .child(hint("speed-keys", "[ ]")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .ml(px(size::SPACE_2))
                    .child(label("crop-label", "Crop"))
                    .child(Help::new("help-crop", "Crop", TIP_CROP))
                    .child(
                        Segmented::new(
                            "crop",
                            "Crop",
                            vec![Segment::new(false, "Full"), Segment::new(true, "9:16")],
                            Some(crop),
                        )
                        .on_change(move |on, _, cx| crop_on(&s4, *on, cx)),
                    )
                    .child(hint("crop-keys", "C")),
            )
            .child(
                div().flex().items_center().ml(px(size::SPACE_2)).child(
                    Button::new("tool-text", "Text")
                        .hint("T")
                        .title("Add text at the playhead (T)")
                        .on_click(move |_, window, cx| {
                            super::video_texts::add_text(&s5, window, cx)
                        }),
                ),
            )
            .child(
                div().ml_auto().child(
                    Button::new("tool-undo", "Undo")
                        .hint("Ctrl+Z")
                        .title("Undo (Ctrl+Z)")
                        .disabled(!can_undo)
                        .on_click(move |_, _, cx| {
                            s6.update(cx, |state, cx| {
                                state.undo(cx);
                            });
                        }),
                ),
            )
    }
}

// ---------- The playhead ----------

/// The playhead over the rows of the timeline: the only part of the timeline that draws while
/// the clip plays. The whole playhead takes a drag (`.playhead-grab`).
pub struct PlayheadView {
    state: Entity<EditorState>,
    geometry: Rc<Geometry>,
    _subscriptions: Vec<Subscription>,
}

impl PlayheadView {
    fn new(state: Entity<EditorState>, geometry: Rc<Geometry>, cx: &mut Context<Self>) -> Self {
        let playhead = state.read(cx).playhead().clone();
        let subscriptions = vec![
            cx.observe(&playhead, |_, _, cx| cx.notify()),
            cx.subscribe(&state, |_, _, event, cx| {
                if matches!(event, EditorEvent::Clip) {
                    cx.notify();
                }
            }),
        ];
        Self {
            state,
            geometry,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for PlayheadView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let state = self.state.read(cx);
        let duration = f64::from(state.duration_ms());
        let at = share(state.playhead_ms(cx), duration);
        let geometry = Rc::clone(&self.geometry);
        div().size_full().child(
            div()
                .id("playhead-grab")
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(at))
                .ml(px(-5.0))
                .w(px(11.0))
                .cursor_ew_resize()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    move |event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let x = geometry.x_of(at as f64 * duration, duration);
                        geometry.grab(
                            Drag::Playhead {
                                offset: f32::from(event.position.x - x),
                            },
                            window,
                        );
                    },
                )
                // `.playhead`: a line of 2 px and a square of 10 px, each with an outline of
                // 1 px outside it (`outline` of CSS); a GPUI border is inside the box, so each
                // box is 2 px larger than its fill.
                .child(
                    div()
                        .absolute()
                        .top(px(3.0))
                        .bottom_0()
                        .left(px(3.0))
                        .w(px(4.0))
                        .border_1()
                        .border_color(c.on_handle)
                        .bg(c.handle),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(-1.0))
                        .left(px(-1.0))
                        .size(px(12.0))
                        .border_1()
                        .border_color(c.on_handle)
                        .bg(c.handle),
                ),
        )
    }
}

// ---------- The rows of the timeline ----------

/// The rows of the timeline and the marks over them, with no playhead: they never draw for a
/// frame of the player.
pub struct RowsView {
    model: Entity<AppModel>,
    state: Entity<EditorState>,
    media: Entity<Media>,
    part: WeakEntity<TimelinePart>,
    geometry: Rc<Geometry>,
    names: HashMap<u8, (Entity<SpeakerName>, Subscription)>,
    renders: Rc<Cell<u64>>,
    _subscriptions: Vec<Subscription>,
}

impl RowsView {
    fn new(
        model: Entity<AppModel>,
        state: Entity<EditorState>,
        media: Entity<Media>,
        part: WeakEntity<TimelinePart>,
        geometry: Rc<Geometry>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.subscribe(&state, |_, _, event, cx| {
                if !matches!(
                    event,
                    EditorEvent::Seek(_)
                        | EditorEvent::Playing(_)
                        | EditorEvent::Order(_)
                        | EditorEvent::PreviewFont
                        | EditorEvent::Caret
                        | EditorEvent::Target
                        | EditorEvent::Versions
                        | EditorEvent::Picture
                ) {
                    cx.notify();
                }
            }),
            // The rows show the waveforms and the filmstrip, not the volume of the player.
            cx.observe(&media, {
                let mut seen = 0;
                move |_, media, cx| {
                    let rows = media.read(cx).rows;
                    if rows != seen {
                        seen = rows;
                        cx.notify();
                    }
                }
            }),
            AppModel::observe(&model, PartKind::Config, cx, |_, cx| cx.notify()),
        ];
        Self {
            model,
            state,
            media,
            part,
            geometry,
            names: HashMap::new(),
            renders: Rc::new(Cell::new(0)),
            _subscriptions: subscriptions,
        }
    }

    /// The name of speaker `number` in its lane, with its events.
    fn name(
        &mut self,
        number: u8,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SpeakerName> {
        if let Some((name, _)) = self.names.get(&number) {
            let name = name.clone();
            name.update(cx, |name, cx| name.set_label(label.to_owned(), cx));
            return name;
        }
        let label = label.to_owned();
        let name = cx.new(|cx| SpeakerName::new(u32::from(number), label, window, cx));
        let subscription = cx.subscribe_in(&name, window, move |this, _, event, window, cx| {
            this.on_name(number, event, window, cx);
        });
        self.names.insert(number, (name.clone(), subscription));
        name
    }

    /// An event of the name of speaker `number` in its lane (`actions` of `Editor.svelte`).
    fn on_name(
        &mut self,
        number: u8,
        event: &SpeakerNameEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SpeakerNameEvent::Select => choose_speaker(&self.state, number, cx),
            SpeakerNameEvent::Start => {
                choose_speaker(&self.state, number, cx);
                self.state.update(cx, |state, cx| {
                    state.set_rename(
                        Some(super::SpeakerRename {
                            speaker: number,
                            place: super::state::RenamePlace::Lane,
                        }),
                        cx,
                    );
                });
            }
            SpeakerNameEvent::End(name) => {
                let name = name.as_ref().map(|name| name.to_string());
                end_rename(&self.model, &self.state, number, name, None, cx);
            }
            SpeakerNameEvent::Take(voice) => {
                end_rename(
                    &self.model,
                    &self.state,
                    number,
                    None,
                    Some(voice.clone()),
                    cx,
                );
            }
        }
    }
}

/// A click on the name of a speaker (`chooseSpeaker`): the speaker is the current speaker, and
/// no line is selected.
// CCR 12: a copy of `speakers::choose_speaker` of WP-GP8; the integrator keeps 1 copy at the
// join.
pub fn choose_speaker(state: &Entity<EditorState>, number: u8, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.select(Selection::None, cx);
        state.choose_speaker(Some(number), cx);
    });
}

/// 1 change of the speakers (`changeSpeakers`): the backend gives the new edits, and the
/// editor commits them as 1 step. An answer for edits that changed in the meantime is dropped.
/// The task gives the answer, or `None`.
// CCR 12: a copy of `speakers::change_speakers` of WP-GP8; the integrator keeps 1 copy at the
// join.
pub fn change_speakers(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    change: SpeakerChange,
    key: Option<&'static str>,
    cx: &mut App,
) -> Task<Option<fn8_ui::types::SpeakerEdit>> {
    let read = state.read(cx);
    let (Some(path), Some(before)) = (read.path().cloned(), read.edits().cloned()) else {
        return Task::ready(None);
    };
    if before.subtitles.is_none() {
        return Task::ready(None);
    }
    let sent = before.clone();
    let task = model
        .read(cx)
        .call(cx, move |app| app.edit_speakers(&path, sent, change));
    let state = state.downgrade();
    cx.spawn(async move |cx| {
        let result = match task.await {
            Ok(result) => result,
            Err(error) => {
                tracing::warn!("cannot change the speakers: {error}");
                return None;
            }
        };
        state
            .update(cx, |state, cx| {
                if state.edits() != Some(&before) {
                    return None;
                }
                state.commit(Some(result.edits.clone()), key, cx);
                Some(result)
            })
            .ok()
            .flatten()
    })
}

/// The end of the typing of a name in a lane (`endRename`): a typed name, a voice of the list,
/// or Esc (both `None`).
// CCR 12: a copy of `speakers::end_rename` of WP-GP8; the integrator keeps 1 copy at the join.
fn end_rename(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    number: u8,
    name: Option<String>,
    voice: Option<String>,
    cx: &mut App,
) {
    state.update(cx, |state, cx| state.set_rename(None, cx));
    let own_name = own_name(model, cx);
    let change = if let Some(voice) = voice {
        SpeakerChange::TakeVoice {
            speaker: number,
            voice,
        }
    } else if let Some(name) = name {
        let speaker = state
            .read(cx)
            .edits()
            .and_then(|edits| edits.subtitles.as_ref())
            .and_then(|subtitles| subtitles.speaker(number))
            .cloned();
        let Some(speaker) = speaker else {
            return;
        };
        if name.trim() == speaker.label(&own_name) {
            return;
        }
        if speaker.is_owner() {
            // The name of the owner is `subtitles.own_name`: the engine writes the config.
            let task = change_speakers(
                model,
                state,
                SpeakerChange::Rename {
                    speaker: number,
                    name,
                },
                None,
                cx,
            );
            let model = model.clone();
            let state = state.clone();
            cx.spawn(async move |cx| {
                task.await;
                cx.update(|cx| {
                    model.update(cx, |model, cx| model.reload_config(cx));
                    read_voices(&model, &state, cx);
                });
            })
            .detach();
            return;
        }
        SpeakerChange::Rename {
            speaker: number,
            name,
        }
    } else {
        return;
    };
    let task = change_speakers(model, state, change, None, cx);
    let model = model.clone();
    let state = state.clone();
    cx.spawn(async move |cx| {
        task.await;
        cx.update(|cx| read_voices(&model, &state, cx));
    })
    .detach();
}

/// Read the voices that fn8 remembers into the state.
// CCR 12: a copy of `speakers::read_voices` of WP-GP8; the integrator keeps 1 copy at the join.
fn read_voices(model: &Entity<AppModel>, state: &Entity<EditorState>, cx: &mut App) {
    let task = model.read(cx).call(cx, |app| app.list_voices());
    let state = state.downgrade();
    cx.spawn(async move |cx| {
        let voices = task.await;
        state
            .update(cx, |state, cx| state.set_voices(voices, cx))
            .ok();
    })
    .detach();
}

/// `subtitles.own_name` of the config, `You` with no config.
// CCR 12: a copy of `speakers::own_name` of WP-GP8; the integrator keeps 1 copy at the join.
fn own_name(model: &Entity<AppModel>, cx: &App) -> String {
    model.read(cx).config(cx).map_or_else(
        || "You".to_owned(),
        |config| config.subtitles.own_name.clone(),
    )
}

/// A sound lane as the timeline shows it (`LaneView` of `Timeline.svelte`).
struct LaneRow {
    lane: Lane,
    name: SharedString,
    levels: Option<Vec<(f32, f32)>>,
    gain_db: i8,
    muted: bool,
    peak_db: Option<f64>,
}

impl Render for RowsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        // The bounds of the speaker lanes come again from this draw: a speaker that a merge or
        // a move removed takes no drop.
        self.geometry.lanes.borrow_mut().clear();
        let state = self.state.read(cx);
        let Some(edits) = state.edits().cloned() else {
            return div().id("rows").w_full();
        };
        let video_h = video_height(state);
        let duration = f64::from(state.duration_ms());
        let duration_ms = state.duration_ms();
        let frame = frame_ms(state);
        let selection = state.selection();
        let workspace = state.in_workspace();
        let lanes_state = state.lanes().clone();
        let chosen = state.chosen_speaker();
        let quick_cut = state.quick_cut_shown();
        let renaming = state
            .rename()
            .filter(|rename| rename.place == super::state::RenamePlace::Lane)
            .map(|rename| rename.speaker);
        let voices = state.voices().to_vec();
        let transcript = state.transcript().cloned();
        let marks = state
            .card()
            .and_then(|card| card.highlight.as_ref())
            .map(|highlight| highlight.marks.clone())
            .unwrap_or_default();
        let lane_ids = lanes_of(state);
        let names: Vec<SharedString> = lane_ids
            .iter()
            .map(|lane| lane_name(state, *lane))
            .collect();
        let old_clip = state.tracks().is_empty();
        let own = own_name(&self.model, cx);
        let kept = edits.kept_segments();
        let media = self.media.read(cx);
        let lanes: Vec<LaneRow> = lane_ids
            .iter()
            .zip(names)
            .map(|(lane, name)| {
                let (gain_db, muted) = lane_mix(&edits, *lane);
                let levels = media.levels(*lane).map(<[_]>::to_vec);
                let peak_db = levels
                    .as_ref()
                    .and_then(|levels| kept_peak_db(levels, duration_ms, &kept, 0.0));
                LaneRow {
                    lane: *lane,
                    name,
                    levels,
                    gain_db,
                    muted,
                    peak_db,
                }
            })
            .collect();
        let frames = media.frames().to_vec();
        let geometry = Rc::clone(&self.geometry);
        let lines = edits
            .subtitles
            .as_ref()
            .map(|subtitles| subtitles.lines.clone())
            .unwrap_or_default();
        let selected_line = match selection {
            Selection::Line(index) => Some(index),
            _ => None,
        };
        let selected_text = match selection {
            Selection::Text(index) => Some(index),
            _ => None,
        };

        // The speaker lanes of the workspace (`workspaceView`).
        let speaker_lanes: Vec<(fn8_types::edit::Speaker, bool)> = if workspace {
            lane_speakers(edits.subtitles.as_ref())
                .into_iter()
                .map(|speaker| {
                    (
                        speaker.clone(),
                        lanes_state.unfolded_speakers.contains(&speaker.number),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        let clip_unfolded = lanes_state.clip_unfolded;
        let has_texts = !edits.texts.is_empty();
        let has_subs = !lines.is_empty() && !workspace;
        let top = size::RULER_HEIGHT
            + if marks.is_empty() {
                0.0
            } else {
                size::LANE_TEXT_HEIGHT
            }
            + if has_texts {
                size::LANE_TEXT_HEIGHT
            } else {
                0.0
            }
            + if has_subs {
                size::LANE_TEXT_HEIGHT
            } else {
                0.0
            }
            + speaker_lanes
                .iter()
                .map(|(_, unfolded)| {
                    if *unfolded {
                        SPEAKER_LANE_UNFOLDED
                    } else {
                        SPEAKER_LANE
                    }
                })
                .sum::<f32>();
        let sound_shown = !workspace || clip_unfolded;

        let mut rows = div().id("rows").relative().flex().flex_col().w_full();
        rows = rows.child(self.ruler(duration, workspace, old_clip, speaker_lanes.len(), cx));
        if !marks.is_empty() {
            rows = rows.child(self.highlights(&marks, duration, window, cx));
        }
        if has_texts {
            rows = rows.child(self.text_row(&edits, selected_text, duration, cx));
        }
        if workspace {
            let mut speaker_rows = Vec::with_capacity(speaker_lanes.len());
            for (speaker, unfolded) in &speaker_lanes {
                let label = speaker.label(&own);
                let name = self.name(speaker.number, &label, window, cx);
                let typing = renaming == Some(speaker.number);
                let current = chosen == Some(speaker.number)
                    || selected_line
                        .and_then(|index| lines.get(index))
                        .is_some_and(|line| line.speaker == speaker.number);
                name.update(cx, |name, cx| {
                    name.set_hidden(speaker.hidden, cx);
                    name.set_current(current, cx);
                    name.set_voices(voices.clone(), speaker.not_voices.clone(), cx);
                    if typing && !name.typing() {
                        name.start(window, cx);
                    } else if !typing && name.typing() {
                        name.cancel(window, cx);
                    }
                });
                let voice = if *unfolded {
                    voice_of(
                        media_levels(&self.media, cx, speaker.source, old_clip),
                        speaker,
                        &edits,
                        transcript.as_ref(),
                        duration,
                    )
                } else {
                    None
                };
                let row = self
                    .speaker_row(
                        speaker,
                        &label,
                        *unfolded,
                        current,
                        name,
                        voice,
                        &edits,
                        selected_line,
                        duration,
                        cx,
                    )
                    .into_any_element();
                speaker_rows.push(row);
            }
            rows = rows.children(speaker_rows);
        } else if has_subs {
            rows = rows.child(self.subtitle_row(&edits, old_clip, selected_line, duration, cx));
        }
        rows =
            rows.child(self.video_row(frames, workspace, clip_unfolded, video_h, lanes.len(), cx));
        if sound_shown {
            for (index, lane) in lanes.iter().enumerate() {
                rows = rows.child(self.lane_row(index, lane, cx));
            }
        }
        let over = self.over(
            &edits,
            &marks,
            Span {
                duration,
                frame,
                top,
                video: video_h,
            },
            sound_shown,
            quick_cut,
            window,
            cx,
        );
        // The bodies of the rows: their time axis, the lanes of the speakers for a drag of a
        // bar, the width of the waveforms, and the pointer of each drag.
        let part = self.part.clone();
        let state_entity = self.state.clone();
        let model = self.model.clone();
        let measure = canvas(
            move |bounds, window, _| {
                let over = Bounds::new(
                    point(
                        bounds.origin.x + px(size::LANE_HEAD_WIDTH + size::HANDLE_WIDTH),
                        bounds.origin.y,
                    ),
                    size(
                        (bounds.size.width - px(size::LANE_HEAD_WIDTH + 2.0 * size::HANDLE_WIDTH))
                            .max(px(1.0)),
                        bounds.size.height,
                    ),
                );
                geometry.over.set(over);
                let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                geometry.capture.set(Some(hitbox.id));
                (geometry, over)
            },
            move |_, (geometry, over), window, cx| {
                let columns = (f32::from(over.size.width) / COLUMN_PX as f32)
                    .round()
                    .max(1.0) as usize;
                let width_part = part.clone();
                window.defer(cx, move |_, cx| {
                    width_part
                        .update(cx, |part, cx| part.set_columns(columns, cx))
                        .ok();
                });
                listen(
                    geometry,
                    state_entity.clone(),
                    model.clone(),
                    duration,
                    frame,
                    window,
                );
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .into_any_element();
        div()
            .id("timeline-rows")
            .debug_selector(|| "timeline-rows".into())
            .relative()
            .flex_none()
            .w_full()
            .pb(px(size::HANDLE_LABEL_ROOM))
            .child(rows)
            .child(over)
            .child(measure)
    }
}

/// The levels of the track of a voice source.
fn media_levels(
    media: &Entity<Media>,
    cx: &App,
    source: VoiceTrack,
    old_clip: bool,
) -> Option<Vec<(f32, f32)>> {
    let lane = match (old_clip, source) {
        (true, _) | (_, VoiceTrack::Mix) => Lane::Mix,
        (_, VoiceTrack::Mic) => Lane::Track(TrackId::Mic),
        (_, VoiceTrack::Discord) => Lane::Track(TrackId::Discord),
    };
    media.read(cx).levels(lane).map(<[_]>::to_vec)
}

/// The voice of a speaker (`voiceOf`): the waveform of its track in the times in which it
/// speaks (its segments of the voice split, else its lines).
fn voice_of(
    levels: Option<Vec<(f32, f32)>>,
    speaker: &fn8_types::edit::Speaker,
    edits: &ClipEdits,
    transcript: Option<&fn8_types::edit::Transcript>,
    duration: f64,
) -> Option<Vec<(f32, f32)>> {
    let levels = levels?;
    let segments: Vec<(u32, u32)> = transcript
        .and_then(|transcript| transcript.split.as_ref())
        .map(|split| {
            split
                .segments
                .iter()
                .filter(|segment| speaker.found.contains(&segment.speaker))
                .map(|segment| (segment.start_ms, segment.end_ms))
                .collect()
        })
        .unwrap_or_default();
    let spans: Vec<(u32, u32)> = if segments.is_empty() {
        edits
            .subtitles
            .iter()
            .flat_map(|subtitles| subtitles.lines.iter())
            .filter(|line| line.speaker == speaker.number)
            .map(|line| (line.start_ms, line.end_ms))
            .collect()
    } else {
        segments
    };
    let count = levels.len() as f64;
    Some(
        levels
            .into_iter()
            .enumerate()
            .map(|(index, value)| {
                let at = (index as f64 + 0.5) / count * duration;
                if spans
                    .iter()
                    .any(|(start, end)| at >= f64::from(*start) && at < f64::from(*end))
                {
                    value
                } else {
                    (LEVEL_FLOOR_DB, LEVEL_FLOOR_DB)
                }
            })
            .collect(),
    )
}

/// The pointer of the drags of the timeline (`onpointermove` and `onpointerup` of
/// `Timeline.svelte`): a move while a drag runs changes the edits or the playhead, the release
/// ends the drag (a click on a split with no drag seeks to it; a drop in another speaker lane
/// moves the line to that speaker).
fn listen(
    geometry: Rc<Geometry>,
    state: Entity<EditorState>,
    model: Entity<AppModel>,
    duration: f64,
    frame: f64,
    window: &mut Window,
) {
    let moves = Rc::clone(&geometry);
    let move_state = state.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let Some(mut drag) = moves.drag.borrow().clone() else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            *moves.drag.borrow_mut() = None;
            moves.moving.set(None);
            window.release_pointer();
            return;
        }
        let x = event.position.x;
        let magnet = !event.modifiers.alt;
        match &mut drag {
            Drag::Start | Drag::End => {
                let ms = moves.ms_at(x, magnet, duration, frame);
                let is_start = matches!(drag, Drag::Start);
                move_state.update(cx, |state, cx| {
                    let Some(edits) = state.edits() else {
                        return;
                    };
                    let (start, end) = (f64::from(edits.start_ms), f64::from(edits.end_ms));
                    let (next, seek) = if is_start {
                        let start = ms.min(end - MIN_LENGTH_MS).max(0.0);
                        (set_handles(edits, start, end), start)
                    } else {
                        let end = ms.min(duration).max(start + MIN_LENGTH_MS);
                        (set_handles(edits, start, end), end)
                    };
                    state.commit(next, Some("handles"), cx);
                    state.seek(seek, cx);
                });
            }
            Drag::Playhead { offset } => {
                let ms = moves.ms_at(x - px(*offset), false, duration, frame);
                move_state.update(cx, |state, cx| state.seek(ms, cx));
            }
            Drag::Split {
                at,
                x: start_x,
                moved,
            } => {
                if !*moved && f32::from(x).sub_abs(*start_x) < CLICK_PX {
                    return;
                }
                *moved = true;
                let to = moves.ms_at(x, magnet, duration, frame);
                let at_now = *at;
                let placed = move_state.update(cx, |state, cx| {
                    let edits = state.edits()?.clone();
                    let index = edits
                        .parts
                        .iter()
                        .enumerate()
                        .position(|(i, p)| i > 0 && p.start_ms == at_now)?;
                    let next = move_split(&edits, at_now, to, frame)?;
                    let placed = next.parts[index].start_ms;
                    state.commit(Some(next), Some("split-move"), cx);
                    Some(placed)
                });
                if let Some(placed) = placed {
                    *at = placed;
                }
            }
            Drag::Text {
                index,
                mode,
                offset_ms,
            } => {
                let ms = moves.ms_at(x, false, duration, frame) - *offset_ms;
                let (index, mode) = (*index, *mode);
                move_state.update(cx, |state, cx| {
                    let Some(edits) = state.edits() else {
                        return;
                    };
                    let next = move_text_time(edits, index, mode, ms, duration as u32);
                    state.commit(next, Some(TEXT_TIME_KEYS[index.min(7)]), cx);
                });
            }
            Drag::Line {
                index,
                mode,
                offset_ms,
                from,
                start_ms,
            } => {
                let workspace = move_state.read(cx).in_workspace();
                let lane = (workspace && *mode == EditDrag::Move)
                    .then(|| moves.lane_at(event.position))
                    .flatten();
                if let Some(lane) = lane.filter(|lane| lane != from) {
                    if moves.moving.get().is_none() {
                        *index = move_line(
                            &move_state,
                            *index,
                            EditDrag::Move,
                            f64::from(*start_ms),
                            duration,
                            cx,
                        );
                    }
                    moves.moving.set(Some((*index, lane)));
                    window.refresh();
                } else {
                    if moves.moving.take().is_some() {
                        window.refresh();
                    }
                    let ms = moves.ms_at(x, false, duration, frame) - *offset_ms;
                    *index = move_line(&move_state, *index, *mode, ms, duration, cx);
                }
            }
        }
        *moves.drag.borrow_mut() = Some(drag);
    });
    let ups = geometry;
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
            return;
        }
        let Some(drag) = ups.drag.borrow_mut().take() else {
            return;
        };
        window.release_pointer();
        match drag {
            Drag::Split {
                at, moved: false, ..
            } => state.update(cx, |state, cx| state.seek(f64::from(at), cx)),
            Drag::Line { .. } => {
                if let Some((index, speaker)) = ups.moving.take() {
                    move_line_to(&model, &state, index, speaker, cx);
                    window.refresh();
                }
            }
            _ => {}
        }
    });
}

/// `f32` distance.
trait SubAbs {
    fn sub_abs(self, other: f32) -> f32;
}

impl SubAbs for f32 {
    fn sub_abs(self, other: f32) -> f32 {
        (self - other).abs()
    }
}

/// A drag of a subtitle line (`onsubtime`): the new place of the line.
fn move_line(
    state: &Entity<EditorState>,
    index: usize,
    mode: EditDrag,
    ms: f64,
    duration: f64,
    cx: &mut App,
) -> usize {
    state.update(cx, |state, cx| {
        let Some(edits) = state.edits() else {
            return index;
        };
        let Some((next, at)) = move_line_time(edits, index, mode, ms, duration as u32) else {
            return index;
        };
        state.commit(Some(next), Some("line-time"), cx);
        if state.selection() == Selection::Line(index) && at != index {
            state.select(Selection::Line(at), cx);
        }
        at
    })
}

/// The drop of a bar in another speaker lane (`moveLineTo`): the line goes to that speaker.
// CCR 12: a copy of `speakers::move_line_to` of WP-GP8 (which has the full rules of
// `moveLineTo`); the integrator keeps 1 copy at the join.
fn move_line_to(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    index: usize,
    speaker: u8,
    cx: &mut App,
) {
    let task = change_speakers(
        model,
        state,
        SpeakerChange::MoveLines {
            lines: vec![index],
            speaker,
        },
        None,
        cx,
    );
    let state = state.downgrade();
    cx.spawn(async move |cx| {
        if let Some(result) = task.await
            && let Some(line) = result.line
        {
            state
                .update(cx, |state, cx| state.select(Selection::Line(line), cx))
                .ok();
        }
    })
    .detach();
}

impl RowsView {
    /// The head of a row (`.tl-head`).
    fn head(&self, height: f32, cx: &App) -> gpui::Div {
        let c = theme(cx).colors;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_2))
            .w(px(size::LANE_HEAD_WIDTH))
            .h(px(height))
            .px(px(size::SPACE_2))
            .border_r(px(size::LINE))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .bg(c.surface)
    }

    /// The body of a row (`.tl-body`): a press moves the playhead there.
    fn body(&self, id: impl Into<ElementId>, height: f32) -> gpui::Stateful<gpui::Div> {
        let geometry = Rc::clone(&self.geometry);
        let state = self.state.clone();
        let id: ElementId = id.into();
        let selector = id.to_string();
        div()
            .id(id)
            .debug_selector(move || selector)
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(height))
            .mx(px(size::HANDLE_WIDTH))
            .on_mouse_down(
                MouseButton::Left,
                move |event: &MouseDownEvent, window, cx| {
                    let (duration, frame) = {
                        let state = state.read(cx);
                        (f64::from(state.duration_ms()), frame_ms(state))
                    };
                    let ms = geometry.ms_at(event.position.x, false, duration, frame);
                    geometry.grab(Drag::Playhead { offset: 0.0 }, window);
                    state.update(cx, |state, cx| state.seek(ms, cx));
                },
            )
    }

    /// The label of a head: a word in capitals.
    fn label(id: &'static str, word: &str, cx: &App) -> gpui::Div {
        let c = theme(cx).colors;
        div()
            .text_color(c.text_secondary)
            .type_style(font::CAPTION_STRONG)
            .child(text(id, word.to_uppercase()))
    }

    /// The data at the right of a head.
    fn head_data(id: impl Into<ElementId>, value: impl Into<SharedString>, cx: &App) -> gpui::Div {
        let c = theme(cx).colors;
        div()
            .ml_auto()
            .text_color(c.text_secondary)
            .type_style(font::CAPTION)
            .whitespace_nowrap()
            .child(data(id, value))
    }

    /// The ruler: a tick for each second (each 5 s above 2 min) and a label at each major step.
    fn ruler(
        &self,
        duration: f64,
        workspace: bool,
        old_clip: bool,
        speakers: usize,
        cx: &App,
    ) -> impl IntoElement {
        let c = theme(cx).colors;
        let total = (round_js(duration / 1000.0) as u32).max(1);
        let step = if total > 300 {
            60
        } else if total > 120 {
            30
        } else {
            10
        };
        let ticks = if total > 120 {
            (round_js(f64::from(total) / 5.0) as u32).max(1)
        } else {
            total
        };
        let head = if workspace {
            self.head(size::RULER_HEIGHT, cx)
                .child(Self::label("ruler-speakers", "Speakers", cx))
                .child(Help::new("help-speakers", "Speakers", TIP_SPEAKERS))
                .child(Self::head_data("ruler-count", speakers.to_string(), cx))
        } else {
            self.head(size::RULER_HEIGHT, cx)
                .child(Self::label("ruler-tracks", "Tracks", cx))
                .child(Help::new(
                    "help-tracks",
                    "Tracks",
                    if old_clip { TIP_TRACKS_OLD } else { TIP_TRACKS },
                ))
        };
        let labels = (0..total.div_ceil(step)).map(|index| {
            let tick = index * step;
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(share(f64::from(tick) * 1000.0, duration)))
                .pl(px(size::SPACE_1))
                .border_l(px(size::LINE))
                .border_color(c.stroke_control)
                .text_color(c.text_tertiary)
                .type_style(font::CAPTION)
                .child(data(
                    ElementId::Name(format!("ruler-{tick}").into()),
                    format!("{}:{:02}", tick / 60, tick % 60),
                ))
        });
        let tick_color = c.stroke_control;
        div()
            .flex()
            .flex_none()
            .h(px(size::RULER_HEIGHT))
            .child(head)
            .child(
                self.body("ruler", size::RULER_HEIGHT)
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                for index in 0..ticks {
                                    let x = bounds.origin.x
                                        + bounds.size.width * (index as f32 / ticks as f32);
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            point(x, bounds.bottom() - px(5.0)),
                                            size(px(size::LINE), px(5.0)),
                                        ),
                                        tick_color,
                                    ));
                                }
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                    .children(labels),
            )
    }

    /// The lane `Highlights` (spec section 20.7): a diamond for each highlight, a click seeks.
    fn highlights(
        &self,
        marks: &[fn8_types::highlight::HighlightMark],
        duration: f64,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement {
        let c = theme(cx).colors;
        let mut buttons = Vec::with_capacity(marks.len());
        for (index, mark) in marks.iter().enumerate() {
            let name = mark.kind.title();
            let word = matches!(mark.kind, HighlightKind::Ace | HighlightKind::Clutch);
            let end = word && (duration - f64::from(mark.at_ms)) / duration < 0.12;
            let id = ElementId::Name(format!("mark-{index}").into());
            let focus = use_focus(&id, window, cx);
            let ring = focus_ring(&focus, 0.0, crate::kit::Look::Rest, window, cx);
            let state = self.state.clone();
            let at = f64::from(mark.at_ms);
            let label: SharedString = format!("{name} at {}", clock(mark.at_ms)).into();
            let title: SharedString = format!("{name} · {}", clock(mark.at_ms)).into();
            buttons.push(
                div()
                    .id(id.clone())
                    .role(Role::Button)
                    .aria_label(label)
                    .absolute()
                    .top(px(2.0))
                    .flex()
                    .when(end, |el| {
                        el.flex_row_reverse()
                            .right(relative(share(duration - at, duration)))
                            .mr(px(-8.0))
                    })
                    .when(!end, |el| {
                        el.left(relative(share(at, duration))).ml(px(-8.0))
                    })
                    .items_center()
                    .gap(px(2.0))
                    .h(px(16.0))
                    .text_color(c.text)
                    .type_style(font::CAPTION_STRONG)
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .hover(|s| s.bg(c.inv).text_color(c.on_inv))
                    .track_focus(&focus.tab_stop(true))
                    .key_context(crate::kit::PRESS)
                    .tooltip(move |_, cx| tip_view(title.clone(), cx))
                    .on_click(move |_, _, cx| state.update(cx, |state, cx| state.seek(at, cx)))
                    .child(Icon::new(
                        if mark.kind == HighlightKind::Death {
                            IconName::HighlightOff
                        } else {
                            IconName::Highlight
                        },
                        c.text,
                    ))
                    .when(word, |el| {
                        el.child(text(
                            ElementId::Name(format!("mark-word-{index}").into()),
                            name.to_uppercase(),
                        ))
                    })
                    .children(ring),
            );
        }
        div()
            .id("row-highlights")
            .role(Role::Group)
            .aria_label("Highlights")
            .flex()
            .flex_none()
            .h(px(size::LANE_TEXT_HEIGHT))
            .child(
                self.head(size::LANE_TEXT_HEIGHT, cx)
                    .child(Self::label("highlights-label", "Highlights", cx))
                    .child(Self::head_data(
                        "highlights-count",
                        marks.len().to_string(),
                        cx,
                    )),
            )
            .child(
                self.body("highlights-body", size::LANE_TEXT_HEIGHT)
                    .children(buttons),
            )
    }

    /// The text lane: a bar for each text item; a press selects and drags it, the thick ends of
    /// the selected bar drag its start and its end.
    fn text_row(
        &self,
        edits: &ClipEdits,
        selected: Option<usize>,
        duration: f64,
        cx: &App,
    ) -> impl IntoElement {
        let c = theme(cx).colors;
        let selected_item = selected.and_then(|index| edits.texts.get(index));
        let mut head =
            self.head(size::LANE_TEXT_HEIGHT, cx)
                .child(Self::label("text-label", "Text", cx));
        if let Some(item) = selected_item {
            head = head.child(Self::head_data(
                "text-data",
                format!(
                    "{} · {}",
                    clock(item.start_ms),
                    seconds(item.end_ms - item.start_ms)
                ),
                cx,
            ));
        }
        let bars = edits.texts.iter().enumerate().map(|(index, item)| {
            let is_selected = selected == Some(index);
            let id = ElementId::Name(format!("text-bar-{index}").into());
            let geometry = Rc::clone(&self.geometry);
            let state = self.state.clone();
            let start = f64::from(item.start_ms);
            let ends = |mode: EditDrag, which: &'static str| {
                let geometry = Rc::clone(&self.geometry);
                let state = self.state.clone();
                div()
                    .id(ElementId::Name(format!("text-end-{which}-{index}").into()))
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(px(4.0))
                    .when(mode == EditDrag::Start, |el| el.left(px(-3.0)))
                    .when(mode == EditDrag::End, |el| el.right(px(-3.0)))
                    .cursor_ew_resize()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        state.update(cx, |state, cx| state.select(Selection::Text(index), cx));
                        geometry.grab(
                            Drag::Text {
                                index,
                                mode,
                                offset_ms: 0.0,
                            },
                            window,
                        );
                    })
            };
            let title: SharedString =
                format!("{} to {}", clock(item.start_ms), clock(item.end_ms)).into();
            div()
                .id(id.clone())
                .debug_selector(move || format!("text-bar-{index}"))
                .role(Role::Button)
                .aria_label(SharedString::from(item.text.clone()))
                .aria_selected(is_selected)
                .absolute()
                .top(px(2.0))
                .bottom(px(2.0))
                .left(relative(share(start, duration)))
                .w(relative(share(
                    f64::from(item.end_ms - item.start_ms),
                    duration,
                )))
                .px(px(size::SPACE_1))
                .overflow_hidden()
                .border(px(size::LINE))
                .border_color(c.stroke_control)
                .bg(c.surface_raised)
                .text_color(c.text_secondary)
                .type_style(font::CAPTION)
                .line_height(px(14.0))
                .whitespace_nowrap()
                .hover(|s| s.border_color(c.text))
                .when(is_selected, |el| {
                    el.border_color(c.text)
                        .border_l(px(3.0))
                        .border_r(px(3.0))
                        .bg(c.selected)
                        .text_color(c.text)
                        .font_weight(FontWeight::BOLD)
                })
                .tooltip(move |_, cx| tip_view(title.clone(), cx))
                .on_mouse_down(
                    MouseButton::Left,
                    move |event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let (duration, frame) = {
                            let state = state.read(cx);
                            (f64::from(state.duration_ms()), frame_ms(state))
                        };
                        let offset =
                            geometry.ms_at(event.position.x, false, duration, frame) - start;
                        select_text(&state, index, cx);
                        geometry.grab(
                            Drag::Text {
                                index,
                                mode: EditDrag::Move,
                                offset_ms: offset,
                            },
                            window,
                        );
                    },
                )
                .child(data(
                    ElementId::Name(format!("text-bar-words-{index}").into()),
                    item.text.clone(),
                ))
                .when(is_selected, |el| {
                    el.child(ends(EditDrag::Start, "start"))
                        .child(ends(EditDrag::End, "end"))
                })
        });
        div()
            .id("row-text")
            .flex()
            .flex_none()
            .h(px(size::LANE_TEXT_HEIGHT))
            .child(head)
            .child(
                self.body("text-body", size::LANE_TEXT_HEIGHT)
                    .children(bars),
            )
    }
}

/// A bar of a subtitle line, in the subtitle lane or in a speaker lane.
#[allow(clippy::too_many_arguments)]
fn line_bar(
    state_entity: &Entity<EditorState>,
    geometry: &Rc<Geometry>,
    index: usize,
    line: &fn8_types::edit::SubtitleLine,
    off: bool,
    unsure: bool,
    slot: Option<fn8_types::edit::Slot>,
    selected: bool,
    tab_stop: bool,
    lane: bool,
    unfolded: bool,
    duration: f64,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let c = theme(cx).colors;
    let id = ElementId::Name(format!("line-bar-{index}").into());
    let focus = use_focus(&id, window, cx);
    let ring = focus_ring(&focus, size::LINE, crate::kit::Look::Rest, window, cx);
    // Left or Right moved to this bar: it takes the focus (`onBarKey`).
    if geometry.focus_bar.get() == Some(index) {
        geometry.focus_bar.set(None);
        let focus = focus.clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
    }
    let moving = geometry.moving.get().is_some_and(|(at, _)| at == index);
    let (back_state, back_geometry) = (state_entity.clone(), Rc::clone(geometry));
    let (on_state, on_geometry) = (state_entity.clone(), Rc::clone(geometry));
    let geometry = Rc::clone(geometry);
    let state = state_entity.clone();
    let key_state = state_entity.clone();
    let edit_state = state_entity.clone();
    let down_focus = focus.clone();
    let start = f64::from(line.start_ms);
    let speaker = line.speaker;
    let words = line.text();
    let selector = id.to_string();
    div()
        .id(id)
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(SharedString::from(format!("Line {}: {words}", index + 1)))
        .aria_selected(selected)
        .track_focus(&focus.tab_stop(tab_stop))
        .key_context(crate::kit::PRESS)
        .absolute()
        .left(relative(share(start, duration)))
        .w(relative(share(
            f64::from(line.end_ms - line.start_ms),
            duration,
        )))
        .map(|el| match slot {
            Some(fn8_types::edit::Slot::Upper) => el.top(px(2.0)).h(px(7.0)),
            Some(fn8_types::edit::Slot::Lower) => el.top(px(10.0)).h(px(7.0)),
            None if unfolded => el.top(px(2.0)).h(px(UNFOLDED_BAR)),
            None => el.top(px(2.0)).bottom(px(2.0)),
        })
        .border(px(size::LINE))
        .border_color(c.stroke_control)
        .bg(c.surface_raised)
        .hover(|s| s.border_color(c.text))
        .when(selected, |el| {
            el.border_color(c.text)
                .border_l(px(3.0))
                .border_r(px(3.0))
                .bg(c.selected)
        })
        .when(off, |el| el.border_dashed().bg(crate::kit::transparent()))
        .when(unsure, |el| el.border_dashed())
        .when(moving, |el| el.opacity(0.5))
        .on_mouse_down(
            MouseButton::Left,
            move |event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                if event.click_count >= 2 {
                    edit_line(&edit_state, index, cx);
                    return;
                }
                let (duration, frame) = {
                    let state = state.read(cx);
                    (f64::from(state.duration_ms()), frame_ms(state))
                };
                let offset = geometry.ms_at(event.position.x, false, duration, frame) - start;
                // A click gives the bar the focus, as a click on a button does.
                window.focus(&down_focus, cx);
                super::select_line(&state, index, cx);
                geometry.grab(
                    Drag::Line {
                        index,
                        mode: EditDrag::Move,
                        offset_ms: offset,
                        from: speaker,
                        start_ms: start as u32,
                    },
                    window,
                );
            },
        )
        .on_key_down(move |event, _, cx| {
            if key(event) == Some("enter") && !event.keystroke.modifiers.shift {
                cx.stop_propagation();
                edit_line(&key_state, index, cx);
            }
        })
        // Left and Right on a bar of a speaker lane: the bar before or after in that lane takes
        // the selection and the focus (`onBarKey`). They are keys of the screen (a seek), so
        // the bar takes their actions before the screen does.
        .when(lane, |el| {
            el.on_action(move |_: &super::SeekBack, _, cx| {
                step_bar(&back_state, &back_geometry, index, false, cx);
            })
            .on_action(move |_: &super::SeekForward, _, cx| {
                step_bar(&on_state, &on_geometry, index, true, cx);
            })
        })
        .children(ring)
}

/// Left (`next` false) or Right on bar `index` of a speaker lane: the line before or after of
/// the same speaker is selected, and its bar takes the focus at the next draw.
fn step_bar(
    state: &Entity<EditorState>,
    geometry: &Rc<Geometry>,
    index: usize,
    next: bool,
    cx: &mut App,
) {
    let subtitles = state
        .read(cx)
        .edits()
        .and_then(|edits| edits.subtitles.as_ref());
    let to = if next {
        next_of_speaker(subtitles, index)
    } else {
        previous_of_speaker(subtitles, index)
    };
    if let Some(to) = to {
        geometry.focus_bar.set(Some(to));
        super::select_line(state, to, cx);
    }
}

/// The 2 ends of the selected line (`lineEnds`): sliders that a drag or Left and Right move by
/// 0.1 s (Shift: 1.0 s).
#[allow(clippy::too_many_arguments)]
fn line_ends(
    state_entity: &Entity<EditorState>,
    geometry_rc: &Rc<Geometry>,
    index: usize,
    edits: &ClipEdits,
    unfolded: bool,
    duration: f64,
    window: &mut Window,
    cx: &mut App,
) -> Vec<gpui::AnyElement> {
    let Some(subtitles) = edits.subtitles.as_ref() else {
        return Vec::new();
    };
    let Some(line) = subtitles.lines.get(index) else {
        return Vec::new();
    };
    let before = previous_of_speaker(Some(subtitles), index);
    let after = next_of_speaker(Some(subtitles), index);
    [EditDrag::Start, EditDrag::End]
        .into_iter()
        .map(|mode| {
            let start = mode == EditDrag::Start;
            let ms = if start { line.start_ms } else { line.end_ms };
            let (min, max) = if start {
                (
                    before.map_or(0, |b| subtitles.lines[b].end_ms),
                    line.end_ms.saturating_sub(MIN_LINE_MS),
                )
            } else {
                (
                    line.start_ms + MIN_LINE_MS,
                    after.map_or(duration as u32, |a| subtitles.lines[a].start_ms),
                )
            };
            let id =
                ElementId::Name(format!("line-end-{}", if start { "start" } else { "end" }).into());
            let focus = use_focus(&id, window, cx);
            let ring = focus_ring(&focus, 0.0, crate::kit::Look::Rest, window, cx);
            let geometry = Rc::clone(geometry_rc);
            let key_state = state_entity.clone();
            let speaker = line.speaker;
            let line_start = line.start_ms;
            let selector = id.to_string();
            div()
                .id(id)
                .debug_selector(move || selector)
                .role(Role::Slider)
                .aria_label(if start { "Line start" } else { "Line end" })
                .aria_numeric_value(f64::from(ms) / 1000.0)
                .aria_min_numeric_value(f64::from(min) / 1000.0)
                .aria_max_numeric_value(f64::from(max) / 1000.0)
                .track_focus(&focus.tab_stop(true))
                .key_context(crate::kit::CONTROL)
                .absolute()
                .top_0()
                .map(|el| {
                    if unfolded {
                        el.h(px(UNFOLDED_END))
                    } else {
                        el.bottom_0()
                    }
                })
                .left(relative(share(f64::from(ms), duration)))
                .ml(px(-3.0))
                .w(px(7.0))
                .cursor_ew_resize()
                .occlude()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    geometry.grab(
                        Drag::Line {
                            index,
                            mode,
                            offset_ms: 0.0,
                            from: speaker,
                            start_ms: line_start,
                        },
                        window,
                    );
                })
                .on_key_down(move |event, _, cx| {
                    let step = match key(event) {
                        Some("right") => 1.0,
                        Some("left") => -1.0,
                        _ => return,
                    };
                    cx.stop_propagation();
                    let step = step
                        * if event.keystroke.modifiers.shift {
                            1000.0
                        } else {
                            100.0
                        };
                    let duration = f64::from(key_state.read(cx).duration_ms());
                    move_line(&key_state, index, mode, f64::from(ms) + step, duration, cx);
                })
                .children(ring)
                .into_any_element()
        })
        .collect()
}

impl RowsView {
    /// The subtitle lane of the tab `Export` (one bar for each line).
    fn subtitle_row(
        &mut self,
        edits: &ClipEdits,
        old_clip: bool,
        selected: Option<usize>,
        duration: f64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let window_cx = &*cx;
        let lines = edits
            .subtitles
            .as_ref()
            .map(|s| s.lines.clone())
            .unwrap_or_default();
        let slots: HashMap<usize, fn8_types::edit::Slot> = edits
            .placed_lines()
            .into_iter()
            .filter(|placed| placed.shared)
            .map(|placed| (placed.line, placed.slot))
            .collect();
        let mut head = self
            .head(size::LANE_TEXT_HEIGHT, window_cx)
            .child(Self::label("subs-label", "Subtitles", window_cx));
        if old_clip {
            head = head.child(crate::kit::KindTag::new("subs-mix", "Mix"));
        }
        head = head.child(Self::head_data(
            "subs-count",
            lines.len().to_string(),
            window_cx,
        ));
        div()
            .id("row-subs")
            .role(Role::Group)
            .aria_label("Subtitles")
            .flex()
            .flex_none()
            .h(px(size::LANE_TEXT_HEIGHT))
            .child(head)
            .child(
                self.body("subs-body", size::LANE_TEXT_HEIGHT)
                    .child(SubtitleBars {
                        state: self.state.clone(),
                        geometry: Rc::clone(&self.geometry),
                        edits: edits.clone(),
                        lines,
                        slots,
                        selected,
                        duration,
                        speaker: None,
                        unfolded: false,
                    }),
            )
    }

    /// A speaker lane of the workspace (`.tl-row--speaker`): the fold, the number, the name, the
    /// recognized mark and Hide in the head; the bars of its lines and, unfolded, its voice.
    #[allow(clippy::too_many_arguments)]
    fn speaker_row(
        &mut self,
        speaker: &fn8_types::edit::Speaker,
        label: &str,
        unfolded: bool,
        current: bool,
        name: Entity<SpeakerName>,
        voice: Option<Vec<(f32, f32)>>,
        edits: &ClipEdits,
        selected: Option<usize>,
        duration: f64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = theme(cx).colors;
        let number = speaker.number;
        let height = if unfolded {
            SPEAKER_LANE_UNFOLDED
        } else {
            SPEAKER_LANE
        };
        let lines = edits
            .subtitles
            .as_ref()
            .map(|s| s.lines.clone())
            .unwrap_or_default();
        let own: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.speaker == number)
            .map(|(index, _)| index)
            .collect();
        let (fold_model, fold_state) = (self.model.clone(), self.state.clone());
        let hide_model = self.model.clone();
        let hide_state = self.state.clone();
        let hidden = speaker.hidden;
        let target = self
            .geometry
            .moving
            .get()
            .is_some_and(|(_, lane)| lane == number);
        let mut head = div()
            .flex()
            .flex_col()
            .justify_center()
            .flex_none()
            .w(px(size::LANE_HEAD_WIDTH))
            .h(px(height))
            .px(px(size::SPACE_2))
            .border_r(px(size::LINE))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .bg(if current { c.selected } else { c.surface })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_1))
                    .h(px(20.0))
                    .child(
                        IconButton::new(
                            ElementId::Name(format!("fold-{number}").into()),
                            if unfolded {
                                IconName::Unfold
                            } else {
                                IconName::Fold
                            },
                            format!("{} {label}", if unfolded { "Fold" } else { "Unfold" }),
                        )
                        .quiet()
                        .expanded(unfolded)
                        .title(if unfolded { "Fold" } else { "Unfold" })
                        .on_click(move |_, _, cx| {
                            fold_speaker(&fold_model, &fold_state, number, cx);
                        }),
                    )
                    .child(name)
                    .when(speaker.recognized, |el| {
                        el.child(
                            div()
                                .id(ElementId::Name(format!("voice-mark-{number}").into()))
                                .role(Role::Image)
                                .aria_label("Recognized")
                                .child(Icon::new(IconName::Voice, c.text_secondary)),
                        )
                    })
                    .child(
                        div().ml_auto().child(
                            IconButton::new(
                                ElementId::Name(format!("hide-{number}").into()),
                                if hidden {
                                    IconName::SubsOff
                                } else {
                                    IconName::Subs
                                },
                                format!("Hide {label}"),
                            )
                            .quiet()
                            .pressed(hidden)
                            .title(format!(
                                "{} {label} on the video (H)",
                                if hidden { "Show" } else { "Hide" }
                            ))
                            .on_click(move |_, _, cx| {
                                change_speakers(
                                    &hide_model,
                                    &hide_state,
                                    SpeakerChange::Hide {
                                        speaker: number,
                                        hidden: !hidden,
                                    },
                                    None,
                                    cx,
                                )
                                .detach();
                            }),
                        ),
                    ),
            );
        if unfolded {
            let source = match speaker.source {
                VoiceTrack::Mic => "Mic",
                VoiceTrack::Discord => "Discord",
                VoiceTrack::Mix => "Mix",
            };
            head = head.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(20.0))
                    .text_color(c.text_secondary)
                    .type_style(font::CAPTION)
                    .child(data(
                        ElementId::Name(format!("spk-lines-{number}").into()),
                        format!(
                            "{} {}",
                            own.len(),
                            if own.len() == 1 { "line" } else { "lines" }
                        ),
                    ))
                    .child(data(
                        ElementId::Name(format!("spk-source-{number}").into()),
                        source,
                    )),
            );
        }
        let lanes = Rc::clone(&self.geometry);
        // The voice of an unfolded lane: the lowest 20 px, below the bars (`.spk-wave`).
        let wave = voice.map(|levels| {
            div()
                .id(ElementId::Name(format!("voice-{number}").into()))
                .debug_selector(move || format!("voice-{number}"))
                .role(Role::Image)
                .aria_label(SharedString::from(format!("Voice of {label}")))
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(VOICE_HEIGHT))
                .child(wave_canvas(levels, 0, false, c).size_full())
        });
        let bars = SubtitleBars {
            state: self.state.clone(),
            geometry: Rc::clone(&self.geometry),
            edits: edits.clone(),
            lines: lines.clone(),
            slots: HashMap::new(),
            selected,
            duration,
            speaker: Some((number, hidden)),
            unfolded,
        };
        let drop = self
            .geometry
            .moving
            .get()
            .filter(|(_, lane)| *lane == number)
            .and_then(|(index, _)| lines.get(index))
            .map(|line| {
                div()
                    .absolute()
                    .top(px(2.0))
                    .map(|el| {
                        if unfolded {
                            el.h(px(UNFOLDED_BAR))
                        } else {
                            el.bottom(px(2.0))
                        }
                    })
                    .left(relative(share(f64::from(line.start_ms), duration)))
                    .w(relative(share(
                        f64::from(line.end_ms - line.start_ms),
                        duration,
                    )))
                    .border(px(size::LINE_STRONG))
                    .border_dashed()
                    .border_color(c.text)
            });
        div()
            .id(ElementId::Name(format!("row-speaker-{number}").into()))
            .role(Role::Group)
            .aria_label(SharedString::from(format!("Speaker {number}: {label}")))
            .flex()
            .flex_none()
            .h(px(height))
            .when(target, |el| el.bg(c.surface_hover))
            .on_mouse_down(MouseButton::Right, {
                let state = self.state.clone();
                move |_, _, cx| {
                    choose_speaker(&state, number, cx);
                    state.update(cx, |state, cx| state.set_speaker_menu(true, cx));
                }
            })
            .child(head)
            .child(
                self.body(
                    ElementId::Name(format!("speaker-body-{number}").into()),
                    height,
                )
                .children(wave)
                .child(bars)
                .children(drop)
                .child(
                    canvas(
                        move |bounds, _, _| {
                            let mut list = lanes.lanes.borrow_mut();
                            list.retain(|(n, _)| *n != number);
                            list.push((number, bounds));
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                ),
            )
    }

    /// The video row: the filmstrip, and in the workspace the fold of the video and the sound
    /// lanes.
    fn video_row(
        &self,
        frames: Vec<Arc<RenderImage>>,
        workspace: bool,
        unfolded: bool,
        height: f32,
        tracks: usize,
        cx: &App,
    ) -> impl IntoElement {
        let c = theme(cx).colors;
        let (model, state) = (self.model.clone(), self.state.clone());
        let mut head = self.head(height, cx);
        if workspace {
            head = head.child(
                IconButton::new(
                    "fold-clip",
                    if unfolded {
                        IconName::Unfold
                    } else {
                        IconName::Fold
                    },
                    if unfolded {
                        "Fold video and sound"
                    } else {
                        "Unfold video and sound"
                    },
                )
                .quiet()
                .expanded(unfolded)
                .title(if unfolded {
                    "Fold the video and the sound lanes"
                } else {
                    "Unfold the video and the sound lanes"
                })
                .on_click(move |_, _, cx| {
                    let mut lanes = state.read(cx).lanes().clone();
                    lanes.clip_unfolded = !lanes.clip_unfolded;
                    set_layout(&model, &state, lanes, cx);
                }),
            );
        }
        head = head.child(Self::label("video-label", "Video", cx));
        if workspace && !unfolded {
            head = head.child(Self::head_data(
                "video-tracks",
                format!("{tracks} {}", if tracks == 1 { "track" } else { "tracks" }),
                cx,
            ));
        }
        let cells = (0..FRAMES).map(|index| {
            div()
                .relative()
                .flex_1()
                .h_full()
                .overflow_hidden()
                .border_r(px(size::LINE))
                .border_color(c.video_bg)
                .children(
                    frames
                        .get(index)
                        .cloned()
                        .map(|frame| img(frame).size_full().object_fit(ObjectFit::Cover)),
                )
        });
        div()
            .id("row-video")
            .when(workspace, |el| {
                el.role(Role::Group).aria_label("Video and sound")
            })
            .flex()
            .flex_none()
            .h(px(height))
            .child(head)
            .child(
                self.body("filmstrip", height)
                    .flex()
                    .overflow_hidden()
                    .bg(c.video_bg)
                    .children(cells)
                    .when(!frames.is_empty(), |el| el.child(picture_area())),
            )
    }

    /// A sound lane: the name, the peak level, the mute, the volume and the waveform.
    fn lane_row(&self, index: usize, lane: &LaneRow, cx: &App) -> impl IntoElement {
        let c = theme(cx).colors;
        let number = index + 1;
        let name = lane.name.clone();
        let state = self.state.clone();
        let gain_state = self.state.clone();
        let which = lane.lane;
        let muted = lane.muted;
        let peak = (!lane.muted)
            .then_some(lane.peak_db)
            .flatten()
            .map(|peak| peak + f64::from(lane.gain_db));
        let head = div()
            .flex()
            .flex_col()
            .justify_center()
            .flex_none()
            .w(px(size::LANE_HEAD_WIDTH))
            .h(px(size::LANE_HEIGHT))
            .px(px(size::SPACE_2))
            .border_r(px(size::LINE))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .bg(c.surface)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .h(px(20.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_color(if muted { c.text_secondary } else { c.text })
                            .type_style(font::CAPTION_STRONG)
                            .child(data(
                                ElementId::Name(format!("lane-name-{number}").into()),
                                name.to_uppercase(),
                            )),
                    )
                    .children(peak.map(|peak| {
                        let over = peak > 0.0;
                        let title: SharedString = if over {
                            "Peak level of the kept parts. Over 0 dB: the export limits it.".into()
                        } else {
                            "Peak level of the kept parts".into()
                        };
                        div()
                            .id(ElementId::Name(format!("lane-peak-{number}").into()))
                            .flex_none()
                            .type_style(font::CAPTION)
                            .whitespace_nowrap()
                            .text_color(c.text_secondary)
                            .when(over, |el| {
                                el.px(px(size::SPACE_1))
                                    .bg(c.inv)
                                    .text_color(c.on_inv)
                                    .font_weight(FontWeight::BOLD)
                            })
                            .tooltip(move |_, cx| tip_view(title.clone(), cx))
                            .child(data(
                                ElementId::Name(format!("lane-peak-text-{number}").into()),
                                db_text(peak),
                            ))
                    }))
                    .child(
                        IconButton::new(
                            ElementId::Name(format!("lane-mute-{number}").into()),
                            if muted {
                                IconName::Mute
                            } else {
                                IconName::Volume
                            },
                            format!("Mute {name}"),
                        )
                        .pressed(muted)
                        .title(format!("Mute {name} (Shift+{number})"))
                        .on_click(move |_, _, cx| {
                            state.update(cx, |state, cx| {
                                let next = state.edits().and_then(|edits| {
                                    set_lane(
                                        edits,
                                        which,
                                        GainPatch {
                                            gain_db: None,
                                            muted: Some(!muted),
                                        },
                                    )
                                });
                                state.commit(next, None, cx);
                            });
                        }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .h(px(20.0))
                    .child(GainSlider {
                        id: ElementId::Name(format!("lane-gain-{number}").into()),
                        aria: format!("{name} volume").into(),
                        value: lane.gain_db,
                        on_change: Rc::new(move |gain, _, cx| {
                            gain_state.update(cx, |state, cx| {
                                let next = state.edits().and_then(|edits| {
                                    set_lane(
                                        edits,
                                        which,
                                        GainPatch {
                                            gain_db: Some(f64::from(gain)),
                                            muted: None,
                                        },
                                    )
                                });
                                state.commit(next, Some(GAIN_KEYS[index.min(3)]), cx);
                            });
                        }),
                    })
                    .child(
                        div()
                            .flex_none()
                            .min_w(px(44.0))
                            .text_right()
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION)
                            .child(data(
                                ElementId::Name(format!("lane-gain-text-{number}").into()),
                                gain_text(lane.gain_db),
                            )),
                    ),
            );
        let wave = lane.levels.clone().map(|levels| {
            div()
                .id(ElementId::Name(format!("wave-{number}").into()))
                .role(Role::Image)
                .aria_label(SharedString::from(format!("{name} waveform")))
                .absolute()
                .size_full()
                .child(wave_canvas(levels, lane.gain_db, lane.muted, c).size_full())
        });
        div()
            .id(ElementId::Name(format!("lane-{number}").into()))
            .role(Role::Group)
            .aria_label(SharedString::from(format!("{name} track")))
            .flex()
            .flex_none()
            .h(px(size::LANE_HEIGHT))
            .child(head)
            .child(
                self.body(
                    ElementId::Name(format!("lane-wave-{number}").into()),
                    size::LANE_HEIGHT,
                )
                .border_b(px(size::LINE))
                .border_color(c.stroke)
                .bg(c.bg)
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(relative(0.5))
                        .h(px(size::LINE))
                        .bg(c.stroke),
                )
                .children(wave),
            )
    }

    /// The marks over the rows (`.tl-over`): the highlights, the dropped ranges, the kept parts,
    /// the selection with its handles and their times, the splits, the tags of the removed
    /// parts, the speed bands and the range of Quick cut.
    #[allow(clippy::too_many_arguments)]
    fn over(
        &self,
        edits: &ClipEdits,
        marks: &[fn8_types::highlight::HighlightMark],
        span: Span,
        lanes_shown: bool,
        quick_cut: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Span {
            duration,
            frame: _,
            top,
            video,
        } = span;
        let c = theme(cx).colors;
        let at = |ms: f64| relative(share(ms, duration));
        let width = |ms: f64| relative(share(ms, duration));
        let mut over = div()
            .id("over")
            .absolute()
            .top_0()
            .bottom(px(size::HANDLE_LABEL_ROOM))
            .left(px(size::LANE_HEAD_WIDTH + size::HANDLE_WIDTH))
            .right(px(size::HANDLE_WIDTH));
        for mark in marks {
            over = over.child(
                div()
                    .absolute()
                    .top(px(size::RULER_HEIGHT))
                    .h(px(top - size::RULER_HEIGHT + video))
                    .left(at(f64::from(mark.at_ms)))
                    .w(px(size::LINE))
                    .bg(c.handle)
                    .border_l(px(size::LINE))
                    .border_color(c.on_handle),
            );
        }
        // The ranges that the export drops: before the start, after the end, each removed part.
        let removed: Vec<_> = edits
            .parts
            .iter()
            .filter(|p| p.removed && p.end_ms > edits.start_ms && p.start_ms < edits.end_ms)
            .copied()
            .collect();
        let mut drops = vec![(0, edits.start_ms)];
        drops.extend(
            removed
                .iter()
                .map(|p| (p.start_ms.max(edits.start_ms), p.end_ms.min(edits.end_ms))),
        );
        drops.push((edits.end_ms, duration as u32));
        for (start, end) in drops.into_iter().filter(|(s, e)| e > s) {
            let mut drop = div()
                .absolute()
                .top(px(top))
                .bottom_0()
                .left(at(f64::from(start)))
                .w(width(f64::from(end - start)))
                .flex()
                .flex_col()
                .child(div().h(px(video)).bg(c.scrim));
            if lanes_shown {
                drop = drop.child(div().flex_1().bg(c.lane_dim));
            }
            over = over.child(drop);
        }
        for segment in edits.kept_segments() {
            over = over.child(
                div()
                    .absolute()
                    .top(px(top))
                    .h(px(video))
                    .left(at(f64::from(segment.start_ms)))
                    .w(width(f64::from(segment.end_ms - segment.start_ms)))
                    .border_t(px(size::LINE_STRONG))
                    .border_b(px(size::LINE_STRONG))
                    .border_color(c.handle),
            );
        }
        over = over.child(self.selection(edits, span, window, cx));
        for (index, split) in splits_of(edits).into_iter().enumerate() {
            over = over.child(self.split(index, split, duration, cx));
        }
        for part in &removed {
            let start = part.start_ms.max(edits.start_ms);
            let title: SharedString = format!(
                "Removed: {} to {}",
                clock(part.start_ms),
                clock(part.end_ms)
            )
            .into();
            over = over.child(
                div()
                    .id(ElementId::Name(format!("cut-tag-{}", part.start_ms).into()))
                    .absolute()
                    .top(px(top + size::SPACE_1))
                    .left(at(f64::from(start)))
                    .ml(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_1))
                    .h(px(18.0))
                    .px(px(size::SPACE_1))
                    .border(px(size::LINE))
                    .border_color(c.on_scrim)
                    .bg(c.scrim)
                    .text_color(c.on_scrim)
                    .type_style(font::CAPTION)
                    .whitespace_nowrap()
                    .tooltip(move |_, cx| tip_view(title.clone(), cx))
                    .child(Icon::new(IconName::Cross, c.on_scrim).size(10.0))
                    .child(data(
                        ElementId::Name(format!("cut-length-{}", part.start_ms).into()),
                        seconds(part.end_ms - part.start_ms),
                    )),
            );
        }
        for part in speed_parts(edits) {
            let start = part.start_ms.max(edits.start_ms);
            let end = part.end_ms.min(edits.end_ms);
            let output = f64::from(end - start) / part.speed.factor();
            let title: SharedString = format!(
                "{}: {} becomes {}",
                speed_text(part.speed),
                seconds(end - start),
                seconds(output.round() as u32)
            )
            .into();
            over = over.child(
                div()
                    .id(ElementId::Name(format!("speed-{start}").into()))
                    .absolute()
                    .top(px(top))
                    .h(px(16.0))
                    .left(at(f64::from(start)))
                    .w(width(f64::from(end - start)))
                    .px(px(size::SPACE_1))
                    .overflow_hidden()
                    .border_b(px(size::LINE))
                    .border_color(c.on_handle)
                    .bg(c.handle)
                    .text_color(c.on_handle)
                    .type_style(font::CAPTION_STRONG)
                    .whitespace_nowrap()
                    .tooltip(move |_, cx| tip_view(title.clone(), cx))
                    .child(data(
                        ElementId::Name(format!("speed-word-{start}").into()),
                        speed_text(part.speed),
                    )),
            );
        }
        // The whole-second ranges of Quick cut, where they differ from the kept parts
        // (`copySegments` of `Editor.svelte`: the cuts-only rule of the export edits).
        if quick_cut && for_export(edits).is_cuts_only() {
            let kept = edits.kept_segments();
            let ghosts = fn8_view::budget::snap_segments(&kept, &[], duration as u32);
            let range = |s: &fn8_types::edit::KeptSegment| (s.start_ms, s.end_ms);
            if !ghosts.iter().map(range).eq(kept.iter().map(range)) {
                for (start, end) in ghosts.iter().map(range) {
                    over = over.child(
                        div()
                            .id(ElementId::Name(format!("ghost-{start}").into()))
                            .absolute()
                            .bottom(px(-7.0))
                            .h(px(5.0))
                            .left(at(f64::from(start)))
                            .w(width(f64::from(end - start)))
                            .border_l(px(size::LINE))
                            .border_r(px(size::LINE))
                            .border_color(c.text)
                            .tooltip(|_, cx| tip_view("Quick cut uses this range".into(), cx))
                            .child(crate::kit::hatch::Hatch::new().absolute().size_full()),
                    );
                }
            }
        }
        over.into_any_element()
    }

    /// The selection from the start to the end of the export, with its 2 handles and their
    /// times below the last lane.
    fn selection(
        &self,
        edits: &ClipEdits,
        span: Span,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Span {
            duration,
            frame,
            top,
            video,
        } = span;
        let c = theme(cx).colors;
        let handle = |start: bool, window: &mut Window, cx: &mut App| {
            let id = ElementId::Name(if start { "handle-start" } else { "handle-end" }.into());
            let focus = use_focus(&id, window, cx);
            let ring = focus_ring(&focus, size::LINE, crate::kit::Look::Rest, window, cx);
            let value = if start { edits.start_ms } else { edits.end_ms };
            let geometry = Rc::clone(&self.geometry);
            let key_state = self.state.clone();
            let down_focus = focus.clone();
            div()
                .id(id.clone())
                .debug_selector(|| id.to_string())
                .role(Role::Slider)
                .aria_label(if start { "Clip start" } else { "Clip end" })
                .aria_numeric_value(f64::from(value) / 1000.0)
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(duration / 1000.0)
                .track_focus(&focus.tab_stop(true))
                .key_context(crate::kit::CONTROL)
                .absolute()
                .top_0()
                .when(start, |el| el.left(px(-size::HANDLE_WIDTH)))
                .when(!start, |el| el.right(px(-size::HANDLE_WIDTH)))
                .flex()
                .items_center()
                .justify_center()
                .w(px(size::HANDLE_WIDTH))
                .h(px(video))
                .border(px(size::LINE))
                .border_color(c.on_handle)
                .bg(c.handle)
                .cursor_ew_resize()
                .occlude()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    window.focus(&down_focus, cx);
                    geometry.grab(if start { Drag::Start } else { Drag::End }, window);
                })
                .on_key_down(move |event, _, cx| {
                    let now = f64::from(value);
                    let next = match key(event) {
                        Some(arrow @ ("left" | "right")) => {
                            let step = if arrow == "right" { 1.0 } else { -1.0 };
                            Some(if event.keystroke.modifiers.shift {
                                now + step * frame
                            } else if step > 0.0 {
                                ((now / 1000.0).floor() + 1.0) * 1000.0
                            } else {
                                ((now / 1000.0).ceil() - 1.0) * 1000.0
                            })
                        }
                        Some("home") => Some(0.0),
                        Some("end") => Some(duration),
                        _ => None,
                    };
                    let Some(next) = next else {
                        return;
                    };
                    cx.stop_propagation();
                    set_handle(&key_state, start, round_js(next), duration, cx);
                })
                .child(div().w(px(2.0)).h(px(16.0)).bg(c.on_handle))
                .children(ring)
        };
        let label = |start: bool| {
            div()
                .absolute()
                .top(relative(1.0))
                .mt(px(6.0))
                .when(start, |el| el.left(px(-size::HANDLE_WIDTH)))
                .when(!start, |el| el.right(px(-size::HANDLE_WIDTH)))
                .px(px(size::SPACE_1))
                .bg(c.inv)
                .text_color(c.on_inv)
                .type_style(font::CAPTION_STRONG)
                .whitespace_nowrap()
                .child(data(
                    if start { "label-start" } else { "label-end" },
                    clock(if start { edits.start_ms } else { edits.end_ms }),
                ))
        };
        let line = |start: bool| {
            div()
                .absolute()
                .top(px(video))
                .bottom_0()
                .w(px(size::LINE))
                .when(start, |el| el.left(px(-size::LINE)))
                .when(!start, |el| el.right(px(-size::LINE)))
                .bg(c.text)
        };
        let start_share = share(f64::from(edits.start_ms), duration);
        let end_share = share(duration - f64::from(edits.end_ms), duration);
        let handles = [
            handle(true, window, cx).into_any_element(),
            handle(false, window, cx).into_any_element(),
        ];
        div()
            .absolute()
            .top(px(top))
            .bottom_0()
            .left(relative(start_share))
            .right(relative(end_share))
            .child(line(true))
            .child(line(false))
            .child(label(true))
            .child(label(false))
            .children(handles)
    }

    /// The split at `at`: a press drags it, a click with no drag seeks to it; Enter, Space,
    /// Delete, Backspace, a double click and the cross remove it (WP-U2F: the whole pin takes
    /// the click).
    fn split(
        &self,
        index: usize,
        at: u32,
        duration: f64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        SplitPin {
            index,
            at,
            duration,
            state: self.state.clone(),
            geometry: Rc::clone(&self.geometry),
            rows: cx.entity_id(),
            colors: theme(cx).colors,
        }
    }
}

/// The keys of the undo steps of a drag of a lane volume.
const GAIN_KEYS: [&str; 4] = ["gain-0", "gain-1", "gain-2", "gain-3"];

/// The keys of the undo steps of a drag of a text bar (`text-time-<index>`): drags of 2 bars
/// are 2 steps.
const TEXT_TIME_KEYS: [&str; 8] = [
    "text-time-0",
    "text-time-1",
    "text-time-2",
    "text-time-3",
    "text-time-4",
    "text-time-5",
    "text-time-6",
    "text-time-7+",
];

/// The time axis of the rows and the heights of the marks over them: the top of the video row
/// and its height.
#[derive(Clone, Copy)]
struct Span {
    duration: f64,
    frame: f64,
    top: f32,
    video: f32,
}

/// Move a handle to `ms` (`setStart`, `setEnd`): the selection stays 1 s long or longer, and the
/// player shows the frame at the handle.
fn set_handle(state: &Entity<EditorState>, start: bool, ms: f64, duration: f64, cx: &mut App) {
    state.update(cx, |state, cx| {
        let Some(edits) = state.edits() else {
            return;
        };
        let (s, e) = (f64::from(edits.start_ms), f64::from(edits.end_ms));
        let (next, seek) = if start {
            let start = ms.min(e - MIN_LENGTH_MS).max(0.0);
            (set_handles(edits, start, e), start)
        } else {
            let end = ms.min(duration).max(s + MIN_LENGTH_MS);
            (set_handles(edits, s, end), end)
        };
        state.commit(next, Some("handles"), cx);
        state.seek(seek, cx);
    });
}

/// A click on a text bar (`ontext`): select the text item, and seek to it when the playhead is
/// outside it.
pub fn select_text(state: &Entity<EditorState>, index: usize, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.select(Selection::Text(index), cx);
        let Some(text) = state.edits().and_then(|edits| edits.texts.get(index)) else {
            return;
        };
        let (start, end) = (f64::from(text.start_ms), f64::from(text.end_ms));
        let at = state.playhead_ms(cx);
        if at < start || at >= end {
            state.seek(start, cx);
        }
    });
}

/// A double click or Enter on a bar (`onsubedit`): select the line and start its typing in the
/// tab `Subtitles`.
fn edit_line(state: &Entity<EditorState>, index: usize, cx: &mut App) {
    super::select_line(state, index, cx);
    super::type_line(state, cx);
}

/// A fold of a speaker lane (`onfold`): the speaker lane folds, or unfolds as the newest.
fn fold_speaker(model: &Entity<AppModel>, state: &Entity<EditorState>, number: u8, cx: &mut App) {
    let mut lanes = state.read(cx).lanes().clone();
    if let Some(at) = lanes.unfolded_speakers.iter().position(|n| *n == number) {
        lanes.unfolded_speakers.remove(at);
    } else {
        lanes.unfolded_speakers.push(number);
    }
    set_layout(model, state, lanes, cx);
}

/// A new layout of the workspace (`setLayout`): the lanes, stored in
/// `ui.subtitles_workspace` (spec section 22.4 rule 6), so the next clip opens with it.
pub fn set_layout(
    model: &Entity<AppModel>,
    state: &Entity<EditorState>,
    lanes: super::Lanes,
    cx: &mut App,
) {
    let stored = fn8_types::config::SubtitlesWorkspace {
        clip_lanes_unfolded: lanes.clip_unfolded,
        unfolded_speakers: lanes.unfolded_speakers.clone(),
    };
    state.update(cx, |state, cx| state.set_lanes(lanes, cx));
    model.update(cx, |model, cx| {
        model.update_config(|config| config.ui.subtitles_workspace = stored, cx);
    });
}

/// A split pin (`.split`).
#[derive(IntoElement)]
struct SplitPin {
    index: usize,
    at: u32,
    duration: f64,
    state: Entity<EditorState>,
    geometry: Rc<Geometry>,
    rows: gpui::EntityId,
    colors: crate::theme::Palette,
}

impl gpui::RenderOnce for SplitPin {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.colors;
        let id = ElementId::Name(format!("split-{}", self.index).into());
        let focus = use_focus(&id, window, cx);
        let ring = focus_ring(&focus, 0.0, crate::kit::Look::Rest, window, cx);
        let at = self.at;
        let (key_state, down_state, remove_state, delete_state) = (
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
        );
        let geometry = self.geometry;
        let down_focus = focus.clone();
        let title: SharedString =
            format!("Split at {}: drag to move, Del removes it", clock(at)).into();
        let join = move |state: &Entity<EditorState>, cx: &mut App| {
            state.update(cx, |state, cx| {
                let next = state.edits().and_then(|edits| join_split(edits, at));
                state.commit(next, None, cx);
            });
        };
        let hovered = geometry.hover.get() == Some(at)
            || geometry.hover_remove.get() == Some(at)
            || focus.is_focused(window);
        let hover = Rc::clone(&geometry);
        let hover_cross = Rc::clone(&geometry);
        let rows = self.rows;
        div()
            .id(id.clone())
            .debug_selector(|| format!("split-{}", self.index))
            .role(Role::Button)
            .aria_label(SharedString::from(format!("Remove split {}", clock(at))))
            .track_focus(&focus.tab_stop(true))
            .key_context(crate::kit::PRESS)
            .absolute()
            .top(px(size::RULER_HEIGHT - 6.0))
            .bottom_0()
            .left(relative(share(f64::from(at), self.duration)))
            .ml(px(-4.0))
            .w(px(9.0))
            .cursor_ew_resize()
            .occlude()
            .tooltip(move |_, cx| tip_view(title.clone(), cx))
            .on_hover(move |on, _, cx| {
                let now = hover.hover.get();
                let next = if *on {
                    Some(at)
                } else {
                    now.filter(|split| *split != at)
                };
                if next != now {
                    hover.hover.set(next);
                    cx.notify(rows);
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                move |event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&down_focus, cx);
                    if event.click_count >= 2 {
                        join(&down_state, cx);
                        return;
                    }
                    geometry.grab(
                        Drag::Split {
                            at,
                            x: f32::from(event.position.x),
                            moved: false,
                        },
                        window,
                    );
                },
            )
            // Del is a key of the screen (it deletes the clip): the focused pin takes the
            // action first, as its `onkeydown` stops it in `Timeline.svelte`.
            .on_action(move |_: &super::Delete, _, cx| join(&delete_state, cx))
            .on_key_down(move |event, _, cx| {
                if matches!(key(event), Some("enter" | "space" | "backspace")) {
                    cx.stop_propagation();
                    join(&key_state, cx);
                }
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(3.0))
                    .w(px(3.0))
                    .bg(c.bg),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(4.0))
                    .w(px(size::LINE))
                    .bg(c.text),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(1.0))
                    .w(px(7.0))
                    .h(px(2.0))
                    .bg(c.text),
            )
            .when(hovered, |el| {
                el.child(
                    div()
                        .id(ElementId::Name(
                            format!("split-remove-{}", self.index).into(),
                        ))
                        .debug_selector(|| format!("split-remove-{}", self.index))
                        .absolute()
                        .top(px(-9.0))
                        .left(px(-3.0))
                        .size(px(15.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .border_1()
                        .border_color(c.on_handle)
                        .bg(c.handle)
                        .cursor_pointer()
                        .on_hover(move |on, _, cx| {
                            let now = hover_cross.hover_remove.get();
                            let next = if *on {
                                Some(at)
                            } else {
                                now.filter(|split| *split != at)
                            };
                            if next != now {
                                hover_cross.hover_remove.set(next);
                                cx.notify(rows);
                            }
                        })
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            join(&remove_state, cx);
                        })
                        .child(Icon::new(IconName::Cross, c.on_handle).size(10.0)),
                )
            })
            .children(ring)
    }
}

/// The bars of the subtitle lines of a lane.
#[derive(IntoElement)]
struct SubtitleBars {
    state: Entity<EditorState>,
    geometry: Rc<Geometry>,
    edits: ClipEdits,
    lines: Vec<fn8_types::edit::SubtitleLine>,
    slots: HashMap<usize, fn8_types::edit::Slot>,
    selected: Option<usize>,
    duration: f64,
    /// The speaker of a speaker lane and its hidden state; `None`: the one subtitle lane.
    speaker: Option<(u8, bool)>,
    /// The speaker lane is unfolded: the bars keep their height at the top.
    unfolded: bool,
}

impl gpui::RenderOnce for SubtitleBars {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (state, geometry) = (&self.state, &self.geometry);
        let own: Vec<usize> = self
            .lines
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                self.speaker
                    .is_none_or(|(number, _)| line.speaker == number)
            })
            .map(|(index, _)| index)
            .collect();
        let focus_bar = if own.contains(&self.selected.unwrap_or(usize::MAX)) {
            self.selected
        } else {
            own.first().copied()
        };
        let mut bars = Vec::with_capacity(own.len() + 2);
        for index in &own {
            let line = &self.lines[*index];
            let hidden = self.speaker.is_some_and(|(_, hidden)| hidden);
            let off = hidden || self.edits.track_muted(line.track);
            let unsure = self.speaker.is_some() && line.unsure.is_some() && !off;
            let tab_stop = self.speaker.is_none() || focus_bar == Some(*index);
            let bar = line_bar(
                state,
                geometry,
                *index,
                line,
                off,
                unsure,
                self.slots.get(index).copied(),
                self.selected == Some(*index),
                tab_stop,
                self.speaker.is_some(),
                self.unfolded,
                self.duration,
                window,
                cx,
            );
            bars.push(bar.into_any_element());
        }
        if let Some(selected) = self.selected
            && own.contains(&selected)
            && geometry
                .moving
                .get()
                .is_none_or(|(index, _)| index != selected)
        {
            let ends = line_ends(
                state,
                geometry,
                selected,
                &self.edits,
                self.unfolded,
                self.duration,
                window,
                cx,
            );
            bars.extend(ends);
        }
        div().absolute().size_full().children(bars)
    }
}

/// The waveform of a lane (`.wave`): for each column a step of the peak level in the color of
/// a control border and of the average level (RMS) in the text color; a muted lane has only
/// the outline of the peak. The edge is 0 dB, the center [`WAVE_FLOOR_DB`] or less.
fn wave_canvas(
    levels: Vec<(f32, f32)>,
    gain_db: i8,
    muted: bool,
    c: crate::theme::Palette,
) -> gpui::Canvas<()> {
    let gain = f32::from(gain_db);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            if levels.is_empty() {
                return;
            }
            let height = f32::from(bounds.size.height);
            let center = bounds.origin.y + px(height / 2.0);
            let column = bounds.size.width / levels.len() as f32;
            let half = |db: f32| {
                (((f64::from(db) - WAVE_FLOOR_DB) / -WAVE_FLOOR_DB).clamp(0.0, 1.0) * 0.48) as f32
                    * height
            };
            for (index, (peak, rms)) in levels.iter().enumerate() {
                let x = bounds.origin.x + column * index as f32;
                let peak = half(*peak + gain);
                if muted {
                    for y in [center - px(peak), center + px(peak) - px(size::LINE)] {
                        window.paint_quad(fill(
                            Bounds::new(point(x, y), size(column, px(size::LINE))),
                            c.stroke_control,
                        ));
                    }
                    continue;
                }
                if peak > 0.0 {
                    window.paint_quad(fill(
                        Bounds::new(point(x, center - px(peak)), size(column, px(2.0 * peak))),
                        c.stroke_control,
                    ));
                }
                let rms = half(*rms + gain);
                if rms > 0.0 {
                    window.paint_quad(fill(
                        Bounds::new(point(x, center - px(rms)), size(column, px(2.0 * rms))),
                        c.text,
                    ));
                }
            }
        },
    )
}

// ---------- The volume of a lane ----------

/// A change callback of a lane volume.
type OnGain = Rc<dyn Fn(i8, &mut Window, &mut App)>;

/// The volume of a sound lane (`GainSlider.svelte`, spec section 6.13 rule 3): -24 to +12 dB in
/// steps of 1 dB, a mark at 0 dB. A double click sets 0 dB; Left and Right (Up and Down) change
/// it by 1 dB, Page Up and Page Down by 6, Home and End go to the ends.
///
/// CCR 6: the kit has no slider with a range in dB, a mark at 0 and a double click; this is the
/// local control until the kit has one.
#[derive(IntoElement)]
struct GainSlider {
    id: ElementId,
    aria: SharedString,
    value: i8,
    on_change: OnGain,
}

/// The value of a key on a lane volume, or `None`.
fn gain_key(key: &str, value: i8) -> Option<i8> {
    use fn8_types::edit::{GAIN_DB_MAX, GAIN_DB_MIN};
    let next = match key {
        "right" | "up" => i32::from(value) + 1,
        "left" | "down" => i32::from(value) - 1,
        "pageup" => i32::from(value) + 6,
        "pagedown" => i32::from(value) - 6,
        "home" => i32::from(GAIN_DB_MIN),
        "end" => i32::from(GAIN_DB_MAX),
        _ => return None,
    };
    Some(next.clamp(i32::from(GAIN_DB_MIN), i32::from(GAIN_DB_MAX)) as i8)
}

impl gpui::RenderOnce for GainSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        use fn8_types::edit::{GAIN_DB_MAX, GAIN_DB_MIN};
        let c = theme(cx).colors;
        let focus = use_focus(&self.id, window, cx);
        let ring = focus_ring(&focus, 0.0, crate::kit::Look::Rest, window, cx);
        let range = f32::from(GAIN_DB_MAX - GAIN_DB_MIN);
        let at = |db: i8| relative(f32::from(db - GAIN_DB_MIN) / range);
        let value = self.value;
        let grabbed = window
            .use_keyed_state(child_id(&self.id, "grab"), cx, |_, _| {
                Rc::new(Cell::new(false))
            })
            .read(cx)
            .clone();
        let (key_change, pointer_change) = (Rc::clone(&self.on_change), Rc::clone(&self.on_change));
        let down_focus = focus.clone();
        div()
            .id(self.id.clone())
            .debug_selector(|| self.id.to_string())
            .role(Role::Slider)
            .aria_label(self.aria.clone())
            .aria_numeric_value(f64::from(value))
            .aria_min_numeric_value(f64::from(GAIN_DB_MIN))
            .aria_max_numeric_value(f64::from(GAIN_DB_MAX))
            .track_focus(&focus.tab_stop(true))
            .key_context(crate::kit::CONTROL)
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(20.0))
            .cursor_pointer()
            .on_key_down(move |event, window, cx| {
                if let Some(next) = key(event).and_then(|k| gain_key(k, value)) {
                    cx.stop_propagation();
                    key_change(next, window, cx);
                }
            })
            .child(
                canvas(
                    |bounds, window, _| {
                        (bounds, window.insert_hitbox(bounds, HitboxBehavior::Normal))
                    },
                    move |_, (bounds, hitbox), window, _| {
                        let set = {
                            let change = Rc::clone(&pointer_change);
                            move |x: Pixels, window: &mut Window, cx: &mut App| {
                                let width = f32::from(bounds.size.width).max(1.0);
                                let part = (f32::from(x - bounds.origin.x) / width).clamp(0.0, 1.0);
                                let db = (f32::from(GAIN_DB_MIN) + part * range).round() as i8;
                                if db != value {
                                    change(db, window, cx);
                                }
                            }
                        };
                        let set = Rc::new(set);
                        let (down_set, move_set) = (Rc::clone(&set), Rc::clone(&set));
                        let (down_grab, move_grab, up_grab) = (
                            Rc::clone(&grabbed),
                            Rc::clone(&grabbed),
                            Rc::clone(&grabbed),
                        );
                        let double = Rc::clone(&pointer_change);
                        let focus = down_focus.clone();
                        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble
                                || event.button != MouseButton::Left
                                || !hitbox.is_hovered(window)
                            {
                                return;
                            }
                            window.focus(&focus, cx);
                            if event.click_count >= 2 {
                                double(0, window, cx);
                                return;
                            }
                            down_grab.set(true);
                            window.capture_pointer(hitbox.id);
                            down_set(event.position.x, window, cx);
                        });
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble && move_grab.get() {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    move_set(event.position.x, window, cx);
                                } else {
                                    move_grab.set(false);
                                    window.release_pointer();
                                }
                            }
                        });
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _| {
                            if phase == DispatchPhase::Bubble
                                && event.button == MouseButton::Left
                                && up_grab.get()
                            {
                                up_grab.set(false);
                                window.release_pointer();
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(8.0))
                    .h(px(4.0))
                    .border(px(size::LINE))
                    .border_color(c.stroke_control)
                    .bg(c.sunken),
            )
            .child(
                div()
                    .absolute()
                    .top(px(4.0))
                    .left(at(0))
                    .w(px(size::LINE))
                    .h(px(12.0))
                    .bg(c.stroke_control),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(8.0))
                    .h(px(4.0))
                    .w(at(value))
                    .bg(c.text),
            )
            .child(
                div()
                    .absolute()
                    .left(at(value))
                    .ml(px(-4.0))
                    .top(px(4.0))
                    .w(px(8.0))
                    .h(px(12.0))
                    .border(px(size::LINE))
                    .border_color(c.bg)
                    .bg(c.text),
            )
            .children(ring)
    }
}

/// The crop frame of `edits` on the picture, as parts of the picture width.
pub fn frame_of(edits: &ClipEdits, width: u32, height: u32) -> Option<fn8_view::edits::CropFrame> {
    edits.crop_9x16.map(|crop| crop_frame(crop, width, height))
}

/// The text item that the picture shows (`shownText`): the selected one, else the one at the
/// playhead.
pub fn shown_text(edits: &ClipEdits, selection: Selection, playhead: f64) -> Option<usize> {
    match selection {
        Selection::Text(index) if index < edits.texts.len() => Some(index),
        _ => text_index_at(edits, playhead),
    }
}
