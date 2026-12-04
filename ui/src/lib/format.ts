// Text formats of the screens. 1 MB = 1,000,000 bytes, as Discord counts.

/** Megabytes with one decimal, rounded down, so a clip under the limit never shows the limit. */
export function mb(bytes: number): string {
  return (Math.floor(bytes / 100_000) / 10).toFixed(1);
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

/** Size badge, for example "18.4 / 20 MB". `over` is true when the clip is larger than its limit. */
export function sizeBadge(bytes: number, limit: number | null): { text: string; over: boolean } {
  if (limit === null) return { text: `${mb(bytes)} MB`, over: false };
  return { text: `${mb(bytes)} / ${limitMb(limit)} MB`, over: bytes > limit };
}

/** Clip length, for example "0:30" or "1:05.5". */
export function duration(ms: number): string {
  const totalTenths = Math.round(ms / 100);
  const minutes = Math.floor(totalTenths / 600);
  const tenths = totalTenths % 600;
  const seconds = Math.floor(tenths / 10);
  const fraction = tenths % 10;
  return `${minutes}:${String(seconds).padStart(2, "0")}${fraction ? `.${fraction}` : ""}`;
}

/** Local calendar day of a time, as "YYYY-MM-DD". Groups the library. */
export function dayKey(unixMs: number): string {
  const d = new Date(unixMs);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Local time of day, as "HH:MM". */
export function timeOfDay(unixMs: number): string {
  const d = new Date(unixMs);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** File name of a Windows or POSIX path. */
export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** File name without its extension. */
export function fileStem(path: string): string {
  const name = fileName(path);
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(0, dot) : name;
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
    Space: 0x20,
    PrintScreen: 0x2c,
    Insert: 0x2d,
    Delete: 0x2e,
    ScrollLock: 0x91,
    Pause: 0x13,
  };
  return named[code] ?? null;
}
