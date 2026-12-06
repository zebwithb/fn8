//! User settings, stored as `%APPDATA%\fn8\config.toml`.
//!
//! Every field has a default, so an empty or partial file is valid. The UI
//! edits the file with `toml_edit` (keeps comments and unknown keys) and then
//! sends `Request::ReloadConfig`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::budget::{DEFAULT_AUDIO_BITRATE, DISCORD_FREE_LIMIT_BYTES, Encoding, OutputOrder};
use crate::media::VideoCodec;

/// Windows virtual-key code of F8, the default save key.
pub const VK_F8: u16 = 0x77;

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
    pub start_with_windows: bool,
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
}

impl Default for ClipConfig {
    fn default() -> Self {
        ClipConfig {
            seconds: 30,
            limit_bytes: DISCORD_FREE_LIMIT_BYTES,
            profile: EncodeProfile::Fluid,
            copy_to_clipboard: true,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureConfig {
    pub mode: CaptureMode,
    /// Highest output frame rate. The size budget can lower it to 30.
    pub max_fps: u32,
    pub cursor: bool,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        CaptureConfig {
            mode: CaptureMode::Window,
            max_fps: 60,
            cursor: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioSource {
    /// Process loopback of the game process tree. Falls back to `System` if it fails.
    #[default]
    GameOnly,
    /// All system audio (WASAPI loopback of the default output device).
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
    /// `DiscordPTB.exe` and `DiscordCanary.exe` process trees). Used with
    /// `source = game_only`. `system` already contains it. On by default (owner choice).
    pub discord_voice: bool,
    /// AAC bitrate in bits per second.
    pub bitrate: u32,
    /// Raise or lower the clip sound to a common loudness when a clip is saved (one gain for
    /// the whole clip, never above the peak ceiling). Games and voice apps often render far
    /// below what the owner hears after mixer software such as SteelSeries Sonar. On by default.
    pub normalize: bool,
}

impl Default for AudioConfig {
    fn default() -> Self {
        AudioConfig {
            source: AudioSource::GameOnly,
            microphone: true,
            microphone_device: None,
            discord_voice: true,
            bitrate: DEFAULT_AUDIO_BITRATE,
            normalize: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    /// Windows virtual-key code of the save key.
    pub save_vk: u16,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        HotkeyConfig { save_vk: VK_F8 }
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
}

impl Default for GamesConfig {
    fn default() -> Self {
        GamesConfig {
            auto_arm: true,
            allow: Vec::new(),
            deny: Vec::new(),
            folders: Vec::new(),
        }
    }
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
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub theme: Theme,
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
        assert!(c.audio.normalize);
        assert_eq!(c.storage.cap_bytes, None);
        assert_eq!(c.clip.profile, EncodeProfile::Fluid);
        assert!(c.updates.check_online);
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
}
