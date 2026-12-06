// The recorder status and the Buffer switch of the top bar, and the row Now of Settings > Games
// (design/v2/spec.md section 17). The app computes each state from the `Status` of the recorder
// and the config: it keeps no state of its own.

import { clipEncode } from "./budget";
import { limitMb } from "./format";
import type { IconName } from "./icons";
import type { Config, Status } from "./types";

/** The state of the status (`data-state`, spec section 17.3). */
export type BufferState = "off" | "auto" | "buffering" | "saving" | "error";
/** The word of the first cell of the Buffer switch (`data-rest`). */
export type Rest = "auto" | "off";
/** What the buffer records (`data-source`). */
export type Source = "game" | "desktop";

/** What the top bar shows for one status. */
export interface BufferView {
  /** `null`: the recorder does not run (no pipe). The status then has no `data-state`. */
  state: BufferState | null;
  /** Only while the buffer records. */
  source: Source | null;
  rest: Rest;
  /** The switch is on: the buffer records. */
  checked: boolean;
  disabled: boolean;
  icon: IconName;
  /** The tag `Desktop` shows before the text. */
  desktopTag: boolean;
  /** The text on the screen after the symbol and the tag. */
  text: string;
  /** The text is data (a name, numbers or an error), not a word of the design. */
  data: boolean;
  /** The full text: the `aria-label` and the `title` of the status. */
  full: string;
  /** What a click on the switch does: its `title`. */
  title: string;
  error: boolean;
}

export const TEXT_AUTO = "Auto. The buffer starts when a game has focus.";
export const TEXT_OFF_NEXT_GAME = "Off. The next game starts the buffer.";
export const TEXT_OFF_STAYS = "Off. The buffer stays off until you turn it on.";

/** The size rule of the config (spec section 15.5 rule 4): `20 MB`, `20 Mbps`, `Quality 80` or `No limit`. */
export function sizeRule(status: Status, config: Config | null): string {
  const size = config ? clipEncode(config).size : null;
  if (size?.kind === "bitrate") return `${limitMb(size.bps)} Mbps`;
  if (size?.kind === "quality") return `Quality ${size.quality}`;
  return status.limit_bytes === 0 ? "No limit" : `${limitMb(status.limit_bytes)} MB`;
}

/** The view of the top bar for `status` (`null`: the recorder does not run). */
export function bufferView(status: Status | null, config: Config | null): BufferView {
  // `capture.auto_buffer`: on in the default config, also while the config is not read yet.
  const follow = config?.capture.auto_buffer ?? true;
  if (status === null) {
    return {
      state: null,
      source: null,
      rest: "off",
      checked: false,
      disabled: true,
      icon: "state-off",
      desktopTag: false,
      text: "Not running",
      data: false,
      full: "The recorder is not running",
      title: "The recorder is not running",
      error: false,
    };
  }
  const records = status.state === "buffering" || status.state === "saving";
  // Rule 1 and 2 of spec section 17.4: while the buffer records, the setting gives the word; else Status.watching.
  const rest: Rest = records ? (follow ? "auto" : "off") : status.watching ? "auto" : "off";
  const base = { rest, checked: records, disabled: false, desktopTag: false, data: false, error: false };
  if (records) {
    const source: Source = status.game ? "game" : "desktop";
    const title = !follow ? "Stop: the buffer stays off" : source === "game" ? "Stop for this game" : "Stop: back to Auto";
    if (status.state === "saving") {
      return { ...base, state: "saving", source, icon: "state-saving", text: "Saving", full: "Saving clip", title };
    }
    const numbers = [`${status.clip_seconds} s`, sizeRule(status, config)];
    if (source === "game") {
      const parts = [status.game as string, ...numbers];
      return { ...base, state: "buffering", source, icon: "state-buffering", text: parts.join(" · "), data: true, full: `Buffering: ${parts.join(", ")}`, title };
    }
    return {
      ...base,
      state: "buffering",
      source,
      icon: "state-buffering",
      desktopTag: true,
      text: numbers.join(" · "),
      data: true,
      full: `Buffering: the desktop, ${numbers.join(", ")}`,
      title,
    };
  }
  const start = status.watching ? "Start now: fn8 records the desktop" : "Start now";
  if (status.state === "error") {
    const text = status.error ?? "Error";
    return { ...base, state: "error", source: null, icon: "state-error", text, data: true, full: `Error: ${text}`, title: start, error: true };
  }
  if (status.watching) {
    return { ...base, state: "auto", source: null, icon: "state-auto", text: "Auto", full: TEXT_AUTO, title: start };
  }
  const nextGame = follow && (config?.games.auto_arm ?? true);
  return { ...base, state: "off", source: null, icon: "state-off", text: "Off", full: nextGame ? TEXT_OFF_NEXT_GAME : TEXT_OFF_STAYS, title: start };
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
  if (status?.state === "off" && status.watching) return { kind: "auto", icon: "state-auto", game: null, tip: TIP_NOW_AUTO };
  return { kind: "off", icon, game: null, tip: TIP_NOW_OFF };
}
