// The bar of a low or full drive (WP-MD2): the recorder reads the free space of the drive of
// the clip folder (`Status.disk`). Under 5 GB free the bar warns; under the next clip plus
// 500 MB fn8 saves no clip, and the bar is an error. No toast and no overlay: the window only.

import { gb } from "./format";
import type { Status } from "./types";

/** What the bar shows: the kind of `InfoBar.svelte`, a title of 2 words, the free space as data, the tooltip. */
export interface DiskBarView {
  kind: "warning" | "error";
  title: "Disk low" | "Disk full";
  /** The free space, for example `3.2 GB`. */
  detail: string;
  tip: string;
}

/** The bar for the status of the recorder, or `null` for a drive with room, no recorder, or an older recorder. */
export function diskBar(status: Status | null | undefined): DiskBarView | null {
  const disk = status?.disk;
  if (!disk || disk.state === "ok") return null;
  const detail = `${gb(disk.free_bytes)} GB`;
  if (disk.state === "low") return { kind: "warning", title: "Disk low", detail, tip: "The clip folder has under 5 GB free, so free some space soon." };
  return { kind: "error", title: "Disk full", detail, tip: "fn8 saves no clip until the clip folder has room again." };
}
