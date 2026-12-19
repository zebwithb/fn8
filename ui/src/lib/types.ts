// JSON shapes of the Rust types that the fn8-ui commands send and receive.
// Sources: crates/fn8-types (clip, config, ipc, events, budget) and
// crates/fn8-ui/src/types.rs. The contract test (contract.test.ts) checks
// these shapes against fixtures that Rust writes.
//
// Rust u64 values (bytes) are JSON numbers. They stay below 2^53.

/** fn8_types::events::RecorderState */
export type RecorderState = "off" | "buffering" | "saving" | "error";

/** fn8_types::ipc::Status */
export interface Status {
  state: RecorderState;
  /** Name of the game that armed the buffer, for example "VALORANT". The clip folder has the same name. */
  game: string | null;
  /** Full path of the program of that game. `null` when `game` is `null`, and from an older recorder. */
  game_path: string | null;
  /** fn8 watches for games and no buffer runs (`state` is "off"): the top bar shows `Auto`. `false` while a buffer runs and for a real Off; an older recorder sends no field (read it as `false`). The desktop records with `state` "buffering" and `game` `null`. */
  watching: boolean;
  clip_seconds: number;
  limit_bytes: number;
  encoder: string;
  error: string | null;
  /** The last press of the save key since the start of the recorder; `null` when there was none, and from an older recorder. */
  last_press: KeyPress | null;
  /** Whether the running buffer gets video (WP-R3); an older recorder sends no field (read it as `idle`). */
  health?: BufferHealth;
  /** The buffer restarts since the recorder started; an older recorder sends no field (read it as 0). */
  buffer_restarts?: number;
  /** The state of the buffer that the user selected: the bullet of the tray and the cell of the window; an older recorder sends no field (read it as "auto"). */
  buffer_mode?: BufferMode;
  /** The version of the running recorder, for example "0.1.240"; an older recorder sends no field. */
  version?: string;
  /** What the highlights do for the game that records (design/v2/spec.md section 20.6); an older recorder sends no field, and fn8-ui gives `off`. */
  highlights: HighlightsStatus;
  /** The free space of the drive of the clip folder (WP-MD2); an older recorder sends no field (read it as `ok`). */
  disk?: DiskStatus;
  /** Push-to-talk is set and its key is up, so the microphone of a clip is silent (WP-MD5): the row Mic level shows `Held`. An older recorder sends no field (read it as `false`). */
  mic_held?: boolean;
}

/** fn8_types::ipc::DiskState: `low` under 5 GB free; `full` under the next clip plus 500 MB, and a save does not start. */
export type DiskState = "ok" | "low" | "full";

/** fn8_types::ipc::DiskStatus: the last read of the free space of the drive of the clip folder. */
export interface DiskStatus {
  state: DiskState;
  /** The bytes free for the user. 0 before the first read. */
  free_bytes: number;
}

/** fn8_types::config::BufferMode: `Off`, `Auto` or `On` (design/v2/spec.md section 21.8). */
export type BufferMode = "off" | "auto" | "on";

/** fn8_types::ipc::BufferHealth: whether the running buffer gets video. `restarting` keeps `state` "buffering"; `failed` comes with `state` "error" and `error` "No video". */
export type BufferHealth =
  | { kind: "idle" }
  | { kind: "starting" }
  | { kind: "ok" }
  | { kind: "restarting"; reason: string }
  | { kind: "failed"; reason: string };

/** fn8_types::highlight::DetectionState: what the highlights do for the game that records. `idle`: `Save highlights` is on, and fn8 watches nothing now (no game records, or no kind of the game has its switch on). `lost`: the detector cannot read the picture (`No detection`). */
export type DetectionState = "off" | "idle" | "unsupported" | "game_off" | "watching" | "lost";

/** fn8_types::highlight::LostReason: the picture of the game is not 16:9, or it has black bars at its sides. */
export type LostReason = "picture_shape" | "black_bars";

/** fn8_types::highlight::LostDetection: the data of the info bar `No detection`. */
export interface LostDetection {
  /** The name of the game, as in `Status.game`. */
  game: string;
  /** When the detection stopped: milliseconds since 1970-01-01 00:00 UTC. */
  since_ms: number;
  reason: LostReason;
}

/** fn8_types::highlight::HighlightsStatus: the highlights part of the status. */
export interface HighlightsStatus {
  state: DetectionState;
  /** The last detection that stopped and did not start again. It stays after the game closes. `null` when the detection works again, after the user turns the game or `Save highlights` off, and after a start of the recorder. */
  lost: LostDetection | null;
}

/** fn8_types::highlight::HighlightKind: one highlight. An ace is the kill that makes it. */
export type HighlightKind = "kill" | "ace" | "clutch" | "death";

/** fn8_types::highlight::HighlightMark: a mark of the highlights lane of the editor. */
export interface HighlightMark {
  kind: HighlightKind;
  /** The time of the highlight from the start of the clip. */
  at_ms: number;
}

/** fn8_types::highlight::HighlightLabel: the 1 label of a clip (`KILL`, `3 KILLS`, `ACE`, `CLUTCH`, `DEATH`). `count` is 2 or more. */
export type HighlightLabel = { kind: "ace" } | { kind: "clutch" } | { kind: "kills"; count: number } | { kind: "kill" } | { kind: "death" };

/** fn8_ui::ClipList: the 2 lists of the library (design/v2/spec.md section 20.5). */
export type ClipList = "clips" | "highlights";

/** fn8_ui::ClipHighlight: the highlight data of a card. */
export interface ClipHighlight {
  label: HighlightLabel | null;
  marks: HighlightMark[];
  /** The clip is in the list `Highlights`. */
  listed: boolean;
  /** The user moved the clip from the list `Highlights` to the list `Clips`. */
  kept: boolean;
}

/** fn8_ui::HighlightsUsage: the cap meter and `Expires next` (the command `highlights_usage`). */
export interface HighlightsUsage {
  used_bytes: number;
  /** The cap in effect, 1 GB to 100 GB. */
  cap_bytes: number;
  clip_count: number;
  /** The clips that the cap takes when the next 5 clips arrive, oldest first. */
  expiring: string[];
  /** The count and the size of the clips over the cap now: the next save moves them to the Recycle Bin (the info bar `Clips expire`). */
  over_count: number;
  over_bytes: number;
  /** `<clip folder>\Highlights`. */
  folder: string;
}

/** fn8_ui::HighlightGame: a game with a detector and the kinds that it gives. */
export interface HighlightGame {
  /** The name as `Status.game`, for example `VALORANT`. */
  game: string;
  kinds: HighlightKind[];
}

/** fn8_types::ipc::KeyPress: one press of the save key, as the recorder saw it. */
export interface KeyPress {
  /** The name of the save key, for example "F8". */
  key: string;
  /** Milliseconds since 1970-01-01 00:00 UTC. */
  at_ms: number;
  /** True when a buffer ran at the press. */
  buffer_on: boolean;
  result: PressResult;
}

/** fn8_types::ipc::PressResult: what one press of the save key did. `saving` until the save ends. */
export type PressResult =
  | { kind: "saving" }
  | { kind: "saved"; path: string; bytes: number }
  | { kind: "buffer_off" }
  | { kind: "test" }
  | { kind: "save_failed"; reason: string }
  | { kind: "no_frames" }
  | { kind: "disk_full"; free_bytes: number };

/** fn8_types::tracks::TrackId: one source of the clip sound. */
export type TrackId = "game" | "discord" | "music" | "mic";

/** fn8_types::tracks::TrackInfo: one track of `<clip name>.tracks.m4a`. */
export interface TrackInfo {
  id: TrackId;
  /** `Game`, `Discord`, `Music` or `Mic`. */
  title: string;
  /** 1 (the microphone) or 2. */
  channels: number;
}

/**
 * fn8_ui::LibraryClip: one card of the library (WP-L2), the JSON of fn8_types::clip::ClipMeta
 * with `edited` and `last_target`. `path` is the original and the ID of the clip in every
 * command. `bytes`, `duration_ms`, `width`, `height`, `fps` and `limit_bytes` are the facts of
 * the current version: the edited version when it exists, else the original. The editor
 * edits the original: `originalOf` (exports.ts).
 */
export interface ClipMeta {
  path: string;
  game: string;
  /** Unix milliseconds, UTC. */
  created_unix_ms: number;
  duration_ms: number;
  /** Size of the MP4 file of the current version. The tracks file is not counted. */
  bytes: number;
  limit_bytes: number | null;
  width: number;
  height: number;
  fps: number;
  favorite: boolean;
  /** `null` shows the game name. */
  title: string | null;
  /** The separate tracks in file order (Game, Discord, Music, Mic). Empty: no tracks file (an older clip or an export). */
  tracks: TrackInfo[];
  /** The presses of the mark key inside the clip (WP-MD6): ms from the start of the original, in time order. Empty: no mark. */
  bookmarks: number[];
  /** The edited version (a render of the edits), or `null`. */
  edited: EditedVersion | null;
  /** The target of the last export of the clip (Save or Save as new), or `null`. */
  last_target: ExportTarget | null;
  /** The label, the marks and the list of a clip with highlight data; absent for each other clip. */
  highlight?: ClipHighlight;
  /** The cached picture of the version that the card shows (WP-U14, a JPEG of fn8-ui); absent while it does not exist. The mock sends none. */
  thumb?: string;
}

/** fn8_ui::FileFacts: the size, length, picture and limit of one file of a clip. */
export interface FileFacts {
  bytes: number;
  duration_ms: number;
  width: number;
  height: number;
  fps: number;
  limit_bytes: number | null;
}

/** fn8_ui::EditedVersion: the edited version of a clip, `<clip name>.edit.mp4`. */
export interface EditedVersion {
  path: string;
  /** True when the stored edits are the edits of this render. */
  up_to_date: boolean;
  /** The facts of the original. */
  original: FileFacts;
  /** The target of this render (its Save). A Save as new changes `last_target`, never this one. */
  target: ExportTarget | null;
}

/** fn8_ui::ExportOutput: `save` renders the edits into the edited version of the clip; `save_as_new` makes a new clip. */
export type ExportOutput = "save" | "save_as_new";

/** fn8_ui::ClipCopy: the answer of `copyClip` (Ctrl+C in the editor). */
export type ClipCopy =
  /** The clip went to the clipboard at once: `path` is the file on the clipboard. */
  | { kind: "copied"; path: string }
  /** The edits are not rendered yet: a Save with a copy is job `id` of the export queue. */
  | { kind: "queued"; id: number };

/** fn8_types::media::VideoCodec */
export type VideoCodec = "h264" | "av1";
/** fn8_types::config::EncodeProfile */
export type EncodeProfile = "fluid" | "sharp" | "classic";
/** fn8_types::config::CaptureMode */
export type CaptureMode = "monitor" | "window";
/** fn8_types::config::AudioSource */
export type AudioSource = "game_only" | "system" | "off";
/** fn8_types::config::Theme */
export type Theme = "dark" | "light" | "system";
/** fn8_types::budget::Resolution: auto, or a fixed height at the highest frame rate (never scaled up). */
export type Resolution = "auto" | "720p" | "1080p" | "1440p" | "2160p";
/** fn8_types::config::SizeMode */
export type SizeMode = "limit" | "bitrate" | "quality";
/** fn8_types::config::EncoderSpeed */
export type EncoderSpeed = "fast" | "balanced" | "slow";

/** fn8_types::config::ClipConfig */
export interface ClipConfig {
  seconds: number;
  /** Without Advanced mode the recorder uses at most 50,000,000. */
  limit_bytes: number;
  profile: EncodeProfile;
  copy_to_clipboard: boolean;
  resolution: Resolution;
  /** Length of a clip of the long key in seconds: 60, 120, 180 or 300. Used only while `hotkey.long_vk` is set. */
  long_seconds: number;
}

/** fn8_types::config::CaptureConfig */
export interface CaptureConfig {
  mode: CaptureMode;
  max_fps: number;
  cursor: boolean;
  /** Record the desktop while no game runs; switch between desktop and games on its own. */
  desktop: boolean;
  /** The last mode that the user selected. The recorder writes it; the app never does. */
  buffer_mode?: BufferMode;
}

/** fn8_types::config::AudioConfig */
export interface AudioConfig {
  source: AudioSource;
  microphone: boolean;
  /** Endpoint ID of the microphone; null = the Windows default input device. */
  microphone_device: string | null;
  /** Mix Discord voice chat into the clip (with source "game_only"). */
  discord_voice: boolean;
  /** Mix the music apps and browsers into the clip, as their own Music track. */
  music: boolean;
  /** AAC bits per second. */
  bitrate: number;
  /** Even out the clip loudness on save. */
  normalize: boolean;
  /** Make the game, the voices, the music and the microphone about equally loud on save. While it is on, `normalize` has no effect. */
  balance: boolean;
  /** Run the noise filter on the microphone before its track and the mix. Off by default. */
  noise_suppression: boolean;
  /** Push-to-talk (WP-MD5): Windows virtual-key code of the key, or 5 and 6 for the mouse side buttons; the microphone reaches the clip only while it is held. 0: off, the microphone records all the time. */
  push_to_talk_vk: number;
  /** The modifiers of the push-to-talk key: Ctrl 1, Alt 2, Shift 4, Win 8. */
  push_to_talk_mods: number;
}

/** fn8_types::config::HotkeyConfig */
export interface HotkeyConfig {
  /** Windows virtual-key code of the save key, or 5 and 6 for the mouse side buttons. */
  save_vk: number;
  /** The modifiers of the save key: Ctrl 1, Alt 2, Shift 4, Win 8. */
  save_mods: number;
  /** Windows virtual-key code of the long key, or 0: no long key. */
  long_vk: number;
  /** The modifiers of the long key. */
  long_mods: number;
  /** Windows virtual-key code of the mark key (WP-MD6), or 0: no mark key. */
  bookmark_vk: number;
  /** The modifiers of the mark key. */
  bookmark_mods: number;
}

/** fn8_types::config::ConfirmConfig */
export interface ConfirmConfig {
  sound: boolean;
  /** 0 to 100. */
  volume: number;
}

/** fn8_types::config::StorageConfig */
export interface StorageConfig {
  /** `null` means %USERPROFILE%\Videos\fn8. */
  folder: string | null;
  /** `null` means fn8 never deletes clips. */
  cap_bytes: number | null;
}

/** fn8_types::config::GamesConfig */
export interface GamesConfig {
  auto_arm: boolean;
  allow: string[];
  deny: string[];
  /** Library folders of games without a launcher: each folder inside is one game. */
  folders: string[];
  /** The settings of one game (WP-MD7), by the key of its row: the folder of a scan game or the entry of an added program. Empty: each game uses the global settings. */
  overrides: Record<string, GameOverride>;
}

/** fn8_types::config::GameOverride: `null` is the global setting. */
export interface GameOverride {
  clip_seconds: number | null;
  profile: EncodeProfile | null;
  microphone: boolean | null;
  discord_voice: boolean | null;
}

/** fn8_types::config::UiConfig. Only fn8-ui reads it. */
export interface UiConfig {
  theme: Theme;
  /** Short moves when a state changes (`Motion`, design/v2/spec.md section 23.10). On by default; Windows reduced motion still forces 0 ms. */
  motion: boolean;
  /** A clip card plays its clip muted while the pointer rests on it (`Preview`, WP-MD3). On by default; `motion` off or Windows reduced motion stops it. */
  preview: boolean;
  /** The export queue starts no job while fn8 records a game. */
  wait_for_game: boolean;
  /** The last subtitle style that the user set: new subtitles get it. `null`: the default style. */
  subtitle_style: SubtitleStyle | null;
  /** The folds of the workspace `Subtitles` (design/v2/spec.md section 22.4 rule 6). The engine always writes it; optional for the screens of WP-U9. */
  subtitles_workspace?: SubtitlesWorkspace;
}

/** fn8_types::config::SubtitlesWorkspace: the folds of the workspace `Subtitles`. At first each lane is folded. */
export interface SubtitlesWorkspace {
  /** True when the video and the sound lanes are unfolded (not the thin row `VIDEO`). */
  clip_lanes_unfolded: boolean;
  /** The numbers (1 to 7) of the unfolded speaker lanes, in the order that the user unfolded them (the first one folds first when the player needs room). */
  unfolded_speakers: number[];
}

/** fn8_types::config::SubtitlesConfig (Settings > Subtitles). Only fn8-ui reads it. */
export interface SubtitlesConfig {
  /** `Auto subtitles`: after each save with F8, a subtitles job for the new clip, while fn8 is idle. */
  auto: boolean;
  /** `Remember voices` (WP-SB4): fn8 keeps a voice print for each speaker with a name on this PC. On by default. The engine always writes it. */
  remember_voices?: boolean;
  /** The name of speaker 1, the owner (`You`). The engine always writes it. */
  own_name?: string;
}

/** fn8_types::config::HighlightsConfig (Settings > Highlights, design/v2/spec.md section 20.4). The recorder reads it. */
export interface HighlightsConfig {
  /** `Save highlights`. Off by default. */
  enabled: boolean;
  /** `Kill`: each kill of the player is in a clip. Off by default. */
  kill: boolean;
  /** `Multi-kill`. On by default. */
  multi_kill: boolean;
  /** `Ace`. On by default; the detector of step 1 gives no ace. */
  ace: boolean;
  /** `Clutch`. On by default; the detector of step 1 gives no clutch. */
  clutch: boolean;
  /** `Death`. Off by default. */
  death: boolean;
  /** `Cap`: the size limit of the list `Highlights` in bytes, 1 GB to 100 GB (1 GB = 1,000,000,000 bytes). 10 GB by default. */
  cap_bytes: number;
  /** `Sound`: an automatic save plays the save sound. Off by default. */
  sound: boolean;
  /** The games with a detector that the user turned off: the names as in `Status.game`. The compare ignores case. */
  games_off: string[];
}

/** fn8_types::config::UpdatesConfig. Only fn8-ui reads it. */
export interface UpdatesConfig {
  /** Look for new releases on GitHub at the start and once an hour. Off: no network; `Check` still works. */
  check_online: boolean;
}

/** fn8_types::config::AdvancedConfig. Used only while `enabled` is true (`Config::clip_encode`). */
export interface AdvancedConfig {
  enabled: boolean;
  size_mode: SizeMode;
  /** Bits per second for size_mode "bitrate". */
  video_bitrate: number;
  /** 1 to 100 for size_mode "quality". */
  quality: number;
  /** Bits per pixel; null = the floor of the codec. */
  min_bits_per_pixel: number | null;
  encoder_speed: EncoderSpeed;
  /** DXGI adapter description; null = the GPU that shows the game. */
  gpu: string | null;
}

/** fn8_types::config::Config */
export interface Config {
  clip: ClipConfig;
  capture: CaptureConfig;
  audio: AudioConfig;
  hotkey: HotkeyConfig;
  confirm: ConfirmConfig;
  storage: StorageConfig;
  games: GamesConfig;
  ui: UiConfig;
  updates: UpdatesConfig;
  advanced: AdvancedConfig;
  subtitles: SubtitlesConfig;
  highlights: HighlightsConfig;
  start_with_windows: boolean;
}

/** fn8_ui::ClipSort */
export type ClipSort = "newest" | "oldest" | "largest" | "smallest";

/** fn8_ui::ClipFilter */
export interface ClipFilter {
  game: string | null;
  favorites_only: boolean;
  /** Text in the title, the game or the file name. Not case-sensitive. */
  query: string | null;
  sort: ClipSort;
  /** The list; absent: the clips of both lists (the editor and the queue find a clip by its path). */
  list?: ClipList;
}

/** fn8_ui::StorageUsage */
export interface StorageUsage {
  used_bytes: number;
  cap_bytes: number | null;
  clip_count: number;
  clip_folder: string;
}

/** fn8_ui::ExportTarget */
export type ExportTarget =
  | { kind: "original" }
  | { kind: "fit_20mb" }
  | { kind: "fit_50mb" }
  /** `max_height`: the field `Resolution` (720, 1080, 1440, 2160; `null` = Auto). `max_fps`: the field `FPS` (`null` = the setting). */
  | { kind: "custom"; limit_bytes: number; max_height: number | null; max_fps: number | null }
  /** The `Custom` target with the size mode `Bitrate` (Advanced): no size limit. */
  | { kind: "bitrate"; video_bitrate: number; max_height: number | null; max_fps: number | null }
  /** The `Custom` target with the size mode `Quality` (Advanced): 1 to 100, no size limit. */
  | { kind: "quality"; quality: number; max_height: number | null; max_fps: number | null };

/** fn8_types::budget::OutputFormat */
export interface OutputFormat {
  width: number;
  height: number;
  fps: number;
  below_quality_floor: boolean;
}

/** fn8_types::edit::Speed: the speed of one part. */
export type Speed = "0.5x" | "1x" | "2x" | "4x";

/** fn8_types::edit::Part: one part between two splits (or the clip ends). */
export interface Part {
  start_ms: number;
  end_ms: number;
  /** The export drops this part. */
  removed: boolean;
  speed: Speed;
}

/** fn8_types::edit::TextSize: 5%, 8% or 12% of the export picture height. */
export type TextSize = "s" | "m" | "l";

/** fn8_types::edit::TextItem: one line of text on the video. */
export interface TextItem {
  start_ms: number;
  end_ms: number;
  text: string;
  /** The center of the text as a part of the export picture width (0 left, 1 right). */
  x: number;
  /** The center of the text as a part of the export picture height (0 top, 1 bottom). */
  y: number;
  size: TextSize;
}

/** fn8_types::edit::TrackMix: the volume and mute of one track lane. */
export interface TrackMix {
  id: TrackId;
  /** -24 to +12 dB in steps of 1 dB. */
  gain_db: number;
  muted: boolean;
}

/** fn8_types::edit::ClipEdits: all edits of one clip. Times are clip times in ms. */
export interface ClipEdits {
  start_ms: number;
  /** Exclusive. */
  end_ms: number;
  /** From 0 to the clip length without gaps. One part means no split. */
  parts: Part[];
  /** The left edge of the 9:16 frame as a part of the free width. `null`: the whole picture. */
  crop_9x16: number | null;
  /** Ordered by start, not overlapping in time. */
  texts: TextItem[];
  /** The lanes of a clip with separate tracks. Empty: the clip sound as recorded. */
  tracks: TrackMix[];
  /** The `Mix` lane of a clip without separate tracks. */
  mix_gain_db: number;
  mix_muted: boolean;
  smooth: boolean;
  /** The subtitles that the export burns into the picture. No key: no subtitles (Rust skips `None`). */
  subtitles?: Subtitles;
}

/** fn8_types::edit::SubtitleKind: `line` (Line) or `pop` (Word pop). */
export type SubtitleKind = "line" | "pop";
/** fn8_types::edit::SubtitleSize */
export type SubtitleSize = "s" | "m" | "l";
/** fn8_types::edit::VoiceTrack: the track of the voice of a line. An old clip has only `mix`. */
export type VoiceTrack = "mic" | "discord" | "mix";

/** fn8_types::edit::SubtitlePosition: a point of the export picture as parts of its width and height. */
export interface SubtitlePosition {
  x: number;
  y: number;
}

/** fn8_types::edit::SubtitleStyle: one style for every line of a clip. */
export interface SubtitleStyle {
  kind: SubtitleKind;
  size: SubtitleSize;
  /** A Windows font family; the export uses its bold face, and Cascadia Mono when it is not on the PC. */
  font: string;
  /** `#RRGGBB` */
  color: string;
  /** The color of the current word in Word pop, `#RRGGBB`. */
  highlight: string;
  /** The center of the bottom edge of the block. `null`: the default position of `kind`. */
  position: SubtitlePosition | null;
}

/** fn8_types::edit::SubtitleWord: one word with the time that the model found for it. */
export interface SubtitleWord {
  text: string;
  start_ms: number;
  end_ms: number;
}

/** fn8_types::edit::Unsure: why fn8 is not sure of the speaker of a line (a dashed bar, the filter `Unsure`). `limit`: the line came from a voice above the limit (`Speaker limit`). */
export type Unsure = "share" | "no_segment" | "limit";

/** fn8_types::edit::SubtitleLine: one subtitle, the words that show together, of one speaker. */
export interface SubtitleLine {
  start_ms: number;
  /** Exclusive. */
  end_ms: number;
  words: SubtitleWord[];
  track: VoiceTrack;
  /** The number of the speaker, 1 to 7 (WP-SB4). The engine always writes it; a line without it has the speaker of its track (`mic` 1, `discord` 2, `mix` 1). */
  speaker?: number;
  /** Set when fn8 is not sure of the speaker. A move of the line, or the key of its own speaker, makes it sure. */
  unsure?: Unsure;
  /** The part of the words in percent that the speaker of the voice split covers (sure from 80). */
  share?: number;
}

/** fn8_types::edit::Speaker: a person who speaks in the clip (design/v2/spec.md section 22.3). */
export interface Speaker {
  /** 1 to 7: the key that moves a line to this speaker. */
  number: number;
  /** The name; missing: `Speaker` and the number, and for the owner (speaker 1 of the `mic` track) `subtitles.own_name`. */
  name?: string;
  /** The color of its lines on the picture, `#RRGGBB`. */
  color: string;
  /** The lines do not show on the picture and in the export. */
  hidden: boolean;
  /** The track of the voice. */
  source: VoiceTrack;
  /** The ID of the stored voice that gets its voice print. */
  voice?: string;
  /** fn8 gave the name from a stored voice (`Recognized`). */
  recognized: boolean;
  /** The voices that the user said this speaker is not (`Not Mira`). */
  not_voices?: string[];
  /** The numbers of the speakers of the voice split whose voice this speaker has (the keys of `VoiceSplit.speakers` and `VoiceSplit.segments`). Missing: a speaker of `New`. */
  found?: number[];
}

/** fn8_types::edit::Subtitles: the subtitles of a clip. */
export interface Subtitles {
  style: SubtitleStyle;
  /** In the order of their start. The lines of one speaker do not overlap; 2 speakers can. */
  lines: SubtitleLine[];
  /** The speakers, in the order of their numbers (WP-SB4). The engine always writes them. */
  speakers?: Speaker[];
}

/** fn8_types::edit::SpeakerSegment: a time in which a speaker of the voice split speaks. */
export interface SpeakerSegment {
  start_ms: number;
  /** Exclusive. */
  end_ms: number;
  /** `FoundSpeaker.number`. */
  speaker: number;
}

/** fn8_types::edit::RecognizedVoice: a stored voice that the split gave a speaker. */
export interface RecognizedVoice {
  id: string;
  name: string;
  color: string;
  /** Cosine similarity in percent, 55 or more. */
  similarity: number;
}

/** fn8_types::edit::FoundSpeaker: a speaker that the voice split found. `print` is a voice print (no sound). */
export interface FoundSpeaker {
  number: number;
  track: VoiceTrack;
  speech_ms: number;
  print?: number[];
  voice?: RecognizedVoice;
}

/** fn8_types::edit::VoiceSplit: the voice split of a clip. */
export interface VoiceSplit {
  /** The voices found before the limit of 6 (7 in `mix`): more is the info bar `Speaker limit`. */
  voices_found: number;
  speakers: FoundSpeaker[];
  /** In the order of their start: the voice of an unfolded lane. */
  segments: SpeakerSegment[];
}

/** fn8_types::edit::Transcript: what the speech model and the voice split found for a clip, kept outside its edits. */
export interface Transcript {
  /** Empty: no speech. */
  lines: SubtitleLine[];
  tracks: VoiceTrack[];
  /** Missing: no split ran; with a `discord` or `mix` track that is the info bar `Not split`. */
  split?: VoiceSplit;
}

/** fn8_subtitles::DownloadFailure: why the download of the model failed. */
export type DownloadFailure = "network" | "check" | "disk_full";

/** fn8_subtitles::ModelState: the speech model or the voice model, one state for every screen. */
export type ModelState =
  | { state: "none"; download_bytes: number; disk_bytes: number }
  | { state: "downloading"; done_bytes: number; total_bytes: number }
  | { state: "failed"; reason: DownloadFailure; download_bytes: number; disk_bytes: number }
  | { state: "ready"; disk_bytes: number };

/** fn8_ui::SubtitlesRequest: `Start` of the tab `Subtitles`. */
export interface SubtitlesRequest {
  clip_path: string;
}

/** fn8_ui::SubtitlesStart: the answer of `start_subtitles`. */
export type SubtitlesStart =
  /** The stored transcript gave the lines at once: the stored edits of the clip with the subtitles. */
  | { kind: "transcript"; edits: ClipEdits }
  /** A subtitles job of the export queue. */
  | { kind: "queued"; id: number };

/** fn8_export::FontFamily: a font family of Windows for the select `Font`. */
export interface FontFamily {
  name: string;
  /** True when the family has a bold face. */
  bold: boolean;
}

/** fn8_ui::JobKind: what a job of the queue does. `split_voices`: `Split voices` (WP-SB4). */
export type JobKind = "export" | "subtitles" | "auto_subtitles" | "split_voices";

/** fn8_subtitles::JobStep: the part of a subtitles job (`TRANSCRIBING`, `SPLITTING VOICES`). */
export type JobStep = "transcribing" | "splitting";

/** fn8_ui::SubtitlesStep: the part of a subtitles job that runs (`24.1/30.0 s · Discord`). */
export interface SubtitlesStep {
  step: JobStep;
  track: VoiceTrack;
  done_ms: number;
  total_ms: number;
}

/** fn8_ui::SplitSummary: what a voice split found. */
export interface SplitSummary {
  speakers: number;
  voices_found: number;
  recognized: number;
}

/** fn8_ui::SpeakerChange: one change of the speakers (`edit_speakers`), 1 step of `Undo`. */
export type SpeakerChange =
  | { kind: "move_lines"; lines: number[]; speaker: number }
  | { kind: "new_speaker"; lines: number[] }
  | { kind: "merge"; from: number; into: number }
  | { kind: "split_line"; line: number; word: number }
  | { kind: "rename"; speaker: number; name: string }
  | { kind: "take_voice"; speaker: number; voice: string }
  | { kind: "not_voice"; speaker: number }
  | { kind: "hide"; speaker: number; hidden: boolean }
  | { kind: "show_only"; speaker: number }
  | { kind: "color"; speaker: number; color: string };

/** fn8_ui::SpeakerEdit: the answer of `edit_speakers`: the new edits (not stored) and the line to select. */
export interface SpeakerEdit {
  edits: ClipEdits;
  line: number | null;
}

/** fn8_subtitles::VoiceInfo: a row of the list `Voices`. No voice print. */
export interface VoiceInfo {
  id: string;
  name: string;
  color: string;
  /** The voice of the owner: the first row. */
  own: boolean;
  /** `14 clips`. */
  clips: number;
  /** The day of the last clip. */
  last_unix_ms: number;
}

/** fn8_types::edit::Slot: one of the 2 places of a line on the picture. */
export type Slot = "lower" | "upper";

/** fn8_ui::TrackAudio: the decoded sound of one track (the bytes of the command `decode_track`). */
export interface TrackAudio {
  sampleRate: number;
  /** 1 or 2. */
  channels: number;
  /** The clip time of the first sample. */
  startMs: number;
  /** The gain of this track in the saved mix: the gain of the mix (`fn8_gain_db`), and with `Balance` also the gain of the track. */
  gainDb: number;
  /** Interleaved samples, full level 1.0. */
  samples: Float32Array;
}

/** A waveform column of `fn8_ui::Backend::track_levels`: [peak_db, rms_db]. */
export type LevelColumn = [number, number];

/** A range of clip time in ms: a kept range, or a cut point range of Save copy. */
export interface Segment {
  start_ms: number;
  end_ms: number;
}

/** fn8_ui::ExportPredictionRequest */
export interface ExportPredictionRequest {
  source_width: number;
  source_height: number;
  source_fps: number;
  source_bytes: number;
  source_duration_ms: number;
  /** The edits of the editor. The whole clip: `newEdits`. */
  edits: ClipEdits;
  target: ExportTarget;
  audio_bitrate: number;
  /** True for Save copy (a keyframe copy): only cuts. */
  keyframe_copy: boolean;
}

/** fn8_ui::ExportPrediction */
export interface ExportPrediction {
  target: ExportTarget;
  /** The length of the export after the cuts and the speed. */
  output_ms: number;
  limit_bytes: number | null;
  predicted_bytes: number;
  /** `null` when the limit leaves nothing for video. */
  video_bitrate: number | null;
  audio_bitrate: number;
  /** The picture after the crop. */
  output: OutputFormat;
  fits_limit: boolean;
  /** The export time on an RTX 4070 class GPU. Smooth adds the RIFE time. */
  estimated_ms: number;
}

/** fn8_ui::ExportRequest */
export interface ExportRequest {
  clip_path: string;
  /** The edits of the editor. */
  edits: ClipEdits;
  target: ExportTarget;
  copy_to_clipboard: boolean;
  keyframe_copy: boolean;
  /** Absent: `save_as_new`, the behavior before WP-L2. The editor's Export sends `save`. */
  output?: ExportOutput;
}

/** fn8_ui::DeletedClip */
export interface DeletedClip {
  clip: ClipMeta;
  can_undo: boolean;
}

/** fn8_types::ipc::TestKey: the key of a key test (the rows Key, Long key, Mark key and Push to talk). */
export type TestKey = "save" | "long" | "talk" | "bookmark";

/** fn8_ui::HotkeyTestResult */
export interface HotkeyTestResult {
  pressed: boolean;
  vk: number;
  key_name: string;
}

/** fn8_ui::ExportState: where a job of the export queue is. */
export type ExportState =
  | { kind: "queued" }
  /** `step`: the part of a subtitles job that runs; `done_ms` and `total_ms` are the whole job then. */
  | { kind: "running"; done_ms: number; total_ms: number; step?: SubtitlesStep }
  /** `copied`: fn8 put the new clip on the clipboard (the copy rule: only the last job with a copy; or the clipboard swap of a Save). `clip`: the card of the result (Save: the source clip with its new edited version). */
  | { kind: "done"; clip: ClipMeta; copied: boolean }
  /** A subtitles job ended: `lines` 0 is `No speech`; `written`: the job wrote the subtitles into the stored edits; `split`: the voice split of the job. */
  | { kind: "transcribed"; lines: number; written: boolean; split?: SplitSummary }
  | { kind: "failed"; error: string }
  | { kind: "cancelled" };

/** fn8_ui::QueuedExport: one job of the export queue. */
export interface QueuedExport {
  /** The ID that `queueExport` returned. */
  id: number;
  clip_path: string;
  target: ExportTarget;
  /** True for "Save copy". */
  keyframe_copy: boolean;
  output: ExportOutput;
  state: ExportState;
  added_unix_ms: number;
  /** True after `Run now`: the job starts also while a game records with `Wait for game` on. */
  run_now: boolean;
  /** An export, or a subtitles job (`subtitles` from the editor, `auto_subtitles` after a save with F8). */
  kind: JobKind;
}

/** fn8_ui::GpuInfo: a graphics card for the row `GPU`. */
export interface GpuInfo {
  /** The DXGI adapter description: the value of `advanced.gpu`. */
  name: string;
  h264: boolean;
  av1: boolean;
}

/** fn8_ui::UiEvent: the Tauri event "fn8://event". */
export type UiEvent =
  | { type: "status"; status: Status | null }
  | { type: "clip_saved"; path: string; bytes: number }
  /** fn8 saved a clip by itself into the list `Highlights`. `replaced`: the older clips of the list that it replaced (deleted for good). `expired`: the count of the clips that went to the Recycle Bin for the cap. */
  | { type: "highlight_saved"; path: string; bytes: number; replaced: string[]; expired: number }
  | { type: "recorder_error"; message: string }
  /** The export queue changed: the full list, oldest first. */
  | { type: "exports"; jobs: QueuedExport[] }
  | { type: "update_progress"; done_bytes: number; total_bytes: number }
  /** The speech model changed: each whole percent of a download, and each end. */
  | { type: "subtitle_model"; model: ModelState }
  /** The voice model changed (WP-SB4): each whole percent of a download, and each end. */
  | { type: "voice_model"; model: ModelState }
  /** A run of the PC check ended: at the start of the app, at a game start, and after `pc_check` and `export_logs`. */
  | { type: "pc_check"; check: PcCheck }
  /** The cache made the picture of the clip `path` (WP-U14): the card shows `thumb`. `path` is the clip of the card. */
  | { type: "thumb_ready"; path: string; thumb: string }
  /** A background library scan added or removed clips on disk: the library refreshes. */
  | { type: "library_changed" }
  /** The mic meter of the app read 1 window of 100 ms (WP-U15, design/v2/spec.md section 25, way 2): about 10 events each second while Settings > Audio asks with `watchMic`. `peak_db`: the peak in dB, an integer from -60 to 0 (-60 in each state other than `open`). */
  | { type: "mic_level"; health: MicHealth; peak_db: number };

/** fn8_ui::MicHealth: the state of the capture stream of the mic meter. `reopening`: the first open, or a stop up to the first packet after it. `failed`: the last open failed, and the meter tries again every 2 s. `muted`: only silence for 10 s. */
export type MicHealth = "open" | "muted" | "reopening" | "failed";

/** fn8_ui::FindingLevel: how much a finding matters. The list is in this order: `blocks` first. */
export type FindingLevel = "blocks" | "may_affect" | "info";

/** fn8_ui::FindingGroup: the 5 groups of the PC check. `hotkey`: the save key is taken, or a game runs as administrator. */
export type FindingGroup = "recorders" | "hotkey" | "overlays" | "pc_state" | "anti_cheat";

/** fn8_ui::PcFinding: one thing that the PC check saw. `id` with `name` is unique in a run. */
export interface PcFinding {
  /** The check, for example "medal" or "driver_age". */
  id: string;
  group: FindingGroup;
  level: FindingLevel;
  /** The program or the item, for example "Medal" or "NVIDIA GeForce RTX 4070". */
  name: string;
  /** What fn8 saw (process name, registry value, number) and what it costs. */
  detail: string;
  /** One action. `null`: no action is needed. */
  fix: string | null;
}

/** fn8_ui::PcCheck: the answer of `pc_check` and `last_pc_check` (`null` before the first run). */
export interface PcCheck {
  /** The end of the run: milliseconds since 1970 UTC. */
  at_ms: number;
  /** Most severe first. */
  findings: PcFinding[];
}

/** fn8_ui::WindowsSettingsPage: a page of the Windows settings that `Open` of a finding opens (`open_windows_settings`). A fixed list. */
export type WindowsSettingsPage = "gaming_captures";

/** fn8_ui::AppInfo */
export interface AppInfo {
  /** The installed version, for example "0.1.412". */
  version: string;
  /** The short git commit. `null`: a development build. */
  sha: string | null;
  config_path: string | null;
}

/** fn8_ui::LogExport: the answer of `export_logs`, the log zip in the Downloads folder. */
export interface LogExport {
  /** The zip, for example "C:\Users\Sam\Downloads\fn8-logs-2026-12-07-213004.zip". */
  path: string;
  bytes: number;
  /** True when the zip is on the clipboard as a file. `false`: the zip is only in Downloads. */
  copied: boolean;
}

/** fn8_ui::LogExportError: the rejection of `export_logs`. A failed export leaves no zip and does not change the clipboard. */
export type LogExportError = { kind: "disk_full" } | { kind: "no_access" } | { kind: "other"; message: string };

/** fn8_ui::UpdateInfo: a newer version, in a local folder or the release on GitHub. */
export interface UpdateInfo {
  version: string;
  sha: string;
  /** UTC, "YYYY-MM-DDTHH:MM:SSZ". */
  built_at: string;
  /** The subjects of the merge commits since the previous package. */
  notes: string[];
  /** The package folder. `null`: the release on GitHub; Install downloads it first. */
  package: string | null;
}

/** fn8_ui::RunningProgram: for the warning `F8 clash`. */
export interface RunningProgram {
  exe: string;
  /** True when the program has a visible window. */
  window: boolean;
}

/** fn8_games::Source: where the scan found a game. */
export type GameSource = "steam" | "epic" | "riot" | "battle_net" | "ubisoft" | "ea" | "gog" | "xbox" | "folder";

/** fn8_games::Game: one installed game. */
export interface ScanGame {
  /** Stable between scans: `steam:730`, `folder:d:\games\celeste`. */
  id: string;
  name: string;
  source: GameSource;
  /** The install folder of the game. */
  folder: string;
}

/** fn8_ui::GameScan: the command `scan_games`. */
export interface GameScan {
  /** Sorted by name. */
  games: ScanGame[];
  /** Entries of `games.folders` that fn8 cannot open now. */
  missing_folders: string[];
}

/** fn8_ui::GameProgram: an item of the menu `Add game`. */
export interface GameProgram {
  exe: string;
  /** The full path. */
  path: string;
}

/** fn8_ui::InputDevice: an active microphone. */
export interface InputDevice {
  /** Endpoint ID, the value of `audio.microphone_device`. */
  id: string;
  /** Full Windows name. */
  name: string;
  /** True for the Windows default input device. */
  is_default: boolean;
}
