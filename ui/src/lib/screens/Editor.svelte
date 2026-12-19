<script lang="ts">
  import { onMount, tick } from "svelte";
  import { SvelteMap } from "svelte/reactivity";

  import { app, claimJob, CONFIRM_MS, doneSnack, errorText, jobName, loadConfig, markReverted, saveConfig, showSnack, stepEditorClip } from "../app.svelte";
  import { audioBuffer } from "../audio";
  import { backend } from "../backend";
  import { clipEncode, DEFAULT_AUDIO_BITRATE, resolutionHeight, snapSegments, targetLimit } from "../budget";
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
  import SubtitlesPanel, { type SubtitlesState } from "../components/SubtitlesPanel.svelte";
  import Switch from "../components/Switch.svelte";
  import Timeline, { type LaneView, type WorkspaceView } from "../components/Timeline.svelte";
  import VideoSubs from "../components/VideoSubs.svelte";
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
  import { approxTime, clipLength, clock, dateText, duration, exportFailure, fileName, format, limitMb, mb, seconds, timeOfDay } from "../format";
  import { cardLabel, isListed } from "../highlights";
  import { syncIndicator } from "../motion";
  import { stepMark } from "../marks";
  import { neighborPath } from "../navigation";
  import { Player, type PlayerLanes } from "../player";
  import type {
    ClipEdits,
    ClipMeta,
    ExportPrediction,
    ExportPredictionRequest,
    ExportRequest,
    ExportTarget,
    FontFamily,
    LevelColumn,
    QueuedExport,
    Segment,
    Speed,
    SpeakerChange,
    SubtitleStyle,
    TrackId,
    Transcript,
    VoiceInfo,
  } from "../types";
  import { canSplitAt, DEFAULT_STYLE, joinLines, lineText, moveLineTime, removeLine, setStyle, setWords, splitWordAt, voicesOf, withSubtitles } from "../subtitles";
  import { filteredLines, firstFree, laneSpeakers, type LineFilter, lineSpeaker, nextOfSpeaker, speakerLabel, speakerOf, speakersOf } from "../speakers";
  import { EDITOR_KEYS, WORKSPACE_KEYS } from "../editor_keys";
  import { copiesFor, fitTarget, renderKey, saveState } from "../versions";
  import { keptPeakDb, LEVEL_FLOOR_DB } from "../waveform";

  // The editor (design/v2/spec.md section 6, version 2.1): the player with the
  // crop frame and the text items, the transport, the edit tools, the timeline
  // with a lane for each sound track, and the export panel. Each edit is one
  // ClipEdits value (WP-U3): fn8 stores it with the clip while the user edits,
  // Ctrl+Z and Ctrl+Y walk its history. The export panel makes the versions of
  // the clip (section 16, WP-U7): Save renders the edits into the edited
  // version, Save as new makes a separate clip, Original deletes the edited
  // version, and Quick cut is the instant copy with no encode. The tab
  // `Subtitles` of a clip with subtitles is the workspace (section 22, WP-U12):
  // a lane for each speaker, the actions of a line in the tools row, and the
  // video and the sound lanes folded to 1 thin row.

  let { path }: { path: string } = $props();

  type Kind = ExportTarget["kind"];
  const TARGETS: { kind: Kind; name: string }[] = [
    { kind: "original", name: "Source" },
    { kind: "fit_20mb", name: "Fit 20 MB" },
    { kind: "fit_50mb", name: "Fit 50 MB" },
    { kind: "custom", name: "Custom" },
  ];
  /** The tooltips of the main button in each state (spec section 16.11). */
  const SAVE_TIPS = {
    save: "Save adds a job that makes the edited version of this clip, and the original stays.",
    none: "This clip has no edit and fits the target, so there is nothing to save.",
    queued: "This Save is in the queue, and a later edit needs a new Save.",
    running: "This Save is in the queue, and a later edit needs a new Save.",
    saved: "The edited version has each edit, so change an edit or the target to save again.",
  };
  /** The `title` of the Copy button for what it gives (spec section 16.5). */
  const COPY_TITLES = { original: "Copy the original (Ctrl+C)", edited: "Copy the edited version (Ctrl+C)", save: "Save, then copy (Ctrl+C)" };
  /** The lanes of a clip with tracks, in the order of the editor (spec section 6.13). */
  const TRACK_ORDER: TrackId[] = ["game", "discord", "music", "mic"];
  /** The edits wait this long after the last change before fn8 stores them. */
  const SAVE_DELAY_MS = 400;
  /** Size predictions debounce by this long during drags so pointer moves do not flood IPC. */
  const PREDICT_DELAY_MS = 50;
  /** Binary-search tooltip predictions wait until edits settle for this long. */
  const LONGEST_DELAY_MS = 200;
  /** A Cascadia Mono character is about this part of its font size wide. */
  const CHAR_WIDTH = 0.6;
  /** The lowest player in the workspace (spec section 22.5 rule 6). */
  const PLAYER_MIN_PX = 160;

  /** The card of the clip (WP-L2): the facts of its current version and its edited version. The editor edits the original (`clip`). */
  let card = $state<ClipMeta | null>(null);
  let clip = $state<ClipMeta | null>(null);
  let missing = $state(false);
  /** The clip of the list Highlights that this editor holds ("In use", design/v2/spec.md section 20.5): `releaseClip` at the close. */
  let heldPath: string | null = null;
  let closed = false;
  /** `Keep` of the header was clicked: the button shows `Kept` (spec section 20.7, rule 7). */
  let keptHere = $state(false);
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
  /** True for 2 s after a click on Save as new: the button shows `Queued` and does nothing (spec section 16.4 rule 4). */
  let newShown = $state(false);
  let newTimer: number | undefined;
  /** The stored edits when the editor opened, for exports: the edits of a Save job that this editor did not add. */
  let loadedEdits: ClipEdits | null = null;
  /** The render key (`renderKey`) of each Save job that this editor added: the edits and the target of its click. */
  const jobKeys = new SvelteMap<number, string>();
  /** The render key of the edited version, or `null` when the clip has none or its render is not known. */
  let rendered = $state<string | null>(null);
  /** The Save job that Copy waits for. `window`: the job has no copy of its own, so this window copies at its end (spec section 16.5 rule 3). */
  let copyWait = $state<{ id: number; window: boolean } | null>(null);
  /** The pointer or the keyboard focus is on Quick cut: the hatched bar shows its range (spec section 16.7 rule 6). */
  let quickCutShown = $state(false);
  /** False when the Smooth helper files are missing: the Smooth switch is off and disabled. */
  let smoothAvailable = $state(true);
  let menuOpen = $state(false);
  let renaming = $state(false);
  let selectedText = $state<number | null>(null);
  let editingText = $state(false);
  /** The tab of the right panel (spec section 18.4): a clip opens with `Export`. */
  let panelTab = $state<"export" | "subtitles">("export");
  /** The selected subtitle line. Only 1 thing is selected at a time: a line or a text item (spec section 18.9 rule 4). */
  let selectedLine = $state<number | null>(null);
  let editingLine = $state(false);
  /** The words of the line while the user types: a line with no words goes away when the typing ends. */
  let lineDraft = "";
  /** What the speech model found for this clip, kept outside the edits; `null`: no job ended for it. */
  let transcript = $state.raw<Transcript | null>(null);
  /** The font families of Windows, read when the tab `Subtitles` first opens. */
  let fonts = $state.raw<FontFamily[]>([]);
  /** The font with the pointer in the open font list: the picture shows it (spec section 18.8 rule 5). */
  let previewFont = $state<string | null>(null);
  /** A click on `Download` in this tab: the job of the clip starts when the model is ready (spec section 18.5 rule 2). */
  let startAfterDownload = false;
  /** A subtitles job of this clip wrote its lines: the editor reads the stored edits before it writes again. */
  let syncingSubtitles = false;
  /** The speaker that the user selected by its name, with no selected line (spec section 22.6). */
  let chosenSpeaker = $state<number | null>(null);
  /** The filter of the list of the lines (spec section 22.12): it stays until the user changes it or the editor closes the clip. */
  let lineFilter = $state<LineFilter>("all");
  /** The layout of the workspace (`ui.subtitles_workspace`): the unfolded speaker lanes in the order of the unfold, and the video and the sound lanes. */
  let unfoldedSpeakers = $state<number[]>([]);
  let clipUnfolded = $state(false);
  let layoutRead = false;
  /** The user types the name of a speaker: in its lane or in the panel. */
  let renamingSpeaker = $state<{ speaker: number; where: "lane" | "panel" } | null>(null);
  /** The `More` menu of the current speaker is open. */
  let speakerMenu = $state(false);
  /** The voices that fn8 remembers, for the list below a name (read when the workspace opens). */
  let knownVoices = $state.raw<VoiceInfo[]>([]);
  /** The word before the caret while the user types a line: the place of `Split` (Shift+Enter). */
  let caretWord = $state<number | null>(null);
  /** A click on `Download` of the info bar `Voice model`: the voice split of this clip starts when the model is ready (spec section 22.11). */
  let splitAfterDownload = false;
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
  let titleButton = $state<HTMLButtonElement | null>(null);
  let titleInput = $state<HTMLInputElement | null>(null);
  let textInput = $state<HTMLInputElement | null>(null);
  let player = $state.raw<Player | null>(null);

  /** Previous and next clip paths from the Library grid order (spec section 24). Both are null when opened with no list. */
  const prevPath = $derived(neighborPath(app.library.editorOrder, app.library.editorIndex, -1));
  const nextPath = $derived(neighborPath(app.library.editorOrder, app.library.editorIndex, 1));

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
  const voices = $derived(clip ? voicesOf(clip) : []);
  /** The last subtitles job of this clip (spec section 18.5): it runs, waits, or ended. */
  const subJob = $derived(clip ? app.jobs.findLast((job) => job.kind !== "export" && job.clip_path === clip!.path) : undefined);
  const subPending = $derived(subJob?.state.kind === "queued" || subJob?.state.kind === "running");
  /** The state of the tab `Subtitles` (spec section 18.5). */
  const subState = $derived.by((): SubtitlesState => {
    if (edits.subtitles) return "done";
    if (subJob?.state.kind === "running") return "running";
    if (subJob?.state.kind === "queued") return "queued";
    if (app.model?.state === "downloading") return "download";
    if (app.model?.state === "none" || app.model?.state === "failed") return "model";
    if (voices.length === 0) return "novoice";
    if (subJob?.state.kind === "failed") return "failed";
    if (transcript && transcript.lines.length === 0) return "nospeech";
    return "empty";
  });

  /** The workspace `Subtitles` (spec section 22.4): the tab `Subtitles` of a clip with subtitles. */
  const workspace = $derived(panelTab === "subtitles" && edits.subtitles !== undefined);
  /** `subtitles.own_name`: the name of speaker 1 of the `Mic` track. */
  const ownName = $derived(app.config?.subtitles.own_name ?? "You");
  const allSpeakers = $derived(speakersOf(edits.subtitles));
  const selectedSubLine = $derived(selectedLine === null ? undefined : edits.subtitles?.lines[selectedLine]);
  /** The speaker that the panel shows: the speaker of the selected line, or the speaker that the user selected by its name. */
  const currentSpeaker = $derived(selectedSubLine ? lineSpeaker(selectedSubLine) : chosenSpeaker !== null && speakerOf(edits.subtitles, chosenSpeaker) ? chosenSpeaker : null);
  /** The clip has a track for the voice split: `Discord`, or the `Mix` of an old clip. */
  const splitTrack = $derived(voices.includes("discord") || voices.includes("mix"));
  /** Lines of the `Discord` or `Mix` track and no voice split: the info bar `Not split` or `Voice model` (spec section 22.11). */
  const notSplit = $derived(splitTrack && edits.subtitles !== undefined && !transcript?.split && edits.subtitles.lines.some((l) => l.track !== "mic"));
  const canSplitVoices = $derived(splitTrack && !subPending && app.voiceModel?.state === "ready" && (transcript?.lines.length ?? 0) > 0);
  /** The first free number: the key and the cell `New` of a new speaker. */
  const freeNumber = $derived(firstFree(edits.subtitles));

  /** The voice of a speaker: the waveform of its track in the times in which it speaks (its segments of the voice split, else its lines). */
  function voiceOf(number: number, source: "mic" | "discord" | "mix"): LevelColumn[] | null {
    const column = levels[`${source}:${columns}`];
    if (!column) return null;
    const found = speakerOf(edits.subtitles, number)?.found ?? [];
    const segments = transcript?.split?.segments.filter((s) => found.includes(s.speaker)) ?? [];
    const spans = segments.length > 0 ? segments : (edits.subtitles?.lines ?? []).filter((l) => lineSpeaker(l) === number);
    return column.map((value, index): LevelColumn => {
      const at = ((index + 0.5) / column.length) * durationMs;
      return spans.some((s) => at >= s.start_ms && at < s.end_ms) ? value : [LEVEL_FLOOR_DB, LEVEL_FLOOR_DB];
    });
  }

  /** The speaker lanes of the timeline: a speaker with no line has no lane (spec section 22.5 rule 2). */
  const workspaceView = $derived.by((): WorkspaceView | null => {
    if (!workspace) return null;
    return {
      lanes: laneSpeakers(edits.subtitles).map((speaker) => {
        const unfolded = unfoldedSpeakers.includes(speaker.number);
        return {
          number: speaker.number,
          label: speakerLabel(speaker, ownName),
          recognized: speaker.recognized,
          hidden: speaker.hidden,
          unfolded,
          source: speaker.source,
          refused: speaker.not_voices ?? [],
          voice: unfolded ? voiceOf(speaker.number, oldClip ? "mix" : speaker.source) : null,
        };
      }),
      current: currentSpeaker,
      clipUnfolded,
      renaming: renamingSpeaker?.where === "lane" ? renamingSpeaker.speaker : null,
      voices: knownVoices,
    };
  });

  const encode = $derived(app.config ? clipEncode(app.config) : null);
  const advancedOn = $derived(app.config?.advanced.enabled ?? false);
  const audioBitrate = $derived(encode?.audio_bitrate ?? DEFAULT_AUDIO_BITRATE);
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
  /** A Fit target that the clip already fits with its own bitrate: the export would be the clip as it is. */
  const alreadyFits = $derived.by(() => {
    const original = predictions.original;
    return kind !== "original" && prediction !== null && limit !== null && original !== undefined && original.predicted_bytes <= limit && prediction.video_bitrate === original.video_bitrate;
  });
  /** The last Save job of this clip that runs or waits (WP-L2: a newer Save replaces an older one). */
  const saveJob = $derived(clip ? app.jobs.findLast((job) => job.output === "save" && job.clip_path === clip!.path && (job.state.kind === "queued" || job.state.kind === "running")) : undefined);
  /** The state of the main button (spec section 16.4). */
  const mainState = $derived(
    saveState({
      current: renderKey(exportEdits, durationMs, target),
      pending: saveJob && (saveJob.state.kind === "queued" || saveJob.state.kind === "running") ? { state: saveJob.state.kind, key: jobKey(saveJob) } : null,
      rendered,
      hasVersion: (card?.edited ?? null) !== null,
      edited,
      asIs: !edited && (kind === "original" || alreadyFits),
    }),
  );
  const copies = $derived(copiesFor(mainState));
  /** The Save job that Copy waits for, while it waits or runs. */
  const copyJob = $derived(copyWait ? app.jobs.find((job) => job.id === copyWait!.id && (job.state.kind === "queued" || job.state.kind === "running")) : undefined);
  const percentOf = (job: QueuedExport | undefined) => (job?.state.kind === "running" && job.state.total_ms > 0 ? Math.round((job.state.done_ms / job.state.total_ms) * 100) : 0);

  /** The render key of a Save job of this clip: the edits and the target of its click, or the stored edits for a job of another screen. */
  function jobKey(job: QueuedExport): string {
    return jobKeys.get(job.id) ?? renderKey(loadedEdits, durationMs, job.target);
  }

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
    const lengthS = Math.round(output / 1000);
    if (prediction.output.below_quality_floor) {
      if (limit === null) return { kind: "warning", title: "Low quality", tip: "This bitrate is low for the picture, so use a smaller resolution or a higher bitrate." };
      const fix = limit < 50_000_000 ? "a shorter selection or Fit 50 MB" : "a shorter selection";
      return { kind: "warning", title: "Low quality", tip: `${clipLength(lengthS)} is long for ${limitMb(limit)} MB, so use ${fix}.` };
    }
    if (kind !== "original" && prediction.output.fps === 30 && clip.fps >= 60 && keeps60Seconds !== null) {
      return { kind: "warning", title: "30 fps", tip: `A selection of ${keeps60Seconds} s or less keeps 60 fps.` };
    }
    if (alreadyFits && limit !== null) {
      return { kind: "info", title: "Already fits", tip: `This clip already fits ${limitMb(limit)} MB, so Copy is enough.` };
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

  /** The tooltip of Quick cut (spec sections 6.6 and 16.7). */
  const quickCutTip = $derived.by(() => {
    if (!cutsOnly) {
      const needs = [
        speedParts(edits).length > 0 && "speed",
        edits.crop_9x16 !== null && "crop",
        exportEdits.texts.length > 0 && "text",
        (edits.tracks.some((t) => t.gain_db !== 0 || t.muted) || edits.mix_gain_db !== 0 || edits.mix_muted) && "track volume",
        edits.smooth && "Smooth",
        edits.subtitles !== undefined && "subtitles",
      ].filter((name): name is string => typeof name === "string");
      const list = needs.length > 1 ? `${needs.slice(0, -1).join(", ")} and ${needs.at(-1)}` : (needs[0] ?? "");
      const subject = list.charAt(0).toUpperCase() + list.slice(1);
      return `${subject} ${needs.length > 1 || needs[0] === "subtitles" ? "need" : "needs"} Save, because Quick cut does not encode the video.`;
    }
    if (whole) return "Move a handle first, because this is the whole clip.";
    const size = copyPrediction ? mb(copyPrediction.predicted_bytes) : "?";
    if (edits.parts.some((p) => p.removed)) return `Save as new with no encode: instant, same quality, each part starts on a whole second (${size} MB).`;
    return `Save as new with no encode: instant, same quality, cuts on whole seconds (${duration(copySegments[0]?.start_ms ?? 0)} to ${duration(copySegments.at(-1)?.end_ms ?? 0)}, ${size} MB).`;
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
  async function longest(e: ClipEdits, t: ExportTarget, ok: (p: ExportPrediction) => boolean, expectedRun: number): Promise<number | null> {
    let low = 0;
    let high = Math.floor(outputMs(e) / 1000);
    while (low < high) {
      if (expectedRun !== run) return null;
      const middle = Math.ceil((low + high) / 2);
      const req = request(truncateOutput(e, middle * 1000), t);
      if (req && ok(await backend.predictExport(req))) low = middle;
      else high = middle - 1;
    }
    return low > 0 ? low : null;
  }

  // New predictions when the edits or the target change. Debounced during drags so
  // rapid pointer moves do not flood `predict_export` IPC calls; initial load runs at once.
  let run = 0;
  let predictTimer: number | undefined;
  let longestTimer: number | undefined;
  let hasPredicted = false;
  $effect(() => {
    if (!clip) return;
    const id = ++run;
    const e = exportEdits;
    const copyable = cutsOnly;
    const custom = target;
    const activeKind = kind;
    const kinds = TARGETS.map((t) => t.kind);
    clearTimeout(predictTimer);
    clearTimeout(longestTimer);
    if (!valid) {
      predictions = {};
      copyPrediction = null;
      return;
    }
    const execute = async () => {
      try {
        const results = await Promise.all(kinds.map((k) => backend.predictExport(request(e, k === "custom" ? custom : ({ kind: k } as ExportTarget))!)));
        const copy = copyable ? await backend.predictExport(request(e, { kind: "original" }, true)!) : null;
        if (id !== run) return;
        hasPredicted = true;
        predictions = Object.fromEntries(kinds.map((k, index) => [k, results[index]]));
        copyPrediction = copy;
        const selected = results[kinds.indexOf(activeKind)];
        const selectedLimit = limitFor(activeKind);
        const needsFits = selectedLimit !== null && selected.predicted_bytes > selectedLimit;
        const needs60 = selected.output.fps === 30;
        if (!needsFits) fitsSeconds = null;
        if (!needs60) keeps60Seconds = null;
        if (needsFits || needs60) {
          longestTimer = window.setTimeout(() => {
            void (async () => {
              const nextFits = needsFits ? await longest(e, selected.target, (p) => p.predicted_bytes <= selectedLimit!, id) : null;
              if (id !== run) return;
              const next60 = needs60 ? await longest(e, selected.target, (p) => p.output.fps >= 60, id) : null;
              if (id !== run) return;
              fitsSeconds = nextFits;
              keeps60Seconds = next60;
            })();
          }, LONGEST_DELAY_MS);
        }
      } catch (err) {
        console.warn(errorText(err));
      }
    };
    if (!hasPredicted) {
      void execute();
    } else {
      predictTimer = window.setTimeout(() => {
        void execute();
      }, PREDICT_DELAY_MS);
    }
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
    saveTimer = window.setTimeout(function store() {
      // A subtitles job just wrote its lines: wait until the editor has read them (spec section 18.12 rule 4).
      if (syncingSubtitles) {
        saveTimer = window.setTimeout(store, SAVE_DELAY_MS);
        return;
      }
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
    stepTo(before);
    editingText = false;
  }

  function redo() {
    const after = history.redo(edits);
    if (!after) return;
    stepTo(after);
  }

  /**
   * The edits of a step of `Undo` or `Redo`. The selected line stays selected: a move in time or
   * to a speaker can give it a different place in the order of the lines, so it is found by its
   * words and its track; with no such line, the place stays.
   */
  function stepTo(next: ClipEdits) {
    const line = selectedLine === null ? undefined : edits.subtitles?.lines[selectedLine];
    edits = next;
    historyTick += 1;
    if (selectedText !== null && !edits.texts[selectedText]) selectedText = null;
    const lines = edits.subtitles?.lines ?? [];
    const same = line ? lines.findIndex((l) => lineText(l) === lineText(line) && l.track === line.track) : -1;
    if (same >= 0) selectedLine = same;
    else if (selectedLine !== null && !lines[selectedLine]) selectedLine = null;
    editingLine = false;
  }

  function setRange(start: number, end: number) {
    commit(setHandles(edits, start, end), "handles");
  }

  function splitTool() {
    commit(splitOrJoin(edits, playheadMs, frameMs));
  }

  function removeTool() {
    if (selectedLine !== null) removeSelectedLine();
    else if (selectedText !== null) {
      commit(removeText(edits, selectedText));
      selectedText = null;
      editingText = false;
    } else commit(toggleRemove(edits, playheadMs));
  }

  /**
   * Select subtitle line `index` (spec section 18.9): the playhead moves to its start when it is
   * outside the line. A line that the filter of the list does not show sets the filter to `All`
   * (spec section 22.12 rule 5).
   */
  function selectLine(index: number) {
    const line = edits.subtitles?.lines[index];
    if (!line) return;
    if (editingLine && selectedLine !== index) endTypingLine();
    selectedText = null;
    editingText = false;
    selectedLine = index;
    chosenSpeaker = null;
    if (!filteredLines(edits.subtitles, lineFilter).includes(index)) lineFilter = "all";
    if (playheadMs < line.start_ms || playheadMs >= line.end_ms) seek(line.start_ms);
  }

  /** A click on the name of a speaker (spec section 22.6): the speaker is the current speaker, and no line is selected. */
  function chooseSpeaker(number: number) {
    if (editingLine) endTypingLine();
    selectedLine = null;
    selectedText = null;
    editingText = false;
    chosenSpeaker = number;
  }

  /** Start (`true`) or end the typing in the selected line: the tab `Subtitles` shows it. */
  function typeLine(on: boolean) {
    if (!on) return endTypingLine();
    const line = selectedLine === null ? undefined : edits.subtitles?.lines[selectedLine];
    if (!line) return;
    panelTab = "subtitles";
    lineDraft = lineText(line);
    editingLine = true;
  }

  /** End the typing (spec section 18.9 rule 2). A line with no words goes away. */
  function endTypingLine() {
    if (!editingLine) return;
    editingLine = false;
    if (selectedLine !== null && lineDraft.trim() === "") removeSelectedLine();
  }

  /** The words of the selected line while the user types: each change shows on the picture at once. */
  function typeWords(text: string) {
    lineDraft = text;
    if (selectedLine !== null && text.trim() !== "") commit(setWords(edits, selectedLine, text), `words-${selectedLine}`);
  }

  /**
   * Split the selected line before word `at`, or at the playhead (Shift+Enter, the tool `Split`).
   * Both lines keep the speaker, and the second line is selected (spec section 22.7 rule 6). The
   * typing continues in the new line.
   */
  async function splitSelectedLine(at: number | null) {
    const index = selectedLine;
    const line = index === null ? undefined : edits.subtitles?.lines[index];
    if (index === null || !line) return;
    const word = at ?? splitWordAt(line, playheadMs);
    if (!canSplitAt(line, word)) return;
    const result = await changeSpeakers({ kind: "split_line", line: index, word: word! });
    if (!result || result.line === null) return;
    selectedLine = result.line;
    lineDraft = lineText(result.edits.subtitles!.lines[result.line]);
  }

  /** Join line `index` with the next line of its speaker (J; Backspace or Delete at an edge while the user types). */
  function joinLine(index: number) {
    const next = joinLines(edits, index);
    if (!next) return;
    commit(next);
    selectedLine = index;
    lineDraft = lineText(next.subtitles!.lines[index]);
  }

  function removeSelectedLine() {
    if (selectedLine === null) return;
    commit(removeLine(edits, selectedLine));
    selectedLine = null;
    editingLine = false;
  }

  /**
   * One change of the speakers (the command `edit_speakers`, spec sections 22.6 and 22.7): the
   * engine gives the new edits and the line to select, and the editor stores them as 1 step of
   * `Undo`. An answer for edits that changed in the meantime is dropped.
   */
  async function changeSpeakers(change: SpeakerChange, key: string | null = null) {
    if (!clip || !edits.subtitles) return null;
    const before = edits;
    try {
      const result = await backend.editSpeakers(clip.path, before, change);
      if (edits !== before) return null;
      commit(result.edits, key);
      return result;
    } catch (err) {
      console.warn(errorText(err));
      return null;
    }
  }

  /**
   * The key or the cell of a speaker (spec section 22.7): the selected line goes to speaker
   * `number`. The first free number makes a new speaker; the number of its own speaker makes the
   * line sure. Any other number does nothing. The line stays selected; with a filter for a
   * speaker, it leaves the list and the next line of the list is selected.
   */
  async function moveLineTo(number: number, index = selectedLine) {
    const line = index === null ? undefined : edits.subtitles?.lines[index];
    if (index === null || !line || (!speakerOf(edits.subtitles, number) && number !== freeNumber)) return;
    if (lineSpeaker(line) === number && line.unsure === undefined) return;
    const listed = filteredLines(edits.subtitles, lineFilter);
    const next = edits.subtitles?.lines[listed[listed.indexOf(index) + 1] ?? -1];
    const result = await changeSpeakers({ kind: "move_lines", lines: [index], speaker: number });
    if (!result || result.line === null) return;
    if (typeof lineFilter !== "number" || lineFilter === number) selectedLine = result.line;
    else {
      // The line left the list of the filter: the next line of the list is selected.
      const at = next ? result.edits.subtitles!.lines.findIndex((l) => l.start_ms === next.start_ms && lineSpeaker(l) === lineSpeaker(next) && lineText(l) === lineText(next)) : -1;
      selectedLine = at < 0 ? null : at;
    }
  }

  /** `New` (spec section 22.6): the selected line goes to a new speaker with the first free number. */
  async function newSpeaker() {
    if (selectedLine === null || freeNumber === null) return;
    const result = await changeSpeakers({ kind: "new_speaker", lines: [selectedLine] });
    if (result && result.line !== null) selectedLine = result.line;
  }

  /** H: hide or show the current speaker on the video. Shift+H: `Show only` (spec section 22.14). */
  function hideSpeaker(only: boolean, number = currentSpeaker) {
    const speaker = number === null ? undefined : speakerOf(edits.subtitles, number);
    if (!speaker) return;
    void changeSpeakers(only ? { kind: "show_only", speaker: speaker.number } : { kind: "hide", speaker: speaker.number, hidden: !speaker.hidden });
  }

  /** `Merge into`: the snackbar `Merged` with both names and `Undo` for 8 s (spec section 22.13). */
  async function mergeSpeakers(from: number, into: number) {
    const names = [from, into].map((n) => {
      const speaker = speakerOf(edits.subtitles, n);
      return speaker ? speakerLabel(speaker, ownName) : `Speaker ${n}`;
    });
    const result = await changeSpeakers({ kind: "merge", from, into });
    if (!result) return;
    if (chosenSpeaker === from) chosenSpeaker = into;
    if (lineFilter === from) lineFilter = into;
    showSnack({ icon: "check", text: "Merged", detail: names.join(" · "), undo: true, action: { label: "Undo", hint: "Ctrl+Z", run: undo } });
  }

  /** The end of the typing of a name (spec section 22.6): a typed name, a voice of the list, or Esc (`name` and `voice` absent). */
  async function endRename(number: number, name: string | null, voice?: string) {
    renamingSpeaker = null;
    if (voice !== undefined) await changeSpeakers({ kind: "take_voice", speaker: number, voice });
    else if (name !== null) {
      const speaker = speakerOf(edits.subtitles, number);
      if (!speaker || name.trim() === speakerLabel(speaker, ownName)) return;
      await changeSpeakers({ kind: "rename", speaker: number, name });
      // The name of the owner is `subtitles.own_name` (the engine writes the config); a new name can be a new voice.
      if (speaker.number === 1 && speaker.source === "mic") await loadConfig();
    } else return;
    void backend.listVoices().then((read) => (knownVoices = read));
  }

  /** A fold of a speaker lane or of the video and the sound lanes: the layout of the workspace, stored in `ui.subtitles_workspace` (spec section 22.4 rule 6). */
  function setLayout(unfolded: number[], clipLanes: boolean) {
    unfoldedSpeakers = unfolded;
    clipUnfolded = clipLanes;
    if (!app.config) return;
    const next = structuredClone($state.snapshot(app.config));
    next.ui.subtitles_workspace = { clip_lanes_unfolded: clipLanes, unfolded_speakers: [...unfolded] };
    void saveConfig(next).catch((err) => console.warn(errorText(err)));
  }

  /** `Split voices` (spec section 22.11 rule 3): the voice split of this clip again, as a job of the queue. */
  async function splitVoices() {
    if (!clip || !canSplitVoices) return;
    try {
      await flushEdits();
      await backend.splitVoices({ clip_path: clip.path });
    } catch (err) {
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Subtitles failed" });
    }
  }

  /** `Download` of the info bar `Voice model`: the model, then the voice split of this clip with no second click. */
  async function downloadVoiceModel() {
    try {
      app.voiceModel = await backend.downloadVoiceModel();
      splitAfterDownload = true;
    } catch (err) {
      console.warn(errorText(err));
    }
  }

  /** A change of the style: it applies to this clip at once, and it is the style of the next new subtitles (spec section 18.8 rule 8). */
  function changeStyle(patch: Partial<SubtitleStyle>, key: string | null = null) {
    const next = setStyle(edits, patch);
    if (next === edits || !next.subtitles) return;
    commit(next, key);
    rememberStyle(next.subtitles.style);
  }

  let styleTimer: number | undefined;
  /** Write `ui.subtitle_style` a short time after the last change of the style. */
  function rememberStyle(style: SubtitleStyle) {
    clearTimeout(styleTimer);
    styleTimer = window.setTimeout(() => {
      if (!app.config) return;
      const next = structuredClone($state.snapshot(app.config));
      next.ui.subtitle_style = structuredClone(style);
      void saveConfig(next).catch((err) => console.warn(errorText(err)));
    }, SAVE_DELAY_MS);
  }

  /**
   * `Start` (U, spec section 18.4): the lines of the stored transcript at once, or a subtitles job
   * of the queue. The edits of the screen go to the backend first, so the job keeps them.
   */
  async function startSubtitles() {
    if (!clip || app.model?.state !== "ready" || voices.length === 0) return;
    try {
      await flushEdits();
      const answer = await backend.startSubtitles({ clip_path: clip.path });
      if (answer.kind === "transcript" && answer.edits.subtitles && !edits.subtitles) commit(withSubtitles(edits, answer.edits.subtitles));
    } catch (err) {
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Subtitles failed" });
    }
  }

  /** `Download` of the tab: the model, then the job of this clip with no second click. */
  async function downloadModel() {
    try {
      const model = await backend.downloadSubtitleModel();
      app.model = model;
      startAfterDownload = true;
    } catch (err) {
      console.warn(errorText(err));
    }
  }

  /** The key U: the other tab. From `Export`, it also does `Start` for a clip with no subtitles (spec section 18.4 rule 3). */
  function toggleTab() {
    if (panelTab === "subtitles") {
      endTypingLine();
      panelTab = "export";
      return;
    }
    panelTab = "subtitles";
    if (!edits.subtitles && !subPending) void startSubtitles();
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
    selectedLine = null;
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

  let tracksStarted = false;
  function startTrackDecode() {
    if (tracksStarted || !clip || closed) return;
    tracksStarted = true;
    const targetPath = clip.path;
    const ids = trackIds;
    for (const id of ids) {
      void backend
        .decodeTrack(targetPath, id)
        .then((audio) => {
          if (!closed) tracksAudio = { ...tracksAudio, [id]: { buffer: audioBuffer(audio), startMs: audio.startMs, gainDb: audio.gainDb } };
        })
        .catch((err) => console.warn(errorText(err)));
    }
  }

  function togglePlay() {
    if (!player) return;
    startTrackDecode();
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

  /** The request of a Save or a Save as new of the edits and the target that the editor shows now. */
  function exportRequest(output: "save" | "save_as_new", copy: boolean): ExportRequest | null {
    if (!clip || !prediction || prediction.video_bitrate === null || !valid) return null;
    return { clip_path: clip.path, edits: exportEdits, target, copy_to_clipboard: copy, keyframe_copy: false, output };
  }

  /** Add a Save job of the edits and the target of the editor (`copy`: the job copies its result). Its ID, or `null` when the export cannot run. */
  async function queueSave(copy: boolean): Promise<number | null> {
    const request = exportRequest("save", copy);
    if (!request) return null;
    const key = renderKey(request.edits, durationMs, request.target);
    await flushEdits();
    const id = await backend.queueExport(request);
    jobKeys.set(id, key);
    return id;
  }

  /**
   * `Keep` (K, spec sections 20.5 and 20.7): the clip moves to the list Clips. The editor keeps
   * its hold on the new path, and the address follows the clip without a new editor.
   */
  async function keepNow(): Promise<boolean> {
    if (!clip || !card || !isListed(card)) return true;
    try {
      await flushEdits();
      const kept = await backend.keepClip(clip.path);
      card = kept;
      clip = originalOf(kept);
      if (heldPath !== null) heldPath = kept.path;
      keptHere = true;
      window.history.replaceState(window.history.state, "", `#/editor/${encodeURIComponent(kept.path)}`);
      return true;
    } catch (err) {
      showSnack({ icon: "cross", text: "Failed" });
      console.warn(errorText(err));
      return false;
    }
  }

  /** N and Shift+N: the playhead goes to the next or the previous highlight. */
  function jumpMark(step: 1 | -1) {
    const next = stepMark((card?.highlight?.marks ?? []).map((mark) => mark.at_ms), playheadMs, step);
    if (next !== undefined) seek(next);
  }

  /** B and Shift+B (WP-MD6): the playhead goes to the next or the previous press of the mark key. */
  function jumpBookmark(step: 1 | -1) {
    const next = stepMark(card?.bookmarks ?? [], playheadMs, step);
    if (next !== undefined) seek(next);
  }

  /**
   * `Save` (Ctrl+S, design/v2/spec.md section 16.4): a job that renders the edits for the
   * selected target into the edited version of the clip. It copies nothing (the owner's
   * answer 2). With no edit and a target that gives the clip as it is, it does what Original
   * does (rule 6).
   */
  async function save() {
    if (mainState !== "save") return;
    // A Save keeps a clip of the list Highlights: it has work of the user (spec section 20.5).
    if (!(await keepNow())) return;
    if (!edited && (kind === "original" || alreadyFits)) return revert();
    try {
      await queueSave(false);
    } catch (err) {
      showSnack({ icon: "cross", text: exportFailure(errorText(err)).title });
    }
  }

  /** `Save as new` (Ctrl+Shift+S): a job that makes a separate clip. The button shows `Queued` for 2 s (rule 4). */
  async function saveAsNew() {
    const request = exportRequest("save_as_new", false);
    if (!request || newShown || mainState === "none") return;
    try {
      await flushEdits();
      await backend.queueExport(request);
      newShown = true;
      clearTimeout(newTimer);
      newTimer = window.setTimeout(() => (newShown = false), CONFIRM_MS);
    } catch (err) {
      showSnack({ icon: "cross", text: exportFailure(errorText(err)).title });
    }
  }

  /** `Original` (rule 5): the Save jobs of the clip stop, the edited version goes, and the edits stay. */
  async function revert() {
    if (!clip || !card?.edited) return;
    const source = clip.path;
    try {
      const back = await backend.revertToOriginal(source);
      card = back;
      rendered = null;
      markReverted(source);
      showSnack({ icon: "check", text: "Original", badge: { bytes: back.bytes, limit: back.limit_bytes } });
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  /** Copy waits for Save job `id` (spec section 16.5 rules 2 and 3): the button shows the wait, and the snackbar `Copy queued` has `Cancel`. */
  function waitForCopy(id: number, byWindow: boolean) {
    copyWait = { id, window: byWindow };
    claimJob(id);
    showSnack({ icon: "more", text: "Copy queued", action: { label: "Cancel", run: () => void backend.cancelExportJob(id) } });
  }

  /**
   * The header `Copy` (Ctrl+C, spec section 16.5): the clip as the editor shows it. Saved, or
   * nothing to save: the current version goes to the clipboard at once (`copyClip`). Edits that
   * are not saved: one Save job with a copy. A Save of these edits that waits or runs already
   * gets no second job: this window copies the clip at its end.
   */
  async function copyNow() {
    if (!clip || copyJob) return;
    const source = clip;
    try {
      if (mainState === "saved" || mainState === "none") {
        await flushEdits();
        const done = await backend.copyClip(source.path, target);
        if (done.kind === "queued") waitForCopy(done.id, false);
        else if (done.path === source.path) copiedSnack(source.bytes, clipLimit);
        else showSnack({ icon: "check", text: "Copied", keys: ["Ctrl", "V"] });
      } else if (saveJob && (mainState === "queued" || mainState === "running")) {
        waitForCopy(saveJob.id, true);
      } else {
        const id = await queueSave(true);
        if (id !== null) waitForCopy(id, false);
      }
    } catch (err) {
      showSnack({ icon: "cross", text: exportFailure(errorText(err)).title });
    }
  }

  // The end of the Save job that Copy waits for (rule 5): the snackbar of its result. A job
  // with no copy of its own gets its copy from this window. A failure or a cancel changes no
  // clipboard.
  $effect(() => {
    const wait = copyWait;
    if (wait === null) return;
    const job = app.jobs.find((j) => j.id === wait.id);
    const state = job?.state;
    if (state?.kind === "queued" || state?.kind === "running") return;
    copyWait = null;
    if (!job || !state) return;
    if (state.kind === "done" && wait.window && !state.copied) {
      void backend.copyToClipboard([job.clip_path]).then(
        () => doneSnack({ ...job, state: { ...state, copied: true } }),
        () => showSnack({ icon: "cross", text: "Failed" }),
      );
    } else if (state.kind === "done") doneSnack(job);
    else if (state.kind === "failed") showSnack({ icon: "cross", text: exportFailure(state.error).title, detail: jobName(job), action: { label: "Retry", run: () => void backend.retryExportJob(job.id) } });
  });

  /** The done Save jobs of this clip that the editor took. */
  const seenDone = new Set<number>();
  // A done Save of this clip is its new edited version: the header badge and the state of Save follow it.
  $effect(() => {
    if (!clip) return;
    for (const job of app.jobs) {
      if (job.output !== "save" || job.clip_path !== clip.path || job.state.kind !== "done" || seenDone.has(job.id)) continue;
      seenDone.add(job.id);
      card = job.state.clip;
      rendered = jobKey(job);
    }
  });

  /** `Quick cut`: the instant copy with no encode makes a new clip (spec section 16.7). The editor shows its end, not the queue. */
  async function quickCut() {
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
        tag: "New",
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
      card = await backend.setFavorite(clip.path, !clip.favorite);
      clip = originalOf(card);
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  async function finishRename(save: boolean, refocus = false) {
    if (!clip || !renaming) return;
    renaming = false;
    const targetClip = clip;
    const title = titleInput?.value.trim() || null;
    if (save && title !== targetClip.title) {
      try {
        const updated = await backend.setTitle(targetClip.path, title);
        if (!closed) {
          card = updated;
          clip = originalOf(updated);
        }
      } catch {
        if (!closed) showSnack({ icon: "cross", text: "Failed" });
      }
    }
    if (refocus && !closed) {
      await tick();
      titleButton?.focus();
    }
  }

  /** Step to the previous or next clip in the Library order, leaving by the same rules as Esc (spec section 24). */
  function stepClip(delta: -1 | 1) {
    if (neighborPath(app.library.editorOrder, app.library.editorIndex, delta) === null) return;
    if (renaming) void finishRename(true);
    if (editingText) endTyping();
    if (editingLine) endTypingLine();
    stepEditorClip(app.library.editorIndex + delta);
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

  let speakerSeg = $state<HTMLElement | null>(null);
  let speakerPill = $state<HTMLElement | null>(null);
  let prevSpeakerCell: number | null = null;

  $effect(() => {
    const activeNumber = workspace && selectedSubLine ? lineSpeaker(selectedSubLine) : null;
    void allSpeakers.length;
    const animate = prevSpeakerCell !== null && activeNumber !== null && prevSpeakerCell !== activeNumber;
    prevSpeakerCell = activeNumber;
    const seg = speakerSeg;
    const pill = speakerPill;
    void tick().then(() => {
      const active = activeNumber === null ? null : (seg?.querySelector<HTMLElement>('.segment[aria-checked="true"]') ?? null);
      syncIndicator(pill, active, animate);
    });
  });

  function onWindowKey(event: KeyboardEvent) {
    if (app.keysOpen || event.defaultPrevented || menuOpen || renaming) return;
    if (!clip) {
      if (event.key === "Escape") {
        event.preventDefault();
        location.hash = "#/library";
      } else if ((event.key === "PageUp" || event.key === "PageDown") && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) {
        event.preventDefault();
        stepClip(event.key === "PageUp" ? -1 : 1);
      }
      return;
    }
    // A key event sent to `window` or `document` has no element target: count it as the page body.
    const target = event.target instanceof HTMLElement ? event.target : document.body;
    const typing =
      (target instanceof HTMLInputElement && (target.type === "text" || target.type === "number" || target.type === "search")) ||
      target instanceof HTMLTextAreaElement ||
      target.isContentEditable;
    const ctrl = event.ctrlKey || event.metaKey;
    const control = target.closest("button, [role=radio], [role=switch], input, [role=slider], [role=listbox]") !== null;
    const key = event.key;
    const lower = key.toLowerCase();
    if (ctrl && key === "Enter") void save();
    else if (ctrl && lower === "s") void (event.shiftKey ? saveAsNew() : save());
    else if (ctrl && lower === "c" && !typing) void copyNow();
    else if (ctrl && lower === "z" && !typing) (event.shiftKey ? redo : undo)();
    else if (ctrl && lower === "y" && !typing) redo();
    else if (key === "Escape") {
      // Esc has 3 steps: end the typing, clear the selection (a text item, a line or a speaker), back to the library.
      if (editingText) endTyping();
      else if (editingLine) endTypingLine();
      else if (selectedText !== null) selectedText = null;
      else if (selectedLine !== null) selectedLine = null;
      else if (chosenSpeaker !== null) chosenSpeaker = null;
      else location.hash = "#/library";
    } else if (typing || ctrl || event.altKey) return;
    else if ((key === "PageUp" || key === "PageDown") && !event.shiftKey && !editingText && !editingLine && renamingSpeaker === null) {
      stepClip(key === "PageUp" ? -1 : 1);
    } else if (event.shiftKey && /^Digit[1-3]$/.test(event.code)) {
      const index = Number(event.code.slice(5)) - 1;
      const lane = lanes[index];
      if (lane) setLane(index, { muted: !lane.muted });
    } else if (key === " " && !control) togglePlay();
    else if (key === "ArrowLeft" || key === "ArrowRight") seek(playheadMs + (key === "ArrowRight" ? 1000 : -1000));
    else if ((key === "ArrowUp" || key === "ArrowDown") && selectedLine !== null && !control) {
      // Up and Down go to the line before and after in the list, also across speakers; with a filter, in the list of the filter.
      const listed = filteredLines(edits.subtitles, lineFilter);
      const next = listed[listed.indexOf(selectedLine) + (key === "ArrowDown" ? 1 : -1)];
      if (next !== undefined) selectLine(next);
    } else if (key === "Enter" && event.shiftKey && selectedLine !== null) void splitSelectedLine(null);
    else if (key === "Enter" && selectedLine !== null && !control) typeLine(true);
    else if (key === "," || key === ".") seek(playheadMs + (key === "." ? 1 : -1) * frameMs);
    else if (lower === "i") setRange(Math.min(Math.round(playheadMs), edits.end_ms - 1000), edits.end_ms);
    else if (lower === "o") setRange(edits.start_ms, Math.max(Math.round(playheadMs), edits.start_ms + 1000));
    else if (lower === "s") splitTool();
    else if (lower === "x") removeTool();
    else if (key === "[" || key === "]") commit(stepSpeed(edits, playheadMs, key === "]" ? 1 : -1));
    else if (lower === "c") setCropOn(edits.crop_9x16 === null);
    else if (lower === "t") void textTool();
    else if (lower === "u") toggleTab();
    else if (lower === "j" && selectedLine !== null) joinLine(selectedLine);
    else if (lower === "h" && workspace) hideSpeaker(event.shiftKey);
    else if (lower === "m") muted = !muted;
    else if (panelTab === "subtitles" && /^[1-7]$/.test(key)) {
      // In the tab Subtitles the keys 1 to 7 are the speakers, also with no subtitles: then they do nothing (spec section 22.14 rule 1).
      if (workspace) void moveLineTo(Number(key));
    } else if (["1", "2", "3", "4"].includes(key)) kind = TARGETS[Number(key) - 1].kind;
    else if (lower === "f") void setFavorite();
    else if (lower === "n") jumpMark(event.shiftKey ? -1 : 1);
    else if (lower === "b") jumpBookmark(event.shiftKey ? -1 : 1);
    else if (lower === "k" && card && isListed(card)) void keepNow();
    else if (key === "F2") renaming = true;
    else if (key === "Delete" && (selectedText !== null || selectedLine !== null)) removeTool();
    else if (key === "Delete") void remove();
    else return;
    event.preventDefault();
  }

  onMount(() => {
    void (async () => {
      const listed = await backend.getClip(path);
      if (!listed) {
        missing = true;
        return;
      }
      // A clip of the list Highlights: touched and held before the editor reads its file, so
      // that the recorder neither replaces it nor moves it to the Recycle Bin (spec 20.3 rule 7, 20.5).
      if (isListed(listed)) {
        try {
          await backend.holdClip(listed.path);
        } catch {
          missing = true;
          return;
        }
        heldPath = listed.path;
        if (closed) {
          void backend.releaseClip(listed.path);
          return;
        }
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
      loadedEdits = forExport(start);
      // The done jobs of the queue are older than this editor: they do not change the card.
      for (const job of app.jobs) if (job.state.kind === "done") seenDone.add(job.id);
      card = listed;
      clip = found;
      loaded = true;
      void backend
        .clipTranscript(found.path)
        .then((read) => (transcript = read))
        .catch((err) => console.warn(errorText(err)));
      // The subtitles jobs of the queue that ended are older than this editor.
      for (const job of app.jobs) if (job.kind !== "export" && job.state.kind !== "queued" && job.state.kind !== "running") seenSubJobs.add(job.id);
      const limitBytes = found.limit_bytes;
      customMb = Math.min((limitBytes ?? 25_000_000) / 1_000_000, maxCustomMb);
      // A new Custom target starts with Limit; Bitrate, Quality and Resolution start with the settings.
      if (app.config) {
        customMbps = app.config.advanced.video_bitrate / 1_000_000;
        customQuality = app.config.advanced.quality;
        const height = resolutionHeight(app.config.clip.resolution);
        customHeight = height !== null && height <= found.height ? height : null;
      }
      // The first target (spec section 16.4): the target of the edited version, of the last export, or the Fit target of the limit of the clip.
      const first = listed.edited?.target ?? listed.last_target ?? fitTarget(limitBytes);
      if (first.kind === "custom" || first.kind === "bitrate" || first.kind === "quality") {
        kind = "custom";
        customHeight = first.max_height;
        customFps = first.max_fps;
        if (first.kind === "custom") customMb = Math.min(first.limit_bytes / 1_000_000, maxCustomMb);
        else if (first.kind === "bitrate") customMbps = first.video_bitrate / 1_000_000;
        else customQuality = first.quality;
        customMode = first.kind === "custom" ? "limit" : first.kind;
      } else kind = first.kind;
      // The edited version is the render of the stored edits: its key, for the state `saved`.
      if (listed.edited?.up_to_date && listed.edited.target) rendered = renderKey(loadedEdits, found.duration_ms, listed.edited.target);
    })();
    void backend
      .smoothAvailable()
      .then((available) => (smoothAvailable = available))
      .catch((err) => console.warn(errorText(err)));
    window.addEventListener("keydown", onWindowKey);
    return () => {
      closed = true;
      if (heldPath !== null) void backend.releaseClip(heldPath);
      window.removeEventListener("keydown", onWindowKey);
      clearTimeout(saveTimer);
      clearTimeout(predictTimer);
      clearTimeout(longestTimer);
      clearTimeout(newTimer);
      clearTimeout(styleTimer);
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

  // The fonts of Windows, when the tab `Subtitles` first shows.
  let fontsRead = false;
  $effect(() => {
    if (panelTab !== "subtitles" || fontsRead) return;
    fontsRead = true;
    void backend
      .fontFamilies()
      .then((read) => (fonts = read))
      .catch((err) => console.warn(errorText(err)));
  });

  // A download that the user started in this tab: the job of the clip starts when the model is ready.
  $effect(() => {
    const state = app.model?.state;
    if (!startAfterDownload || state === "downloading") return;
    startAfterDownload = false;
    if (state === "ready" && !edits.subtitles) void startSubtitles();
  });

  // The download of the voice model from the info bar `Voice model`: the voice split of this clip starts with no second click (spec section 22.11).
  $effect(() => {
    const state = app.voiceModel?.state;
    if (!splitAfterDownload || state === "downloading") return;
    splitAfterDownload = false;
    if (state === "ready") void splitVoices();
  });

  // The layout of the workspace that fn8 remembers (spec section 22.4 rule 6): at first each lane is folded.
  $effect(() => {
    const stored = app.config?.ui.subtitles_workspace;
    if (layoutRead || !app.config) return;
    layoutRead = true;
    unfoldedSpeakers = [...(stored?.unfolded_speakers ?? [])];
    clipUnfolded = stored?.clip_lanes_unfolded ?? false;
  });

  // The voices that fn8 remembers, for the list below a name: read when the workspace opens.
  $effect(() => {
    if (!workspace) return;
    void backend
      .listVoices()
      .then((read) => (knownVoices = read))
      .catch((err) => console.warn(errorText(err)));
  });

  // The player keeps 160 px (spec section 22.5 rule 6): an unfold that makes it lower folds the speaker lane that the user unfolded first, then the next.
  $effect(() => {
    const unfolded = unfoldedSpeakers;
    if (!workspace || unfolded.length === 0 || !playerBox) return;
    void clipUnfolded;
    void tick().then(() => {
      if (playerBox && playerBox.clientHeight < PLAYER_MIN_PX && unfoldedSpeakers.length > 0) setLayout(unfoldedSpeakers.slice(1), clipUnfolded);
    });
  });

  /** The subtitles jobs of this clip whose end the editor took. */
  const seenSubJobs = new Set<number>();
  // The end of a subtitles job of this clip (spec sections 18.5 rule 5 and 22.11): the transcript,
  // and the lines that the job wrote. The editor reads the stored edits again before its next
  // write, so a write of the editor never replaces the lines of the job. A `Split voices` job
  // wrote new speakers into the lines of the edits: they come back as 1 step of `Undo`.
  $effect(() => {
    const job = subJob;
    if (!clip || !job || job.state.kind === "queued" || job.state.kind === "running" || seenSubJobs.has(job.id)) return;
    seenSubJobs.add(job.id);
    if (job.state.kind !== "transcribed") return;
    const path = clip.path;
    const written = job.state.written;
    const split = job.kind === "split_voices";
    syncingSubtitles = written;
    void (async () => {
      try {
        transcript = await backend.clipTranscript(path);
        if (!written) return;
        const stored = await backend.getClipEdits(path);
        if (stored?.subtitles && (split || !edits.subtitles)) {
          commit(withSubtitles(edits, stored.subtitles));
          selectedLine = null;
          chosenSpeaker = null;
        }
      } catch (err) {
        console.warn(errorText(err));
      } finally {
        syncingSubtitles = false;
      }
    })();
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
      undefined,
      clip.fps,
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
    const size = (width: number, height: number) => {
      pictureW = Math.min(width, height * aspect);
      pictureH = pictureW / aspect;
    };
    size(playerBox.clientWidth, playerBox.clientHeight);
    const observer = new ResizeObserver(([entry]) => size(entry.contentRect.width, entry.contentRect.height));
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
      <button class="btn" type="button" title="Previous clip (PageUp)" disabled={prevPath === null} onclick={() => stepClip(-1)}>Prev<span class="hint">PgUp</span></button>
      <button class="btn" type="button" title="Next clip (PageDown)" disabled={nextPath === null} onclick={() => stepClip(1)}>Next<span class="hint">PgDn</span></button>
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
              if (event.key === "Enter") {
                event.preventDefault();
                void finishRename(true, true);
              } else if (event.key === "Escape") {
                event.preventDefault();
                void finishRename(false, true);
              }
            }}
            onblur={() => void finishRename(true)}
          />
        {:else}
          <h1 class="editor-title">
            <button
              class="editor-title-btn"
              type="button"
              data-content
              aria-label="Rename {c.title ?? c.game}"
              title="Rename (F2)"
              bind:this={titleButton}
              onclick={() => (renaming = true)}>{c.title ?? c.game}</button
            >
          </h1>
        {/if}
        <p class="editor-meta" data-content>
          {c.game} · {dateText(c.created_unix_ms)}, {timeOfDay(c.created_unix_ms)} · {duration(c.duration_ms)} · {format(c.width, c.height, c.fps)}
        </p>
      </div>
      {#if card && cardLabel(card)}<span class="highlight-tag">{cardLabel(card)}</span>{/if}
      {#if card?.edited}
        <SizeBadge bytes={card.bytes} limit={card.limit_bytes} edited title="Edited version. Original: {mb(c.bytes)} MB." />
      {:else}
        <SizeBadge bytes={c.bytes} limit={clipLimit} />
      {/if}
      {#if keptHere}
        <button class="btn keep-btn" type="button" data-state="kept" aria-disabled="true"><span class="btn-state"><Icon name="check" />Kept</span></button>
      {:else if card && isListed(card)}
        <button class="btn keep-btn" type="button" data-state="keep" title="Keep this clip (K)" onclick={() => void keepNow()}>Keep<span class="hint">K</span></button>
      {/if}
      {#if copyJob}
        {@const waitText = copyJob.state.kind === "running" ? `${percentOf(copyJob)}%` : "queued"}
        <button class="btn copy-btn" type="button" data-copies="save" aria-busy="true" aria-label="Copy: waits for the Save, {waitText}" title="Copy waits for the Save"
          ><Icon name={copyJob.state.kind === "running" ? "play" : "more"} />Copy{#if copyJob.state.kind === "running"}<span class="hint" data-content>{waitText}</span
            >{:else}<span class="hint">Queued</span>{/if}</button
        >
      {:else}
        <button class="btn copy-btn" type="button" data-copies={copies} title={COPY_TITLES[copies]} onclick={copyNow}
          >{#if copies !== "original"}<Icon name="edit" />{/if}Copy<span class="hint">Ctrl+C</span></button
        >
      {/if}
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
            onloadeddata={() => requestAnimationFrame(() => startTrackDecode())}
            onerror={() => startTrackDecode()}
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
                selectedLine = null;
                pictureDrag = { kind: "text", index, x: event.clientX, y: event.clientY, startX: text.x, startY: text.y };
              }}
              ondblclick={async () => {
                selectedText = index;
                selectedLine = null;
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
          {#if edits.subtitles}
            <VideoSubs
              {edits}
              {playheadMs}
              {pictureW}
              {pictureH}
              {frame}
              {previewFont}
              onselect={selectLine}
              onedit={(index) => {
                selectLine(index);
                typeLine(true);
              }}
              onposition={(position, key) => changeStyle({ position }, key)}
            />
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
      {#if workspace}
        {@const line = selectedSubLine}
        {@const splitWord = line ? (editingLine ? caretWord : splitWordAt(line, playheadMs)) : null}
        <!-- The tools row of the workspace (spec section 22.7): the actions of the selected line, and one cell for each speaker. -->
        <div class="tools tools--lines" role="toolbar" aria-label="Line">
          <button
            class="btn"
            type="button"
            title="Split this line at the caret (Shift+Enter)"
            disabled={!line || !canSplitAt(line, splitWord)}
            onpointerdown={(event) => event.preventDefault()}
            onclick={() => void splitSelectedLine(splitWord)}>Split<span class="hint">Shift+Enter</span></button
          >
          <button
            class="btn"
            type="button"
            title="Join with the next line of this speaker (J)"
            disabled={selectedLine === null || nextOfSpeaker(edits.subtitles, selectedLine) === null}
            onpointerdown={(event) => event.preventDefault()}
            onclick={() => selectedLine !== null && joinLine(selectedLine)}>Join<span class="hint">J</span></button
          >
          <button class="btn" type="button" title="Remove this line (X)" disabled={!line} onclick={removeSelectedLine}>Remove<span class="hint">X</span></button>
          <div class="tool-group">
            <span class="label">Speaker</span>
            <Help subject="Speaker" text="A key from 1 to 7 moves the selected line to that speaker, and New adds a speaker." />
            <div class="segmented segmented--keys is-motion" role="radiogroup" aria-label="Speaker of this line" aria-disabled={!line || undefined} bind:this={speakerSeg}>
              <span class="motion-pill" aria-hidden="true" bind:this={speakerPill}></span>
              {#each allSpeakers as speaker (speaker.number)}
                {@const name = speakerLabel(speaker, ownName)}
                <button
                  class="segment"
                  type="button"
                  role="radio"
                  aria-checked={line !== undefined && lineSpeaker(line) === speaker.number}
                  aria-label="Speaker {speaker.number}: {name}"
                  title="Move the line to {name} ({speaker.number})"
                  disabled={!line}
                  onclick={() => void moveLineTo(speaker.number)}>{speaker.number}</button
                >
              {/each}
            </div>
            <button
              class="btn"
              type="button"
              title={freeNumber === null ? "A clip has 7 speakers at most" : `Move the line to a new speaker (${freeNumber})`}
              disabled={!line || freeNumber === null}
              onclick={() => void newSpeaker()}>New</button
            >
          </div>
          <div class="tools-end">
            {#if line}<span class="sub-range" data-content>{clock(line.start_ms)} · {seconds(line.end_ms - line.start_ms)}</span>{/if}
            <button class="btn" type="button" title="Undo (Ctrl+Z)" disabled={!canUndo} onclick={undo}>Undo<span class="hint">Ctrl+Z</span></button>
          </div>
        </div>
      {:else}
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
      {/if}
      <Timeline
        durationMs={c.duration_ms}
        fps={c.fps}
        {edits}
        {playheadMs}
        {lanes}
        {oldClip}
        {selectedText}
        {selectedLine}
        ghosts={cutsOnly && quickCutShown ? copySegments : []}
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
          selectedLine = null;
          const text = edits.texts[index];
          if (text && (playheadMs < text.start_ms || playheadMs >= text.end_ms)) seek(text.start_ms);
        }}
        ontexttime={(index, mode, ms) => commit(moveTextTime(edits, index, mode, ms, c.duration_ms), `text-time-${index}`)}
        onsubline={selectLine}
        onsubedit={(index) => {
          selectLine(index);
          typeLine(true);
        }}
        onsubtime={(index, mode, ms) => {
          const moved = moveLineTime(edits, index, mode, ms, c.duration_ms);
          commit(moved.edits, "line-time");
          if (selectedLine === index) selectedLine = moved.index;
          return moved.index;
        }}
        oncolumns={(n) => (columns = n)}
        marks={card?.highlight?.marks ?? []}
        onmark={seek}
        bookmarks={card?.bookmarks ?? []}
        workspace={workspaceView}
        actions={{
          onfold: (number) => setLayout(unfoldedSpeakers.includes(number) ? unfoldedSpeakers.filter((n) => n !== number) : [...unfoldedSpeakers, number], clipUnfolded),
          onfoldclip: () => setLayout(unfoldedSpeakers, !clipUnfolded),
          onhide: (number) => hideSpeaker(false, number),
          onspeaker: chooseSpeaker,
          onrename: (number) => {
            chooseSpeaker(number);
            renamingSpeaker = { speaker: number, where: "lane" };
          },
          onrenameend: (number, name, voice) => void endRename(number, name, voice),
          onmenu: (number) => {
            chooseSpeaker(number);
            speakerMenu = true;
          },
          onmoveline: (index, number) => void moveLineTo(number, index),
        }}
      />
    </section>

    <aside class="panel" aria-label={panelTab === "export" ? "Export" : "Subtitles"}>
      <div class="panel-tabs" role="tablist" aria-label="Panel">
        <button class="panel-tab" type="button" role="tab" aria-selected={panelTab === "export"} title="Export (U)" onclick={() => (panelTab = "export")}>Export</button>
        <button class="panel-tab" type="button" role="tab" aria-selected={panelTab === "subtitles"} title="Subtitles (U)" onclick={() => (panelTab = "subtitles")}>Subtitles</button>
      </div>
      {#if panelTab === "subtitles"}
        <SubtitlesPanel
          view={subState}
          {edits}
          model={app.model}
          voiceModel={app.voiceModel}
          job={subJob}
          {voices}
          {oldClip}
          selected={selectedLine}
          editing={editingLine}
          {fonts}
          gameRecords={app.status !== null && app.status !== undefined && (app.status.state === "buffering" || app.status.state === "saving") && app.status.game !== null && !(app.config?.ui.wait_for_game ?? false)}
          {ownName}
          current={currentSpeaker}
          filter={lineFilter}
          {knownVoices}
          renaming={renamingSpeaker?.where === "panel" && renamingSpeaker.speaker === currentSpeaker}
          {notSplit}
          voicesFound={transcript?.split?.voices_found ?? 0}
          {canSplitVoices}
          menuOpen={speakerMenu}
          onstart={startSubtitles}
          ondownload={downloadModel}
          oncanceldownload={() => void backend.cancelSubtitleModelDownload()}
          oncanceljob={() => subJob && void backend.cancelExportJob(subJob.id)}
          onstyle={(patch, key) => changeStyle(patch, key)}
          onpreviewfont={(font) => (previewFont = font)}
          onselect={selectLine}
          ontyping={typeLine}
          onwords={typeWords}
          oncaret={(word) => (caretWord = word)}
          onsplit={(at) => void splitSelectedLine(at)}
          onjoin={joinLine}
          onresetstyle={() => changeStyle({ ...DEFAULT_STYLE })}
          onremovesubtitles={() => {
            commit(withSubtitles(edits, null));
            selectedLine = null;
            chosenSpeaker = null;
            editingLine = false;
          }}
          onfilter={(filter) => {
            lineFilter = filter;
            if (selectedLine !== null && !filteredLines(edits.subtitles, filter).includes(selectedLine)) selectedLine = null;
          }}
          onspeaker={(change, key) => {
            if (change.kind === "merge") void mergeSpeakers(change.from, change.into);
            else void changeSpeakers(change, key ?? null);
          }}
          onrename={() => {
            if (currentSpeaker !== null) renamingSpeaker = { speaker: currentSpeaker, where: "panel" };
          }}
          onrenameend={(name, voice) => currentSpeaker !== null && void endRename(currentSpeaker, name, voice)}
          onsplitvoices={() => void splitVoices()}
          ondownloadvoice={() => void downloadVoiceModel()}
          oncancelvoice={() => void backend.cancelVoiceModelDownload()}
          onmenu={(open) => (speakerMenu = open)}
        />
      {:else}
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
      <!-- The versions of the clip (spec section 16.4): Save, Save as new, Original, and Quick cut (the owner kept it as a button). -->
      <div class="export-actions">
        <div class="action-row">
          {#if mainState === "save" || mainState === "none"}
            <button
              class="btn btn--primary btn--large btn--block save-btn"
              type="button"
              data-state={mainState}
              aria-live="polite"
              disabled={mainState === "none" || !prediction || prediction.video_bitrate === null || !valid}
              onclick={save}><span>Save</span><span class="hint">Ctrl+S</span></button
            >
          {:else if mainState === "saved"}
            <button class="btn btn--large btn--block save-btn" type="button" data-state="saved" aria-disabled="true" aria-live="polite" aria-label="Saved"
              ><span class="btn-state"><Icon name="check" />Saved</span></button
            >
          {:else if mainState === "queued"}
            <button class="btn btn--large btn--block save-btn" type="button" data-state="queued" aria-disabled="true" aria-live="polite" aria-label="Save: queued"
              ><span class="btn-state"><Icon name="more" />Queued</span></button
            >
          {:else}
            {@const percent = percentOf(saveJob)}
            <button
              class="btn btn--large btn--block save-btn"
              type="button"
              data-state="running"
              aria-disabled="true"
              aria-live="polite"
              aria-label="Save: running, {percent}%"
              ><span class="btn-state"><Icon name="play" /><span data-content>{percent}%</span></span><span class="queue-meter" aria-hidden="true"
                ><span class="queue-meter-fill" style:--progress={percent / 100}></span></span
              ></button
            >
          {/if}
          <Help subject="Save" text={SAVE_TIPS[mainState]} end up />
        </div>
        <div class="action-row">
          {#if newShown}
            <button class="btn btn--block" type="button" aria-live="polite"><span class="btn-state"><Icon name="check" />Queued</span></button>
          {:else}
            <button class="btn btn--block" type="button" disabled={mainState === "none" || !prediction || prediction.video_bitrate === null || !valid} onclick={saveAsNew}
              ><span>Save as new</span><span class="hint">Ctrl+Shift+S</span></button
            >
          {/if}
          <Help subject="Save as new" text="Save as new adds a job that makes a separate clip, and this clip does not change." end up />
        </div>
        <div class="action-row">
          <button class="btn btn--block original-btn" type="button" disabled={!card?.edited} onclick={revert}>Original</button>
          <Help
            subject="Original"
            text={card?.edited
              ? `Original deletes the edited version, so the clip is the original of ${mb(c.bytes)} MB again, and the edits stay.`
              : "This clip is the original, because it has no edited version."}
            center
            up
          />
          <button
            class="btn btn--block"
            type="button"
            disabled={whole || !cutsOnly || !valid}
            onclick={quickCut}
            onpointerenter={() => (quickCutShown = true)}
            onpointerleave={() => (quickCutShown = false)}
            onfocus={() => (quickCutShown = true)}
            onblur={() => (quickCutShown = false)}>Quick cut</button
          >
          <Help subject="Quick cut" text={quickCutTip} end up />
        </div>
      </div>
      {/if}
    </aside>
  </div>
  {#if app.keysOpen}<KeysList items={panelTab === "subtitles" ? WORKSPACE_KEYS : EDITOR_KEYS} />{/if}
  <!-- A clip of the list Highlights shows its folder (design/v2/spec.md section 20.7, rule 8). -->
  <StatusBar mode={workspace ? "Subtitles" : "Editor"}><span class="path" data-content>{card && isListed(card) ? "Highlights\\" : ""}{fileName(c.path)}</span></StatusBar>
{:else}
  <div class="empty">
    {#if missing}
      <p class="empty-line"><Mark kind="info" />No clip</p>
      <a class="btn" href="#/library">Library</a>
    {/if}
  </div>
  <StatusBar mode="Editor" />
{/if}
