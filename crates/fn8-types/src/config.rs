//! User settings, stored as `%APPDATA%\fn8\config.toml`.
//!
//! Every field has a default, so an empty or partial file is valid. The UI
//! edits the file with `toml_edit` (keeps comments and unknown keys) and then
//! sends `Request::ReloadConfig`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::budget::{
    DEFAULT_AUDIO_BITRATE, DISCORD_FREE_LIMIT_BYTES, DISCORD_NITRO_BASIC_LIMIT_BYTES, Encoding,
    OutputOrder, OutputRule, Resolution,
};
use crate::edit::SubtitleStyle;
use crate::media::VideoCodec;

/// Windows virtual-key code of F8, the default save key.
pub const VK_F8: u16 = 0x77;
/// Windows virtual-key code of the first mouse side button (`VK_XBUTTON1`, "Mouse 4").
pub const VK_XBUTTON1: u16 = 0x05;
/// Windows virtual-key code of the second mouse side button (`VK_XBUTTON2`, "Mouse 5").
pub const VK_XBUTTON2: u16 = 0x06;
/// Modifier bit of Ctrl in [`KeyChord::mods`].
pub const MOD_CTRL: u8 = 1;
/// Modifier bit of Alt in [`KeyChord::mods`].
pub const MOD_ALT: u8 = 2;
/// Modifier bit of Shift in [`KeyChord::mods`].
pub const MOD_SHIFT: u8 = 4;
/// Modifier bit of the Windows key in [`KeyChord::mods`].
pub const MOD_WIN: u8 = 8;
/// Every modifier bit of [`KeyChord::mods`].
pub const MOD_ALL: u8 = MOD_CTRL | MOD_ALT | MOD_SHIFT | MOD_WIN;
/// The lengths in seconds that `clip.long_seconds` offers: 1, 2, 3 and 5 minutes.
pub const LONG_SECONDS_CHOICES: [u32; 4] = [60, 120, 180, 300];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub clip: ClipConfig,
    pub capture: CaptureConfig,
    pub audio: AudioConfig,
    pub hotkey: HotkeyConfig,
    pub confirm: ConfirmConfig,
    pub storage: StorageConfig,
    pub games: GamesConfig,
    pub ui: UiConfig,
    pub updates: UpdatesConfig,
    pub advanced: AdvancedConfig,
    pub subtitles: SubtitlesConfig,
    pub highlights: HighlightsConfig,
    pub start_with_windows: bool,
}

/// Highest size limit without Advanced mode: Discord Nitro Basic.
pub const NORMAL_MAX_LIMIT_BYTES: u64 = DISCORD_NITRO_BASIC_LIMIT_BYTES;
/// Highest frame rate without Advanced mode.
pub const NORMAL_MAX_FPS: u32 = 60;
/// Highest frame rate fn8 records or exports.
pub const MAX_FPS: u32 = 240;

impl Config {
    /// The encode settings in effect after the Advanced rule. With `advanced.enabled` false,
    /// every advanced field has its default, the limit is at most [`NORMAL_MAX_LIMIT_BYTES`]
    /// and the frame rate at most [`NORMAL_MAX_FPS`]. So turning Advanced off always gives
    /// the normal behavior back, whatever the hidden values are. The recorder and the export
    /// read the settings only through this method.
    pub fn clip_encode(&self) -> ClipEncode {
        let advanced = if self.advanced.enabled {
            self.advanced.clone()
        } else {
            AdvancedConfig::default()
        };
        let (limit_cap, fps_cap) = if self.advanced.enabled {
            (u64::MAX, MAX_FPS)
        } else {
            (NORMAL_MAX_LIMIT_BYTES, NORMAL_MAX_FPS)
        };
        let size = match advanced.size_mode {
            SizeMode::Limit => SizeRule::Limit(self.clip.limit_bytes.clamp(1, limit_cap)),
            SizeMode::Bitrate => SizeRule::Bitrate(advanced.video_bitrate.max(1)),
            SizeMode::Quality => SizeRule::Quality(advanced.quality.clamp(1, 100)),
        };
        ClipEncode {
            size,
            rule: OutputRule {
                max_fps: self.capture.max_fps.clamp(1, fps_cap),
                resolution: self.clip.resolution,
                min_bits_per_pixel: advanced.min_bits_per_pixel,
            },
            audio_bitrate: if self.advanced.enabled {
                self.audio.bitrate
            } else {
                DEFAULT_AUDIO_BITRATE
            },
            speed: advanced.encoder_speed,
            gpu: advanced.gpu,
        }
    }
}

/// How the size of a clip is set (Advanced mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeRule {
    /// Fit this many bytes: the size budget, capped at `budget::MAX_BITS_PER_PIXEL`.
    Limit(u64),
    /// A fixed video bitrate in bits per second. No size check.
    Bitrate(u32),
    /// Constant quality 1 to 100 (100 = best). No size limit: the file grows with the
    /// content. Each encoder maps it to its own quantizer scale.
    Quality(u8),
}

/// The settings of one encode, from [`Config::clip_encode`].
#[derive(Clone, Debug, PartialEq)]
pub struct ClipEncode {
    /// The size rule.
    pub size: SizeRule,
    /// Frame rate, resolution and quality floor for `budget::pick_output`.
    pub rule: OutputRule,
    /// Audio bitrate in bits per second.
    pub audio_bitrate: u32,
    /// Encoder speed against quality.
    pub speed: EncoderSpeed,
    /// The DXGI adapter description of the GPU to use, or `None` for the GPU that shows the
    /// game.
    pub gpu: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipConfig {
    /// Length of a saved clip and of the ring buffer.
    pub seconds: u32,
    /// Size limit of a saved clip in bytes. Discord free: 20,000,000. Nitro Basic: 50,000,000.
    pub limit_bytes: u64,
    /// How fn8 encodes the clips: `Fluid`, `Sharp` or `Classic`.
    pub profile: EncodeProfile,
    /// Put each saved clip on the clipboard as a file (`CF_HDROP`).
    pub copy_to_clipboard: bool,
    /// Picture height: `Auto` or a fixed height. The owner (2026-12-06): "1080p60 option
    /// resize option for higher resolution".
    pub resolution: Resolution,
    /// Length of a clip of the long key (`hotkey.long_vk`), in seconds: one of
    /// [`LONG_SECONDS_CHOICES`]. Used only while a long key is set: the rings then keep the
    /// longer of `seconds` and this. Default 120 (WP-MD1).
    pub long_seconds: u32,
}

impl Default for ClipConfig {
    fn default() -> Self {
        ClipConfig {
            seconds: 30,
            limit_bytes: DISCORD_FREE_LIMIT_BYTES,
            profile: EncodeProfile::Fluid,
            copy_to_clipboard: true,
            resolution: Resolution::Auto,
            long_seconds: 120,
        }
    }
}

/// The encoding profile of the clips. The owner (2026-12-05): "av1 should be an option, seems
/// like it is better. we should have different types of encoding profiles based on what the
/// user wants". WP-Q2 measured AV1 1080p60 at VMAF 82.2 against 75.1 for H.264 900p60 in the
/// same 20 MB.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EncodeProfile {
    /// AV1 at 60 fps: long clips get a smaller picture. For fast games.
    #[default]
    Fluid,
    /// AV1 with the largest picture: long clips drop to 30 fps. For slow games, text, detail.
    Sharp,
    /// H.264, 60 fps first. Plays on every phone and PC.
    Classic,
}

impl EncodeProfile {
    /// The codec of the profile on a GPU that has it.
    pub const fn codec(self) -> VideoCodec {
        match self {
            EncodeProfile::Fluid | EncodeProfile::Sharp => VideoCodec::Av1,
            EncodeProfile::Classic => VideoCodec::H264,
        }
    }

    /// The order of the output formats (`budget::pick_output`).
    pub const fn order(self) -> OutputOrder {
        match self {
            EncodeProfile::Fluid | EncodeProfile::Classic => OutputOrder::FrameRateFirst,
            EncodeProfile::Sharp => OutputOrder::SizeFirst,
        }
    }

    /// The codec and the order of an encode. `av1` false (the GPU has no AV1 encoder): H.264
    /// with the order of the profile.
    pub const fn encoding(self, av1: bool) -> Encoding {
        Encoding {
            codec: match self.codec() {
                VideoCodec::Av1 if !av1 => VideoCodec::H264,
                codec => codec,
            },
            order: self.order(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    /// The monitor that shows the game. Fallback when window capture delivers no frames.
    Monitor,
    /// The game window only: other windows, notifications and the desktop stay out of the
    /// clip, also after an Alt+Tab. Default (owner choice, 2026-12-04).
    #[default]
    Window,
}

/// The state of the buffer that the user selects (`Off`, `Auto`, `On`), the same 3 values in
/// the tray and in the window (owner, 2026-12-07, `design/v2/spec.md` section 21.16,
/// question 4). The recorder keeps the last one in `capture.buffer_mode`, so a restart of
/// the recorder starts in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BufferMode {
    /// No buffer, and no game starts it until the user selects `Auto` or `On`.
    Off,
    /// The buffer follows the games: a game with focus starts it, its exit stops it (or goes
    /// back to the desktop with `desktop`).
    #[default]
    Auto,
    /// The buffer records now: the game that runs, else the desktop.
    On,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureConfig {
    pub mode: CaptureMode,
    /// Highest output frame rate. The size budget can lower it to 30.
    pub max_fps: u32,
    pub cursor: bool,
    // `auto_buffer` (`Follow games` of the window with 2 cells, section 17) went away with the
    // 3 cells `Off`, `Auto`, `On` (WP-U11): serde ignores the key in an older file, and the
    // first write of the app removes it.
    /// Record the desktop while no game runs, and switch between the desktop and each game
    /// without a manual step (owner: "should switch seamlessly between games and desktop").
    /// Off by default. In `Auto` only: `On` records the desktop with each value.
    pub desktop: bool,
    /// The last state of the buffer that the user selected. The recorder writes it (only it:
    /// the app never writes this key) and starts in it. A config of an older version has no
    /// key: `Auto`, which is the start state of each older build.
    pub buffer_mode: BufferMode,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        CaptureConfig {
            mode: CaptureMode::Window,
            max_fps: 60,
            cursor: true,
            desktop: false,
            buffer_mode: BufferMode::Auto,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioSource {
    /// Process loopback of the game process tree. Without a game, or when the game loopback
    /// fails, fn8 records like `System`.
    #[default]
    GameOnly,
    /// All apps that play sound (WP-A6): each app by process loopback, split into the `Game`
    /// (all other apps), `Discord` and `Music` tracks. On Windows without process loopback,
    /// the WASAPI loopback of the default output device as one `Game` track.
    System,
    Off,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    pub source: AudioSource,
    /// Mix the microphone (`microphone_device`) into the clip. On by default (owner choice,
    /// 2026-12-04).
    pub microphone: bool,
    /// Endpoint ID of the microphone to record (`IMMDevice::GetId`, for example
    /// `{0.0.1.00000000}.{guid}`). `None` = the Windows default input device, which follows a
    /// change of the default. When the chosen device is missing, fn8 records the default
    /// device and reports it. The owner asked to choose the input device (2026-12-04).
    pub microphone_device: Option<String>,
    /// Mix the voice chat of Discord into the clip (process loopback of the `Discord.exe`,
    /// `DiscordPTB.exe` and `DiscordCanary.exe` process trees), as its own `Discord` track.
    /// `false` keeps Discord out of every track. On by default (owner choice).
    pub discord_voice: bool,
    /// Mix the music apps and browsers into the clip (process loopback of each running
    /// music app, `fn8_audio::MUSIC_EXES`), as their own `Music` track. `false` = fn8 records
    /// no music app at all: no `Music` track, and the music apps stay out of the Desktop
    /// `Game` track too. On by default. The owner (2026-12-06): "in one of recent clips i
    /// could tell game audio, discord audio and music audio were all getting recorded, but
    /// i would like to split them all"; Music gets its own track and is in the clip mix by
    /// default (form, 2026-12-06).
    pub music: bool,
    /// AAC bitrate of the clip sound in bits per second. The recorder and the export use it
    /// only while Advanced mode is on ([`Config::clip_encode`]). Default:
    /// [`DEFAULT_AUDIO_BITRATE`].
    pub bitrate: u32,
    /// Raise or lower the clip sound to a common loudness when a clip is saved (one gain for
    /// the whole clip, never above the peak ceiling). The step decodes the sound of the clip
    /// and encodes it a second time. Off by default. The owner (2026-12-09): "loudness should
    /// be default off, might mess it up too much". With it off, a clip keeps the level that
    /// each program renders. That level can be far below what the owner hears after mixer
    /// software such as SteelSeries Sonar.
    pub normalize: bool,
    /// Make the sources of a clip about equally loud when the clip is saved. The game, the
    /// voice chat of Discord, the music and the microphone each get one gain for the whole
    /// clip, from the separate tracks of the clip (rule S of
    /// `docs/research/clip-sound-balance.md`). fn8 then mixes the tracks again and encodes
    /// the sound of the clip one time. The tracks file keeps each source as recorded, and its
    /// metadata holds the gains (`fn8_types::tracks`). Off by default. The owner
    /// (2026-12-09): "normalizing sound night be better for example different speaker volumes
    /// but still equalized". After the owner heard examples: "Build the rule for the
    /// sources", with the name `Balance`. While it is on, `normalize` has no effect
    /// ([`AudioConfig::loudness_step`]), because the rule also sets the loudness of the clip.
    pub balance: bool,
    /// Run the noise filter (RNNoise) on the microphone before it reaches its track and the
    /// mix, so keyboard clicks, fans and room noise stay out of the clip. Off by default: it
    /// changes what a clip contains. A change applies at the next start of the microphone
    /// stream, as a change of `microphone_device` does (WP-MD4, Settings > Audio
    /// `Noise filter`).
    pub noise_suppression: bool,
    /// Push-to-talk (WP-MD5, Settings > Audio `Push to talk`): the virtual-key code of the key,
    /// or a mouse side button. The microphone reaches its track and the mix only while this key
    /// is held, with a release tail of 150 ms and a fade of 20 ms at each edge. 0 (the default)
    /// = off: the microphone records all the time, as before. The game still receives the key.
    /// A change applies at once, also to a running buffer ([`AudioConfig::talk_chord`]).
    pub push_to_talk_vk: u16,
    /// The modifiers of the push-to-talk key (`MOD_*` bits). 0 = none.
    pub push_to_talk_mods: u8,
}

impl Default for AudioConfig {
    fn default() -> Self {
        AudioConfig {
            source: AudioSource::GameOnly,
            microphone: true,
            microphone_device: None,
            discord_voice: true,
            music: true,
            bitrate: DEFAULT_AUDIO_BITRATE,
            normalize: false,
            balance: false,
            noise_suppression: false,
            push_to_talk_vk: 0,
            push_to_talk_mods: 0,
        }
    }
}

impl AudioConfig {
    /// `true` when the loudness step of `normalize` runs at a save: `normalize` is on and
    /// `balance` is off. The recorder reads `normalize` only through this method, so a
    /// settings file with both keys on gives the balance alone.
    pub fn loudness_step(&self) -> bool {
        self.normalize && !self.balance
    }

    /// The push-to-talk key with its modifiers, or `None` when push-to-talk is off
    /// (`push_to_talk_vk` 0).
    pub const fn talk_chord(&self) -> Option<KeyChord> {
        if self.push_to_talk_vk == 0 {
            None
        } else {
            Some(KeyChord::new(self.push_to_talk_vk, self.push_to_talk_mods))
        }
    }
}

/// A key with its modifiers, for example `Ctrl+F8`, or a mouse side button (WP-MD1). The save
/// key, the long key and the later keys (push-to-talk, bookmark) all use it. The default is
/// no key (`vk` 0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct KeyChord {
    /// Windows virtual-key code of the main key: a keyboard key, or [`VK_XBUTTON1`] or
    /// [`VK_XBUTTON2`] for a mouse side button.
    pub vk: u16,
    /// The modifiers that must be down, and no other: [`MOD_CTRL`], [`MOD_ALT`],
    /// [`MOD_SHIFT`], [`MOD_WIN`]. 0 = none. Other bits are ignored.
    pub mods: u8,
}

impl KeyChord {
    /// The chord of `vk` and `mods` (bits outside [`MOD_ALL`] are dropped).
    pub const fn new(vk: u16, mods: u8) -> KeyChord {
        KeyChord {
            vk,
            mods: mods & MOD_ALL,
        }
    }

    /// True when the main key is a mouse side button.
    pub const fn is_mouse(&self) -> bool {
        self.vk == VK_XBUTTON1 || self.vk == VK_XBUTTON2
    }

    /// The name of the chord: `F8`, `Ctrl+Shift+F8`, `Mouse 4`.
    pub fn label(&self) -> String {
        let mut text = String::new();
        for (bit, name) in [
            (MOD_CTRL, "Ctrl+"),
            (MOD_ALT, "Alt+"),
            (MOD_SHIFT, "Shift+"),
            (MOD_WIN, "Win+"),
        ] {
            if self.mods & bit != 0 {
                text.push_str(name);
            }
        }
        text.push_str(&key_label(self.vk));
        text
    }
}

/// The name of the Windows virtual-key code `vk`: `F8`, `A`, `7`, `Mouse 4`, `Space`, or
/// `VK 0x5D` for a key without a name here. The UI has the same table (`vkLabel`).
pub fn key_label(vk: u16) -> String {
    match vk {
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        VK_XBUTTON1 => "Mouse 4".into(),
        VK_XBUTTON2 => "Mouse 5".into(),
        0x20 => "Space".into(),
        0x2C => "PrintScreen".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x91 => "ScrollLock".into(),
        0x13 => "Pause".into(),
        _ => format!("VK 0x{vk:02X}"),
    }
}

/// The keys of fn8. A file of an earlier build has `save_vk` only: the save key then has no
/// modifier, and no long key and no mark key are set, so it works as before.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    /// Windows virtual-key code of the save key, or a mouse side button.
    pub save_vk: u16,
    /// The modifiers of the save key (`MOD_*` bits). 0 = none.
    pub save_mods: u8,
    /// Windows virtual-key code of the long key, or 0 = no long key (the default). A press
    /// saves the last `clip.long_seconds`.
    pub long_vk: u16,
    /// The modifiers of the long key (`MOD_*` bits). 0 = none.
    pub long_mods: u8,
    /// Windows virtual-key code of the mark key (Settings > Save > `Mark key`, WP-MD6), or 0 =
    /// no mark key (the default). A press marks the moment: the next save of a clip that holds
    /// the moment shows a mark there on the timeline of the editor.
    pub bookmark_vk: u16,
    /// The modifiers of the mark key (`MOD_*` bits). 0 = none.
    pub bookmark_mods: u8,
}

impl HotkeyConfig {
    /// The save key with its modifiers.
    pub const fn save_chord(&self) -> KeyChord {
        KeyChord::new(self.save_vk, self.save_mods)
    }

    /// The long key with its modifiers, or `None` when no long key is set.
    pub const fn long_chord(&self) -> Option<KeyChord> {
        if self.long_vk == 0 {
            None
        } else {
            Some(KeyChord::new(self.long_vk, self.long_mods))
        }
    }

    /// The mark key with its modifiers, or `None` when no mark key is set.
    pub const fn bookmark_chord(&self) -> Option<KeyChord> {
        if self.bookmark_vk == 0 {
            None
        } else {
            Some(KeyChord::new(self.bookmark_vk, self.bookmark_mods))
        }
    }
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        HotkeyConfig {
            save_vk: VK_F8,
            save_mods: 0,
            long_vk: 0,
            long_mods: 0,
            bookmark_vk: 0,
            bookmark_mods: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfirmConfig {
    pub sound: bool,
    /// Sound volume in percent, 0 to 100.
    pub volume: u8,
}

impl Default for ConfirmConfig {
    fn default() -> Self {
        ConfirmConfig {
            sound: true,
            volume: 60,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StorageConfig {
    /// Clip folder. `None` means `%USERPROFILE%\Videos\fn8`.
    pub folder: Option<PathBuf>,
    /// Total size cap for the clip folder. `None` means fn8 never deletes clips.
    pub cap_bytes: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GamesConfig {
    /// Start the buffer when a game gets focus: a game that the index knows (launcher, game
    /// folder, the index file of `fn8-games`) in each window size, an unknown program when it
    /// is fullscreen. Off: only `allow` starts the buffer.
    pub auto_arm: bool,
    /// Programs that always start the buffer. Case-insensitive. Each entry is a file name
    /// (`cs2.exe`), or an absolute path of the program or of a folder above it
    /// (`D:\Games\Celeste\Celeste.exe`, `D:\Games\Celeste`).
    pub allow: Vec<String>,
    /// Programs that never start the buffer, in the same 2 forms as `allow`. Wins over `allow`.
    pub deny: Vec<String>,
    /// Library folders of games without a launcher: each folder directly in one of them is
    /// one game, with the name of its folder. A drive root, or a folder that holds the
    /// Windows folder, is ignored.
    pub folders: Vec<PathBuf>,
    /// Settings of one game (WP-MD7). The key names the game in the form of an entry of
    /// `allow`: a file name (`cs2.exe`) or an absolute path of the program or of a folder above
    /// it (the folder of a scan game, `D:\Games\Celeste`). While that game records, each field
    /// of the value replaces the global setting. Empty: each game uses the global settings.
    pub overrides: BTreeMap<String, GameOverride>,
}

impl Default for GamesConfig {
    fn default() -> Self {
        GamesConfig {
            auto_arm: true,
            allow: Vec::new(),
            deny: Vec::new(),
            folders: Vec::new(),
            overrides: BTreeMap::new(),
        }
    }
}

/// The settings of one game (`games.overrides`, WP-MD7). `None` is the global setting. The
/// size limit and the Advanced settings have no field: they decide the Discord fit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameOverride {
    /// `clip.seconds` of this game.
    pub clip_seconds: Option<u32>,
    /// `clip.profile` of this game.
    pub profile: Option<EncodeProfile>,
    /// `audio.microphone` of this game.
    pub microphone: Option<bool>,
    /// `audio.discord_voice` of this game.
    pub discord_voice: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    /// Follow the Windows app theme.
    System,
}

/// Settings that only `fn8-ui.exe` reads. The recorder ignores them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub theme: Theme,
    /// Short moves when a state changes (`Motion`, `design/v2/spec.md` section 23.10). The owner
    /// (2026-12-10): "what i want to do is add clean, responsive and fast animations to the app",
    /// with a `Motion` switch in Settings > App, on by default. Windows reduced motion still
    /// forces `0ms`.
    pub motion: bool,
    /// A clip card plays its clip muted while the pointer rests on it (`Preview`, Settings >
    /// App, WP-MD3). On by default. `Motion` off or Windows reduced motion stops it too.
    pub preview: bool,
    /// The export queue starts no job while fn8 records a game, so an export never lowers
    /// the FPS (`Wait for game`, design v2 section 15.14; owner yes 2026-12-06). On by
    /// default (owner 2026-12-09). A stored `false` stays.
    pub wait_for_game: bool,
    /// The last subtitle style that the user set (`design/v2/spec.md` section 18.8 rule 8).
    /// New subtitles get it. `None`: the default style.
    pub subtitle_style: Option<SubtitleStyle>,
    /// The layout of the workspace `Subtitles` (section 22.4 rule 6). A fold is no edit of a
    /// clip: the next clip opens the workspace with this layout.
    pub subtitles_workspace: SubtitlesWorkspace,
}

impl Default for UiConfig {
    fn default() -> Self {
        UiConfig {
            theme: Theme::default(),
            motion: true,
            preview: true,
            wait_for_game: true,
            subtitle_style: None,
            subtitles_workspace: SubtitlesWorkspace::default(),
        }
    }
}

/// The folds of the workspace `Subtitles` (section 22.5). At first, each lane is folded.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitlesWorkspace {
    /// True when the video and the sound lanes are unfolded (not the thin row `VIDEO`).
    pub clip_lanes_unfolded: bool,
    /// The numbers (1 to 7) of the unfolded speaker lanes, in the order that the user
    /// unfolded them (the first one folds first when the player needs room, rule 6).
    pub unfolded_speakers: Vec<u8>,
}

/// The name of the owner at the start: speaker 1, the voice of the `Mic` track.
pub const DEFAULT_OWN_NAME: &str = "You";

/// Subtitles (`design/v2/spec.md` sections 18.11 and 22.10). Only `fn8-ui.exe` reads them;
/// the recorder never loads the speech model. A file of an earlier build can have
/// `language`: it loads and is ignored (Parakeet finds the language by itself).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitlesConfig {
    /// `Auto subtitles`: after each save with F8, a subtitles job for the new clip joins the
    /// export queue and runs while fn8 is idle. It writes the lines only. Off by default.
    pub auto: bool,
    /// `Remember voices`: fn8 keeps a voice print for each speaker with a name (and the voice
    /// of the owner from the `Mic` track) on this PC and gives a known voice its name in the
    /// next clip. On by default (the owner's choice).
    pub remember_voices: bool,
    /// The name of speaker 1, the owner (`You`). A rename of speaker 1 of a clip with a `Mic`
    /// track changes it, so the name is the same in each clip.
    pub own_name: String,
}

impl Default for SubtitlesConfig {
    fn default() -> Self {
        SubtitlesConfig {
            auto: false,
            remember_voices: true,
            own_name: DEFAULT_OWN_NAME.into(),
        }
    }
}

/// The cap of the list `Highlights` at the start: 10 GB (the owner, 2026-12-07: "10 GB: about
/// 500 clips"). 1 GB = 1,000,000,000 bytes.
pub const HIGHLIGHTS_DEFAULT_CAP_BYTES: u64 = 10_000_000_000;
/// The lowest cap of the list `Highlights`: 1 GB.
pub const HIGHLIGHTS_MIN_CAP_BYTES: u64 = 1_000_000_000;
/// The highest cap of the list `Highlights`: 100 GB.
pub const HIGHLIGHTS_MAX_CAP_BYTES: u64 = 100_000_000_000;

/// Highlights: the clips that fn8 saves by itself (`design/v2/spec.md` section 20.4). The
/// recorder reads each field. The owner (2026-12-07) chose the defaults: "Multi-kill, Ace,
/// Clutch. Kill and Death stay off until you turn them on (2 clicks)."
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HighlightsConfig {
    /// `Save highlights`: fn8 looks for highlights in the game that records, and saves a clip
    /// of each into the list `Highlights`. Off by default: fn8 does no detector work.
    pub enabled: bool,
    /// `Kill`: each kill of the player is in a clip. Off by default.
    pub kill: bool,
    /// `Multi-kill`: the kills in the length of 1 clip are in 1 clip that counts them, and a
    /// newer clip replaces an older clip with the same kills. On by default.
    pub multi_kill: bool,
    /// `Ace`. On by default. The detector of step 1 gives no ace: until step 2 the switch
    /// changes nothing, and an ace in one clip has the label `5 kills`.
    pub ace: bool,
    /// `Clutch`. On by default. The detector of step 1 gives no clutch: until step 2 the
    /// switch changes nothing.
    pub clutch: bool,
    /// `Death`: the death of the player. Off by default.
    pub death: bool,
    /// `Cap`: the size limit of the list `Highlights` in bytes. Over it, the oldest clips of
    /// the list go to the Recycle Bin. Read it through [`HighlightsConfig::cap`].
    pub cap_bytes: u64,
    /// `Sound`: an automatic save plays the save sound. Off by default.
    pub sound: bool,
    /// The games with a detector that the user turned off: the names as in `Status.game`, for
    /// example `VALORANT`. Read it through [`HighlightsConfig::game_is_off`].
    pub games_off: Vec<String>,
}

impl Default for HighlightsConfig {
    fn default() -> Self {
        HighlightsConfig {
            enabled: false,
            kill: false,
            multi_kill: true,
            ace: true,
            clutch: true,
            death: false,
            cap_bytes: HIGHLIGHTS_DEFAULT_CAP_BYTES,
            sound: false,
            games_off: Vec::new(),
        }
    }
}

impl HighlightsConfig {
    /// The cap in effect: `cap_bytes` inside 1 GB to 100 GB. A file that a person edited can
    /// hold 0, and fn8 must not move each clip of the list to the Recycle Bin for it.
    pub fn cap(&self) -> u64 {
        self.cap_bytes
            .clamp(HIGHLIGHTS_MIN_CAP_BYTES, HIGHLIGHTS_MAX_CAP_BYTES)
    }

    /// True if the user turned `game` off. The compare ignores case.
    pub fn game_is_off(&self, game: &str) -> bool {
        self.games_off
            .iter()
            .any(|off| off.eq_ignore_ascii_case(game))
    }
}

/// The update check of the app (WP-UP3). Only `fn8-ui.exe` reads it; the recorder never
/// touches the network.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatesConfig {
    /// Look for new fn8 releases on GitHub at the start of the app and once an hour. Off: no
    /// network at all; the `Check` button still looks online on a click.
    pub check_online: bool,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        UpdatesConfig { check_online: true }
    }
}

/// How the size of a clip is set in Advanced mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeMode {
    /// Fit `clip.limit_bytes`. Advanced mode allows limits above 50 MB (up to 1 GB and
    /// custom).
    #[default]
    Limit,
    /// `advanced.video_bitrate`, no size check.
    Bitrate,
    /// `advanced.quality`, no size limit.
    Quality,
}

/// Encoder speed against quality. `Balanced` is the setting of earlier builds. The owner
/// (2026-12-06) chose the value names `Fast`, `Balanced`, `Slow`, so `Quality` means only the
/// size mode `SizeMode::Quality`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EncoderSpeed {
    /// Fastest preset: lowest GPU load, a little less quality per bit.
    Fast,
    /// Today's presets.
    #[default]
    Balanced,
    /// Slowest preset: best quality per bit, more GPU time.
    Slow,
}

/// Advanced settings, used only while `enabled` is true ([`Config::clip_encode`]). The owner
/// (2026-12-06): "higher quality limits -> which should be flagged advanced mode". Chosen:
/// bigger size limits, no size limit, manual bitrate and quality floor, and "encoding, gpu
/// selection, and other advanced features premiere pro might implement?". The frame rate
/// (`capture.max_fps`, up to 240), the size limit (`clip.limit_bytes`, above 50 MB) and the
/// audio bitrate (`audio.bitrate`) keep their own keys; Advanced mode unlocks them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancedConfig {
    /// Advanced mode on. The UI shows the advanced rows only while it is on.
    pub enabled: bool,
    /// How the size of a clip is set.
    pub size_mode: SizeMode,
    /// Video bitrate in bits per second for `SizeMode::Bitrate`.
    pub video_bitrate: u32,
    /// Constant quality 1 to 100 for `SizeMode::Quality`.
    pub quality: u8,
    /// Quality floor in bits per pixel; `None` = the floor of the codec (0.035 AV1, 0.05 H.264).
    pub min_bits_per_pixel: Option<f64>,
    /// Encoder speed against quality.
    pub encoder_speed: EncoderSpeed,
    /// The DXGI adapter description of the GPU for capture, encode and export (for example
    /// `"AMD Radeon RX 7800 XT"`), or `None` for the GPU that shows the game. An adapter that
    /// is not present falls back to `None`.
    pub gpu: Option<String>,
}

impl Default for AdvancedConfig {
    fn default() -> Self {
        AdvancedConfig {
            enabled: false,
            size_mode: SizeMode::Limit,
            video_bitrate: 20_000_000,
            quality: 80,
            min_bits_per_pixel: None,
            encoder_speed: EncoderSpeed::Balanced,
            gpu: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_gives_defaults() {
        let c: Config = toml::from_str("").unwrap();
        assert_eq!(c, Config::default());
        assert_eq!(c.clip.limit_bytes, 20_000_000);
        assert_eq!(c.hotkey.save_vk, VK_F8);
        assert!(c.audio.microphone);
        assert!(c.audio.discord_voice);
        assert!(!c.audio.normalize);
        assert_eq!(c.storage.cap_bytes, None);
        assert!(c.updates.check_online);
        assert!(!c.subtitles.auto);
        assert_eq!(c.ui.subtitle_style, None);
        let off: Config = toml::from_str("[updates]\ncheck_online = false\n").unwrap();
        assert!(!off.updates.check_online);
    }

    #[test]
    fn profiles_pick_codec_and_order_and_fall_back_to_h264() {
        use EncodeProfile::{Classic, Fluid, Sharp};
        use OutputOrder::{FrameRateFirst, SizeFirst};
        use VideoCodec::{Av1, H264};
        let rows = [
            (Fluid, Av1, FrameRateFirst),
            (Sharp, Av1, SizeFirst),
            (Classic, H264, FrameRateFirst),
        ];
        for (profile, codec, order) in rows {
            assert_eq!(profile.encoding(true), Encoding { codec, order });
            assert_eq!(
                profile.encoding(false),
                Encoding { codec: H264, order },
                "{profile:?} without AV1"
            );
        }
    }

    #[test]
    fn profile_names_and_old_codec_key() {
        let c: Config = toml::from_str("[clip]\nprofile = \"sharp\"\n").unwrap();
        assert_eq!(c.clip.profile, EncodeProfile::Sharp);
        // The key of earlier builds is ignored: the profile keeps its default.
        let old: Config = toml::from_str("[clip]\ncodec = \"h264\"\nseconds = 45\n").unwrap();
        assert_eq!(old.clip.profile, EncodeProfile::Fluid);
        assert_eq!(old.clip.seconds, 45);
        assert!(
            toml::to_string(&old)
                .unwrap()
                .contains("profile = \"fluid\"")
        );
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let c: Config =
            toml::from_str("[clip]\nlimit_bytes = 50000000\n[audio]\nsource = \"system\"\n[ui]\ntheme = \"light\"\n").unwrap();
        assert_eq!(c.clip.limit_bytes, 50_000_000);
        assert_eq!(c.clip.seconds, 30);
        assert_eq!(c.audio.source, AudioSource::System);
        assert_eq!(c.audio.bitrate, DEFAULT_AUDIO_BITRATE);
        assert_eq!(c.ui.theme, Theme::Light);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.games.deny.push("explorer.exe".into());
        c.games.folders.push(PathBuf::from(r"D:\Games"));
        c.storage.cap_bytes = Some(50_000_000_000);
        let text = toml::to_string(&c).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), c);
    }

    #[test]
    fn old_hotkey_file_keeps_f8_alone_and_no_long_key() {
        let old: Config =
            toml::from_str("[hotkey]\nsave_vk = 120 # F9\n[clip]\nseconds = 45\n").unwrap();
        assert_eq!(old.hotkey.save_chord(), KeyChord::new(0x78, 0));
        assert_eq!(old.hotkey.long_chord(), None);
        assert_eq!(old.hotkey.bookmark_chord(), None);
        assert_eq!(old.clip.long_seconds, 120);
        assert_eq!(Config::default().hotkey.save_chord().label(), "F8");
    }

    /// The mark key (WP-MD6): a file of WP-MD1 with a long key keeps its keys and gets no
    /// mark key, and a set mark key reads and writes.
    #[test]
    fn mark_key_is_new_and_old_keys_stay() {
        let old: Config =
            toml::from_str("[hotkey]\nsave_vk = 119\nsave_mods = 1\nlong_vk = 6\nlong_mods = 4\n")
                .unwrap();
        assert_eq!(old.hotkey.save_chord(), KeyChord::new(VK_F8, MOD_CTRL));
        assert_eq!(
            old.hotkey.long_chord(),
            Some(KeyChord::new(VK_XBUTTON2, MOD_SHIFT))
        );
        assert_eq!(old.hotkey.bookmark_chord(), None);
        let mut new = old.clone();
        new.hotkey.bookmark_vk = VK_XBUTTON1;
        new.hotkey.bookmark_mods = MOD_ALT;
        let text = toml::to_string(&new).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back, new);
        assert_eq!(back.hotkey.bookmark_chord().unwrap().label(), "Alt+Mouse 4");
    }

    /// An old file without the push-to-talk keys records the microphone all the time; a set
    /// key reads and writes, drops unknown modifier bits, and `push_to_talk_vk` 0 is off.
    #[test]
    fn push_to_talk_is_off_in_old_files_and_round_trips() {
        let old: Config =
            toml::from_str("[audio]\nmicrophone = true\nnoise_suppression = true\n").unwrap();
        assert_eq!(
            (old.audio.push_to_talk_vk, old.audio.push_to_talk_mods),
            (0, 0)
        );
        assert_eq!(old.audio.talk_chord(), None);
        assert!(old.audio.noise_suppression);
        let set: Config =
            toml::from_str("[audio]\npush_to_talk_vk = 86\npush_to_talk_mods = 0xF1\n").unwrap();
        assert_eq!(set.audio.talk_chord(), Some(KeyChord::new(0x56, MOD_CTRL)));
        assert_eq!(
            toml::from_str::<Config>(&toml::to_string(&set).unwrap()).unwrap(),
            set
        );
        let mouse: Config = toml::from_str("[audio]\npush_to_talk_vk = 5\n").unwrap();
        assert_eq!(
            mouse.audio.talk_chord(),
            Some(KeyChord::new(VK_XBUTTON1, 0))
        );
        let zero: Config =
            toml::from_str("[audio]\npush_to_talk_vk = 0\npush_to_talk_mods = 1\n").unwrap();
        assert_eq!(zero.audio.talk_chord(), None);
    }

    #[test]
    fn chords_have_labels_and_drop_unknown_modifier_bits() {
        let c: Config = toml::from_str(
            "[hotkey]\nsave_vk = 119\nsave_mods = 0xF1\nlong_vk = 6\nlong_mods = 0\n[clip]\nlong_seconds = 300\n",
        )
        .unwrap();
        assert_eq!(c.hotkey.save_chord(), KeyChord::new(VK_F8, MOD_CTRL));
        assert_eq!(c.hotkey.save_chord().label(), "Ctrl+F8");
        let long = c.hotkey.long_chord().unwrap();
        assert!(long.is_mouse());
        assert_eq!(long.label(), "Mouse 5");
        assert_eq!(c.clip.long_seconds, 300);
        let all = KeyChord::new(0x41, MOD_ALL);
        assert_eq!(all.label(), "Ctrl+Alt+Shift+Win+A");
        assert_eq!(
            KeyChord::new(VK_XBUTTON1, MOD_SHIFT).label(),
            "Shift+Mouse 4"
        );
        assert_eq!(key_label(0x5D), "VK 0x5D");
    }

    /// An old file without the subtitle keys keeps each of its values, and the 2 new keys
    /// read and write.
    #[test]
    fn subtitle_keys_are_new_and_old_files_keep_their_values() {
        let old = "[clip]\nlimit_bytes = 50000000\nseconds = 45\n[ui]\ntheme = \"light\"\n\
                   wait_for_game = true\n[advanced]\nenabled = true\n";
        let c: Config = toml::from_str(old).unwrap();
        assert_eq!(c.clip.limit_bytes, 50_000_000);
        assert_eq!(c.clip.seconds, 45);
        assert_eq!(c.ui.theme, Theme::Light);
        assert!(c.ui.wait_for_game);
        assert!(c.advanced.enabled);
        assert_eq!(c.subtitles, SubtitlesConfig::default());
        let mut new = c.clone();
        new.subtitles.auto = true;
        new.ui.subtitle_style = Some(SubtitleStyle {
            font: "Impact".into(),
            ..SubtitleStyle::default()
        });
        let text = toml::to_string(&new).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), new);
    }

    /// A file of the builds with a language (WP-SB2) loads: `subtitles.language` is ignored,
    /// and each other value stays.
    #[test]
    fn old_subtitles_language_is_ignored() {
        let text = "[clip]\nseconds = 45\n[subtitles]\nauto = true\nlanguage = \"nl\"\n";
        let c: Config = toml::from_str(text).unwrap();
        assert!(c.subtitles.auto);
        assert_eq!(c.clip.seconds, 45);
        assert!(!toml::to_string(&c).unwrap().contains("language"));
    }

    /// Acceptance 5 of WP-SB4: an old `config.toml` with values other than the defaults
    /// keeps each of them, and gets `Remember voices` on, the name `You` and folded lanes.
    /// The 3 new keys read and write.
    #[test]
    fn speaker_keys_are_new_and_old_files_keep_their_values() {
        let old = "[clip]\nlimit_bytes = 50000000\nseconds = 45\n[ui]\ntheme = \"light\"\n\
                   wait_for_game = true\n[ui.subtitle_style]\nkind = \"pop\"\nsize = \"l\"\n\
                   font = \"Impact\"\ncolor = \"#33E0FF\"\nhighlight = \"#FF4D4D\"\n\
                   [subtitles]\nauto = true\n";
        let c: Config = toml::from_str(old).unwrap();
        assert_eq!((c.clip.limit_bytes, c.clip.seconds), (50_000_000, 45));
        assert_eq!(c.ui.theme, Theme::Light);
        assert!(c.ui.wait_for_game && c.subtitles.auto);
        let style = c.ui.subtitle_style.as_ref().unwrap();
        assert_eq!(
            (style.font.as_str(), style.color.as_str()),
            ("Impact", "#33E0FF")
        );
        assert!(c.subtitles.remember_voices);
        assert_eq!(c.subtitles.own_name, "You");
        assert_eq!(c.ui.subtitles_workspace, SubtitlesWorkspace::default());
        let mut new = c.clone();
        new.subtitles.remember_voices = false;
        new.subtitles.own_name = "Sam".into();
        new.ui.subtitles_workspace = SubtitlesWorkspace {
            clip_lanes_unfolded: true,
            unfolded_speakers: vec![3, 1],
        };
        let text = toml::to_string(&new).unwrap();
        let again = toml::from_str::<Config>(&text).unwrap();
        assert_eq!(again, new);
        assert_eq!(again.ui.subtitle_style, c.ui.subtitle_style);
    }

    /// Highlights: an old file keeps each of its values and gets the defaults of the owner,
    /// and the cap in effect stays inside 1 GB to 100 GB.
    #[test]
    fn highlights_defaults_and_the_cap_in_effect() {
        let old = "[clip]\nseconds = 45\n[subtitles]\nauto = true\n";
        let c: Config = toml::from_str(old).unwrap();
        assert_eq!((c.clip.seconds, c.subtitles.auto), (45, true));
        let h = &c.highlights;
        assert!(!h.enabled && !h.kill && !h.death && !h.sound);
        assert!(h.multi_kill && h.ace && h.clutch);
        assert_eq!(h.cap(), 10_000_000_000);
        assert!(h.games_off.is_empty());

        let text = "[highlights]\nenabled = true\ncap_bytes = 0\ngames_off = [\"Valorant\"]\n";
        let edited: Config = toml::from_str(text).unwrap();
        assert!(edited.highlights.enabled && edited.highlights.multi_kill);
        assert_eq!(edited.highlights.cap(), HIGHLIGHTS_MIN_CAP_BYTES);
        assert!(edited.highlights.game_is_off("VALORANT"));
        assert!(!edited.highlights.game_is_off("Overwatch 2"));
        let huge = HighlightsConfig {
            cap_bytes: u64::MAX,
            ..HighlightsConfig::default()
        };
        assert_eq!(huge.cap(), HIGHLIGHTS_MAX_CAP_BYTES);
        let round: Config = toml::from_str(&toml::to_string(&edited).unwrap()).unwrap();
        assert_eq!(round, edited);
    }

    /// Advanced off gives the normal behavior back, whatever the hidden values are.
    #[test]
    fn advanced_off_clamps_and_ignores_hidden_values() {
        let text = "[clip]\nlimit_bytes = 500000000\nresolution = \"1080p\"\n\
                    [capture]\nmax_fps = 144\n[audio]\nbitrate = 320000\n\
                    [advanced]\nenabled = false\nsize_mode = \"quality\"\n\
                    min_bits_per_pixel = 0.01\nencoder_speed = \"fast\"\ngpu = \"Other GPU\"\n";
        let off: Config = toml::from_str(text).unwrap();
        let e = off.clip_encode();
        assert_eq!(e.size, SizeRule::Limit(NORMAL_MAX_LIMIT_BYTES));
        assert_eq!(e.rule.max_fps, 60);
        // The resolution is a normal setting, not an advanced one.
        assert_eq!(e.rule.resolution, Resolution::P1080);
        assert_eq!(e.rule.min_bits_per_pixel, None);
        assert_eq!(e.audio_bitrate, DEFAULT_AUDIO_BITRATE);
        assert_eq!(e.speed, EncoderSpeed::Balanced);
        assert_eq!(e.gpu, None);

        let on: Config =
            toml::from_str(&text.replace("enabled = false", "enabled = true")).unwrap();
        let e = on.clip_encode();
        assert_eq!(e.size, SizeRule::Quality(80));
        assert_eq!(e.rule.max_fps, 144);
        assert_eq!(e.rule.min_bits_per_pixel, Some(0.01));
        assert_eq!(e.audio_bitrate, 320_000);
        assert_eq!(e.speed, EncoderSpeed::Fast);
        assert_eq!(e.gpu.as_deref(), Some("Other GPU"));

        let mut limit = on.clone();
        limit.advanced.size_mode = SizeMode::Limit;
        assert_eq!(limit.clip_encode().size, SizeRule::Limit(500_000_000));
        limit.advanced.size_mode = SizeMode::Bitrate;
        assert_eq!(limit.clip_encode().size, SizeRule::Bitrate(20_000_000));
    }

    /// The defaults reproduce the encode of earlier builds. One value changed since then: the
    /// sound is 256 kbps, not 128 kbps (2026-12-09).
    #[test]
    fn default_encode_is_the_old_behavior() {
        let e = Config::default().clip_encode();
        assert_eq!(e.size, SizeRule::Limit(DISCORD_FREE_LIMIT_BYTES));
        assert_eq!(e.rule, OutputRule::auto(60));
        assert_eq!(e.audio_bitrate, DEFAULT_AUDIO_BITRATE);
        assert_eq!(e.speed, EncoderSpeed::Balanced);
    }

    /// `Balance` also sets the loudness of the clip, so `Loudness` has no effect while it is on.
    #[test]
    fn balance_turns_the_loudness_step_off() {
        let mut audio = AudioConfig::default();
        assert!(
            !audio.balance,
            "off by default (the owner's form, 2026-12-09)"
        );
        assert!(!audio.loudness_step());
        audio.normalize = true;
        assert!(audio.loudness_step());
        audio.balance = true;
        assert!(!audio.loudness_step());
        audio.normalize = false;
        assert!(!audio.loudness_step());
    }

    /// `ui.motion` is on by default (`design/v2/spec.md` section 23.10), and a stored `false`
    /// stays when parsed back.
    #[test]
    fn ui_motion_defaults_true_and_reads_false() {
        let def: Config = toml::from_str("").unwrap();
        assert!(def.ui.motion);
        let off: Config = toml::from_str("[ui]\nmotion = false\n").unwrap();
        assert!(!off.ui.motion);
    }

    /// `ui.preview` is on by default (WP-MD3). An older file without the key reads as on, and a
    /// stored `false` stays.
    #[test]
    fn ui_preview_defaults_true_and_reads_false() {
        let old: Config = toml::from_str("[ui]\nmotion = false\n").unwrap();
        assert!(old.ui.preview);
        let off: Config = toml::from_str("[ui]\npreview = false\n").unwrap();
        assert!(!off.ui.preview);
    }

    /// WP-MD7: an old file without `games.overrides` keeps each of its values and gets an empty
    /// map. An override with some fields reads and writes, also with a path as its key; a
    /// missing field is the global setting.
    #[test]
    fn game_overrides_are_new_and_old_files_keep_their_values() {
        let old = "[clip]\nseconds = 45\nprofile = \"sharp\"\n[audio]\nmicrophone = false\n\
                   [games]\nauto_arm = false\nallow = [\"cs2.exe\"]\ndeny = [\"blender.exe\"]\n\
                   folders = ['D:\\Games']\n";
        let c: Config = toml::from_str(old).unwrap();
        assert_eq!((c.clip.seconds, c.clip.profile), (45, EncodeProfile::Sharp));
        assert!(!c.audio.microphone && !c.games.auto_arm);
        assert_eq!(c.games.allow, ["cs2.exe"]);
        assert_eq!(c.games.deny, ["blender.exe"]);
        assert_eq!(c.games.folders, [PathBuf::from(r"D:\Games")]);
        assert!(c.games.overrides.is_empty());
        assert!(!toml::to_string(&c).unwrap().contains("clip_seconds"));

        let text = "[games.overrides.'D:\\Games\\Celeste']\nclip_seconds = 90\n\
                    [games.overrides.\"cs2.exe\"]\nmicrophone = false\nprofile = \"classic\"\n";
        let edited: Config = toml::from_str(text).unwrap();
        let celeste = &edited.games.overrides[r"D:\Games\Celeste"];
        assert_eq!(
            *celeste,
            GameOverride {
                clip_seconds: Some(90),
                ..GameOverride::default()
            }
        );
        let cs2 = &edited.games.overrides["cs2.exe"];
        assert_eq!(
            (
                cs2.clip_seconds,
                cs2.profile,
                cs2.microphone,
                cs2.discord_voice
            ),
            (None, Some(EncodeProfile::Classic), Some(false), None)
        );
        let round: Config = toml::from_str(&toml::to_string(&edited).unwrap()).unwrap();
        assert_eq!(round, edited);
    }
}
