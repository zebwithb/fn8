//! The edits of one clip in the editor (`design/v2/spec.md` sections 6.8 to 6.12): the
//! operations of the edit tools. The Rust form of `ui/src/lib/edits.ts`.
//!
//! The rules of the value itself are in `fn8_types::edit` and are not copied here:
//! [`ClipEdits::new`], [`ClipEdits::validate`], [`ClipEdits::kept_segments`],
//! [`ClipEdits::output_ms`], [`ClipEdits::is_cuts_only`], [`Speed::factor`],
//! [`Speed::output_ms`] and `TextSize::height_fraction`. `fn8_ui::types::has_edits` is the rule
//! of `hasEdits`, and `fn8_export::crop_area` the rule of `cropArea`.
//!
//! Each operation returns the new edits, or `None` when nothing changes, so the undo history
//! ([`EditHistory`]) gets 1 step for each change. All times are clip times in ms: the time in
//! the source file, before any speed. A time that comes from the pointer or the playhead is an
//! `f64`; a stored time is a `u32`.

use std::borrow::Cow;

use fn8_types::edit::{
    ClipEdits, GAIN_DB_MAX, GAIN_DB_MIN, KeptSegment, MIN_PART_MS, MIN_TEXT_MS, Part, Speed,
    TextItem, TextSize, TrackMix,
};
use fn8_types::tracks::TrackId;

/// The length of a new text item (spec section 6.12 rule 1).
pub const TEXT_MS: u32 = 3_000;
/// The speeds of the tools row, slow to fast.
pub const SPEEDS: [Speed; 4] = [Speed::Half, Speed::Normal, Speed::Double, Speed::Quadruple];

/// `Math.round` of JavaScript: a half rounds up (`-2.5` gives `-2`). `f64::round` rounds a half
/// away from zero, so the screens would differ from the Svelte app for negative halves.
pub(crate) fn round_half_up(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// A rounded time in ms as a `u32`: 0 for a negative time.
fn ms_u32(value: f64) -> u32 {
    round_half_up(value).clamp(0.0, f64::from(u32::MAX)) as u32
}

/// The part of a text item or a subtitle line that a drag moves (spec section 6.12 rules 9 and
/// 11, section 18.6 rules 7 to 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drag {
    /// The start moves; the end stays.
    Start,
    /// The end moves; the start stays.
    End,
    /// The whole bar moves to start at the time.
    Move,
}

/// A kept segment with its place in the export: `out_start_ms` to `out_end_ms`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputSegment {
    /// Clip time of the start.
    pub start_ms: u32,
    /// Clip time of the end (exclusive).
    pub end_ms: u32,
    /// The speed of the segment.
    pub speed: Speed,
    /// Export time of the start.
    pub out_start_ms: u32,
    /// Export time of the end.
    pub out_end_ms: u32,
}

/// No edits: the whole clip, one part at 1x, no crop, no text, each track of `tracks` as
/// recorded ([`ClipEdits::new`] with a lane for each track).
pub fn new_edits(duration_ms: u32, tracks: &[TrackId]) -> ClipEdits {
    ClipEdits {
        tracks: tracks
            .iter()
            .map(|&id| TrackMix {
                id,
                gain_db: 0,
                muted: false,
            })
            .collect(),
        ..ClipEdits::new(duration_ms)
    }
}

/// The edits that the export and the library get: a text item without text (the user types it
/// now) is left out.
pub fn for_export(edits: &ClipEdits) -> Cow<'_, ClipEdits> {
    if edits.texts.iter().all(|t| !t.text.trim().is_empty()) {
        return Cow::Borrowed(edits);
    }
    let mut next = edits.clone();
    next.texts.retain(|t| !t.text.trim().is_empty());
    Cow::Owned(next)
}

/// The part at `ms`: the part that contains it, the part at the right on a split, the last part
/// at the end.
pub fn part_index_at(edits: &ClipEdits, ms: f64) -> usize {
    edits
        .parts
        .iter()
        .position(|p| ms >= f64::from(p.start_ms) && ms < f64::from(p.end_ms))
        .unwrap_or(if ms < 0.0 {
            0
        } else {
            edits.parts.len().saturating_sub(1)
        })
}

/// The split points: the start of each part after the first.
pub fn splits_of(edits: &ClipEdits) -> Vec<u32> {
    edits.parts.iter().skip(1).map(|p| p.start_ms).collect()
}

/// The split within 1 frame of `ms` (half a ms of rounding allowed), or `None`.
pub fn split_near(edits: &ClipEdits, ms: f64, frame_ms: f64) -> Option<u32> {
    edits
        .parts
        .iter()
        .skip(1)
        .map(|p| p.start_ms)
        .find(|&s| (f64::from(s) - ms).abs() <= frame_ms + 0.5)
}

fn with_parts(edits: &ClipEdits, parts: Vec<Part>) -> ClipEdits {
    ClipEdits {
        parts,
        ..edits.clone()
    }
}

/// Split at `ms` (spec section 6.9 rule 1). Both halves keep the speed and the state of the
/// part. Nothing changes at less than 1 frame (and 100 ms) from a split, or at less than 1
/// frame from a handle.
pub fn split_at(edits: &ClipEdits, ms: f64, frame_ms: f64) -> Option<ClipEdits> {
    let at = round_half_up(ms);
    let index = part_index_at(edits, at);
    let part = *edits.parts.get(index)?;
    let gap = f64::from(MIN_PART_MS).max(frame_ms);
    if at - f64::from(part.start_ms) < gap || f64::from(part.end_ms) - at < gap {
        return None;
    }
    if (at - f64::from(edits.start_ms)).abs() < frame_ms
        || (at - f64::from(edits.end_ms)).abs() < frame_ms
    {
        return None;
    }
    let at = ms_u32(at);
    let mut parts = edits.parts.clone();
    parts.splice(
        index..=index,
        [
            Part { end_ms: at, ..part },
            Part {
                start_ms: at,
                ..part
            },
        ],
    );
    Some(with_parts(edits, parts))
}

/// Remove the split at `at` (WP-U2F): the 2 parts join with the speed of the left part. The
/// joined part is removed only when both parts were removed.
pub fn join_split(edits: &ClipEdits, at: u32) -> Option<ClipEdits> {
    let index = edits
        .parts
        .iter()
        .enumerate()
        .position(|(i, p)| i > 0 && p.start_ms == at)?;
    let (left, right) = (edits.parts[index - 1], edits.parts[index]);
    let mut parts = edits.parts.clone();
    parts.splice(
        index - 1..=index,
        [Part {
            start_ms: left.start_ms,
            end_ms: right.end_ms,
            removed: left.removed && right.removed,
            speed: left.speed,
        }],
    );
    Some(with_parts(edits, parts))
}

/// The key S: join the split at the playhead, or split there.
pub fn split_or_join(edits: &ClipEdits, ms: f64, frame_ms: f64) -> Option<ClipEdits> {
    match split_near(edits, ms, frame_ms) {
        Some(near) => join_split(edits, near),
        None => split_at(edits, ms, frame_ms),
    }
}

/// A drag of the split at `at` to `to` (spec section 6.9 rule 7): it stays between its neighbor
/// splits.
pub fn move_split(edits: &ClipEdits, at: u32, to: f64, frame_ms: f64) -> Option<ClipEdits> {
    let index = edits
        .parts
        .iter()
        .enumerate()
        .position(|(i, p)| i > 0 && p.start_ms == at)?;
    let gap = f64::from(MIN_PART_MS).max(frame_ms);
    let (left, right) = (edits.parts[index - 1], edits.parts[index]);
    let ms = round_half_up(
        to.max(f64::from(left.start_ms) + gap)
            .min(f64::from(right.end_ms) - gap),
    );
    if ms == f64::from(at)
        || ms - f64::from(left.start_ms) < f64::from(MIN_PART_MS)
        || f64::from(right.end_ms) - ms < f64::from(MIN_PART_MS)
    {
        return None;
    }
    let ms = ms_u32(ms);
    let mut parts = edits.parts.clone();
    parts.splice(
        index - 1..=index,
        [
            Part { end_ms: ms, ..left },
            Part {
                start_ms: ms,
                ..right
            },
        ],
    );
    Some(with_parts(edits, parts))
}

/// The edits with the part `index` removed or restored.
fn toggled(edits: &ClipEdits, index: usize) -> ClipEdits {
    let mut next = edits.clone();
    next.parts[index].removed = !next.parts[index].removed;
    next
}

/// True when Remove or Restore applies to the part at `ms`: Restore always, Remove when the
/// export still keeps something.
pub fn can_toggle_remove(edits: &ClipEdits, ms: f64) -> bool {
    if edits.parts.len() < 2 {
        return false;
    }
    let index = part_index_at(edits, ms);
    edits.parts[index].removed || !toggled(edits, index).kept_segments().is_empty()
}

/// Remove the part at `ms`, or restore it (spec section 6.9 rules 2 to 4).
pub fn toggle_remove(edits: &ClipEdits, ms: f64) -> Option<ClipEdits> {
    can_toggle_remove(edits, ms).then(|| toggled(edits, part_index_at(edits, ms)))
}

/// Set the speed of the part at `ms` (spec section 6.10). A removed part keeps its speed.
pub fn set_speed(edits: &ClipEdits, ms: f64, speed: Speed) -> Option<ClipEdits> {
    let index = part_index_at(edits, ms);
    let part = edits.parts.get(index)?;
    if part.removed || part.speed == speed {
        return None;
    }
    let mut next = edits.clone();
    next.parts[index].speed = speed;
    Some(next)
}

/// The keys `[` and `]`: the next slower (`step` -1) or faster (+1) speed for the part at `ms`.
pub fn step_speed(edits: &ClipEdits, ms: f64, step: i8) -> Option<ClipEdits> {
    let current = edits.parts.get(part_index_at(edits, ms))?.speed;
    let at = SPEEDS.iter().position(|&s| s == current).unwrap_or(1);
    let next = at
        .saturating_add_signed(isize::from(step))
        .min(SPEEDS.len() - 1);
    set_speed(edits, ms, SPEEDS[next])
}

/// Move the handles. Nothing changes when the export would keep nothing.
pub fn set_handles(edits: &ClipEdits, start_ms: f64, end_ms: f64) -> Option<ClipEdits> {
    let (start, end) = (ms_u32(start_ms), ms_u32(end_ms));
    if start == edits.start_ms && end == edits.end_ms {
        return None;
    }
    let next = ClipEdits {
        start_ms: start,
        end_ms: end,
        ..edits.clone()
    };
    (start < end && !next.kept_segments().is_empty()).then_some(next)
}

/// The width of the 9:16 crop of a `width` x `height` picture in px (`fn8_export::crop_area`).
pub fn crop_width(width: u32, height: u32) -> u32 {
    fn8_export::crop_area(width, height, 0.0).width
}

/// The crop frame as parts of the picture width: the columns of the export.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropFrame {
    /// The left edge, 0.0 to 1.0.
    pub left: f64,
    /// The width, 0.0 to 1.0.
    pub width: f64,
}

/// The crop frame of the crop position `crop` on a `width` x `height` picture
/// (`fn8_export::crop_area`).
pub fn crop_frame(crop: f64, width: u32, height: u32) -> CropFrame {
    let area = fn8_export::crop_area(width, height, crop);
    CropFrame {
        left: f64::from(area.x) / f64::from(width),
        width: f64::from(area.width) / f64::from(width),
    }
}

/// Turn the crop on at `crop` (0 left, 1 right of the free width), move it, or turn it off
/// (`None`). A text item outside the frame moves to the nearest place inside (spec section 6.11
/// rule 7): `half_width(index)` is half the width of text item `index` as a part of the picture
/// width.
pub fn set_crop(
    edits: &ClipEdits,
    crop: Option<f64>,
    width: u32,
    height: u32,
    half_width: impl Fn(usize) -> f64,
) -> Option<ClipEdits> {
    let value = crop.map(|c| c.clamp(0.0, 1.0));
    if value == edits.crop_9x16 {
        return None;
    }
    let mut next = edits.clone();
    next.crop_9x16 = value;
    if let Some(value) = value {
        let frame = crop_frame(value, width, height);
        for (index, text) in next.texts.iter_mut().enumerate() {
            let half = half_width(index).min(frame.width / 2.0);
            text.x = text
                .x
                .max(frame.left + half)
                .min(frame.left + frame.width - half);
        }
    }
    Some(next)
}

/// Add a text item at `ms` (spec section 6.12 rule 1): 3.0 s long, or up to the end handle or
/// the next text item; at the center (of the crop frame with a crop), at 70% of the height,
/// size M. Returns the edits and the index of the new item, or `None` when a text item is at
/// `ms` or less than 0.5 s is free.
pub fn add_text(
    edits: &ClipEdits,
    ms: f64,
    width: u32,
    height: u32,
    duration_ms: u32,
) -> Option<(ClipEdits, usize)> {
    let at = round_half_up(ms);
    if edits
        .texts
        .iter()
        .any(|t| at >= f64::from(t.start_ms) && at < f64::from(t.end_ms))
    {
        return None;
    }
    let next = edits
        .texts
        .iter()
        .find(|t| f64::from(t.start_ms) > at)
        .map_or(duration_ms, |t| t.start_ms);
    let handle = if at < f64::from(edits.end_ms) {
        edits.end_ms
    } else {
        duration_ms
    };
    let end = (at + f64::from(TEXT_MS))
        .min(f64::from(handle))
        .min(f64::from(next))
        .min(f64::from(duration_ms));
    if end - at < f64::from(MIN_TEXT_MS) {
        return None;
    }
    let x = edits.crop_9x16.map_or(0.5, |crop| {
        let frame = crop_frame(crop, width, height);
        frame.left + frame.width / 2.0
    });
    let start_ms = ms_u32(at);
    let text = TextItem {
        start_ms,
        end_ms: ms_u32(end),
        text: String::new(),
        x,
        y: 0.7,
        size: TextSize::M,
    };
    let mut result = edits.clone();
    let index = result.texts.partition_point(|t| t.start_ms <= start_ms);
    result.texts.insert(index, text);
    Some((result, index))
}

/// A change of a text item ([`set_text`]): each field that is `Some` gets its value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextPatch {
    /// The text.
    pub text: Option<String>,
    /// The center as a part of the picture width.
    pub x: Option<f64>,
    /// The center as a part of the picture height.
    pub y: Option<f64>,
    /// The size.
    pub size: Option<TextSize>,
}

/// Change text item `index`. Nothing changes when each field of `patch` has the value of the
/// item. The position stays inside the picture.
pub fn set_text(edits: &ClipEdits, index: usize, patch: &TextPatch) -> Option<ClipEdits> {
    let text = edits.texts.get(index)?;
    let same = patch.text.as_ref().is_none_or(|t| *t == text.text)
        && patch.x.is_none_or(|x| x == text.x)
        && patch.y.is_none_or(|y| y == text.y)
        && patch.size.is_none_or(|s| s == text.size);
    if same {
        return None;
    }
    let mut next = edits.clone();
    let item = &mut next.texts[index];
    if let Some(t) = &patch.text {
        item.text.clone_from(t);
    }
    if let Some(size) = patch.size {
        item.size = size;
    }
    item.x = patch.x.unwrap_or(item.x).clamp(0.0, 1.0);
    item.y = patch.y.unwrap_or(item.y).clamp(0.0, 1.0);
    Some(next)
}

/// Remove text item `index`.
pub fn remove_text(edits: &ClipEdits, index: usize) -> Option<ClipEdits> {
    (index < edits.texts.len()).then(|| {
        let mut next = edits.clone();
        next.texts.remove(index);
        next
    })
}

/// The new start and end of a bar from `start` to `end` after a drag of `mode` to `ms`, between
/// `low` and `high` and at least `min` long. Shared by the text items and the subtitle lines.
pub(crate) fn dragged(
    (start, end): (u32, u32),
    (low, high): (u32, u32),
    mode: Drag,
    ms: f64,
    min: u32,
) -> (u32, u32) {
    let at = round_half_up(ms);
    let (start, end, low, high, min) = (
        f64::from(start),
        f64::from(end),
        f64::from(low),
        f64::from(high),
        f64::from(min),
    );
    let (start, end) = match mode {
        Drag::Start => (at.max(low).min(end - min), end),
        Drag::End => (start, at.min(high).max(start + min)),
        Drag::Move => {
            let length = end - start;
            let start = at.max(low).min(high - length);
            (start, start + length)
        }
    };
    (ms_u32(start), ms_u32(end))
}

/// A drag in the text lane (spec section 6.12 rules 9 and 11): `Start` moves the start, `End`
/// the end, `Move` the whole bar to `ms`. The text item stays between its neighbors and 0.5 s
/// long or longer.
pub fn move_text_time(
    edits: &ClipEdits,
    index: usize,
    mode: Drag,
    ms: f64,
    duration_ms: u32,
) -> Option<ClipEdits> {
    let text = edits.texts.get(index)?;
    let low = index
        .checked_sub(1)
        .map_or(0, |before| edits.texts[before].end_ms);
    let high = edits
        .texts
        .get(index + 1)
        .map_or(duration_ms, |after| after.start_ms);
    let (start_ms, end_ms) = dragged(
        (text.start_ms, text.end_ms),
        (low, high),
        mode,
        ms,
        MIN_TEXT_MS,
    );
    if start_ms == text.start_ms && end_ms == text.end_ms {
        return None;
    }
    let mut next = edits.clone();
    next.texts[index].start_ms = start_ms;
    next.texts[index].end_ms = end_ms;
    Some(next)
}

/// The volume and mute of the lane of track `id`.
pub fn track_mix(edits: &ClipEdits, id: TrackId) -> TrackMix {
    edits
        .tracks
        .iter()
        .find(|t| t.id == id)
        .copied()
        .unwrap_or(TrackMix {
            id,
            gain_db: 0,
            muted: false,
        })
}

/// A change of the volume or the mute of a lane ([`set_track`], [`set_mix`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GainPatch {
    /// The volume in dB. It rounds to whole dB, from -24 to +12.
    pub gain_db: Option<f64>,
    /// The mute.
    pub muted: Option<bool>,
}

fn clamp_gain(gain: f64) -> i8 {
    round_half_up(gain).clamp(f64::from(GAIN_DB_MIN), f64::from(GAIN_DB_MAX)) as i8
}

/// Change the volume or the mute of the lane of track `id` (spec section 6.13).
pub fn set_track(edits: &ClipEdits, id: TrackId, patch: GainPatch) -> Option<ClipEdits> {
    let current = track_mix(edits, id);
    let next = TrackMix {
        id,
        gain_db: clamp_gain(patch.gain_db.unwrap_or(f64::from(current.gain_db))),
        muted: patch.muted.unwrap_or(current.muted),
    };
    let known = edits.tracks.iter().position(|t| t.id == id);
    if next == current && known.is_some() {
        return None;
    }
    let mut result = edits.clone();
    match known {
        Some(index) => result.tracks[index] = next,
        None => result.tracks.push(next),
    }
    Some(result)
}

/// Change the volume or the mute of the `Mix` lane of an old clip (spec section 6.14).
pub fn set_mix(edits: &ClipEdits, patch: GainPatch) -> Option<ClipEdits> {
    let gain = clamp_gain(patch.gain_db.unwrap_or(f64::from(edits.mix_gain_db)));
    let muted = patch.muted.unwrap_or(edits.mix_muted);
    if gain == edits.mix_gain_db && muted == edits.mix_muted {
        return None;
    }
    Some(ClipEdits {
        mix_gain_db: gain,
        mix_muted: muted,
        ..edits.clone()
    })
}

/// The kept segments with their place in the export.
pub fn output_segments(edits: &ClipEdits) -> Vec<OutputSegment> {
    let mut at = 0;
    edits
        .kept_segments()
        .into_iter()
        .map(|s: KeptSegment| {
            let out_end_ms = at + s.speed.output_ms(s.end_ms - s.start_ms);
            let segment = OutputSegment {
                start_ms: s.start_ms,
                end_ms: s.end_ms,
                speed: s.speed,
                out_start_ms: at,
                out_end_ms,
            };
            at = out_end_ms;
            segment
        })
        .collect()
}

/// The time in the export of clip time `ms`. A dropped time gives the start of the next kept
/// segment.
pub fn clip_to_output(edits: &ClipEdits, ms: f64) -> f64 {
    let segments = output_segments(edits);
    for s in &segments {
        if ms < f64::from(s.start_ms) {
            return f64::from(s.out_start_ms);
        }
        if ms < f64::from(s.end_ms) {
            return f64::from(s.out_start_ms) + (ms - f64::from(s.start_ms)) / s.speed.factor();
        }
    }
    segments.last().map_or(0.0, |s| f64::from(s.out_end_ms))
}

/// The clip time and the speed at export time `out_ms`, or `None` at the end of the export.
pub fn output_to_clip(edits: &ClipEdits, out_ms: f64) -> Option<(f64, Speed)> {
    output_segments(edits)
        .into_iter()
        .find(|s| out_ms < f64::from(s.out_end_ms))
        .map(|s| {
            let ms = f64::from(s.start_ms)
                + (out_ms - f64::from(s.out_start_ms)).max(0.0) * s.speed.factor();
            (ms.min(f64::from(s.end_ms)), s.speed)
        })
}

/// True when the export keeps clip time `ms`.
pub fn is_kept(edits: &ClipEdits, ms: f64) -> bool {
    edits
        .kept_segments()
        .iter()
        .any(|s| ms >= f64::from(s.start_ms) && ms < f64::from(s.end_ms))
}

/// The index of the text item that the picture shows at `ms`, or `None` (spec section 6.12
/// rule 12).
pub fn text_index_at(edits: &ClipEdits, ms: f64) -> Option<usize> {
    if !is_kept(edits, ms) {
        return None;
    }
    edits
        .texts
        .iter()
        .position(|t| ms >= f64::from(t.start_ms) && ms < f64::from(t.end_ms))
}

/// The edits with the end handle moved so that the export is `ms` long or shorter. `None`: the
/// export is that short already.
pub fn truncate_output(edits: &ClipEdits, ms: f64) -> Option<ClipEdits> {
    if f64::from(edits.output_ms()) <= ms {
        return None;
    }
    let s = output_segments(edits)
        .into_iter()
        .find(|s| ms < f64::from(s.out_end_ms))?;
    let end = f64::from(s.start_ms) + (ms - f64::from(s.out_start_ms)).max(0.0) * s.speed.factor();
    Some(ClipEdits {
        end_ms: ms_u32(end).max(edits.start_ms + 1),
        ..edits.clone()
    })
}

/// The length of the removed parts inside the selection.
pub fn removed_ms(edits: &ClipEdits) -> u32 {
    edits
        .parts
        .iter()
        .filter(|p| p.removed)
        .map(|p| {
            p.end_ms
                .min(edits.end_ms)
                .saturating_sub(p.start_ms.max(edits.start_ms))
        })
        .sum()
}

/// The kept parts inside the selection with a speed other than 1x.
pub fn speed_parts(edits: &ClipEdits) -> Vec<Part> {
    edits
        .parts
        .iter()
        .filter(|p| {
            !p.removed
                && p.speed != Speed::Normal
                && p.end_ms > edits.start_ms
                && p.start_ms < edits.end_ms
        })
        .copied()
        .collect()
}

/// The undo history of the open clip (spec section 6.8 rule 4): Ctrl+Z and Ctrl+Y. Changes with
/// the same key within `merge_ms` (a drag, a slider, typing) make one step.
#[derive(Clone, Debug)]
pub struct EditHistory {
    past: Vec<ClipEdits>,
    future: Vec<ClipEdits>,
    last_key: Option<String>,
    last_at_ms: u64,
    merge_ms: u64,
}

impl Default for EditHistory {
    /// A history that merges changes with the same key within 800 ms.
    fn default() -> Self {
        Self::new(800)
    }
}

impl EditHistory {
    /// An empty history that merges changes with the same key within `merge_ms`.
    pub fn new(merge_ms: u64) -> Self {
        EditHistory {
            past: Vec::new(),
            future: Vec::new(),
            last_key: None,
            last_at_ms: 0,
            merge_ms,
        }
    }

    /// Record that `before` becomes the next value at the time `now_ms`.
    pub fn push(&mut self, before: ClipEdits, key: Option<&str>, now_ms: u64) {
        let merge = key.is_some()
            && key == self.last_key.as_deref()
            && now_ms.saturating_sub(self.last_at_ms) <= self.merge_ms;
        if !merge {
            self.past.push(before);
        }
        self.future.clear();
        self.last_key = key.map(str::to_string);
        self.last_at_ms = now_ms;
    }

    /// The value before `current`, or `None`.
    pub fn undo(&mut self, current: &ClipEdits) -> Option<ClipEdits> {
        let before = self.past.pop()?;
        self.future.push(current.clone());
        self.last_key = None;
        Some(before)
    }

    /// The value that [`EditHistory::undo`] took back, or `None`.
    pub fn redo(&mut self, current: &ClipEdits) -> Option<ClipEdits> {
        let after = self.future.pop()?;
        self.past.push(current.clone());
        self.last_key = None;
        Some(after)
    }

    /// True when [`EditHistory::undo`] has a value.
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// True when [`EditHistory::redo`] has a value.
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use fn8_export::ExportSettings;
    use fn8_types::config::EncodeProfile;
    use fn8_ui::backend::Backend;
    use fn8_ui::types::{
        ExportOutput, ExportPredictionRequest, ExportRequest, ExportTarget, has_edits,
        predict_export_budget,
    };
    use fn8_ui::{ClipFilter, ExportTask, MockBackend};

    use super::*;

    const DURATION: u32 = 60_000;
    const FRAME: f64 = 1000.0 / 60.0;
    const W: u32 = 1600;
    const H: u32 = 900;

    fn fresh() -> ClipEdits {
        new_edits(DURATION, &[TrackId::Game, TrackId::Discord, TrackId::Mic])
    }

    /// The edits after a change, or the same edits when nothing changed.
    fn then(edits: &ClipEdits, next: Option<ClipEdits>) -> ClipEdits {
        next.unwrap_or_else(|| edits.clone())
    }

    /// Every value must keep the rules of `ClipEdits::validate`.
    fn valid(edits: ClipEdits) -> ClipEdits {
        assert_eq!(for_export(&edits).validate(DURATION), Ok(()));
        edits
    }

    fn split(edits: &ClipEdits, ms: u32) -> ClipEdits {
        then(edits, split_at(edits, f64::from(ms), FRAME))
    }

    fn kept(start_ms: u32, end_ms: u32, speed: Speed) -> KeptSegment {
        KeptSegment {
            start_ms,
            end_ms,
            speed,
        }
    }

    fn typed(edits: &ClipEdits, index: usize, text: &str) -> ClipEdits {
        let patch = TextPatch {
            text: Some(text.into()),
            ..TextPatch::default()
        };
        then(edits, set_text(edits, index, &patch))
    }

    fn added(edits: &ClipEdits, ms: u32) -> (ClipEdits, usize) {
        add_text(edits, f64::from(ms), W, H, DURATION).expect("room for a text item")
    }

    #[test]
    fn split_makes_2_parts_that_keep_the_speed_and_the_state() {
        let slow = then(&fresh(), set_speed(&fresh(), 0.0, Speed::Half));
        let split = valid(split(&slow, 20_000));
        let parts: Vec<(u32, u32, Speed)> = split
            .parts
            .iter()
            .map(|p| (p.start_ms, p.end_ms, p.speed))
            .collect();
        assert_eq!(
            parts,
            [(0, 20_000, Speed::Half), (20_000, 60_000, Speed::Half)]
        );
        assert_eq!(split.kept_segments(), [kept(0, 60_000, Speed::Half)]);
    }

    #[test]
    fn split_does_nothing_within_1_frame_of_a_split_or_a_handle() {
        let one = split(&fresh(), 20_000);
        assert_eq!(split_at(&one, 20_050.0, FRAME), None);
        let trimmed = then(&fresh(), set_handles(&fresh(), 10_000.0, 50_000.0));
        assert_eq!(split_at(&trimmed, 10_010.0, FRAME), None);
        assert_eq!(split_at(&fresh(), 50.0, FRAME), None);
    }

    #[test]
    fn s_on_a_split_joins_it_and_the_join_keeps_the_part_unless_both_were_removed() {
        let e = split(&split(&fresh(), 20_000), 26_000);
        let e = valid(then(&e, toggle_remove(&e, 23_000.0)));
        assert_eq!(e.output_ms(), 54_000);
        let joined = valid(split_or_join(&e, 20_000.0 + FRAME, FRAME).expect("a join"));
        assert_eq!(splits_of(&joined), [26_000]);
        assert!(!joined.parts[0].removed);
        let both = toggle_remove(&e, 30_000.0).expect("a remove");
        let removed: Vec<bool> = join_split(&both, 26_000)
            .expect("a join")
            .parts
            .iter()
            .map(|p| p.removed)
            .collect();
        assert_eq!(removed, [false, true]);
    }

    #[test]
    fn remove_needs_a_kept_part_left_and_restore_brings_it_back() {
        assert!(!can_toggle_remove(&fresh(), 1_000.0));
        let e = split(&fresh(), 30_000);
        let removed = valid(toggle_remove(&e, 10_000.0).expect("a remove"));
        assert!(!can_toggle_remove(&removed, 40_000.0));
        assert_eq!(toggle_remove(&removed, 40_000.0), None);
        assert_eq!(
            valid(toggle_remove(&removed, 10_000.0).expect("a restore")),
            e
        );
    }

    #[test]
    fn a_drag_moves_a_split_between_its_neighbors() {
        let e = split(&split(&fresh(), 20_000), 40_000);
        let moved = valid(move_split(&e, 20_000, 30_000.0, FRAME).expect("a move"));
        assert_eq!(splits_of(&moved), [30_000, 40_000]);
        let stopped = valid(move_split(&e, 20_000, 45_000.0, FRAME).expect("a move"));
        assert_eq!(splits_of(&stopped), [39_900, 40_000]);
    }

    #[test]
    fn handles_never_leave_the_export_empty() {
        let s = split(&fresh(), 30_000);
        let e = then(&s, toggle_remove(&s, 40_000.0));
        assert_eq!(set_handles(&e, 35_000.0, 50_000.0), None);
        let moved = valid(set_handles(&e, 12_000.0, 46_000.0).expect("a move"));
        assert_eq!(moved.start_ms, 12_000);
    }

    #[test]
    fn the_export_length_follows_the_speed_of_each_part() {
        // editor-speed.html: selection 0:08 to 0:52, 6.0 s removed, 6.0 s at 2x, 6.0 s at 0.5x.
        let mut e = then(&fresh(), set_handles(&fresh(), 8_000.0, 52_000.0));
        for at in [14_000, 20_000, 26_000, 34_000, 40_000] {
            e = split(&e, at);
        }
        e = then(&e, toggle_remove(&e, 21_000.0));
        e = then(&e, set_speed(&e, 10_000.0, Speed::Double));
        e = valid(then(&e, set_speed(&e, 35_000.0, Speed::Half)));
        assert_eq!(e.output_ms(), 41_000);
        assert!(!e.is_cuts_only());
    }

    #[test]
    fn brackets_step_the_speed_and_a_removed_part_keeps_it() {
        let speed = |e: Option<ClipEdits>| e.expect("a change").parts[0].speed;
        assert_eq!(speed(step_speed(&fresh(), 0.0, -1)), Speed::Half);
        let faster = then(&fresh(), step_speed(&fresh(), 0.0, 1));
        assert_eq!(speed(step_speed(&faster, 0.0, 1)), Speed::Quadruple);
        let fastest = then(&fresh(), set_speed(&fresh(), 0.0, Speed::Quadruple));
        assert_eq!(step_speed(&fastest, 0.0, 1), None);
        assert_eq!(fastest.parts[0].speed, Speed::Quadruple);
        let s = split(&fresh(), 30_000);
        let removed = then(&s, toggle_remove(&s, 0.0));
        assert_eq!(set_speed(&removed, 0.0, Speed::Double), None);
    }

    #[test]
    fn the_time_line_of_the_export_maps_both_ways() {
        let e = split(&split(&fresh(), 10_000), 20_000);
        let e = then(&e, set_speed(&e, 15_000.0, Speed::Double));
        assert_eq!(clip_to_output(&e, 20_000.0), 15_000.0);
        assert_eq!(
            output_to_clip(&e, 15_000.0),
            Some((20_000.0, Speed::Normal))
        );
        assert_eq!(
            output_to_clip(&e, 12_500.0),
            Some((15_000.0, Speed::Double))
        );
        assert_eq!(output_to_clip(&e, f64::from(e.output_ms())), None);
        let short = valid(truncate_output(&e, 12_500.0).expect("a shorter export"));
        assert_eq!(short.end_ms, 15_000);
    }

    #[test]
    fn the_9x16_frame_of_1600_x_900_is_506_px_wide_in_the_center() {
        assert_eq!(crop_width(W, H), 506);
        let frame = crop_frame(0.5, W, H);
        assert!((frame.width - 506.0 / 1600.0).abs() < 1e-6);
        // The export keeps the even columns 548 to 1054 (fn8_export::crop_area).
        assert!((frame.left - 548.0 / 1600.0).abs() < 1e-6);
    }

    #[test]
    fn a_new_text_item_is_3_s_long_and_stops_at_the_next_one_and_the_end_handle() {
        let (first, index) = added(&fresh(), 36_000);
        assert_eq!(index, 0);
        assert_eq!(
            first.texts[0],
            TextItem {
                start_ms: 36_000,
                end_ms: 39_000,
                text: String::new(),
                x: 0.5,
                y: 0.7,
                size: TextSize::M,
            }
        );
        let error = first.validate(DURATION).unwrap_err().to_string();
        assert!(error.contains("no text"), "{error}");
        assert!(for_export(&first).texts.is_empty());
        let typed = valid(typed(&first, 0, "FINALLY"));
        let (before, index) = added(&typed, 34_000);
        let item = &before.texts[index];
        assert_eq!((item.start_ms, item.end_ms), (34_000, 36_000));
        assert_eq!(add_text(&typed, 37_000.0, W, H, DURATION), None);
        let trimmed = then(&typed, set_handles(&typed, 0.0, 50_000.0));
        assert_eq!(added(&trimmed, 48_000).0.texts[1].end_ms, 50_000);
        assert_eq!(text_index_at(&typed, 37_000.0), Some(0));
        assert_eq!(text_index_at(&typed, 40_000.0), None);
    }

    #[test]
    fn text_times_stay_long_enough_and_do_not_overlap() {
        let e = typed(&added(&fresh(), 10_000).0, 0, "A");
        let e = typed(&added(&e, 20_000).0, 1, "B");
        let end = valid(move_text_time(&e, 0, Drag::End, 25_000.0, DURATION).expect("a drag"));
        assert_eq!(end.texts[0].end_ms, 20_000);
        let start = valid(move_text_time(&e, 0, Drag::Start, 12_900.0, DURATION).expect("a drag"));
        assert_eq!(start.texts[0].start_ms, 12_500);
        let moved = valid(move_text_time(&e, 1, Drag::Move, 5_000.0, DURATION).expect("a drag"));
        assert_eq!(
            (moved.texts[1].start_ms, moved.texts[1].end_ms),
            (13_000, 16_000)
        );
        let patch = TextPatch {
            size: Some(TextSize::L),
            x: Some(1.4),
            ..TextPatch::default()
        };
        let large = valid(set_text(&e, 1, &patch).expect("a change"));
        assert_eq!((large.texts[1].size, large.texts[1].x), (TextSize::L, 1.0));
        let texts: Vec<String> = valid(remove_text(&e, 0).expect("a remove"))
            .texts
            .into_iter()
            .map(|t| t.text)
            .collect();
        assert_eq!(texts, ["B"]);
    }

    #[test]
    fn turning_the_crop_on_moves_a_text_item_into_the_frame() {
        let (e, _) = added(&fresh(), 1_000);
        let patch = TextPatch {
            text: Some("EDGE".into()),
            x: Some(0.05),
            ..TextPatch::default()
        };
        let e = then(&e, set_text(&e, 0, &patch));
        let e = valid(set_crop(&e, Some(0.5), W, H, |_| 0.02).expect("a crop"));
        let frame = crop_frame(0.5, W, H);
        assert!((e.texts[0].x - (frame.left + 0.02)).abs() < 1e-6);
        assert!(!e.is_cuts_only());
        let off = set_crop(&e, None, W, H, |_| 0.0).expect("no crop");
        assert_eq!(off.crop_9x16, None);
    }

    #[test]
    fn volume_and_mute_per_lane_are_clamped_to_minus_24_to_plus_12_db() {
        let gain = |gain_db: f64| GainPatch {
            gain_db: Some(gain_db),
            muted: None,
        };
        let e = valid(set_track(&fresh(), TrackId::Discord, gain(-6.0)).expect("a change"));
        let mute = GainPatch {
            gain_db: None,
            muted: Some(true),
        };
        let e = valid(set_track(&e, TrackId::Mic, mute).expect("a change"));
        let e = valid(set_track(&e, TrackId::Game, gain(40.0)).expect("a change"));
        let mix = |id, gain_db, muted| TrackMix { id, gain_db, muted };
        assert_eq!(
            e.tracks,
            [
                mix(TrackId::Game, 12, false),
                mix(TrackId::Discord, -6, false),
                mix(TrackId::Mic, 0, true),
            ]
        );
        assert!(!e.is_cuts_only());
        assert!(!has_edits(&fresh(), DURATION));
        assert!(has_edits(&e, DURATION));
    }

    #[test]
    fn an_old_clip_has_the_mix_lane() {
        let patch = GainPatch {
            gain_db: Some(-30.0),
            muted: Some(true),
        };
        let e = valid(set_mix(&new_edits(DURATION, &[]), patch).expect("a change"));
        assert_eq!((e.mix_gain_db, e.mix_muted), (-24, true));
    }

    #[test]
    fn a_gain_rounds_a_half_up_like_the_svelte_app() {
        let patch = GainPatch {
            gain_db: Some(-6.5),
            muted: None,
        };
        let e = set_track(&fresh(), TrackId::Game, patch).expect("a change");
        assert_eq!(track_mix(&e, TrackId::Game).gain_db, -6);
    }

    #[test]
    fn each_edit_is_one_step_a_drag_is_one_step_and_redo_goes_forward_again() {
        let mut history = EditHistory::new(800);
        let a = fresh();
        let b = split(&a, 20_000);
        history.push(a.clone(), None, 0);
        let gain = |gain_db: f64| GainPatch {
            gain_db: Some(gain_db),
            muted: None,
        };
        let c = set_track(&b, TrackId::Game, gain(-1.0)).expect("a change");
        history.push(b.clone(), Some("gain-0"), 100);
        let d = set_track(&c, TrackId::Game, gain(-2.0)).expect("a change");
        history.push(c, Some("gain-0"), 200);
        assert_eq!(history.undo(&d).as_ref(), Some(&b));
        assert_eq!(history.undo(&b).as_ref(), Some(&a));
        assert_eq!(history.undo(&a), None);
        assert_eq!(history.redo(&a).as_ref(), Some(&b));
        assert_eq!(history.redo(&b).as_ref(), Some(&d));
        assert!(!history.can_redo());
        assert!(history.can_undo());
    }

    #[test]
    fn the_export_gets_the_edits_and_the_prediction_length_is_the_export_length() {
        let backend = MockBackend::new();
        let filter = ClipFilter::default();
        let source = backend
            .list_clips(&filter)
            .unwrap()
            .into_iter()
            .map(|c| c.meta)
            .find(|c| c.duration_ms == DURATION)
            .expect("a clip of 60 s");
        let e = split(&fresh(), 30_000);
        let e = then(&e, set_speed(&e, 40_000.0, Speed::Half));
        let e = then(
            &e,
            set_crop(&e, Some(0.5), source.width, source.height, |_| 0.0),
        );
        let request = ExportPredictionRequest {
            source_width: source.width,
            source_height: source.height,
            source_fps: source.fps,
            source_bytes: source.bytes,
            source_duration_ms: DURATION,
            keyframe_copy: false,
            edits: e.clone(),
            target: ExportTarget::Original,
            audio_bitrate: 128_000,
        };
        let prediction = predict_export_budget(
            &request,
            EncodeProfile::Fluid.encoding(true),
            &ExportSettings::default(),
        )
        .unwrap();
        assert_eq!(prediction.output_ms, e.output_ms());
        assert_eq!(
            prediction.output.width,
            crop_width(source.width, source.height)
        );
        let export = |edits: ClipEdits| ExportRequest {
            clip_path: source.path.clone(),
            edits,
            target: ExportTarget::Fit50Mb,
            copy_to_clipboard: false,
            keyframe_copy: false,
            output: ExportOutput::SaveAsNew,
        };
        let task = ExportTask {
            request: export(e.clone()),
            settings: backend.read_config().unwrap(),
        };
        let made = backend
            .run_export(&task, &|_| {}, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(made.meta.duration_ms, 90_000);
        let error = backend
            .check_export(&export(ClipEdits { end_ms: 0, ..e }))
            .unwrap_err()
            .to_string();
        assert!(error.contains("handles"), "{error}");
    }
}
