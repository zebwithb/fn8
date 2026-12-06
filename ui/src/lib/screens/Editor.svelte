<script lang="ts">
  import { onMount, tick } from "svelte";

  import { app, claimJob, CONFIRM_MS, errorText, showSnack } from "../app.svelte";
  import { audioBuffer } from "../audio";
  import { backend } from "../backend";
  import { clipEncode, resolutionHeight, snapSegments, targetLimit } from "../budget";
  import Help from "../components/Help.svelte";
  import Icon from "../components/Icon.svelte";
  import InfoBar from "../components/InfoBar.svelte";
  import KeysList from "../components/KeysList.svelte";
  import Mark from "../components/Mark.svelte";
  import Menu, { type MenuItem } from "../components/Menu.svelte";
  import Segmented from "../components/Segmented.svelte";
  import Select from "../components/Select.svelte";
  import SizeBadge from "../components/SizeBadge.svelte";
  import Slider from "../components/Slider.svelte";
  import StatusBar from "../components/StatusBar.svelte";
  import Switch from "../components/Switch.svelte";
  import Timeline, { type LaneView } from "../components/Timeline.svelte";
  import {
    EditHistory,
    SPEEDS,
    TEXT_HEIGHT,
    addText,
    canToggleRemove,
    cropFrame,
    cropWidth,
    forExport,
    hasEdits,
    isCutsOnly,
    joinSplit,
    keptSegments,
    moveSplit,
    moveTextTime,
    newEdits,
    outputMs,
    partIndexAt,
    removeText,
    removedMs,
    setCrop,
    setHandles,
    setMix,
    setSpeed,
    setText,
    setTrack,
    speedParts,
    splitNear,
    splitOrJoin,
    stepSpeed,
    textIndexAt,
    toggleRemove,
    trackMix,
    truncateOutput,
    validateEdits,
  } from "../edits";
  import { followExport, originalOf } from "../exports";
  import { approxTime, clock, dateText, duration, exportFailure, fileName, format, limitMb, mb, seconds, timeOfDay } from "../format";
  import { Player, type PlayerLanes } from "../player";
  import type { ClipEdits, ClipMeta, ExportPrediction, ExportPredictionRequest, ExportTarget, LevelColumn, Segment, Speed, TrackId } from "../types";
  import { keptPeakDb } from "../waveform";

  // The editor (design/v2/spec.md section 6, version 2.1): the player with the
  // crop frame and the text items, the transport, the edit tools, the timeline
  // with a lane for each sound track, and the export panel. Each edit is one
  // ClipEdits value (WP-U3): fn8 stores it with the clip while the user edits,
  // Ctrl+Z and Ctrl+Y walk its history, and the export gets it.

  let { path }: { path: string } = $props();

  const KEYS: [string, string][] = [
    ["Space", "Play"],
    ["Left/Right", "1 s"],
    [",/.", "1 frame"],
    ["I/O", "Start/End"],
    ["S", "Split"],
    ["X", "Remove"],
    ["[/]", "Speed"],
    ["C", "Crop"],
    ["T", "Text"],
    ["Shift+1-3", "Mute track"],
    ["M", "Mute player"],
    ["Ctrl+Z", "Undo"],
    ["Ctrl+Y", "Redo"],
    ["1-4", "Target"],
    ["Ctrl+Enter", "Export"],
    ["Q", "Queue"],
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
  /** The lanes of a clip with tracks, in the order of the editor (spec section 6.13). */
  const TRACK_ORDER: TrackId[] = ["game", "discord", "music", "mic"];
  /** The edits wait this long after the last change before fn8 stores them. */
  const SAVE_DELAY_MS = 400;
  /** A Cascadia Mono character is about this part of its font size wide. */
  const CHAR_WIDTH = 0.6;

  let clip = $state<ClipMeta | null>(null);
  let missing = $state(false);
  /** Each edit makes a new value (src/lib/edits.ts), so the value needs no deep state. */
  let edits = $state.raw<ClipEdits>(newEdits(1));
  /** False until the stored edits are loaded: nothing is stored before. */
  let loaded = $state(false);
  const history = new EditHistory();
  /** Changes with each step of the history, so `canUndo` follows it. */
  let historyTick = $state(0);
  let playheadMs = $state(0);
  let playing = $state(false);
  let muted = $state(false);
  let volume = $state(70);
  let kind = $state<Kind>("original");
  /** The fields of the Custom target (design/v2/spec.md section 15.7). The size mode applies with Advanced on. */
  let customMode = $state<"limit" | "bitrate" | "quality">("limit");
  let customMb = $state(25);
  let customMbps = $state(20);
  let customQuality = $state(80);
  /** The field `Resolution`: a fixed height, `null` for Auto. */
  let customHeight = $state<number | null>(null);
  /** The field `FPS`: `null` for the frame rate of the settings. */
  let customFps = $state<number | null>(null);
  let predictions = $state<Partial<Record<Kind, ExportPrediction>>>({});
  let copyPrediction = $state<ExportPrediction | null>(null);
  /** Longest whole-second export lengths for the tooltips, `null` when no length helps. */
  let fitsSeconds = $state<number | null>(null);
  let keeps60Seconds = $state<number | null>(null);
  /** True for 2 s after a click on Export: the button shows `Queued` and does nothing (spec section 15.7). */
  let queuedShown = $state(false);
  let queuedTimer: number | undefined;
  /** False when the Smooth helper files are missing: the Smooth switch is off and disabled. */
  let smoothAvailable = $state(true);
  let menuOpen = $state(false);
  let renaming = $state(false);
  let selectedText = $state<number | null>(null);
  let editingText = $state(false);
  /** The waveform columns of the lane width. */
  let columns = $state(0);
  /** The waveforms that the editor has: `<lane>:<columns>`. */
  let levels = $state.raw<Record<string, LevelColumn[]>>({});
  /** The decoded tracks for the player. */
  let tracksAudio = $state.raw<Partial<Record<TrackId, { buffer: AudioBuffer; startMs: number; gainDb: number }>>>({});
  /** The size of the picture box in px. */
  let pictureW = $state(0);
  let pictureH = $state(0);

  let video = $state<HTMLVideoElement | null>(null);
  let playerBox = $state<HTMLElement | null>(null);
  let moreButton = $state<HTMLButtonElement | null>(null);
  let titleInput = $state<HTMLInputElement | null>(null);
  let textInput = $state<HTMLInputElement | null>(null);
  let player = $state.raw<Player | null>(null);

  const durationMs = $derived(clip?.duration_ms ?? 1);
  const frameMs = $derived(1000 / (clip?.fps || 60));
  const oldClip = $derived((clip?.tracks.length ?? 0) === 0);
  const trackIds = $derived(TRACK_ORDER.filter((id) => clip?.tracks.some((t) => t.id === id)));
  const exportEdits = $derived(forExport(edits));
  const valid = $derived(clip !== null && validateEdits(exportEdits, durationMs) === null);
  const kept = $derived(keptSegments(edits));
  const keptRanges = $derived<Segment[]>(kept.map(({ start_ms, end_ms }) => ({ start_ms, end_ms })));
  const output = $derived(outputMs(edits));
  const part = $derived(edits.parts[partIndexAt(edits, playheadMs)]);
  const splitAtPlayhead = $derived(splitNear(edits, playheadMs, frameMs));
  const whole = $derived(keptRanges.length === 1 && keptRanges[0].start_ms === 0 && keptRanges[0].end_ms === durationMs);
  const cutsOnly = $derived(isCutsOnly(exportEdits));
  const edited = $derived(hasEdits(exportEdits, durationMs));
  const copySegments = $derived(snapSegments(keptRanges, durationMs));
  const canUndo = $derived(historyTick >= 0 && history.canUndo);
  const shownText = $derived(selectedText ?? textIndexAt(edits, playheadMs));
  const frame = $derived(clip && edits.crop_9x16 !== null ? cropFrame(edits.crop_9x16, clip.width, clip.height) : null);

  const encode = $derived(app.config ? clipEncode(app.config) : null);
  const advancedOn = $derived(app.config?.advanced.enabled ?? false);
  const audioBitrate = $derived(encode?.audio_bitrate ?? 128_000);
  const clipLimit = $derived(clip?.limit_bytes ?? null);
  /** The highest limit of the field `Limit`: 50 MB, or 10000 MB with Advanced on. */
  const maxCustomMb = $derived(advancedOn ? 10_000 : 50);
  const target = $derived.by((): ExportTarget => {
    if (kind !== "custom") return { kind } as ExportTarget;
    const fields = { max_height: customHeight, max_fps: customFps };
    if (advancedOn && customMode === "bitrate") return { kind: "bitrate", video_bitrate: customMbps * 1_000_000, ...fields };
    if (advancedOn && customMode === "quality") return { kind: "quality", quality: customQuality, ...fields };
    return { kind: "custom", limit_bytes: Math.round(Math.min(Math.max(customMb, 0.1), maxCustomMb) * 1_000_000), ...fields };
  });
  /** The limit of a target: `null` for a target with no limit (Bitrate, Quality, Original of a clip with no limit). */
  const limitFor = (k: Kind) => (k === "original" ? clipLimit : targetLimit(k === "custom" ? target : ({ kind: k } as ExportTarget)));
  const prediction = $derived(predictions[kind] ?? null);
  const limit = $derived(limitFor(kind));
  const over = $derived(prediction !== null && limit !== null && prediction.predicted_bytes > limit);
  /** The predicted size of a Quality target is an estimate. */
  const estimate = $derived(target.kind === "quality");

  /** The lanes of the timeline: one for each track, or one `Mix` lane for an old clip. */
  const lanes = $derived.by((): LaneView[] => {
    if (!clip) return [];
    if (oldClip) {
      const mix = levels[`mix:${columns}`] ?? null;
      return [{ name: "Mix", number: 1, levels: mix, gainDb: edits.mix_gain_db, muted: edits.mix_muted, peakDb: mix && keptPeakDb(mix, durationMs, keptRanges, 0) }];
    }
    return trackIds.map((id, index) => {
      const lane = levels[`${id}:${columns}`] ?? null;
      const mixOf = trackMix(edits, id);
      const name = clip!.tracks.find((t) => t.id === id)!.title;
      return { name, number: index + 1, levels: lane, gainDb: mixOf.gain_db, muted: mixOf.muted, peakDb: lane && keptPeakDb(lane, durationMs, keptRanges, 0) };
    });
  });

  /** The lanes for the player. */
  const playerLanes = $derived.by((): PlayerLanes => {
    if (oldClip) return { kind: "mix", gainDb: edits.mix_gain_db, muted: edits.mix_muted };
    return {
      kind: "tracks",
      lanes: trackIds.flatMap((id) => {
        const audio = tracksAudio[id];
        if (!audio) return [];
        const mixOf = trackMix(edits, id);
        return [{ buffer: audio.buffer, startMs: audio.startMs, fileGainDb: audio.gainDb, gainDb: mixOf.gain_db, muted: mixOf.muted }];
      }),
    };
  });

  /** The first notice that applies (design/spec.md section 6.5). */
  const notice = $derived.by((): { kind: "warning" | "info"; title: string; tip: string } | null => {
    if (!clip || !prediction || over) return null;
    const original = predictions.original;
    const lengthS = Math.round(output / 1000);
    if (prediction.output.below_quality_floor) {
      if (limit === null) return { kind: "warning", title: "Low quality", tip: "This bitrate is low for the picture, so use a smaller resolution or a higher bitrate." };
      const fix = limit < 50_000_000 ? "a shorter selection or Fit 50 MB" : "a shorter selection";
      return { kind: "warning", title: "Low quality", tip: `${lengthS} s is long for ${limitMb(limit)} MB, so use ${fix}.` };
    }
    if (kind !== "original" && prediction.output.fps === 30 && clip.fps >= 60 && keeps60Seconds !== null) {
      return { kind: "warning", title: "30 fps", tip: `A selection of ${keeps60Seconds} s or less keeps 60 fps.` };
    }
    if (kind !== "original" && limit !== null && original && original.predicted_bytes <= limit && prediction.video_bitrate === original.video_bitrate) {
      return { kind: "info", title: "Already fits", tip: `This clip already fits ${limitMb(limit)} MB, so Save copy or Copy is enough.` };
    }
    if (app.status?.state === "buffering" && app.status.game) {
      return { kind: "warning", title: "Game running", tip: "An export uses the graphics card and can lower the FPS of the game." };
    }
    return null;
  });

  /** The tooltip of a size over the limit: the fix, and the edit that caused it (spec section 6.5). */
  const overTip = $derived.by(() => {
    const fitLimit = clipLimit ?? 20_000_000;
    const slow = edits.parts.some((p) => !p.removed && p.speed === "0.5x" && p.end_ms > edits.start_ms && p.start_ms < edits.end_ms);
    if (slow && prediction && limit !== null) {
      const removeS = Math.ceil(((prediction.predicted_bytes - limit) / prediction.predicted_bytes) * (output / 100)) / 10;
      return `Slow motion makes the clip longer, so use Fit ${limitMb(fitLimit)} MB or remove ${removeS.toFixed(1)} s.`;
    }
    return `Discord rejects this file, so use Fit ${limitMb(fitLimit)} MB${fitsSeconds !== null && fitsSeconds >= 1 ? ` or a selection of ${fitsSeconds} s or less` : ""}.`;
  });

  /** The `title` of the export length: the details (spec section 6.2 rule 1). */
  const lengthTitle = $derived.by(() => {
    const lines = [`Export: ${seconds(output)}.`, `Selection: ${clock(edits.start_ms)} to ${clock(edits.end_ms)}.`];
    const gone = removedMs(edits);
    if (gone > 0) lines.push(`Removed: ${seconds(gone)}.`);
    const fast = speedParts(edits).length;
    if (fast > 0) lines.push(`Speed: ${fast} ${fast === 1 ? "part" : "parts"}.`);
    return lines.join(" ");
  });

  /** The tooltip of Save copy (spec section 6.6). */
  const saveCopyTip = $derived.by(() => {
    if (!cutsOnly) {
      const needs = [
        speedParts(edits).length > 0 && "speed",
        edits.crop_9x16 !== null && "crop",
        exportEdits.texts.length > 0 && "text",
        (edits.tracks.some((t) => t.gain_db !== 0 || t.muted) || edits.mix_gain_db !== 0 || edits.mix_muted) && "track volume",
        edits.smooth && "Smooth",
      ].filter((name): name is string => typeof name === "string");
      const list = needs.length > 1 ? `${needs.slice(0, -1).join(", ")} and ${needs.at(-1)}` : (needs[0] ?? "");
      const subject = list.charAt(0).toUpperCase() + list.slice(1);
      return `${subject} ${needs.length > 1 ? "need" : "needs"} Export, because Save copy does not encode the video.`;
    }
    if (whole) return "Move a handle first, because this is the whole clip.";
    const size = copyPrediction ? mb(copyPrediction.predicted_bytes) : "?";
    if (edits.parts.some((p) => p.removed)) return `Save copy is instant and keeps the quality, but each part starts on a whole second (${size} MB).`;
    return `Save copy is instant and keeps the quality, but cuts on whole seconds (${duration(copySegments[0]?.start_ms ?? 0)} to ${duration(copySegments.at(-1)?.end_ms ?? 0)}, ${size} MB).`;
  });

  function request(e: ClipEdits, t: ExportTarget, keyframeCopy = false): ExportPredictionRequest | null {
    if (!clip) return null;
    return {
      source_width: clip.width,
      source_height: clip.height,
      source_fps: clip.fps,
      source_bytes: clip.bytes,
      source_duration_ms: clip.duration_ms,
      edits: e,
      target: t,
      audio_bitrate: audioBitrate,
      keyframe_copy: keyframeCopy,
    };
  }

  /** The longest whole-second export length for which `ok` is true. */
  async function longest(e: ClipEdits, t: ExportTarget, ok: (p: ExportPrediction) => boolean): Promise<number | null> {
    let low = 0;
    let high = Math.floor(outputMs(e) / 1000);
    while (low < high) {
      const middle = Math.ceil((low + high) / 2);
      const req = request(truncateOutput(e, middle * 1000), t);
      if (req && ok(await backend.predictExport(req))) low = middle;
      else high = middle - 1;
    }
    return low > 0 ? low : null;
  }

  // New predictions when the edits or the target change. A late answer for
  // old values must not replace a newer one.
  let run = 0;
  $effect(() => {
    if (!clip) return;
    const id = ++run;
    const e = exportEdits;
    const copyable = cutsOnly;
    const custom = target;
    const kinds = TARGETS.map((t) => t.kind);
    if (!valid) {
      predictions = {};
      copyPrediction = null;
      return;
    }
    void (async () => {
      try {
        const results = await Promise.all(kinds.map((k) => backend.predictExport(request(e, k === "custom" ? custom : ({ kind: k } as ExportTarget))!)));
        const copy = copyable ? await backend.predictExport(request(e, { kind: "original" }, true)!) : null;
        if (id !== run) return;
        predictions = Object.fromEntries(kinds.map((k, index) => [k, results[index]]));
        copyPrediction = copy;
        const selected = results[kinds.indexOf(kind)];
        const selectedLimit = limitFor(kind);
        fitsSeconds =
          selectedLimit !== null && selected.predicted_bytes > selectedLimit ? await longest(e, selected.target, (p) => p.predicted_bytes <= selectedLimit) : null;
        keeps60Seconds = selected.output.fps === 30 ? await longest(e, selected.target, (p) => p.output.fps >= 60) : null;
      } catch (err) {
        console.warn(errorText(err));
      }
    })();
  });

  // fn8 stores the edits a short time after the last change (spec section 6.8 rule 1).
  let saveTimer: number | undefined;
  let pendingSave: (() => Promise<void>) | null = null;
  $effect(() => {
    if (!clip || !loaded) return;
    const clipPath = clip.path;
    const stored = valid ? (edited ? exportEdits : null) : undefined;
    if (stored === undefined) return;
    clearTimeout(saveTimer);
    pendingSave = () => backend.setClipEdits(clipPath, stored).catch((err) => console.warn(errorText(err)));
    saveTimer = window.setTimeout(() => {
      void pendingSave?.();
      pendingSave = null;
    }, SAVE_DELAY_MS);
  });

  /** Make `next` the edits, with an undo step. Changes with the same `key` in a short time make one step. */
  function commit(next: ClipEdits, key: string | null = null) {
    if (next === edits) return;
    history.push(edits, key);
    edits = next;
    historyTick += 1;
  }

  function undo() {
    const before = history.undo(edits);
    if (!before) return;
    edits = before;
    historyTick += 1;
    editingText = false;
    if (selectedText !== null && !edits.texts[selectedText]) selectedText = null;
  }

  function redo() {
    const after = history.redo(edits);
    if (!after) return;
    edits = after;
    historyTick += 1;
    if (selectedText !== null && !edits.texts[selectedText]) selectedText = null;
  }

  function setRange(start: number, end: number) {
    commit(setHandles(edits, start, end), "handles");
  }

  function splitTool() {
    commit(splitOrJoin(edits, playheadMs, frameMs));
  }

  function removeTool() {
    if (selectedText !== null) {
      commit(removeText(edits, selectedText));
      selectedText = null;
      editingText = false;
    } else commit(toggleRemove(edits, playheadMs));
  }

  /** Half the width of text item `index` as a part of the picture width, from the character width of the font. */
  function textHalfWidth(index: number): number {
    const text = edits.texts[index];
    if (!text || !clip) return 0;
    return (text.text.length * CHAR_WIDTH * TEXT_HEIGHT[text.size] * clip.height) / clip.width / 2;
  }

  function setCropOn(on: boolean) {
    if (!clip) return;
    commit(setCrop(edits, on ? (edits.crop_9x16 ?? 0.5) : null, clip.width, clip.height, textHalfWidth));
  }

  function moveCrop(value: number) {
    if (!clip) return;
    commit(setCrop(edits, value, clip.width, clip.height, textHalfWidth), "crop");
  }

  async function textTool() {
    if (!clip) return;
    const added = addText(edits, playheadMs, clip.width, clip.height, clip.duration_ms);
    if (!added) return;
    commit(added.edits);
    selectedText = added.index;
    editingText = true;
    await tick();
    textInput?.focus();
  }

  /** End the typing (spec section 6.12 rule 2). A text item with no text goes away. */
  function endTyping() {
    if (!editingText) return;
    editingText = false;
    if (selectedText !== null && edits.texts[selectedText]?.text.trim() === "") {
      commit(removeText(edits, selectedText));
      selectedText = null;
    }
  }

  /** The text of the field, when it is not wider than the picture or the crop frame (spec section 6.12 rule 4). */
  function typeText(input: HTMLInputElement) {
    if (selectedText === null || !clip) return;
    const text = edits.texts[selectedText];
    const value = input.value.replace(/[\r\n]/g, "");
    const widthPx = value.length * CHAR_WIDTH * TEXT_HEIGHT[text.size] * clip.height;
    const roomPx = edits.crop_9x16 === null ? clip.width : cropWidth(clip.width, clip.height);
    if (widthPx > roomPx) {
      input.value = text.text;
      return;
    }
    commit(setText(edits, selectedText, { text: value }), `text-${selectedText}`);
  }

  /** A drag of a text item on the picture or of the crop frame. */
  let pictureDrag: { kind: "text"; index: number; x: number; y: number; startX: number; startY: number } | { kind: "crop"; x: number; start: number } | null = null;

  function onPictureMove(event: PointerEvent) {
    if (!pictureDrag || !clip || pictureW === 0) return;
    if (pictureDrag.kind === "crop") {
      const free = pictureW * (1 - cropWidth(clip.width, clip.height) / clip.width);
      if (free > 0) moveCrop(pictureDrag.start + (event.clientX - pictureDrag.x) / free);
      return;
    }
    const { index } = pictureDrag;
    let x = pictureDrag.startX + (event.clientX - pictureDrag.x) / pictureW;
    const y = pictureDrag.startY + (event.clientY - pictureDrag.y) / pictureH;
    if (frame) {
      const half = Math.min(textHalfWidth(index), frame.width / 2);
      x = Math.min(Math.max(x, frame.left + half), frame.left + frame.width - half);
    }
    commit(setText(edits, index, { x, y }), `text-move-${index}`);
  }

  function seek(ms: number) {
    if (!video || !clip) return;
    const top = Number.isFinite(video.duration) ? video.duration * 1000 : clip.duration_ms;
    const at = Math.min(Math.max(ms, 0), Math.min(clip.duration_ms, top));
    playheadMs = at;
    if (playing) void player?.play(at);
    else video.currentTime = at / 1000;
  }

  function togglePlay() {
    if (!player) return;
    if (player.playing) player.pause();
    else void player.play(playheadMs);
  }

  /** The snackbar of a copy of the original: `Over N MB` with `Fit` when it is larger than its limit, else `Copied`. */
  function copiedSnack(bytes: number, clipLimitBytes: number | null) {
    if (clipLimitBytes !== null && bytes > clipLimitBytes) {
      showSnack({
        icon: "cross",
        text: `Over ${limitMb(clipLimitBytes)} MB`,
        action: { label: "Fit", primary: true, run: () => (kind = clipLimitBytes === 50_000_000 ? "fit_50mb" : "fit_20mb") },
      });
    } else showSnack({ icon: "check", text: "Copied", keys: ["Ctrl", "V"] });
  }

  async function copy(paths: string[], bytes: number, clipLimitBytes: number | null) {
    try {
      await backend.copyToClipboard(paths);
      copiedSnack(bytes, clipLimitBytes);
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  /** Store the edits that wait for the save delay now, so the backend works on the edits of the screen. */
  async function flushEdits() {
    clearTimeout(saveTimer);
    const save = pendingSave;
    pendingSave = null;
    await save?.();
  }

  /**
   * The header `Copy` (Ctrl+C): the clip as the editor shows it (WP-L2). Without edits, or with
   * saved edits, the clip goes to the clipboard at once; new edits add a Save with a copy to the
   * queue, and the queue shows its end.
   */
  async function copyNow() {
    if (!clip) return;
    const source = clip;
    try {
      await flushEdits();
      const done = await backend.copyClip(source.path, target);
      if (done.kind === "queued") {
        claimJob(done.id);
        showSnack({ icon: "check", text: "Queued" });
      } else if (done.path === source.path) copiedSnack(source.bytes, clipLimit);
      else showSnack({ icon: "check", text: "Copied", keys: ["Ctrl", "V"] });
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  /** `Export` is Save (WP-L2): it renders the edits into the edited version of the clip, adds the job to the queue and keeps the editor open (spec section 15.7). The queue shows the end. */
  async function exportNow() {
    if (!clip || queuedShown || !prediction || prediction.video_bitrate === null || !valid) return;
    if (kind === "original" && !edited) return copy([clip.path], clip.bytes, clipLimit);
    try {
      await flushEdits();
      await backend.queueExport({ clip_path: clip.path, edits: exportEdits, target, copy_to_clipboard: true, keyframe_copy: false, output: "save" });
      queuedShown = true;
      clearTimeout(queuedTimer);
      queuedTimer = window.setTimeout(() => (queuedShown = false), CONFIRM_MS);
    } catch (err) {
      showSnack({ icon: "cross", text: exportFailure(errorText(err)).title });
    }
  }

  /** `Save copy`: an instant keyframe copy. The editor shows its end, not the queue. */
  async function saveCopy() {
    if (!clip || whole || !cutsOnly || !valid) return;
    try {
      const job = await followExport(backend, {
        clip_path: clip.path,
        edits: exportEdits,
        target: { kind: "original" },
        copy_to_clipboard: false,
        keyframe_copy: true,
        output: "save_as_new",
      });
      claimJob(job.id);
      const made = await job.done;
      showSnack({
        icon: "check",
        text: "Saved",
        badge: { bytes: made.bytes, limit: made.limit_bytes },
        action: { label: "Copy", run: () => copy([made.path], made.bytes, made.limit_bytes) },
      });
    } catch (err) {
      showSnack({ icon: "cross", text: exportFailure(errorText(err)).title });
    }
  }

  async function setFavorite() {
    if (!clip) return;
    try {
      clip = originalOf(await backend.setFavorite(clip.path, !clip.favorite));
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
        clip = originalOf(await backend.setTitle(clip.path, title));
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
    { label: "Reset edits", run: () => clip && commit(newEdits(clip.duration_ms, trackIds)) },
    null,
    { label: "Delete", hint: "Del", run: remove },
  ]);

  $effect(() => {
    if (renaming && titleInput) {
      titleInput.focus();
      titleInput.select();
    }
  });

  /** The volume or the mute of lane `index`. */
  function setLane(index: number, patch: { gain_db?: number; muted?: boolean }) {
    const key = patch.gain_db !== undefined ? `gain-${index}` : null;
    if (oldClip) commit(setMix(edits, patch), key);
    else if (trackIds[index]) commit(setTrack(edits, trackIds[index], patch), key);
  }

  function onWindowKey(event: KeyboardEvent) {
    if (!clip || app.keysOpen || event.defaultPrevented || menuOpen || renaming) return;
    const target = event.target as HTMLElement;
    const typing = target instanceof HTMLInputElement && (target.type === "text" || target.type === "number");
    const ctrl = event.ctrlKey || event.metaKey;
    const control = target.closest("button, [role=radio], [role=switch], input, [role=slider]") !== null;
    const key = event.key;
    const lower = key.toLowerCase();
    if (ctrl && key === "Enter") void exportNow();
    else if (ctrl && lower === "s") void saveCopy();
    else if (ctrl && lower === "c" && !typing) void copyNow();
    else if (ctrl && lower === "z" && !typing) (event.shiftKey ? redo : undo)();
    else if (ctrl && lower === "y" && !typing) redo();
    else if (key === "Escape") {
      // Esc has 3 steps: end the typing, clear the text selection, back to the library.
      if (editingText) endTyping();
      else if (selectedText !== null) selectedText = null;
      else location.hash = "#/library";
    } else if (typing || ctrl || event.altKey) return;
    else if (event.shiftKey && /^Digit[1-3]$/.test(event.code)) {
      const index = Number(event.code.slice(5)) - 1;
      const lane = lanes[index];
      if (lane) setLane(index, { muted: !lane.muted });
    } else if (key === " " && !control) togglePlay();
    else if (key === "ArrowLeft" || key === "ArrowRight") seek(playheadMs + (key === "ArrowRight" ? 1000 : -1000));
    else if (key === "," || key === ".") seek(playheadMs + (key === "." ? 1 : -1) * frameMs);
    else if (lower === "i") setRange(Math.min(Math.round(playheadMs), edits.end_ms - 1000), edits.end_ms);
    else if (lower === "o") setRange(edits.start_ms, Math.max(Math.round(playheadMs), edits.start_ms + 1000));
    else if (lower === "s") splitTool();
    else if (lower === "x") removeTool();
    else if (key === "[" || key === "]") commit(stepSpeed(edits, playheadMs, key === "]" ? 1 : -1));
    else if (lower === "c") setCropOn(edits.crop_9x16 === null);
    else if (lower === "t") void textTool();
    else if (lower === "m") muted = !muted;
    else if (["1", "2", "3", "4"].includes(key)) kind = TARGETS[Number(key) - 1].kind;
    else if (lower === "f") void setFavorite();
    else if (key === "F2") renaming = true;
    else if (key === "Delete" && selectedText !== null) removeTool();
    else if (key === "Delete") void remove();
    else return;
    event.preventDefault();
  }

  onMount(() => {
    void (async () => {
      const clips = await backend.listClips({ game: null, favorites_only: false, query: null, sort: "newest" });
      const listed = clips.find((c) => c.path === path);
      if (!listed) {
        missing = true;
        return;
      }
      // The editor edits the original; the card shows the current version.
      const found = originalOf(listed);
      const ids = TRACK_ORDER.filter((id) => found.tracks.some((t) => t.id === id));
      let start = newEdits(found.duration_ms, ids);
      try {
        const stored = await backend.getClipEdits(found.path);
        if (stored && validateEdits(stored, found.duration_ms) === null) {
          // A lane that the stored edits do not name plays as recorded.
          start = { ...stored, tracks: ids.map((id) => trackMix(stored, id)) };
        }
      } catch (err) {
        console.warn(errorText(err));
      }
      edits = start;
      clip = found;
      loaded = true;
      const limitBytes = found.limit_bytes;
      kind =
        limitBytes === null || found.bytes <= limitBytes ? "original" : limitBytes === 50_000_000 ? "fit_50mb" : limitBytes === 20_000_000 ? "fit_20mb" : "custom";
      customMb = Math.min((limitBytes ?? 25_000_000) / 1_000_000, maxCustomMb);
      // A new Custom target starts with Limit; Bitrate, Quality and Resolution start with the settings.
      if (app.config) {
        customMbps = app.config.advanced.video_bitrate / 1_000_000;
        customQuality = app.config.advanced.quality;
        const height = resolutionHeight(app.config.clip.resolution);
        customHeight = height !== null && height <= found.height ? height : null;
      }
      for (const id of ids) {
        void backend
          .decodeTrack(found.path, id)
          .then((audio) => (tracksAudio = { ...tracksAudio, [id]: { buffer: audioBuffer(audio), startMs: audio.startMs, gainDb: audio.gainDb } }))
          .catch((err) => console.warn(errorText(err)));
      }
    })();
    void backend
      .smoothAvailable()
      .then((available) => (smoothAvailable = available))
      .catch((err) => console.warn(errorText(err)));
    window.addEventListener("keydown", onWindowKey);
    return () => {
      window.removeEventListener("keydown", onWindowKey);
      clearTimeout(saveTimer);
      void pendingSave?.();
      player?.destroy();
      player = null;
    };
  });

  // The waveforms of the lane width. A new width asks again after the resize settles.
  let levelsTimer: number | undefined;
  $effect(() => {
    if (!clip || columns === 0) return;
    const c = clip;
    const n = columns;
    const wanted = oldClip ? ["mix"] : trackIds;
    clearTimeout(levelsTimer);
    levelsTimer = window.setTimeout(() => {
      for (const lane of wanted) {
        const key = `${lane}:${n}`;
        if (levels[key]) continue;
        const read = lane === "mix" ? backend.mixLevels(c.path, c.duration_ms, n) : backend.trackLevels(c.path, lane as TrackId, n);
        void read.then((columnsRead) => (levels = { ...levels, [key]: columnsRead })).catch((err) => console.warn(errorText(err)));
      }
    }, 150);
  });

  // The player: created with the video, then it follows the edits, the lanes and the volume.
  $effect(() => {
    if (!video || !clip || player) return;
    player = new Player(
      video,
      exportEdits,
      playerLanes,
      (ms) => (playheadMs = ms),
      (on) => (playing = on),
    );
  });
  $effect(() => {
    const next = exportEdits;
    player?.setEdits(next);
  });
  $effect(() => {
    const lanesNow = playerLanes;
    player?.setLanes(lanesNow);
  });
  $effect(() => {
    const level = volume / 100;
    const silent = muted;
    player?.setVolume(level, silent);
  });

  // The picture box: the video picture without the letterbox (spec section 13.4 rule 11).
  $effect(() => {
    if (!playerBox || !clip) return;
    const aspect = clip.width / clip.height;
    const observer = new ResizeObserver(([entry]) => {
      const { width, height } = entry.contentRect;
      pictureW = Math.min(width, height * aspect);
      pictureH = pictureW / aspect;
    });
    observer.observe(playerBox);
    return () => observer.disconnect();
  });

  /** The field `Resolution`: Auto and each fixed height that is not above the clip. */
  const resolutionOptions = $derived([
    { value: 0, label: "Auto" },
    ...[720, 1080, 1440, 2160].filter((h) => h <= (clip?.height ?? 0)).map((h) => ({ value: h, label: h === 2160 ? "4K" : `${h}p` })),
  ]);
  /** The field `FPS`: the rates up to the frame rate of the clip, with 120 and more only in Advanced mode. */
  const fpsOptions = $derived(
    (advancedOn ? [30, 60, 120, 144, 240] : [30, 60]).filter((f) => f <= (clip?.fps ?? 60)).map((f) => ({ value: f, label: String(f) })),
  );
  /** The frame rate of the field `FPS` while it follows the settings. */
  const settingsFps = $derived(Math.min(clip?.fps ?? 60, encode?.rule.max_fps ?? 60));
  const percent = (part: number) => `${part * 100}%`;
</script>

<svelte:window onpointermove={onPictureMove} onpointerup={() => (pictureDrag = null)} />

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
      <button class="btn" type="button" onclick={copyNow}>Copy<span class="hint">Ctrl+C</span></button>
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
      <div class="player" bind:this={playerBox}>
        <div class="picture" style:width="{pictureW}px" style:height="{pictureH}px">
          <!-- svelte-ignore a11y_media_has_caption -->
          <video
            src={backend.mediaUrl(c.path)}
            crossorigin="anonymous"
            preload="auto"
            bind:this={video}
            onclick={togglePlay}
            onseeked={() => video && !playing && (playheadMs = video.currentTime * 1000)}
          ></video>
          {#if frame}
            <div class="crop-shade" style:left="0" style:width={percent(frame.left)}></div>
            <div class="crop-shade" style:left={percent(frame.left + frame.width)} style:right="0"></div>
            <div
              class="crop-frame"
              role="slider"
              tabindex="0"
              aria-label="Crop position"
              aria-valuemin="0"
              aria-valuemax="100"
              aria-valuenow={Math.round((edits.crop_9x16 ?? 0) * 100)}
              style:left={percent(frame.left)}
              style:width={percent(frame.width)}
              onpointerdown={(event) => {
                if (event.button !== 0 || (event.target as HTMLElement).closest(".video-text")) return;
                event.preventDefault();
                (event.currentTarget as HTMLElement).focus();
                pictureDrag = { kind: "crop", x: event.clientX, start: edits.crop_9x16 ?? 0.5 };
              }}
              onkeydown={(event) => {
                if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
                event.preventDefault();
                event.stopPropagation();
                const step = (event.shiftKey ? 0.1 : 0.01) * (event.key === "ArrowRight" ? 1 : -1);
                moveCrop((edits.crop_9x16 ?? 0.5) + step);
              }}
            >
              <span class="crop-format" data-content>{cropWidth(c.width, c.height)} x {c.height}</span>
            </div>
          {/if}
          {#if shownText >= 0 && edits.texts[shownText]}
            {@const text = edits.texts[shownText]}
            {@const index = shownText}
            <div
              class="video-text"
              class:is-selected={selectedText === index && !editingText}
              class:is-editing={selectedText === index && editingText}
              role="button"
              tabindex="0"
              aria-label="Text {text.text}"
              style:left={percent(text.x)}
              style:top={percent(text.y)}
              style:font-size="{TEXT_HEIGHT[text.size] * pictureH}px"
              onpointerdown={(event) => {
                if (event.button !== 0 || editingText) return;
                event.stopPropagation();
                if ((event.target as HTMLElement).closest(".video-text-tools")) return;
                selectedText = index;
                pictureDrag = { kind: "text", index, x: event.clientX, y: event.clientY, startX: text.x, startY: text.y };
              }}
              ondblclick={async () => {
                selectedText = index;
                editingText = true;
                await tick();
                textInput?.focus();
              }}
              onkeydown={async (event) => {
                if (editingText) return;
                const moves: Record<string, [number, number]> = { ArrowLeft: [-0.01, 0], ArrowRight: [0.01, 0], ArrowUp: [0, -0.01], ArrowDown: [0, 0.01] };
                if (event.key in moves) {
                  event.preventDefault();
                  event.stopPropagation();
                  const [dx, dy] = moves[event.key];
                  selectedText = index;
                  commit(setText(edits, index, { x: text.x + dx, y: text.y + dy }), `text-move-${index}`);
                } else if (event.key === "Enter") {
                  event.preventDefault();
                  event.stopPropagation();
                  selectedText = index;
                  editingText = true;
                  await tick();
                  textInput?.focus();
                }
              }}
            >
              {#if selectedText === index && editingText}
                <input
                  type="text"
                  value={text.text}
                  aria-label="Text"
                  maxlength="200"
                  bind:this={textInput}
                  oninput={(event) => typeText(event.currentTarget)}
                  onkeydown={(event) => {
                    event.stopPropagation();
                    if (event.key === "Enter" || event.key === "Escape") {
                      event.preventDefault();
                      endTyping();
                    }
                  }}
                  onblur={endTyping}
                />
              {:else}
                <span data-content>{text.text}</span>
              {/if}
              {#if selectedText === index && !editingText}
                <div class="video-text-tools">
                  <Segmented
                    options={[
                      { value: "s", label: "S" },
                      { value: "m", label: "M" },
                      { value: "l", label: "L" },
                    ]}
                    value={text.size}
                    aria="Text size"
                    onchange={(size) => commit(setText(edits, index, { size }))}
                  />
                  <button class="icon-btn" type="button" aria-label="Remove text" title="Remove text (X)" onclick={removeTool}
                    ><Icon name="bin" /><span class="hint">X</span></button
                  >
                </div>
              {/if}
            </div>
          {/if}
        </div>
      </div>
      <div class="transport">
        <button class="icon-btn" type="button" aria-label={playing ? "Pause" : "Play"} title="{playing ? 'Pause' : 'Play'} (Space)" onclick={togglePlay}
          ><Icon name={playing ? "pause" : "play"} /><span class="hint">Space</span></button
        >
        <span class="transport-time" data-content><b>{clock(playheadMs)}</b> / {clock(c.duration_ms)}</span>
        <div class="transport-end">
          <span data-content title={lengthTitle}>{seconds(output)}</span>
          <button class="icon-btn icon-btn--quiet" type="button" aria-label={muted ? "Unmute" : "Mute"} title="{muted ? 'Unmute' : 'Mute'} (M)" onclick={() => (muted = !muted)}
            ><Icon name={muted ? "muted" : "volume"} /><span class="hint">M</span></button
          >
          <Slider value={volume} aria="Player volume" small onchange={(value) => (volume = value)} />
        </div>
      </div>
      <div class="tools" role="toolbar" aria-label="Edit">
        <button class="btn" type="button" title="{splitAtPlayhead !== null ? 'Join' : 'Split'} at the playhead (S)" onclick={splitTool}
          >{splitAtPlayhead !== null ? "Join" : "Split"}<span class="hint">S</span></button
        >
        <button
          class="btn"
          type="button"
          title="{part.removed ? 'Restore' : 'Remove'} this part (X)"
          disabled={!canToggleRemove(edits, playheadMs)}
          onclick={() => commit(toggleRemove(edits, playheadMs))}>{part.removed ? "Restore" : "Remove"}<span class="hint">X</span></button
        >
        <div class="tool-group">
          <span class="label">Speed</span>
          <Help subject="Speed" text="The speed applies to the part at the playhead, and the sound keeps its pitch." />
          <Segmented
            options={SPEEDS.map((speed) => ({ value: speed, label: speed }))}
            value={part.speed}
            aria="Speed of this part"
            disabled={part.removed}
            onchange={(speed: Speed) => commit(setSpeed(edits, playheadMs, speed))}
          />
          <span class="hint">[ ]</span>
        </div>
        <div class="tool-group">
          <span class="label">Crop</span>
          <Help subject="Crop" text="9:16 is the vertical format for TikTok and Shorts, and a drag moves the frame." />
          <Segmented
            options={[
              { value: "full", label: "Full" },
              { value: "9:16", label: "9:16" },
            ]}
            value={edits.crop_9x16 === null ? "full" : "9:16"}
            aria="Crop"
            onchange={(value) => setCropOn(value === "9:16")}
          />
          <span class="hint">C</span>
        </div>
        <div class="tool-group">
          <button class="btn" type="button" title="Add text at the playhead (T)" onclick={textTool}>Text<span class="hint">T</span></button>
        </div>
        <div class="tools-end">
          <button class="btn" type="button" title="Undo (Ctrl+Z)" disabled={!canUndo} onclick={undo}>Undo<span class="hint">Ctrl+Z</span></button>
        </div>
      </div>
      <Timeline
        durationMs={c.duration_ms}
        fps={c.fps}
        {edits}
        {playheadMs}
        {lanes}
        {oldClip}
        {selectedText}
        ghosts={cutsOnly ? copySegments : []}
        mediaUrl={backend.mediaUrl(c.path)}
        onrange={setRange}
        onseek={(ms) => seek(ms)}
        onjoin={(at) => commit(joinSplit(edits, at))}
        onsplitmove={(at, to) => {
          const next = moveSplit(edits, at, to, frameMs);
          const index = edits.parts.findIndex((p, i) => i > 0 && p.start_ms === at);
          if (next === edits || index < 0) return at;
          commit(next, "split-move");
          return next.parts[index].start_ms;
        }}
        onsplitkey={(at, key) => {
          if (key !== "Delete" && key !== "Backspace") return false;
          commit(joinSplit(edits, at));
          return true;
        }}
        onlane={setLane}
        ontext={(index) => {
          selectedText = index;
          const text = edits.texts[index];
          if (text && (playheadMs < text.start_ms || playheadMs >= text.end_ms)) seek(text.start_ms);
        }}
        ontexttime={(index, mode, ms) => commit(moveTextTime(edits, index, mode, ms, c.duration_ms), `text-time-${index}`)}
        oncolumns={(n) => (columns = n)}
      />
    </section>

    <aside class="panel" aria-label="Export">
      <h2 class="label">Export</h2>
      <div class="targets" role="radiogroup" aria-label="Export target">
        {#each TARGETS as t, index (t.kind)}
          {@const p = predictions[t.kind]}
          <label class="target" class:is-selected={kind === t.kind}>
            <span class="hint">{index + 1}</span>
            <input class="visually-hidden" type="radio" name="target" value={t.kind} checked={kind === t.kind} onchange={() => (kind = t.kind)} />
            <span class="radio-mark"></span>
            <span class="target-name">{t.name}</span>
            {#if p && (t.kind !== "custom" || kind === "custom")}
              <SizeBadge bytes={p.predicted_bytes} limit={limitFor(t.kind)} estimate={t.kind === "custom" && estimate} />
            {/if}
          </label>
        {/each}
      </div>
      {#if kind === "custom"}
        <div class="custom-fields">
          {#if advancedOn}
            <Segmented
              options={[
                { value: "limit" as const, label: "Limit" },
                { value: "bitrate" as const, label: "Bitrate" },
                { value: "quality" as const, label: "Quality" },
              ]}
              value={customMode}
              aria="Size"
              onchange={(value) => (customMode = value)}
            />
          {/if}
          {#if advancedOn && customMode === "bitrate"}
            <span>Bitrate</span>
            <div>
              <input
                class="input input--number"
                type="number"
                min="1"
                max="200"
                step="1"
                aria-label="Bitrate in Mbps"
                value={customMbps}
                onchange={(event) => {
                  customMbps = Math.min(Math.max(Math.round(event.currentTarget.valueAsNumber || 1), 1), 200);
                  event.currentTarget.value = String(customMbps);
                }}
              /><span class="field-unit">Mbps</span>
            </div>
          {:else if advancedOn && customMode === "quality"}
            <span>Quality</span>
            <div><Slider value={customQuality} aria="Quality" min={1} small onchange={(value) => (customQuality = value)} /><span data-content>{customQuality}</span></div>
          {:else}
            <span>Limit</span>
            <div>
              <input
                class="input input--number"
                type="number"
                min="1"
                max={maxCustomMb}
                step="1"
                aria-label="Limit in MB"
                value={customMb}
                onchange={(event) => {
                  customMb = Math.min(Math.max(event.currentTarget.valueAsNumber || 1, 1), maxCustomMb);
                  event.currentTarget.value = String(customMb);
                }}
              /><span class="field-unit">MB</span>
            </div>
          {/if}
          <span>Resolution</span>
          <div><Select options={resolutionOptions} value={customHeight ?? 0} aria="Resolution" end onchange={(value) => (customHeight = value === 0 ? null : value)} /></div>
          <span>FPS</span>
          <div><Select options={fpsOptions} value={customFps ?? settingsFps} aria="FPS" end onchange={(value) => (customFps = value === settingsFps ? null : value)} /></div>
        </div>
      {/if}
      <div class="panel-row">
        <span class="label">Smooth</span>
        <Help subject="Smooth" text={smoothAvailable ? "Smooth blends extra frames for fluid motion, and the export takes longer." : "Smooth needs the helper files."} end />
        <!-- Without the helper files, the switch can only turn Smooth off (stored edits can have it on). -->
        <Switch aria="Smooth" checked={edits.smooth} disabled={!smoothAvailable && !edits.smooth} onchange={(on) => commit({ ...edits, smooth: on })} />
      </div>
      {#if prediction}
        {@const formatLine = `${format(prediction.output.width, prediction.output.height, prediction.output.fps)} · ${seconds(prediction.output_ms)}${edits.smooth ? ` · ${approxTime(prediction.estimated_ms)}` : ""}`}
        <div class="size-meter" role="status">
          <span class="label">Predicted</span>
          {#if limit === null}
            <!-- A target with no limit (spec section 15.7): the size, and No limit in the place of the bar. -->
            <div class="size-meter-figure"><span data-content>{estimate ? "~" : ""}{mb(prediction.predicted_bytes)}</span><small data-content>MB</small></div>
            <div class="size-meter-none">
              <Mark kind="info" /><span>No limit</span><Help
                subject="No limit"
                text={estimate
                  ? "Quality sets no size limit, and the size depends on the picture."
                  : kind === "original"
                    ? "This clip has no size limit, so compare the size with the limit of Discord."
                    : "A bitrate sets no size limit, so compare the size with the limit of Discord."}
                end
              />
            </div>
            <div class="size-meter-format"><span data-content>{formatLine}</span></div>
          {:else}
            {@const fill = over ? (limit / prediction.predicted_bytes) * 100 : Math.min(100, (prediction.predicted_bytes / limit) * 100)}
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
              <span data-content>{formatLine}</span>
              {#if over}<Help subject="Over the limit" text={overTip} end />{/if}
            </div>
          {/if}
        </div>
      {/if}
      {#if notice}
        <InfoBar kind={notice.kind} title={notice.title} tip={notice.tip} />
      {/if}
      <div class="export-actions">
        <div class="action-row">
          {#if kind === "original" && !edited}
            <button class="btn btn--primary btn--large btn--block" type="button" onclick={exportNow}><span>Copy</span><span class="hint">Ctrl+C</span></button>
          {:else if queuedShown}
            <button class="btn btn--primary btn--large btn--block" type="button" aria-live="polite" onclick={() => {}}
              ><span class="btn-state"><Icon name="check" />Queued</span></button
            >
          {:else}
            <button
              class="btn btn--primary btn--large btn--block"
              type="button"
              disabled={!prediction || prediction.video_bitrate === null || !valid}
              onclick={exportNow}><span>Export</span><span class="hint">Ctrl+Enter</span></button
            >
          {/if}
          <Help subject="Export" text="Export adds the clip to the queue, and the last export copies the new clip." end up />
        </div>
        <div class="action-row">
          <button class="btn btn--block" type="button" disabled={whole || !cutsOnly || !valid} onclick={saveCopy}><span>Save copy</span><span class="hint">Ctrl+S</span></button>
          <Help subject="Save copy" text={saveCopyTip} end up />
        </div>
      </div>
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
