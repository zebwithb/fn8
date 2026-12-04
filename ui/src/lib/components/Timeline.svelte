<script lang="ts">
  import { onMount } from "svelte";

  import { clock } from "../format";
  import type { Segment } from "../types";

  // The timeline of the editor (design/spec.md section 6.3, design/v2/spec.md
  // section 6.3): the ruler, a filmstrip of 12 frames, the selection with 2
  // handles, the ranges that Save copy uses, the playhead, and the cuts
  // (WP-X1): a line at each split and a hatch over each removed part.

  /** The shortest selection. */
  const MIN_LENGTH_MS = 1_000;
  /** A dragged handle goes to a whole second within this distance, unless Alt is down. */
  const MAGNET_PX = 6;
  const FRAMES = 12;

  let {
    durationMs,
    fps,
    startMs,
    endMs,
    playheadMs,
    splits,
    cuts,
    kept,
    ghosts,
    locked,
    mediaUrl,
    onrange,
    onseek,
    onjoin,
    onsplitkey,
  }: {
    durationMs: number;
    fps: number;
    startMs: number;
    endMs: number;
    playheadMs: number;
    /** Split points in ms. */
    splits: number[];
    /** The removed parts. */
    cuts: Segment[];
    /** The kept parts of the selection. */
    kept: Segment[];
    /** The whole-second ranges that Save copy uses. */
    ghosts: Segment[];
    locked: boolean;
    mediaUrl: string;
    onrange: (startMs: number, endMs: number) => void;
    /** `preview`: a handle moves, so the player shows the frame at the handle. */
    onseek: (ms: number, preview: boolean) => void;
    /** Remove the split at `ms` (a click on its ✕). */
    onjoin: (ms: number) => void;
    /** A key on the focused split line at `ms`. Returns true when the key removed the split. */
    onsplitkey: (ms: number, key: string) => boolean;
  } = $props();

  let box = $state<HTMLElement | null>(null);
  const canvases: HTMLCanvasElement[] = $state([]);
  let dragging: "start" | "end" | "playhead" | null = null;
  /** Pointer x minus playhead x when the playhead itself is grabbed, so the playhead does not jump under the pointer. */
  let grabOffsetPx = 0;

  const seconds = $derived(Math.max(1, Math.round(durationMs / 1000)));
  const labels = $derived(Array.from({ length: Math.ceil(seconds / 10) }, (_, index) => index * 10));
  const percent = (ms: number) => `${(Math.min(Math.max(ms, 0), durationMs) / durationMs) * 100}%`;
  /** Show the Save copy ranges only where they differ from the kept parts. */
  const ghostsDiffer = $derived(JSON.stringify(ghosts) !== JSON.stringify(kept));
  const frameMs = $derived(1000 / Math.max(fps, 1));

  /** The time at a pointer position: frame steps, and the magnet to whole seconds. */
  function msAt(clientX: number, magnet: boolean): number {
    if (!box) return 0;
    const area = box.getBoundingClientRect();
    const raw = ((clientX - area.left) / area.width) * durationMs;
    let ms = Math.round(raw / frameMs) * frameMs;
    const second = Math.round(raw / 1000) * 1000;
    if (magnet && (Math.abs(raw - second) / durationMs) * area.width <= MAGNET_PX) ms = second;
    return Math.min(Math.max(Math.round(ms), 0), durationMs);
  }

  function setStart(ms: number) {
    const start = Math.min(Math.max(ms, 0), endMs - MIN_LENGTH_MS);
    onrange(start, endMs);
    onseek(start, true);
  }

  function setEnd(ms: number) {
    const end = Math.max(Math.min(ms, durationMs), startMs + MIN_LENGTH_MS);
    onrange(startMs, end);
    onseek(end, true);
  }

  /** `jump`: the playhead goes to the pointer at once (ruler and filmstrip), not when the playhead itself is grabbed. */
  function onpointerdown(event: PointerEvent, what: "start" | "end" | "playhead", jump = true) {
    if (locked || event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    dragging = what;
    grabOffsetPx = 0;
    if (what === "playhead") {
      if (jump) onseek(msAt(event.clientX, false), false);
      else if (box) {
        const area = box.getBoundingClientRect();
        grabOffsetPx = event.clientX - (area.left + (playheadMs / durationMs) * area.width);
      }
    } else (event.currentTarget as HTMLElement).focus();
  }

  function onpointermove(event: PointerEvent) {
    if (dragging === null) return;
    const ms = msAt(event.clientX - grabOffsetPx, dragging !== "playhead" && !event.altKey);
    if (dragging === "start") setStart(ms);
    else if (dragging === "end") setEnd(ms);
    else onseek(ms, false);
  }

  function onHandleKey(event: KeyboardEvent, which: "start" | "end") {
    if (locked) return;
    const now = which === "start" ? startMs : endMs;
    let next: number | null = null;
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      const step = event.key === "ArrowRight" ? 1 : -1;
      next = event.shiftKey ? now + step * frameMs : step > 0 ? (Math.floor(now / 1000) + 1) * 1000 : (Math.ceil(now / 1000) - 1) * 1000;
    } else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = durationMs;
    if (next === null) return;
    event.preventDefault();
    event.stopPropagation();
    if (which === "start") setStart(Math.round(next));
    else setEnd(Math.round(next));
  }

  /** Draw 12 frames at equal time steps from a video that is not in the page. */
  onMount(() => {
    const video = document.createElement("video");
    video.muted = true;
    video.preload = "auto";
    video.src = mediaUrl;
    let stopped = false;
    const seek = (time: number) =>
      new Promise<void>((resolve) => {
        video.addEventListener("seeked", () => resolve(), { once: true });
        video.currentTime = time;
      });
    video.addEventListener(
      "loadeddata",
      async () => {
        for (let index = 0; index < FRAMES && !stopped; index += 1) {
          const wanted = ((index + 0.5) * durationMs) / FRAMES / 1000;
          await seek(Math.min(wanted, Math.max(video.duration - 0.05, 0)));
          const canvas = canvases[index];
          if (!canvas || stopped) continue;
          canvas.width = 160;
          canvas.height = 90;
          canvas.getContext("2d")?.drawImage(video, 0, 0, canvas.width, canvas.height);
        }
        video.removeAttribute("src");
        video.load();
      },
      { once: true },
    );
    return () => {
      stopped = true;
      video.removeAttribute("src");
      video.load();
    };
  });
</script>

<svelte:window {onpointermove} onpointerup={() => (dragging = null)} />

<div class="timeline" class:is-locked={locked} style:--seconds={seconds} bind:this={box}>
  <div class="ruler" aria-hidden="true" onpointerdown={(event) => onpointerdown(event, "playhead")}>
    {#each labels as tick (tick)}
      <span style:left={percent(tick * 1000)} data-content>{Math.floor(tick / 60)}:{String(tick % 60).padStart(2, "0")}</span>
    {/each}
  </div>
  <div class="filmstrip" aria-hidden="true" onpointerdown={(event) => onpointerdown(event, "playhead")}>
    {#each Array.from({ length: FRAMES }, (_, index) => index) as index (index)}
      <div class="frame"><canvas bind:this={canvases[index]}></canvas></div>
    {/each}
  </div>
  <div class="trim-dim" style:left="0" style:width={percent(startMs)}></div>
  <div class="trim-dim" style:left={percent(endMs)} style:right="0"></div>
  {#each cuts as cut (cut.start_ms)}
    <div class="cut-part" style:left={percent(cut.start_ms)} style:width={percent(cut.end_ms - cut.start_ms)}></div>
  {/each}
  {#each splits as at (at)}
    <button
      class="split"
      type="button"
      style:left={percent(at)}
      disabled={locked}
      aria-label="Remove split {clock(at)}"
      title="Remove split (Del)"
      onclick={(event) => {
        // A click on the ✕, or Enter and Space, removes the split. A click on the line seeks to it.
        if (event.detail === 0 || (event.target as HTMLElement).closest(".split-remove")) onjoin(at);
        else onseek(at, false);
      }}
      onkeydown={(event) => {
        if (onsplitkey(at, event.key)) {
          event.preventDefault();
          event.stopPropagation();
        }
      }}><span class="split-remove" aria-hidden="true">✕</span></button
    >
  {/each}
  {#if ghostsDiffer}
    {#each ghosts as ghost (ghost.start_ms)}
      <div class="ghost" style:left={percent(ghost.start_ms)} style:width={percent(ghost.end_ms - ghost.start_ms)} title="Save copy uses this range"></div>
    {/each}
  {/if}
  <div class="selection" style:left={percent(startMs)} style:right={percent(durationMs - endMs)}>
    <div
      class="handle handle--start"
      role="slider"
      tabindex={locked ? -1 : 0}
      aria-label="Clip start"
      aria-valuemin="0"
      aria-valuemax={durationMs / 1000}
      aria-valuenow={startMs / 1000}
      aria-valuetext={clock(startMs)}
      aria-disabled={locked}
      onpointerdown={(event) => onpointerdown(event, "start")}
      onkeydown={(event) => onHandleKey(event, "start")}
    >
      <span class="handle-label" data-content>{clock(startMs)}</span>
    </div>
    <div
      class="handle handle--end"
      role="slider"
      tabindex={locked ? -1 : 0}
      aria-label="Clip end"
      aria-valuemin="0"
      aria-valuemax={durationMs / 1000}
      aria-valuenow={endMs / 1000}
      aria-valuetext={clock(endMs)}
      aria-disabled={locked}
      onpointerdown={(event) => onpointerdown(event, "end")}
      onkeydown={(event) => onHandleKey(event, "end")}
    >
      <span class="handle-label" data-content>{clock(endMs)}</span>
    </div>
  </div>
  <div class="playhead-grab" aria-hidden="true" style:left={percent(playheadMs)} onpointerdown={(event) => onpointerdown(event, "playhead", false)}>
    <div class="playhead"></div>
  </div>
</div>
