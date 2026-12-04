<script lang="ts">
  import { onMount } from "svelte";

  import { backend } from "../backend";
  import { snapToSeconds } from "../budget";
  import SizeBadge from "../components/SizeBadge.svelte";
  import { duration, fileName, limitMb, mb } from "../format";
  import type { ClipMeta, ExportPrediction, ExportTarget } from "../types";

  let { path }: { path: string } = $props();

  type TargetKind = ExportTarget["kind"];
  const targets: { kind: TargetKind; label: string }[] = [
    { kind: "original", label: "Original" },
    { kind: "fit_20mb", label: "Fit 20 MB" },
    { kind: "fit_50mb", label: "Fit 50 MB" },
    { kind: "custom", label: "Custom" },
  ];

  let clip = $state<ClipMeta | null>(null);
  let audioBitrate = $state(128_000);
  let startMs = $state(0);
  let endMs = $state(0);
  let targetKind = $state<TargetKind>("fit_20mb");
  let customMb = $state(10);
  let copyAfter = $state(true);
  let title = $state("");
  let prediction = $state<ExportPrediction | null>(null);
  let copyPrediction = $state<ExportPrediction | null>(null);
  let notice = $state("");
  let busy = $state(false);
  let video = $state<HTMLVideoElement | null>(null);

  /** Shortest trim, so an export always has at least one keyframe interval. */
  const MIN_LENGTH_MS = 1_000;

  const target = $derived<ExportTarget>(
    targetKind === "custom"
      ? { kind: "custom", limit_bytes: Math.round(Math.max(customMb, 0.1) * 1_000_000) }
      : { kind: targetKind },
  );
  const copyRange = $derived(clip ? snapToSeconds(startMs, endMs, clip.duration_ms) : ([0, 0] as const));

  onMount(async () => {
    try {
      const [clips, config] = await Promise.all([
        backend.listClips({ game: null, favorites_only: false, query: null }),
        backend.readConfig(),
      ]);
      const found = clips.find((c) => c.path === path);
      if (!found) {
        notice = `This clip is not in the library: ${path}`;
        return;
      }
      clip = found;
      title = found.title ?? "";
      endMs = found.duration_ms;
      audioBitrate = config.audio.bitrate;
      copyAfter = config.clip.copy_to_clipboard;
      targetKind = config.clip.limit_bytes === 50_000_000 ? "fit_50mb" : "fit_20mb";
    } catch (err) {
      notice = String(err);
    }
  });

  // New predictions when the trim or the target changes. A late answer for
  // old values must not replace a newer one.
  let predictionRun = 0;
  $effect(() => {
    if (!clip || endMs - startMs < MIN_LENGTH_MS) {
      prediction = copyPrediction = null;
      return;
    }
    const run = ++predictionRun;
    const base = {
      source_width: clip.width,
      source_height: clip.height,
      source_fps: clip.fps,
      source_bytes: clip.bytes,
      source_duration_ms: clip.duration_ms,
      audio_bitrate: audioBitrate,
    };
    Promise.all([
      backend.predictExport({ ...base, start_ms: startMs, end_ms: endMs, target }),
      backend.predictExport({ ...base, start_ms: copyRange[0], end_ms: copyRange[1], target: { kind: "original" } }),
    ]).then(
      ([p, c]) => {
        if (run !== predictionRun) return;
        prediction = p;
        copyPrediction = c;
      },
      (err) => (notice = String(err)),
    );
  });

  function setStart(ms: number) {
    if (!clip) return;
    startMs = Math.min(Math.max(0, Math.round(ms)), endMs - MIN_LENGTH_MS);
  }

  function setEnd(ms: number) {
    if (!clip) return;
    endMs = Math.max(Math.min(clip.duration_ms, Math.round(ms)), startMs + MIN_LENGTH_MS);
  }

  async function exportClip(keyframeCopy: boolean) {
    if (!clip) return;
    busy = true;
    notice = keyframeCopy ? "Saving a copy." : "Exporting.";
    try {
      const out = await backend.exportClip({
        clip_path: clip.path,
        start_ms: startMs,
        end_ms: endMs,
        target: keyframeCopy ? { kind: "original" } : target,
        copy_to_clipboard: copyAfter,
        keyframe_copy: keyframeCopy,
      });
      notice = `Saved ${fileName(out.path)}, ${mb(out.bytes)} MB.${copyAfter ? " It is on the clipboard." : ""}`;
    } catch (err) {
      notice = String(err);
    }
    busy = false;
  }

  async function saveTitle(event: SubmitEvent) {
    event.preventDefault();
    if (!clip) return;
    try {
      clip = await backend.setTitle(clip.path, title || null);
      notice = "Title saved.";
    } catch (err) {
      notice = String(err);
    }
  }

  async function copy() {
    if (!clip) return;
    try {
      await backend.copyToClipboard(clip.path);
      notice = "Copied. Paste it in Discord with Ctrl+V.";
    } catch (err) {
      notice = String(err);
    }
  }
</script>

<section class="clip-screen" aria-labelledby="clip-heading">
  <p><a href="#/library">Back to the library</a></p>
  <h1 id="clip-heading">{clip ? (clip.title ?? fileName(clip.path)) : "Clip"}</h1>

  {#if clip}
    <p class="clip-facts">
      {clip.game}, {duration(clip.duration_ms)}, {clip.width}x{clip.height} {clip.fps} fps,
      <SizeBadge bytes={clip.bytes} limit={clip.limit_bytes} />
    </p>

    <!-- svelte-ignore a11y_media_has_caption -->
    <video class="player" bind:this={video} src={backend.mediaUrl(clip.path)} controls preload="metadata"></video>

    <fieldset class="trim">
      <legend>Trim</legend>
      <label>
        Start {duration(startMs)}
        <input
          type="range"
          min="0"
          max={clip.duration_ms}
          step="100"
          value={startMs}
          oninput={(e) => setStart(e.currentTarget.valueAsNumber)}
        />
      </label>
      <label>
        End {duration(endMs)}
        <input
          type="range"
          min="0"
          max={clip.duration_ms}
          step="100"
          value={endMs}
          oninput={(e) => setEnd(e.currentTarget.valueAsNumber)}
        />
      </label>
      <button type="button" onclick={() => video && setStart(video.currentTime * 1000)}>Start at playhead</button>
      <button type="button" onclick={() => video && setEnd(video.currentTime * 1000)}>End at playhead</button>
      <p>Length {duration(endMs - startMs)}</p>
    </fieldset>

    <fieldset class="targets">
      <legend>Target</legend>
      {#each targets as t (t.kind)}
        <label><input type="radio" name="target" value={t.kind} bind:group={targetKind} /> {t.label}</label>
      {/each}
      {#if targetKind === "custom"}
        <label>Limit (MB) <input type="number" min="0.1" step="0.1" bind:value={customMb} /></label>
      {/if}
    </fieldset>

    <section class="prediction" aria-live="polite" aria-label="Predicted export">
      {#if prediction}
        <p>
          Predicted size:
          <SizeBadge bytes={prediction.predicted_bytes} limit={prediction.limit_bytes} />
          Output: {prediction.output.width}x{prediction.output.height} {prediction.output.fps} fps
        </p>
        {#if prediction.video_bitrate === null}
          <p class="warning" role="alert">
            {limitMb(prediction.limit_bytes ?? 0)} MB is too small for {duration(prediction.duration_ms)} of video. Make the clip shorter.
          </p>
        {:else if prediction.output.below_quality_floor}
          <p class="warning">The quality will be low. A shorter clip looks better at this size.</p>
        {/if}
      {/if}
    </section>

    <label><input type="checkbox" bind:checked={copyAfter} /> Copy to the clipboard after export</label>

    <div class="export-actions">
      <button type="button" onclick={() => exportClip(true)} disabled={busy || !copyPrediction}>
        Save copy (instant{copyPrediction ? `, ${mb(copyPrediction.predicted_bytes)} MB` : ""})
      </button>
      <button
        type="button"
        onclick={() => exportClip(false)}
        disabled={busy || !prediction || prediction.video_bitrate === null}
      >
        Export
      </button>
    </div>
    <p class="hint">
      Save copy cuts on whole seconds ({duration(copyRange[0])} to {duration(copyRange[1])}) and keeps the original
      quality. Export cuts exactly and fits the target.
    </p>

    <form class="clip-title-form" onsubmit={saveTitle}>
      <label>Title <input type="text" bind:value={title} placeholder={fileName(clip.path)} /></label>
      <button type="submit">Save title</button>
    </form>
    <div class="clip-actions">
      <button type="button" onclick={copy}>Copy</button>
      <button type="button" onclick={() => clip && backend.openFolder(clip.path)}>Show in folder</button>
    </div>
  {/if}

  {#if notice}<p class="notice" role="status">{notice}</p>{/if}
</section>
