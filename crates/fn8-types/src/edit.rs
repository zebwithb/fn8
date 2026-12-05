//! The edits of one clip in the editor (design v2.1: `design/v2/spec.md` sections 6.8 to 6.13
//! and 13.4). The UI makes them (WP-U3), the library stores them with the clip, and the export
//! applies them (WP-X2).
//!
//! All times are clip times in milliseconds: the time in the source file, before any speed.
//!
//! Owner direction (2026-12-04): "in the editor is it possible to do more eidting", with cuts,
//! volume and mute for each track, speed, 9:16 crop and text; (2026-12-05) "the smooth demo is
//! nice" (the `smooth` export).

use serde::{Deserialize, Serialize};

use crate::tracks::TrackId;

/// The shortest part that a split makes (`design/v2/spec.md` section 6.9).
pub const MIN_PART_MS: u32 = 100;
/// The shortest text item (section 6.12 rule 9).
pub const MIN_TEXT_MS: u32 = 500;
/// The volume range of a track lane in dB (section 6.13 rule 3).
pub const GAIN_DB_MIN: i8 = -24;
/// The volume range of a track lane in dB (section 6.13 rule 3).
pub const GAIN_DB_MAX: i8 = 12;

/// The speed of one part (section 6.10).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Speed {
    #[serde(rename = "0.5x")]
    Half,
    #[default]
    #[serde(rename = "1x")]
    Normal,
    #[serde(rename = "2x")]
    Double,
    #[serde(rename = "4x")]
    Quadruple,
}

impl Speed {
    /// The play speed: 0.5, 1, 2 or 4.
    pub const fn factor(self) -> f64 {
        match self {
            Speed::Half => 0.5,
            Speed::Normal => 1.0,
            Speed::Double => 2.0,
            Speed::Quadruple => 4.0,
        }
    }

    /// The length in the export of `clip_ms` of clip time at this speed, rounded to whole ms.
    pub fn output_ms(self, clip_ms: u32) -> u32 {
        (f64::from(clip_ms) / self.factor()).round() as u32
    }
}

/// One part between two splits (or the clip ends).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub start_ms: u32,
    pub end_ms: u32,
    /// The export drops this part (section 6.9).
    pub removed: bool,
    pub speed: Speed,
}

/// The size of a text item: a part of the export picture height (section 6.12 rule 4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSize {
    /// 5% of the picture height.
    S,
    /// 8% of the picture height.
    #[default]
    M,
    /// 12% of the picture height.
    L,
}

impl TextSize {
    /// The text height as a part of the export picture height.
    pub const fn height_fraction(self) -> f64 {
        match self {
            TextSize::S => 0.05,
            TextSize::M => 0.08,
            TextSize::L => 0.12,
        }
    }
}

/// One line of text on the video (section 6.12): Cascadia Mono Bold, white, black edge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextItem {
    pub start_ms: u32,
    pub end_ms: u32,
    pub text: String,
    /// The center of the text, as a part of the export picture width (0.0 left, 1.0 right).
    pub x: f64,
    /// The center of the text, as a part of the export picture height (0.0 top, 1.0 bottom).
    pub y: f64,
    pub size: TextSize,
}

/// The volume and mute of one track lane (section 6.13).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackMix {
    pub id: TrackId,
    /// From [`GAIN_DB_MIN`] to [`GAIN_DB_MAX`], in steps of 1 dB. 0 = as recorded.
    pub gain_db: i8,
    pub muted: bool,
}

/// All edits of one clip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipEdits {
    /// The start handle.
    pub start_ms: u32,
    /// The end handle (exclusive).
    pub end_ms: u32,
    /// The parts, in order, from 0 to the clip length without gaps. One part means no split.
    pub parts: Vec<Part>,
    /// The 9:16 crop (section 6.11): the left edge of the frame as a part of the free width
    /// (0.0 left, 0.5 center, 1.0 right). `None` = the whole picture.
    pub crop_9x16: Option<f64>,
    /// Text items, ordered by start, not overlapping in time.
    pub texts: Vec<TextItem>,
    /// The lanes of a clip with separate tracks. Empty = the clip sound as recorded (an old
    /// clip with one `Mix` lane uses `mix_gain_db` and `mix_muted` instead).
    pub tracks: Vec<TrackMix>,
    /// The volume of the `Mix` lane of a clip without separate tracks.
    pub mix_gain_db: i8,
    /// The mute of the `Mix` lane of a clip without separate tracks.
    pub mix_muted: bool,
    /// Smooth motion on export: RIFE 4x interpolation, then a 4-frame blend back to the clip
    /// rate (`docs/research/smooth-motion.md`).
    pub smooth: bool,
}

/// One range of clip time that the export keeps, with its speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptSegment {
    pub start_ms: u32,
    pub end_ms: u32,
    pub speed: Speed,
}

/// Why a [`ClipEdits`] value is not valid for a clip.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("the parts do not cover the clip from 0 to {duration_ms} ms without gaps")]
    Parts { duration_ms: u32 },
    #[error("a part is shorter than {MIN_PART_MS} ms")]
    ShortPart,
    #[error("the start and end handles are outside the clip or in the wrong order")]
    Handles,
    #[error("the export keeps nothing")]
    Empty,
    #[error("text item {index}: {reason}")]
    Text { index: usize, reason: &'static str },
    #[error("a volume is outside {GAIN_DB_MIN} to {GAIN_DB_MAX} dB")]
    Gain,
    #[error("track {0:?} appears twice")]
    DuplicateTrack(TrackId),
    #[error("the crop position is outside 0.0 to 1.0")]
    Crop,
}

impl ClipEdits {
    /// No edits: the whole clip, one part at 1x, no crop, no text, every track as recorded.
    pub fn new(duration_ms: u32) -> Self {
        ClipEdits {
            start_ms: 0,
            end_ms: duration_ms,
            parts: vec![Part {
                start_ms: 0,
                end_ms: duration_ms,
                removed: false,
                speed: Speed::Normal,
            }],
            crop_9x16: None,
            texts: Vec::new(),
            tracks: Vec::new(),
            mix_gain_db: 0,
            mix_muted: false,
            smooth: false,
        }
    }

    /// Checks the rules of `design/v2/spec.md` section 6 for a clip of `duration_ms`.
    pub fn validate(&self, duration_ms: u32) -> Result<(), EditError> {
        let mut at = 0;
        for part in &self.parts {
            if part.start_ms != at || part.end_ms <= part.start_ms {
                return Err(EditError::Parts { duration_ms });
            }
            if part.end_ms - part.start_ms < MIN_PART_MS && self.parts.len() > 1 {
                return Err(EditError::ShortPart);
            }
            at = part.end_ms;
        }
        if at != duration_ms {
            return Err(EditError::Parts { duration_ms });
        }
        if self.start_ms >= self.end_ms || self.end_ms > duration_ms {
            return Err(EditError::Handles);
        }
        if self.kept_segments().is_empty() {
            return Err(EditError::Empty);
        }
        if self.crop_9x16.is_some_and(|x| !(0.0..=1.0).contains(&x)) {
            return Err(EditError::Crop);
        }
        let mut previous_end = 0;
        for (index, text) in self.texts.iter().enumerate() {
            let fail = |reason| Err(EditError::Text { index, reason });
            if text.end_ms > duration_ms || text.end_ms < text.start_ms + MIN_TEXT_MS {
                return fail("its time is outside the clip or shorter than 0.5 s");
            }
            if index > 0 && text.start_ms < previous_end {
                return fail("it overlaps the text item before it");
            }
            if !(0.0..=1.0).contains(&text.x) || !(0.0..=1.0).contains(&text.y) {
                return fail("its position is outside the picture");
            }
            if text.text.trim().is_empty() || text.text.contains('\n') {
                return fail("it has no text or more than one line");
            }
            previous_end = text.end_ms;
        }
        let gain_ok = |g: i8| (GAIN_DB_MIN..=GAIN_DB_MAX).contains(&g);
        if !gain_ok(self.mix_gain_db) || self.tracks.iter().any(|t| !gain_ok(t.gain_db)) {
            return Err(EditError::Gain);
        }
        for (i, track) in self.tracks.iter().enumerate() {
            if self.tracks[..i].iter().any(|t| t.id == track.id) {
                return Err(EditError::DuplicateTrack(track.id));
            }
        }
        Ok(())
    }

    /// The ranges the export keeps: each part that is not removed, cut to the handles.
    /// Neighbor parts with the same speed join into one range, so a split alone cuts nothing.
    pub fn kept_segments(&self) -> Vec<KeptSegment> {
        let mut kept: Vec<KeptSegment> = Vec::new();
        for part in self.parts.iter().filter(|p| !p.removed) {
            let start_ms = part.start_ms.max(self.start_ms);
            let end_ms = part.end_ms.min(self.end_ms);
            if start_ms >= end_ms {
                continue;
            }
            match kept.last_mut() {
                Some(last) if last.end_ms == start_ms && last.speed == part.speed => {
                    last.end_ms = end_ms;
                }
                _ => kept.push(KeptSegment {
                    start_ms,
                    end_ms,
                    speed: part.speed,
                }),
            }
        }
        kept
    }

    /// The length of the export in ms, after cuts and speed.
    pub fn output_ms(&self) -> u32 {
        self.kept_segments()
            .iter()
            .map(|s| s.speed.output_ms(s.end_ms - s.start_ms))
            .sum()
    }

    /// True when the export needs only kept ranges at 1x and the source picture and sound:
    /// the edits that `Save copy` (a keyframe copy) can make.
    pub fn is_cuts_only(&self) -> bool {
        self.kept_segments()
            .iter()
            .all(|s| s.speed == Speed::Normal)
            && self.crop_9x16.is_none()
            && self.texts.is_empty()
            && self.tracks.iter().all(|t| t.gain_db == 0 && !t.muted)
            && self.mix_gain_db == 0
            && !self.mix_muted
            && !self.smooth
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(start_ms: u32, end_ms: u32, removed: bool, speed: Speed) -> Part {
        Part {
            start_ms,
            end_ms,
            removed,
            speed,
        }
    }

    fn edits(parts: Vec<Part>) -> ClipEdits {
        ClipEdits {
            parts,
            ..ClipEdits::new(30_000)
        }
    }

    #[test]
    fn no_edits_keep_the_whole_clip_and_allow_a_keyframe_copy() {
        let e = ClipEdits::new(30_000);
        assert_eq!(e.validate(30_000), Ok(()));
        assert_eq!(e.output_ms(), 30_000);
        assert!(e.is_cuts_only());
    }

    #[test]
    fn a_split_alone_cuts_nothing_and_removed_parts_drop_out() {
        let split = edits(vec![
            part(0, 10_000, false, Speed::Normal),
            part(10_000, 30_000, false, Speed::Normal),
        ]);
        assert_eq!(
            split.kept_segments(),
            vec![KeptSegment {
                start_ms: 0,
                end_ms: 30_000,
                speed: Speed::Normal
            }]
        );
        let cut = edits(vec![
            part(0, 10_000, false, Speed::Normal),
            part(10_000, 16_000, true, Speed::Normal),
            part(16_000, 30_000, false, Speed::Normal),
        ]);
        assert_eq!(cut.output_ms(), 24_000);
        assert_eq!(cut.kept_segments().len(), 2);
        assert!(cut.is_cuts_only());
    }

    #[test]
    fn handles_trim_and_speed_changes_the_export_length() {
        let mut e = edits(vec![
            part(0, 10_000, false, Speed::Double),
            part(10_000, 20_000, false, Speed::Normal),
            part(20_000, 30_000, false, Speed::Half),
        ]);
        e.start_ms = 2_000;
        e.end_ms = 26_000;
        // 8 s at 2x + 10 s at 1x + 6 s at 0.5x = 4 + 10 + 12 s.
        assert_eq!(e.output_ms(), 26_000);
        assert!(!e.is_cuts_only());
    }

    #[test]
    fn invalid_edits_name_the_rule() {
        let gap = edits(vec![
            part(0, 10_000, false, Speed::Normal),
            part(11_000, 30_000, false, Speed::Normal),
        ]);
        assert_eq!(
            gap.validate(30_000),
            Err(EditError::Parts {
                duration_ms: 30_000
            })
        );
        let all_removed = edits(vec![part(0, 30_000, true, Speed::Normal)]);
        assert_eq!(all_removed.validate(30_000), Err(EditError::Empty));
        let mut loud = ClipEdits::new(30_000);
        loud.tracks.push(TrackMix {
            id: TrackId::Game,
            gain_db: 13,
            muted: false,
        });
        assert_eq!(loud.validate(30_000), Err(EditError::Gain));
        let mut twice = ClipEdits::new(30_000);
        let mic = TrackMix {
            id: TrackId::Mic,
            gain_db: 0,
            muted: true,
        };
        twice.tracks = vec![mic, mic];
        assert_eq!(
            twice.validate(30_000),
            Err(EditError::DuplicateTrack(TrackId::Mic))
        );
        let mut overlap = ClipEdits::new(30_000);
        let text = |start_ms, end_ms| TextItem {
            start_ms,
            end_ms,
            text: "FINALLY".into(),
            x: 0.5,
            y: 0.7,
            size: TextSize::M,
        };
        overlap.texts = vec![text(1_000, 4_000), text(3_000, 6_000)];
        assert!(matches!(
            overlap.validate(30_000),
            Err(EditError::Text { index: 1, .. })
        ));
    }

    #[test]
    fn wire_names_match_the_ui_labels() {
        let mut e = ClipEdits::new(1_000);
        e.parts[0].speed = Speed::Half;
        e.crop_9x16 = Some(0.5);
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["parts"][0]["speed"], "0.5x");
        assert_eq!(serde_json::to_value(TextSize::L).unwrap(), "l");
        assert_eq!(serde_json::from_value::<ClipEdits>(json).unwrap(), e);
    }
}
