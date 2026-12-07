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

/// The most speakers of a clip: the owner and 6 voices of a party (`design/v2/spec.md`
/// section 22). The numbers are 1 to 7, the keys that move a line to a speaker.
pub const MAX_SPEAKERS: u8 = 7;
/// The longest name of a speaker, in characters (section 22.6).
pub const MAX_SPEAKER_NAME: usize = 24;
/// The color of each speaker number at the start (section 22.9): White, Cyan, Green, Pink,
/// Orange, Violet, Red.
pub const SPEAKER_COLORS: [&str; MAX_SPEAKERS as usize] = [
    "#FFFFFF", "#33E0FF", "#5CFF5C", "#FF5CCD", "#FF9A3D", "#B8A1FF", "#FF4D4D",
];
/// A line is sure of its speaker when that speaker covers this part of its words or more, in
/// percent (WP-SB3 rule R1, decision 3 of the integrator).
pub const SURE_SHARE: u8 = 80;
/// The time between the bottoms of the 2 slots of the picture, in text heights (em sizes)
/// (section 22.8 rule 2).
pub const SLOT_GAP_EM: f64 = 1.6;

/// The start color of the speaker `number` (1 to 7).
pub fn speaker_color(number: u8) -> &'static str {
    let index = usize::from(number.clamp(1, MAX_SPEAKERS) - 1);
    SPEAKER_COLORS[index]
}

/// Why fn8 is not sure of the speaker of a line (section 22.18, needs 4 and 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unsure {
    /// The speaker covers less than [`SURE_SHARE`] percent of the words of the line.
    Share,
    /// No speaker segment of the voice split covers a word of the line.
    NoSegment,
    /// The voice split found more voices than a clip has speakers: the line came from a
    /// voice that went to the nearest kept voice (`Speaker limit`).
    Limit,
}

/// One subtitle: words that show together (section 18.3), of one speaker (section 22).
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
    /// The number of the speaker (1 to 7, [`Speaker::number`]). Data of earlier builds has
    /// none: it loads as the speaker of its track ([`default_speaker`]).
    #[serde(default)]
    pub speaker: u8,
    /// Set when fn8 is not sure of the speaker: the line has a dashed bar and shows in the
    /// filter `Unsure`. A move of the line, or the key of its own speaker, makes it sure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsure: Option<Unsure>,
    /// The part of the words, in percent, that the speaker of the voice split covers (rule
    /// R1). `None`: no voice split chose this speaker (a `Mic` line, a line of an earlier
    /// build).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<u8>,
}

impl SubtitleLine {
    /// The words with 1 space between them.
    pub fn text(&self) -> String {
        let words: Vec<&str> = self.words.iter().map(|w| w.text.as_str()).collect();
        words.join(" ")
    }
}

/// The speaker of the lines of `track` when no voice split chose one (section 22.3 rule 5):
/// `Mic` is the owner (1), `Discord` is speaker 2, the `Mix` of an old clip is speaker 1.
pub const fn default_speaker(track: VoiceTrack) -> u8 {
    match track {
        VoiceTrack::Mic | VoiceTrack::Mix => 1,
        VoiceTrack::Discord => 2,
    }
}

/// A person who speaks in the clip (section 22.3). The hidden state and the color are edits
/// of the clip: the export uses them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speaker {
    /// 1 to 7: the key that moves a line to this speaker. It stays with the speaker while the
    /// clip has it.
    pub number: u8,
    /// The name that the user gave, or the name of a recognized voice. `None`: `Speaker` and
    /// the number, and for speaker 1 of the `Mic` track `subtitles.own_name`
    /// ([`Speaker::label`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The color of its lines on the picture, `#RRGGBB`.
    pub color: String,
    /// The lines of this speaker do not show on the picture and in the export.
    #[serde(default)]
    pub hidden: bool,
    /// The track of its voice: `mic` (the owner), `discord`, or the `mix` of an old clip.
    pub source: VoiceTrack,
    /// The ID of the stored voice that gets the voice print of this speaker (a name that the
    /// user typed or took, or a recognized voice). `None`: no voice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// True when fn8 gave the name from a stored voice (`Recognized`); false for a name that
    /// the user typed in this clip.
    #[serde(default)]
    pub recognized: bool,
    /// The voices that the user said this speaker is not (`Not Mira`): fn8 does not give
    /// their names to this speaker in this clip again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_voices: Vec<String>,
    /// The numbers of the speakers of the voice split ([`FoundSpeaker::number`]) whose voice
    /// this speaker has: the key to their voice prints and speech segments in the transcript.
    /// A merge adds the numbers of the merged speaker. Empty: a speaker of `New`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found: Vec<u8>,
}

impl Speaker {
    /// A speaker with no name, no voice and the start color of its number.
    pub fn new(number: u8, source: VoiceTrack) -> Self {
        Speaker {
            number,
            name: None,
            color: speaker_color(number).into(),
            hidden: false,
            source,
            voice: None,
            recognized: false,
            not_voices: Vec::new(),
            found: Vec::new(),
        }
    }

    /// True for the owner of a clip with a `Mic` track: speaker 1 of that track.
    pub fn is_owner(&self) -> bool {
        self.number == 1 && self.source == VoiceTrack::Mic
    }

    /// The name that the screens show: the name, else `own_name` for the owner, else
    /// `Speaker` and the number (section 22.3 rule 3).
    pub fn label(&self, own_name: &str) -> String {
        match &self.name {
            Some(name) => name.clone(),
            None if self.is_owner() => own_name.to_string(),
            None => format!("Speaker {}", self.number),
        }
    }
}

/// The subtitles of a clip: an edit like the others (section 18.13 rule 1). Stored edits of
/// earlier builds can have a `language` key: it loads and is ignored (Parakeet finds the
/// language by itself). Stored edits with no speakers (before section 22) load with the rule
/// of [`Subtitles::from_lines`], so their picture stays the same; the next write stores the
/// speakers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "SubtitlesWire")]
pub struct Subtitles {
    /// The style of every line. `style.color` is the color of the speakers of stored edits of
    /// earlier builds (section 22.3 rule 5); each speaker has its own color.
    pub style: SubtitleStyle,
    /// The lines, in the order of their start. The lines of one speaker do not overlap; the
    /// lines of 2 speakers can (section 22.3 rule 1).
    pub lines: Vec<SubtitleLine>,
    /// The speakers, in the order of their numbers. A speaker with no line can stay until the
    /// editor closes the clip ([`Subtitles::prune_speakers`]).
    pub speakers: Vec<Speaker>,
}

/// The stored form of [`Subtitles`]: `speakers` can be missing.
#[derive(Deserialize)]
struct SubtitlesWire {
    style: SubtitleStyle,
    lines: Vec<SubtitleLine>,
    #[serde(default)]
    speakers: Vec<Speaker>,
}

impl From<SubtitlesWire> for Subtitles {
    fn from(wire: SubtitlesWire) -> Self {
        let mut subtitles = Subtitles {
            style: wire.style,
            lines: wire.lines,
            speakers: wire.speakers,
        };
        subtitles.complete_speakers();
        subtitles
    }
}

impl Subtitles {
    /// Subtitles of `lines` with the rule for lines of earlier builds (section 22.3 rule 5):
    /// a line with no speaker gets the speaker of its track ([`default_speaker`]), and each
    /// speaker that a line names and the list lacks gets the color `style.color`, so the
    /// picture does not change.
    pub fn from_lines(style: SubtitleStyle, lines: Vec<SubtitleLine>) -> Self {
        let mut subtitles = Subtitles {
            style,
            lines,
            speakers: Vec::new(),
        };
        subtitles.complete_speakers();
        subtitles
    }

    /// Gives each line a speaker and each speaker of a line an entry (the rule of
    /// [`Subtitles::from_lines`]), then puts the lines and the speakers in order.
    fn complete_speakers(&mut self) {
        let legacy = self.speakers.is_empty();
        for line in &mut self.lines {
            if line.speaker == 0 || line.speaker > MAX_SPEAKERS {
                line.speaker = default_speaker(line.track);
            }
        }
        for line in &self.lines {
            if self.speaker(line.speaker).is_none() {
                let mut speaker = Speaker::new(line.speaker, line.track);
                if legacy {
                    speaker.color = self.style.color.clone();
                }
                self.speakers.push(speaker);
            }
        }
        self.sort();
    }

    /// Puts the lines in the order of their start (then of the speaker number), and the
    /// speakers in the order of their numbers.
    pub fn sort(&mut self) {
        self.lines.sort_by_key(|l| (l.start_ms, l.speaker));
        self.speakers.sort_by_key(|s| s.number);
    }

    /// The speaker with the number `number`.
    pub fn speaker(&self, number: u8) -> Option<&Speaker> {
        self.speakers.iter().find(|s| s.number == number)
    }

    /// The speaker with the number `number`, to change it.
    pub fn speaker_mut(&mut self, number: u8) -> Option<&mut Speaker> {
        self.speakers.iter_mut().find(|s| s.number == number)
    }

    /// The color of the lines of the speaker `number`: its color, else `style.color`.
    pub fn color_of(&self, number: u8) -> &str {
        self.speaker(number)
            .map_or(self.style.color.as_str(), |s| s.color.as_str())
    }

    /// True when the speaker `number` is hidden on the picture.
    pub fn is_hidden(&self, number: u8) -> bool {
        self.speaker(number).is_some_and(|s| s.hidden)
    }

    /// Removes each speaker with no line, except the owner (speaker 1 of the `Mic` track):
    /// the editor closed the clip (section 22.6 rule 3).
    pub fn prune_speakers(&mut self) {
        let lines = &self.lines;
        self.speakers
            .retain(|s| s.is_owner() || lines.iter().any(|l| l.speaker == s.number));
    }
}

/// One part of the time in which a speaker of the voice split speaks (section 22.18, need 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeakerSegment {
    /// Clip time of the start.
    pub start_ms: u32,
    /// Clip time of the end (exclusive).
    pub end_ms: u32,
    /// The number of the speaker ([`FoundSpeaker::number`]).
    pub speaker: u8,
}

/// One speaker that the voice split found, with its voice print.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FoundSpeaker {
    /// The number that the split gave it: 1 for the owner of the `Mic` track, 2 to 7 for the
    /// voices of `Discord` in the order of their first line, 1 to 7 in a `Mix` track.
    pub number: u8,
    /// The track of the voice.
    pub track: VoiceTrack,
    /// The time in which it speaks, in milliseconds.
    pub speech_ms: u32,
    /// The voice print: the speaker embedding of its own speech (CAM++, 512 values). No
    /// sound. Empty when the speech was too short for a print.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub print: Vec<f32>,
    /// The stored voice that fn8 recognized in it (`Recognized`), with the name and the color
    /// of that voice at the time of the split.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<RecognizedVoice>,
}

/// A stored voice that the split gave to a speaker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecognizedVoice {
    /// The ID of the voice.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its color, `#RRGGBB`.
    pub color: String,
    /// The cosine similarity of the prints, in percent (55 or more).
    pub similarity: u8,
}

/// The result of the voice split of a clip (section 22.11).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VoiceSplit {
    /// The count of the voices that the split found in the `Discord` (or `Mix`) track, before
    /// the limit of 6 (7 in `Mix`). More than the limit: the info bar `Speaker limit`.
    pub voices_found: u32,
    /// The speakers, in the order of their numbers. The owner of a `Mic` track is speaker 1.
    pub speakers: Vec<FoundSpeaker>,
    /// The times in which each speaker speaks, in the order of their start.
    pub segments: Vec<SpeakerSegment>,
}

/// What the speech model and the voice split found for a clip (section 18.3 rule 4, section
/// 22.18 need 6). The library keeps it with the clip, outside the edits, so `Start` after
/// `Remove subtitles` or `Reset edits` brings the lines back with their speakers without a
/// model run. Transcripts of earlier builds can have the keys `language` and
/// `detected_language`: they load and are ignored. Their lines load with the speaker of their
/// track ([`default_speaker`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "TranscriptWire")]
pub struct Transcript {
    /// The lines of the voice tracks, in the order of their start; the lines of one speaker
    /// do not overlap. Empty: the model found no speech (`No speech`).
    pub lines: Vec<SubtitleLine>,
    /// The voice tracks that the job transcribed.
    pub tracks: Vec<VoiceTrack>,
    /// The voice split. `None`: no split ran (no voice model, a failed split, a transcript of
    /// an earlier build): `Not split` for a clip with a `Discord` or `Mix` track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<VoiceSplit>,
}

/// The stored form of [`Transcript`].
#[derive(Deserialize)]
struct TranscriptWire {
    lines: Vec<SubtitleLine>,
    tracks: Vec<VoiceTrack>,
    #[serde(default)]
    split: Option<VoiceSplit>,
}

impl From<TranscriptWire> for Transcript {
    fn from(wire: TranscriptWire) -> Self {
        let mut lines = wire.lines;
        for line in &mut lines {
            if line.speaker == 0 || line.speaker > MAX_SPEAKERS {
                line.speaker = default_speaker(line.track);
            }
        }
        Transcript {
            lines,
            tracks: wire.tracks,
            split: wire.split,
        }
    }
}

impl Transcript {
    /// True when the clip has a `Discord` or `Mix` track that no voice split went through:
    /// the info bar `Not split`.
    pub fn needs_split(&self) -> bool {
        self.split.is_none()
            && self
                .tracks
                .iter()
                .any(|t| matches!(t, VoiceTrack::Discord | VoiceTrack::Mix))
    }

    /// The speakers of new subtitles: one for each speaker of a line, and the owner of a
    /// `Mic` track also with no line. A recognized speaker gets the name, the color and the
    /// voice of its stored voice; each other speaker the color of its number.
    pub fn speakers(&self) -> Vec<Speaker> {
        let mut speakers: Vec<Speaker> = Vec::new();
        let found = self.split.as_ref().map_or(&[][..], |s| &s.speakers[..]);
        let mut add = |number: u8, track: VoiceTrack| {
            if speakers.iter().any(|s| s.number == number) {
                return;
            }
            let mut speaker = Speaker::new(number, track);
            if let Some(f) = found.iter().find(|f| f.number == number) {
                speaker.source = f.track;
                speaker.found = vec![number];
                if let Some(voice) = &f.voice {
                    speaker.name = (!(speaker.is_owner())).then(|| voice.name.clone());
                    speaker.color = voice.color.clone();
                    speaker.voice = Some(voice.id.clone());
                    speaker.recognized = !speaker.is_owner();
                }
            }
            speakers.push(speaker);
        };
        if self.tracks.contains(&VoiceTrack::Mic) {
            add(1, VoiceTrack::Mic);
        }
        for line in &self.lines {
            add(line.speaker, line.track);
        }
        speakers.sort_by_key(|s| s.number);
        speakers
    }

    /// The subtitles of this transcript with `style` and its speakers
    /// ([`Transcript::speakers`]), or `None` when it has no line.
    pub fn subtitles(&self, style: SubtitleStyle) -> Option<Subtitles> {
        (!self.lines.is_empty()).then(|| {
            let mut subtitles = Subtitles {
                style,
                lines: self.lines.clone(),
                speakers: self.speakers(),
            };
            subtitles.sort();
            subtitles
        })
    }
}

/// One slot of the picture (section 22.8): `lower` at the position of the style, `upper` 1.6
/// text heights above it (below it when the block is at the top of the picture).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    /// The slot at the position of the style.
    Lower,
    /// The second slot, for a line that starts while a line of a different speaker shows.
    Upper,
}

/// A line that the picture shows, with its slot and its time on the picture
/// ([`ClipEdits::placed_lines`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacedLine {
    /// The index of the line in `Subtitles::lines`.
    pub line: usize,
    /// Its slot, for its whole time.
    pub slot: Slot,
    /// Clip time when it shows: the start of the line, or later for a third line that waited
    /// for a free slot.
    pub start_ms: u32,
    /// Clip time when it goes away: the end of the line.
    pub end_ms: u32,
    /// True when it shares its time with a different placed line: in `Line` it shows 1 row
    /// at a time (section 22.8 rule 7).
    pub shared: bool,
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
    #[error("a speaker: {0}")]
    Speaker(&'static str),
}

/// Checks the rules of subtitle lines (sections 18.3 and 22.3) for a clip of `duration_ms`:
/// each line inside the clip, at least [`MIN_LINE_MS`] long, in the order of the starts, with
/// a speaker from 1 to [`MAX_SPEAKERS`], not over a line of its own speaker (the lines of 2
/// speakers can overlap), with 1 word or more, and each word with text, inside its line,
/// after the word before it.
pub fn validate_lines(lines: &[SubtitleLine], duration_ms: u32) -> Result<(), EditError> {
    let mut previous_start = 0;
    let mut speaker_end = [0u32; MAX_SPEAKERS as usize];
    for (index, line) in lines.iter().enumerate() {
        let fail = |reason| Err(EditError::SubtitleLine { index, reason });
        if line.end_ms > duration_ms || line.end_ms < line.start_ms + MIN_LINE_MS {
            return fail("its time is outside the clip or shorter than 0.5 s");
        }
        if line.start_ms < previous_start {
            return fail("it starts before the line before it");
        }
        if !(1..=MAX_SPEAKERS).contains(&line.speaker) {
            return fail("its speaker is not 1 to 7");
        }
        let end = &mut speaker_end[usize::from(line.speaker - 1)];
        if line.start_ms < *end {
            return fail("it overlaps a line of its speaker");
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
        *end = line.end_ms;
        previous_start = line.start_ms;
    }
    Ok(())
}

/// Checks the speakers of `subtitles` (section 22.3): numbers 1 to 7, each once, in order,
/// each with a `#RRGGBB` color and a name of 1 to [`MAX_SPEAKER_NAME`] characters, and a
/// speaker for each line.
fn validate_speakers(subtitles: &Subtitles) -> Result<(), EditError> {
    let mut previous = 0;
    for speaker in &subtitles.speakers {
        if !(1..=MAX_SPEAKERS).contains(&speaker.number) || speaker.number <= previous {
            return Err(EditError::Speaker("the numbers are not 1 to 7 in order"));
        }
        if parse_hex_color(&speaker.color).is_none() {
            return Err(EditError::Speaker("a color is not #RRGGBB"));
        }
        if speaker.name.as_ref().is_some_and(|n| {
            n.trim().is_empty() || n.trim() != n || n.chars().count() > MAX_SPEAKER_NAME
        }) {
            return Err(EditError::Speaker("a name is empty or longer than 24"));
        }
        previous = speaker.number;
    }
    if let Some(index) = subtitles
        .lines
        .iter()
        .position(|l| subtitles.speaker(l.speaker).is_none())
    {
        return Err(EditError::SubtitleLine {
            index,
            reason: "its speaker is not in the list",
        });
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
            validate_speakers(subtitles)?;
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
    /// (section 18.6 rule 10) and whose speaker is not hidden (section 22.6 rule 4). A line
    /// in a removed part or outside the handles has no frame in the export, so the cuts need
    /// no rule here.
    pub fn shown_lines(&self) -> impl Iterator<Item = &SubtitleLine> {
        self.subtitles.iter().flat_map(move |s| {
            s.lines
                .iter()
                .filter(move |line| !self.track_muted(line.track) && !s.is_hidden(line.speaker))
        })
    }

    /// The lines that the picture shows, each with its slot (section 22.8), in the order of
    /// their start on the picture. The export and the player use this rule:
    ///
    /// 1. Only a line of [`ClipEdits::shown_lines`] with a time in a kept range takes a slot
    ///    (rule 11).
    /// 2. The lines in the order of their start, then of the speaker number. A line that
    ///    starts while no line shows takes the lower slot (so of 2 lines that start at the same
    ///    time, the lower number is the lower line), while 1 line shows the free slot. It keeps
    ///    its slot until it ends (rules 3 to 5).
    /// 3. A line that starts while 2 lines show waits for the slot that frees first (the
    ///    lower slot when both free at the same time). If less than [`MIN_LINE_MS`] of it is
    ///    left then, it does not show (rule 6).
    pub fn placed_lines(&self) -> Vec<PlacedLine> {
        let Some(subtitles) = &self.subtitles else {
            return Vec::new();
        };
        let kept = self.kept_segments();
        let mut order: Vec<usize> = (0..subtitles.lines.len())
            .filter(|&i| {
                let line = &subtitles.lines[i];
                !self.track_muted(line.track)
                    && !subtitles.is_hidden(line.speaker)
                    && kept
                        .iter()
                        .any(|k| k.start_ms < line.end_ms && line.start_ms < k.end_ms)
            })
            .collect();
        order.sort_by_key(|&i| {
            let line = &subtitles.lines[i];
            (line.start_ms, line.speaker, i)
        });
        // The end of the line in each slot (0: free).
        let mut busy = [0u32; 2];
        let mut placed: Vec<PlacedLine> = Vec::with_capacity(order.len());
        for i in order {
            let line = &subtitles.lines[i];
            let (slot, start_ms) = if busy[0] <= line.start_ms {
                (0, line.start_ms)
            } else if busy[1] <= line.start_ms {
                (1, line.start_ms)
            } else {
                let slot = usize::from(busy[1] < busy[0]);
                (slot, busy[slot])
            };
            if start_ms + MIN_LINE_MS > line.end_ms {
                continue;
            }
            busy[slot] = line.end_ms;
            placed.push(PlacedLine {
                line: i,
                slot: if slot == 0 { Slot::Lower } else { Slot::Upper },
                start_ms,
                end_ms: line.end_ms,
                shared: false,
            });
        }
        for i in 0..placed.len() {
            let (start, end) = (placed[i].start_ms, placed[i].end_ms);
            placed[i].shared = placed
                .iter()
                .enumerate()
                .any(|(j, p)| j != i && p.start_ms < end && start < p.end_ms);
        }
        placed.sort_by_key(|p| (p.start_ms, p.slot == Slot::Upper));
        placed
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
            speaker: 0,
            unsure: None,
            share: None,
        }
    }

    fn with_lines(lines: Vec<SubtitleLine>) -> ClipEdits {
        ClipEdits {
            subtitles: Some(Subtitles::from_lines(SubtitleStyle::default(), lines)),
            ..ClipEdits::new(30_000)
        }
    }

    /// A line of the speaker `speaker` from `start_ms` to `end_ms`.
    fn said(speaker: u8, start_ms: u32, end_ms: u32) -> SubtitleLine {
        SubtitleLine {
            speaker,
            ..line(start_ms, end_ms, VoiceTrack::Discord)
        }
    }

    /// Edits with 4 speakers (1 to 4) and `lines`.
    fn party(lines: Vec<SubtitleLine>) -> ClipEdits {
        let mut e = with_lines(lines);
        let subs = e.subtitles.as_mut().unwrap();
        for number in 1..=4 {
            if subs.speaker(number).is_none() {
                subs.speakers
                    .push(Speaker::new(number, VoiceTrack::Discord));
            }
        }
        subs.sort();
        e
    }

    /// (line, slot, start on the picture) of each placed line.
    fn slots(e: &ClipEdits) -> Vec<(usize, Slot, u32)> {
        e.placed_lines()
            .iter()
            .map(|p| (p.line, p.slot, p.start_ms))
            .collect()
    }

    /// Section 22.3 rule 1: the lines of one speaker do not overlap, the lines of 2 speakers
    /// can, and the speakers have numbers 1 to 7 in order with a color and a short name.
    #[test]
    fn lines_of_one_speaker_do_not_overlap_and_2_speakers_can() {
        let two = party(vec![said(2, 1_000, 3_000), said(3, 2_000, 4_000)]);
        assert_eq!(two.validate(30_000), Ok(()));
        let one = party(vec![said(2, 1_000, 3_000), said(2, 2_000, 4_000)]);
        assert!(matches!(
            one.validate(30_000),
            Err(EditError::SubtitleLine { index: 1, .. })
        ));
        let mut unordered = two.clone();
        unordered.subtitles.as_mut().unwrap().lines.swap(0, 1);
        assert!(unordered.validate(30_000).is_err());
        let mut missing = two.clone();
        missing
            .subtitles
            .as_mut()
            .unwrap()
            .speakers
            .retain(|s| s.number != 3);
        assert!(matches!(
            missing.validate(30_000),
            Err(EditError::SubtitleLine { index: 1, .. })
        ));
        let mut long = two.clone();
        long.subtitles.as_mut().unwrap().speakers[0].name = Some("x".repeat(25));
        assert!(matches!(long.validate(30_000), Err(EditError::Speaker(_))));
        let mut eight = two.clone();
        eight.subtitles.as_mut().unwrap().speakers[0].number = 8;
        assert!(eight.validate(30_000).is_err());
        let mut gray = two;
        gray.subtitles.as_mut().unwrap().speakers[1].color = "gray".into();
        assert_eq!(
            gray.validate(30_000),
            Err(EditError::Speaker("a color is not #RRGGBB"))
        );
    }

    /// Section 22.8 rules 3 to 5: the first line takes the lower slot, a line that starts
    /// while 1 line shows takes the free slot, and a line keeps its slot.
    #[test]
    fn two_speakers_take_the_2_slots_and_keep_them() {
        let e = party(vec![
            said(2, 1_000, 4_000),
            said(1, 2_000, 6_000),
            said(3, 5_000, 7_000),
        ]);
        assert_eq!(
            slots(&e),
            vec![
                (0, Slot::Lower, 1_000),
                (1, Slot::Upper, 2_000),
                (2, Slot::Lower, 5_000),
            ]
        );
        assert!(e.placed_lines().iter().all(|p| p.shared));
        let alone = party(vec![said(2, 1_000, 2_000), said(3, 3_000, 4_000)]);
        assert!(alone.placed_lines().iter().all(|p| !p.shared));
        // 2 lines that start at the same time: the lower number is the lower line.
        let same = party(vec![said(3, 1_000, 3_000), said(2, 1_000, 2_500)]);
        let placed = same.placed_lines();
        let lines = &same.subtitles.as_ref().unwrap().lines;
        assert_eq!(lines[placed[0].line].speaker, 2);
        assert_eq!(placed[0].slot, Slot::Lower);
        assert_eq!(lines[placed[1].line].speaker, 3);
        assert_eq!(placed[1].slot, Slot::Upper);
    }

    /// Section 22.8 rule 6: a third line waits for the slot that frees first, and does not
    /// show when less than 0.5 s of it is left then.
    #[test]
    fn a_third_line_waits_for_a_free_slot_or_does_not_show() {
        let waits = party(vec![
            said(1, 1_000, 3_000),
            said(2, 1_200, 5_000),
            said(3, 1_500, 4_000),
        ]);
        assert_eq!(
            slots(&waits),
            vec![
                (0, Slot::Lower, 1_000),
                (1, Slot::Upper, 1_200),
                (2, Slot::Lower, 3_000),
            ]
        );
        let short = party(vec![
            said(1, 1_000, 3_000),
            said(2, 1_200, 5_000),
            said(3, 1_500, 3_400),
        ]);
        assert_eq!(slots(&short).len(), 2, "0.4 s is left: it does not show");
    }

    /// Section 22.8 rule 11: a hidden speaker, a muted track and a line in a removed part
    /// take no slot.
    #[test]
    fn hidden_muted_and_removed_lines_take_no_slot() {
        let mut e = party(vec![
            said(2, 1_000, 4_000),
            said(3, 2_000, 5_000),
            said(4, 3_000, 6_000),
        ]);
        e.subtitles.as_mut().unwrap().speaker_mut(2).unwrap().hidden = true;
        assert_eq!(e.shown_lines().count(), 2);
        assert_eq!(
            slots(&e),
            vec![(1, Slot::Lower, 2_000), (2, Slot::Upper, 3_000)]
        );
        let mut cut = party(vec![said(2, 10_500, 11_500), said(3, 11_000, 13_000)]);
        cut.parts = vec![
            part(0, 10_000, false, Speed::Normal),
            part(10_000, 12_000, true, Speed::Normal),
            part(12_000, 30_000, false, Speed::Normal),
        ];
        assert_eq!(slots(&cut), vec![(1, Slot::Lower, 11_000)]);
        let mut muted = party(vec![
            SubtitleLine {
                track: VoiceTrack::Mic,
                ..said(1, 1_000, 3_000)
            },
            said(2, 1_500, 3_000),
        ]);
        muted.tracks.push(TrackMix {
            id: TrackId::Mic,
            gain_db: 0,
            muted: true,
        });
        assert_eq!(slots(&muted), vec![(1, Slot::Lower, 1_500)]);
    }

    /// Decision 5 of section 22.18: stored edits of an earlier build (subtitles in a color
    /// other than white, cuts, a speed, a crop, a text item and track volumes) load with a
    /// speaker for each track in that color. The first write stores the speakers, and a load
    /// of that write gives each value again.
    #[test]
    fn the_first_speaker_write_keeps_every_old_value() {
        let old = r##"{"start_ms":500,"end_ms":29000,"parts":[{"start_ms":0,"end_ms":10000,
            "removed":false,"speed":"2x"},{"start_ms":10000,"end_ms":12000,"removed":true,
            "speed":"1x"},{"start_ms":12000,"end_ms":30000,"removed":false,"speed":"0.5x"}],
            "crop_9x16":0.3,"texts":[{"start_ms":1000,"end_ms":3000,"text":"ACE","x":0.4,
            "y":0.2,"size":"l"}],"tracks":[{"id":"game","gain_db":-6,"muted":false},
            {"id":"discord","gain_db":4,"muted":false},{"id":"mic","gain_db":0,"muted":true}],
            "mix_gain_db":0,"mix_muted":false,"smooth":true,"subtitles":{"style":{"kind":"pop",
            "size":"s","font":"Impact","color":"#33E0FF","highlight":"#FF4D4D","position":{
            "x":0.3,"y":0.6}},"lines":[{"start_ms":1000,"end_ms":2000,"words":[{"text":"gg",
            "start_ms":1000,"end_ms":1200}],"track":"mic"},{"start_ms":2000,"end_ms":3500,
            "words":[{"text":"nice","start_ms":2000,"end_ms":2300},{"text":"one","start_ms":2400,
            "end_ms":2600}],"track":"discord"}]}}"##;
        let before: serde_json::Value = serde_json::from_str(old).unwrap();
        let loaded: ClipEdits = serde_json::from_str(old).unwrap();
        assert_eq!(loaded.validate(30_000), Ok(()));
        let subs = loaded.subtitles.as_ref().unwrap();
        let speakers: Vec<(u8, &str, VoiceTrack)> = subs
            .speakers
            .iter()
            .map(|s| (s.number, s.color.as_str(), s.source))
            .collect();
        assert_eq!(
            speakers,
            vec![
                (1, "#33E0FF", VoiceTrack::Mic),
                (2, "#33E0FF", VoiceTrack::Discord)
            ]
        );
        assert_eq!(subs.speakers[0].label("You"), "You");
        assert_eq!(subs.speakers[1].label("You"), "Speaker 2");
        // The first write, then a load of it.
        let written = serde_json::to_value(&loaded).unwrap();
        let again: ClipEdits = serde_json::from_value(written.clone()).unwrap();
        assert_eq!(again, loaded);
        // Each value of the old JSON is in the new JSON, with the same value.
        fn contains(new: &serde_json::Value, old: &serde_json::Value, at: &str) {
            match (old, new) {
                (serde_json::Value::Object(o), serde_json::Value::Object(n)) => {
                    for (key, value) in o {
                        let inner = n.get(key).unwrap_or_else(|| panic!("{at}.{key} is gone"));
                        contains(inner, value, &format!("{at}.{key}"));
                    }
                }
                (serde_json::Value::Array(o), serde_json::Value::Array(n)) => {
                    assert_eq!(o.len(), n.len(), "{at}");
                    for (i, (a, b)) in o.iter().zip(n).enumerate() {
                        contains(b, a, &format!("{at}[{i}]"));
                    }
                }
                _ => assert_eq!(new, old, "{at}"),
            }
        }
        contains(&written, &before, "edits");
        // The picture is the same: each line shows, in the old color, 1 line at a time.
        let placed = again.placed_lines();
        assert_eq!(placed.len(), 1, "the Mic line is muted: {placed:?}");
        let shown = &again.subtitles.as_ref().unwrap().lines[placed[0].line];
        assert_eq!(
            again.subtitles.as_ref().unwrap().color_of(shown.speaker),
            "#33E0FF"
        );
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
            line(1_900, 3_000, VoiceTrack::Mic),
        ]);
        assert!(matches!(
            overlap.validate(30_000),
            Err(EditError::SubtitleLine { index: 1, .. })
        ));
        let two = with_lines(vec![
            line(1_000, 2_000, VoiceTrack::Mic),
            line(1_900, 3_000, VoiceTrack::Discord),
        ]);
        assert_eq!(two.validate(30_000), Ok(()));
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
