// Clip versions (design/v2/spec.md section 16, WP-U7): the state of the Save button of the
// editor and what its Copy button gives. A clip has its original and at most one edited
// version (a render of its edits for one target). The engine is WP-L2 (fn8_ui).

import { hasEdits } from "./edits";
import type { ClipEdits, ExportTarget } from "./types";

/** The 5 states of the main button of the export panel (spec section 16.4). */
export type SaveState = "save" | "none" | "queued" | "running" | "saved";

/** What the Copy button of the editor header gives (`data-copies`, spec section 16.5). */
export type Copies = "original" | "edited" | "save";

/** JSON with sorted keys: two values with the same content give the same text. */
export function stableJson(value: unknown): string {
  return JSON.stringify(value, (_, v: unknown) =>
    v !== null && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1))) : v,
  );
}

/**
 * The key of one render: the edits (`none` for edits that keep the clip as recorded) and the
 * target. Two renders with the same key give the same file.
 */
export function renderKey(edits: ClipEdits | null, durationMs: number, target: ExportTarget): string {
  const kept = edits !== null && hasEdits(edits, durationMs) ? stableJson(edits) : "none";
  return `${kept}|${stableJson(target)}`;
}

/** fn8_ui::ExportTarget::for_limit: the Fit target of a size limit (`Fit 20 MB` for no limit). */
export function fitTarget(limit: number | null): ExportTarget {
  if (limit === null || limit === 20_000_000) return { kind: "fit_20mb" };
  if (limit === 50_000_000) return { kind: "fit_50mb" };
  return { kind: "custom", limit_bytes: limit, max_height: null, max_fps: null };
}

/** The facts that decide the state of Save. */
export interface SaveFacts {
  /** The key of the editor now: its edits and its selected target. */
  current: string;
  /** The last Save job of the clip that runs or waits, with the key of its click, or `null`. */
  pending: { state: "queued" | "running"; key: string } | null;
  /** The key of the edited version, or `null`: no edited version, or its render is not known. */
  rendered: string | null;
  /** The clip has an edited version. */
  hasVersion: boolean;
  /** The editor has an edit. */
  edited: boolean;
  /** The selected target gives the clip as it is (no encode would change it). */
  asIs: boolean;
}

/**
 * The state of Save (spec section 16.4): `queued` or `running` while a Save of exactly these
 * edits and this target waits or runs, `saved` when the edited version is that render,
 * `none` when nothing would change, else `save`. An edit or a new target during a Save job
 * gives `save` again (rule 2): the older job keeps the edits of its click.
 */
export function saveState(facts: SaveFacts): SaveState {
  if (facts.pending !== null && facts.pending.key === facts.current) return facts.pending.state;
  if (facts.hasVersion && facts.rendered === facts.current) return "saved";
  if (!facts.hasVersion && !facts.edited && facts.asIs) return "none";
  return "save";
}

/** What Copy gives in each state of Save (spec section 16.5): the edited version at once, the original at once, or a Save with a copy. */
export function copiesFor(state: SaveState): Copies {
  if (state === "saved") return "edited";
  if (state === "none") return "original";
  return "save";
}
