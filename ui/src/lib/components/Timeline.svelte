<script lang="ts" module>
  import type { LevelColumn } from "../types";

  /** One sound lane as the timeline shows it (design/v2/spec.md section 6.13). */
  export interface LaneView {
    /** `Game`, `Discord`, `Mic` or `Mix`. */
    name: string;
    /** The key of the mute toggle: Shift+number. */
    number: number;
    /** The waveform with the file gain, or `null` while fn8 reads it. */
    levels: LevelColumn[] | null;
    /** The volume of the lane in dB. */
    gainDb: number;
    muted: boolean;
    /** The peak level of the kept parts before the lane volume, or `null`. */
    peakDb: number | null;
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";

  import { keptSegments, speedParts, splitsOf, SPEED_FACTOR } from "../edits";
  import { clock, seconds } from "../format";
  import { lineText, MIN_LINE_MS, trackMuted } from "../subtitles";
  import type { ClipEdits, HighlightMark, Segment } from "../types";
  import { COLUMN_PX, dbText, gainText, wavePath } from "../waveform";
  import GainSlider from "./GainSlider.svelte";
  import Help from "./Help.svelte";
  import Icon from "./Icon.svelte";

  // The timeline of the editor (design/v2/spec.md sections 6.3, 6.9 to 6.13 and 18.6): a
  // stack of rows with a head and a body on one time axis. The ruler, the text
  // lane (only with a text item), the subtitle lane (only with subtitles), the filmstrip, and
  // one lane for each sound track. The marks that cross the rows (the selection, the splits,
  // the removed parts, the speed bands, the playhead) lie in `.tl-over`.

  /** The shortest selection. */
  const MIN_LENGTH_MS = 1_000;
  /** A dragged handle goes to a whole second within this distance, unless Alt is down. */
  const MAGNET_PX = 6;
  /** A pointer that moves less than this on a split is a click, not a drag. */
  const CLICK_PX = 3;
  const FRAMES = 12;

  let {
    durationMs,
    fps,
    edits,
    playheadMs,
    lanes,
    oldClip,
    selectedText,
    selectedLine,
    ghosts,
    mediaUrl,
    onrange,
    onseek,
    onjoin,
    onsplitmove,
    onsplitkey,
    onlane,
    ontext,
    ontexttime,
    onsubline,
    onsubedit,
    onsubtime,
    oncolumns,
    marks = [],
    onmark,
  }: {
    durationMs: number;
    fps: number;
    edits: ClipEdits;
    playheadMs: number;
    lanes: LaneView[];
    /** A clip without separate tracks: one `Mix` lane. */
    oldClip: boolean;
    selectedText: number | null;
    /** The selected subtitle line, or `null`. */
    selectedLine: number | null;
    /** The whole-second ranges that Save copy uses. */
    ghosts: Segment[];
    mediaUrl: string;
    onrange: (startMs: number, endMs: number) => void;
    /** `preview`: a handle moves, so the player shows the frame at the handle. */
    onseek: (ms: number, preview: boolean) => void;
    /** Remove the split at `ms`. */
    onjoin: (ms: number) => void;
    /** A drag moves the split at `at` to `to`. Returns the new place of the split. */
    onsplitmove: (at: number, to: number) => number;
    /** A key on the focused split at `ms`. Returns true when the key removed the split. */
    onsplitkey: (ms: number, key: string) => boolean;
    /** The volume or the mute of lane `index` changed. */
    onlane: (index: number, patch: { gain_db?: number; muted?: boolean }) => void;
    /** A click on a text bar selects its text item. */
    ontext: (index: number) => void;
    /** A drag in the text lane. */
    ontexttime: (index: number, mode: "start" | "end" | "move", ms: number) => void;
    /** A click on a subtitle bar selects its line. */
    onsubline: (index: number) => void;
    /** A double-click on a subtitle bar starts the typing in its line. */
    onsubedit: (index: number) => void;
    /** A drag in the subtitle lane, or a key on an end of the selected bar: the new start, end, or start of the whole line. */
    onsubtime: (index: number, mode: "start" | "end" | "move", ms: number) => void;
    oncolumns: (columns: number) => void;
    /** The highlights of the clip (design/v2/spec.md section 20.7): the lane `Highlights`, one diamond for each. */
    marks?: HighlightMark[];
    /** A click on a mark: the playhead goes to the highlight. */
    onmark?: (ms: number) => void;
  } = $props();

  let over = $state<HTMLElement | null>(null);
  let strip = $state<HTMLElement | null>(null);
  const canvases: HTMLCanvasElement[] = $state([]);
  type Drag =
    | { kind: "start" | "end" | "playhead" }
    | { kind: "split"; at: number; x: number; moved: boolean }
    | { kind: "text"; index: number; mode: "start" | "end" | "move"; offsetMs: number }
    | { kind: "sub"; index: number; mode: "start" | "end" | "move"; offsetMs: number };
  let drag: Drag | null = null;
  /** Pointer x minus playhead x when the playhead itself is grabbed, so the playhead does not jump under the pointer. */
  let grabOffsetPx = 0;

  const totalSeconds = $derived(Math.max(1, Math.round(durationMs / 1000)));
  const labels = $derived(Array.from({ length: Math.ceil(totalSeconds / 10) }, (_, index) => index * 10));
  const percent = (ms: number) => `${(Math.min(Math.max(ms, 0), durationMs) / durationMs) * 100}%`;
  const frameMs = $derived(1000 / Math.max(fps, 1));
  const kept = $derived(keptSegments(edits));
  const splits = $derived(splitsOf(edits));
  const removed = $derived(
    edits.parts.filter((p) => p.removed && p.end_ms > edits.start_ms && p.start_ms < edits.end_ms),
  );
  const drops = $derived<Segment[]>([
    { start_ms: 0, end_ms: edits.start_ms },
    ...removed.map((p) => ({ start_ms: Math.max(p.start_ms, edits.start_ms), end_ms: Math.min(p.end_ms, edits.end_ms) })),
    { start_ms: edits.end_ms, end_ms: durationMs },
  ].filter((d) => d.end_ms > d.start_ms));
  const bands = $derived(
    speedParts(edits).map((p) => {
      const start = Math.max(p.start_ms, edits.start_ms);
      const end = Math.min(p.end_ms, edits.end_ms);
      return { start, end, speed: p.speed, output: (end - start) / SPEED_FACTOR[p.speed] };
    }),
  );
  /** Show the Save copy ranges only where they differ from the kept parts. */
  const ghostsDiffer = $derived(JSON.stringify(ghosts) !== JSON.stringify(kept.map(({ start_ms, end_ms }) => ({ start_ms, end_ms }))));
  const textItem = $derived(selectedText === null ? null : (edits.texts[selectedText] ?? null));
  const lines = $derived(edits.subtitles?.lines ?? []);
  const subLine = $derived(selectedLine === null ? null : (lines[selectedLine] ?? null));

  /** The clip time at a pointer position: frame steps, and the magnet to whole seconds. */
  function msAt(clientX: number, magnet: boolean): number {
    if (!over) return 0;
    const area = over.getBoundingClientRect();
    const raw = ((clientX - area.left) / area.width) * durationMs;
    let ms = Math.round(raw / frameMs) * frameMs;
    const second = Math.round(raw / 1000) * 1000;
    if (magnet && (Math.abs(raw - second) / durationMs) * area.width <= MAGNET_PX) ms = second;
    return Math.min(Math.max(Math.round(ms), 0), durationMs);
  }

  function setStart(ms: number) {
    const start = Math.min(Math.max(ms, 0), edits.end_ms - MIN_LENGTH_MS);
    onrange(start, edits.end_ms);
    onseek(start, true);
  }

  function setEnd(ms: number) {
    const end = Math.max(Math.min(ms, durationMs), edits.start_ms + MIN_LENGTH_MS);
    onrange(edits.start_ms, end);
    onseek(end, true);
  }

  function capture(event: PointerEvent) {
    event.preventDefault();
    event.stopPropagation();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  /** `jump`: the playhead goes to the pointer at once (a body), not when the playhead itself is grabbed. */
  function grab(event: PointerEvent, kind: "start" | "end" | "playhead", jump = true) {
    if (event.button !== 0) return;
    capture(event);
    drag = { kind };
    grabOffsetPx = 0;
    if (kind === "playhead") {
      if (jump) onseek(msAt(event.clientX, false), false);
      else if (over) {
        const area = over.getBoundingClientRect();
        grabOffsetPx = event.clientX - (area.left + (playheadMs / durationMs) * area.width);
      }
    } else (event.currentTarget as HTMLElement).focus();
  }

  function grabSplit(event: PointerEvent, at: number) {
    if (event.button !== 0 || (event.target as HTMLElement).closest(".split-remove")) return;
    capture(event);
    (event.currentTarget as HTMLElement).focus();
    drag = { kind: "split", at, x: event.clientX, moved: false };
  }

  function grabText(event: PointerEvent, index: number, mode: "start" | "end" | "move") {
    if (event.button !== 0) return;
    capture(event);
    ontext(index);
    const text = edits.texts[index];
    drag = { kind: "text", index, mode, offsetMs: mode === "move" ? msAt(event.clientX, false) - text.start_ms : 0 };
  }

  function grabLine(event: PointerEvent, index: number, mode: "start" | "end" | "move") {
    if (event.button !== 0) return;
    capture(event);
    if (mode === "move") onsubline(index);
    else (event.currentTarget as HTMLElement).focus();
    const line = lines[index];
    drag = { kind: "sub", index, mode, offsetMs: mode === "move" ? msAt(event.clientX, false) - line.start_ms : 0 };
  }

  /** Left and Right move an end of the selected line by 0.1 s, Shift by 1.0 s (spec section 18.6 rule 7). */
  function onLineEndKey(event: KeyboardEvent, which: "start" | "end") {
    if (subLine === null || selectedLine === null || (event.key !== "ArrowLeft" && event.key !== "ArrowRight")) return;
    event.preventDefault();
    event.stopPropagation();
    const step = (event.shiftKey ? 1000 : 100) * (event.key === "ArrowRight" ? 1 : -1);
    onsubtime(selectedLine, which, (which === "start" ? subLine.start_ms : subLine.end_ms) + step);
  }

  function onpointermove(event: PointerEvent) {
    if (drag === null) return;
    if (drag.kind === "split") {
      if (!drag.moved && Math.abs(event.clientX - drag.x) < CLICK_PX) return;
      drag.moved = true;
      drag.at = onsplitmove(drag.at, msAt(event.clientX, !event.altKey));
      return;
    }
    if (drag.kind === "text") {
      ontexttime(drag.index, drag.mode, msAt(event.clientX, false) - drag.offsetMs);
      return;
    }
    if (drag.kind === "sub") {
      onsubtime(drag.index, drag.mode, msAt(event.clientX, false) - drag.offsetMs);
      return;
    }
    const ms = msAt(event.clientX - grabOffsetPx, drag.kind !== "playhead" && !event.altKey);
    if (drag.kind === "start") setStart(ms);
    else if (drag.kind === "end") setEnd(ms);
    else onseek(ms, false);
  }

  function onpointerup() {
    // A click on a split line (no drag) seeks to it.
    if (drag?.kind === "split" && !drag.moved) onseek(drag.at, false);
    drag = null;
  }

  function onHandleKey(event: KeyboardEvent, which: "start" | "end") {
    const now = which === "start" ? edits.start_ms : edits.end_ms;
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

  /** The waveform columns follow the width of the lane bodies. */
  onMount(() => {
    if (!strip) return;
    const observer = new ResizeObserver(([entry]) => oncolumns(Math.max(1, Math.round(entry.contentRect.width / COLUMN_PX))));
    observer.observe(strip);
    return () => observer.disconnect();
  });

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

<svelte:window {onpointermove} {onpointerup} />

<div
  class="timeline"
  class:timeline--highlights={marks.length > 0}
  class:timeline--text={edits.texts.length > 0}
  class:timeline--subs={lines.length > 0}
  style:--seconds={totalSeconds}
>
  <div class="tl-row tl-row--ruler">
    <div class="tl-head">
      <span class="label">Tracks</span>
      <Help
        subject="Tracks"
        text={oldClip
          ? "This clip has only the mixed sound, because an older fn8 version saved it."
          : "Each lane shows one sound track, with its volume and its peak level in dB."}
      />
    </div>
    <div class="tl-body ruler" aria-hidden="true" onpointerdown={(event) => grab(event, "playhead")}>
      {#each labels as tick (tick)}
        <span style:left={percent(tick * 1000)} data-content>{Math.floor(tick / 60)}:{String(tick % 60).padStart(2, "0")}</span>
      {/each}
    </div>
  </div>
  {#if marks.length > 0}
    <div class="tl-row tl-row--highlights" role="group" aria-label="Highlights">
      <div class="tl-head"><span class="label">Highlights</span><span class="tl-head-data" data-content>{marks.length}</span></div>
      <div class="tl-body">
        <!-- The key is the place in the list: 2 kills in one sample of the detector have the same time and kind. -->
        {#each marks as mark, index (index)}
          {@const name = `${mark.kind[0].toUpperCase()}${mark.kind.slice(1)}`}
          {@const word = mark.kind === "ace" || mark.kind === "clutch"}
          {@const end = word && (durationMs - mark.at_ms) / durationMs < 0.12}
          <button
            class="highlight-mark"
            class:highlight-mark--end={end}
            type="button"
            data-kind={mark.kind}
            style:left={end ? undefined : percent(mark.at_ms)}
            style:right={end ? percent(durationMs - mark.at_ms) : undefined}
            aria-label="{name} at {clock(mark.at_ms)}"
            title="{name} · {clock(mark.at_ms)}"
            onclick={() => onmark?.(mark.at_ms)}
            ><Icon name={mark.kind === "death" ? "highlight-off" : "highlight"} />{#if word}<span>{name}</span>{/if}</button
          >
        {/each}
      </div>
    </div>
  {/if}
  {#if edits.texts.length > 0}
    <div class="tl-row tl-row--text">
      <div class="tl-head">
        <span class="label">Text</span>
        {#if textItem}
          <span class="tl-head-data" title="Selected text: {clock(textItem.start_ms)} to {clock(textItem.end_ms)}" data-content
            >{clock(textItem.start_ms)} · {seconds(textItem.end_ms - textItem.start_ms)}</span
          >
        {/if}
      </div>
      <div class="tl-body">
        {#each edits.texts as text, index (index)}
          <button
            class="text-bar"
            class:is-selected={selectedText === index}
            type="button"
            style:left={percent(text.start_ms)}
            style:width={percent(text.end_ms - text.start_ms)}
            title="{clock(text.start_ms)} to {clock(text.end_ms)}"
            aria-current={selectedText === index}
            onpointerdown={(event) => grabText(event, index, "move")}
            onclick={() => ontext(index)}
            ><span data-content>{text.text}</span>{#if selectedText === index}<span
                class="text-bar-end text-bar-end--start"
                aria-hidden="true"
                onpointerdown={(event) => grabText(event, index, "start")}
              ></span><span class="text-bar-end text-bar-end--end" aria-hidden="true" onpointerdown={(event) => grabText(event, index, "end")}></span>{/if}</button
          >
        {/each}
      </div>
    </div>
  {/if}
  {#if lines.length > 0}
    <div class="tl-row tl-row--subs" role="group" aria-label="Subtitles">
      <div class="tl-head">
        <span class="label">Subtitles</span>
        {#if oldClip}<span class="kind-tag" title="From the mixed sound">Mix</span>{/if}
        <span class="tl-head-data" data-content>{lines.length}</span>
      </div>
      <div class="tl-body">
        {#each lines as line, index (index)}
          {@const off = trackMuted(edits, line.track)}
          <button
            class="text-bar sub-bar"
            class:is-selected={selectedLine === index}
            class:is-off={off}
            type="button"
            style:left={percent(line.start_ms)}
            style:width={percent(line.end_ms - line.start_ms)}
            aria-label="Line {index + 1}: {lineText(line)}"
            title="{clock(line.start_ms)} to {clock(line.end_ms)} · {lineText(line)}{off ? ' · Its track is muted.' : ''}"
            aria-current={selectedLine === index}
            onpointerdown={(event) => grabLine(event, index, "move")}
            ondblclick={() => onsubedit(index)}
            onkeydown={(event) => {
              // Enter on a bar starts the typing in its line (spec section 18.9); Shift+Enter is the split of the window.
              if (event.key !== "Enter" || event.shiftKey) return;
              event.preventDefault();
              event.stopPropagation();
              onsubedit(index);
            }}
          ></button>
        {/each}
        {#if subLine && selectedLine !== null}
          {@const index = selectedLine}
          {#each ["start", "end"] as const as which (which)}
            {@const ms = which === "start" ? subLine.start_ms : subLine.end_ms}
            <div
              class="sub-end"
              role="slider"
              tabindex="0"
              aria-label={which === "start" ? "Line start" : "Line end"}
              aria-valuemin={which === "start" ? (lines[index - 1]?.end_ms ?? 0) / 1000 : (subLine.start_ms + MIN_LINE_MS) / 1000}
              aria-valuemax={which === "start" ? (subLine.end_ms - MIN_LINE_MS) / 1000 : (lines[index + 1]?.start_ms ?? durationMs) / 1000}
              aria-valuenow={ms / 1000}
              aria-valuetext={clock(ms)}
              style:left={percent(ms)}
              onpointerdown={(event) => grabLine(event, index, which)}
              onkeydown={(event) => onLineEndKey(event, which)}
            ></div>
          {/each}
        {/if}
      </div>
    </div>
  {/if}
  <div class="tl-row tl-row--video">
    <div class="tl-head"><span class="label">Video</span></div>
    <div class="tl-body filmstrip" aria-hidden="true" bind:this={strip} onpointerdown={(event) => grab(event, "playhead")}>
      {#each Array.from({ length: FRAMES }, (_, index) => index) as index (index)}
        <div class="frame"><canvas bind:this={canvases[index]}></canvas></div>
      {/each}
    </div>
  </div>
  {#each lanes as lane, index (lane.name)}
    {@const peaks = lane.levels?.map(([peak]) => peak + lane.gainDb) ?? []}
    {@const rms = lane.levels?.map(([, average]) => average + lane.gainDb) ?? []}
    <div class="tl-row lane" role="group" aria-label="{lane.name} track">
      <div class="tl-head lane-head">
        <div class="lane-row">
          <span class="lane-name">{lane.name}</span>
          {#if !lane.muted && lane.peakDb !== null}
            {@const peak = lane.peakDb + lane.gainDb}
            <span
              class="lane-peak"
              class:is-over={peak > 0}
              title={peak > 0 ? "Peak level of the kept parts. Over 0 dB: the export limits it." : "Peak level of the kept parts"}
              data-content>{dbText(peak)}</span
            >
          {/if}
          <button
            class="lane-mute"
            type="button"
            aria-pressed={lane.muted}
            aria-label="Mute {lane.name}"
            title="Mute {lane.name} (Shift+{lane.number})"
            onclick={() => onlane(index, { muted: !lane.muted })}><Icon name={lane.muted ? "mute" : "volume"} /></button
          >
        </div>
        <div class="lane-row">
          <GainSlider value={lane.gainDb} aria="{lane.name} volume" onchange={(gain) => onlane(index, { gain_db: gain })} />
          <span class="lane-gain" data-content>{gainText(lane.gainDb)}</span>
        </div>
      </div>
      <!-- svelte-ignore a11y_no_static_element_interactions -- a click in a body moves the playhead; the keys move it too -->
      <div class="tl-body lane-wave" onpointerdown={(event) => grab(event, "playhead")}>
        <svg class="wave" viewBox="0 0 {Math.max(peaks.length, 1)} 100" preserveAspectRatio="none" role="img" aria-label="{lane.name} waveform">
          {#if peaks.length > 0}
            <path class="wave-peak" d={wavePath(peaks)} />
            <path class="wave-rms" d={wavePath(rms)} />
          {/if}
        </svg>
      </div>
    </div>
  {/each}
  <div class="tl-over" bind:this={over}>
    {#each marks as mark, index (index)}
      <div class="highlight-line" style:left={percent(mark.at_ms)}></div>
    {/each}
    {#each drops as drop (drop.start_ms)}
      <div class="tl-drop" style:left={percent(drop.start_ms)} style:width={percent(drop.end_ms - drop.start_ms)}></div>
    {/each}
    {#each kept as part (part.start_ms)}
      <div class="kept" style:left={percent(part.start_ms)} style:width={percent(part.end_ms - part.start_ms)}></div>
    {/each}
    <div class="selection" style:left={percent(edits.start_ms)} style:right={percent(durationMs - edits.end_ms)}>
      <div
        class="handle handle--start"
        role="slider"
        tabindex="0"
        aria-label="Clip start"
        aria-valuemin="0"
        aria-valuemax={durationMs / 1000}
        aria-valuenow={edits.start_ms / 1000}
        aria-valuetext={clock(edits.start_ms)}
        onpointerdown={(event) => grab(event, "start")}
        onkeydown={(event) => onHandleKey(event, "start")}
      ></div>
      <div
        class="handle handle--end"
        role="slider"
        tabindex="0"
        aria-label="Clip end"
        aria-valuemin="0"
        aria-valuemax={durationMs / 1000}
        aria-valuenow={edits.end_ms / 1000}
        aria-valuetext={clock(edits.end_ms)}
        onpointerdown={(event) => grab(event, "end")}
        onkeydown={(event) => onHandleKey(event, "end")}
      ></div>
      <span class="handle-label handle-label--start" data-content>{clock(edits.start_ms)}</span>
      <span class="handle-label handle-label--end" data-content>{clock(edits.end_ms)}</span>
    </div>
    <!-- Keyed by place, not by time: a dragged split keeps its element and its pointer capture. -->
    {#each splits as at, index (index)}
      <button
        class="split"
        type="button"
        style:left={percent(at)}
        aria-label="Remove split {clock(at)}"
        title="Split at {clock(at)}: drag to move, Del removes it"
        onpointerdown={(event) => grabSplit(event, at)}
        onclick={(event) => {
          // A click on the ✕, or Enter and Space, removes the split.
          if (event.detail === 0 || (event.target as HTMLElement).closest(".split-remove")) onjoin(at);
        }}
        ondblclick={() => onjoin(at)}
        onkeydown={(event) => {
          if (onsplitkey(at, event.key)) {
            event.preventDefault();
            event.stopPropagation();
          }
        }}><span class="split-hit" aria-hidden="true"></span><span class="split-remove" aria-hidden="true">✕</span></button
      >
    {/each}
    {#each removed as part (part.start_ms)}
      <span class="cut-tag" style:left={percent(Math.max(part.start_ms, edits.start_ms))} title="Removed: {clock(part.start_ms)} to {clock(part.end_ms)}"
        ><Icon name="cross" /><span data-content>{seconds(part.end_ms - part.start_ms)}</span></span
      >
    {/each}
    {#each bands as band (band.start)}
      <span
        class="speed"
        style:left={percent(band.start)}
        style:width={percent(band.end - band.start)}
        title="{band.speed}: {seconds(band.end - band.start)} becomes {seconds(band.output)}"
        data-content>{band.speed}</span
      >
    {/each}
    {#if ghostsDiffer}
      {#each ghosts as ghost (ghost.start_ms)}
        <div class="ghost" style:left={percent(ghost.start_ms)} style:width={percent(ghost.end_ms - ghost.start_ms)} title="Quick cut uses this range"></div>
      {/each}
    {/if}
    <div class="playhead-grab" aria-hidden="true" style:left={percent(playheadMs)} onpointerdown={(event) => grab(event, "playhead", false)}>
      <div class="playhead"></div>
    </div>
  </div>
</div>
