// Window motion helper (design/v2/spec.md section 23, Quick variant).
//
// Reads whether motion is enabled (the `ui.motion` setting via `data-motion`
// AND not `prefers-reduced-motion: reduce`), resolves token durations in ms
// for Svelte transitions and `animate:flip`, provides compositor-only Svelte
// transitions (`transform`, `opacity`, `clip-path`), and wraps
// `document.startViewTransition` with safe mid-flight interruption.

import type { TransitionConfig } from "svelte/transition";

export type MotionToken = "fast" | "enter" | "exit" | "move" | "screen";

/** Quick variant defaults in milliseconds (spec section 23.1). */
export const QUICK_DURATIONS: Readonly<Record<MotionToken, number>> = {
  fast: 100,
  enter: 130,
  exit: 100,
  move: 150,
  screen: 180,
};

/** Parse a CSS time value (`130ms`, `0.15s`, `0`) into milliseconds. */
export function parseCssMs(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (trimmed === "0") return 0;
  const ms = /^(\d+(?:\.\d+)?)ms$/i.exec(trimmed);
  if (ms) return Number(ms[1]);
  const sec = /^(\d+(?:\.\d+)?)s$/i.exec(trimmed);
  if (sec) return Number(sec[1]) * 1000;
  return null;
}

/** True when `ui.motion` is on (`data-motion !== "off"`) and Windows reduced motion is off. */
export function isMotionEnabled(): boolean {
  if (typeof document === "undefined") return false;
  if (document.documentElement.dataset.motion === "off") return false;
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return false;
  }
  return true;
}

/** Current duration of a motion token in milliseconds (0 when motion is off or reduced). */
export function motionDuration(token: MotionToken): number {
  if (!isMotionEnabled()) return 0;
  if (typeof getComputedStyle === "function" && typeof document !== "undefined") {
    const raw = getComputedStyle(document.documentElement).getPropertyValue(`--dur-${token}`);
    const parsed = parseCssMs(raw);
    if (parsed !== null) return parsed;
  }
  return QUICK_DURATIONS[token];
}

/** Solve cubic-bezier(x1, y1, x2, y2) for y at progress x in [0, 1]. Zero overshoot when y1, y2 in [0, 1]. */
export function cubicBezier(x1: number, y1: number, x2: number, y2: number): (t: number) => number {
  const sampleX = (u: number) => ((1 - 3 * x2 + 3 * x1) * u + (3 * x2 - 6 * x1)) * u * u + 3 * x1 * u;
  const sampleY = (u: number) => ((1 - 3 * y2 + 3 * y1) * u + (3 * y2 - 6 * y1)) * u * u + 3 * y1 * u;
  const slopeX = (u: number) => (3 * (1 - 3 * x2 + 3 * x1) * u + 2 * (3 * x2 - 6 * x1)) * u + 3 * x1;
  return (x: number): number => {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    let u = x;
    for (let i = 0; i < 6; i++) {
      const err = sampleX(u) - x;
      if (Math.abs(err) < 1e-6) break;
      const d = slopeX(u);
      if (Math.abs(d) < 1e-6) break;
      u -= err / d;
    }
    if (u < 0 || u > 1 || Math.abs(sampleX(u) - x) > 1e-4) {
      let lo = 0;
      let hi = 1;
      u = x;
      for (let i = 0; i < 12; i++) {
        const cur = sampleX(u);
        if (cur < x) lo = u;
        else hi = u;
        u = (lo + hi) * 0.5;
      }
    }
    return sampleY(u);
  };
}

/** Sharp deceleration, zero overshoot: matches `--ease-out` (`cubic-bezier(0.2, 0, 0, 1)`). */
export const easeOut = cubicBezier(0.2, 0, 0, 1);

/** Sharp exit: matches `--ease-in` (`cubic-bezier(0.4, 0, 1, 1)`). */
export const easeIn = cubicBezier(0.4, 0, 1, 1);

/** Compositor-only directional rectangular shutter wipe (`clip-path` + `opacity`) for menus and popovers. */
export function shutter(node: Element, params: { dir?: "down" | "up"; exit?: boolean } = {}): TransitionConfig {
  const { dir = "down", exit = false } = params;
  if (exit && node instanceof HTMLElement) node.style.pointerEvents = "none";
  const duration = motionDuration(exit ? "exit" : "enter");
  if (duration === 0) return { duration: 0 };
  return {
    duration,
    easing: exit ? easeIn : easeOut,
    css: (t, u) => {
      const pct = (u * 100).toFixed(2);
      const clip = dir === "up" ? `inset(${pct}% 0 0 0)` : `inset(0 0 ${pct}% 0)`;
      return `clip-path: ${clip}; opacity: ${t};`;
    },
  };
}

/** Compositor-only bottom-edge reveal for the snackbar (`transform` + `clip-path` + `opacity`). */
export function snackTransition(node: Element, params: { exit?: boolean } = {}): TransitionConfig {
  const { exit = false } = params;
  if (exit && node instanceof HTMLElement) node.style.pointerEvents = "none";
  const duration = motionDuration(exit ? "exit" : "enter");
  if (duration === 0) return { duration: 0 };
  return {
    duration,
    easing: exit ? easeIn : easeOut,
    css: (t, u) => `transform: translateX(-50%) translateY(${(u * 6).toFixed(2)}px); clip-path: inset(${(u * 100).toFixed(2)}% 0 0 0); opacity: ${t};`,
  };
}

/** Queue row entrance: downward shutter wipe (`clip-path` + `opacity`). */
export function queueRowIn(node: Element): TransitionConfig {
  return shutter(node, { dir: "down", exit: false });
}

/** Queue row exit: subtle rightward slide + fade (`transform` + `opacity`). */
export function queueRowOut(node: Element): TransitionConfig {
  if (node instanceof HTMLElement) node.style.pointerEvents = "none";
  const duration = motionDuration("exit");
  if (duration === 0) return { duration: 0 };
  return {
    duration,
    easing: easeIn,
    css: (t, u) => `opacity: ${t}; transform: translateX(${(u * 8).toFixed(2)}px);`,
  };
}

/** New F8 clip card entrance: downward shutter wipe only when `enabled` is true (never on initial mount or search). */
export function cardShutterIn(node: Element, params: { enabled: boolean }): TransitionConfig {
  if (!params.enabled) return { duration: 0 };
  return shutter(node, { dir: "down", exit: false });
}

/** Position a sliding inverse pill behind `active` using `transform: translateX() scaleX()` only. */
export function syncIndicator(pill: HTMLElement | null, active: HTMLElement | null, animate: boolean): void {
  if (!pill) return;
  if (!active) {
    pill.style.opacity = "0";
    return;
  }
  const x = active.offsetLeft;
  const w = active.offsetWidth;
  if (w === 0) return;
  const transform = `translateX(${x}px) scaleX(${w})`;
  if (!animate || !isMotionEnabled()) {
    pill.style.transition = "none";
    pill.style.opacity = "1";
    pill.style.transform = transform;
    // Commit instant position so a later state change glides from here.
    void pill.getBoundingClientRect();
    pill.style.transition = "";
  } else {
    pill.style.transition = "";
    pill.style.opacity = "1";
    pill.style.transform = transform;
  }
}

// ---- Place 1: Library <-> Editor shared-element View Transition ----

export const VT_PICTURE_CLASS = "vt-active-picture";

let activeVT: ViewTransition | null = null;
let navGeneration = 0;

/** Remove the shared-element marker from every node. */
export function clearVtPicture(): void {
  if (typeof document === "undefined") return;
  for (const el of document.querySelectorAll(`.${VT_PICTURE_CLASS}`)) el.classList.remove(VT_PICTURE_CLASS);
}

/** Cancel any in-flight View Transition immediately without rejecting. */
export function skipScreenTransition(): void {
  navGeneration += 1;
  const vt = activeVT;
  activeVT = null;
  if (vt && typeof vt.skipTransition === "function") {
    try {
      vt.skipTransition();
    } catch {
      // Already finished or skipped.
    }
  }
  clearVtPicture();
}

/** Wait briefly for an element matching `find()` to mount in the DOM, aborting if `cancelled()` becomes true. */
export function waitForElement(find: () => Element | null, cancelled: () => boolean, timeoutMs = 120): Promise<Element | null> {
  const existing = find();
  if (existing || cancelled() || typeof MutationObserver === "undefined" || typeof document === "undefined") {
    return Promise.resolve(cancelled() ? null : existing);
  }
  return new Promise((resolve) => {
    let settled = false;
    const finish = (el: Element | null) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      observer.disconnect();
      resolve(el);
    };
    const check = () => {
      if (cancelled()) finish(null);
      else {
        const hit = find();
        if (hit) finish(hit);
      }
    };
    const observer = new MutationObserver(check);
    observer.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["style"] });
    const timer = window.setTimeout(() => finish(cancelled() ? null : find()), timeoutMs);
  });
}

/** True when `el` lies at least partially inside the viewport. */
export function inViewport(el: Element): boolean {
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && r.bottom > 0 && r.top < window.innerHeight && r.right > 0 && r.left < window.innerWidth;
}

export interface ScreenTransitionOptions {
  /** Whether to run a View Transition (true for Library <-> Editor, false for Settings/Setup). */
  morph: boolean;
  /** Outgoing shared element (clip card `.thumb` or editor `.picture`), read before the DOM swap. */
  fromEl?: () => Element | null;
  /** Incoming shared element, located after `update()` renders the next screen. */
  findToEl?: () => Element | null;
}

/**
 * Run a screen update wrapped in `document.startViewTransition` when motion is enabled and
 * `options.morph` is true. Interrupts any running View Transition first via `skipTransition()`.
 * When motion is off or reduced, runs `update()` synchronously with zero animations.
 */
export function startScreenTransition(update: () => void | Promise<void>, options: ScreenTransitionOptions): void {
  skipScreenTransition();
  const gen = navGeneration;

  if (!options.morph || !isMotionEnabled() || typeof document === "undefined" || typeof document.startViewTransition !== "function") {
    void update();
    return;
  }

  const from = options.fromEl?.() ?? null;
  if (from && inViewport(from)) from.classList.add(VT_PICTURE_CLASS);

  let vt: ViewTransition;
  try {
    vt = document.startViewTransition(async () => {
      if (gen !== navGeneration) return;
      clearVtPicture();
      await update();
      if (gen !== navGeneration) return;
      if (options.findToEl) {
        const to = await waitForElement(options.findToEl, () => gen !== navGeneration, 120);
        if (gen === navGeneration && to && inViewport(to)) to.classList.add(VT_PICTURE_CLASS);
      }
    });
  } catch {
    clearVtPicture();
    void update();
    return;
  }

  activeVT = vt;
  // Swallow AbortError when skipTransition() interrupts a transition mid-flight.
  vt.ready.catch(() => {});
  vt.updateCallbackDone.catch(() => {});
  vt.finished
    .catch(() => {})
    .finally(() => {
      if (activeVT === vt) {
        activeVT = null;
        clearVtPicture();
      }
    });
}
