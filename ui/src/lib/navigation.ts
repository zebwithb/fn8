// Pure navigation helpers for Library <-> Editor state survival and Prev/Next
// clip stepping (WP-NV1, design/v2/spec.md section 24).

import type { ClipList, ClipSort } from "./types";

/** Library state that outlives unmounting the Library while the Editor is open. */
export interface LibraryViewState {
  list: ClipList;
  game: string | null;
  favoritesOnly: boolean;
  expiresOnly: boolean;
  searchText: string;
  query: string;
  sort: ClipSort;
  focusPath: string | null;
  /** Ordered clip paths in grid order when the Editor opened from the Library; empty otherwise. */
  editorOrder: string[];
  /** Index of the open clip in `editorOrder`, or -1 when opened outside a list. */
  editorIndex: number;
  /** Clip path to focus when the Library mounts after leaving the Editor; null once restored. */
  returnPath: string | null;
  /** Fallback index in the visible list if `returnPath` is gone (deleted, kept, or expired). */
  returnIndex: number;
}

/** Initial Library view state when the window opens. */
export function defaultLibraryView(): LibraryViewState {
  return {
    list: "clips",
    game: null,
    favoritesOnly: false,
    expiresOnly: false,
    searchText: "",
    query: "",
    sort: "newest",
    focusPath: null,
    editorOrder: [],
    editorIndex: -1,
    returnPath: null,
    returnIndex: -1,
  };
}

/**
 * The previous (`delta = -1`) or next (`delta = 1`) clip path in `order` from `index`,
 * or `null` at the ends or when the Editor opened with no list (no wrap).
 */
export function neighborPath(order: readonly string[], index: number, delta: -1 | 1): string | null {
  if (order.length === 0 || index < 0 || index >= order.length) return null;
  const next = index + delta;
  return next >= 0 && next < order.length ? order[next] : null;
}

/**
 * The clip path that should receive focus when returning to the Library:
 * the clip that was open if it is still in `visiblePaths`, otherwise the card at its
 * old index `returnIndex`, or the last card if that index is past the end.
 */
export function resolveReturnFocus(visiblePaths: readonly string[], returnPath: string | null, returnIndex: number): string | null {
  if (visiblePaths.length === 0) return null;
  if (returnPath !== null && visiblePaths.includes(returnPath)) return returnPath;
  if (returnIndex >= 0) return visiblePaths[Math.min(returnIndex, visiblePaths.length - 1)];
  return visiblePaths[0];
}
