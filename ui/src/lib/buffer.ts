// The recorder status and the 3 cells `Off`, `Auto`, `On` of the top bar, and the row Now of
// Settings > Games (design/v2/spec.md sections 17 and 21). The app computes each state from the
// `Status` of the recorder and the config: it keeps no state of its own. The selected cell is
// `Status.buffer_mode`, the same value as the bullet of the tray menu (section 21.9).

import { clipEncode } from "./budget";
import { clipLength, limitMb } from "./format";
import type { IconName } from "./icons";
import type { BufferMode, Config, Status } from "./types";

/** The state of the status (`data-state`, spec section 17.3). */
export type BufferState = "off" | "auto" | "buffering" | "saving" | "error";
/** What the buffer records (`data-source`). */
export type Source = "game" | "desktop";
/** The health of the buffer (`data-health`, spec section 21.7): no video, fn8 restarts; or the restart did not help. */
export type Health = "restarting" | "stalled";

/** What the top bar shows for one status. */
export interface BufferView {
  /** `null`: the recorder does not run (no pipe). The status then has no `data-state`. */
  state: BufferState | null;
  /** Only while the buffer records. */
  source: Source | null;
  health: Health | null;
  /** The selected cell: `Status.buffer_mode`. `null`: no recorder, no cell is selected and the cells are disabled. */
  mode: BufferMode | null;
  /** The symbol of the status. `null`: the waiting mark (`Restarting`). */
  icon: IconName | null;
  /** The tag `Desktop` shows before the text. */
  desktopTag: boolean;
  /** The text on the screen after the symbol and the tag. */
  text: string;
  /** The text is data (a name, numbers or an error), not a word of the design. */
  data: boolean;
  /** The full text: the `aria-label` and the `title` of the status. */
  full: string;
  error: boolean;
}

/** The 3 cells of the top bar and of the tray menu, in this order. */
export const MODES: { value: BufferMode; label: string; title: string }[] = [
  { value: "off", label: "Off", title: "No game starts the buffer until you select Auto or On" },
  { value: "auto", label: "Auto", title: "A game with focus starts the buffer, and its exit stops it" },
  { value: "on", label: "On", title: "fn8 records now: the game, else the desktop" },
];

export const TEXT_AUTO = "Auto. The buffer starts when a game has focus.";
export const TEXT_OFF = "Off. The buffer stays off until you select Auto or On.";

/** The size rule of the config (spec section 15.5 rule 4): `20 MB`, `20 Mbps`, `Quality 80` or `No limit`. */
export function sizeRule(status: Status, config: Config | null): string {
  const size = config ? clipEncode(config).size : null;
  if (size?.kind === "bitrate") return `${limitMb(size.bps)} Mbps`;
  if (size?.kind === "quality") return `Quality ${size.quality}`;
  return status.limit_bytes === 0 ? "No limit" : `${limitMb(status.limit_bytes)} MB`;
}

/** The selected mode of `status`: an older recorder sends no `buffer_mode` (read it as `auto`, as Rust does). */
export function modeOf(status: Status): BufferMode {
  return status.buffer_mode ?? "auto";
}

/** The view of the top bar for `status` (`null`: the recorder does not run). */
export function bufferView(status: Status | null, config: Config | null): BufferView {
  const base = { source: null, health: null, desktopTag: false, data: false, error: false };
  if (status === null) {
    return { ...base, state: null, mode: null, icon: "state-off", text: "Not running", full: "The recorder is not running" };
  }
  const mode = modeOf(status);
  const records = status.state === "buffering" || status.state === "saving";
  if (records) {
    const source: Source = status.game ? "game" : "desktop";
    if (status.state === "saving") {
      return { ...base, state: "saving", source, mode, icon: "state-saving", text: "Saving", full: "Saving clip" };
    }
    if (status.health?.kind === "restarting") {
      const full = `No video from ${status.game ?? "the desktop"} for 5 s. fn8 restarts the buffer.`;
      return { ...base, state: "buffering", source, health: "restarting", mode, icon: null, text: "Restarting", full };
    }
    const numbers = [clipLength(status.clip_seconds), sizeRule(status, config)];
    if (source === "game") {
      const parts = [status.game as string, ...numbers];
      return { ...base, state: "buffering", source, mode, icon: "state-buffering", text: parts.join(" · "), data: true, full: `Buffering: ${parts.join(", ")}` };
    }
    const text = numbers.join(" · ");
    return { ...base, state: "buffering", source, mode, icon: "state-buffering", desktopTag: true, text, data: true, full: `Buffering: the desktop, ${numbers.join(", ")}` };
  }
  if (status.state === "error") {
    const text = status.error ?? "Error";
    const stalled = status.health?.kind === "failed";
    const full = stalled ? `Error: ${text} from ${status.game ?? "the desktop"}` : `Error: ${text}`;
    return { ...base, state: "error", health: stalled ? "stalled" : null, mode, icon: "state-error", text, data: true, full, error: true };
  }
  if (mode === "auto") return { ...base, state: "auto", mode, icon: "state-auto", text: "Auto", full: TEXT_AUTO };
  return { ...base, state: "off", mode, icon: "state-off", text: "Off", full: TEXT_OFF };
}

/** The info bar `No video` of the library (spec section 21.7): the error came from the watchdog. */
export interface NoVideoView {
  /** `Status.error`, for example `No video`. */
  title: string;
  /** The game and the time of the error: `Valorant · 21:44`. */
  detail: string;
  tip: string;
}

/** The info bar `No video` for `status` (with the time `at` of the error), or `null` when the error did not come from the watchdog. */
export function noVideoView(status: Status | null | undefined, at: string): NoVideoView | null {
  if (status?.state !== "error" || status.health?.kind !== "failed") return null;
  const name = status.game ?? "The desktop";
  return {
    title: status.error ?? "No video",
    detail: `${status.game ?? "Desktop"} · ${at}`,
    tip: `${name} gave no picture for 5 s and a restart did not help, so run the PC check.`,
  };
}

/** The row Now of Settings > Games (spec section 17.8). */
export interface NowView {
  kind: "game" | "desktop" | "auto" | "off";
  icon: IconName;
  /** The name of the game, for `game`. */
  game: string | null;
  tip: string;
}

export const TIP_NOW_GAME = "fn8 records this game now.";
export const TIP_NOW_DESKTOP = "fn8 records the desktop now, because no game runs.";
export const TIP_NOW_AUTO = "fn8 waits for a game, so use Add game if your game runs.";
export const TIP_NOW_OFF = "fn8 records no game now, so use Add game if your game runs.";

/** The row Now for `status` (`undefined`: not read yet; `null`: the recorder does not run). */
export function nowView(status: Status | null | undefined): NowView {
  const icons: Record<Status["state"], IconName> = { off: "state-off", buffering: "state-buffering", saving: "state-saving", error: "state-error" };
  const icon = status ? icons[status.state] : "state-off";
  // A recorder in the error state can still name its game: the row keeps it, with the symbol of the error.
  if (status?.game) return { kind: "game", icon, game: status.game, tip: TIP_NOW_GAME };
  if (status?.state === "buffering" || status?.state === "saving") return { kind: "desktop", icon, game: null, tip: TIP_NOW_DESKTOP };
  if (status?.state === "off" && modeOf(status) === "auto") return { kind: "auto", icon: "state-auto", game: null, tip: TIP_NOW_AUTO };
  return { kind: "off", icon, game: null, tip: TIP_NOW_OFF };
}
