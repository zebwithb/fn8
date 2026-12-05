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
  /** Executable name of the game that armed the buffer. */
  game: string | null;
  clip_seconds: number;
  limit_bytes: number;
  encoder: string;
  error: string | null;
}

/** fn8_types::tracks::TrackId: one source of the clip sound. */
export type TrackId = "game" | "discord" | "mic";

/** fn8_types::tracks::TrackInfo: one track of `<clip name>.tracks.m4a`. */
export interface TrackInfo {
  id: TrackId;
  /** `Game`, `Discord` or `Mic`. */
  title: string;
  /** 1 (the microphone) or 2. */
  channels: number;
}

/** fn8_types::clip::ClipMeta */
export interface ClipMeta {
  path: string;
  game: string;
  /** Unix milliseconds, UTC. */
  created_unix_ms: number;
  duration_ms: number;
  /** Size of the MP4 file. The tracks file is not counted. */
  bytes: number;
  limit_bytes: number | null;
  width: number;
  height: number;
  fps: number;
  favorite: boolean;
  /** `null` shows the game name. */
  title: string | null;
  /** The separate tracks in file order (Game, Discord, Mic). Empty: no tracks file (an older clip or an export). */
  tracks: TrackInfo[];
}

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

/** fn8_types::config::ClipConfig */
export interface ClipConfig {
  seconds: number;
  limit_bytes: number;
  profile: EncodeProfile;
  copy_to_clipboard: boolean;
}

/** fn8_types::config::CaptureConfig */
export interface CaptureConfig {
  mode: CaptureMode;
  max_fps: number;
  cursor: boolean;
}

/** fn8_types::config::AudioConfig */
export interface AudioConfig {
  source: AudioSource;
  microphone: boolean;
  /** Endpoint ID of the microphone; null = the Windows default input device. */
  microphone_device: string | null;
  /** Mix Discord voice chat into the clip (with source "game_only"). */
  discord_voice: boolean;
  /** AAC bits per second. */
  bitrate: number;
  /** Even out the clip loudness on save. */
  normalize: boolean;
}

/** fn8_types::config::HotkeyConfig */
export interface HotkeyConfig {
  /** Windows virtual-key code. */
  save_vk: number;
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
}

/** fn8_types::config::UiConfig. Only fn8-ui reads it. */
export interface UiConfig {
  theme: Theme;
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
  | { kind: "custom"; limit_bytes: number; max_height: number | null; max_fps: number | null };

/** fn8_types::budget::OutputFormat */
export interface OutputFormat {
  width: number;
  height: number;
  fps: number;
  below_quality_floor: boolean;
}

/** fn8_export::Segment: one kept range of the source clip. */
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
  /** Kept ranges, in order. One segment is a trim; several are cuts. */
  segments: Segment[];
  target: ExportTarget;
  audio_bitrate: number;
}

/** fn8_ui::ExportPrediction */
export interface ExportPrediction {
  target: ExportTarget;
  duration_ms: number;
  limit_bytes: number | null;
  predicted_bytes: number;
  /** `null` when the limit leaves nothing for video. */
  video_bitrate: number | null;
  audio_bitrate: number;
  output: OutputFormat;
  fits_limit: boolean;
  keyframe_copy_only: boolean;
}

/** fn8_ui::ExportRequest */
export interface ExportRequest {
  clip_path: string;
  /** Kept ranges, in order. One segment is a trim; several are cuts. */
  segments: Segment[];
  target: ExportTarget;
  copy_to_clipboard: boolean;
  keyframe_copy: boolean;
}

/** fn8_ui::DeletedClip */
export interface DeletedClip {
  clip: ClipMeta;
  can_undo: boolean;
}

/** fn8_ui::HotkeyTestResult */
export interface HotkeyTestResult {
  pressed: boolean;
  vk: number;
  key_name: string;
}

/** fn8_ui::UiEvent: the Tauri event "fn8://event". */
export type UiEvent =
  | { type: "status"; status: Status | null }
  | { type: "clip_saved"; path: string; bytes: number }
  | { type: "recorder_error"; message: string }
  | { type: "export_progress"; done_ms: number; total_ms: number };

/** fn8_ui::AppInfo */
export interface AppInfo {
  /** The installed version, for example "0.1.412". */
  version: string;
  /** The short git commit. `null`: a development build. */
  sha: string | null;
  config_path: string | null;
}

/** fn8_ui::UpdateInfo: a complete newer package in the local update folder. */
export interface UpdateInfo {
  version: string;
  sha: string;
  /** UTC, "YYYY-MM-DDTHH:MM:SSZ". */
  built_at: string;
  /** The subjects of the merge commits since the previous package. */
  notes: string[];
  package: string;
}

/** fn8_ui::RunningProgram */
export interface RunningProgram {
  exe: string;
  /** True when the program has a visible window. */
  window: boolean;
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
