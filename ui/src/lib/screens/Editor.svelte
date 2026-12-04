<script lang="ts">
  import { onMount, tick } from "svelte";

  import { app, errorText, showSnack } from "../app.svelte";
  import { backend } from "../backend";
  import { snapToSeconds, targetLimit } from "../budget";
  import Help from "../components/Help.svelte";
  import Icon from "../components/Icon.svelte";
  import InfoBar from "../components/InfoBar.svelte";
  import KeysList from "../components/KeysList.svelte";
  import Mark from "../components/Mark.svelte";
  import Menu, { type MenuItem } from "../components/Menu.svelte";
  import Select from "../components/Select.svelte";
  import SizeBadge from "../components/SizeBadge.svelte";
  import Slider from "../components/Slider.svelte";
  import StatusBar from "../components/StatusBar.svelte";
  import Timeline from "../components/Timeline.svelte";
  import { clock, dateText, duration, fileName, format, limitMb, mb, seconds, timeOfDay } from "../format";
  import type { ClipMeta, ExportPrediction, ExportPredictionRequest, ExportTarget } from "../types";

  // The editor (design/v2/spec.md section 6): the player, the transport, the
  // timeline and the export panel with targets, the predicted size and the actions.

  let { path }: { path: string } = $props();

  const KEYS: [string, string][] = [
    ["Space", "Play"],
    ["Left/Right", "1 s"],
    [",/.", "1 frame"],
    ["I/O", "Start/End"],
    ["M", "Mute"],
    ["1-4", "Target"],
    ["Ctrl+Enter", "Export"],
    ["Ctrl+S", "Save copy"],
    ["Ctrl+C", "Copy"],
    ["Esc", "Back"],
  ];
  type Kind = ExportTarget["kind"];
  const TARGETS: { kind: Kind; name: string }[] = [
    { kind: "original", name: "Original" },
    { kind: "fit_20mb", name: "Fit 20 MB" },
    { kind: "fit_50mb", name: "Fit 50 MB" },
    { kind: "custom", name: "Custom" },
  ];

  let clip = $state<ClipMeta | null>(null);
  let missing = $state(false);
  let startMs = $state(0);
  let endMs = $state(0);
  let playheadMs = $state(0);
  let playing = $state(false);
  let muted = $state(false);
  let volume = $state(70);
  let kind = $state<Kind>("original");
  let customMb = $state(25);
  let customHeight = $state<number | null>(null);
  let customFps = $state<number | null>(null);
  let predictions = $state<Partial<Record<Kind, ExportPrediction>>>({});
  let copyPrediction = $state<ExportPrediction | null>(null);
  /** Longest whole-second selections for the tooltips, `null` when no length helps. */
  let fitsSeconds = $state<number | null>(null);
  let keeps60Seconds = $state<number | null>(null);

  type Phase = { kind: "ready" } | { kind: "exporting"; part: number; doneMs: number; totalMs: number } | { kind: "done"; made: ClipMeta };
  let phase = $state<Phase>({ kind: "ready" });
  let exportFailed = $state(false);
  let menuOpen = $state(false);
  let renaming = $state(false);

  let video = $state<HTMLVideoElement | null>(null);
  let moreButton = $state<HTMLButtonElement | null>(null);
  let titleInput = $state<HTMLInputElement | null>(null);
  let copyAgain = $state<HTMLButtonElement | null>(null);

  const audioBitrate = $derived(app.config?.audio.bitrate ?? 128_000);
  const clipLimit = $derived(clip?.limit_bytes ?? app.config?.clip.limit_bytes ?? 20_000_000);
  const target = $derived.by((): ExportTarget => {
    if (kind !== "custom") return { kind } as ExportTarget;
    return { kind: "custom", limit_bytes: Math.round(Math.max(customMb, 0.1) * 1_000_000), max_height: customHeight, max_fps: customFps };
  });
  const limitFor = (k: Kind) => (k === "original" ? clipLimit : (targetLimit(k === "custom" ? target : ({ kind: k } as ExportTarget)) ?? clipLimit));
  const prediction = $derived(predictions[kind] ?? null);
  const limit = $derived(limitFor(kind));
  const over = $derived(prediction !== null && prediction.predicted_bytes > limit);
  const whole = $derived(clip !== null && startMs === 0 && endMs === clip.duration_ms);
  const copyRange = $derived(clip ? snapToSeconds(startMs, endMs, clip.duration_ms) : ([0, 0] as [number, number]));
  const exporting = $derived(phase.kind === "exporting");

  /** The first notice that applies (design/spec.md section 6.5). */
  const notice = $derived.by((): { kind: "warning" | "info"; title: string; tip: string } | null => {
    if (!clip || !prediction || over) return null;
    const original = predictions.original;
    const lengthS = Math.round((endMs - startMs) / 1000);
    if (prediction.output.below_quality_floor) {
      const fix = limit < 50_000_000 ? "a shorter selection or Fit 50 MB" : "a shorter selection";
      return { kind: "warning", title: "Low quality", tip: `${lengthS} s is long for ${limitMb(limit)} MB, so use ${fix}.` };
    }
    if (kind !== "original" && prediction.output.fps === 30 && clip.fps >= 60 && keeps60Seconds !== null) {
      return { kind: "warning", title: "30 fps", tip: `A selection of ${keeps60Seconds} s or less keeps 60 fps.` };
    }
    if (kind !== "original" && original && original.predicted_bytes <= limit && prediction.video_bitrate === original.video_bitrate) {
      return { kind: "info", title: "Already fits", tip: `This clip already fits ${limitMb(limit)} MB, so Save copy or Copy is enough.` };
    }
    if (app.status?.state === "buffering" && app.status.game) {
      return { kind: "warning", title: "Game running", tip: "An export uses the graphics card and can lower the FPS of the game." };
    }
    return null;
  });

  const overTip = $derived(
    `Discord rejects this file, so use Fit ${limitMb(clipLimit)} MB${fitsSeconds !== null && fitsSeconds >= 1 ? ` or a selection of ${fitsSeconds} s or less` : ""}.`,
  );

  function request(start: number, end: number, t: ExportTarget): ExportPredictionRequest | null {
    if (!clip || end <= start) return null;
    return {
      source_width: clip.width,
      source_height: clip.height,
      source_fps: clip.fps,
      source_bytes: clip.bytes,
      source_duration_ms: clip.duration_ms,
      start_ms: start,
      end_ms: end,
      target: t,
      audio_bitrate: audioBitrate,
    };
  }

  /** The longest whole-second selection from the start for which `ok` is true. */
  async function longest(t: ExportTarget, ok: (p: ExportPrediction) => boolean): Promise<number | null> {
    if (!clip) return null;
    let low = 0;
    let high = Math.floor((endMs - startMs) / 1000);
    while (low < high) {
      const middle = Math.ceil((low + high) / 2);
      const req = request(startMs, Math.min(startMs + middle * 1000, clip.duration_ms), t);
      if (req && ok(await backend.predictExport(req))) low = middle;
      else high = middle - 1;
    }
    return low > 0 ? low : null;
  }

  // New predictions when the selection or the target changes. A late answer
  // for old values must not replace a newer one.
  let run = 0;
  $effect(() => {
    if (!clip) return;
    const id = ++run;
    const start = startMs;
    const end = endMs;
    const custom = target;
    const kinds = TARGETS.map((t) => t.kind);
    void (async () => {
      try {
        const results = await Promise.all(
          kinds.map((k) => backend.predictExport(request(start, end, k === "custom" ? custom : ({ kind: k } as ExportTarget))!)),
        );
        const [copyStart, copyEnd] = snapToSeconds(start, end, clip!.duration_ms);
        const copy = await backend.predictExport(request(copyStart, copyEnd, { kind: "original" })!);
        if (id !== run) return;
        predictions = Object.fromEntries(kinds.map((k, index) => [k, results[index]]));
        copyPrediction = copy;
        const selected = results[kinds.indexOf(kind)];
        const selectedLimit = limitFor(kind);
        fitsSeconds = selected.predicted_bytes > selectedLimit ? await longest(selected.target, (p) => p.predicted_bytes <= selectedLimit) : null;
        keeps60Seconds = selected.output.fps === 30 ? await longest(selected.target, (p) => p.output.fps >= 60) : null;
      } catch (err) {
        console.warn(errorText(err));
      }
    })();
  });

  function setRange(start: number, end: number) {
    if (exporting) return;
    startMs = start;
    endMs = end;
    exportFailed = false;
    if (phase.kind === "done") phase = { kind: "ready" };
  }

  function seek(ms: number) {
    if (!video || !clip) return;
    const top = Number.isFinite(video.duration) ? video.duration * 1000 : clip.duration_ms;
    const at = Math.min(Math.max(ms, 0), Math.min(clip.duration_ms, top));
    video.currentTime = at / 1000;
    playheadMs = at;
  }

  async function togglePlay() {
    if (!video) return;
    if (video.paused) {
      if (playheadMs < startMs || playheadMs >= endMs - 50) seek(startMs);
      await video.play().catch(() => {});
    } else video.pause();
  }

  /** Follow the video while it plays. At the selection end, play goes back to the start. */
  function follow() {
    if (!video || video.paused) return;
    playheadMs = video.currentTime * 1000;
    if (playheadMs >= endMs) seek(startMs);
    requestAnimationFrame(follow);
  }

  async function copy(paths: string[], bytes: number, clipLimitBytes: number) {
    try {
      await backend.copyToClipboard(paths);
      if (bytes > clipLimitBytes) {
        showSnack({
          icon: "cross",
          text: `Over ${limitMb(clipLimitBytes)} MB`,
          action: { label: "Fit", primary: true, run: () => (kind = clipLimitBytes === 50_000_000 ? "fit_50mb" : "fit_20mb") },
        });
      } else showSnack({ icon: "check", text: "Copied", keys: ["Ctrl", "V"] });
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  async function exportNow() {
    if (!clip || exporting || !prediction || prediction.video_bitrate === null) return;
    if (kind === "original" && whole) return copy([clip.path], clip.bytes, clipLimit);
    exportFailed = false;
    phase = { kind: "exporting", part: 0, doneMs: 0, totalMs: endMs - startMs };
    try {
      const made = await backend.exportClip({
        clip_path: clip.path,
        start_ms: startMs,
        end_ms: endMs,
        target,
        copy_to_clipboard: true,
        keyframe_copy: false,
      });
      phase = { kind: "done", made };
      await tick();
      copyAgain?.focus();
    } catch (err) {
      phase = { kind: "ready" };
      exportFailed = errorText(err) !== "cancelled";
    }
  }

  async function saveCopy() {
    if (!clip || exporting || whole) return;
    exportFailed = false;
    try {
      const made = await backend.exportClip({
        clip_path: clip.path,
        start_ms: startMs,
        end_ms: endMs,
        target: { kind: "original" },
        copy_to_clipboard: false,
        keyframe_copy: true,
      });
      const madeLimit = made.limit_bytes ?? clipLimit;
      showSnack({
        icon: "check",
        text: "Saved",
        badge: { bytes: made.bytes, limit: madeLimit },
        action: { label: "Copy", run: () => copy([made.path], made.bytes, madeLimit) },
      });
    } catch {
      exportFailed = true;
    }
  }

  async function setFavorite() {
    if (!clip) return;
    try {
      clip = await backend.setFavorite(clip.path, !clip.favorite);
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  async function finishRename(save: boolean) {
    if (!clip || !renaming) return;
    renaming = false;
    const title = titleInput?.value.trim() || null;
    if (save && title !== clip.title) {
      try {
        clip = await backend.setTitle(clip.path, title);
      } catch {
        showSnack({ icon: "cross", text: "Failed" });
      }
    }
  }

  async function remove() {
    if (!clip) return;
    const gone = clip;
    try {
      await backend.deleteClip(gone.path);
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
      return;
    }
    location.hash = "#/library";
    showSnack({
      icon: null,
      text: "Deleted",
      undo: true,
      action: { label: "Undo", hint: "Ctrl+Z", run: () => void backend.undoDelete(gone.path).then(() => (location.hash = `#/editor/${encodeURIComponent(gone.path)}`)) },
    });
  }

  const menuItems = $derived<(MenuItem | null)[]>([
    { label: clip?.favorite ? "Unfavorite" : "Favorite", hint: "F", run: setFavorite },
    { label: "Rename", hint: "F2", run: () => (renaming = true) },
    { label: "Folder", run: () => clip && void backend.openFolder(clip.path) },
    null,
    { label: "Delete", hint: "Del", run: remove },
  ]);

  $effect(() => {
    if (renaming && titleInput) {
      titleInput.focus();
      titleInput.select();
    }
  });

  function onWindowKey(event: KeyboardEvent) {
    if (!clip || app.keysOpen || event.defaultPrevented || menuOpen || renaming) return;
    const target = event.target as HTMLElement;
    const typing = target instanceof HTMLInputElement && (target.type === "text" || target.type === "number");
    const ctrl = event.ctrlKey || event.metaKey;
    const control = target.closest("button, [role=radio], [role=switch], input, [role=slider]") !== null;
    const key = event.key;
    if (ctrl && key === "Enter") void exportNow();
    else if (ctrl && key.toLowerCase() === "s") void saveCopy();
    else if (ctrl && key.toLowerCase() === "c" && !typing) void copy([clip.path], clip.bytes, clipLimit);
    else if (key === "Escape") location.hash = "#/library";
    else if (typing || ctrl || event.altKey) return;
    else if (key === " " && !control) void togglePlay();
    else if (key === "ArrowLeft" || key === "ArrowRight") seek(playheadMs + (key === "ArrowRight" ? 1000 : -1000));
    else if (key === "," || key === ".") seek(playheadMs + (key === "." ? 1 : -1) * (1000 / clip.fps));
    else if (key.toLowerCase() === "i") setRange(Math.min(Math.round(playheadMs), endMs - 1000), endMs);
    else if (key.toLowerCase() === "o") setRange(startMs, Math.max(Math.round(playheadMs), startMs + 1000));
    else if (key.toLowerCase() === "m") muted = !muted;
    else if (["1", "2", "3", "4"].includes(key) && !exporting) kind = TARGETS[Number(key) - 1].kind;
    else if (key.toLowerCase() === "f") void setFavorite();
    else if (key === "F2") renaming = true;
    else if (key === "Delete") void remove();
    else return;
    event.preventDefault();
  }

  onMount(() => {
    void (async () => {
      const clips = await backend.listClips({ game: null, favorites_only: false, query: null, sort: "newest" });
      const found = clips.find((c) => c.path === path);
      if (!found) {
        missing = true;
        return;
      }
      clip = found;
      endMs = found.duration_ms;
      const limitBytes = found.limit_bytes ?? app.config?.clip.limit_bytes ?? 20_000_000;
      kind = found.bytes <= limitBytes ? "original" : limitBytes === 50_000_000 ? "fit_50mb" : limitBytes === 20_000_000 ? "fit_20mb" : "custom";
      customMb = limitBytes / 1_000_000;
    })();
    const stop = backend.onEvent((event) => {
      if (event.type === "export_progress" && phase.kind === "exporting" && event.total_ms > 0) {
        phase = { kind: "exporting", part: event.done_ms / event.total_ms, doneMs: event.done_ms, totalMs: event.total_ms };
      }
    });
    window.addEventListener("keydown", onWindowKey);
    return () => {
      stop();
      window.removeEventListener("keydown", onWindowKey);
    };
  });

  $effect(() => {
    if (video) {
      video.volume = volume / 100;
      video.muted = muted;
    }
  });

  const heightOptions = $derived(
    clip ? [{ value: 0, label: "Source" }, ...[1440, 1080, 900, 720].filter((h) => h < clip!.height).map((h) => ({ value: h, label: String(h) }))] : [],
  );
  const fpsOptions = $derived(clip ? [clip.fps, ...(clip.fps > 30 ? [30] : [])].map((f) => ({ value: f, label: String(f) })) : []);
</script>

{#if clip}
  {@const c = clip}
  <div class="editor">
    <header class="editor-header">
      <a class="icon-btn" href="#/library" aria-label="Library" title="Library (Esc)"><Icon name="back" /><span class="hint">Esc</span></a>
      <div class="editor-heading">
        {#if renaming}
          <input
            class="input input--title"
            type="text"
            value={c.title ?? ""}
            placeholder={c.game}
            maxlength="80"
            aria-label="Clip title"
            bind:this={titleInput}
            onkeydown={(event) => {
              event.stopPropagation();
              if (event.key === "Enter") void finishRename(true);
              if (event.key === "Escape") void finishRename(false);
            }}
            onblur={() => finishRename(true)}
          />
        {:else}
          <h1 class="editor-title" data-content>{c.title ?? c.game}</h1>
        {/if}
        <p class="editor-meta" data-content>
          {c.game} · {dateText(c.created_unix_ms)}, {timeOfDay(c.created_unix_ms)} · {duration(c.duration_ms)} · {format(c.width, c.height, c.fps)}
        </p>
      </div>
      <SizeBadge bytes={c.bytes} limit={clipLimit} />
      <button class="btn" type="button" onclick={() => copy([c.path], c.bytes, clipLimit)}>Copy<span class="hint">Ctrl+C</span></button>
      <span class="menu-anchor">
        <button
          class="icon-btn"
          type="button"
          aria-label="More"
          title="More"
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          bind:this={moreButton}
          onclick={() => (menuOpen = !menuOpen)}><Icon name="more" /></button
        >
        {#if menuOpen}
          <Menu
            items={menuItems}
            aria="Clip"
            end
            onclose={(chosen) => {
              menuOpen = false;
              if (!chosen) moreButton?.focus();
            }}
          />
        {/if}
      </span>
    </header>

    <section class="editor-main" aria-label="Player">
      <div class="player">
        <!-- svelte-ignore a11y_media_has_caption -->
        <video
          src={backend.mediaUrl(c.path)}
          preload="auto"
          bind:this={video}
          onclick={togglePlay}
          onplay={() => {
            playing = true;
            follow();
          }}
          onpause={() => (playing = false)}
          onseeked={() => video && !playing && (playheadMs = video.currentTime * 1000)}
        ></video>
      </div>
      <div class="transport">
        <button class="icon-btn" type="button" aria-label={playing ? "Pause" : "Play"} title="{playing ? 'Pause' : 'Play'} (Space)" onclick={togglePlay}
          ><Icon name={playing ? "pause" : "play"} /><span class="hint">Space</span></button
        >
        <span class="transport-time" data-content><b>{clock(playheadMs)}</b> / {clock(c.duration_ms)}</span>
        <div class="transport-end">
          <span data-content title="Selection: {clock(startMs)} to {clock(endMs)} · {seconds(endMs - startMs)}">{seconds(endMs - startMs)}</span>
          <button class="icon-btn icon-btn--quiet" type="button" aria-label={muted ? "Unmute" : "Mute"} title="{muted ? 'Unmute' : 'Mute'} (M)" onclick={() => (muted = !muted)}
            ><Icon name={muted ? "muted" : "volume"} /><span class="hint">M</span></button
          >
          <Slider value={volume} aria="Player volume" small onchange={(value) => (volume = value)} />
        </div>
      </div>
      <Timeline
        durationMs={c.duration_ms}
        fps={c.fps}
        {startMs}
        {endMs}
        {playheadMs}
        locked={exporting}
        mediaUrl={backend.mediaUrl(c.path)}
        onrange={setRange}
        onseek={(ms) => seek(ms)}
      />
    </section>

    <aside class="panel" aria-label="Export">
      <h2 class="label">Export</h2>
      {#if phase.kind === "done"}
        {@const made = phase.made}
        <div class="result" role="status">
          <p class="result-title">
            <Mark kind="ok" />Copied<Help subject="Copied" text="The new clip is on the clipboard and in the library, under Today." end />
          </p>
          <div class="result-row">
            <SizeBadge bytes={made.bytes} limit={made.limit_bytes ?? clipLimit} />
            <span class="snackbar-keys"><span class="kbd">Ctrl</span>+<span class="kbd">V</span></span>
          </div>
          <span class="path" data-content>{fileName(made.path)}</span>
          <div class="result-row">
            <button class="btn" type="button" bind:this={copyAgain} onclick={() => copy([made.path], made.bytes, made.limit_bytes ?? clipLimit)}>Copy again</button>
            <button class="btn" type="button" onclick={() => backend.openFolder(made.path)}>Folder</button>
          </div>
        </div>
        <div class="export-actions">
          <button class="btn btn--block" type="button" onclick={() => (phase = { kind: "ready" })}><span>New export</span></button>
        </div>
      {:else}
        <div class="targets" class:is-disabled={exporting} role="radiogroup" aria-label="Export target">
          {#each TARGETS as t, index (t.kind)}
            {@const p = predictions[t.kind]}
            <label class="target" class:is-selected={kind === t.kind}>
              <span class="hint">{index + 1}</span>
              <input class="visually-hidden" type="radio" name="target" value={t.kind} checked={kind === t.kind} disabled={exporting} onchange={() => (kind = t.kind)} />
              <span class="radio-mark"></span>
              <span class="target-name">{t.name}</span>
              {#if p && (t.kind !== "custom" || kind === "custom")}
                <SizeBadge bytes={p.predicted_bytes} limit={limitFor(t.kind)} />
              {/if}
            </label>
          {/each}
        </div>
        {#if kind === "custom"}
          <div class="custom-fields">
            <span>Limit</span>
            <div>
              <input
                class="input input--number"
                type="number"
                min="1"
                max="1000"
                step="1"
                aria-label="Limit in MB"
                value={customMb}
                disabled={exporting}
                onchange={(event) => (customMb = Math.min(Math.max(event.currentTarget.valueAsNumber || 1, 1), 1000))}
              /><span class="field-unit">MB</span>
            </div>
            <span>Height</span>
            <div><Select options={heightOptions} value={customHeight ?? 0} aria="Height" disabled={exporting} onchange={(value) => (customHeight = value === 0 ? null : value)} /></div>
            <span>FPS</span>
            <div><Select options={fpsOptions} value={customFps ?? c.fps} aria="FPS" disabled={exporting} onchange={(value) => (customFps = value === c.fps ? null : value)} /></div>
          </div>
        {/if}

        {#if phase.kind === "exporting"}
          {@const percent = Math.round(phase.part * 100)}
          <div class="size-meter" role="status" aria-live="polite">
            <span class="label">Exporting</span>
            <div class="size-meter-figure"><span data-content>{percent}%</span></div>
            <div class="progress" role="progressbar" aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100" aria-label="Export progress">
              <div class="progress-fill" style:width="{percent}%"></div>
            </div>
            <div class="size-meter-format">
              <span data-content
                >{(phase.doneMs / 1000).toFixed(1)}/{(phase.totalMs / 1000).toFixed(1)} s{prediction
                  ? ` · ${format(prediction.output.width, prediction.output.height, prediction.output.fps)}`
                  : ""}</span
              >
            </div>
          </div>
          <div class="export-actions">
            <button class="btn btn--large btn--block" type="button" onclick={() => backend.cancelExport()}><span>Cancel</span></button>
          </div>
        {:else}
          {#if prediction}
            {@const fill = over ? (limit / prediction.predicted_bytes) * 100 : Math.min(100, (prediction.predicted_bytes / limit) * 100)}
            <div class="size-meter" role="status">
              <span class="label">Predicted</span>
              <div class="size-meter-figure">
                <span data-content>{mb(prediction.predicted_bytes)}</span><small data-content>/{limitMb(limit)} MB</small><Mark kind={over ? "fail" : "ok"} />
              </div>
              <div class="size-meter-bar">
                <div class="size-meter-fill" style:width="{fill}%"></div>
                {#if over}<div class="size-meter-over" style:left="{fill}%"></div>{/if}
                <div class="size-meter-limit" style:left="{over ? fill : 100}%"></div>
              </div>
              <div class="size-meter-format">
                {#if over}<span class="size-meter-over-by" data-content>+{mb(prediction.predicted_bytes - limit)} MB</span>{/if}
                <span data-content>{format(prediction.output.width, prediction.output.height, prediction.output.fps)} · {seconds(prediction.duration_ms)}</span>
                {#if over}<Help subject="Over the limit" text={overTip} end />{/if}
              </div>
            </div>
          {/if}
          {#if exportFailed}
            <InfoBar kind="error" title="Export failed" tip="The encoder returned an error, and the original clip did not change.">
              {#snippet actions()}<button class="btn" type="button" onclick={exportNow}>Retry</button>{/snippet}
            </InfoBar>
          {:else if notice}
            <InfoBar kind={notice.kind} title={notice.title} tip={notice.tip} />
          {/if}
          <div class="export-actions">
            <div class="action-row">
              {#if kind === "original" && whole}
                <button class="btn btn--primary btn--large btn--block" type="button" onclick={exportNow}><span>Copy</span><span class="hint">Ctrl+C</span></button>
              {:else}
                <button class="btn btn--primary btn--large btn--block" type="button" disabled={!prediction || prediction.video_bitrate === null} onclick={exportNow}
                  ><span>Export</span><span class="hint">Ctrl+Enter</span></button
                >
              {/if}
              <Help subject="Export" text="Export encodes the selection again for the target and copies the new clip." end up />
            </div>
            <div class="action-row">
              <button class="btn btn--block" type="button" disabled={whole} onclick={saveCopy}><span>Save copy</span><span class="hint">Ctrl+S</span></button>
              <Help
                subject="Save copy"
                text={whole
                  ? "Move a handle first, because this is the whole clip."
                  : `Save copy is instant and keeps the quality, but cuts on whole seconds (${duration(copyRange[0])} to ${duration(copyRange[1])}, ${copyPrediction ? mb(copyPrediction.predicted_bytes) : "?"} MB).`}
                end
                up
              />
            </div>
          </div>
        {/if}
      {/if}
    </aside>
  </div>
  {#if app.keysOpen}<KeysList items={KEYS} />{/if}
  <StatusBar mode="Editor"><span class="path" data-content>{fileName(c.path)}</span></StatusBar>
{:else}
  <div class="empty">
    {#if missing}
      <p class="empty-line"><Mark kind="info" />No clip</p>
      <a class="btn" href="#/library">Library</a>
    {/if}
  </div>
  <StatusBar mode="Editor" />
{/if}
