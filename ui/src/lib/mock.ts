// Browser mock backend for `bun run dev:mock`. Same rules as the Rust
// MockBackend (crates/fn8-ui/src/backend.rs). Its sample data are the
// fixtures that Rust writes, so both mocks show the same clips.
//
// A scenario in the address (`?mock=<name>`) gives the states of the design
// mockups that the sample data alone does not show. See `SCENARIOS`.

import type { Backend } from "./backend";
import { cappedBitrate, clipEncode, exportSettings, hasAv1, NORMAL_MAX_LIMIT_BYTES, pickOutput, predictExport, profileEncoding, videoBitrate } from "./budget";
import { hasEdits, newEdits, outputMs, setHandles, validateEdits } from "./edits";
import clipsFixture from "./fixtures/clips.json";
import configFixture from "./fixtures/config.json";
import gameFoldersFixture from "./fixtures/game_folders.json";
import gameProgramsFixture from "./fixtures/game_programs.json";
import gameScanFixture from "./fixtures/game_scan.json";
import gpusFixture from "./fixtures/gpus.json";
import inputDevicesFixture from "./fixtures/input_devices.json";
import logExportsFixture from "./fixtures/log_exports.json";
import programsFixture from "./fixtures/programs.json";
import statusFixture from "./fixtures/status.json";
import storageFixture from "./fixtures/storage.json";
import updateInfoFixture from "./fixtures/update_info.json";
import { chordLabel, codeToVk, eventMods, fileStem, folderOf, mbps, mouseButtonToVk } from "./format";
import { entryFits, normalize, scanGameOf } from "./games";
import { type MockGame, MockGames } from "./mock_games";
import { MockMic } from "./mock_mic";
import {
  capVictims,
  expiringClips,
  type HighlightScenario,
  highlightsStatus,
  labelClips,
  listedClip,
  listOldestFirst,
  MOCK_HIGHLIGHT_GAMES,
  MOCK_LOST,
  seedConfig,
  seedList,
} from "./mock_highlights";
import { cardLabel, expiresRoom, gameIsOff } from "./highlights";
import { MOCK_FONTS, MODEL_DISK_BYTES, MODEL_DOWNLOAD_BYTES, mockTranscript } from "./mock_subtitles";
import { MOCK_VOICES, mockSplit, mockVoiceBook, NO_VOICE_MODEL, soloSeed, type SpeakerSeed, teamClip, teamSeed, VOICE_MODEL_DOWNLOAD_BYTES, VOICE_MODEL_READY, widowSeed } from "./mock_speakers";
import { applySpeakerChange, pruneSpeakers, transcriptSubtitles, withCompleteSpeakers } from "./speakers";
import { DEFAULT_STYLE, voicesOf } from "./subtitles";
import type {
  FontFamily,
  GameProgram,
  GameScan,
  GameSource,
  HighlightGame,
  HighlightLabel,
  HighlightsUsage,
  JobKind,
  LostDetection,
  ModelState,
  ScanGame,
  SpeakerChange,
  SpeakerEdit,
  SubtitlesRequest,
  SubtitlesStart,
  Subtitles,
  SubtitlesStep,
  SubtitleStyle,
  Transcript,
  VoiceInfo,
  VoiceTrack,
} from "./types";
import { fitTarget, stableJson } from "./versions";
import type {
  AppInfo,
  BufferMode,
  ClipCopy,
  ClipEdits,
  ClipFilter,
  ClipMeta,
  Config,
  DeletedClip,
  ExportPrediction,
  ExportPredictionRequest,
  ExportRequest,
  ExportState,
  ExportOutput,
  ExportTarget,
  FileFacts,
  GpuInfo,
  HotkeyTestResult,
  InputDevice,
  LevelColumn,
  LogExport,
  LogExportError,
  PcCheck,
  PcFinding,
  PressResult,
  QueuedExport,
  RunningProgram,
  Status,
  StorageUsage,
  TestKey,
  TrackAudio,
  TrackId,
  UiEvent,
  UpdateInfo,
  WindowsSettingsPage,
} from "./types";
import { levelsOf } from "./waveform";

/** The scenarios of `?mock=<name>`. */
export const SCENARIOS = [
  "default",
  "empty",
  "encoder-error",
  "no-frames",
  "save-failed",
  "over",
  "no-recorder",
  "first-run",
  "first-run-failed",
  "export-slow",
  "export-failed",
  "no-smooth",
  "mic-missing",
  // Settings > Audio, push-to-talk (WP-MD5): the key V is set and up, so the row Mic level shows Held.
  "talk-held",
  "no-av1",
  "update",
  "updated",
  "update-none",
  "update-ready",
  "update-error",
  "update-dev",
  "update-slow",
  // Settings > Games (design/v2/screens/settings-games*.html).
  "no-game",
  "capture-tool",
  "games-many",
  "folder-missing",
  "no-games",
  // Resolution, Advanced, the GPU list (design/v2/screens/settings-advanced*.html, settings-resolution-*.html).
  "advanced",
  "advanced-bitrate",
  "advanced-quality",
  "advanced-gpu",
  "amd",
  "amd-no-av1",
  "no-encoder",
  "resolution-smaller",
  // The export queue (design/v2/screens/export-queue*.html).
  "queue",
  "queue-running",
  "queue-done",
  "queue-failed",
  "queue-waiting",
  // The clip versions (design/v2/screens/library-edited*.html, export-queue-save.html).
  "versions",
  "queue-save",
  // The buffer mode Off, Auto, On (design/v2/screens/buffer-*.html, settings-capture-*.html, spec sections 17 and 21).
  // `auto`: fn8 waits for a game. `desktop`: Desktop is on and no game runs (Auto records the desktop). `buffer-off`:
  // the user selected Off while a game runs. `buffer-on`: the user selected On and no game runs. `buffer-restarting`:
  // no video for 5 s, fn8 restarts the buffer. `buffer-no-video`: the restart did not help.
  "auto",
  "desktop",
  "buffer-off",
  "buffer-on",
  "buffer-restarting",
  "buffer-no-video",
  // The PC check (design/v2/screens/settings-pc-check*.html, first-run-1-pc*.html, components-pc-check.html).
  // The default has the 7 findings of the mockups. `pc-check-clear`: nothing found. `pc-check-running`: a run of `Run`
  // does not end. `pc-check-first`: the first run after the start does not end. `pc-check-failed`: `Run` fails.
  // `pc-check-long`: a long name and a long detail. `first-run-pc`, `first-run-pc-clear`: step 1 of the first run.
  "pc-check-clear",
  "pc-check-running",
  "pc-check-first",
  "pc-check-failed",
  "pc-check-long",
  "first-run-pc",
  "first-run-pc-clear",
  // The subtitles (design/v2/screens/editor-subtitles*.html, settings-subtitles*.html, export-queue-subtitles.html).
  // `subtitles`: the Clutch clip has the 10 lines of the mockups. `subtitles-mix`: the old clip Flick has them.
  // `subtitles-none`: the model found no speech in the Clutch clip. `subtitles-running`: its job runs at 62%.
  // `subtitles-model`, `subtitles-download`, `subtitles-failed`: the 3 states of the model before it is ready.
  "subtitles",
  "subtitles-pop",
  "subtitles-crop",
  "subtitles-mix",
  "subtitles-none",
  "subtitles-running",
  "subtitles-model",
  "subtitles-download",
  "subtitles-failed",
  "queue-subtitles",
  // Several speakers (design/v2/screens/editor-speakers*.html, settings-subtitles-voices*.html, spec section 22).
  // `speakers`: the clip Team wipe has 22 lines of 7 speakers. `speakers-pop`: the same in Word pop with Impact.
  // `speakers-limit`: the split found 9 voices. (`subtitles` has the Clutch clip with the owner and 1 Discord voice.)
  // `speakers-1`: the clip Ninja defuse has no Discord track. `speakers-mix`: the old clip Widow 4k, 3 speakers of
  // its Mix track. `speakers-not-split`: the Clutch clip has lines of an earlier fn8 and no voice split.
  // `speakers-no-model`: the same, and the voice model is not on the disk. `speakers-running`: the subtitles job of
  // Team wipe splits the voices at 84%. `speakers-voices-empty`: no voice model and no voice in Settings > Subtitles.
  "speakers",
  "speakers-pop",
  "speakers-limit",
  "speakers-1",
  "speakers-mix",
  "speakers-not-split",
  "speakers-no-model",
  "speakers-running",
  "speakers-voices-empty",
  // The rows Last F8 and Logs of Settings > App (design/v2/screens/settings-app-logs*.html, components-logs.html).
  // `logs-slow`: the export does not end, so `Exporting` stays. `logs-not-copied`: the clipboard did not take the zip.
  // `logs-disk-full`, `logs-no-access`, `logs-failed`: the 3 info bars. `logs-long-path`: a log folder of 52 characters.
  // `logs-no-folder`: `log_folder` fails. `press-*`: the last press of the save key in each result; `press-none`: no
  // press since the start; `press-old`: an older recorder that sends no `last_press`; `press-other-day`: a press of yesterday.
  "logs-slow",
  "logs-not-copied",
  "logs-disk-full",
  "logs-no-access",
  "logs-failed",
  "logs-long-path",
  "logs-no-folder",
  "press-none",
  "press-old",
  "press-saving",
  "press-buffer-off",
  "press-save-failed",
  "press-no-frames",
  "press-test",
  "press-other-day",
  "press-disk-full",
  // WP-MD2: the drive of the clip folder. `disk-low`: 3.2 GB free (the bar Disk low). `disk-full`: 0.4 GB free, under
  // the next clip plus 500 MB (the bar Disk full; F8 saves no clip). `press-disk-full`: the same, and the last F8 press found no room.
  // `empty-disk-full`: no clip yet and the drive is full (the bar above the empty library).
  "disk-low",
  "disk-full",
  "empty-disk-full",
  // Highlights (design/v2/screens/settings-highlights*.html, library-highlights*.html, editor-highlights.html).
  // `highlights`: on with the 5 kinds, Valorant records, 163 clips of 3.0 GB. `highlights-full`: 536 clips of 10 GB
  // with 3 that expire next. `highlights-empty`: no clip yet. `highlights-first`: off, the defaults, no game.
  // `highlights-unsupported`: Elden Ring records. `highlights-lost`: the detection of Valorant stopped (4:3 picture).
  "highlights",
  "highlights-full",
  "highlights-empty",
  "highlights-first",
  "highlights-unsupported",
  "highlights-lost",
  // A test hook of the thumbs check (WP-U14), off by default: each clip except the newest has a cached picture
  // (`thumb`, an invented plain picture). `sendThumbReady(path)` gives a clip its picture with the event `thumb_ready`.
  "thumbs",
  // The status marks of the clip cards (WP-MD3): Clutch exports at 40%, Ace on Mirage waits in the queue,
  // Ceiling shot has an edited version, and the video of the Valorant clip of 21:12 does not play (Broken).
  "card-marks",
  // The mark key (WP-MD6): the mark key is Ctrl+F9, and the Malenia clip (60 s) has 3 marks at 0:08.5, 0:21.0 and 0:47.3.
  // The clip Clutch 1v3 on Ascent (30 s) has subtitles, 2 kills (0:12.0, 0:19.0) and 3 marks (0:05.2, 0:14.8, 0:23.4).
  "bookmarks",
] as const;
export type Scenario = (typeof SCENARIOS)[number];

/** The media URL of a file whose video does not play (the scenario `card-marks`): 3 bytes that are no video. */
const BROKEN_VIDEO = "data:video/mp4;base64,AAAA";

/** A mock run of the PC check takes this long, so `Running` shows. */
const PC_RUN_MS = 200;

/** The cached picture of the `thumbs` hook: an invented plain picture of 640 x 360 (a data URL). */
const MOCK_THUMB = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360"><rect width="640" height="360" fill="#2f4f6f"/></svg>')}`;

/** The time of the last run of the mockups: Friday 4 December 2026, 21:30:04 in Amsterdam. */
const PC_RUN_AT_MS = Date.UTC(2026, 11, 4, 20, 30, 4);

/** One invented finding of the mockups of design/v2/spec.md section 21 (`build.py` PC_FINDINGS). */
function finding(id: string, group: PcFinding["group"], level: PcFinding["level"], name: string, detail: string, fix: string | null): PcFinding {
  return { id, group, level, name, detail, fix };
}

/** The findings of the mockups, in the order of the engine (the most severe first). */
const PC_FINDINGS: PcFinding[] = [
  finding("game_elevated", "hotkey", "blocks", "Valorant", "Runs as administrator", "fn8 cannot see F8 in a game that runs as administrator, so start the game without administrator rights."),
  finding("nvidia_instant_replay", "recorders", "may_affect", "NVIDIA Instant Replay", "On · 1 encoder session", "Instant Replay records the same game, so turn it off in the NVIDIA app."),
  finding("rivatuner", "overlays", "may_affect", "RivaTuner", "Overlay on", "RivaTuner draws in the game, so close it if a clip shows no picture."),
  finding("save_key_taken", "hotkey", "may_affect", "F8", "Taken by another program", "A different program also acts on F8, so change the save key or free F8 there."),
  finding("xbox_game_bar", "recorders", "may_affect", "Xbox Game Bar", "Background recording on", "Windows records in the background too, so turn it off in Settings > Gaming > Captures."),
  finding("driver_age", "pc_state", "may_affect", "GPU driver", "14 months old · 551.23", "An old driver can make the encoder fail, so install the current NVIDIA driver."),
  finding("vanguard", "anti_cheat", "info", "Vanguard", "Anti-cheat · runs", null),
];

/** The findings of the first run: no game runs yet, and the disk is almost full. */
const PC_FINDINGS_FIRST_RUN: PcFinding[] = [
  finding("disk_space", "pc_state", "blocks", "Disk", "0.4 GB free · C:", "The disk of the clip folder is almost full, so make room or change the folder in Settings > Storage."),
  PC_FINDINGS[1],
  PC_FINDINGS[4],
  PC_FINDINGS[6],
];

/** The last PC check of `scenario` at the start of the app, or `null` while its first run does not end. */
function mockPcCheck(scenario: Scenario): PcCheck | null {
  const check = (findings: PcFinding[]): PcCheck => ({ at_ms: PC_RUN_AT_MS, findings: structuredClone(findings) });
  switch (scenario) {
    case "pc-check-first":
      return null;
    case "pc-check-clear":
    case "first-run-pc-clear":
      return check([]);
    case "first-run-pc":
      return check(PC_FINDINGS_FIRST_RUN);
    case "pc-check-long":
      return check([
        finding(
          "exclusive_fullscreen",
          "pc_state",
          "may_affect",
          "The Elder Scrolls V: Skyrim Special Edition",
          "Exclusive fullscreen on monitor 2, 2560 x 1440",
          "Exclusive fullscreen can stop the capture, so set the game to borderless mode.",
        ),
        ...PC_FINDINGS,
      ]);
    default:
      return check(PC_FINDINGS);
  }
}

/** How long the mock hotkey test waits for the save key, like the recorder. */
const HOTKEY_TEST_MS = 10_000;
/** The mock export takes this long by default. */
const EXPORT_MS = 1_200;
/** The update checks of the `update-*` scenarios take this long, so `Checking` shows. */
const UPDATE_CHECK_DELAY_MS = 800;
/** The mock download of an online update takes this long and has this size. */
const DOWNLOAD_MS = 1_200;
const DOWNLOAD_BYTES = 31_800_000;
/** `update-slow` stops at this part of the download until Cancel. */
const SLOW_DOWNLOAD_STOP = 0.39;
/** `export-slow` stops at this part of the export until Cancel. */
const SLOW_EXPORT_STOP = 0.62;
/** The mock download of the speech model takes this long. */
const MODEL_DOWNLOAD_MS = 1_200;
/** The speech model before its download (fn8_subtitles::ModelState::None). */
const NO_MODEL: ModelState = { state: "none", download_bytes: MODEL_DOWNLOAD_BYTES, disk_bytes: MODEL_DISK_BYTES };
/** The speech model on the disk. */
const MODEL_READY: ModelState = { state: "ready", disk_bytes: MODEL_DISK_BYTES };
/** `Undo` of `Remove` works this long (fn8_subtitles::REMOVE_UNDO). */
const UNDO_REMOVE_MS = 8_000;
const FORBIDDEN_NAME = /[<>:"/\\|?*\u0000-\u001f]/;
/** The picture of the mock game: the PC of the mockups has a screen of 2560 x 1440. */
const GAME_SOURCE: [number, number] = [2560, 1440];
/** The mock log export takes this long, so `Exporting` shows. */
const LOG_EXPORT_MS = 400;
/** The last press of the mock: Friday 4 December 2026, 21:28:41 in Amsterdam (the mockups of spec section 19). */
const PRESS_AT_MS = Date.UTC(2026, 11, 4, 20, 28, 41);
/** The log folders of the mockups. */
const LOG_FOLDER = logExportsFixture.folder;
const LOG_FOLDER_LONG = "E:\\Shared PCs\\Living room\\Sam\\AppData\\Local\\fn8\\logs";
/** The results of the `press-*` scenarios. */
const PRESS_SCENARIOS: Partial<Record<Scenario, PressResult>> = {
  "press-saving": { kind: "saving" },
  "press-buffer-off": { kind: "buffer_off" },
  "press-save-failed": { kind: "save_failed", reason: "Disk full" },
  "press-no-frames": { kind: "no_frames" },
  "press-disk-full": { kind: "disk_full", free_bytes: 412_000_000 },
  "press-test": { kind: "test" },
};
/** The rejections of the failed `logs-*` scenarios. */
const LOG_FAILURES: Partial<Record<Scenario, LogExportError>> = {
  "logs-disk-full": logExportsFixture.errors[0] as LogExportError,
  "logs-no-access": logExportsFixture.errors[1] as LogExportError,
  "logs-failed": logExportsFixture.errors[2] as LogExportError,
};

/** The Advanced settings of each scenario of design/v2/spec.md section 15.2 (Advanced is on in each). */
const ADVANCED_SCENARIOS: Partial<Record<Scenario, (config: Config) => void>> = {
  advanced: (c) => {
    c.clip.limit_bytes = 100_000_000;
    c.clip.resolution = "1440p";
  },
  "advanced-bitrate": (c) => (c.advanced.size_mode = "bitrate"),
  "advanced-quality": (c) => (c.advanced.size_mode = "quality"),
  "advanced-gpu": (c) => {
    c.clip.limit_bytes = 250_000_000;
    c.capture.max_fps = 144;
    c.audio.bitrate = 192_000;
    c.advanced.min_bits_per_pixel = 0.02;
    c.advanced.encoder_speed = "fast";
  },
  amd: (c) => (c.advanced.gpu = "AMD Radeon RX 7800 XT"),
  "amd-no-av1": (c) => (c.advanced.gpu = "AMD Radeon RX 6600"),
  "no-encoder": (c) => (c.advanced.gpu = "Intel UHD Graphics 770"),
};

/** The text of the recorder when the graphics card has no video encoder. */
const NO_ENCODER = "No video encoder on this GPU";

/** Side effects that the mock records instead of doing them. */
export interface MockAuditLog {
  /** Each write of the clipboard: the files, as the current version of each clip. */
  copied: string[][];
  dragged: string[][];
  opened: string[];
  recycled: string[];
  restored: string[];
  sounds: number[];
  saveNowCount: number;
  /** Install clicks of the info bar `Update ready`. */
  updatesInstalled: number;
  /** Calls of `checkUpdate`. */
  updateChecks: number;
  /** Calls of `checkUpdate` that went online. */
  onlineChecks: number;
  /** Calls of `exportLogs`. */
  logExports: number;
  /** Each touch of a clip: `touchClip`, `holdClip`, a copy, a drag-out, a rename (spec section 20.3, rule 7). */
  touched: string[];
  /** The clips that the editor holds now ("In use"). */
  held: string[];
  /** The pages of `openWindowsSettings` (`Open` of a PC check finding). */
  settingsPages: WindowsSettingsPage[];
}

/** A job of the mock export queue, with the snapshot of the config of its add. A subtitles job has the request of no export (`fit_20mb`, no copy). */
interface MockJob {
  info: QueuedExport;
  request: ExportRequest;
  config: Config;
  /** Stops the running mock encode. */
  stop: (() => void) | null;
}

/** The edited version of a mock clip (WP-L2): its file, its facts and the edits it applied. */
interface MockVersion {
  path: string;
  facts: FileFacts;
  edits: ClipEdits;
  /** The target of its Save. */
  target: ExportTarget;
}

/** The config with `Wait for game` off (the mock's sample status records a game). */
function withoutWaitForGame(config: Config): Config {
  config.ui.wait_for_game = false;
  return config;
}

/** True for an unfinished Save of the clip at `path` (fn8_ui export_queue `Entry::is_save_of`). */
function isSaveOf(job: MockJob, path: string): boolean {
  return job.request.output === "save" && job.request.clip_path === path && (job.info.state.kind === "queued" || job.info.state.kind === "running");
}

/** The edited version file of the clip at `path`: `<clip name>.edit.mp4` (fn8_library::edited_path). */
export function editedPath(path: string): string {
  return `${folderOf(path)}\\${fileStem(path)}.edit.mp4`;
}

/** The facts of the file of `clip`. */
function factsOf(clip: ClipMeta): FileFacts {
  const { bytes, duration_ms, width, height, fps, limit_bytes } = clip;
  return { bytes, duration_ms, width, height, fps, limit_bytes };
}

/** fn8_ui::edits_match: a render of `rendered` shows the stored edits (the same edits, or no edits on both sides). */
function editsMatch(stored: ClipEdits | null, rendered: ClipEdits, durationMs: number): boolean {
  const kept = stored !== null && hasEdits(stored, durationMs) ? stored : null;
  return kept === null ? !hasEdits(rendered, durationMs) : stableJson(kept) === stableJson(rendered);
}

export class MockBackend implements Backend {
  readonly isMock = true;
  readonly scenario: Scenario;
  readonly audit: MockAuditLog = {
    copied: [],
    dragged: [],
    opened: [],
    recycled: [],
    restored: [],
    sounds: [],
    saveNowCount: 0,
    updatesInstalled: 0,
    updateChecks: 0,
    onlineChecks: 0,
    logExports: 0,
    touched: [],
    held: [],
    settingsPages: [],
  };
  private state: Status | null = structuredClone(statusFixture) as Status;
  /** The game rules of the mock recorder: what the buffer records (WP-G3). */
  private games: MockGames;
  /** The originals of the clips (`edited` and `last_target` stay `null` here: `card` adds them). */
  private clips: ClipMeta[] = structuredClone(clipsFixture) as ClipMeta[];
  private deleted = new Map<string, ClipMeta>();
  // The sample status records a game, and `Wait for game` is on by default: the mock turns it
  // off so its jobs run, as the Rust test bench of the queue does (`queue-waiting` turns it on).
  private config: Config = withoutWaitForGame(structuredClone(configFixture) as Config);
  private firstRun = false;
  private handlers = new Set<(event: UiEvent) => void>();
  private scenarioSent = false;
  /** The jobs of the mock export queue, oldest first. */
  private jobs: MockJob[] = [];
  private nextJobId = 1;
  /** True while `runJobs` works through the queue. */
  private jobRunning = false;
  /** The picture size of the mock game: `resolution-smaller` records a 1920 x 1080 game. */
  private gameSource: [number, number] = GAME_SOURCE;
  /** The length of one mock encode in milliseconds. The tests make it shorter. */
  exportMs = EXPORT_MS;
  private cancelDownloadRun: (() => void) | null = null;
  /** `updated`: the version that `takeUpdated` returns once. */
  private updatedVersion: string | null = null;
  /** The stored edits of each clip. */
  private edits = new Map<string, ClipEdits>();
  /** The edited version of each clip that has one (WP-L2). */
  private versions = new Map<string, MockVersion>();
  /** The target of the last export of each clip. */
  private targets = new Map<string, ExportTarget>();
  /** The file list of the fake clipboard; `null`: no file list. */
  private clipboard: string[] | null = null;
  /** The games of the launchers (not of `games.folders`) that the mock scan finds. */
  private launcherGames: ScanGame[] = (gameScanFixture as GameScan).games.filter((game) => game.source !== "folder");
  /** The game folders in each library folder, by the normalized path of the library. */
  private folderGames: Record<string, string[]> = { "d:\\games": ["Celeste", "Hollow Knight"], "e:\\itch": ["A Short Hike", "Among Us", "Baba Is You"] };
  /** Normalized library folders whose drive is not connected. */
  private missingFolders = new Set<string>();
  /** The answers of the next folder and program pickers; empty: the default answer. */
  private folderPicks: (string | null)[] = [];
  private programPicks: (string | null)[] = [];
  /** The speech model (fn8_subtitles::ModelState): on the disk, as in the Rust MockBackend. */
  private model: ModelState = MODEL_READY;
  /** The last PC check (`mockPcCheck`): `null` while the first run does not end. */
  private pc: PcCheck | null = null;
  /** The transcript of each clip that a subtitles job ended for (kept outside the edits). */
  private transcripts = new Map<string, Transcript>();
  /** After `Remove`, for 8 s: `Undo` brings the model back, and `Auto subtitles` if `Remove` turned it off. */
  private removedModel: { autoWasOn: boolean; at: number } | null = null;
  private stopModelDownload: (() => void) | null = null;
  /** The length of the mock model download in milliseconds. The tests make it shorter. */
  modelDownloadMs = MODEL_DOWNLOAD_MS;
  /** The voice model (WP-SB4): on the disk, as in the Rust MockBackend. */
  private voiceModelNow: ModelState = VOICE_MODEL_READY;
  private stopVoiceDownload: (() => void) | null = null;
  /** After `Remove` of the voice model, for 8 s: `Undo` brings it back. */
  private removedVoiceModel: number | null = null;
  /** The voices that the mock remembers (fn8_subtitles::VoiceStore), and the voices of the last `Remove` for 8 s. */
  private voices: VoiceInfo[] = structuredClone(MOCK_VOICES);
  private removedVoices: { at: number; voices: VoiceInfo[] } | null = null;
  /** The detection that stopped (`highlights-lost`), until the user turns the game or the highlights off. */
  private lost: LostDetection | null = null;
  /** The push-to-talk key of the mock recorder is held (`setTalkKey`). */
  private talkDown = false;
  /** The games with a detector (fn8_ui::backend::mock_highlight_games). */
  private detectors: HighlightGame[] = MOCK_HIGHLIGHT_GAMES;
  /** The cached picture of each clip that has one (the `thumbs` hook only). */
  private thumbs = new Map<string, string>();
  /** The files whose video does not play (the scenario `card-marks`): their media URL is a video that fails. */
  private brokenFiles = new Set<string>();
  /** The mic meter of the mock (WP-U15): invented readings while Settings > Audio asks. The checks use `paused` and `send`. */
  readonly mic = new MockMic((event) => this.emit(event));

  /** `scenario`: a name of `SCENARIOS`. `theme`: the `ui.theme` of the mock config. */
  constructor(scenario: string | null = null, theme: string | null = null) {
    this.scenario = SCENARIOS.find((name) => name === scenario) ?? "default";
    if (theme === "dark" || theme === "light" || theme === "system") this.config.ui.theme = theme;
    switch (this.scenario) {
      case "empty":
      case "empty-disk-full":
        this.clips = [];
        this.state = { ...(this.state as Status), state: "off", game: null, game_path: null };
        if (this.scenario === "empty-disk-full") this.state.disk = { state: "full", free_bytes: 412_000_000 };
        this.config.storage.cap_bytes = null;
        break;
      case "encoder-error":
        this.state = { ...(this.state as Status), state: "error", error: "Encoder stopped" };
        break;
      case "no-frames":
        this.state = { ...(this.state as Status), state: "error", error: "No frames from the game window" };
        break;
      case "no-recorder":
        this.state = null;
        break;
      case "first-run":
      case "first-run-pc":
      case "first-run-pc-clear":
        this.firstRun = true;
        break;
      case "first-run-failed":
        this.firstRun = true;
        this.state = { ...(this.state as Status), state: "error", error: "Cannot open the NVENC encoder" };
        break;
      case "mic-missing":
        // A saved microphone that is not active now (unplugged).
        this.config.audio.microphone_device = "{0.0.1.00000000}.{fn8-unplugged-mic}";
        break;
      case "talk-held":
        this.config.audio.push_to_talk_vk = 0x56;
        break;
      case "no-av1":
        // A graphics card without an AV1 encoder: Fluid records H.264.
        this.state = { ...(this.state as Status), encoder: "h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps" };
        break;
      case "updated":
        this.updatedVersion = updateInfoFixture.version;
        break;
      case "no-game":
      case "auto":
      case "desktop":
      case "buffer-on":
        this.state = { ...(this.state as Status), state: "off", game: null, game_path: null };
        break;
      case "capture-tool":
        // A capture tool that fn8 records as a game: the case of `Ignore`.
        this.state = { ...(this.state as Status), game: "ShareX", game_path: "C:\\Program Files\\ShareX\\ShareX.exe" };
        break;
      case "games-many":
        this.launcherGames = manyLauncherGames();
        this.folderGames["d:\\games"] = ["Celeste", "Factorio", "Hollow Knight"];
        this.config.games.allow = ["osu!.exe", "RobloxPlayerBeta.exe"];
        break;
      case "folder-missing":
        this.config.games.folders = ["D:\\Games", "E:\\Itch"];
        this.missingFolders.add("e:\\itch");
        break;
      case "no-games":
        this.state = { ...(this.state as Status), state: "off", game: null, game_path: null };
        this.launcherGames = [];
        this.config.games = { ...this.config.games, allow: [], deny: [], folders: [] };
        break;
      case "highlights-first":
        this.state = { ...(this.state as Status), state: "off", game: null, game_path: null };
        break;
      case "highlights-unsupported":
        this.state = { ...(this.state as Status), game: "Elden Ring", game_path: "D:\\SteamLibrary\\steamapps\\common\\ELDEN RING\\Game\\eldenring.exe" };
        break;
      case "disk-low":
        this.state = { ...(this.state as Status), disk: { state: "low", free_bytes: 3_200_000_000 } };
        break;
      case "disk-full":
      case "press-disk-full":
        this.state = { ...(this.state as Status), disk: { state: "full", free_bytes: 412_000_000 } };
        break;
      default:
        break;
    }
    if (this.scenario.startsWith("highlights")) {
      const scenario = this.scenario as HighlightScenario;
      seedConfig(scenario, this.config.highlights);
      labelClips(this.clips);
      this.clips.push(...seedList(scenario, this.clipFolder()));
      if (scenario === "highlights-lost") this.lost = MOCK_LOST;
    }
    // The rules of WP-G3 and WP-R3: the game of the status has focus. The scenarios of design/v2/spec.md sections 17 and 21 change the rules or the mode.
    if (this.scenario === "desktop") this.config.capture.desktop = true;
    this.games = new MockGames(this.state?.buffer_mode ?? "auto", this.config.capture.desktop, (game) => this.canArm(game));
    if (this.state?.game && this.state.game_path) this.games.gameStarts({ name: this.state.game, path: this.state.game_path });
    if (this.scenario === "buffer-off") this.games.setMode("off");
    if (this.scenario === "buffer-on") this.games.setMode("on");
    this.syncRecorder();
    if (this.scenario === "buffer-restarting" || this.scenario === "buffer-no-video") this.seedHealth();
    this.pc = mockPcCheck(this.scenario);
    this.seedPress();
    const advanced = ADVANCED_SCENARIOS[this.scenario];
    if (advanced) {
      this.config.advanced.enabled = true;
      advanced(this.config);
      this.updateRecorder();
    }
    if (this.scenario === "resolution-smaller") {
      this.config.clip.resolution = "1440p";
      this.gameSource = [1920, 1080];
      this.updateRecorder();
    }
    if (this.scenario.startsWith("queue") || this.scenario === "card-marks") this.seedQueue();
    if (this.scenario === "card-marks") {
      this.seedVersion("Ceiling shot", 0, 24_000, { kind: "fit_20mb" });
      this.brokenFiles.add("C:\\Users\\Sam\\Videos\\fn8\\Valorant\\Valorant 2026-12-04 21-12-33.mp4");
    }
    if (this.scenario === "bookmarks") {
      this.config.hotkey.bookmark_vk = 0x78;
      this.config.hotkey.bookmark_mods = 1;
      const malenia = this.clips.find((c) => c.title === "Malenia, finally");
      if (malenia) malenia.bookmarks = [8_500, 21_000, 47_300];
      const clutch = this.clips.find((c) => c.title === "Clutch 1v3 on Ascent");
      if (clutch) {
        clutch.bookmarks = [5_200, 14_800, 23_400];
        const kill = (at_ms: number) => ({ kind: "kill" as const, at_ms });
        clutch.highlight = { label: { kind: "kills", count: 2 }, marks: [kill(12_000), kill(19_000)], listed: false, kept: false };
      }
    }
    if (this.scenario === "versions") {
      // library-edited.html: 2 clips with an edited version for Fit 20 MB.
      this.seedVersion("Malenia, finally", 12_000, 46_000, { kind: "fit_20mb" });
      this.seedVersion("Clutch 1v3 on Ascent", 4_000, 24_000, { kind: "fit_20mb" });
    }
    if (this.scenario === "thumbs") {
      const newest = Math.max(...this.clips.map((clip) => clip.created_unix_ms));
      for (const clip of this.clips) if (clip.created_unix_ms !== newest) this.thumbs.set(clip.path, MOCK_THUMB);
    }
    this.seedSubtitles();
  }

  /** The last press of the save key of the scenario (fn8_types::ipc::KeyPress): a saved clip at 21:28:41 by default. */
  private seedPress() {
    if (this.state === null) return;
    if (this.scenario === "press-none") {
      this.state.last_press = null;
      return;
    }
    if (this.scenario === "press-old") {
      delete (this.state as Partial<Status>).last_press;
      return;
    }
    const press = this.state.last_press;
    if (press === null) return;
    const result = PRESS_SCENARIOS[this.scenario];
    press.at_ms = this.scenario === "press-other-day" ? PRESS_AT_MS - 86_400_000 : PRESS_AT_MS;
    if (result) {
      press.result = result;
      press.buffer_on = result.kind !== "buffer_off";
    }
  }

  /** The length of one mock log export in milliseconds. The tests make it shorter. */
  logExportMs = LOG_EXPORT_MS;

  async logFolder(): Promise<string> {
    if (this.scenario === "logs-no-folder") throw new Error("LOCALAPPDATA is not set");
    return this.scenario === "logs-long-path" ? LOG_FOLDER_LONG : LOG_FOLDER;
  }

  async openLogFolder(): Promise<void> {
    this.audit.opened.push(await this.logFolder());
  }

  /**
   * The zip of the fixture, on the fake clipboard. `logs-slow` never ends. `logs-not-copied`: the
   * clipboard did not take the zip. The failed `logs-*` scenarios reject with a `LogExportError`
   * and change nothing, as the command does.
   */
  async exportLogs(): Promise<LogExport> {
    this.audit.logExports += 1;
    if (this.scenario === "logs-slow") return new Promise<LogExport>(() => {});
    const { promise, resolve } = Promise.withResolvers<void>();
    setTimeout(resolve, this.logExportMs);
    await promise;
    const failure = LOG_FAILURES[this.scenario];
    if (failure) throw structuredClone(failure);
    const made = structuredClone(logExportsFixture.exports[this.scenario === "logs-not-copied" ? 1 : 0]);
    if (made.copied) this.writeClipboard([made.path]);
    return made;
  }

  /**
   * The status of the mock recorder after a new config, as the recorder gives it after a
   * restart of the buffer: the limit of the size rule (0: no limit) and the encoder line of
   * the mock game on the graphics card of the settings. A card with no encoder is the error
   * state.
   */
  private updateRecorder() {
    if (this.state === null) return;
    const encode = clipEncode(this.config);
    const size = encode.size;
    this.state = { ...this.state, clip_seconds: this.config.clip.seconds, limit_bytes: size.kind === "limit" ? size.bytes : 0 };
    const gpus = gpusFixture as GpuInfo[];
    const chosen = gpus.find((gpu) => gpu.name === encode.gpu);
    if (chosen && !chosen.h264) {
      this.state = { ...this.state, state: "error", error: NO_ENCODER, encoder: "" };
      return;
    }
    if (this.state.error === NO_ENCODER) {
      this.state = { ...this.state, state: "off", error: null };
      this.syncRecorder();
    }
    if (this.state.state === "error") return;
    const card = chosen ?? gpus.find((gpu) => gpu.h264);
    if (!card) return;
    const av1 = card.av1 && this.scenario !== "no-av1";
    const encoding = profileEncoding(this.config.clip.profile, av1);
    const [width, height] = this.gameSource;
    const budget =
      size.kind === "limit" ? (videoBitrate(size.bytes, this.config.clip.seconds, encode.audio_bitrate) ?? 1) : size.kind === "bitrate" ? size.bps : 4_294_967_295;
    const output = pickOutput(width, height, budget, encode.rule, encoding);
    const rate = size.kind === "limit" && size.bytes > NORMAL_MAX_LIMIT_BYTES ? cappedBitrate(budget, output) : budget;
    const mark = encoding.codec === "h264" && this.config.clip.profile !== "classic" ? " (no AV1)" : "";
    const vendor = card.name.startsWith("AMD") ? "amf" : "nvenc";
    const tail = size.kind === "quality" ? `quality ${size.quality}` : `${mbps(rate)} Mbps`;
    this.state = { ...this.state, encoder: `${encoding.codec}_${vendor}${mark} ${output.width}x${output.height} ${output.fps} fps ${tail}` };
  }

  /**
   * Give the clip `title` an edited version: the selection `startMs` to `endMs` as its stored
   * edits, rendered for `target`, as after a done Save (the clip-versions scenarios).
   */
  private seedVersion(title: string, startMs: number, endMs: number, target: ExportTarget) {
    const source = this.clips.find((c) => c.title === title) as ClipMeta;
    const edits = setHandles(newEdits(source.duration_ms, source.tracks.map((t) => t.id)), startMs, endMs);
    const request: ExportRequest = { clip_path: source.path, edits, target, copy_to_clipboard: false, keyframe_copy: false, output: "save" };
    this.edits.set(source.path, structuredClone(edits));
    this.versions.set(source.path, { path: editedPath(source.path), facts: this.renderFacts(request, this.config), edits, target });
    this.targets.set(source.path, structuredClone(target));
  }

  /** The jobs of the `queue-*` scenarios: the states of the mockups of the export queue. */
  private seedQueue() {
    const clip = (title: string) => this.clips.find((c) => c.title === title || fileStem(c.path) === title) as ClipMeta;
    const done = (title: string, bytes: number, limit: number | null): ExportState => ({
      kind: "done",
      clip: { ...structuredClone(clip(title)), path: `${folderOf(clip(title).path)}\\${fileStem(clip(title).path)} (export).mp4`, bytes, limit_bytes: limit, tracks: [], bookmarks: [] },
      copied: false,
    });
    const fit20: ExportTarget = { kind: "fit_20mb" };
    const quality: ExportTarget = { kind: "quality", quality: 80, max_height: null, max_fps: null };
    const mb100: ExportTarget = { kind: "custom", limit_bytes: 100_000_000, max_height: null, max_fps: null };
    const running = (part: number): ExportState => ({ kind: "running", done_ms: Math.round(34_000 * part), total_ms: 34_000 });
    if (this.scenario === "queue-save") this.seedVersion("Ceiling shot", 0, 24_000, fit20);
    const saved = (title: string): ExportState => ({ kind: "done", clip: this.card(clip(title)), copied: false });
    const seeds: Record<string, [string, ExportTarget, ExportState, ExportOutput?, JobKind?][]> = {
      queue: [
        ["Ceiling shot", fit20, done("Ceiling shot", 16_852_000, 20_000_000)],
        ["Widow 4k", mb100, done("Widow 4k", 62_452_000, 100_000_000)],
        ["Malenia, finally", fit20, running(0.62)],
        ["Ace on Mirage", fit20, { kind: "queued" }],
        ["Clutch 1v3 on Ascent", quality, { kind: "queued" }],
      ],
      "queue-running": [["Malenia, finally", fit20, running(0.12)]],
      "queue-done": [
        ["Ceiling shot", fit20, done("Ceiling shot", 16_852_000, 20_000_000)],
        ["Widow 4k", mb100, done("Widow 4k", 62_452_000, 100_000_000)],
        ["Malenia, finally", fit20, done("Malenia, finally", 18_652_000, 20_000_000)],
        ["Ace on Mirage", fit20, done("Ace on Mirage", 18_952_000, 20_000_000)],
        ["Clutch 1v3 on Ascent", quality, done("Clutch 1v3 on Ascent", 211_952_000, null)],
      ],
      "queue-failed": [
        ["Malenia, finally", fit20, done("Malenia, finally", 18_652_000, 20_000_000)],
        ["Clutch 1v3 on Ascent", quality, { kind: "cancelled" }],
        ["Ace on Mirage", fit20, { kind: "failed", error: "encoder error: the mock export failed" }],
      ],
      "queue-waiting": [
        ["Malenia, finally", fit20, { kind: "queued" }],
        ["Ace on Mirage", fit20, { kind: "queued" }],
        ["Clutch 1v3 on Ascent", quality, { kind: "queued" }],
      ],
      // export-queue-save.html: Save jobs and Save as new jobs, and the edited version of a done Save.
      "queue-save": [
        ["Widow 4k", mb100, done("Widow 4k", 62_452_000, 100_000_000), "save_as_new"],
        ["Ceiling shot", fit20, saved("Ceiling shot"), "save"],
        ["Malenia, finally", fit20, running(0.62), "save"],
        ["Ace on Mirage", fit20, { kind: "queued" }, "save"],
        ["Clutch 1v3 on Ascent", quality, { kind: "queued" }, "save_as_new"],
      ],
      // export-queue-subtitles.html: a subtitles job from the editor runs, 2 automatic jobs wait behind an export, 2 automatic jobs are done.
      "queue-subtitles": [
        ["Double save", fit20, { kind: "transcribed", lines: 0, written: false }, "save", "auto_subtitles"],
        ["Clutch 1v3 on Ascent", fit20, { kind: "transcribed", lines: 7, written: true }, "save", "auto_subtitles"],
        ["Flick", fit20, running(0.62), "save", "subtitles"],
        ["Ace on Mirage", fit20, { kind: "queued" }, "save"],
        ["Valorant 2026-12-04 21-12-33", fit20, { kind: "queued" }, "save", "auto_subtitles"],
        ["Ceiling shot", fit20, { kind: "queued" }, "save", "auto_subtitles"],
      ],
      "card-marks": [
        ["Clutch 1v3 on Ascent", fit20, running(0.4), "save"],
        ["Ace on Mirage", fit20, { kind: "queued" }, "save"],
      ],
    };
    if (this.scenario === "queue-waiting") this.config.ui.wait_for_game = true;
    for (const [title, target, state, output = "save_as_new", kind = "export"] of seeds[this.scenario] ?? []) {
      const source = clip(title);
      const copy = output === "save_as_new" && kind === "export";
      const request: ExportRequest = { clip_path: source.path, edits: newEdits(source.duration_ms), target, copy_to_clipboard: copy, keyframe_copy: false, output: kind === "export" ? output : "save_as_new" };
      this.jobs.push({
        info: { id: this.nextJobId, clip_path: source.path, target, keyframe_copy: false, output, state, added_unix_ms: Date.now(), run_now: false, kind },
        request,
        config: structuredClone(this.config),
        stop: null,
      });
      this.nextJobId += 1;
    }
    // A job that runs in a mockup stays at its percent: no mock encode runs for it.
    this.jobRunning = this.jobs.some((job) => job.info.state.kind === "running");
  }

  /**
   * The voice split of the mock engine on the lines of `transcript` (fn8_ui export_queue
   * `subtitles_job`): it runs with the voice model on the disk and a `Discord` or `Mix` track
   * (or the `Mic` track with `Remember voices` on). Returns the transcript with the speakers of
   * its lines and the split, and the speakers for the edits; no split: the lines as they are.
   */
  private withSplit(transcript: Transcript, style: SubtitleStyle): { transcript: Transcript; subtitles: Subtitles } {
    const plain = { style: structuredClone(style), lines: structuredClone(transcript.lines) };
    const tracks = transcript.tracks;
    const splits = this.voiceModelNow.state === "ready" && (tracks.includes("discord") || tracks.includes("mix") || (this.config.subtitles.remember_voices !== false && tracks.includes("mic")));
    if (!splits || transcript.lines.length === 0) return { transcript, subtitles: plain };
    const { subtitles, split } = mockSplit(plain, tracks);
    return { transcript: { ...transcript, lines: structuredClone(subtitles.lines), split }, subtitles };
  }

  /** The subtitles of the `subtitles-*` and `speakers-*` scenarios: the states of the mockups of design/v2/spec.md sections 18.2 and 22.2. */
  private seedSubtitles() {
    const clutch = this.clips.find((c) => c.title === "Clutch 1v3 on Ascent") as ClipMeta;
    const flick = this.clips.find((c) => c.title === "Flick") as ClipMeta;
    const give = (clip: ClipMeta, style: Partial<SubtitleStyle>, crop: number | null = null) => {
      const { transcript, subtitles } = this.withSplit(mockTranscript(clip), { ...DEFAULT_STYLE, ...style });
      this.transcripts.set(clip.path, transcript);
      this.edits.set(clip.path, { ...newEdits(clip.duration_ms), crop_9x16: crop, subtitles });
    };
    const seed = (clip: ClipMeta, made: SpeakerSeed) => {
      this.transcripts.set(clip.path, made.transcript);
      this.edits.set(clip.path, { ...newEdits(clip.duration_ms, clip.tracks.map((t) => t.id)), subtitles: made.subtitles });
    };
    const team = () => {
      const clip = teamClip(this.clipFolder());
      this.clips.unshift(clip);
      return clip;
    };
    switch (this.scenario) {
      case "subtitles":
      case "bookmarks":
        give(clutch, {});
        break;
      case "subtitles-pop":
        give(clutch, { kind: "pop", font: "Impact" });
        break;
      case "subtitles-crop":
        give(clutch, { kind: "pop", font: "Impact" }, 0.5);
        break;
      case "subtitles-mix":
        give(flick, {});
        break;
      case "subtitles-none":
        this.transcripts.set(clutch.path, { lines: [], tracks: voicesOf(clutch) });
        break;
      case "subtitles-running":
        // editor-subtitles-running.html: the job of the clip stays at 62%, as a job of a mockup of the queue.
        this.pushSubtitlesJob(clutch, "subtitles", { kind: "running", done_ms: 18_600, total_ms: clutch.duration_ms });
        this.jobRunning = true;
        break;
      case "subtitles-model":
        this.model = NO_MODEL;
        break;
      case "subtitles-download":
        // The download stays at 35% until Cancel.
        this.model = { state: "downloading", done_bytes: Math.round(MODEL_DOWNLOAD_BYTES * 0.35), total_bytes: MODEL_DOWNLOAD_BYTES };
        break;
      case "subtitles-failed":
        this.model = { state: "failed", reason: "network", download_bytes: MODEL_DOWNLOAD_BYTES, disk_bytes: MODEL_DISK_BYTES };
        break;
      case "speakers":
        seed(team(), teamSeed(false, false));
        break;
      case "speakers-pop":
        seed(team(), teamSeed(false, true));
        break;
      case "speakers-limit":
        seed(team(), teamSeed(true, false));
        break;
      case "speakers-1": {
        const solo = this.clips.find((c) => c.path.endsWith("Valorant 2026-12-04 21-12-33.mp4")) as ClipMeta;
        solo.title = "Ninja defuse";
        seed(solo, soloSeed());
        break;
      }
      case "speakers-mix":
        seed(this.clips.find((c) => c.title === "Widow 4k") as ClipMeta, widowSeed());
        break;
      case "speakers-no-model":
        this.voiceModelNow = NO_VOICE_MODEL;
        this.transcripts.set(clutch.path, mockTranscript(clutch));
        this.edits.set(clutch.path, { ...newEdits(clutch.duration_ms), subtitles: { style: { ...DEFAULT_STYLE }, lines: mockTranscript(clutch).lines } });
        break;
      case "speakers-not-split":
        // Lines of an earlier fn8: no speaker in the stored edits, and no voice split in the transcript.
        this.transcripts.set(clutch.path, mockTranscript(clutch));
        this.edits.set(clutch.path, { ...newEdits(clutch.duration_ms), subtitles: { style: { ...DEFAULT_STYLE }, lines: mockTranscript(clutch).lines } });
        break;
      case "speakers-running": {
        // editor-speakers-running.html: the job of Team wipe has the words and splits the voices; it stays at 84%.
        const clip = team();
        const step: SubtitlesStep = { step: "splitting", track: "discord", done_ms: 24_100, total_ms: 30_000 };
        this.pushSubtitlesJob(clip, "subtitles", { kind: "running", done_ms: 25_200, total_ms: 30_000, step });
        this.jobRunning = true;
        break;
      }
      case "speakers-voices-empty":
        this.voiceModelNow = NO_VOICE_MODEL;
        this.voices = [];
        break;
      default:
        break;
    }
  }

  /** A subtitles job for `clip` at the end of the queue (fn8_ui ExportQueue::push_subtitles): it needs the model and a voice track. */
  private pushSubtitlesJob(clip: ClipMeta, kind: Exclude<JobKind, "export">, state: ExportState = { kind: "queued" }): number {
    if (this.model.state !== "ready") throw new Error("the speech model is not on the disk");
    if (voicesOf(clip).length === 0) throw new Error("the clip has no Mic track and no Discord track");
    const target: ExportTarget = { kind: "fit_20mb" };
    const request: ExportRequest = { clip_path: clip.path, edits: newEdits(clip.duration_ms), target, copy_to_clipboard: false, keyframe_copy: false, output: "save_as_new" };
    const id = this.nextJobId;
    this.nextJobId += 1;
    this.jobs.push({
      info: { id, clip_path: clip.path, target, keyframe_copy: false, output: "save", state, added_unix_ms: Date.now(), run_now: false, kind },
      request,
      config: structuredClone(this.config),
      stop: null,
    });
    return id;
  }

  private find(path: string): ClipMeta {
    const clip = this.clips.find((c) => c.path === path);
    if (!clip) throw new Error(`clip not found: ${path}`);
    return clip;
  }

  /** The card of the original `clip`: the facts of its current version, its edited version and its last target (fn8_ui::LibraryClip::new), and its cached picture (the `thumbs` hook only). */
  private card(clip: ClipMeta): ClipMeta {
    const version = this.versions.get(clip.path);
    const last_target = structuredClone(this.targets.get(clip.path) ?? null);
    const thumb = this.thumbs.get(clip.path);
    const picture = thumb === undefined ? {} : { thumb };
    if (!version) return structuredClone({ ...clip, edited: null, last_target, ...picture });
    const up_to_date = editsMatch(this.edits.get(clip.path) ?? null, version.edits, clip.duration_ms);
    return structuredClone({ ...clip, ...version.facts, edited: { path: version.path, up_to_date, original: factsOf(clip), target: version.target }, last_target, ...picture });
  }

  /** The current version file of each clip of `paths`. */
  private currentFiles(paths: string[]): string[] {
    if (paths.length === 0) throw new Error("invalid input: no clip given");
    return paths.map((path) => this.versions.get(this.find(path).path)?.path ?? path);
  }

  /** Write `files` to the fake clipboard. */
  private writeClipboard(files: string[]) {
    this.clipboard = [...files];
    this.audit.copied.push([...files]);
  }

  /** The file list of the fake clipboard; `null`: no file list. */
  clipboardFiles(): string[] | null {
    return this.clipboard === null ? null : [...this.clipboard];
  }

  /** Put `files` on the fake clipboard as another program (or the F8 copy of the recorder) does. Not a write of fn8: `audit.copied` does not change. */
  setClipboard(files: string[] | null) {
    this.clipboard = files === null ? null : [...files];
  }

  /** The clipboard swap (fn8_ui::clipboard::swap_original): `from` alone on the clipboard becomes `to`. True when it wrote. */
  private swapClipboard(from: string, to: string): boolean {
    const files = this.clipboard;
    if (files?.length !== 1 || files[0].toLowerCase() !== from.toLowerCase()) return false;
    this.writeClipboard([to]);
    return true;
  }

  /** Stop the unfinished Save jobs of the clip at `path`: a running one stops; a queued one becomes cancelled (`keepQueued`) or leaves the list. */
  private stopSaves(path: string, keepQueued: boolean) {
    for (const job of this.jobs.filter((j) => isSaveOf(j, path))) {
      if (job.info.state.kind === "running") job.stop?.();
      else if (keepQueued) job.info.state = { kind: "cancelled" };
    }
    if (!keepQueued) this.jobs = this.jobs.filter((j) => !(isSaveOf(j, path) && j.info.state.kind === "queued"));
  }

  private emit(event: UiEvent) {
    for (const handler of this.handlers) handler(event);
  }

  private recorder(): Status {
    if (this.state === null) throw new Error("the recorder is not running");
    return this.state;
  }

  /** The events of the scenario, once, after the first subscriber. */
  private sendScenarioEvents() {
    if (this.scenarioSent) return;
    this.scenarioSent = true;
    if (this.scenario === "save-failed") {
      this.emit({ type: "recorder_error", message: `Disk full · ${this.clipFolder()}\\Valorant` });
    }
    if (this.scenario === "over") {
      const now = Date.now();
      const stamp = new Date(now);
      const pad = (n: number) => String(n).padStart(2, "0");
      const name = `Valorant ${stamp.getFullYear()}-${pad(stamp.getMonth() + 1)}-${pad(stamp.getDate())} ${pad(stamp.getHours())}-${pad(stamp.getMinutes())}-${pad(stamp.getSeconds())}.mp4`;
      const clip: ClipMeta = {
        ...structuredClone(this.clips[1]),
        path: `${this.clipFolder()}\\Valorant\\${name}`,
        created_unix_ms: now,
        bytes: 20_552_000,
        favorite: false,
        title: null,
      };
      this.clips.push(clip);
      this.emit({ type: "clip_saved", path: clip.path, bytes: clip.bytes });
      this.clipSaved(clip.path);
    }
  }

  /**
   * F8 saved the clip at `path` (fn8_ui ExportQueue::clip_saved): with `Auto subtitles` on and
   * the model on the disk, an automatic subtitles job joins the end of the queue. A clip with no
   * voice track gets none.
   */
  clipSaved(path: string) {
    const clip = this.find(path);
    if (!this.config.subtitles.auto || this.model.state !== "ready" || voicesOf(clip).length === 0) return;
    this.pushSubtitlesJob(clip, "auto_subtitles");
    this.emitJobs();
    void this.runJobs();
  }

  private clipFolder(): string {
    return this.config.storage.folder ?? storageFixture.clip_folder;
  }

  async status(): Promise<Status | null> {
    return structuredClone(this.state);
  }

  /**
   * Selects `Off`, `Auto` or `On` (the rules of `MockGames`). As the recorder: a mode that is
   * selected already changes nothing, but in the error state each request acts (the retry).
   */
  async setBufferMode(mode: BufferMode): Promise<Status> {
    const status = this.recorder();
    if (status.state !== "error" && status.buffer_mode === mode) return structuredClone(status);
    this.games.setMode(mode);
    this.state = { ...status, state: "off", error: null };
    this.syncRecorder();
    this.emit({ type: "status", status: structuredClone(this.state) });
    // The end of a game lets the jobs that wait for it start.
    void this.runJobs();
    return structuredClone(this.state);
  }

  /** Test helper: a game starts and gets focus. The recorder then records it if the rules allow it. */
  gameStarts(name: string, path: string) {
    this.games.gameStarts({ name, path });
    this.afterGameChange();
  }

  /** Test helper: the game that has focus ends. */
  gameEnds() {
    this.games.gameEnds();
    this.afterGameChange();
  }

  private afterGameChange() {
    if (this.state === null) return;
    this.syncRecorder();
    this.emit({ type: "status", status: structuredClone(this.state) });
    void this.runJobs();
  }

  /** The index decides "record" for `game`: not in `games.deny`, and `Auto start` on or the program in `games.allow`. */
  private canArm(game: MockGame): boolean {
    const games = this.config.games;
    if (games.deny.some((entry) => entryFits(entry, game.path))) return false;
    return games.auto_arm || games.allow.some((entry) => entryFits(entry, game.path));
  }

  /**
   * The status after a change of the mode or of the game rules (design/v2/spec.md sections 17.3
   * and 21.9): a game, the desktop (`game` is `null`) or nothing, the selected mode, and
   * `watching` while nothing records in `Auto`. The error state stays until the next request.
   */
  private syncRecorder() {
    if (this.state === null || this.state.state === "error") return;
    const wanted = this.games.wanted();
    const game = wanted === "desktop" ? null : wanted;
    const talkVk = this.config.audio.push_to_talk_vk;
    this.state = {
      ...this.state,
      state: wanted === null ? "off" : "buffering",
      game: game?.name ?? null,
      game_path: game?.path ?? null,
      watching: wanted === null && this.games.mode === "auto",
      health: { kind: wanted === null ? "idle" : "ok" },
      buffer_mode: this.games.mode,
      // The recorder watches the push-to-talk key only when it is not on the main key of the save key or of the long key (fn8_input::HotkeyKeys::talk_key).
      mic_held: talkVk !== 0 && talkVk !== this.config.hotkey.save_vk && talkVk !== this.config.hotkey.long_vk && !this.talkDown,
    };
    this.state.highlights = highlightsStatus(this.config.highlights, this.state.game, this.lost, this.detectors);
  }

  /** The health of the `buffer-*` scenarios of spec section 21.7: no video, fn8 restarts; or the restart did not help. */
  private seedHealth() {
    const status = this.state as Status;
    if (this.scenario === "buffer-restarting") {
      this.state = { ...status, health: { kind: "restarting", reason: "no video packet for 5 s" }, buffer_restarts: 1, buffer_mode: "on" };
    } else {
      this.state = {
        ...status,
        state: "error",
        error: "No video",
        health: { kind: "failed", reason: "no video packet for 5 s after a restart" },
        buffer_restarts: 1,
        buffer_mode: "on",
      };
    }
    this.games.mode = "on";
  }

  async saveNow(): Promise<void> {
    this.recorder();
    this.audit.saveNowCount += 1;
  }

  /**
   * Waits for a key of fn8 in this browser window, like the recorder waits for it in Windows: the save key, the long key or
   * the push-to-talk key or the mark key (`key`). As in the recorder, only a press of that key ends the test. A key without
   * modifiers also counts with other modifiers.
   */
  async testHotkey(key: TestKey = "save"): Promise<HotkeyTestResult> {
    this.recorder();
    const { hotkey } = this.config;
    if (key === "long" && hotkey.long_vk === 0) throw new Error("invalid input: no long key is set");
    const { audio } = this.config;
    if (key === "talk" && audio.push_to_talk_vk === 0) throw new Error("invalid input: no push-to-talk key is set");
    if (key === "bookmark" && hotkey.bookmark_vk === 0) throw new Error("invalid input: no mark key is set");
    const [vk, mods] =
      key === "talk"
        ? [audio.push_to_talk_vk, audio.push_to_talk_mods]
        : key === "long"
          ? [hotkey.long_vk, hotkey.long_mods]
          : key === "bookmark"
            ? [hotkey.bookmark_vk, hotkey.bookmark_mods]
            : [hotkey.save_vk, hotkey.save_mods];
    const result = (pressed: boolean): HotkeyTestResult => ({ pressed, vk, key_name: chordLabel(vk, mods) });
    if (typeof window === "undefined") return result(false);
    const matches = (pressed: number | null, held: number) => pressed === vk && (held === mods || mods === 0);
    const { promise, resolve } = Promise.withResolvers<HotkeyTestResult>();
    const onKey = (event: KeyboardEvent) => {
      if (!matches(codeToVk(event.code), eventMods(event))) return;
      event.preventDefault();
      finish(true);
    };
    const onButton = (event: MouseEvent) => {
      if (!matches(mouseButtonToVk(event.button), eventMods(event))) return;
      event.preventDefault();
      finish(true);
    };
    const timer = setTimeout(() => finish(false), HOTKEY_TEST_MS);
    const finish = (pressed: boolean) => {
      clearTimeout(timer);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mousedown", onButton, true);
      resolve(result(pressed));
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onButton, true);
    return promise;
  }

  /** The push-to-talk key of the mock recorder goes down or up, as the recorder reports it (`Status::mic_held`). For the headless checks. */
  setTalkKey(down: boolean) {
    this.talkDown = down;
    if (this.state === null) return;
    this.syncRecorder();
    this.emit({ type: "status", status: structuredClone(this.state) });
  }

  async isFirstRun(): Promise<boolean> {
    return this.firstRun;
  }

  async completeFirstRun(limitBytes: number): Promise<Config> {
    if (limitBytes <= 0) throw new Error("invalid input: limit_bytes must be greater than zero");
    const config = await this.writeConfig({ ...this.config, clip: { ...this.config.clip, limit_bytes: limitBytes } });
    this.firstRun = false;
    return config;
  }

  async getClip(path: string): Promise<ClipMeta | null> {
    const clip = this.clips.find((c) => c.path === path);
    return clip ? this.card(clip) : null;
  }

  async listClips(filter: ClipFilter): Promise<ClipMeta[]> {
    const game = filter.game?.trim().toLowerCase() || null;
    const query = filter.query?.trim().toLowerCase() || null;
    const newest = (a: ClipMeta, b: ClipMeta) => b.created_unix_ms - a.created_unix_ms || (b.path < a.path ? -1 : 1);
    const order: Record<ClipFilter["sort"], (a: ClipMeta, b: ClipMeta) => number> = {
      newest,
      oldest: (a, b) => newest(b, a),
      largest: (a, b) => b.bytes - a.bytes || newest(a, b),
      smallest: (a, b) => a.bytes - b.bytes || newest(a, b),
    };
    return this.clips
      .map((c) => this.card(c))
      .filter((c) => filter.list === undefined || (c.highlight?.listed ? "highlights" : "clips") === filter.list)
      .filter((c) => !filter.favorites_only || c.favorite)
      .filter((c) => game === null || c.game.toLowerCase() === game)
      .filter(
        (c) =>
          query === null ||
          [c.game, c.title ?? "", c.path.split(/[\\/]/).pop() ?? "", cardLabel(c) ?? ""].some((s) => s.toLowerCase().includes(query)),
      )
      .sort(order[filter.sort]);
  }

  /** The storage of the list `Clips`: the list `Highlights` has its own cap. */
  async storageUsage(): Promise<StorageUsage> {
    const clips = this.clips.filter((c) => !c.highlight?.listed);
    return {
      // Both files of each clip: the original and its edited version.
      used_bytes: clips.reduce((sum, c) => sum + c.bytes + (this.versions.get(c.path)?.facts.bytes ?? 0), 0),
      cap_bytes: this.config.storage.cap_bytes,
      clip_count: clips.length,
      clip_folder: this.clipFolder(),
    };
  }

  /** The cap meter and `Expires next` (fn8_ui RealBackend::highlights_usage). */
  async highlightsUsage(): Promise<HighlightsUsage> {
    const list = listOldestFirst(this.clips);
    const cap = Math.min(Math.max(this.config.highlights.cap_bytes, 1_000_000_000), 100_000_000_000);
    const room = expiresRoom(this.config, list[list.length - 1]?.bytes ?? 0);
    const over = new Set(expiringClips(this.clips, cap, 0));
    return {
      used_bytes: list.reduce((sum, c) => sum + c.bytes + (this.versions.get(c.path)?.facts.bytes ?? 0), 0),
      cap_bytes: cap,
      clip_count: list.length,
      expiring: expiringClips(this.clips, cap, room),
      over_count: over.size,
      over_bytes: list.filter((c) => over.has(c.path)).reduce((sum, c) => sum + c.bytes, 0),
      folder: `${this.clipFolder()}\\Highlights`,
    };
  }

  /** `Keep`: the clip moves to `<clip folder>\<Game>\` with its name (` (2)` when the name is taken), as fn8_library::Library::keep. */
  async keepClip(path: string): Promise<ClipMeta> {
    const clip = this.find(path);
    if (!clip.highlight?.listed) throw new Error(`library error: the clip is not in the list Highlights: ${path}`);
    this.touch(path);
    this.moveClip(clip, this.freePath(`${this.clipFolder()}\\${clip.game}`, path));
    clip.highlight = { ...clip.highlight, listed: false, kept: true };
    return this.card(clip);
  }

  /** `Undo` of `Keep`: the clip goes back into `<clip folder>\Highlights`. */
  async unkeepClip(path: string): Promise<ClipMeta> {
    const clip = this.find(path);
    if (!clip.highlight?.kept) throw new Error(`library error: the clip is not a kept clip: ${path}`);
    this.moveClip(clip, this.freePath(`${this.clipFolder()}\\Highlights`, path));
    clip.highlight = { ...clip.highlight, listed: true, kept: false };
    return this.card(clip);
  }

  async touchClip(path: string): Promise<void> {
    this.touch(path);
  }

  async holdClip(path: string): Promise<void> {
    this.touch(path);
    this.audit.held.push(path);
  }

  async releaseClip(path: string): Promise<void> {
    const at = this.audit.held.indexOf(path);
    if (at >= 0) this.audit.held.splice(at, 1);
  }

  async highlightGames(): Promise<HighlightGame[]> {
    return structuredClone(this.detectors);
  }

  /** fn8_library::Library::touch: `clip not found` for a clip that is gone. */
  private touch(path: string) {
    this.find(path);
    this.audit.touched.push(path);
  }

  /** The path in `folder` with the name of `path`, or ` (2)`, ` (3)` … when it is taken. */
  private freePath(folder: string, path: string): string {
    const stem = fileStem(path);
    for (let n = 1; ; n += 1) {
      const candidate = `${folder}\\${stem}${n === 1 ? "" : ` (${n})`}.mp4`;
      if (!this.clips.some((c) => c.path === candidate)) return candidate;
    }
  }

  /** The clip gets `newPath`; its edits, edited version, target and holds follow it. */
  private moveClip(clip: ClipMeta, newPath: string) {
    const path = clip.path;
    const move = <T>(map: Map<string, T>, change: (value: T) => T = (value) => value) => {
      const value = map.get(path);
      if (value === undefined) return;
      map.delete(path);
      map.set(newPath, change(value));
    };
    move(this.edits);
    move(this.versions, (version) => ({ ...version, path: editedPath(newPath) }));
    move(this.targets);
    this.audit.held = this.audit.held.map((held) => (held === path ? newPath : held));
    clip.path = newPath;
  }

  /**
   * Test helper, the recorder of WP-AC7: fn8 saves a clip by itself now, the clip replaces the
   * clips of `replaces` (deleted for good, never a touched or held clip), and the cap moves the
   * oldest clips that are not held to the Recycle Bin. Then the event `highlight_saved`.
   */
  saveHighlight(label: HighlightLabel, bytes: number, replaces: string[] = []): ClipMeta {
    const clip = listedClip(this.clipFolder(), Date.now(), this.state?.game ?? "Valorant", label, bytes);
    this.clips.push(clip);
    const replaced = replaces.filter((path) => !this.audit.touched.includes(path) && !this.audit.held.includes(path));
    this.clips = this.clips.filter((c) => !replaced.includes(c.path));
    const cap = Math.min(Math.max(this.config.highlights.cap_bytes, 1_000_000_000), 100_000_000_000);
    const expired = capVictims(this.clips, cap, (path) => this.audit.held.includes(path));
    this.audit.recycled.push(...expired);
    this.clips = this.clips.filter((c) => !expired.includes(c.path));
    this.emit({ type: "highlight_saved", path: clip.path, bytes, replaced, expired: expired.length });
    return this.card(clip);
  }

  async setFavorite(path: string, favorite: boolean): Promise<ClipMeta> {
    const clip = this.find(path);
    clip.favorite = favorite;
    return this.card(clip);
  }

  /** A new title touches the clip (fn8_library::Library::set_title, spec section 20.3 rule 7). */
  async setTitle(path: string, title: string | null): Promise<ClipMeta> {
    const clip = this.find(path);
    this.touch(path);
    clip.title = title?.trim() || null;
    return this.card(clip);
  }

  async renameClip(path: string, newStem: string): Promise<ClipMeta> {
    const stem = newStem.trim();
    if (stem === "") throw new Error("invalid input: clip name cannot be empty");
    if (FORBIDDEN_NAME.test(stem)) {
      throw new Error("invalid input: clip name contains characters forbidden in Windows file names");
    }
    if (stem.toLowerCase().endsWith(".edit")) throw new Error("invalid input: clip name ends with .edit, the name of an edited version");
    const clip = this.find(path);
    const ext = path.slice(path.lastIndexOf(".") + 1) || "mp4";
    const newPath = `${folderOf(path)}\\${stem}.${ext}`;
    if (newPath !== path && this.clips.some((c) => c.path === newPath)) {
      throw new Error(`invalid input: a clip already exists at ${newPath}`);
    }
    // The edits, the edited version and the target follow the clip; a rename touches it.
    this.touch(path);
    this.moveClip(clip, newPath);
    return this.card(clip);
  }

  /** The original and its edited version go to the recycler. The edits, the edited version and the target stay for Undo. */
  async deleteClip(path: string): Promise<DeletedClip> {
    const clip = this.find(path);
    const card = this.card(clip);
    if (card.edited) this.audit.recycled.push(card.edited.path);
    this.audit.recycled.push(path);
    this.clips = this.clips.filter((c) => c !== clip);
    this.deleted.set(path, clip);
    return { clip: card, can_undo: true };
  }

  async undoDelete(path: string): Promise<ClipMeta> {
    const clip = this.deleted.get(path);
    if (!clip) throw new Error(`clip not found: ${path}`);
    this.deleted.delete(path);
    this.audit.restored.push(path);
    const version = this.versions.get(path);
    if (version) this.audit.restored.push(version.path);
    this.clips.push(clip);
    return this.card(clip);
  }

  /** A copy touches each clip first (spec section 20.3, rule 7). */
  async copyToClipboard(paths: string[]): Promise<void> {
    paths.forEach((path) => this.touch(path));
    this.writeClipboard(this.currentFiles(paths));
  }

  /** The Rust rule of `copy_clip`: the clip as the editor shows it at once, or a Save of new edits with a copy and `target` (else the target of the last export). */
  async copyClip(path: string, target?: ExportTarget): Promise<ClipCopy> {
    const card = this.card(this.find(path));
    const original = card.edited?.original ?? factsOf(card);
    const stored = this.edits.get(path);
    const edits = stored && hasEdits(stored, original.duration_ms) ? structuredClone(stored) : null;
    if (edits === null || card.edited?.up_to_date) {
      await this.copyToClipboard([path]);
      return { kind: "copied", path: card.edited?.path ?? path };
    }
    const chosen = target ?? card.last_target ?? fitTarget(original.limit_bytes);
    const pending = [...this.jobs]
      .reverse()
      .find(
        (job) =>
          isSaveOf(job, path) &&
          job.request.copy_to_clipboard &&
          stableJson(job.request.edits) === stableJson(edits) &&
          stableJson(job.request.target) === stableJson(chosen),
      );
    if (pending) return { kind: "queued", id: pending.info.id };
    const id = await this.queueExport({ clip_path: path, edits, target: chosen, copy_to_clipboard: true, keyframe_copy: false, output: "save" });
    return { kind: "queued", id };
  }

  /** `Original`: the Save jobs of the clip stop, then the edited version goes to the recycler and the clipboard follows the clip; the edits stay. */
  async revertToOriginal(path: string): Promise<ClipMeta> {
    const clip = this.find(path);
    this.stopSaves(path, true);
    this.emitJobs();
    while (this.jobs.some((j) => isSaveOf(j, path) && j.info.state.kind === "running")) {
      const { promise, resolve } = Promise.withResolvers<void>();
      const handler = (event: UiEvent) => event.type === "exports" && resolve();
      this.handlers.add(handler);
      await promise;
      this.handlers.delete(handler);
    }
    const version = this.versions.get(path);
    if (version) {
      this.audit.recycled.push(version.path);
      this.versions.delete(path);
      this.swapClipboard(version.path, path);
    }
    return this.card(clip);
  }

  async startDrag(paths: string[]): Promise<void> {
    paths.forEach((path) => this.touch(path));
    this.audit.dragged.push(this.currentFiles(paths));
  }

  async openFolder(path: string): Promise<void> {
    this.audit.opened.push(path);
  }

  async readConfig(): Promise<Config> {
    return structuredClone(this.config);
  }

  /**
   * Writes the config. Like the recorder after a reload: the status follows the size rule and
   * the graphics card, `capture.desktop` applies at once (the mode does not change), and an entry
   * of `games.deny` that fits the program of the armed game stops its buffer. The queue looks
   * at `Wait for game` again.
   */
  async writeConfig(config: Config): Promise<Config> {
    this.config = structuredClone(config);
    // The recorder forgets a stopped detection when the user turns the game or the highlights off.
    if (this.lost && (!config.highlights.enabled || gameIsOff(config.highlights, this.lost.game))) this.lost = null;
    this.games.desktop = config.capture.desktop;
    this.games.recheck();
    if (this.state !== null) {
      this.syncRecorder();
      this.updateRecorder();
      this.emit({ type: "status", status: structuredClone(this.state) });
    }
    void this.runJobs();
    return this.readConfig();
  }

  async predictExport(request: ExportPredictionRequest): Promise<ExportPrediction> {
    return predictExport(request, profileEncoding(this.config.clip.profile, hasAv1(this.state)), exportSettings(this.config));
  }

  /** The export check of the Rust backend, then a job in the mock queue. */
  async queueExport(request: ExportRequest): Promise<number> {
    this.exportPrediction(request, this.config);
    if (request.output === "save") this.stopSaves(request.clip_path, false);
    const job: MockJob = {
      info: {
        id: this.nextJobId,
        clip_path: request.clip_path,
        target: structuredClone(request.target),
        keyframe_copy: request.keyframe_copy,
        output: request.output ?? "save_as_new",
        state: { kind: "queued" },
        added_unix_ms: Date.now(),
        run_now: false,
        kind: "export",
      },
      request: structuredClone(request),
      config: structuredClone(this.config),
      stop: null,
    };
    this.nextJobId += 1;
    this.jobs.push(job);
    this.emitJobs();
    void this.runJobs();
    return job.info.id;
  }

  async exportJobs(): Promise<QueuedExport[]> {
    return structuredClone(this.jobs.map((job) => job.info));
  }

  async cancelExportJob(id: number): Promise<void> {
    const job = this.jobs.find((j) => j.info.id === id);
    if (job?.info.state.kind === "queued") {
      job.info.state = { kind: "cancelled" };
      this.emitJobs();
    } else if (job?.info.state.kind === "running") job.stop?.();
  }

  async clearFinishedExports(): Promise<void> {
    this.jobs = this.jobs.filter((job) => job.info.state.kind === "queued" || job.info.state.kind === "running");
    this.emitJobs();
  }

  /** `Retry`: the same request with the config of the first add, as a new job at the end. */
  async retryExportJob(id: number): Promise<number> {
    const old = this.jobs.find((job) => job.info.id === id && (job.info.state.kind === "failed" || job.info.state.kind === "cancelled"));
    if (!old) throw new Error(`invalid input: export ${id} is not failed or cancelled`);
    this.jobs = this.jobs.filter((job) => job !== old);
    if (old.request.output === "save") this.stopSaves(old.request.clip_path, false);
    const job: MockJob = {
      info: { ...structuredClone(old.info), id: this.nextJobId, state: { kind: "queued" }, added_unix_ms: Date.now(), run_now: false },
      request: old.request,
      config: old.config,
      stop: null,
    };
    this.nextJobId += 1;
    this.jobs.push(job);
    this.emitJobs();
    void this.runJobs();
    return job.info.id;
  }

  /** `Run now`: the jobs that wait now start, also while a game records. */
  async runExportsNow(): Promise<void> {
    for (const job of this.jobs) if (job.info.state.kind === "queued") job.info.run_now = true;
    this.emitJobs();
    void this.runJobs();
  }

  async listGpus(): Promise<GpuInfo[]> {
    return structuredClone(gpusFixture as GpuInfo[]);
  }

  /** `Wait for game` is on and the recorder records a game: a new job waits. */
  private gameRecords(): boolean {
    return this.config.ui.wait_for_game && this.gameRuns();
  }

  /** The recorder records a game (the rule of `Wait for game`, whatever the switch says). */
  private gameRuns(): boolean {
    const state = this.state;
    return state !== null && (state.state === "buffering" || state.state === "saving") && state.game !== null;
  }

  /**
   * The next job that may start (fn8_ui export_queue): the oldest job of the editor or the
   * library (with `Wait for game`, only a job of `Run now`); an automatic subtitles job only while
   * no game records and no other job runs or waits (spec section 18.12 rule 2).
   */
  private nextJob(): MockJob | undefined {
    const queued = this.jobs.filter((j) => j.info.state.kind === "queued");
    const first = queued.find((j) => j.info.kind !== "auto_subtitles" && (j.info.run_now || !this.gameRecords()));
    if (first) return first;
    const busy = this.jobs.some((j) => j.info.kind !== "auto_subtitles" && (j.info.state.kind === "queued" || j.info.state.kind === "running"));
    return busy || this.gameRuns() ? undefined : queued.find((j) => j.info.kind === "auto_subtitles");
  }

  private emitJobs() {
    this.emit({ type: "exports", jobs: structuredClone(this.jobs.map((job) => job.info)) });
  }

  /** The prediction of the export of `request` with `config`, or the error of the Rust check. */
  private exportPrediction(request: ExportRequest, config: Config): ExportPrediction {
    if (request.keyframe_copy && request.target.kind !== "original") {
      throw new Error("invalid input: a keyframe copy keeps the original quality; use the Original target");
    }
    const source = this.find(request.clip_path);
    return predictExport(
      {
        source_width: source.width,
        source_height: source.height,
        source_fps: source.fps,
        source_bytes: source.bytes,
        source_duration_ms: source.duration_ms,
        edits: request.edits,
        target: request.target,
        audio_bitrate: clipEncode(config).audio_bitrate,
        keyframe_copy: request.keyframe_copy,
      },
      profileEncoding(config.clip.profile, hasAv1(this.state)),
      exportSettings(config),
    );
  }

  /**
   * The worker of the mock queue: one job at a time, oldest first. While a game records with
   * `Wait for game` on, only a job of `Run now` starts. The copy rule: a job copies only when
   * no later job with a copy runs or waits.
   */
  private async runJobs() {
    if (this.jobRunning) return;
    this.jobRunning = true;
    let job: MockJob | undefined;
    while ((job = this.nextJob()) !== undefined) {
      if (job.info.kind === "export") await this.runExportJob(job);
      else await this.runSubtitlesJob(job);
      this.emitJobs();
    }
    this.jobRunning = false;
  }

  private async runExportJob(job: MockJob) {
    const totalMs = outputMs(job.request.edits);
    job.info.state = { kind: "running", done_ms: 0, total_ms: totalMs };
    this.emitJobs();
    try {
      const clip = await this.runExport(job, totalMs);
      const id = job.info.id;
      const later = this.jobs.some((j) => j.info.id > id && j.request.copy_to_clipboard && (j.info.state.kind === "queued" || j.info.state.kind === "running"));
      let copied = job.request.copy_to_clipboard && !later;
      if (copied) this.writeClipboard(this.currentFiles([clip.path]));
      // The clipboard swap of a Save also reports the copy.
      else if (job.request.output === "save" && clip.edited !== null) copied = this.swapClipboard(clip.path, clip.edited.path);
      job.info.state = { kind: "done", clip, copied };
    } catch (err) {
      const text = err instanceof Error ? err.message : String(err);
      job.info.state = text === "cancelled" ? { kind: "cancelled" } : { kind: "failed", error: text };
    }
  }

  /**
   * One subtitles job (fn8_ui export_queue `subtitles_job`): the mock model runs over `exportMs`,
   * then the voice split (`mockSplit`) when the voice model is on the disk. The transcript stays
   * with the clip, and the lines go into the stored edits only when the clip has no subtitles
   * then. A `Split voices` job splits the lines of the stored edits again and writes them; the
   * owner keeps its name, its color and its hidden state. Each other edit stays.
   */
  private async runSubtitlesJob(job: MockJob) {
    const clip = this.find(job.info.clip_path);
    const totalMs = clip.duration_ms;
    const voices = voicesOf(clip);
    const splitTrack: VoiceTrack = voices.includes("discord") ? "discord" : voices[0];
    const splitOnly = job.info.kind === "split_voices";
    job.info.state = { kind: "running", done_ms: 0, total_ms: totalMs };
    this.emitJobs();
    try {
      if (this.model.state !== "ready") throw new Error("the speech model is not on the disk");
      // The first half transcribes, the second half splits (with the voice model); a `Split voices` job only splits.
      const splits = this.voiceModelNow.state === "ready";
      await this.encode(job, totalMs, (part) => {
        const splitting = splitOnly || (splits && part >= 0.5);
        const local = splitOnly ? part : splits ? (splitting ? part * 2 - 1 : part * 2) : part;
        return { step: splitting ? "splitting" : "transcribing", track: splitting ? splitTrack : voices[0], done_ms: Math.round(totalMs * local), total_ms: totalMs };
      });
      const stored = this.storedEdits(clip.path) ?? newEdits(clip.duration_ms);
      if (splitOnly) {
        const transcript = this.transcripts.get(clip.path);
        if (!transcript || !stored.subtitles) throw new Error("invalid input: the clip has no subtitles");
        if (!splits) throw new Error("the voice model is not on the disk");
        const { subtitles, split } = mockSplit(stored.subtitles, transcript.tracks);
        this.transcripts.set(clip.path, { ...transcript, split });
        this.edits.set(clip.path, { ...stored, subtitles });
        job.info.state = { kind: "transcribed", lines: subtitles.lines.length, written: true, split: { speakers: subtitles.speakers?.length ?? 0, voices_found: split.voices_found, recognized: 0 } };
        return;
      }
      const style = structuredClone(job.config.ui.subtitle_style ?? DEFAULT_STYLE);
      const { transcript, subtitles } = this.withSplit(mockTranscript(clip), style);
      this.transcripts.set(clip.path, transcript);
      const written = transcript.lines.length > 0 && stored.subtitles === undefined;
      if (written) this.edits.set(clip.path, { ...stored, subtitles });
      const summary = transcript.split ? { speakers: subtitles.speakers?.length ?? 0, voices_found: transcript.split.voices_found, recognized: 0 } : undefined;
      job.info.state = summary ? { kind: "transcribed", lines: transcript.lines.length, written, split: summary } : { kind: "transcribed", lines: transcript.lines.length, written };
    } catch (err) {
      const text = err instanceof Error ? err.message : String(err);
      job.info.state = text === "cancelled" ? { kind: "cancelled" } : { kind: "failed", error: `subtitles failed: ${text}` };
    }
  }

  /** The facts of the file that `request` makes with `config`: the prediction, and the limit of its target (Source: the limit of the clip). */
  private renderFacts(request: ExportRequest, config: Config): FileFacts {
    const prediction = this.exportPrediction(request, config);
    return {
      bytes: prediction.predicted_bytes,
      duration_ms: prediction.output_ms,
      width: prediction.output.width,
      height: prediction.output.height,
      fps: prediction.output.fps,
      limit_bytes: request.target.kind === "original" ? this.find(request.clip_path).limit_bytes : prediction.limit_bytes,
    };
  }

  /** One export with the config of the moment the job joined the queue: the card of the result. */
  private async runExport(job: MockJob, totalMs: number): Promise<ClipMeta> {
    const { request } = job;
    const facts = this.renderFacts(request, job.config);
    const source = this.find(request.clip_path);
    if (request.edits.smooth && !(await this.smoothAvailable())) {
      throw new Error("Smooth is not available: rife-ncnn-vulkan.exe not found");
    }
    if (!request.keyframe_copy) await this.encode(job, totalMs);
    const target = request.target;
    this.targets.set(source.path, structuredClone(target));
    if (request.output === "save") {
      this.versions.set(source.path, { path: editedPath(source.path), facts, edits: structuredClone(request.edits), target: structuredClone(target) });
      return this.card(source);
    }
    const suffix = request.keyframe_copy
      ? "trim"
      : target.kind === "original"
        ? "original"
        : target.kind === "bitrate"
          ? `${target.video_bitrate / 1_000_000} Mbps`
          : target.kind === "quality"
            ? `quality ${target.quality}`
            : `${(facts.limit_bytes ?? 0) / 1_000_000} MB`;
    const stem = fileStem(source.path);
    const folder = folderOf(source.path);
    let path = `${folder}\\${stem} (${suffix}).mp4`;
    for (let n = 2; this.clips.some((c) => c.path === path); n += 1) path = `${folder}\\${stem} (${suffix} ${n}).mp4`;
    const exported: ClipMeta = {
      path,
      game: source.game,
      created_unix_ms: Date.now(),
      ...facts,
      favorite: false,
      title: source.title,
      tracks: [],
      // The marks of the source count from its start, not from the start of the export.
      bookmarks: [],
      edited: null,
      last_target: null,
    };
    this.clips.push(exported);
    return this.card(exported);
  }

  /**
   * Progress over `exportMs`, one event for each whole percent like the Rust queue.
   * `export-slow` stops and waits for Cancel. `export-failed` fails at the end. `stepOf` gives
   * the part of a subtitles job at each part of the whole job.
   */
  private encode(job: MockJob, totalMs: number, stepOf?: (part: number) => SubtitlesStep): Promise<void> {
    const { promise, resolve, reject } = Promise.withResolvers<void>();
    const started = performance.now();
    const stopAt = this.scenario === "export-slow" ? SLOW_EXPORT_STOP : 1;
    let sentPercent = 0;
    const tick = () => {
      const part = Math.min((performance.now() - started) / this.exportMs, stopAt);
      const percent = Math.floor(part * 100);
      if (percent > sentPercent) {
        sentPercent = percent;
        job.info.state = stepOf
          ? { kind: "running", done_ms: Math.round(totalMs * part), total_ms: totalMs, step: stepOf(part) }
          : { kind: "running", done_ms: Math.round(totalMs * part), total_ms: totalMs };
        this.emitJobs();
      }
      if (part >= 1) {
        clearInterval(timer);
        job.stop = null;
        if (this.scenario === "export-failed") reject(new Error("encoder error: the mock export failed"));
        else resolve();
      }
    };
    const timer = setInterval(tick, 16);
    job.stop = () => {
      clearInterval(timer);
      job.stop = null;
      reject(new Error("cancelled"));
    };
    tick();
    return promise;
  }

  /** `no-smooth`: the Smooth helper files are missing. */
  async smoothAvailable(): Promise<boolean> {
    return this.scenario !== "no-smooth";
  }

  async subtitleModel(): Promise<ModelState> {
    return structuredClone(this.model);
  }

  private setModel(model: ModelState) {
    this.model = model;
    this.emit({ type: "subtitle_model", model: structuredClone(model) });
  }

  /** `Download` and `Retry`: the mock download takes `modelDownloadMs`, with an event for each whole percent. */
  async downloadSubtitleModel(): Promise<ModelState> {
    if (this.model.state === "ready" || this.model.state === "downloading") return structuredClone(this.model);
    const total = MODEL_DOWNLOAD_BYTES;
    const started = performance.now();
    let sent = 0;
    this.setModel({ state: "downloading", done_bytes: 0, total_bytes: total });
    const timer = setInterval(() => {
      const part = Math.min((performance.now() - started) / this.modelDownloadMs, 1);
      if (part >= 1) {
        clearInterval(timer);
        this.stopModelDownload = null;
        this.setModel(MODEL_READY);
        void this.runJobs();
      } else if (Math.floor(part * 100) > sent) {
        sent = Math.floor(part * 100);
        this.setModel({ state: "downloading", done_bytes: Math.round(total * part), total_bytes: total });
      }
    }, 16);
    this.stopModelDownload = () => clearInterval(timer);
    return structuredClone(this.model);
  }

  async cancelSubtitleModelDownload(): Promise<void> {
    if (this.model.state !== "downloading") return;
    this.stopModelDownload?.();
    this.stopModelDownload = null;
    this.setModel(NO_MODEL);
  }

  /** `Remove`: the model goes away, and `Auto subtitles` goes off (the Rust command writes the config). */
  async removeSubtitleModel(): Promise<ModelState> {
    if (this.model.state !== "ready") throw new Error("the speech model is not on the disk");
    this.removedModel = { autoWasOn: this.config.subtitles.auto, at: Date.now() };
    this.config.subtitles.auto = false;
    this.setModel(NO_MODEL);
    return structuredClone(this.model);
  }

  /** `Undo` of `Remove` within 8 s: the model and `Auto subtitles` come back. */
  async undoRemoveSubtitleModel(): Promise<ModelState> {
    const removed = this.removedModel;
    if (!removed || Date.now() - removed.at > UNDO_REMOVE_MS) throw new Error("invalid input: nothing to undo");
    this.removedModel = null;
    if (removed.autoWasOn) this.config.subtitles.auto = true;
    this.setModel(MODEL_READY);
    return structuredClone(this.model);
  }

  /**
   * `Start` (fn8_ui ExportQueue::start_subtitles): the job of the clip that waits or runs; the
   * lines of the stored transcript at once (written into the edits when the clip has no
   * subtitles); else a new job at the end of the queue.
   */
  async startSubtitles(request: SubtitlesRequest): Promise<SubtitlesStart> {
    const clip = this.find(request.clip_path);
    const pending = this.jobs.find((j) => j.info.kind !== "export" && j.info.clip_path === clip.path && (j.info.state.kind === "queued" || j.info.state.kind === "running"));
    if (pending) return { kind: "queued", id: pending.info.id };
    const transcript = this.transcripts.get(clip.path);
    if (transcript && transcript.lines.length > 0) {
      let edits = this.storedEdits(clip.path) ?? newEdits(clip.duration_ms);
      if (edits.subtitles === undefined) {
        edits = { ...edits, subtitles: transcriptSubtitles(transcript, structuredClone(this.config.ui.subtitle_style ?? DEFAULT_STYLE)) };
        this.edits.set(clip.path, edits);
      }
      return { kind: "transcript", edits: structuredClone(edits) };
    }
    const id = this.pushSubtitlesJob(clip, "subtitles");
    this.emitJobs();
    void this.runJobs();
    return { kind: "queued", id };
  }

  async clipTranscript(path: string): Promise<Transcript | null> {
    this.find(path);
    return structuredClone(this.transcripts.get(path) ?? null);
  }

  async fontFamilies(): Promise<FontFamily[]> {
    return structuredClone(MOCK_FONTS);
  }

  /** The stored edits of a clip as the engine reads them: stored edits of an earlier build get their speakers (section 22.3 rule 5). */
  private storedEdits(path: string): ClipEdits | null {
    const stored = this.edits.get(path);
    return stored ? withCompleteSpeakers(structuredClone(stored)) : null;
  }

  /** fn8_ui::speakers::edits_for_editor: the stored edits, and a speaker with no line goes away (the editor closed the clip). */
  async getClipEdits(path: string): Promise<ClipEdits | null> {
    this.find(path);
    const edits = this.storedEdits(path);
    return edits?.subtitles ? { ...edits, subtitles: pruneSpeakers(edits.subtitles) } : edits;
  }

  async setClipEdits(path: string, edits: ClipEdits | null): Promise<void> {
    const clip = this.find(path);
    if (edits === null) {
      this.edits.delete(path);
      return;
    }
    const read = withCompleteSpeakers(structuredClone(edits));
    const invalid = validateEdits(read, clip.duration_ms);
    if (invalid !== null) throw new Error(`invalid input: ${invalid}`);
    this.edits.set(path, read);
  }

  /** The stored edits that an earlier fn8 wrote, as a file holds them (a test of the first write of the speakers). */
  storeOldEdits(path: string, edits: ClipEdits) {
    this.find(path);
    this.edits.set(path, structuredClone(edits));
  }

  /** fn8_ui::speakers::edit_speakers: one change of the speakers; it stores nothing. */
  async editSpeakers(path: string, edits: ClipEdits, change: SpeakerChange): Promise<SpeakerEdit> {
    this.find(path);
    const book = mockVoiceBook(this.voices, this.transcripts.get(path) ?? null, this.config.subtitles.remember_voices !== false, (name) => {
      this.config.subtitles.own_name = name;
      const own = this.voices.find((v) => v.own);
      if (own) own.name = name;
    });
    return structuredClone(applySpeakerChange(withCompleteSpeakers(structuredClone(edits)), change, book));
  }

  async voiceModel(): Promise<ModelState> {
    return structuredClone(this.voiceModelNow);
  }

  private setVoiceModel(model: ModelState) {
    this.voiceModelNow = model;
    this.emit({ type: "voice_model", model: structuredClone(model) });
  }

  /** `Download` and `Retry` of the voice model: the mock download takes `modelDownloadMs`, with an event for each whole percent. */
  async downloadVoiceModel(): Promise<ModelState> {
    if (this.voiceModelNow.state === "ready" || this.voiceModelNow.state === "downloading") return structuredClone(this.voiceModelNow);
    const total = VOICE_MODEL_DOWNLOAD_BYTES;
    const started = performance.now();
    let sent = 0;
    this.setVoiceModel({ state: "downloading", done_bytes: 0, total_bytes: total });
    const timer = setInterval(() => {
      const part = Math.min((performance.now() - started) / this.modelDownloadMs, 1);
      if (part >= 1) {
        clearInterval(timer);
        this.stopVoiceDownload = null;
        this.setVoiceModel(VOICE_MODEL_READY);
      } else if (Math.floor(part * 100) > sent) {
        sent = Math.floor(part * 100);
        this.setVoiceModel({ state: "downloading", done_bytes: Math.round(total * part), total_bytes: total });
      }
    }, 16);
    this.stopVoiceDownload = () => clearInterval(timer);
    return structuredClone(this.voiceModelNow);
  }

  async cancelVoiceModelDownload(): Promise<void> {
    if (this.voiceModelNow.state !== "downloading") return;
    this.stopVoiceDownload?.();
    this.stopVoiceDownload = null;
    this.setVoiceModel(NO_VOICE_MODEL);
  }

  async removeVoiceModel(): Promise<ModelState> {
    if (this.voiceModelNow.state !== "ready") throw new Error("the voice model is not on the disk");
    this.removedVoiceModel = Date.now();
    this.setVoiceModel(NO_VOICE_MODEL);
    return structuredClone(this.voiceModelNow);
  }

  async undoRemoveVoiceModel(): Promise<ModelState> {
    const at = this.removedVoiceModel;
    if (at === null || Date.now() - at > UNDO_REMOVE_MS) throw new Error("invalid input: nothing to undo");
    this.removedVoiceModel = null;
    this.setVoiceModel(VOICE_MODEL_READY);
    return structuredClone(this.voiceModelNow);
  }

  /** `Split voices` (fn8_ui ExportQueue::split_voices): the job of the clip that waits or runs, or a new job of the kind `split_voices`. */
  async splitVoices(request: SubtitlesRequest): Promise<number> {
    const clip = this.find(request.clip_path);
    const pending = this.jobs.find((j) => j.info.kind !== "export" && j.info.clip_path === clip.path && (j.info.state.kind === "queued" || j.info.state.kind === "running"));
    if (pending) return pending.info.id;
    if (this.voiceModelNow.state !== "ready") throw new Error("the voice model is not on the disk");
    const tracks = voicesOf(clip);
    if (!tracks.includes("discord") && !tracks.includes("mix")) throw new Error("the clip has no Discord track and no Mix track");
    if ((this.transcripts.get(clip.path)?.lines.length ?? 0) === 0) throw new Error("invalid input: the clip has no subtitles");
    const id = this.pushSubtitlesJob(clip, "split_voices");
    this.emitJobs();
    void this.runJobs();
    return id;
  }

  /** The list `Voices`: the owner first, then A to Z. */
  async listVoices(): Promise<VoiceInfo[]> {
    return structuredClone(this.voices).sort((a, b) => Number(b.own) - Number(a.own) || a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
  }

  async removeVoice(id: string): Promise<number> {
    const gone = this.voices.filter((v) => v.id === id);
    this.voices = this.voices.filter((v) => v.id !== id);
    this.removedVoices = { at: Date.now(), voices: gone };
    return gone.length;
  }

  async removeAllVoices(): Promise<number> {
    const gone = this.voices;
    this.voices = [];
    this.removedVoices = { at: Date.now(), voices: gone };
    return gone.length;
  }

  /** `Undo` of the last `Remove` or `Remove all` of voices within 8 s: the count of voices that came back. */
  async undoRemoveVoices(): Promise<number> {
    const removed = this.removedVoices;
    this.removedVoices = null;
    if (!removed || Date.now() - removed.at > UNDO_REMOVE_MS) return 0;
    const back = removed.voices.filter((voice) => this.voices.every((v) => v.id !== voice.id));
    this.voices.push(...back);
    return removed.voices.length;
  }

  async trackLevels(path: string, track: TrackId, columns: number): Promise<LevelColumn[]> {
    const audio = await this.decodeTrack(path, track);
    return levelsOf(audio, this.find(path).duration_ms, columns);
  }

  /** The `Mix` lane of an old clip: the 3 sample tracks together. */
  async mixLevels(path: string, durationMs: number, columns: number): Promise<LevelColumn[]> {
    this.find(path);
    const parts = (["game", "discord", "mic"] as const).map((id) => mockTrackAudio(id, durationMs));
    const frames = Math.min(...parts.map((p) => p.samples.length / p.channels));
    const samples = new Float32Array(frames);
    for (const part of parts) for (let i = 0; i < frames; i += 1) samples[i] += part.samples[i * part.channels];
    return levelsOf({ sampleRate: MOCK_RATE, channels: 1, startMs: 0, gainDb: 0, samples }, durationMs, columns);
  }

  async decodeTrack(path: string, track: TrackId): Promise<TrackAudio> {
    const clip = this.find(path);
    if (!clip.tracks.some((t) => t.id === track)) throw new Error(`clip not found: ${path} has no ${track} track`);
    return mockTrackAudio(track, clip.duration_ms);
  }

  /** `updated`: the version of the package that the update installed. `update-dev`: a development build. */
  async appInfo(): Promise<AppInfo> {
    const installed = this.scenario === "updated" ? updateInfoFixture : { version: "0.1.412", sha: this.scenario === "update-dev" ? null : "fc74e60" };
    return { version: installed.version, sha: installed.sha, config_path: "%APPDATA%\\fn8\\config.toml" };
  }

  /**
   * `update`: a newer release waits on GitHub (online). The `update-*` scenarios wait
   * 800 ms. `update-none`: no update. `update-ready`: none at the first check, then one.
   * `update-slow`: as `update`, and its download stops at 39 % until Cancel.
   * `update-error`: the check fails. A check goes online on a click (`manual`) or with
   * `updates.check_online`; without it the mock offers nothing (no local package).
   */
  async checkUpdate(manual: boolean): Promise<UpdateInfo | null> {
    this.audit.updateChecks += 1;
    const online = manual || this.config.updates.check_online;
    if (online) this.audit.onlineChecks += 1;
    if (this.scenario.startsWith("update-")) {
      const { promise, resolve } = Promise.withResolvers<void>();
      setTimeout(resolve, UPDATE_CHECK_DELAY_MS);
      await promise;
    }
    if (this.scenario === "update-error") throw new Error("no internet connection (mock)");
    const offer =
      online &&
      (this.scenario === "update" || this.scenario === "update-slow" || (this.scenario === "update-ready" && this.audit.updateChecks > 1));
    return offer ? structuredClone(updateInfoFixture) : null;
  }

  /** A release on GitHub (`package` null) downloads first: progress events over 1.2 s. */
  async installUpdate(update: UpdateInfo): Promise<void> {
    if (update.package === null) await this.download();
    this.audit.updatesInstalled += 1;
  }

  private download(): Promise<void> {
    const { promise, resolve, reject } = Promise.withResolvers<void>();
    const started = performance.now();
    const stopAt = this.scenario === "update-slow" ? SLOW_DOWNLOAD_STOP : 1;
    const tick = () => {
      const part = Math.min((performance.now() - started) / DOWNLOAD_MS, stopAt);
      this.emit({ type: "update_progress", done_bytes: Math.round(DOWNLOAD_BYTES * part), total_bytes: DOWNLOAD_BYTES });
      if (part >= 1) {
        clearInterval(timer);
        this.cancelDownloadRun = null;
        resolve();
      }
    };
    const timer = setInterval(tick, 100);
    this.cancelDownloadRun = () => {
      clearInterval(timer);
      this.cancelDownloadRun = null;
      reject(new Error("cancelled"));
    };
    tick();
    return promise;
  }

  async cancelUpdate(): Promise<void> {
    this.cancelDownloadRun?.();
  }

  async takeUpdated(): Promise<string | null> {
    const version = this.updatedVersion;
    this.updatedVersion = null;
    return version;
  }

  async setFrameTheme(): Promise<void> {}

  async openConfig(): Promise<void> {
    this.audit.opened.push("config.toml");
  }

  async startRecorder(): Promise<void> {
    this.state = { ...(structuredClone(statusFixture) as Status), state: "off", game: null, game_path: null };
    this.games = new MockGames(this.config.capture.buffer_mode ?? "auto", this.config.capture.desktop, (game) => this.canArm(game));
    this.syncRecorder();
    this.emit({ type: "status", status: structuredClone(this.state) });
  }

  async playSaveSound(volume: number): Promise<void> {
    this.audit.sounds.push(volume);
  }

  async runningPrograms(): Promise<RunningProgram[]> {
    return structuredClone(programsFixture).concat([
      { exe: "Overwatch.exe", window: true },
      { exe: "Discord.exe", window: true },
    ]);
  }

  /**
   * `Run`: a run of 200 ms with the same findings, then the event `pc_check`. `pc-check-running`:
   * the run does not end. `pc-check-failed`: it fails with the text of the info bar.
   */
  async pcCheck(): Promise<PcCheck> {
    if (this.scenario === "pc-check-running") return Promise.withResolvers<PcCheck>().promise;
    const { promise: ran, resolve } = Promise.withResolvers<void>();
    setTimeout(resolve, PC_RUN_MS);
    await ran;
    if (this.scenario === "pc-check-failed") throw new Error("fn8 cannot read the list of the programs that run.");
    this.pc = { at_ms: Date.now(), findings: structuredClone(this.pc?.findings ?? mockPcCheck("default")!.findings) };
    this.emit({ type: "pc_check", check: structuredClone(this.pc) });
    return structuredClone(this.pc);
  }

  /** The last result; `null` in `pc-check-first`, where the first run after the start does not end. */
  async lastPcCheck(): Promise<PcCheck | null> {
    return structuredClone(this.pc);
  }

  /** `Open` of a finding: the mock writes the page into the audit log and opens nothing. */
  async openWindowsSettings(page: WindowsSettingsPage): Promise<void> {
    this.audit.settingsPages.push(page);
  }

  async listInputDevices(): Promise<InputDevice[]> {
    return structuredClone(inputDevicesFixture);
  }

  async watchMic(on: boolean): Promise<void> {
    this.mic.watch(on, this.config.audio.microphone);
  }

  /** The scan: the launcher games, and one game for each folder in a library of `games.folders`. */
  async scanGames(): Promise<GameScan> {
    const games = [...this.launcherGames];
    const missing: string[] = [];
    for (const library of this.config.games.folders) {
      const key = normalize(library);
      if (!(await this.checkGameFolder(library))) continue;
      if (this.missingFolders.has(key)) {
        missing.push(library);
        continue;
      }
      const root = library.replace(/[\\/]+$/, "");
      for (const name of this.folderGames[key] ?? []) {
        games.push({ id: `folder:${key}\\${name.toLowerCase()}`, name, source: "folder", folder: `${root}\\${name}` });
      }
    }
    games.sort((a, b) => (a.name.toLowerCase() < b.name.toLowerCase() ? -1 : a.name.toLowerCase() > b.name.toLowerCase() ? 1 : 0));
    return { games, missing_folders: missing };
  }

  /** The programs of the mockup, without each program that fn8 records already. */
  async gamePrograms(): Promise<GameProgram[]> {
    const scan = await this.scanGames();
    const { allow, deny, auto_arm } = this.config.games;
    return (gameProgramsFixture as GameProgram[]).filter(({ path }) => {
      if (deny.some((entry) => entryFits(entry, path))) return true;
      return !allow.some((entry) => entryFits(entry, path)) && !(auto_arm && scanGameOf(scan, path) !== null);
    });
  }

  /** The answer of the folder rule from the fixture that Rust writes; another folder can be a library. */
  async checkGameFolder(path: string): Promise<boolean> {
    const known = (gameFoldersFixture.cases as [string, boolean][]).find(([folder]) => normalize(folder) === normalize(path));
    return known?.[1] ?? true;
  }

  /** The next answers of the pickers, as the user chooses them (`null`: Cancel). For the headless checks. */
  queuePicks(folders: (string | null)[], programs: (string | null)[] = []) {
    this.folderPicks.push(...folders);
    this.programPicks.push(...programs);
  }

  /** The `thumbs` hook: the cache made the picture of the clip at `path` (fn8_ui UiEvent::ThumbReady). For the headless checks. */
  sendThumbReady(path: string) {
    this.thumbs.set(this.find(path).path, MOCK_THUMB);
    this.emit({ type: "thumb_ready", path, thumb: MOCK_THUMB });
  }

  async pickFolder(): Promise<string | null> {
    return this.folderPicks.length > 0 ? (this.folderPicks.shift() ?? null) : "D:\\Clips";
  }

  async pickProgram(): Promise<string | null> {
    return this.programPicks.length > 0 ? (this.programPicks.shift() ?? null) : "C:\\Games\\Tetris\\Tetris.exe";
  }

  onEvent(handler: (event: UiEvent) => void): () => void {
    this.handlers.add(handler);
    setTimeout(() => this.sendScenarioEvents(), 0);
    return () => this.handlers.delete(handler);
  }

  /** Every mock clip plays the same short sample video (mock-public/sample.webm). A picture of the `thumbs` hook is its own data URL. */
  mediaUrl(path: string): string {
    if (this.brokenFiles.has(path)) return BROKEN_VIDEO;
    return path.startsWith("data:") ? path : `${import.meta.env.BASE_URL}sample.webm`;
  }
}

/** Where the mock scan finds the games of each source. */
const MOCK_ROOTS: Record<Exclude<GameSource, "folder">, string> = {
  steam: "D:\\SteamLibrary\\steamapps\\common",
  epic: "C:\\Program Files\\Epic Games",
  riot: "C:\\Riot Games",
  battle_net: "C:\\Program Files (x86)",
  ubisoft: "C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\games",
  ea: "C:\\Program Files\\EA Games",
  gog: "C:\\GOG Games",
  xbox: "C:\\XboxGames",
};

/** The 39 launcher games of the mockup `settings-games-many.html` (design/v2/build.py `GAMES_MANY`). */
function manyLauncherGames(): ScanGame[] {
  const names: Record<Exclude<GameSource, "folder">, string[]> = {
    steam: [
      "Apex Legends",
      "Baldur's Gate 3",
      "Counter-Strike 2",
      "Cyberpunk 2077",
      "Dark Souls III",
      "Dead by Daylight",
      "Deep Rock Galactic",
      "Dota 2",
      "Elden Ring",
      "Hades II",
      "Helldivers 2",
      "Lethal Company",
      "Monster Hunter Wilds",
      "PUBG",
      "Rust",
      "Sea of Thieves",
      "Stardew Valley",
      "Team Fortress 2",
      "Terraria",
      "The Witcher 3",
    ],
    epic: ["Alan Wake 2", "Fall Guys", "Fortnite", "Rocket League"],
    riot: ["League of Legends", "Valorant"],
    battle_net: ["Diablo IV", "Hearthstone", "Overwatch 2", "World of Warcraft"],
    ubisoft: ["Assassin's Creed Mirage", "Rainbow Six Siege"],
    ea: ["Battlefield 2042", "It Takes Two"],
    gog: ["Disco Elysium", "Heroes of Might and Magic 3"],
    xbox: ["Forza Horizon 5", "Halo Infinite", "Minecraft"],
  };
  return (Object.entries(names) as [Exclude<GameSource, "folder">, string[]][]).flatMap(([source, list]) =>
    list.map((name) => ({ id: `${source}:${name.toLowerCase()}`, name, source, folder: `${MOCK_ROOTS[source]}\\${name}` })),
  );
}

/** The sample rate of the mock tracks. */
const MOCK_RATE = 8_000;
/** The moments of the mock clip as parts of its length (design/v2/build.py): (center, width, strength) of each fight. */
const GAME_FIGHTS = [
  [0.27, 0.06, 0.8],
  [0.5, 0.065, 0.9],
  [0.635, 0.04, 1.15],
  [0.87, 0.05, 0.45],
] as const;
/** (start, end, average level in dB) of each time that a person speaks. */
const SPEECH: Record<"discord" | "mic", [number, number, number][]> = {
  discord: [
    [0.05, 0.09, -20],
    [0.15, 0.17, -24],
    [0.3, 0.36, -17],
    [0.41, 0.435, -22],
    [0.65, 0.725, -13],
    [0.78, 0.82, -19],
    [0.92, 0.95, -22],
  ],
  mic: [
    [0.275, 0.29, -22],
    [0.625, 0.675, -11],
    [0.69, 0.71, -16],
    [0.83, 0.85, -24],
  ],
};
/** The tone of each mock track, so a test can hear which track plays. */
export const MOCK_TONE_HZ: Record<TrackId, number> = { game: 220, discord: 440, music: 660, mic: 880 };

/**
 * The sound of a mock track: the moments of the design mockups (fights in the game, speech
 * on Discord and the microphone, steady music) as a tone with noise, the same on each run.
 */
export function mockTrackAudio(id: TrackId, durationMs: number): TrackAudio {
  const channels = id === "mic" ? 1 : 2;
  const frames = Math.floor((durationMs * MOCK_RATE) / 1000);
  const samples = new Float32Array(frames * channels);
  let seed = { game: 11, discord: 23, music: 31, mic: 37 }[id];
  const random = () => {
    seed = (Math.imul(seed, 1_103_515_245) + 12_345) >>> 0;
    return seed / 4_294_967_296;
  };
  const blockFrames = MOCK_RATE / 8;
  let level = 0;
  for (let frame = 0; frame < frames; frame += 1) {
    if (frame % blockFrames === 0) {
      const at = frame / frames;
      let db: number | null;
      if (id === "game") {
        const fight = Math.max(...GAME_FIGHTS.map(([center, width, strength]) => strength * Math.exp(-(((at - center) / width) ** 2))));
        db = -40 + 23 * fight + 2 * Math.sin(frame * 0.0005) + (random() - 0.5) * 4;
      } else if (id === "music") {
        db = -30 + (random() - 0.5) * 3;
      } else {
        const speech = SPEECH[id].find(([start, end]) => at >= start && at < end);
        db = speech && random() >= 0.16 ? speech[2] - random() * 9 : null;
      }
      level = db === null ? 0 : 10 ** (db / 20);
    }
    const tone = Math.sin((2 * Math.PI * MOCK_TONE_HZ[id] * frame) / MOCK_RATE);
    const value = level * (0.8 * tone + 0.6 * (random() * 2 - 1));
    for (let c = 0; c < channels; c += 1) samples[frame * channels + c] = value;
  }
  return { sampleRate: MOCK_RATE, channels, startMs: 0, gainDb: 0, samples };
}
