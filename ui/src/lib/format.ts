// Text formats of the screens (design/spec.md section 3.6, design/v2/spec.md
// section 3.7). 1 MB = 1,000,000 bytes, as Discord counts.

import type { ExportTarget } from "./types";

/** A key with its modifiers (Ctrl 1, Alt 2, Shift 4, Win 8), or a mouse side button (`vk` 5 or 6), as fn8_types::config::KeyChord. `vk` 0: no key. The config stores each key flat (`save_vk`, `save_mods`). */
export type KeyChord = { vk: number; mods: number };

/**
 * Megabytes with one decimal, rounded up, so a number that is not larger
 * than the limit always means "fits". 1,000 MB or more: GB with 2 decimals.
 */
export function mb(bytes: number): string {
  const tenths = Math.ceil(bytes / 100_000);
  if (tenths >= 10_000) return `${(Math.ceil(bytes / 10_000_000) / 100).toFixed(2)} GB`;
  return (tenths / 10).toFixed(1);
}

/** Whole megabytes when exact, else one decimal: 20000000 gives "20". */
export function limitMb(bytes: number): string {
  const value = bytes / 1_000_000;
  return Number.isInteger(value) ? String(value) : value.toFixed(1);
}

/** Gigabytes with one decimal. */
export function gb(bytes: number): string {
  return (bytes / 1_000_000_000).toFixed(1);
}

/** Size and limit of a size badge, for example "18.4/20 MB" or "1.24 GB/20 MB". */
export function sizeBadge(bytes: number, limit: number): { text: string; over: boolean } {
  return { text: `${mb(bytes)}/${limitMb(limit)} MB`, over: bytes > limit };
}

/** The size badge of a clip with no limit (`limit_bytes` null): "212.0 MB", or "~88.0 MB" for an estimate. */
export function plainSize(bytes: number, estimate = false): string {
  return `${estimate ? "~" : ""}${mb(bytes)} MB`;
}

/** Megabits per second with 2 decimals: 4940000 gives "4.94". */
export function mbps(bps: number): string {
  return (bps / 1_000_000).toFixed(2);
}

/**
 * The target of a job in the queue (design/v2/spec.md sections 15.8 and 16.10): `Source`, `Fit 20 MB`,
 * `100 MB`, `20 Mbps`, `Quality 80`, or `Quick cut` for the copy with no encode.
 */
export function targetText(target: ExportTarget, keyframeCopy = false): string {
  if (keyframeCopy) return "Quick cut";
  switch (target.kind) {
    case "original":
      return "Source";
    case "fit_20mb":
      return "Fit 20 MB";
    case "fit_50mb":
      return "Fit 50 MB";
    case "custom":
      return `${limitMb(target.limit_bytes)} MB`;
    case "bitrate":
      return `${limitMb(target.video_bitrate)} Mbps`;
    case "quality":
      return `Quality ${target.quality}`;
  }
}

/** The download of an update, for example "12.4/31.8 MB". */
export function downloadText(done: number, total: number): string {
  return `${mb(Math.min(done, total))}/${mb(total)} MB`;
}

/** Storage in the sidebar: "3.2/50 GB", or "3.2 GB" with no cap. */
export function storageText(used: number, cap: number | null): string {
  return cap === null ? `${gb(used)} GB` : `${gb(used)}/${limitMb(cap / 1000)} GB`;
}

/** Clip length, for example "0:30" or "1:00". */
export function duration(ms: number): string {
  const total = Math.round(ms / 1000);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

/** Time in the editor, with tenths: "0:23.4", "1:00.0". */
export function clock(ms: number): string {
  const tenths = Math.max(0, Math.round(ms / 100));
  const minutes = Math.floor(tenths / 600);
  const seconds = (tenths % 600) / 10;
  return `${minutes}:${seconds.toFixed(1).padStart(4, "0")}`;
}

/** Seconds with one decimal: "34.0 s". */
export function seconds(ms: number): string {
  return `${(ms / 1000).toFixed(1)} s`;
}

/** Clip length: "30 s", "90 s", or whole minutes from 2 min on ("2 min", "5 min"). */
export function clipLength(secs: number): string {
  return secs >= 120 && secs % 60 === 0 ? `${secs / 60} min` : `${secs} s`;
}

/** Local calendar day of a time, as "YYYY-MM-DD". Groups the library. */
export function dayKey(unixMs: number): string {
  const d = new Date(unixMs);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** "Wed 2 Dec", with the year for an older year. */
export function dateText(unixMs: number, nowMs: number = Date.now()): string {
  const d = new Date(unixMs);
  const year = d.getFullYear() === new Date(nowMs).getFullYear() ? "" : ` ${d.getFullYear()}`;
  return `${WEEKDAYS[d.getDay()]} ${d.getDate()} ${MONTHS[d.getMonth()]}${year}`;
}

/** Day header label: "Today", "Yesterday" or the date. The CSS writes it in uppercase. */
export function dayLabel(unixMs: number, nowMs: number = Date.now()): string {
  const key = dayKey(unixMs);
  if (key === dayKey(nowMs)) return "Today";
  const yesterday = new Date(nowMs);
  yesterday.setDate(yesterday.getDate() - 1);
  if (key === dayKey(yesterday.getTime())) return "Yesterday";
  return dateText(unixMs, nowMs);
}

/** Local time of day, as "HH:MM". */
export function timeOfDay(unixMs: number): string {
  const d = new Date(unixMs);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** Picture size and frame rate: "1600 x 900 · 60 fps". */
export function format(width: number, height: number, fps: number): string {
  return `${width} x ${height} · ${fps} fps`;
}

/** File name of a Windows or POSIX path. */
export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** Folder of a Windows or POSIX path. */
export function folderOf(path: string): string {
  const slash = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return slash > 0 ? path.slice(0, slash) : path;
}

/** File name without its extension. */
export function fileStem(path: string): string {
  const name = fileName(path);
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(0, dot) : name;
}

/** Windows virtual-key codes of the mouse side buttons (`VK_XBUTTON1`, `VK_XBUTTON2`). */
export const VK_XBUTTON1 = 0x05;
export const VK_XBUTTON2 = 0x06;
/** The modifier bits of a key chord (fn8_types::config::MOD_*). */
export const MOD_CTRL = 1;
export const MOD_ALT = 2;
export const MOD_SHIFT = 4;
export const MOD_WIN = 8;

/** Label of a Windows virtual-key code. Same table as fn8_types::config::key_label. */
export function vkLabel(vk: number): string {
  if (vk >= 0x70 && vk <= 0x87) return `F${vk - 0x6f}`;
  if ((vk >= 0x30 && vk <= 0x39) || (vk >= 0x41 && vk <= 0x5a)) return String.fromCharCode(vk);
  const named: Record<number, string> = {
    [VK_XBUTTON1]: "Mouse 4",
    [VK_XBUTTON2]: "Mouse 5",
    0x20: "Space",
    0x2c: "PrintScreen",
    0x2d: "Insert",
    0x2e: "Delete",
    0x91: "ScrollLock",
    0x13: "Pause",
  };
  return named[vk] ?? `VK 0x${vk.toString(16).toUpperCase().padStart(2, "0")}`;
}

/** The names of the modifier bits of `mods`, in the order of fn8_types::config::KeyChord::label. */
function modNames(mods: number): string[] {
  const names: [number, string][] = [
    [MOD_CTRL, "Ctrl"],
    [MOD_ALT, "Alt"],
    [MOD_SHIFT, "Shift"],
    [MOD_WIN, "Win"],
  ];
  return names.filter(([bit]) => (mods & bit) !== 0).map(([, name]) => name);
}

/** Label of a key chord: "F8", "Ctrl+F8", "Mouse 4". Same as fn8_types::config::KeyChord::label. */
export function chordLabel(vk: number, mods: number): string {
  return [...modNames(mods), vkLabel(vk)].join("+");
}

/** The modifiers that are down in a keyboard or mouse event, as `MOD_*` bits. */
export function eventMods(event: { ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean }): number {
  return (event.ctrlKey ? MOD_CTRL : 0) | (event.altKey ? MOD_ALT : 0) | (event.shiftKey ? MOD_SHIFT : 0) | (event.metaKey ? MOD_WIN : 0);
}

/** The modifiers so far while the user holds them, for example "Ctrl+Shift+…". Empty with none. */
export function heldModsLabel(mods: number): string {
  const names = modNames(mods);
  return names.length === 0 ? "" : `${names.join("+")}+…`;
}

/** True for the `KeyboardEvent.code` of Ctrl, Alt, Shift or Win: a modifier, never the main key. */
export function isModifierCode(code: string): boolean {
  return /^(Control|Alt|Shift|Meta|OS)(Left|Right)$/.test(code);
}

/** The virtual-key code of a mouse side button (`MouseEvent.button` 3 or 4), else `null`. */
export function mouseButtonToVk(button: number): number | null {
  return button === 3 ? VK_XBUTTON1 : button === 4 ? VK_XBUTTON2 : null;
}

/** True for F1 to F24: a function key, the safe kind of save key. */
export function isFunctionKey(vk: number): boolean {
  return vk >= 0x70 && vk <= 0x87;
}

/** The keys of fn8 that a key recorder of Settings sets: the save key, the long key, the push-to-talk key (WP-MD5) and the mark key (WP-MD6). */
export type KeyRole = "save" | "long" | "talk" | "bookmark";

/** The key rows in the order of the recorder: when 2 keys match one press, the earlier wins (fn8_input::ChordMatcher). */
export const KEY_ROLES: readonly KeyRole[] = ["save", "long", "talk", "bookmark"];

/**
 * The key of fn8 that `chord` for `role` clashes with, or `null` (the info bar `Same key` of Settings). The save key, the
 * long key and the mark key clash on the same chord. The push-to-talk key clashes on the same main key, whatever the
 * modifiers: the recorder ignores a push-to-talk key on the main key of another key (fn8_input::HotkeyKeys::talk_key). A
 * key with `vk` 0 is not set and clashes with nothing.
 */
export function keyClash(role: KeyRole, chord: KeyChord, keys: Record<KeyRole, KeyChord>): KeyRole | null {
  return (
    KEY_ROLES.find((other) => {
      const key = keys[other];
      if (other === role || key.vk === 0 || key.vk !== chord.vk) return false;
      return role === "talk" || other === "talk" || key.mods === chord.mods;
    }) ?? null
  );
}

/** Windows virtual-key code of a `KeyboardEvent.code`, or `null` for keys the save key cannot use. */
export function codeToVk(code: string): number | null {
  let m = /^F(\d{1,2})$/.exec(code);
  if (m) {
    const n = Number(m[1]);
    return n >= 1 && n <= 24 ? 0x6f + n : null;
  }
  m = /^Key([A-Z])$/.exec(code);
  if (m) return m[1].charCodeAt(0);
  m = /^Digit(\d)$/.exec(code);
  if (m) return m[1].charCodeAt(0);
  const named: Record<string, number> = {
    PrintScreen: 0x2c,
    Insert: 0x2d,
    Delete: 0x2e,
    ScrollLock: 0x91,
    Pause: 0x13,
  };
  return named[code] ?? null;
}

/** The key name of a `KeyboardEvent.code` for the "Key not permitted" info bar. */
export function reservedKeyName(code: string): string | null {
  const names: Record<string, string> = { Escape: "Esc", Enter: "Enter", NumpadEnter: "Enter", Space: "Space", Tab: "Tab" };
  return names[code] ?? null;
}

/** The most lines of update notes in the tooltip of `Update ready`. */
export const NOTE_LINES = 5;

/** The notes of an update as 5 lines or fewer: 4 notes and "+N more" when there are more. */
export function noteLines(notes: string[]): string[] {
  if (notes.length === 0) return ["No notes"];
  if (notes.length <= NOTE_LINES) return notes;
  return [...notes.slice(0, NOTE_LINES - 1), `+${notes.length - (NOTE_LINES - 1)} more`];
}

/** "0.1.412 · fc74e60", or only the version for a development build. */
export function versionText(version: string, sha: string | null): string {
  return sha ? `${version} · ${sha}` : version;
}

/** The text of fn8_ui::BackendError::CopyNeedsReencode (the contract fixture export_errors.json has it). */
export const COPY_NEEDS_REENCODE = "Save copy keeps only cuts; speed, crop, text, volume, mute and Smooth need Export";

/** The info bar of a failed export (design/v2/spec.md section 10.5): a title, a 1-sentence tooltip, and whether Retry can help. */
export interface ExportFailure {
  title: string;
  tip: string;
  retry: boolean;
}

/** The info bar for the error text of an export (the texts of fn8_ui::BackendError). */
export function exportFailure(text: string): ExportFailure {
  if (text === COPY_NEEDS_REENCODE) {
    return { title: "Needs Save", tip: "Speed, crop, text, volume and Smooth need Save, because Quick cut does not encode the video.", retry: false };
  }
  if (text.startsWith("Smooth is not available")) {
    return { title: "Smooth missing", tip: "The Smooth helper files are missing, so turn Smooth off for this export.", retry: false };
  }
  if (text.startsWith("Smooth failed")) {
    return { title: "Smooth failed", tip: "The Smooth helper stopped with an error, and the original clip did not change.", retry: true };
  }
  if (text.startsWith("text item cannot be drawn")) {
    return { title: "Text failed", tip: "fn8 cannot draw the text, because the font Cascadia Mono is missing.", retry: true };
  }
  if (text.startsWith("disk full")) {
    return { title: "Disk full", tip: "The disk has no room for this export, so free some space and retry.", retry: true };
  }
  return { title: "Export failed", tip: "The encoder returned an error, and the original clip did not change.", retry: true };
}

/** An export time for the panel: "~40 s" below 1 minute, else "~3 min". */
export function approxTime(ms: number): string {
  const secondsLeft = Math.max(Math.ceil(ms / 1000), 1);
  return secondsLeft < 60 ? `~${secondsLeft} s` : `~${Math.round(secondsLeft / 60)} min`;
}
