// Contract test: the JSON that Rust writes (crates/fn8-ui/tests/contract.rs)
// must parse with the TypeScript types in types.ts. Each shape below lists
// every key of its type (the `satisfies Shape<T>` check makes a missing or
// extra key a type error), and the test rejects JSON with other keys.

import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";

import { parseTrackAudio } from "./audio";
import { DEFAULT_SETTINGS, exportSettings, hasAv1, predictExport, profileEncoding } from "./budget";
import { newEdits, validateEdits } from "./edits";
import { followExport, originalOf } from "./exports";
import appInfo from "./fixtures/app_info.json";
import bufferTable from "./fixtures/buffer_table.json";
import clips from "./fixtures/clips.json";
import config from "./fixtures/config.json";
import deleted from "./fixtures/deleted.json";
import editsFixture from "./fixtures/edits.json";
import events from "./fixtures/events.json";
import exportErrors from "./fixtures/export_errors.json";
import exportJobs from "./fixtures/export_jobs.json";
import filter from "./fixtures/filter.json";
import gpus from "./fixtures/gpus.json";
import gamePrograms from "./fixtures/game_programs.json";
import gameScan from "./fixtures/game_scan.json";
import hotkey from "./fixtures/hotkey.json";
import logExports from "./fixtures/log_exports.json";
import pcCheckFixture from "./fixtures/pc_check.json";
import predictions from "./fixtures/predictions.json";
import programs from "./fixtures/programs.json";
import statusFixture from "./fixtures/status.json";
import storage from "./fixtures/storage.json";
import subtitleRules from "./fixtures/subtitle_rules.json";
import highlightsFixture from "./fixtures/highlights.json";
import subtitlesFixture from "./fixtures/subtitles.json";
import speakersFixture from "./fixtures/speakers.json";
import speakerRules from "./fixtures/speaker_rules.json";
import updateInfo from "./fixtures/update_info.json";
import versions from "./fixtures/versions.json";
import { COPY_NEEDS_REENCODE, exportFailure } from "./format";
import { editedPath, MockBackend } from "./mock";
import type {
  AppInfo,
  AdvancedConfig,
  AudioConfig,
  BufferHealth,
  CaptureConfig,
  ClipConfig,
  ClipCopy,
  ClipEdits,
  ClipFilter,
  ClipMeta,
  EditedVersion,
  FileFacts,
  ClipHighlight,
  HighlightGame,
  HighlightLabel,
  HighlightMark,
  HighlightsUsage,
  Config,
  ConfirmConfig,
  DeletedClip,
  DiskStatus,
  EncodeProfile,
  ExportPrediction,
  ExportPredictionRequest,
  ExportState,
  ExportTarget,
  GameProgram,
  GpuInfo,
  Resolution,
  GameOverride,
  GameScan,
  GamesConfig,
  HighlightsConfig,
  HighlightsStatus,
  HotkeyConfig,
  HotkeyTestResult,
  KeyPress,
  LostDetection,
  LogExport,
  LogExportError,
  PcCheck,
  PcFinding,
  OutputFormat,
  Part,
  PressResult,
  QueuedExport,
  ModelState,
  FontFamily,
  SubtitleLine,
  SubtitlePosition,
  Subtitles,
  SubtitlesConfig,
  SubtitlesRequest,
  SubtitlesStart,
  SubtitlesStep,
  SubtitlesWorkspace,
  SubtitleStyle,
  SubtitleWord,
  Transcript,
  FoundSpeaker,
  RecognizedVoice,
  Slot,
  Speaker,
  SpeakerChange,
  SpeakerEdit,
  SpeakerSegment,
  SplitSummary,
  VoiceInfo,
  VoiceSplit,
  RunningProgram,
  Status,
  StorageConfig,
  StorageUsage,
  ScanGame,
  TextItem,
  TrackInfo,
  TrackMix,
  UiConfig,
  UpdatesConfig,
  UiEvent,
  UpdateInfo,
} from "./types";

/** Throws with a JSON path when the value does not match. */
type Check = (value: unknown, at: string) => void;
type Shape<T> = { [K in keyof T]-?: Check };
/** The settings of a case of predictions.json that differ from the default config. */
type CaseSettings = { resolution: Resolution; max_fps: number; audio_bitrate: number; advanced: AdvancedConfig };
/** One case of predictions.json: the request, the profile, AV1 support, the settings and the Rust answer. */
type PredictionCase = { request: ExportPredictionRequest; profile: EncodeProfile; av1: boolean; settings: CaseSettings | null; prediction: ExportPrediction };

/** The export settings of a case: the default config with the settings of the case. */
function caseSettings(settings: CaseSettings | null) {
  if (settings === null) return DEFAULT_SETTINGS;
  return exportSettings({
    ...(config as Config),
    clip: { ...(config as Config).clip, resolution: settings.resolution },
    capture: { ...(config as Config).capture, max_fps: settings.max_fps },
    audio: { ...(config as Config).audio, bitrate: settings.audio_bitrate },
    advanced: settings.advanced,
  });
}

const fail = (at: string, want: string, value: unknown): never => {
  throw new Error(`${at}: expected ${want}, got ${JSON.stringify(value)}`);
};
const str: Check = (v, at) => void (typeof v === "string" || fail(at, "string", v));
const bool: Check = (v, at) => void (typeof v === "boolean" || fail(at, "boolean", v));
const uint: Check = (v, at) =>
  void ((Number.isSafeInteger(v) && (v as number) >= 0) || fail(at, "unsigned safe integer", v));
const int: Check = (v, at) => void (Number.isSafeInteger(v) || fail(at, "safe integer", v));
const num: Check = (v, at) => void ((typeof v === "number" && Number.isFinite(v)) || fail(at, "finite number", v));
const nullable =
  (check: Check): Check =>
  (v, at) =>
    v === null || check(v, at);
const oneOf =
  (...values: string[]): Check =>
  (v, at) =>
    void (values.includes(v as string) || fail(at, values.join(" | "), v));
const array =
  (check: Check): Check =>
  (v, at) => {
    if (!Array.isArray(v)) fail(at, "array", v);
    (v as unknown[]).forEach((item, i) => check(item, `${at}[${i}]`));
  };
/** A map with string keys (a Rust `BTreeMap<String, _>`): each value must pass `check`. */
const dict =
  (check: Check): Check =>
  (v, at) => {
    if (typeof v !== "object" || v === null || Array.isArray(v)) fail(at, "object", v);
    for (const [key, item] of Object.entries(v as Record<string, unknown>)) check(item, `${at}[${JSON.stringify(key)}]`);
  };
/** A key that Rust leaves out for `None` (`skip_serializing_if`): it can be missing, and when it is there it must pass `check`. */
const OPTIONAL = Symbol("optional");
const optional = (check: Check): Check => Object.assign((v: unknown, at: string) => check(v, at), { [OPTIONAL]: true });
const object =
  <T>(shape: Shape<T>): Check =>
  (v, at) => {
    if (typeof v !== "object" || v === null || Array.isArray(v)) fail(at, "object", v);
    const record = v as Record<string, unknown>;
    const entries = Object.entries(shape) as [string, Check & { [OPTIONAL]?: true }][];
    const keys = Object.keys(record);
    const known = keys.every((key) => key in shape);
    const complete = entries.every(([key, check]) => check[OPTIONAL] === true || key in record);
    if (!known || !complete) fail(`${at} keys`, Object.keys(shape).sort().join(", "), keys.sort());
    for (const [key, check] of entries) if (key in record) check(record[key], `${at}.${key}`);
  };

const hex: Check = (v, at) => void ((typeof v === "string" && /^#[0-9A-Fa-f]{6}$/.test(v)) || fail(at, "#RRGGBB", v));
const subtitleStyle = object<SubtitleStyle>({
  kind: oneOf("line", "pop"),
  size: oneOf("s", "m", "l"),
  font: str,
  color: hex,
  highlight: hex,
  position: nullable(object<SubtitlePosition>({ x: num, y: num })),
});
const subtitleLine = object<SubtitleLine>({
  start_ms: uint,
  end_ms: uint,
  words: array(object<SubtitleWord>({ text: str, start_ms: uint, end_ms: uint })),
  track: oneOf("mic", "discord", "mix"),
  speaker: optional(uint),
  unsure: optional(oneOf("share", "no_segment", "limit")),
  share: optional(uint),
});
const voiceTrack = oneOf("mic", "discord", "mix");
const speaker = object<Speaker>({
  number: uint,
  name: optional(str),
  color: hex,
  hidden: bool,
  source: voiceTrack,
  voice: optional(str),
  recognized: bool,
  not_voices: optional(array(str)),
  found: optional(array(uint)),
});
const voiceSplit = object<VoiceSplit>({
  voices_found: uint,
  speakers: array(
    object<FoundSpeaker>({
      number: uint,
      track: voiceTrack,
      speech_ms: uint,
      print: optional(array(num)),
      voice: optional(object<RecognizedVoice>({ id: str, name: str, color: hex, similarity: uint })),
    }),
  ),
  segments: array(object<SpeakerSegment>({ start_ms: uint, end_ms: uint, speaker: uint })),
});
const transcript = object<Transcript>({ lines: array(subtitleLine), tracks: array(voiceTrack), split: optional(voiceSplit) });

const clipEdits = object<ClipEdits>({
  start_ms: uint,
  end_ms: uint,
  parts: array(object<Part>({ start_ms: uint, end_ms: uint, removed: bool, speed: oneOf("0.5x", "1x", "2x", "4x") })),
  crop_9x16: nullable(num),
  texts: array(object<TextItem>({ start_ms: uint, end_ms: uint, text: str, x: num, y: num, size: oneOf("s", "m", "l") })),
  tracks: array(object<TrackMix>({ id: oneOf("game", "discord", "music", "mic"), gain_db: int, muted: bool })),
  mix_gain_db: int,
  mix_muted: bool,
  smooth: bool,
  subtitles: optional(object<Subtitles>({ style: subtitleStyle, lines: array(subtitleLine), speakers: optional(array(speaker)) })),
});

const exportTarget: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  if (kind === "custom") {
    object<Extract<ExportTarget, { kind: "custom" }>>({ kind: str, limit_bytes: uint, max_height: nullable(uint), max_fps: nullable(uint) })(v, at);
  } else if (kind === "bitrate") {
    object<Extract<ExportTarget, { kind: "bitrate" }>>({ kind: str, video_bitrate: uint, max_height: nullable(uint), max_fps: nullable(uint) })(v, at);
  } else if (kind === "quality") {
    object<Extract<ExportTarget, { kind: "quality" }>>({ kind: str, quality: uint, max_height: nullable(uint), max_fps: nullable(uint) })(v, at);
  } else object<{ kind: string }>({ kind: oneOf("original", "fit_20mb", "fit_50mb") })(v, at);
};

const advancedConfig = object<AdvancedConfig>({
  enabled: bool,
  size_mode: oneOf("limit", "bitrate", "quality"),
  video_bitrate: uint,
  quality: uint,
  min_bits_per_pixel: nullable(num),
  encoder_speed: oneOf("fast", "balanced", "slow"),
  gpu: nullable(str),
});
const resolution = oneOf("auto", "720p", "1080p", "1440p", "2160p");

const pressResult: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  const shapes: Record<PressResult["kind"], Check> = {
    saving: object<Extract<PressResult, { kind: "saving" }>>({ kind: str }),
    saved: object<Extract<PressResult, { kind: "saved" }>>({ kind: str, path: str, bytes: uint }),
    buffer_off: object<Extract<PressResult, { kind: "buffer_off" }>>({ kind: str }),
    test: object<Extract<PressResult, { kind: "test" }>>({ kind: str }),
    save_failed: object<Extract<PressResult, { kind: "save_failed" }>>({ kind: str, reason: str }),
    no_frames: object<Extract<PressResult, { kind: "no_frames" }>>({ kind: str }),
    disk_full: object<Extract<PressResult, { kind: "disk_full" }>>({ kind: str, free_bytes: uint }),
  };
  const check = shapes[kind as PressResult["kind"]];
  if (!check) fail(`${at}.kind`, Object.keys(shapes).join(" | "), kind);
  check(v, at);
};

const bufferHealth: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  const shapes: Record<BufferHealth["kind"], Check> = {
    idle: object<Extract<BufferHealth, { kind: "idle" }>>({ kind: str }),
    starting: object<Extract<BufferHealth, { kind: "starting" }>>({ kind: str }),
    ok: object<Extract<BufferHealth, { kind: "ok" }>>({ kind: str }),
    restarting: object<Extract<BufferHealth, { kind: "restarting" }>>({ kind: str, reason: str }),
    failed: object<Extract<BufferHealth, { kind: "failed" }>>({ kind: str, reason: str }),
  };
  const check = shapes[kind as BufferHealth["kind"]];
  if (!check) fail(`${at}.kind`, Object.keys(shapes).join(" | "), kind);
  check(v, at);
};

const status = object<Status>({
  state: oneOf("off", "buffering", "saving", "error"),
  game: nullable(str),
  game_path: nullable(str),
  watching: bool,
  clip_seconds: uint,
  limit_bytes: uint,
  encoder: str,
  error: nullable(str),
  last_press: nullable(object<KeyPress>({ key: str, at_ms: uint, buffer_on: bool, result: pressResult })),
  health: bufferHealth,
  buffer_restarts: uint,
  buffer_mode: oneOf("off", "auto", "on"),
  version: str,
  highlights: object<HighlightsStatus>({
    state: oneOf("off", "idle", "unsupported", "game_off", "watching", "lost"),
    lost: nullable(object<LostDetection>({ game: str, since_ms: uint, reason: oneOf("picture_shape", "black_bars") })),
  }),
  disk: object<DiskStatus>({ state: oneOf("ok", "low", "full"), free_bytes: uint }),
  mic_held: bool,
});

const pcCheck = object<PcCheck>({
  at_ms: uint,
  findings: array(
    object<PcFinding>({
      id: str,
      group: oneOf("recorders", "hotkey", "overlays", "pc_state", "anti_cheat"),
      level: oneOf("blocks", "may_affect", "info"),
      name: str,
      detail: str,
      fix: nullable(str),
    }),
  ),
});

const uiEvent: Check = (v, at) => {
  const type = (v as { type?: unknown } | null)?.type;
  const shapes: Record<UiEvent["type"], Check> = {
    status: object<Extract<UiEvent, { type: "status" }>>({ type: str, status: nullable(status) }),
    clip_saved: object<Extract<UiEvent, { type: "clip_saved" }>>({ type: str, path: str, bytes: uint }),
    highlight_saved: object<Extract<UiEvent, { type: "highlight_saved" }>>({ type: str, path: str, bytes: uint, replaced: array(str), expired: uint }),
    recorder_error: object<Extract<UiEvent, { type: "recorder_error" }>>({ type: str, message: str }),
    exports: object<Extract<UiEvent, { type: "exports" }>>({ type: str, jobs: array(queuedExport) }),
    update_progress: object<Extract<UiEvent, { type: "update_progress" }>>({ type: str, done_bytes: uint, total_bytes: uint }),
    subtitle_model: object<Extract<UiEvent, { type: "subtitle_model" }>>({ type: str, model: (m, path) => modelState(m, path) }),
    voice_model: object<Extract<UiEvent, { type: "voice_model" }>>({ type: str, model: (m, path) => modelState(m, path) }),
    pc_check: object<Extract<UiEvent, { type: "pc_check" }>>({ type: str, check: pcCheck }),
    thumb_ready: object<Extract<UiEvent, { type: "thumb_ready" }>>({ type: str, path: str, thumb: str }),
    library_changed: object<Extract<UiEvent, { type: "library_changed" }>>({ type: str }),
    mic_level: object<Extract<UiEvent, { type: "mic_level" }>>({ type: str, health: oneOf("open", "muted", "reopening", "failed"), peak_db: int }),
  };
  const check = shapes[type as UiEvent["type"]];
  if (!check) fail(`${at}.type`, Object.keys(shapes).join(" | "), type);
  check(v, at);
};

const fileFacts = object<FileFacts>({ bytes: uint, duration_ms: uint, width: uint, height: uint, fps: uint, limit_bytes: nullable(uint) });

const highlightKind = oneOf("kill", "ace", "clutch", "death");
const highlightLabel: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  if (kind === "kills") object<Extract<HighlightLabel, { kind: "kills" }>>({ kind: str, count: uint })(v, at);
  else object<{ kind: string }>({ kind: oneOf("ace", "clutch", "kill", "death") })(v, at);
};
const highlightMark = object<HighlightMark>({ kind: highlightKind, at_ms: uint });
const highlightGame = object<HighlightGame>({ game: str, kinds: array(highlightKind) });
const highlightsStatus = object<HighlightsStatus>({
  state: oneOf("off", "idle", "unsupported", "game_off", "watching", "lost"),
  lost: nullable(object<LostDetection>({ game: str, since_ms: uint, reason: oneOf("picture_shape", "black_bars") })),
});
const highlightsConfig = object<HighlightsConfig>({ enabled: bool, kill: bool, multi_kill: bool, ace: bool, clutch: bool, death: bool, cap_bytes: uint, sound: bool, games_off: array(str) });

const clipMeta = object<ClipMeta>({
  path: str,
  game: str,
  created_unix_ms: uint,
  duration_ms: uint,
  bytes: uint,
  limit_bytes: nullable(uint),
  width: uint,
  height: uint,
  fps: uint,
  favorite: bool,
  title: nullable(str),
  tracks: array(
    object<TrackInfo>({ id: oneOf("game", "discord", "music", "mic"), title: oneOf("Game", "Discord", "Music", "Mic"), channels: uint }),
  ),
  bookmarks: array(uint),
  edited: nullable(object<EditedVersion>({ path: str, up_to_date: bool, original: fileFacts, target: nullable(exportTarget) })),
  last_target: nullable(exportTarget),
  highlight: optional(object<ClipHighlight>({ label: nullable(highlightLabel), marks: array(highlightMark), listed: bool, kept: bool })),
  thumb: optional(str),
});

const clipCopy: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  if (kind === "copied") object<Extract<ClipCopy, { kind: "copied" }>>({ kind: str, path: str })(v, at);
  else object<Extract<ClipCopy, { kind: "queued" }>>({ kind: oneOf("queued"), id: uint })(v, at);
};

const exportState: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  const shapes: Record<ExportState["kind"], Check> = {
    queued: object<Extract<ExportState, { kind: "queued" }>>({ kind: str }),
    running: object<Extract<ExportState, { kind: "running" }>>({
      kind: str,
      done_ms: uint,
      total_ms: uint,
      step: optional(object<SubtitlesStep>({ step: oneOf("transcribing", "splitting"), track: voiceTrack, done_ms: uint, total_ms: uint })),
    }),
    done: object<Extract<ExportState, { kind: "done" }>>({ kind: str, clip: clipMeta, copied: bool }),
    transcribed: object<Extract<ExportState, { kind: "transcribed" }>>({
      kind: str,
      lines: uint,
      written: bool,
      split: optional(object<SplitSummary>({ speakers: uint, voices_found: uint, recognized: uint })),
    }),
    failed: object<Extract<ExportState, { kind: "failed" }>>({ kind: str, error: str }),
    cancelled: object<Extract<ExportState, { kind: "cancelled" }>>({ kind: str }),
  };
  const check = shapes[kind as ExportState["kind"]];
  if (!check) fail(`${at}.kind`, Object.keys(shapes).join(" | "), kind);
  check(v, at);
};

const queuedExport = object<QueuedExport>({
  id: uint,
  clip_path: str,
  target: exportTarget,
  keyframe_copy: bool,
  output: oneOf("save", "save_as_new"),
  state: exportState,
  added_unix_ms: uint,
  run_now: bool,
  kind: oneOf("export", "subtitles", "auto_subtitles", "split_voices"),
});

function modelState(v: unknown, at: string) {
  const state = (v as { state?: unknown } | null)?.state;
  const shapes: Record<ModelState["state"], Check> = {
    none: object<Extract<ModelState, { state: "none" }>>({ state: str, download_bytes: uint, disk_bytes: uint }),
    downloading: object<Extract<ModelState, { state: "downloading" }>>({ state: str, done_bytes: uint, total_bytes: uint }),
    failed: object<Extract<ModelState, { state: "failed" }>>({ state: str, reason: oneOf("network", "check", "disk_full"), download_bytes: uint, disk_bytes: uint }),
    ready: object<Extract<ModelState, { state: "ready" }>>({ state: str, disk_bytes: uint }),
  };
  const check = shapes[state as ModelState["state"]];
  if (!check) fail(`${at}.state`, Object.keys(shapes).join(" | "), state);
  check(v, at);
}

const subtitlesStart: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  if (kind === "transcript") object<Extract<SubtitlesStart, { kind: "transcript" }>>({ kind: str, edits: clipEdits })(v, at);
  else object<Extract<SubtitlesStart, { kind: "queued" }>>({ kind: oneOf("queued"), id: uint })(v, at);
};

/** One case of subtitle_rules.json: the engine's answer for one time of a clip. */
type RuleCase = { name: string; edits: ClipEdits; at_ms: number; line: number | null; current_word: number | null };
/** subtitles.json: the shapes of the subtitles of WP-SB2. */
type SubtitlesShapes = {
  models: ModelState[];
  request: SubtitlesRequest;
  starts: SubtitlesStart[];
  transcript: Transcript;
  edits: ClipEdits;
  jobs: QueuedExport[];
  events: UiEvent[];
  fonts: FontFamily[];
};
/** One line that the picture shows in a case of speaker_rules.json. */
type ShownLine = { line: number; slot: Slot; shared: boolean; start_ms: number; color: string; current_word: number | null; word_color: string | null };
/** One case of speaker_rules.json: the engine's answer (the 2 slots) for one time of a clip with several speakers. */
type SpeakerRuleCase = { name: string; edits: ClipEdits; at_ms: number; shows: ShownLine[] };
/** speakers.json: the shapes of several speakers of WP-SB4. */
type SpeakersShapes = {
  voice_models: ModelState[];
  transcript: Transcript;
  edits: ClipEdits;
  changes: { name: string; change: SpeakerChange; result: SpeakerEdit }[];
  voices: VoiceInfo[];
  jobs: QueuedExport[];
  events: UiEvent[];
  colors: string[];
  workspace: SubtitlesWorkspace;
};
const speakerChange: Check = (v, at) => {
  const kind = (v as { kind?: unknown } | null)?.kind;
  const shapes: Record<SpeakerChange["kind"], Check> = {
    move_lines: object<Extract<SpeakerChange, { kind: "move_lines" }>>({ kind: str, lines: array(uint), speaker: uint }),
    new_speaker: object<Extract<SpeakerChange, { kind: "new_speaker" }>>({ kind: str, lines: array(uint) }),
    merge: object<Extract<SpeakerChange, { kind: "merge" }>>({ kind: str, from: uint, into: uint }),
    split_line: object<Extract<SpeakerChange, { kind: "split_line" }>>({ kind: str, line: uint, word: uint }),
    rename: object<Extract<SpeakerChange, { kind: "rename" }>>({ kind: str, speaker: uint, name: str }),
    take_voice: object<Extract<SpeakerChange, { kind: "take_voice" }>>({ kind: str, speaker: uint, voice: str }),
    not_voice: object<Extract<SpeakerChange, { kind: "not_voice" }>>({ kind: str, speaker: uint }),
    hide: object<Extract<SpeakerChange, { kind: "hide" }>>({ kind: str, speaker: uint, hidden: bool }),
    show_only: object<Extract<SpeakerChange, { kind: "show_only" }>>({ kind: str, speaker: uint }),
    color: object<Extract<SpeakerChange, { kind: "color" }>>({ kind: str, speaker: uint, color: hex }),
  };
  const check = shapes[kind as SpeakerChange["kind"]];
  if (!check) fail(`${at}.kind`, Object.keys(shapes).join(" | "), kind);
  check(v, at);
};
/** highlights.json: the shapes of the list Highlights (WP-AC8) and the answers of the engine for the rules of the screens. */
export type HighlightsShapes = {
  cards: ClipMeta[];
  usage: HighlightsUsage;
  expiry: { cap_bytes: number; room_bytes: number; expiring: string[] }[];
  rooms: { limit_bytes: number; size_mode: "limit" | "bitrate" | "quality" | null; newest_bytes: number; room_bytes: number }[];
  labels: { label: HighlightLabel; text: string }[];
  games: { real: HighlightGame[]; mock: HighlightGame[] };
  states: { config: HighlightsConfig; game: string | null; state: HighlightsStatus["state"] }[];
  statuses: HighlightsStatus[];
};

const checks = {
  status,
  clips: array(clipMeta),
  config: object<Config>({
    clip: object<ClipConfig>({ seconds: uint, limit_bytes: uint, profile: oneOf("fluid", "sharp", "classic"), copy_to_clipboard: bool, resolution: oneOf("auto", "720p", "1080p", "1440p", "2160p"), long_seconds: uint }),
    capture: object<CaptureConfig>({ mode: oneOf("monitor", "window"), max_fps: uint, cursor: bool, desktop: bool, buffer_mode: oneOf("off", "auto", "on") }),
    audio: object<AudioConfig>({
      source: oneOf("game_only", "system", "off"),
      microphone: bool,
      microphone_device: nullable(str),
      discord_voice: bool,
      music: bool,
      bitrate: uint,
      normalize: bool,
      balance: bool,
      noise_suppression: bool,
      push_to_talk_vk: uint,
      push_to_talk_mods: uint,
    }),
    hotkey: object<HotkeyConfig>({ save_vk: uint, save_mods: uint, long_vk: uint, long_mods: uint, bookmark_vk: uint, bookmark_mods: uint }),
    confirm: object<ConfirmConfig>({ sound: bool, volume: uint }),
    storage: object<StorageConfig>({ folder: nullable(str), cap_bytes: nullable(uint) }),
    games: object<GamesConfig>({
      auto_arm: bool,
      allow: array(str),
      deny: array(str),
      folders: array(str),
      overrides: dict(
        object<GameOverride>({ clip_seconds: nullable(uint), profile: nullable(oneOf("fluid", "sharp", "classic")), microphone: nullable(bool), discord_voice: nullable(bool) }),
      ),
    }),
    ui: object<UiConfig>({
      theme: oneOf("dark", "light", "system"),
      motion: bool,
      preview: bool,
      wait_for_game: bool,
      subtitle_style: nullable(subtitleStyle),
      subtitles_workspace: object<SubtitlesWorkspace>({ clip_lanes_unfolded: bool, unfolded_speakers: array(uint) }),
    }),
    updates: object<UpdatesConfig>({ check_online: bool }),
    advanced: advancedConfig,
    subtitles: object<SubtitlesConfig>({ auto: bool, remember_voices: bool, own_name: str }),
    highlights: object<HighlightsConfig>({ enabled: bool, kill: bool, multi_kill: bool, ace: bool, clutch: bool, death: bool, cap_bytes: uint, sound: bool, games_off: array(str) }),
    start_with_windows: bool,
  }),
  storage: object<StorageUsage>({ used_bytes: uint, cap_bytes: nullable(uint), clip_count: uint, clip_folder: str }),
  hotkey: object<HotkeyTestResult>({ pressed: bool, vk: uint, key_name: str }),
  deleted: object<DeletedClip>({ clip: clipMeta, can_undo: bool }),
  predictions: array(
    object<PredictionCase>({
      request: object<ExportPredictionRequest>({
        source_width: uint,
        source_height: uint,
        source_fps: uint,
        source_bytes: uint,
        source_duration_ms: uint,
        edits: clipEdits,
        target: exportTarget,
        audio_bitrate: uint,
        keyframe_copy: bool,
      }),
      profile: oneOf("fluid", "sharp", "classic"),
      av1: bool,
      settings: nullable(object<CaseSettings>({ resolution, max_fps: uint, audio_bitrate: uint, advanced: advancedConfig })),
      prediction: object<ExportPrediction>({
        target: exportTarget,
        output_ms: uint,
        limit_bytes: nullable(uint),
        predicted_bytes: uint,
        video_bitrate: nullable(uint),
        audio_bitrate: uint,
        output: object<OutputFormat>({ width: uint, height: uint, fps: uint, below_quality_floor: bool }),
        fits_limit: bool,
        estimated_ms: uint,
      }),
    }),
  ),
  filter: object<ClipFilter>({
    game: nullable(str),
    favorites_only: bool,
    query: nullable(str),
    sort: oneOf("newest", "oldest", "largest", "smallest"),
    list: optional(oneOf("clips", "highlights")),
  }),
  events: array(uiEvent),
  app_info: object<AppInfo>({ version: str, sha: nullable(str), config_path: nullable(str) }),
  update_info: object<UpdateInfo>({ version: str, sha: str, built_at: str, notes: array(str), package: nullable(str) }),
  programs: array(object<RunningProgram>({ exe: str, window: bool })),
  game_scan: object<GameScan>({
    games: array(object<ScanGame>({ id: str, name: str, source: oneOf("steam", "epic", "riot", "battle_net", "ubisoft", "ea", "gog", "xbox", "folder"), folder: str })),
    missing_folders: array(str),
  }),
  game_programs: array(object<GameProgram>({ exe: str, path: str })),
  edits: clipEdits,
  export_errors: array(str),
  pc_check: object<{ check: PcCheck; event: UiEvent }>({ check: pcCheck, event: uiEvent }),
  buffer_table: array(
    object<{ row: string; status: Status; bullet: NonNullable<Status["buffer_mode"]> }>({ row: str, status, bullet: oneOf("off", "auto", "on") }),
  ),
  log_exports: object<{ folder: string; exports: LogExport[]; errors: LogExportError[] }>({
    folder: str,
    exports: array(object<LogExport>({ path: str, bytes: uint, copied: bool })),
    errors: array((v, at) => {
      const kind = (v as { kind?: unknown } | null)?.kind;
      if (kind === "other") object<Extract<LogExportError, { kind: "other" }>>({ kind: str, message: str })(v, at);
      else object<{ kind: string }>({ kind: oneOf("disk_full", "no_access") })(v, at);
    }),
  }),
  export_jobs: array(queuedExport),
  gpus: array(object<GpuInfo>({ name: str, h264: bool, av1: bool })),
  versions: object<{ clip: ClipMeta; copies: ClipCopy[] }>({ clip: clipMeta, copies: array(clipCopy) }),
  subtitles: object<SubtitlesShapes>({
    models: array(modelState),
    request: object<SubtitlesRequest>({ clip_path: str }),
    starts: array(subtitlesStart),
    transcript,
    edits: clipEdits,
    jobs: array(queuedExport),
    events: array(uiEvent),
    fonts: array(object<FontFamily>({ name: str, bold: bool })),
  }),
  subtitle_rules: array(object<RuleCase>({ name: str, edits: clipEdits, at_ms: uint, line: nullable(uint), current_word: nullable(uint) })),
  speakers: object<SpeakersShapes>({
    voice_models: array(modelState),
    transcript,
    edits: clipEdits,
    changes: array(
      object<SpeakersShapes["changes"][number]>({
        name: str,
        change: speakerChange,
        result: object<SpeakerEdit>({ edits: clipEdits, line: nullable(uint) }),
      }),
    ),
    voices: array(object<VoiceInfo>({ id: str, name: str, color: hex, own: bool, clips: uint, last_unix_ms: uint })),
    jobs: array(queuedExport),
    events: array(uiEvent),
    colors: array(hex),
    workspace: object<SubtitlesWorkspace>({ clip_lanes_unfolded: bool, unfolded_speakers: array(uint) }),
  }),
  speaker_rules: array(
    object<SpeakerRuleCase>({
      name: str,
      edits: clipEdits,
      at_ms: uint,
      shows: array(
        object<ShownLine>({
          line: uint,
          slot: oneOf("lower", "upper"),
          shared: bool,
          start_ms: uint,
          color: hex,
          current_word: nullable(uint),
          word_color: nullable(hex),
        }),
      ),
    }),
  ),
  highlights: object<HighlightsShapes>({
    cards: array(clipMeta),
    usage: object<HighlightsUsage>({ used_bytes: uint, cap_bytes: uint, clip_count: uint, expiring: array(str), over_count: uint, over_bytes: uint, folder: str }),
    expiry: array(object<HighlightsShapes["expiry"][number]>({ cap_bytes: uint, room_bytes: uint, expiring: array(str) })),
    rooms: array(
      object<HighlightsShapes["rooms"][number]>({ limit_bytes: uint, size_mode: nullable(oneOf("limit", "bitrate", "quality")), newest_bytes: uint, room_bytes: uint }),
    ),
    labels: array(object<HighlightsShapes["labels"][number]>({ label: highlightLabel, text: str })),
    games: object<HighlightsShapes["games"]>({ real: array(highlightGame), mock: array(highlightGame) }),
    states: array(
      object<HighlightsShapes["states"][number]>({
        config: highlightsConfig,
        game: nullable(str),
        state: oneOf("off", "idle", "unsupported", "game_off", "watching", "lost"),
      }),
    ),
    statuses: array(highlightsStatus),
  }),
};

const fixtures: Record<keyof typeof checks, unknown> = {
  status: statusFixture,
  clips,
  config,
  storage,
  hotkey,
  deleted,
  predictions,
  filter,
  events,
  app_info: appInfo,
  update_info: updateInfo,
  programs,
  game_scan: gameScan,
  game_programs: gamePrograms,
  edits: editsFixture,
  export_errors: exportErrors,
  log_exports: logExports,
  pc_check: pcCheckFixture,
  buffer_table: bufferTable,
  export_jobs: exportJobs,
  gpus,
  versions,
  subtitles: subtitlesFixture,
  subtitle_rules: subtitleRules,
  speakers: speakersFixture,
  speaker_rules: speakerRules,
  highlights: highlightsFixture,
};

describe("Rust fixtures parse with the TypeScript types", () => {
  for (const [name, check] of Object.entries(checks) as [keyof typeof checks, Check][]) {
    test(name, () => check(fixtures[name], name));
  }

  test("the checker rejects a wrong value", () => {
    expect(() => checks.status({ ...statusFixture, state: "paused" }, "status")).toThrow("status.state");
    expect(() => checks.status({ ...statusFixture, extra: 1 }, "status")).toThrow();
    expect(() => checks.events([{ type: "status", status: null, extra: 1 }], "events")).toThrow();
    expect(() => checks.events([{ type: "new_thing" }], "events")).toThrow("events[0].type");
    expect(() => checks.export_jobs([{ ...exportJobs[2], state: { kind: "paused" } }], "export_jobs")).toThrow("export_jobs[0].state.kind");
    // The fixture has a job in each state.
    expect(new Set(exportJobs.map((job) => job.state.kind)).size).toBe(5);
    // A key that Rust leaves out may be missing, but an unknown key fails, and so does a wrong optional value.
    expect(() => checks.edits({ ...editsFixture, subtitles: { style: null, lines: [] } }, "edits")).toThrow("edits.subtitles.style");
    expect(() => checks.edits({ ...editsFixture, language: "nl" }, "edits")).toThrow("edits keys");
    // The 4 model states and the subtitles jobs in each end.
    expect(subtitlesFixture.models.map((m) => m.state)).toEqual(["none", "downloading", "failed", "ready"]);
    expect(subtitlesFixture.jobs.map((job) => job.kind)).toContain("auto_subtitles");
    // The log export: each kind of LogExportError, a zip on the clipboard and one that is not, and exact keys.
    expect(logExports.errors.map((e) => e.kind)).toEqual(["disk_full", "no_access", "other"]);
    expect(logExports.exports.map((e) => e.copied)).toEqual([true, false]);
    expect(() => checks.log_exports({ ...logExports, errors: [{ kind: "disk_full", message: "x" }] }, "log_exports")).toThrow("log_exports.errors[0] keys");
    expect(() => checks.log_exports({ ...logExports, errors: [{ kind: "full" }] }, "log_exports")).toThrow("log_exports.errors[0].kind");
    expect(() => checks.log_exports({ ...logExports, exports: [{ path: "a.zip", bytes: 1 }] }, "log_exports")).toThrow("log_exports.exports[0] keys");
    // The PC check: each level and each group, most severe first, and exact keys.
    const findings = pcCheckFixture.check.findings;
    expect(new Set(findings.map((f) => f.level))).toEqual(new Set(["blocks", "may_affect", "info"]));
    expect(new Set(findings.map((f) => f.group)).size).toBe(5);
    const order = ["blocks", "may_affect", "info"];
    expect(findings.map((f) => order.indexOf(f.level))).toEqual(findings.map((f) => order.indexOf(f.level)).sort());
    expect(() => checks.pc_check({ ...pcCheckFixture, check: { ...pcCheckFixture.check, findings: [{ ...findings[0], fix: undefined }] } }, "pc_check")).toThrow("pc_check.check.findings[0].fix");
    expect(() => checks.pc_check({ ...pcCheckFixture, check: { ...pcCheckFixture.check, findings: [{ ...findings[0], level: "warning" }] } }, "pc_check")).toThrow("pc_check.check.findings[0].level");
    // WP-U11: each kind of the buffer health is in a fixture.
    const healths = [statusFixture, ...events.flatMap((event) => ("status" in event && event.status ? [event.status] : []))].map((s) => s.health?.kind);
    expect(new Set(healths)).toEqual(new Set(["idle", "starting", "ok", "restarting", "failed"]));
  });

  test("the edits follow the rules of ClipEdits::validate in TypeScript too", () => {
    expect(validateEdits(editsFixture as ClipEdits, 30_000)).toBeNull();
    expect(validateEdits({ ...(editsFixture as ClipEdits), crop_9x16: 1.5 }, 30_000)).toBe("the crop position is outside 0.0 to 1.0");
  });

  test("the bytes of decode_track read back to the track", () => {
    const bytes = readFileSync(new URL("./fixtures/track_audio.bin", import.meta.url));
    const audio = parseTrackAudio(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength));
    expect(audio).toEqual({ sampleRate: 48_000, channels: 2, startMs: 12.5, gainDb: -3.25, samples: new Float32Array([0.5, -0.25, 1, 0]) });
  });
});

/** A Save (or a Save as new) through the mock export queue: the card of the result. */
async function save(mock: MockBackend, clip: ClipMeta, edits: ClipEdits, output: "save" | "save_as_new" = "save", target: ExportTarget = { kind: "fit_20mb" }) {
  mock.exportMs = 20;
  const job = await followExport(mock, { clip_path: clip.path, edits, target, copy_to_clipboard: false, keyframe_copy: false, output });
  return job.done;
}

/** Resolves when every job of the mock queue ended. */
async function untilFinished(mock: MockBackend) {
  const { promise, resolve } = Promise.withResolvers<void>();
  const finished = (list: QueuedExport[]) => list.every((job) => job.state.kind !== "queued" && job.state.kind !== "running");
  const stop = mock.onEvent((event) => {
    if (event.type === "exports" && finished(event.jobs)) resolve();
  });
  if (finished(await mock.exportJobs())) resolve();
  await promise;
  stop();
}

const ALL: ClipFilter = { game: null, favorites_only: false, query: null, sort: "newest" };
const stateOf = async (mock: MockBackend, id: number) => (await mock.exportJobs()).find((job) => job.id === id)?.state.kind;

describe("clip versions in the browser mock (the rules of the Rust backend)", () => {
  test("the fixture card shows its edited version and keeps the facts of the original", () => {
    const card = versions.clip as ClipMeta;
    expect(card.edited?.path).toBe(editedPath(card.path));
    expect(card.edited?.up_to_date).toBe(true);
    expect(card.edited?.target).toEqual({ kind: "fit_20mb" });
    expect(originalOf(card).duration_ms).toBe(60_000);
    expect(card.duration_ms).toBe(40_000);
  });

  test("Save keeps one card, Original keeps the edits, Save as new adds a card and keeps the edited target", async () => {
    const mock = new MockBackend();
    const before = await mock.listClips(ALL);
    const source = before[4];
    const edits = { ...newEdits(source.duration_ms), end_ms: 40_000 };
    await mock.setClipEdits(source.path, edits);
    const card = await save(mock, source, edits);
    expect(card.path).toBe(source.path);
    const original = { bytes: source.bytes, duration_ms: source.duration_ms, width: source.width, height: source.height, fps: source.fps, limit_bytes: source.limit_bytes };
    expect(card.edited).toEqual({ path: editedPath(source.path), up_to_date: true, original, target: { kind: "fit_20mb" } });
    expect(card.duration_ms).toBe(40_000);
    expect(card.last_target).toEqual({ kind: "fit_20mb" });
    expect((await mock.listClips(ALL)).length).toBe(before.length);
    // A Save as new with another target changes the last target, never the edited target.
    const made = await save(mock, source, edits, "save_as_new", { kind: "fit_50mb" });
    expect(made.path).not.toBe(source.path);
    expect((await mock.listClips(ALL)).length).toBe(before.length + 1);
    const after = (await mock.listClips(ALL)).find((c) => c.path === source.path);
    expect(after?.last_target).toEqual({ kind: "fit_50mb" });
    expect(after?.edited?.target).toEqual({ kind: "fit_20mb" });
    // A second Save replaces the edited version: still one card for the clip.
    const shorter = { ...edits, end_ms: 30_000 };
    await mock.setClipEdits(source.path, shorter);
    expect((await mock.listClips(ALL)).find((c) => c.path === source.path)?.edited?.up_to_date).toBe(false);
    expect((await save(mock, source, shorter)).duration_ms).toBe(30_000);
    expect((await mock.listClips(ALL)).length).toBe(before.length + 1);
    // Original: the edited version goes to the recycler, the edits stay, the clipboard follows the clip.
    mock.setClipboard([editedPath(source.path)]);
    const reverted = await mock.revertToOriginal(source.path);
    expect(reverted.edited).toBeNull();
    expect(reverted.bytes).toBe(source.bytes);
    expect(mock.audit.recycled).toEqual([editedPath(source.path)]);
    expect(await mock.getClipEdits(source.path)).toEqual(shorter);
    expect(mock.clipboardFiles()).toEqual([source.path]);
  });

  test("the clipboard swap replaces only the original of the same clip, and reports the copy", async () => {
    const mock = new MockBackend();
    const [first, second] = await mock.listClips(ALL);
    const edits = { ...newEdits(first.duration_ms), end_ms: 20_000 };
    mock.setClipboard([first.path]);
    await save(mock, first, edits);
    expect(mock.clipboardFiles()).toEqual([editedPath(first.path)]);
    const swapped = (await mock.exportJobs()).at(-1)?.state;
    expect(swapped?.kind === "done" && swapped.copied).toBe(true);
    for (const content of [[second.path], [first.path, second.path], null]) {
      mock.setClipboard(content);
      await save(mock, first, { ...edits, end_ms: 15_000 });
      expect(mock.clipboardFiles()).toEqual(content);
      const state = (await mock.exportJobs()).at(-1)?.state;
      expect(state?.kind === "done" && state.copied).toBe(false);
    }
    expect(mock.audit.copied).toEqual([[editedPath(first.path)]]);
  });

  test("Original cancels the Save jobs of its clip, not its Save as new jobs", async () => {
    const mock = new MockBackend();
    mock.exportMs = 10_000;
    const [clip] = await mock.listClips(ALL);
    const request = { clip_path: clip.path, edits: { ...newEdits(clip.duration_ms), end_ms: 20_000 }, target: { kind: "fit_20mb" } as ExportTarget, copy_to_clipboard: false, keyframe_copy: false };
    const running = await mock.queueExport({ ...request, output: "save" });
    const copy = await mock.queueExport({ ...request, output: "save_as_new" });
    expect(await stateOf(mock, running)).toBe("running");
    await mock.revertToOriginal(clip.path);
    expect(await stateOf(mock, running)).toBe("cancelled");
    expect(await stateOf(mock, copy)).toBe("running");
    const queued = await mock.queueExport({ ...request, output: "save" });
    await mock.revertToOriginal(clip.path);
    expect(await stateOf(mock, queued)).toBe("cancelled");
    await mock.cancelExportJob(copy);
    await untilFinished(mock);
  });

  test("a new Save replaces the older Save of its clip", async () => {
    const mock = new MockBackend();
    mock.exportMs = 10_000;
    const [first, second] = await mock.listClips(ALL);
    const request = (clip: ClipMeta, end: number) => ({ clip_path: clip.path, edits: { ...newEdits(clip.duration_ms), end_ms: end }, target: { kind: "fit_20mb" } as ExportTarget, copy_to_clipboard: false, keyframe_copy: false, output: "save" as const });
    const running = await mock.queueExport(request(first, 20_000));
    const queued = await mock.queueExport(request(second, 20_000));
    const replacesQueued = await mock.queueExport(request(second, 10_000));
    expect((await mock.exportJobs()).map((job) => job.id)).toEqual([running, replacesQueued]);
    expect(queued).not.toBe(replacesQueued);
    mock.exportMs = 20;
    await mock.queueExport(request(first, 5_000));
    await untilFinished(mock);
    expect(await stateOf(mock, running)).toBe("cancelled");
    const cards = await mock.listClips(ALL);
    expect(cards.find((c) => c.path === first.path)?.duration_ms).toBe(5_000);
    expect(cards.find((c) => c.path === second.path)?.duration_ms).toBe(10_000);
  });

  test("copyClip with the shown target: at once without edits, one Save for new edits, at once when rendered", async () => {
    const mock = new MockBackend();
    mock.exportMs = 20;
    const [clip] = await mock.listClips(ALL);
    const shown: ExportTarget = { kind: "fit_50mb" };
    expect(await mock.copyClip(clip.path, shown)).toEqual({ kind: "copied", path: clip.path });
    const edits = { ...newEdits(clip.duration_ms), end_ms: 20_000 };
    await mock.setClipEdits(clip.path, edits);
    const queued = await mock.copyClip(clip.path, shown);
    if (queued.kind !== "queued") throw new Error("the edits are not rendered");
    expect(await mock.copyClip(clip.path, shown)).toEqual(queued);
    const jobs = await mock.exportJobs();
    expect(jobs.map((job) => [job.output, job.target.kind])).toEqual([["save", "fit_50mb"]]);
    await untilFinished(mock);
    expect(mock.clipboardFiles()).toEqual([editedPath(clip.path)]);
    expect(await mock.copyClip(clip.path, shown)).toEqual({ kind: "copied", path: editedPath(clip.path) });
    expect((await mock.exportJobs()).length).toBe(1);
    // Without a shown target: the target of the last export.
    await mock.setClipEdits(clip.path, { ...edits, end_ms: 10_000 });
    await mock.copyClip(clip.path);
    expect((await mock.exportJobs()).at(-1)?.target).toEqual(shown);
    await untilFinished(mock);
  });
});

describe("TypeScript budget port", () => {
  test("gives the Rust prediction for every fixture case", () => {
    const cases = predictions as PredictionCase[];
    expect(cases.length).toBeGreaterThan(20);
    const withinOnePercent = (actual: number, expected: number) => Math.abs(actual - expected) <= expected * 0.01;
    for (const { request, profile, av1, settings, prediction } of cases) {
      const port = predictExport(request, profileEncoding(profile, av1), caseSettings(settings));
      const at = JSON.stringify({ edits: request.edits, target: request.target, keyframe_copy: request.keyframe_copy });
      // Same picture, frame rate, export length and audio bitrate; bytes and time within 1%.
      expect({ output: port.output, output_ms: port.output_ms, limit: port.limit_bytes, fits: port.fits_limit, video: port.video_bitrate === null, audio: port.audio_bitrate, at }).toEqual({
        output: prediction.output,
        output_ms: prediction.output_ms,
        limit: prediction.limit_bytes,
        fits: prediction.fits_limit,
        video: prediction.video_bitrate === null,
        audio: prediction.audio_bitrate,
        at,
      });
      expect({ bytes: withinOnePercent(port.predicted_bytes, prediction.predicted_bytes), at }).toEqual({ bytes: true, at });
      expect({ time: withinOnePercent(port.estimated_ms, prediction.estimated_ms), at }).toEqual({ time: true, at });
    }
  });

  test("the cases have speed, cuts, the crop, text, Smooth and Save copy", () => {
    const cases = predictions as PredictionCase[];
    const edits = cases.map((c) => c.request.edits);
    expect(edits.some((e) => e.parts.some((p) => p.speed !== "1x" && !p.removed))).toBe(true);
    expect(edits.some((e) => e.parts.some((p) => p.removed))).toBe(true);
    expect(edits.some((e) => e.crop_9x16 !== null)).toBe(true);
    expect(edits.some((e) => e.texts.length > 0)).toBe(true);
    expect(cases.some((c) => c.request.edits.smooth && c.prediction.estimated_ms > 60_000)).toBe(true);
    expect(cases.some((c) => c.request.keyframe_copy)).toBe(true);
  });

  test("covers every target, every profile with and without AV1, and the too-small limit", () => {
    const cases = predictions as PredictionCase[];
    const kinds = new Set(cases.map((c) => c.prediction.target.kind));
    expect([...kinds].sort()).toEqual(["bitrate", "custom", "fit_20mb", "fit_50mb", "original", "quality"]);
    const profiles = new Set(cases.map((c) => `${c.profile} ${c.av1}`));
    expect([...profiles].sort()).toEqual(["classic false", "classic true", "fluid false", "fluid true", "sharp false", "sharp true"]);
    expect(cases.some((c) => c.prediction.video_bitrate === null)).toBe(true);
  });

  test("covers a fixed resolution, Advanced on and off, each encoder speed and the large-limit cap", () => {
    const cases = predictions as PredictionCase[];
    const settings = cases.map((c) => c.settings).filter((s) => s !== null);
    expect(new Set(settings.map((s) => s.resolution)).size).toBeGreaterThan(2);
    expect(settings.some((s) => s.advanced.enabled)).toBe(true);
    expect(settings.some((s) => !s.advanced.enabled && s.advanced.min_bits_per_pixel !== null)).toBe(true);
    const speeds = new Set(settings.map((s) => s.advanced.encoder_speed));
    expect(speeds.has("fast") && speeds.has("slow")).toBe(true);
    // A Fit above 50 MB stops at 0.2 bits per pixel.
    expect(
      cases.some((c) => {
        const { output, video_bitrate, limit_bytes } = c.prediction;
        return (limit_bytes ?? 0) > 50_000_000 && video_bitrate === Math.floor(0.2 * output.width * output.height * output.fps);
      }),
    ).toBe(true);
  });

  test("the profiles pick the WP-E1 formats for a 1440p source", () => {
    const request = (seconds: number): ExportPredictionRequest => ({
      source_width: 2560,
      source_height: 1440,
      source_fps: 60,
      source_bytes: 1_000_000_000,
      source_duration_ms: seconds * 1000,
      edits: newEdits(seconds * 1000),
      target: { kind: "fit_20mb" },
      audio_bitrate: 128_000,
      keyframe_copy: false,
    });
    const format = (seconds: number, profile: EncodeProfile) => {
      const { width, height, fps } = predictExport(request(seconds), profileEncoding(profile, true)).output;
      return [width, height, fps];
    };
    expect(format(30, "fluid")).toEqual([1920, 1080, 60]);
    expect(format(30, "sharp")).toEqual([2560, 1440, 30]);
    expect(format(30, "classic")).toEqual([1600, 900, 60]);
    expect(format(60, "fluid")).toEqual([1280, 720, 60]);
    expect(format(60, "sharp")).toEqual([1920, 1080, 30]);
    expect(format(60, "classic")).toEqual([1600, 900, 30]);
  });

  test("an encoder line with the no-AV1 mark means H.264", () => {
    const status = { ...statusFixture, encoder: "h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps" } as Status;
    expect(hasAv1(status)).toBe(false);
    expect(hasAv1(statusFixture as Status)).toBe(true);
    expect(hasAv1(null)).toBe(true);
    expect(profileEncoding("fluid", false)).toEqual({ codec: "h264", order: "frame_rate" });
    expect(profileEncoding("sharp", false)).toEqual({ codec: "h264", order: "size" });
  });
});

describe("export errors", () => {
  test("each Rust error text that the editor names gets its own info bar", () => {
    const [copy, missing, smooth, text, disk, other] = exportErrors as string[];
    expect(copy).toBe(COPY_NEEDS_REENCODE);
    expect([copy, missing, smooth, text, disk, other].map((e) => exportFailure(e).title)).toEqual(["Needs Save", "Smooth missing", "Smooth failed", "Text failed", "Disk full", "Export failed"]);
    expect(exportFailure(missing).retry).toBe(false);
    expect(exportFailure(disk).retry).toBe(true);
    expect(exportFailure(other).retry).toBe(true);
  });
});
