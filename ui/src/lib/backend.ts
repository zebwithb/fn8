// The operations of the screens. In the Tauri app each one calls a Rust
// command (crates/fn8-ui/src/commands.rs). With `bun run dev:mock` the
// browser mock backend answers instead, so the screens open in a normal
// browser.

import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { parseTrackAudio } from "./audio";
import { MockBackend } from "./mock";
import type {
  AppInfo,
  ClipCopy,
  ClipEdits,
  ClipFilter,
  ClipMeta,
  Config,
  DeletedClip,
  ExportPrediction,
  ExportPredictionRequest,
  ExportRequest,
  ExportTarget,
  FontFamily,
  GameProgram,
  GameScan,
  GpuInfo,
  HighlightGame,
  HighlightsUsage,
  HotkeyTestResult,
  InputDevice,
  LevelColumn,
  LogExport,
  ModelState,
  PcCheck,
  QueuedExport,
  RunningProgram,
  Status,
  BufferMode,
  StorageUsage,
  SpeakerChange,
  SpeakerEdit,
  SubtitlesRequest,
  SubtitlesStart,
  TestKey,
  TrackAudio,
  TrackId,
  Transcript,
  VoiceInfo,
  UiEvent,
  UpdateInfo,
  WindowsSettingsPage,
} from "./types";

/**
 * Coalesces identical `listClips` calls issued within the same microtask (for example,
 * `Promise.all` asking for both filtered and unfiltered lists when no filter is active).
 * Any call after an `await` runs in a later microtask and always queries fresh data.
 */
export function coalesceListClips(fetchClips: (filter: ClipFilter) => Promise<ClipMeta[]>): (filter: ClipFilter) => Promise<ClipMeta[]> {
  const inTick = new Map<string, Promise<ClipMeta[]>>();
  return (filter: ClipFilter) => {
    const key = JSON.stringify([filter.game ?? null, filter.favorites_only, filter.query ?? null, filter.sort, filter.list ?? null]);
    const existing = inTick.get(key);
    if (existing) return existing.then((clips) => clips.slice());
    const pending = fetchClips(filter);
    inTick.set(key, pending);
    queueMicrotask(() => inTick.delete(key));
    return pending;
  };
}

/** Mirror of the Rust `Backend` trait and the Windows commands, plus the media URL of a clip. */
export interface Backend {
  /** `null`: the recorder is not running. */
  status(): Promise<Status | null>;
  /** Selects `Off`, `Auto` or `On` (`Request::SetBufferMode`): the 3 cells of the top bar and `Retry` of `No video`. */
  setBufferMode(mode: BufferMode): Promise<Status>;
  saveNow(): Promise<void>;
  /** The key test of `key` (default: the save key): the save key, the long key, the push-to-talk key or the mark key. The recorder takes the next press of that key and does not save or mark. */
  testHotkey(key?: TestKey): Promise<HotkeyTestResult>;
  isFirstRun(): Promise<boolean>;
  completeFirstRun(limitBytes: number): Promise<Config>;
  listClips(filter: ClipFilter): Promise<ClipMeta[]>;
  /** One clip card by its path, or `null` when it is not in the library. */
  getClip(path: string): Promise<ClipMeta | null>;
  storageUsage(): Promise<StorageUsage>;
  setFavorite(path: string, favorite: boolean): Promise<ClipMeta>;
  setTitle(path: string, title: string | null): Promise<ClipMeta>;
  renameClip(path: string, newStem: string): Promise<ClipMeta>;
  deleteClip(path: string): Promise<DeletedClip>;
  undoDelete(path: string): Promise<ClipMeta>;
  /** Each clip goes as its current version: the edited version when it exists. */
  copyToClipboard(paths: string[]): Promise<void>;
  /**
   * `Copy` of the editor (Ctrl+C): the clip as the editor shows it, at once, or a Save of its new
   * edits with a copy (the job ID). `target`: the target that the editor shows, for that Save;
   * without it, the target of the last export.
   */
  copyClip(path: string, target?: ExportTarget): Promise<ClipCopy>;
  /** `Original`: the Save jobs of the clip stop, the edited version goes to the Recycle Bin, the clipboard follows the clip; the edits stay. */
  revertToOriginal(path: string): Promise<ClipMeta>;
  /** Starts the OS drag-out. Call it from `dragstart`. */
  startDrag(paths: string[]): Promise<void>;
  openFolder(path: string): Promise<void>;
  /** The cap meter and `Expires next` of the list `Highlights`. */
  highlightsUsage(): Promise<HighlightsUsage>;
  /** `Keep` (K): the clip moves to the list `Clips`. The card at its new path. Works while the editor holds the clip. */
  keepClip(path: string): Promise<ClipMeta>;
  /** `Undo` of `Keep`: the clip goes back into the list `Highlights`. The card at its new path. */
  unkeepClip(path: string): Promise<ClipMeta>;
  /** The user selected a clip: no newer clip replaces it. Rejects with `clip not found` when the recorder deleted it. */
  touchClip(path: string): Promise<void>;
  /** The editor opens a clip: touch it, then hold its file ("In use") until `releaseClip`. Call it before the video loads. */
  holdClip(path: string): Promise<void>;
  releaseClip(path: string): Promise<void>;
  /** The games with a detector and their kinds: the rows of Settings > Highlights follow them. */
  highlightGames(): Promise<HighlightGame[]>;
  readConfig(): Promise<Config>;
  writeConfig(config: Config): Promise<Config>;
  predictExport(request: ExportPredictionRequest): Promise<ExportPrediction>;
  /** Adds an export to the export queue and returns its job ID at once. A request that fails its check rejects. */
  queueExport(request: ExportRequest): Promise<number>;
  /** The jobs of the export queue, oldest first. Each change also sends the event `exports`. */
  exportJobs(): Promise<QueuedExport[]>;
  /** A queued job never runs. A running job stops within 1 s, and the next job starts. */
  cancelExportJob(id: number): Promise<void>;
  /** Removes the finished jobs. The running and the queued jobs stay. */
  clearFinishedExports(): Promise<void>;
  /** `Retry`: a failed or cancelled job joins the end of the queue again with its first request and settings. Returns the new job ID. */
  retryExportJob(id: number): Promise<number>;
  /** `Run now`: the jobs that wait now start in their turn, also while a game records with `Wait for game` on. */
  runExportsNow(): Promise<void>;
  /** The graphics cards of the PC with their encoders, for the row `GPU`. Opens no encoder. */
  listGpus(): Promise<GpuInfo[]>;
  /** True when the Smooth export can run: its helper files are present. */
  smoothAvailable(): Promise<boolean>;
  /** The speech model of the subtitles: none, downloading, failed or ready. Each change also sends the event `subtitle_model`. */
  subtitleModel(): Promise<ModelState>;
  /** `Download` and `Retry` (section 18.10): 1 download at a time; a `.part` file continues after a network error. */
  downloadSubtitleModel(): Promise<ModelState>;
  /** `Cancel` of the download: the `.part` files go away. */
  cancelSubtitleModelDownload(): Promise<void>;
  /** `Remove` (Settings > Subtitles): the model goes away, its files after 8 s, and `Auto subtitles` goes off. */
  removeSubtitleModel(): Promise<ModelState>;
  /** `Undo` of `Remove` within 8 s: the model is ready again, and `Auto subtitles` comes back. */
  undoRemoveSubtitleModel(): Promise<ModelState>;
  /** `Start` (U): the lines of the stored transcript at once, or a subtitles job of the queue. Errors: no model, no voice track. */
  startSubtitles(request: SubtitlesRequest): Promise<SubtitlesStart>;
  /** The transcript of a clip, kept outside its edits; `null` when no subtitles job ended for it. */
  clipTranscript(path: string): Promise<Transcript | null>;
  /** The font families of Windows, A to Z, for the select `Font`. */
  fontFamilies(): Promise<FontFamily[]>;
  /** The voice model of the voice split (WP-SB4): none, downloading, failed or ready. Each change also sends the event `voice_model`. */
  voiceModel(): Promise<ModelState>;
  /** `Download` and `Retry` of the voice model. */
  downloadVoiceModel(): Promise<ModelState>;
  /** `Cancel` of the voice model download. */
  cancelVoiceModelDownload(): Promise<void>;
  /** `Remove` of the voice model (Settings > Subtitles): it goes away, its files after 8 s. */
  removeVoiceModel(): Promise<ModelState>;
  /** `Undo` of `Remove` of the voice model within 8 s. */
  undoRemoveVoiceModel(): Promise<ModelState>;
  /** `Split voices`: the voice split of the clip again, as a job of the queue (kind `split_voices`). Returns the job ID. */
  splitVoices(request: SubtitlesRequest): Promise<number>;
  /** One change of the speakers: the new edits and the line to select. It stores nothing: the editor stores the edits as 1 step of `Undo`. */
  editSpeakers(path: string, edits: ClipEdits, change: SpeakerChange): Promise<SpeakerEdit>;
  /** The list `Voices`: the owner first, then A to Z. No voice prints. */
  listVoices(): Promise<VoiceInfo[]>;
  /** The cross of a voice: the voice and its prints go away; `undoRemoveVoices` within 8 s. Returns the count. */
  removeVoice(id: string): Promise<number>;
  /** `Remove all` of the list `Voices`, also the voice of the owner. Returns the count. */
  removeAllVoices(): Promise<number>;
  /** `Undo` of the last `Remove` or `Remove all` of voices within 8 s. Returns the count of voices that came back. */
  undoRemoveVoices(): Promise<number>;
  /** The stored edits of a clip, or `null` (design/v2/spec.md section 6.8 rule 1). */
  getClipEdits(path: string): Promise<ClipEdits | null>;
  /** Store the edits of a clip; `null` removes them. */
  setClipEdits(path: string, edits: ClipEdits | null): Promise<void>;
  /** The waveform of one track in `columns` columns, with the gain of this track in the saved mix (the gain of the mix, and with `Balance` also the gain of the track). */
  trackLevels(path: string, track: TrackId, columns: number): Promise<LevelColumn[]>;
  /** The waveform of the sound of the clip file itself: the `Mix` lane of an old clip. */
  mixLevels(path: string, durationMs: number, columns: number): Promise<LevelColumn[]>;
  /** The decoded sound of one track, for the player. */
  decodeTrack(path: string, track: TrackId): Promise<TrackAudio>;
  appInfo(): Promise<AppInfo>;
  /**
   * A newer version, or `null`: a package in the local update or download folder, and the
   * release on GitHub when the check goes online. `manual`: a click on Check (always online);
   * else the start or the hourly check (online only with `updates.check_online` and no game).
   */
  checkUpdate(manual: boolean): Promise<UpdateInfo | null>;
  /**
   * Installs `update`: a release on GitHub (`package` null) downloads first, with the event
   * `update_progress`. Then fn8-update.exe runs and the Tauri app exits.
   */
  installUpdate(update: UpdateInfo): Promise<void>;
  /** Stops the download of `installUpdate`; it then rejects and nothing changes. */
  cancelUpdate(): Promise<void>;
  /** The version that the update just installed, once. `null` after the first call. */
  takeUpdated(): Promise<string | null>;
  /** Square window corners and the title bar color of the theme. */
  setFrameTheme(dark: boolean): Promise<void>;
  openConfig(): Promise<void>;
  /** The log folder of fn8 (`FN8_LOG_DIR` or `%LOCALAPPDATA%\fn8\logs`), with the real user name. Rejects when it is not known. */
  logFolder(): Promise<string>;
  /** File Explorer shows the log folder; the command makes it first when it is missing. */
  openLogFolder(): Promise<void>;
  /**
   * `Export` of the row `Logs`: one zip in Downloads, also on the clipboard as a file. Rejects with a
   * `LogExportError` (`kind`): a failed export leaves no zip and does not change the clipboard.
   */
  exportLogs(): Promise<LogExport>;
  startRecorder(): Promise<void>;
  playSaveSound(volume: number): Promise<void>;
  /** The programs that run now, for the warning `F8 clash`. */
  runningPrograms(): Promise<RunningProgram[]>;
  /** `Run` of Settings > `PC check`: runs the check (2 s or less), keeps it, sends the event `pc_check` and returns it. */
  pcCheck(): Promise<PcCheck>;
  /** The result of the last run of the PC check, or `null` before the first run ends. */
  lastPcCheck(): Promise<PcCheck | null>;
  /** `Open` of a finding: one fixed page of the Windows settings. */
  openWindowsSettings(page: WindowsSettingsPage): Promise<void>;
  /** The scan for the index of Settings > Games, with the settings of the config file. */
  scanGames(): Promise<GameScan>;
  /** The items of the menu `Add game`: programs with a window that fn8 does not record. */
  gamePrograms(): Promise<GameProgram[]>;
  /** True if the folder can be an entry of `games.folders` (fn8_games::can_be_library). */
  checkGameFolder(path: string): Promise<boolean>;
  /** The active microphones. Opens no microphone. */
  listInputDevices(): Promise<InputDevice[]>;
  /**
   * The mic meter of Settings > Audio (WP-U15, way 2). `true`: the app reads the microphone of the
   * config and sends the event `mic_level` 10 times each second. The page asks every 5 s; the stream
   * closes 15 s after the last ask. `false`: the stream closes at once. Opens no stream while
   * `Microphone` is off or the window is hidden or minimized.
   */
  watchMic(on: boolean): Promise<void>;
  /** `null`: the user cancelled. */
  pickFolder(start: string | null): Promise<string | null>;
  /** The full path of the chosen program. `null`: the user cancelled. */
  pickProgram(): Promise<string | null>;
  /** Calls `handler` for each recorder event. Returns the function that stops it. */
  onEvent(handler: (event: UiEvent) => void): () => void;
  /** URL that a `<video>` element can play. Tauri: the asset protocol, limited to the clip folder. */
  mediaUrl(path: string): string;
  /** True for the browser mock backend. Its drag-out is the browser drag, not the OS drag. */
  readonly isMock: boolean;
}

const tauriListClips = coalesceListClips((filter) => invoke("list_clips", { filter }));

// Tauri converts camelCase argument names to the snake_case Rust names.
const tauriBackend: Backend = {
  status: () => invoke("get_status"),
  setBufferMode: (mode) => invoke("set_buffer_mode", { mode }),
  saveNow: () => invoke("save_now"),
  testHotkey: (key = "save") => invoke("test_hotkey", { key }),
  isFirstRun: () => invoke("is_first_run"),
  completeFirstRun: (limitBytes) => invoke("complete_first_run", { limitBytes }),
  listClips: (filter) => tauriListClips(filter),
  getClip: (path) => invoke("get_clip", { path }),
  storageUsage: () => invoke("get_storage_usage"),
  setFavorite: (path, favorite) => invoke("set_favorite", { path, favorite }),
  setTitle: (path, title) => invoke("set_title", { path, title }),
  renameClip: (path, newStem) => invoke("rename_clip", { path, newStem }),
  deleteClip: (path) => invoke("delete_clip", { path }),
  undoDelete: (path) => invoke("undo_delete", { path }),
  copyToClipboard: (paths) => invoke("copy_to_clipboard", { paths }),
  copyClip: (path, target) => invoke("copy_clip", { path, target: target ?? null }),
  revertToOriginal: (path) => invoke("revert_to_original", { path }),
  startDrag: (paths) => invoke("start_drag", { paths }),
  openFolder: (path) => invoke("open_folder", { path }),
  highlightsUsage: () => invoke("highlights_usage"),
  keepClip: (path) => invoke("keep_clip", { path }),
  unkeepClip: (path) => invoke("unkeep_clip", { path }),
  touchClip: (path) => invoke("touch_clip", { path }),
  holdClip: (path) => invoke("hold_clip", { path }),
  releaseClip: (path) => invoke("release_clip", { path }),
  highlightGames: () => invoke("highlight_games"),
  readConfig: () => invoke("read_config"),
  writeConfig: (config) => invoke("write_config", { config }),
  predictExport: (request) => invoke("predict_export", { request }),
  queueExport: (request) => invoke("queue_export", { request }),
  exportJobs: () => invoke("export_jobs"),
  cancelExportJob: (id) => invoke("cancel_export_job", { id }),
  clearFinishedExports: () => invoke("clear_finished_exports"),
  retryExportJob: (id) => invoke("retry_export_job", { id }),
  runExportsNow: () => invoke("run_exports_now"),
  listGpus: () => invoke("list_gpus"),
  smoothAvailable: () => invoke("smooth_available"),
  subtitleModel: () => invoke("subtitle_model"),
  downloadSubtitleModel: () => invoke("download_subtitle_model"),
  cancelSubtitleModelDownload: () => invoke("cancel_subtitle_model_download"),
  removeSubtitleModel: () => invoke("remove_subtitle_model"),
  undoRemoveSubtitleModel: () => invoke("undo_remove_subtitle_model"),
  startSubtitles: (request) => invoke("start_subtitles", { request }),
  clipTranscript: (path) => invoke("clip_transcript", { path }),
  fontFamilies: () => invoke("font_families"),
  voiceModel: () => invoke("voice_model"),
  downloadVoiceModel: () => invoke("download_voice_model"),
  cancelVoiceModelDownload: () => invoke("cancel_voice_model_download"),
  removeVoiceModel: () => invoke("remove_voice_model"),
  undoRemoveVoiceModel: () => invoke("undo_remove_voice_model"),
  splitVoices: (request) => invoke("split_voices", { request }),
  editSpeakers: (path, edits, change) => invoke("edit_speakers", { path, edits, change }),
  listVoices: () => invoke("list_voices"),
  removeVoice: (id) => invoke("remove_voice", { id }),
  removeAllVoices: () => invoke("remove_all_voices"),
  undoRemoveVoices: () => invoke("undo_remove_voices"),
  getClipEdits: (path) => invoke("get_clip_edits", { path }),
  setClipEdits: (path, edits) => invoke("set_clip_edits", { path, edits }),
  trackLevels: (path, track, columns) => invoke("track_levels", { path, track, columns }),
  mixLevels: (path, _durationMs, columns) => invoke("mix_levels", { path, columns }),
  decodeTrack: async (path, track) => parseTrackAudio(await invoke<ArrayBuffer>("decode_track", { path, track })),
  appInfo: () => invoke("app_info"),
  checkUpdate: (manual) => invoke("check_update", { manual }),
  installUpdate: (update) => invoke("install_update", { online: update.package === null }),
  cancelUpdate: () => invoke("cancel_update"),
  takeUpdated: () => invoke("take_updated"),
  setFrameTheme: (dark) => invoke("set_frame_theme", { dark }),
  openConfig: () => invoke("open_config"),
  logFolder: () => invoke("log_folder"),
  openLogFolder: () => invoke("open_log_folder"),
  exportLogs: () => invoke("export_logs"),
  startRecorder: () => invoke("start_recorder"),
  playSaveSound: (volume) => invoke("play_save_sound", { volume }),
  runningPrograms: () => invoke("running_programs"),
  pcCheck: () => invoke("pc_check"),
  lastPcCheck: () => invoke("last_pc_check"),
  openWindowsSettings: (page) => invoke("open_windows_settings", { page }),
  scanGames: () => invoke("scan_games"),
  gamePrograms: () => invoke("game_programs"),
  checkGameFolder: (path) => invoke("check_game_folder", { path }),
  listInputDevices: () => invoke("list_input_devices"),
  watchMic: (on) => invoke("watch_mic", { on }),
  pickFolder: (start) => invoke("pick_folder", { start }),
  pickProgram: () => invoke("pick_program"),
  onEvent(handler) {
    const stop = listen<UiEvent>("fn8://event", (event) => handler(event.payload));
    return () => void stop.then((unlisten) => unlisten());
  },
  mediaUrl: (path) => convertFileSrc(path),
  isMock: false,
};

declare global {
  interface Window {
    /** The browser mock backend (mock mode only): the headless checks give it the answers of the pickers. */
    fn8Mock?: MockBackend;
  }
}

/** The active backend. Vite replaces the condition at build time. */
export const backend: Backend =
  import.meta.env.VITE_MOCK_BACKEND === "1" ? mockFromAddress() : tauriBackend;

/** The mock backend with the scenario and the theme of the address: `?mock=empty&theme=light`. */
function mockFromAddress(): MockBackend {
  const params = new URLSearchParams(location.search);
  const mock = new MockBackend(params.get("mock"), params.get("theme"));
  window.fn8Mock = mock;
  return mock;
}
