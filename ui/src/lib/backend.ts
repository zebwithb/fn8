// The operations of the screens. In the Tauri app each one calls a Rust
// command (crates/fn8-ui/src/commands.rs). With `bun run dev:mock` the
// browser mock backend answers instead, so the screens open in a normal
// browser.

import { convertFileSrc, invoke } from "@tauri-apps/api/core";

import { MockBackend } from "./mock";
import type {
  ClipFilter,
  ClipMeta,
  Config,
  DeletedClip,
  ExportPrediction,
  ExportPredictionRequest,
  ExportRequest,
  HotkeyTestResult,
  Status,
  StorageUsage,
} from "./types";

/** Mirror of the Rust `Backend` trait, plus the media URL of a clip. */
export interface Backend {
  status(): Promise<Status>;
  setBuffer(on: boolean): Promise<Status>;
  saveNow(): Promise<void>;
  testHotkey(): Promise<HotkeyTestResult>;
  isFirstRun(): Promise<boolean>;
  completeFirstRun(limitBytes: number): Promise<Config>;
  listClips(filter: ClipFilter): Promise<ClipMeta[]>;
  storageUsage(): Promise<StorageUsage>;
  setFavorite(path: string, favorite: boolean): Promise<ClipMeta>;
  setTitle(path: string, title: string | null): Promise<ClipMeta>;
  renameClip(path: string, newStem: string): Promise<ClipMeta>;
  deleteClip(path: string): Promise<DeletedClip>;
  undoDelete(path: string): Promise<ClipMeta>;
  copyToClipboard(path: string): Promise<void>;
  /** Starts the OS drag-out. Call it from `dragstart`. */
  startDrag(path: string): Promise<void>;
  openFolder(path: string): Promise<void>;
  readConfig(): Promise<Config>;
  writeConfig(config: Config): Promise<Config>;
  predictExport(request: ExportPredictionRequest): Promise<ExportPrediction>;
  exportClip(request: ExportRequest): Promise<ClipMeta>;
  /** URL that a `<video>` element can play. Tauri: the asset protocol, limited to the clip folder. */
  mediaUrl(path: string): string;
  /** True for the browser mock backend. Its drag-out is the browser drag, not the OS drag. */
  readonly isMock: boolean;
}

// Tauri converts camelCase argument names to the snake_case Rust names.
const tauriBackend: Backend = {
  status: () => invoke("get_status"),
  setBuffer: (on) => invoke("set_buffer", { on }),
  saveNow: () => invoke("save_now"),
  testHotkey: () => invoke("test_hotkey"),
  isFirstRun: () => invoke("is_first_run"),
  completeFirstRun: (limitBytes) => invoke("complete_first_run", { limitBytes }),
  listClips: (filter) => invoke("list_clips", { filter }),
  storageUsage: () => invoke("get_storage_usage"),
  setFavorite: (path, favorite) => invoke("set_favorite", { path, favorite }),
  setTitle: (path, title) => invoke("set_title", { path, title }),
  renameClip: (path, newStem) => invoke("rename_clip", { path, newStem }),
  deleteClip: (path) => invoke("delete_clip", { path }),
  undoDelete: (path) => invoke("undo_delete", { path }),
  copyToClipboard: (path) => invoke("copy_to_clipboard", { path }),
  startDrag: (path) => invoke("start_drag", { path }),
  openFolder: (path) => invoke("open_folder", { path }),
  readConfig: () => invoke("read_config"),
  writeConfig: (config) => invoke("write_config", { config }),
  predictExport: (request) => invoke("predict_export", { request }),
  exportClip: (request) => invoke("export_clip", { request }),
  mediaUrl: (path) => convertFileSrc(path),
  isMock: false,
};

/** The active backend. Vite replaces the condition at build time. */
export const backend: Backend = import.meta.env.VITE_MOCK_BACKEND === "1" ? new MockBackend() : tauriBackend;
