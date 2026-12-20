//! Settings > Clip (`Settings.svelte`, `current === "Clip"`): Length, Limit, Resolution with
//! the output format, `Low quality`, Profile, Auto copy, and the group Advanced (Size, Floor,
//! Max FPS, Audio bitrate, Speed, GPU, Encoder), then `Buffer restarts`. The save key is in
//! the section Save.
//!
//! The output format of the recorder comes from the size budget of the backend
//! (`AppState::predict_export`) for the length, the size rule, the resolution and the profile
//! of the config, with the picture that fn8 records now ([`recorded`]). The section Save reads
//! the same prediction for the memory of the long key ([`predict`]).

use fn8_types::budget::{MAX_BITS_PER_PIXEL, Resolution, min_bits_per_pixel};
use fn8_types::config::{
    Config, EncodeProfile, EncoderSpeed, MAX_FPS, NORMAL_MAX_LIMIT_BYTES, SizeMode, SizeRule,
};
use fn8_types::events::RecorderState;
use fn8_types::ipc::Status;
use fn8_ui::types::{ExportPrediction, ExportPredictionRequest, ExportTarget, GpuInfo};
use fn8_view::budget::has_av1;
use fn8_view::format::{clip_length, format as output_format, limit_mb, mbps};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Global, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Task, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{RowHelp, Section, row, row_with};
use crate::kit::number::{NumberField, NumberFieldEvent, NumberSpec};
use crate::kit::{
    Help, InfoBar, Mark, MarkKind, MenuButton, MenuItem, Segment, Segmented, Select, Slider,
    StyleExt as _, Switch, data, text,
};
use crate::model::{AppModel, PartKind};
use crate::shell::AppView;
use crate::theme::{font, size, theme};

/// The profiles (WP-E1): the value, the label and the tooltip of each segment.
pub const PROFILES: [(EncodeProfile, &str, &str); 3] = [
    (
        EncodeProfile::Fluid,
        "Fluid",
        "AV1 at 60 fps, and long clips get a smaller picture.",
    ),
    (
        EncodeProfile::Sharp,
        "Sharp",
        "AV1 with the largest picture, and long clips drop to 30 fps.",
    ),
    (
        EncodeProfile::Classic,
        "Classic",
        "H.264 plays on every phone and PC.",
    ),
];
/// The rows of `Resolution` (spec section 15.5).
pub const RESOLUTIONS: [(Resolution, &str); 5] = [
    (Resolution::Auto, "Auto"),
    (Resolution::P720, "720p"),
    (Resolution::P1080, "1080p"),
    (Resolution::P1440, "1440p"),
    (Resolution::P2160, "4K"),
];
/// The choices of `Length` in seconds.
pub const LENGTHS: [u32; 9] = [15, 30, 45, 60, 90, 120, 180, 240, 300];
/// The choices of `Max FPS` with Advanced on.
pub const FRAME_RATES: [u32; 5] = [30, 60, 120, 144, 240];
/// The choices of `Audio bitrate` in kbps.
pub const AUDIO_BITRATES: [u32; 6] = [96, 128, 160, 192, 256, 320];
/// The limits in MB with Advanced off.
pub const LIMITS: [u64; 2] = [20, 50];
/// The limits in MB with Advanced on.
pub const LIMITS_ADVANCED: [u64; 5] = [20, 50, 100, 500, 1000];
/// The highest custom limit in MB with Advanced off.
pub const MAX_LIMIT_MB: u64 = NORMAL_MAX_LIMIT_BYTES / 1_000_000;
/// The highest custom limit in MB with Advanced on.
pub const MAX_LIMIT_MB_ADVANCED: u64 = 10_000;
/// The error of the recorder on a graphics card with no video encoder.
pub const NO_ENCODER: &str = "No video encoder on this GPU";

/// The help of the row Length.
pub const TIP_LENGTH: &str = "fn8 keeps this much of the game in memory.";
/// The help of `No AV1`.
pub const TIP_NO_AV1: &str = "This graphics card has no AV1 encoder, so fn8 uses H.264.";
/// The help of the row Auto copy.
pub const TIP_AUTO_COPY: &str = "After each save, press Ctrl+V in Discord.";
/// The help of the group Advanced.
pub const TIP_ADVANCED: &str =
    "Advanced adds larger limits, bitrate and quality modes, the encoder speed and the GPU choice.";
/// The help of the row Floor while Size is Quality.
pub const TIP_FLOOR_QUALITY: &str = "Quality has no bitrate, so the floor does not apply.";
/// The help of the row Floor.
pub const TIP_FLOOR: &str =
    "The lowest quality in bits per pixel before fn8 uses a smaller picture or 30 fps.";
/// The help of the row Max FPS of the group Advanced.
pub const TIP_MAX_FPS: &str =
    "The highest frame rate of a clip, and a higher rate needs more bits for the same picture.";
/// The help of the row Audio bitrate.
pub const TIP_AUDIO_BITRATE: &str = "A higher value leaves less of the size limit for the picture.";
/// The help of the row Speed.
pub const TIP_SPEED: &str =
    "Fast uses the least of the graphics card, and Slow gives the best picture for each bit.";
/// The help of the row GPU when the saved card is not in the PC.
pub const TIP_GPU_MISSING: &str = "This graphics card is not connected, so fn8 uses Auto.";
/// The help of the row GPU.
pub const TIP_GPU: &str =
    "Auto uses the graphics card that shows the game, so no frame moves between cards.";
/// The help of the row Encoder.
pub const TIP_ENCODER: &str = "The encoder that the recorder uses now.";
/// The help of the row Encoder on a card with no video encoder.
pub const TIP_NO_ENCODER: &str =
    "This graphics card has no video encoder, so select a different GPU.";
/// The help of `Buffer restarts`.
pub const TIP_RESTARTS: &str = "The buffer starts again with the new settings.";

/// A choice of the segmented control `Limit`: a limit in MB, or `Custom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LimitChoice {
    Mb(u64),
    Custom,
}

/// A choice of `Floor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FloorMode {
    Auto,
    Custom,
}

/// The picture that fn8 records now (spec section 15.3 rule 4): a fixed height above the
/// picture of the game gives the size of the encoder line of the recorder while it records,
/// else the main screen (`screen` in device pixels).
pub fn recorded(config: &Config, status: Option<&Status>, screen: (u32, u32)) -> (u32, u32) {
    let Some(fixed) = config.clip.resolution.height() else {
        return screen;
    };
    let Some(status) = status else {
        return screen;
    };
    let recording = matches!(
        status.state,
        RecorderState::Buffering | RecorderState::Saving
    );
    match encoder_size(&status.encoder) {
        Some((width, height)) if recording && height < fixed.min(screen.1) => (width, height),
        _ => screen,
    }
}

/// The first `<width>x<height> ` of an encoder line (`/(\d+)x(\d+) /`).
fn encoder_size(line: &str) -> Option<(u32, u32)> {
    // Each word with a space after it: the last word has none.
    let (words, _) = line.rsplit_once(' ')?;
    words.split(' ').find_map(|word| {
        let (width, height) = word.split_once('x')?;
        let width = width.trim_start_matches(|c: char| !c.is_ascii_digit());
        Some((width.parse().ok()?, height.parse().ok()?))
    })
}

/// The size of the main screen in device pixels (`screen.width * devicePixelRatio`).
pub fn screen_size(window: &Window, cx: &App) -> (u32, u32) {
    let scale = window.scale_factor();
    window
        .display(cx)
        .map(|display| {
            let size = display.bounds().size;
            (
                (f32::from(size.width) * scale).round() as u32,
                (f32::from(size.height) * scale).round() as u32,
            )
        })
        .unwrap_or((1920, 1080))
}

/// The request of the output format of the recorder (`predictExport` of `Settings.svelte`):
/// the size rule, the resolution and the length of the config, on the picture `source`.
pub fn prediction_request(config: &Config, source: (u32, u32)) -> ExportPredictionRequest {
    let encode = config.clip_encode();
    let seconds = config.clip.seconds;
    let max_height = config.clip.resolution.height();
    let target = match encode.size {
        SizeRule::Limit(limit_bytes) => ExportTarget::Custom {
            limit_bytes,
            max_height,
            max_fps: None,
        },
        SizeRule::Bitrate(video_bitrate) => ExportTarget::Bitrate {
            video_bitrate,
            max_height,
            max_fps: None,
        },
        SizeRule::Quality(quality) => ExportTarget::Quality {
            quality,
            max_height,
            max_fps: None,
        },
    };
    ExportPredictionRequest {
        source_width: source.0,
        source_height: source.1,
        source_fps: encode.rule.max_fps,
        source_bytes: 1_000_000_000_000,
        source_duration_ms: seconds * 1000,
        edits: fn8_view::edits::new_edits(seconds * 1000, &[]),
        keyframe_copy: false,
        target,
        audio_bitrate: encode.audio_bitrate,
    }
}

// CCR 3: the tests cannot reach `ClipSection`; they read this count through `SaveSection`.
/// The count of the predictions that Clip and Save started in this app: a hidden section starts
/// none ([`super::SaveSection::predictions`]).
#[derive(Default)]
struct Predictions(u64);

impl Global for Predictions {}

/// The count of the predictions that Clip and Save started in this app.
pub fn predictions(cx: &App) -> u64 {
    cx.try_global::<Predictions>().map_or(0, |count| count.0)
}

/// The prediction of `request` on the background executor; `None` when it fails.
pub fn predict(
    model: &Entity<AppModel>,
    request: ExportPredictionRequest,
    cx: &mut App,
) -> Task<Option<ExportPrediction>> {
    cx.default_global::<Predictions>().0 += 1;
    // The backend reads the profile and the encode settings from the config file: the newest
    // config of the window is written first, or a change of `Profile` predicts for the old one.
    let flush = model.read(cx).config_flush();
    model.read(cx).call(cx, move |app| {
        flush.flush(app);
        app.predict_export(&request).ok()
    })
}

/// What a prediction depends on ([`Asked`]) for the config and the status of now.
pub fn asked(config: &Config, status: Option<&Status>, screen: (u32, u32)) -> Asked {
    let request = prediction_request(config, recorded(config, status, screen));
    // A new profile or a new AV1 report predicts again (the backend reads them itself).
    let encoder = status.map(|s| s.encoder.clone()).unwrap_or_default();
    (request, config.clip.profile, encoder)
}

/// The values of the status that the section Clip shows: the state, the encoder line and the
/// error (`Encoder`, `No AV1`, the output format). Another change draws nothing.
type ClipStatus = Option<(RecorderState, String, Option<String>)>;

fn clip_status(status: Option<&Status>) -> ClipStatus {
    status.map(|s| (s.state, s.encoder.clone(), s.error.clone()))
}

/// The status of the recorder, `None` while it is not read or the recorder does not run.
pub fn status_of(model: &Entity<AppModel>, cx: &App) -> Option<Status> {
    model.read(cx).status(cx).flatten().cloned()
}

/// The quality floor of the codec of the profile, in bits per pixel.
fn codec_floor(config: &Config, status: Option<&Status>) -> f64 {
    min_bits_per_pixel(config.clip.profile.encoding(has_av1(status)).codec)
}

/// The tip of `Limit`.
fn limit_tip(config: &Config) -> String {
    let mode = if config.advanced.enabled {
        config.advanced.size_mode
    } else {
        SizeMode::Limit
    };
    match mode {
        SizeMode::Bitrate | SizeMode::Quality => format!(
            "Size is {}, so a clip has no size limit and can be too large for Discord.",
            if mode == SizeMode::Bitrate {
                "Bitrate"
            } else {
                "Quality"
            }
        ),
        SizeMode::Limit if config.advanced.enabled => {
            "Each new clip fits this limit, but fn8 uses no more than 0.2 bits per pixel.".into()
        }
        SizeMode::Limit => {
            "Discord free is 20 MB and Nitro Basic is 50 MB, and each new clip fits this limit."
                .into()
        }
    }
}

/// The tip of `Low quality`: the limit that a fixed size needs (spec section 15.3 rule 7),
/// else the advice of version 2.
fn low_quality_tip(config: &Config, status: Option<&Status>, output: &ExportPrediction) -> String {
    let encode = config.clip_encode();
    let seconds = config.clip.seconds;
    let fixed = RESOLUTIONS
        .iter()
        .find(|(value, _)| *value == config.clip.resolution && *value != Resolution::Auto);
    match (encode.size, fixed) {
        (SizeRule::Bitrate(bps), _) => format!(
            "{} Mbps is low for this picture, so use a smaller resolution or a higher bitrate.",
            mbps(u64::from(bps))
        ),
        (size, None) | (size @ SizeRule::Quality(_), _) => {
            let bytes = match size {
                SizeRule::Limit(bytes) => bytes,
                _ => 0,
            };
            format!(
                "{} is long for {} MB, so use a shorter length or a higher limit.",
                clip_length(seconds),
                limit_mb(bytes)
            )
        }
        (SizeRule::Limit(_), Some((_, label))) => {
            let floor = encode
                .rule
                .min_bits_per_pixel
                .unwrap_or_else(|| codec_floor(config, status));
            let out = output.output;
            let bits = floor * f64::from(out.width) * f64::from(out.height) * f64::from(out.fps)
                + f64::from(encode.audio_bitrate);
            let need_mb = (bits * f64::from(seconds) / 8.0 / 0.95 / 1_000_000.0).ceil();
            format!(
                "{label} needs {need_mb} MB for {}, so use Auto or a higher limit.",
                clip_length(seconds)
            )
        }
    }
}

/// The tip of `Profile`: the bitrate and the memory of the buffer now.
fn profile_tip(config: &Config, output: Option<&ExportPrediction>) -> String {
    let Some(output) = output else {
        return "How fn8 encodes each clip.".into();
    };
    if let SizeRule::Quality(_) = config.clip_encode().size {
        let out = output.output;
        let most = (2.0
            * MAX_BITS_PER_PIXEL
            * f64::from(out.width)
            * f64::from(out.height)
            * f64::from(out.fps)
            * f64::from(config.clip.seconds)
            / 8.0
            / 1_000_000.0)
            .round();
        return format!("How fn8 encodes each clip, now with {most} MB of memory at most.");
    }
    match output.video_bitrate {
        None => "How fn8 encodes each clip.".into(),
        Some(bitrate) => format!(
            "How fn8 encodes each clip, now at video {} Mbps and {} MB of memory.",
            mbps(u64::from(bitrate)),
            (output.predicted_bytes as f64 / 1_000_000.0).round()
        ),
    }
}

/// The tip of `Size`.
fn size_tip(config: &Config, output: Option<&ExportPrediction>) -> String {
    match (config.advanced.size_mode, output) {
        (SizeMode::Bitrate, Some(output)) => format!(
            "Each clip of {} is {:.1} MB at this bitrate, and fn8 keeps that much in memory.",
            clip_length(config.clip.seconds),
            output.predicted_bytes as f64 / 1_000_000.0
        ),
        (SizeMode::Quality, _) => {
            "100 is the best picture, and the size of a clip depends on the game.".into()
        }
        _ => "Limit fits each clip to a size, Bitrate sets the video bitrate, and Quality keeps one picture quality."
            .into(),
    }
}

/// The row `Encoder` (spec section 15.6): the text, its mark, its tip and whether it is dim.
fn encoder_view(status: Option<&Status>) -> (String, Option<MarkKind>, &'static str, bool) {
    match status {
        Some(status) if status.state == RecorderState::Error => {
            let tip = if status.error.as_deref() == Some(NO_ENCODER) {
                TIP_NO_ENCODER
            } else {
                TIP_ENCODER
            };
            (
                status.error.clone().unwrap_or_else(|| "Error".into()),
                Some(MarkKind::Fail),
                tip,
                false,
            )
        }
        None => ("Off".into(), None, TIP_ENCODER, true),
        Some(status) if status.encoder.is_empty() => ("Off".into(), None, TIP_ENCODER, true),
        Some(status) if status.encoder.contains(fn8_types::budget::NO_AV1_MARK) => (
            status.encoder.clone(),
            Some(MarkKind::Warning),
            TIP_NO_AV1,
            false,
        ),
        Some(status) => (status.encoder.clone(), None, TIP_ENCODER, false),
    }
}

/// The section Clip.
pub struct ClipSection {
    model: Entity<AppModel>,
    /// The user selected `Custom` in `Limit`: the field shows also for 20 MB or 50 MB. A leave
    /// of Settings clears it (`customLimit` lives in `Settings.svelte`).
    custom_limit: bool,
    /// The graphics cards of the row GPU. `None`: not read yet, or the list failed.
    gpus: Option<Vec<GpuInfo>>,
    /// The output format of the recorder for the config. `None`: not read yet, or it failed.
    output: Option<ExportPrediction>,
    /// The request of [`Self::output`]: an equal request asks no new prediction.
    asked: Option<Asked>,
    /// The size of the main screen in device pixels.
    screen: (u32, u32),
    shown: bool,
    /// The values of the status that the section draws now.
    shown_status: ClipStatus,
    /// Advanced was on at the last change of the config.
    advanced: bool,
    limit: Entity<NumberField>,
    bitrate: Entity<NumberField>,
    floor: Entity<NumberField>,
    _subscriptions: Vec<Subscription>,
}

/// The highest custom limit in MB: 50, or 10,000 with Advanced.
fn limit_max(advanced: bool) -> f64 {
    if advanced {
        MAX_LIMIT_MB_ADVANCED as f64
    } else {
        MAX_LIMIT_MB as f64
    }
}

/// What a prediction depends on: the request, and the profile and the encoder line that the
/// backend reads itself.
pub type Asked = (ExportPredictionRequest, EncodeProfile, String);

impl ClipSection {
    /// The spec of the field `Limit in MB`: whole MB from 1 to 50, or to 10,000 with Advanced.
    fn limit_spec(advanced: bool) -> NumberSpec {
        NumberSpec::new("Limit in MB", "MB")
            .range(1.0, Some(limit_max(advanced)))
            .fallback(25.0)
    }

    /// The spec of the field `Floor in bits per pixel`.
    fn floor_spec(codec_floor: f64) -> NumberSpec {
        NumberSpec::new("Floor in bits per pixel", "bpp")
            .range(0.005, Some(MAX_BITS_PER_PIXEL))
            .step(0.005, 3)
            .fallback(codec_floor)
            .wide()
    }

    /// The fields follow the config and the status.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return;
        };
        let status = status_of(&self.model, cx);
        let advanced = config.advanced.enabled;
        let limit_max = limit_max(advanced);
        self.limit.update(cx, |field, cx| {
            field.set_spec(Self::limit_spec(advanced), cx);
            field.set_value(
                (config.clip.limit_bytes as f64 / 1_000_000.0).min(limit_max),
                cx,
            );
        });
        self.bitrate.update(cx, |field, cx| {
            field.set_value(f64::from(config.advanced.video_bitrate) / 1_000_000.0, cx);
        });
        let floor = codec_floor(&config, status.as_ref());
        let quality = config.advanced.size_mode == SizeMode::Quality;
        self.floor.update(cx, |field, cx| {
            field.set_spec(Self::floor_spec(floor), cx);
            if let Some(value) = config.advanced.min_bits_per_pixel {
                field.set_value(value, cx);
            }
            field.set_disabled(quality, window, cx);
        });
        self.predict(&config, status.as_ref(), cx);
    }

    /// Ask for the output format again when its request changed.
    fn predict(&mut self, config: &Config, status: Option<&Status>, cx: &mut Context<Self>) {
        let asked = asked(config, status, self.screen);
        if self.asked.as_ref() == Some(&asked) && self.output.is_some() {
            return;
        }
        self.asked = Some(asked.clone());
        let task = predict(&self.model, asked.0.clone(), cx);
        cx.spawn(async move |this, cx| {
            let output = task.await;
            this.update(cx, |this, cx| {
                if this.asked.as_ref() == Some(&asked) && this.output != output {
                    this.output = output;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Read the graphics cards: each time the section shows with Advanced on.
    fn read_gpus(&mut self, cx: &mut Context<Self>) {
        let advanced = self
            .model
            .read(cx)
            .config(cx)
            .is_some_and(|c| c.advanced.enabled);
        if !self.shown || !advanced {
            return;
        }
        let task = self.model.read(cx).call(cx, |app| app.list_gpus());
        cx.spawn(async move |this, cx| {
            let gpus = task.await.ok();
            this.update(cx, |this, cx| {
                if this.gpus != gpus {
                    this.gpus = gpus;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn write(&self, cx: &mut App, change: impl FnOnce(&mut Config) + 'static) {
        restarting(&self.model, cx, change);
    }
}

/// Write `change` with a restart of the buffer.
fn restarting(model: &Entity<AppModel>, cx: &mut App, change: impl FnOnce(&mut Config)) {
    model.update(cx, |model, cx| model.update_config_restarting(change, cx));
}

impl Section for ClipSection {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = model.read(cx).config(cx).cloned().unwrap_or_default();
        let status = status_of(&model, cx);
        let advanced = config.advanced.enabled;
        let limit_value = (config.clip.limit_bytes as f64 / 1_000_000.0).min(limit_max(advanced));
        let limit =
            cx.new(|cx| NumberField::new(Self::limit_spec(advanced), limit_value, window, cx));
        let bitrate = cx.new(|cx| {
            NumberField::new(
                NumberSpec::new("Bitrate in Mbps", "Mbps")
                    .range(1.0, Some(200.0))
                    .fallback(20.0),
                f64::from(config.advanced.video_bitrate) / 1_000_000.0,
                window,
                cx,
            )
        });
        let floor_value = codec_floor(&config, status.as_ref());
        let floor = cx.new(|cx| {
            NumberField::new(
                Self::floor_spec(floor_value),
                config.advanced.min_bits_per_pixel.unwrap_or(floor_value),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            // A kept section that does not show follows nothing: `shown(true)` reads again.
            AppModel::observe_in(&model, PartKind::Config, window, cx, |this, window, cx| {
                if !this.shown {
                    return;
                }
                this.sync(window, cx);
                // Advanced went on while the section shows: read the graphics cards.
                let advanced = this
                    .model
                    .read(cx)
                    .config(cx)
                    .is_some_and(|c| c.advanced.enabled);
                if advanced && !this.advanced {
                    this.read_gpus(cx);
                }
                this.advanced = advanced;
                cx.notify();
            }),
            AppModel::observe_in(&model, PartKind::Status, window, cx, |this, window, cx| {
                if !this.shown {
                    return;
                }
                let now = clip_status(status_of(&this.model, cx).as_ref());
                if now == this.shown_status {
                    return;
                }
                this.shown_status = now;
                this.sync(window, cx);
                cx.notify();
            }),
            super::save::on_leave_settings(&app, cx, |this: &mut Self, cx| {
                if this.custom_limit {
                    this.custom_limit = false;
                    cx.notify();
                }
            }),
            cx.subscribe(&limit, |this, _, NumberFieldEvent::Changed(mb), cx| {
                let bytes = (*mb).round() as u64 * 1_000_000;
                this.write(cx, move |c| c.clip.limit_bytes = bytes);
            }),
            cx.subscribe(&bitrate, |this, _, NumberFieldEvent::Changed(mbps), cx| {
                let bps = (*mbps).round() as u32 * 1_000_000;
                this.write(cx, move |c| c.advanced.video_bitrate = bps);
            }),
            cx.subscribe(&floor, |this, _, NumberFieldEvent::Changed(bpp), cx| {
                let bpp = *bpp;
                this.write(cx, move |c| c.advanced.min_bits_per_pixel = Some(bpp));
            }),
        ];
        let mut section = Self {
            model,
            custom_limit: false,
            gpus: None,
            output: None,
            asked: None,
            screen: screen_size(window, cx),
            shown: false,
            shown_status: clip_status(status.as_ref()),
            advanced,
            limit,
            bitrate,
            floor,
            _subscriptions: subscriptions,
        };
        section.sync(window, cx);
        section
    }

    fn shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = shown;
        if shown {
            // The observers did nothing while the section hid: read the screen, the config and
            // the status of now.
            self.screen = screen_size(window, cx);
            self.shown_status = clip_status(status_of(&self.model, cx).as_ref());
            self.advanced = self
                .model
                .read(cx)
                .config(cx)
                .is_some_and(|c| c.advanced.enabled);
            self.sync(window, cx);
            self.read_gpus(cx);
            cx.notify();
        }
    }
}

impl ClipSection {
    fn limit_row(&self, config: &Config, cx: &mut Context<Self>) -> AnyElement {
        let advanced = config.advanced.enabled;
        let size_mode = if advanced {
            config.advanced.size_mode
        } else {
            SizeMode::Limit
        };
        let tip = limit_tip(config);
        if size_mode != SizeMode::Limit {
            let control = div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(Mark::new("limit-none-mark", MarkKind::Info))
                .child(text("limit-none", "No limit"));
            return row("limit", "Limit", &tip, control, cx);
        }
        let (limits, max): (&[u64], u64) = if advanced {
            (&LIMITS_ADVANCED, MAX_LIMIT_MB_ADVANCED)
        } else {
            (&LIMITS, MAX_LIMIT_MB)
        };
        let shown = (config.clip.limit_bytes as f64).min(max as f64 * 1_000_000.0) / 1_000_000.0;
        let value = limits
            .iter()
            .find(|mb| **mb as f64 == shown)
            .filter(|_| !self.custom_limit)
            .map_or(LimitChoice::Custom, |mb| LimitChoice::Mb(*mb));
        let mut options: Vec<_> = limits
            .iter()
            .map(|mb| {
                let label = if *mb == 1000 {
                    "1 GB".to_owned()
                } else {
                    format!("{mb} MB")
                };
                Segment::new(LimitChoice::Mb(*mb), label)
            })
            .collect();
        options.push(Segment::new(LimitChoice::Custom, "Custom"));
        let this = cx.entity();
        let segmented = Segmented::new("limit", "Limit", options, Some(value)).on_change(
            move |choice, _, cx| {
                let choice = *choice;
                this.update(cx, |this, cx| {
                    this.custom_limit = choice == LimitChoice::Custom;
                    cx.notify();
                    if let LimitChoice::Mb(mb) = choice {
                        this.write(cx, move |c| c.clip.limit_bytes = mb * 1_000_000);
                    }
                });
            },
        );
        let field = self.limit.clone();
        let control = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(segmented)
            .when(value == LimitChoice::Custom, |el| el.child(field));
        row("limit", "Limit", &tip, control, cx)
    }

    fn resolution_row(
        &self,
        config: &Config,
        status: Option<&Status>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let model = self.model.clone();
        let options = RESOLUTIONS
            .iter()
            .map(|(value, label)| Segment::new(*value, *label))
            .collect();
        let segmented = Segmented::new(
            "resolution",
            "Resolution",
            options,
            Some(config.clip.resolution),
        )
        .on_change(move |value, _, cx| {
            let value = *value;
            restarting(&model, cx, move |c| c.clip.resolution = value);
        });
        let source = recorded(config, status, self.screen);
        let above = config
            .clip
            .resolution
            .height()
            .is_some_and(|fixed| source.1 < fixed);
        let output = self.output.map(|output| {
            let out = output.output;
            let c = theme(cx).colors;
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .ml(px(size::SPACE_2))
                .whitespace_nowrap()
                .text_color(c.text)
                .when(above, |el| {
                    el.child(Mark::new("output-mark", MarkKind::Info))
                })
                .child(data(
                    "output",
                    output_format(out.width, out.height, out.fps),
                ))
                .when(above, |el| {
                    el.child(
                        Help::new(
                            "output-help",
                            "Output",
                            format!(
                                "The game picture is {} x {}, and fn8 never makes a picture larger.",
                                source.0, source.1
                            ),
                        )
                        .end(),
                    )
                })
        });
        let tip = format!(
            "Auto picks the largest picture that stays sharp, and a fixed size always has {} fps.",
            config.clip_encode().rule.max_fps
        );
        let control = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(segmented)
            .children(output);
        row("resolution", "Resolution", &tip, control, cx)
    }

    fn profile_row(
        &self,
        config: &Config,
        status: Option<&Status>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let no_av1 = config.clip.profile != EncodeProfile::Classic && !has_av1(status);
        let model = self.model.clone();
        let options = PROFILES
            .iter()
            .map(|(value, label, tip)| Segment::new(*value, *label).help(*tip))
            .collect();
        let segmented = Segmented::new("profile", "Profile", options, Some(config.clip.profile))
            .on_change(move |value, _, cx| {
                let value = *value;
                restarting(&model, cx, move |c| c.clip.profile = value);
            });
        let mut control = div().flex().items_center().gap(px(6.0));
        if no_av1 {
            control = control
                .child(Mark::new("no-av1-mark", MarkKind::Warning))
                .child(data("no-av1", "No AV1"))
                .child(Help::new("no-av1-help", "No AV1", TIP_NO_AV1));
        }
        let tip = profile_tip(config, self.output.as_ref());
        row("profile", "Profile", &tip, control.child(segmented), cx)
    }

    fn advanced_head(&self, config: &Config, cx: &mut Context<Self>) -> AnyElement {
        let c = theme(cx).colors;
        let model = self.model.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::SPACE_3))
            .h(px(40.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_2))
                    .text_color(c.text)
                    .type_style(font::CAPTION_STRONG)
                    .child(text("advanced-title", "ADVANCED"))
                    .child(Help::new("advanced-help", "Advanced", TIP_ADVANCED)),
            )
            .child(div().flex_1().h(px(size::LINE)).bg(c.stroke))
            .child(
                Switch::new("advanced", "Advanced", config.advanced.enabled).on_change(
                    move |on, _, cx| {
                        let on = *on;
                        restarting(&model, cx, move |c| c.advanced.enabled = on);
                    },
                ),
            )
            .into_any_element()
    }

    fn advanced_rows(
        &self,
        config: &Config,
        status: Option<&Status>,
        rows: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        let advanced = &config.advanced;

        // Size.
        let model = self.model.clone();
        let size = Segmented::new(
            "size",
            "Size",
            vec![
                Segment::new(SizeMode::Limit, "Limit"),
                Segment::new(SizeMode::Bitrate, "Bitrate"),
                Segment::new(SizeMode::Quality, "Quality"),
            ],
            Some(advanced.size_mode),
        )
        .on_change(move |mode, _, cx| {
            let mode = *mode;
            restarting(&model, cx, move |c| c.advanced.size_mode = mode);
        });
        let mut control = div().flex().items_center().gap(px(6.0)).child(size);
        match advanced.size_mode {
            SizeMode::Bitrate => control = control.child(self.bitrate.clone()),
            SizeMode::Quality => {
                let model = self.model.clone();
                control = control
                    .child(
                        Slider::new("quality", "Quality", advanced.quality)
                            .min(1)
                            .on_change(move |value, _, cx| {
                                let value = *value;
                                restarting(&model, cx, move |c| c.advanced.quality = value);
                            }),
                    )
                    .child(data("quality-value", advanced.quality.to_string()));
            }
            SizeMode::Limit => {}
        }
        let tip = size_tip(config, self.output.as_ref());
        rows.push(row("size", "Size", &tip, control, cx));

        // Floor.
        let quality = advanced.size_mode == SizeMode::Quality;
        let floor = codec_floor(config, status);
        let model = self.model.clone();
        let mode = if advanced.min_bits_per_pixel.is_some() {
            FloorMode::Custom
        } else {
            FloorMode::Auto
        };
        let segmented = Segmented::new(
            "floor",
            "Floor",
            vec![
                Segment::new(FloorMode::Auto, "Auto"),
                Segment::new(FloorMode::Custom, "Custom"),
            ],
            Some(mode),
        )
        .disabled(quality)
        .on_change(move |mode, _, cx| {
            let value = (*mode == FloorMode::Custom).then_some(floor);
            restarting(&model, cx, move |c| c.advanced.min_bits_per_pixel = value);
        });
        let mut control = div().flex().items_center().gap(px(6.0)).child(segmented);
        if mode == FloorMode::Auto {
            control = control.child(
                div()
                    .text_color(theme(cx).colors.text_tertiary)
                    .child(data("floor-auto", format!("{floor:.3} bpp"))),
            );
        } else {
            control = control.child(self.floor.clone());
        }
        let tip = if quality {
            TIP_FLOOR_QUALITY
        } else {
            TIP_FLOOR
        };
        rows.push(row("floor", "Floor", tip, control, cx));

        // Max FPS.
        let model = self.model.clone();
        let fps = Segmented::new(
            "max-fps-advanced",
            "Max FPS",
            FRAME_RATES
                .iter()
                .map(|fps| Segment::new(*fps, fps.to_string()))
                .collect(),
            Some(config.capture.max_fps),
        )
        .on_change(move |fps, _, cx| {
            let fps = (*fps).min(MAX_FPS);
            restarting(&model, cx, move |c| c.capture.max_fps = fps);
        });
        rows.push(row("max-fps-advanced", "Max FPS", TIP_MAX_FPS, fps, cx));

        // Audio bitrate.
        let model = self.model.clone();
        let bitrate = Select::new(
            "audio-bitrate",
            "Audio bitrate",
            AUDIO_BITRATES
                .iter()
                .map(|kbps| (kbps * 1000, SharedString::from(format!("{kbps} kbps"))))
                .collect(),
            config.audio.bitrate,
        )
        .on_change(move |bps, _, cx| {
            let bps = *bps;
            restarting(&model, cx, move |c| c.audio.bitrate = bps);
        });
        rows.push(row(
            "audio-bitrate",
            "Audio bitrate",
            TIP_AUDIO_BITRATE,
            bitrate,
            cx,
        ));

        // Speed.
        let model = self.model.clone();
        let speed = Segmented::new(
            "speed",
            "Speed",
            vec![
                Segment::new(EncoderSpeed::Fast, "Fast"),
                Segment::new(EncoderSpeed::Balanced, "Balanced"),
                Segment::new(EncoderSpeed::Slow, "Slow"),
            ],
            Some(advanced.encoder_speed),
        )
        .on_change(move |speed, _, cx| {
            let speed = *speed;
            restarting(&model, cx, move |c| c.advanced.encoder_speed = speed);
        });
        rows.push(row_with(
            "speed",
            "Speed",
            RowHelp::Up(TIP_SPEED),
            speed,
            cx,
        ));

        // GPU.
        let missing = advanced.gpu.as_ref().is_some_and(|gpu| {
            self.gpus
                .as_ref()
                .is_some_and(|gpus| !gpus.iter().any(|g| &g.name == gpu))
        });
        let model = self.model.clone();
        let mut items = vec![Some(
            MenuItem::new("Auto", move |_, cx| {
                restarting(&model, cx, |c| c.advanced.gpu = None);
            })
            .checked(advanced.gpu.is_none()),
        )];
        for gpu in self.gpus.iter().flatten() {
            let model = self.model.clone();
            let name = gpu.name.clone();
            let detail = if gpu.av1 {
                "AV1 · H.264"
            } else if gpu.h264 {
                "H.264"
            } else {
                "None"
            };
            items.push(Some(
                MenuItem::new(gpu.name.clone(), move |_, cx| {
                    let name = name.clone();
                    restarting(&model, cx, move |c| c.advanced.gpu = Some(name));
                })
                .detail(detail)
                .checked(advanced.gpu.as_deref() == Some(gpu.name.as_str()))
                .disabled(!gpu.h264),
            ));
        }
        let mut control = div().flex().items_center().gap(px(6.0));
        if missing {
            control = control
                .child(Mark::new("gpu-missing-mark", MarkKind::Warning))
                .child(text("gpu-missing", "Missing"));
        }
        let button = MenuButton::new("gpu", "GPU", items)
            .select(advanced.gpu.clone().unwrap_or_else(|| "Auto".into()))
            .end();
        let tip = if missing { TIP_GPU_MISSING } else { TIP_GPU };
        rows.push(row_with(
            "gpu",
            "GPU",
            RowHelp::Up(tip),
            control.child(button),
            cx,
        ));

        // Encoder.
        let (line, mark, tip, off) = encoder_view(status);
        let c = theme(cx).colors;
        let color = if mark == Some(MarkKind::Fail) {
            c.text
        } else if off {
            c.text_tertiary
        } else {
            c.text_secondary
        };
        let weight = if mark == Some(MarkKind::Fail) {
            font::CAPTION_STRONG
        } else {
            font::CAPTION
        };
        let control = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .children(mark.map(|mark| Mark::new("encoder-mark", mark)))
            .child(
                div()
                    .whitespace_nowrap()
                    .text_color(color)
                    .type_style(weight)
                    .child(data("encoder-line", line)),
            );
        rows.push(row_with(
            "encoder",
            "Encoder",
            RowHelp::Up(tip),
            control,
            cx,
        ));
    }
}

impl Render for ClipSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = div().flex().flex_col();
        let Some(config) = self.model.read(cx).config(cx).cloned() else {
            return section;
        };
        let status = status_of(&self.model, cx);
        let status = status.as_ref();
        let mut rows: Vec<AnyElement> = Vec::with_capacity(16);

        let model = self.model.clone();
        let length = Select::new(
            "length",
            "Length",
            LENGTHS
                .iter()
                .map(|s| (*s, SharedString::from(clip_length(*s))))
                .collect(),
            config.clip.seconds,
        )
        .on_change(move |seconds, _, cx| {
            let seconds = *seconds;
            restarting(&model, cx, move |c| c.clip.seconds = seconds);
        });
        rows.push(row("length", "Length", TIP_LENGTH, length, cx));
        rows.push(self.limit_row(&config, cx));
        rows.push(self.resolution_row(&config, status, cx));
        if let Some(output) = self.output.filter(|o| o.output.below_quality_floor) {
            rows.push(
                div()
                    .my(px(size::SPACE_2))
                    .child(
                        InfoBar::new("low-quality", MarkKind::Warning, "Low quality")
                            .tip(low_quality_tip(&config, status, &output)),
                    )
                    .into_any_element(),
            );
        }
        rows.push(self.profile_row(&config, status, cx));
        let model = self.model.clone();
        rows.push(row(
            "auto-copy",
            "Auto copy",
            TIP_AUTO_COPY,
            Switch::new("auto-copy", "Auto copy", config.clip.copy_to_clipboard).on_change(
                move |on, _, cx| {
                    let on = *on;
                    model.update(cx, |m, cx| {
                        m.update_config(|c| c.clip.copy_to_clipboard = on, cx)
                    });
                },
            ),
            cx,
        ));
        rows.push(self.advanced_head(&config, cx));
        if config.advanced.enabled {
            self.advanced_rows(&config, status, &mut rows, cx);
        }
        if self.model.read(cx).buffer_restarts(cx) {
            rows.push(
                div()
                    .my(px(size::SPACE_2))
                    .child(
                        InfoBar::new("buffer-restarts", MarkKind::Info, "Buffer restarts")
                            .tip(TIP_RESTARTS),
                    )
                    .into_any_element(),
            );
        }
        section.children(rows)
    }
}
