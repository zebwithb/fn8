//! The edits of one clip in the editor (design v2.1: `design/v2/spec.md` sections 6.8 to 6.13
//! and 13.4). The UI makes them (WP-U3), the library stores them with the clip, and the export
//! applies them (WP-X2).
//!
//! All times are clip times in milliseconds: the time in the source file, before any speed.
//!
//! Owner direction (2026-12-04): "in the editor is it possible to do more eidting", with cuts,
//! volume and mute for each track, speed, 9:16 crop and text; (2026-12-05) "the smooth demo is
//! nice" (the `smooth` export); (2026-12-06) "asr speech transcription locally hosted
//! customisable subtitles" (the `subtitles`, `design/v2/spec.md` section 18, WP-SB2).

use serde::{Deserialize, Serialize};

use crate::tracks::TrackId;

/// The shortest part that a split makes (`design/v2/spec.md` section 6.9).
pub const MIN_PART_MS: u32 = 100;
/// The shortest text item (section 6.12 rule 9).
pub const MIN_TEXT_MS: u32 = 500;
/// The shortest subtitle line (section 18.3 rule 5).
pub const MIN_LINE_MS: u32 = 500;
/// The volume range of a track lane in dB (section 6.13 rule 3).
pub const GAIN_DB_MIN: i8 = -24;
/// The volume range of a track lane in dB (section 6.13 rule 3).
pub const GAIN_DB_MAX: i8 = 12;
/// The font of new subtitles and the font that replaces a font that is not on the PC
/// (section 18.8 rule 10).
pub const DEFAULT_SUBTITLE_FONT: &str = "Cascadia Mono";
/// The text color of new subtitles: White.
pub const DEFAULT_SUBTITLE_COLOR: &str = "#FFFFFF";
/// The highlight color of new subtitles: Yellow.
pub const DEFAULT_SUBTITLE_HIGHLIGHT: &str = "#FFE600";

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

/// The voice track that a subtitle line comes from (section 18.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceTrack {
    /// The `Mic` track of the tracks file.
    Mic,
    /// The `Discord` track of the tracks file.
    Discord,
    /// The sound of an old clip without a tracks file: the first audio track of the clip, with
    /// the game sound in it.
    Mix,
}

impl VoiceTrack {
    /// The track of the tracks file, or `None` for [`VoiceTrack::Mix`].
    pub const fn track_id(self) -> Option<TrackId> {
        match self {
            VoiceTrack::Mic => Some(TrackId::Mic),
            VoiceTrack::Discord => Some(TrackId::Discord),
            VoiceTrack::Mix => None,
        }
    }
}

/// The 2 looks of the subtitles (section 18.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleKind {
    /// `Line`: the whole line, in 1 or 2 rows at a time.
    #[default]
    Line,
    /// `Word pop`: 1 to 3 large words, the current word in the highlight color.
    Pop,
}

impl SubtitleKind {
    /// The position of the block when the user set none: the center of its bottom edge.
    pub const fn default_position(self) -> SubtitlePosition {
        match self {
            SubtitleKind::Line => SubtitlePosition { x: 0.5, y: 0.92 },
            SubtitleKind::Pop => SubtitlePosition { x: 0.5, y: 0.72 },
        }
    }
}

/// The size of the subtitles (section 18.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubtitleSize {
    /// `Line` 4%, `Word pop` 8% of the picture height.
    S,
    /// `Line` 5.5%, `Word pop` 11% of the picture height.
    #[default]
    M,
    /// `Line` 7%, `Word pop` 14% of the picture height.
    L,
}

impl SubtitleSize {
    /// The text height (the em size) as a part of the export picture height.
    pub const fn height_fraction(self, kind: SubtitleKind) -> f64 {
        match (kind, self) {
            (SubtitleKind::Line, SubtitleSize::S) => 0.04,
            (SubtitleKind::Line, SubtitleSize::M) => 0.055,
            (SubtitleKind::Line, SubtitleSize::L) => 0.07,
            (SubtitleKind::Pop, SubtitleSize::S) => 0.08,
            (SubtitleKind::Pop, SubtitleSize::M) => 0.11,
            (SubtitleKind::Pop, SubtitleSize::L) => 0.14,
        }
    }
}

/// A point of the export picture as parts of its width and height (0.0 to 1.0).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubtitlePosition {
    /// 0.0 left, 1.0 right.
    pub x: f64,
    /// 0.0 top, 1.0 bottom.
    pub y: f64,
}

/// The style of the subtitles of one clip (section 18.8). One style for every line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubtitleStyle {
    /// `Line` or `Word pop`.
    pub kind: SubtitleKind,
    /// `S`, `M` or `L`.
    pub size: SubtitleSize,
    /// A Windows font family. The export uses its bold face, and [`DEFAULT_SUBTITLE_FONT`]
    /// when the family is not on the PC.
    pub font: String,
    /// The text color, `#RRGGBB`.
    pub color: String,
    /// The color of the current word in `Word pop`, `#RRGGBB`.
    pub highlight: String,
    /// The center of the bottom edge of the block. `None`: the default position of `kind`.
    pub position: Option<SubtitlePosition>,
}

impl Default for SubtitleStyle {
    /// The 6 default values of section 18.8: `Line`, `M`, Cascadia Mono, White, Yellow, no
    /// position.
    fn default() -> Self {
        SubtitleStyle {
            kind: SubtitleKind::Line,
            size: SubtitleSize::M,
            font: DEFAULT_SUBTITLE_FONT.into(),
            color: DEFAULT_SUBTITLE_COLOR.into(),
            highlight: DEFAULT_SUBTITLE_HIGHLIGHT.into(),
            position: None,
        }
    }
}

impl SubtitleStyle {
    /// The position of the block: the one that the user set, else the default of the kind.
    pub fn block_position(&self) -> SubtitlePosition {
        self.position.unwrap_or(self.kind.default_position())
    }
}

/// The red, green and blue values of a `#RRGGBB` color, or `None` for any other text.
pub fn parse_hex_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// One word of a subtitle line, with the time that the model found for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleWord {
    /// The word with its punctuation, for example `shot.`.
    pub text: String,
    /// Clip time of the start of the word.
    pub start_ms: u32,
    /// Clip time of the end of the word.
    pub end_ms: u32,
}

/// One subtitle: words that show together (section 18.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleLine {
    /// Clip time when the line shows.
    pub start_ms: u32,
    /// Clip time when the line goes away (exclusive).
    pub end_ms: u32,
    /// The words, in the order of time, each inside the line.
    pub words: Vec<SubtitleWord>,
    /// The track of the voice. A muted track hides the line (section 18.6 rule 10).
    pub track: VoiceTrack,
}

impl SubtitleLine {
    /// The words with 1 space between them.
    pub fn text(&self) -> String {
        let words: Vec<&str> = self.words.iter().map(|w| w.text.as_str()).collect();
        words.join(" ")
    }
}

/// The subtitles of a clip: an edit like the others (section 18.13 rule 1). Stored edits of
/// earlier builds can have a `language` key: it loads and is ignored (Parakeet finds the
/// language by itself).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subtitles {
    /// The style of every line.
    pub style: SubtitleStyle,
    /// The lines, in the order of time, not overlapping.
    pub lines: Vec<SubtitleLine>,
}

/// What the speech model found for a clip (section 18.3 rule 4). The library keeps it with the
/// clip, outside the edits, so `Start` after `Remove subtitles` or `Reset edits` brings the
/// lines back without a model run. Transcripts of earlier builds can have the keys `language`
/// and `detected_language`: they load and are ignored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transcript {
    /// The lines of the voice tracks, in the order of time, not overlapping. Empty: the model
    /// found no speech (`No speech`).
    pub lines: Vec<SubtitleLine>,
    /// The voice tracks that the job transcribed.
    pub tracks: Vec<VoiceTrack>,
}

impl Transcript {
    /// The subtitles of this transcript with `style`, or `None` when it has no line.
    pub fn subtitles(&self, style: SubtitleStyle) -> Option<Subtitles> {
        (!self.lines.is_empty()).then(|| Subtitles {
            style,
            lines: self.lines.clone(),
        })
    }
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
    /// The subtitles that the export burns into the picture (section 18). `None`: no
    /// subtitles. Stored edits of earlier builds have no such key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitles: Option<Subtitles>,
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
    #[error("subtitle line {index}: {reason}")]
    SubtitleLine { index: usize, reason: &'static str },
    #[error("the subtitle style: {0}")]
    SubtitleStyle(&'static str),
}

/// Checks the rules of subtitle lines (section 18.3) for a clip of `duration_ms`: each line
/// inside the clip, at least [`MIN_LINE_MS`] long, after the line before it, with 1 word or
/// more, and each word with text, inside its line, after the word before it.
pub fn validate_lines(lines: &[SubtitleLine], duration_ms: u32) -> Result<(), EditError> {
    let mut previous_end = 0;
    for (index, line) in lines.iter().enumerate() {
        let fail = |reason| Err(EditError::SubtitleLine { index, reason });
        if line.end_ms > duration_ms || line.end_ms < line.start_ms + MIN_LINE_MS {
            return fail("its time is outside the clip or shorter than 0.5 s");
        }
        if line.start_ms < previous_end {
            return fail("it overlaps the line before it");
        }
        if line.words.is_empty() {
            return fail("it has no words");
        }
        let mut word_start = line.start_ms;
        for word in &line.words {
            if word.text.trim().is_empty() || word.text.contains(char::is_whitespace) {
                return fail("a word is empty or has a space");
            }
            if word.start_ms < word_start
                || word.end_ms < word.start_ms
                || word.end_ms > line.end_ms
            {
                return fail("a word is outside its line or before the word before it");
            }
            word_start = word.start_ms;
        }
        previous_end = line.end_ms;
    }
    Ok(())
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
            subtitles: None,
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
        if let Some(subtitles) = &self.subtitles {
            validate_lines(&subtitles.lines, duration_ms)?;
            if subtitles.lines.is_empty() {
                return Err(EditError::SubtitleStyle("subtitles without lines"));
            }
            let style = &subtitles.style;
            if parse_hex_color(&style.color).is_none()
                || parse_hex_color(&style.highlight).is_none()
            {
                return Err(EditError::SubtitleStyle("a color is not #RRGGBB"));
            }
            if style.font.trim().is_empty() {
                return Err(EditError::SubtitleStyle("no font"));
            }
            if style
                .position
                .is_some_and(|p| !(0.0..=1.0).contains(&p.x) || !(0.0..=1.0).contains(&p.y))
            {
                return Err(EditError::SubtitleStyle(
                    "the position is outside the picture",
                ));
            }
        }
        Ok(())
    }

    /// True when the lane of `track` is muted: the `Mix` lane of an old clip, or the lane of
    /// the `Mic` or `Discord` track.
    pub fn track_muted(&self, track: VoiceTrack) -> bool {
        match track.track_id() {
            None => self.mix_muted,
            Some(id) => self.tracks.iter().any(|t| t.id == id && t.muted),
        }
    }

    /// The subtitle lines that the picture shows: each line whose track is not muted
    /// (section 18.6 rule 10). A line in a removed part or outside the handles has no frame
    /// in the export, so the cuts need no rule here.
    pub fn shown_lines(&self) -> impl Iterator<Item = &SubtitleLine> {
        self.subtitles
            .iter()
            .flat_map(|s| s.lines.iter())
            .filter(|line| !self.track_muted(line.track))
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
    /// the edits that `Save copy` (a keyframe copy) can make. Subtitles need a re-encode
    /// (section 18.13 rule 5).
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
            && self.subtitles.is_none()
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

    fn word(text: &str, start_ms: u32, end_ms: u32) -> SubtitleWord {
        SubtitleWord {
            text: text.into(),
            start_ms,
            end_ms,
        }
    }

    fn line(start_ms: u32, end_ms: u32, track: VoiceTrack) -> SubtitleLine {
        SubtitleLine {
            start_ms,
            end_ms,
            words: vec![word("gg", start_ms, start_ms + 200)],
            track,
        }
    }

    fn with_lines(lines: Vec<SubtitleLine>) -> ClipEdits {
        ClipEdits {
            subtitles: Some(Subtitles {
                style: SubtitleStyle::default(),
                lines,
            }),
            ..ClipEdits::new(30_000)
        }
    }

    /// Stored edits of earlier builds have no `subtitles` key: they load with `None`, and
    /// edits without subtitles write no key, so their JSON stays the same.
    #[test]
    fn stored_edits_without_subtitles_load_and_write_unchanged() {
        let old = r#"{"start_ms":0,"end_ms":1000,"parts":[{"start_ms":0,"end_ms":1000,
            "removed":false,"speed":"2x"}],"crop_9x16":0.25,"texts":[],"tracks":[],
            "mix_gain_db":3,"mix_muted":false,"smooth":true}"#;
        let edits: ClipEdits = serde_json::from_str(old).unwrap();
        assert_eq!(edits.subtitles, None);
        assert_eq!(edits.parts[0].speed, Speed::Double);
        assert_eq!(edits.crop_9x16, Some(0.25));
        assert_eq!(edits.mix_gain_db, 3);
        assert!(edits.smooth);
        let json = serde_json::to_value(&edits).unwrap();
        assert!(json.get("subtitles").is_none());
    }

    /// Stored edits and transcripts of the builds with a language (WP-SB2) load: the keys
    /// `language` and `detected_language` are ignored, and a write leaves them out.
    #[test]
    fn stored_language_keys_load_and_go_away() {
        let old = r##"{"start_ms":0,"end_ms":3000,"parts":[{"start_ms":0,"end_ms":3000,
            "removed":false,"speed":"1x"}],"crop_9x16":null,"texts":[],"tracks":[],
            "mix_gain_db":-2,"mix_muted":false,"smooth":false,"subtitles":{"style":{
            "kind":"pop","size":"l","font":"Impact","color":"#33E0FF","highlight":"#FF4D4D",
            "position":{"x":0.25,"y":0.5}},"lines":[{"start_ms":1000,"end_ms":2000,"words":[
            {"text":"gg","start_ms":1000,"end_ms":1200}],"track":"mic"}],"language":"nl"}}"##;
        let edits: ClipEdits = serde_json::from_str(old).unwrap();
        assert_eq!(edits.mix_gain_db, -2);
        let subs = edits.subtitles.as_ref().unwrap();
        assert_eq!(subs.style.kind, SubtitleKind::Pop);
        assert_eq!(subs.style.font, "Impact");
        assert_eq!(subs.lines[0].text(), "gg");
        assert_eq!(edits.validate(3_000), Ok(()));
        let json = serde_json::to_value(&edits).unwrap();
        assert!(json["subtitles"].get("language").is_none(), "{json}");

        let transcript: Transcript = serde_json::from_str(
            r#"{"lines":[],"language":"auto","detected_language":null,"tracks":["mic","discord"]}"#,
        )
        .unwrap();
        assert_eq!(
            transcript.tracks,
            vec![VoiceTrack::Mic, VoiceTrack::Discord]
        );
        let json = serde_json::to_value(&transcript).unwrap();
        assert!(json.get("language").is_none() && json.get("detected_language").is_none());
    }

    #[test]
    fn subtitles_need_a_reencode_and_a_muted_track_hides_its_lines() {
        let mut e = with_lines(vec![
            line(1_000, 2_000, VoiceTrack::Mic),
            line(2_000, 3_000, VoiceTrack::Discord),
        ]);
        assert_eq!(e.validate(30_000), Ok(()));
        assert!(!e.is_cuts_only());
        assert_eq!(e.shown_lines().count(), 2);
        e.tracks.push(TrackMix {
            id: TrackId::Mic,
            gain_db: 0,
            muted: true,
        });
        let shown: Vec<VoiceTrack> = e.shown_lines().map(|l| l.track).collect();
        assert_eq!(shown, vec![VoiceTrack::Discord]);
        let mut old = with_lines(vec![line(1_000, 2_000, VoiceTrack::Mix)]);
        assert_eq!(old.shown_lines().count(), 1);
        old.mix_muted = true;
        assert_eq!(old.shown_lines().count(), 0);
    }

    #[test]
    fn subtitle_rules_name_the_line() {
        let overlap = with_lines(vec![
            line(1_000, 2_000, VoiceTrack::Mic),
            line(1_900, 3_000, VoiceTrack::Discord),
        ]);
        assert!(matches!(
            overlap.validate(30_000),
            Err(EditError::SubtitleLine { index: 1, .. })
        ));
        let short = with_lines(vec![line(1_000, 1_400, VoiceTrack::Mic)]);
        assert!(matches!(
            short.validate(30_000),
            Err(EditError::SubtitleLine { index: 0, .. })
        ));
        let mut outside = with_lines(vec![line(1_000, 2_000, VoiceTrack::Mic)]);
        outside.subtitles.as_mut().unwrap().lines[0].words[0].end_ms = 2_100;
        assert!(outside.validate(30_000).is_err());
        let mut color = with_lines(vec![line(1_000, 2_000, VoiceTrack::Mic)]);
        color.subtitles.as_mut().unwrap().style.color = "yellow".into();
        assert_eq!(
            color.validate(30_000),
            Err(EditError::SubtitleStyle("a color is not #RRGGBB"))
        );
        assert_eq!(parse_hex_color("#FFE600"), Some([255, 230, 0]));
        assert_eq!(parse_hex_color("#ffe60"), None);
    }

    #[test]
    fn subtitle_wire_names_and_sizes() {
        let e = with_lines(vec![line(1_000, 2_000, VoiceTrack::Discord)]);
        let json = serde_json::to_value(&e).unwrap();
        let subs = &json["subtitles"];
        assert_eq!(subs["style"]["kind"], "line");
        assert_eq!(subs["style"]["size"], "m");
        assert_eq!(subs["style"]["font"], "Cascadia Mono");
        assert_eq!(subs["style"]["position"], serde_json::Value::Null);
        assert_eq!(subs["lines"][0]["track"], "discord");
        assert_eq!(serde_json::to_value(SubtitleKind::Pop).unwrap(), "pop");
        assert_eq!(serde_json::from_value::<ClipEdits>(json).unwrap(), e);
        assert_eq!(SubtitleSize::M.height_fraction(SubtitleKind::Line), 0.055);
        assert_eq!(SubtitleSize::L.height_fraction(SubtitleKind::Pop), 0.14);
        let mut style = SubtitleStyle::default();
        assert_eq!(style.block_position(), SubtitlePosition { x: 0.5, y: 0.92 });
        style.kind = SubtitleKind::Pop;
        assert_eq!(style.block_position(), SubtitlePosition { x: 0.5, y: 0.72 });
    }
}
