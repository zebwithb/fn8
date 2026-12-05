// Text formats of the screens (design/spec.md section 3.6, design/v2/spec.md
// section 3.7). 1 MB = 1,000,000 bytes, as Discord counts.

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

/** Display name of a game executable: "Overwatch.exe" gives "Overwatch". */
export function gameName(exe: string): string {
  return exe.replace(/\.exe$/i, "");
}

/** Label of a Windows virtual-key code. Same table as fn8_ui::vk_to_label. */
export function vkLabel(vk: number): string {
  if (vk >= 0x70 && vk <= 0x87) return `F${vk - 0x6f}`;
  if ((vk >= 0x30 && vk <= 0x39) || (vk >= 0x41 && vk <= 0x5a)) return String.fromCharCode(vk);
  const named: Record<number, string> = {
    0x20: "Space",
    0x2c: "PrintScreen",
    0x2d: "Insert",
    0x2e: "Delete",
    0x91: "ScrollLock",
    0x13: "Pause",
  };
  return named[vk] ?? `VK 0x${vk.toString(16).toUpperCase().padStart(2, "0")}`;
}

/** True for F1 to F24: a function key, the safe kind of save key. */
export function isFunctionKey(vk: number): boolean {
  return vk >= 0x70 && vk <= 0x87;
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
