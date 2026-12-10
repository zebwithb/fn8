<script lang="ts" module>
  /** The state of the tab `Subtitles` (design/v2/spec.md section 18.5). */
  export type SubtitlesState = "done" | "running" | "queued" | "model" | "download" | "novoice" | "failed" | "nospeech" | "empty";
</script>

<script lang="ts">
  import { tick } from "svelte";

  import { clock, gb } from "../format";
  import { filteredLines, isOwner, laneSpeakers, type LineFilter, lineSpeaker, nextOfSpeaker, overLimit, previousOfSpeaker, SPEAKER_COLORS, speakerLabel, speakerOf } from "../speakers";
  import { blockPosition, DEFAULT_FONT, downloadPercent, FAILED_TIPS, lineText, modelBytes, PALETTE, SUBTITLES_FAILED, trackMuted } from "../subtitles";
  import type { ClipEdits, FontFamily, ModelState, QueuedExport, SpeakerChange, SubtitleKind, SubtitleSize, SubtitleStyle, VoiceInfo, VoiceTrack } from "../types";
  import ColorControl from "./ColorControl.svelte";
  import Help from "./Help.svelte";
  import Icon from "./Icon.svelte";
  import InfoBar from "./InfoBar.svelte";
  import Mark from "./Mark.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";
  import SpeakerName from "./SpeakerName.svelte";

  // The tab `Subtitles` of the right panel of the editor (design/v2/spec.md sections 18.5, 18.8,
  // 18.9 and 22.12): one state at a time. The model (download), the job (progress), or the
  // workspace: the style, the speaker of the selection, an info bar, and the lines. The actions
  // of a line are in the tools row of the editor (section 22.7). The editor owns the edits: each
  // control calls back with the change.

  let {
    view,
    edits,
    model,
    voiceModel,
    job,
    voices,
    oldClip,
    selected,
    editing,
    fonts,
    gameRecords,
    ownName,
    current,
    filter,
    knownVoices,
    renaming,
    notSplit,
    voicesFound,
    canSplitVoices,
    menuOpen,
    onstart,
    ondownload,
    oncanceldownload,
    oncanceljob,
    onstyle,
    onpreviewfont,
    onselect,
    ontyping,
    onwords,
    oncaret,
    onsplit,
    onjoin,
    onresetstyle,
    onremovesubtitles,
    onfilter,
    onspeaker,
    onrename,
    onrenameend,
    onsplitvoices,
    ondownloadvoice,
    oncancelvoice,
    onmenu,
  }: {
    view: SubtitlesState;
    edits: ClipEdits;
    model: ModelState | null;
    /** The voice model (section 22.11): the info bar `Voice model` shows its state. */
    voiceModel: ModelState | null;
    /** The last subtitles job of this clip. */
    job: QueuedExport | undefined;
    /** The voice tracks of the clip: `Mic` and `Discord`, or `Mix`. */
    voices: VoiceTrack[];
    oldClip: boolean;
    selected: number | null;
    editing: boolean;
    fonts: FontFamily[];
    /** A game records and a job of the editor runs: the info bar `Game running`. */
    gameRecords: boolean;
    /** `subtitles.own_name`: the name of speaker 1 of the `Mic` track. */
    ownName: string;
    /** The speaker that the panel shows: the speaker of the selected line, or the speaker that the user selected by its name. */
    current: number | null;
    filter: LineFilter;
    /** The voices that fn8 remembers, for the list below a name that the user types. */
    knownVoices: VoiceInfo[];
    /** The user types the name of the current speaker in the panel. */
    renaming: boolean;
    /** The clip has lines of a `Discord` or `Mix` track and no voice split (section 22.11). */
    notSplit: boolean;
    /** The voices of the last split before the limit (`Speaker limit`). */
    voicesFound: number;
    /** `Split voices` can start: the clip has a `Discord` or `Mix` track, and no job of the clip waits or runs. */
    canSplitVoices: boolean;
    /** The `More` menu of the speaker is open (also from a right-click on its lane). */
    menuOpen: boolean;
    onstart: () => void;
    ondownload: () => void;
    oncanceldownload: () => void;
    oncanceljob: () => void;
    /** A change of the style. `key`: changes with the same key in a short time make 1 undo step. */
    onstyle: (patch: Partial<SubtitleStyle>, key?: string) => void;
    /** The font with the pointer or the focus in the open font list, or `null`. */
    onpreviewfont: (font: string | null) => void;
    onselect: (index: number) => void;
    /** Start (`true`) or end the typing in the selected line. */
    ontyping: (on: boolean) => void;
    /** The words of the selected line while the user types. */
    onwords: (text: string) => void;
    /** The count of the words before the caret while the user types: the place of `Split` of the tools row. */
    oncaret: (word: number) => void;
    /** Split the selected line before word `at` (Shift+Enter while the user types). */
    onsplit: (at: number) => void;
    /** Join line `index` with the next line of its speaker. */
    onjoin: (index: number) => void;
    onresetstyle: () => void;
    onremovesubtitles: () => void;
    onfilter: (filter: LineFilter) => void;
    /** A change of the speakers: 1 step of `Undo`. `key`: changes with the same key in a short time make 1 step. */
    onspeaker: (change: SpeakerChange, key?: string) => void;
    /** Start the typing of the name of the current speaker in the panel. */
    onrename: () => void;
    /** The end of the typing of a name: the name, or `null` for Esc; `voice`: a voice of the list. */
    onrenameend: (name: string | null, voice?: string) => void;
    onsplitvoices: () => void;
    ondownloadvoice: () => void;
    oncancelvoice: () => void;
    /** Open or close the `More` menu of the speaker. */
    onmenu: (open: boolean) => void;
  } = $props();

  const subtitles = $derived(edits.subtitles);
  const style = $derived(subtitles?.style);
  const lines = $derived(subtitles?.lines ?? []);
  const lanes = $derived(laneSpeakers(subtitles));
  const speaker = $derived(current === null ? undefined : speakerOf(subtitles, current));
  const label = (number: number) => {
    const found = speakerOf(subtitles, number);
    return found ? speakerLabel(found, ownName) : `Speaker ${number}`;
  };
  const shown = $derived(filteredLines(subtitles, filter));
  const hasUnsure = $derived(lines.some((l) => l.unsure !== undefined));
  const fontMissing = $derived(style !== undefined && fonts.length > 0 && !fonts.some((f) => f.name === style.font));
  const fontOptions = $derived.by(() => {
    const names = fonts.map((f) => f.name);
    if (style && !names.includes(style.font)) names.unshift(style.font);
    if (!names.includes(DEFAULT_FONT)) names.unshift(DEFAULT_FONT);
    return names.map((name) => ({ value: name, label: name }));
  });
  const position = $derived(style ? blockPosition(style) : null);
  const trackName = (track: VoiceTrack) => ({ mic: "Mic", discord: "Discord", mix: "Mix" })[track];
  const voiceText = $derived(voices.map(trackName).join(" · "));
  const startTip = $derived(
    oldClip
      ? "Start makes subtitles from the mixed sound of this clip on this PC, and no sound leaves it."
      : "Start makes subtitles from the Mic and Discord tracks on this PC, and no sound leaves it.",
  );
  /** The voices that went to the nearest voice: over 6 in a `Discord` track, over 7 in a `Mix` track (section 22.11 rule 1). */
  const dropped = $derived(Math.max(voicesFound - (oldClip ? 7 : 6), 1));
  const percentOf = (j: QueuedExport | undefined) => (j?.state.kind === "running" && j.state.total_ms > 0 ? Math.round((j.state.done_ms / j.state.total_ms) * 100) : 0);
  const wholeMb = (bytes: number) => Math.round(bytes / 1_000_000);
  const tenthMb = (bytes: number) => (bytes / 1_000_000).toFixed(1);

  let moreOpen = $state(false);
  let filterOpen = $state(false);
  let mergeOpen = $state(false);
  let moreButton = $state<HTMLButtonElement | null>(null);
  let speakerButton = $state<HTMLButtonElement | null>(null);
  let filterButton = $state<HTMLButtonElement | null>(null);
  let list = $state<HTMLElement | null>(null);
  let input = $state<HTMLInputElement | null>(null);

  // The list scrolls to the selected line, and the typing field takes the focus.
  $effect(() => {
    const index = selected;
    if (index === null || !list) return;
    list.querySelector<HTMLElement>(`[data-line="${index + 1}"]`)?.scrollIntoView({ block: "nearest" });
  });
  $effect(() => {
    if (editing && input) {
      input.focus();
      oncaret(wordsBefore(input));
    }
  });

  /** The count of the words before the caret of the field. */
  function wordsBefore(field: HTMLInputElement): number {
    return field.value.slice(0, field.selectionStart ?? 0).split(/\s+/).filter((w) => w !== "").length;
  }

  /** The line before and after `selected` in the list (with a filter, in the list of the filter). */
  function step(direction: 1 | -1): number | null {
    if (selected === null) return shown[0] ?? null;
    const at = shown.indexOf(selected);
    if (at < 0) return shown[0] ?? null;
    return shown[at + direction] ?? null;
  }

  /** The keys of the typing (spec section 18.9): Enter and Esc end it, Shift+Enter splits, Backspace and Delete at an edge join with the line of the same speaker, Up and Down go to the next line. */
  async function onTypingKey(event: KeyboardEvent) {
    event.stopPropagation();
    const field = event.currentTarget as HTMLInputElement;
    const atStart = field.selectionStart === 0 && field.selectionEnd === 0;
    const atEnd = field.selectionStart === field.value.length && field.selectionEnd === field.value.length;
    if (event.key === "Enter" && event.shiftKey) {
      event.preventDefault();
      onsplit(wordsBefore(field));
    } else if (event.key === "Enter" || event.key === "Escape") {
      event.preventDefault();
      ontyping(false);
    } else if (event.key === "Backspace" && atStart && selected !== null && previousOfSpeaker(subtitles, selected) !== null) {
      event.preventDefault();
      onjoin(previousOfSpeaker(subtitles, selected)!);
    } else if (event.key === "Delete" && atEnd && selected !== null && nextOfSpeaker(subtitles, selected) !== null) {
      event.preventDefault();
      onjoin(selected);
    } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      const next = step(event.key === "ArrowDown" ? 1 : -1);
      if (next === null) return;
      onselect(next);
      await tick();
      input?.focus();
    }
  }

  /** The list is 1 Tab stop: Up and Down select, Enter starts the typing. */
  function onListKey(event: KeyboardEvent) {
    if (editing) return;
    if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      event.stopPropagation();
      const next = step(event.key === "ArrowDown" ? 1 : -1);
      if (next !== null) onselect(next);
    } else if (event.key === "Enter" && selected !== null) {
      event.preventDefault();
      event.stopPropagation();
      ontyping(true);
    }
  }

  /** The `More` menu of the speaker (section 22.6 rule 6). */
  const speakerItems = $derived.by((): (MenuItem | null)[] => {
    if (!speaker) return [];
    const others = lanes.filter((s) => s.number !== speaker.number);
    return [
      { label: "Rename", hint: "Enter", run: onrename },
      { label: speaker.hidden ? "Show" : "Hide", hint: "H", run: () => onspeaker({ kind: "hide", speaker: speaker.number, hidden: !speaker.hidden }) },
      { label: "Show only", hint: "Shift+H", run: () => onspeaker({ kind: "show_only", speaker: speaker.number }) },
      null,
      {
        label: "Merge into",
        disabled: others.length === 0 || isOwner(speaker),
        run: () => {
          mergeOpen = true;
          onmenu(true);
        },
      },
    ];
  });

  /** The list of `Merge into`: each other speaker with a lane. */
  const mergeItems = $derived.by((): MenuItem[] => {
    if (!speaker) return [];
    return lanes
      .filter((s) => s.number !== speaker.number)
      .map((s) => ({
        label: `${s.number} ${label(s.number)}`,
        data: { detail: String(s.number), title: `Give each line of ${label(speaker.number)} to ${label(s.number)}` },
        run: () => onspeaker({ kind: "merge", from: speaker.number, into: s.number }),
      }));
  });

  /** The list of the filter: All, Unsure (only with such a line), then each speaker with a lane and its count. */
  const filterItems = $derived.by((): (MenuItem | null)[] => [
    { label: "All", data: { detail: String(lines.length), title: "Each line" }, run: () => onfilter("all") },
    ...(hasUnsure ? [{ label: "Unsure", data: { detail: String(filteredLines(subtitles, "unsure").length), title: "fn8 is not sure of the speaker" }, run: () => onfilter("unsure") }] : []),
    null,
    ...lanes.map((s) => ({ label: `${s.number} ${label(s.number)}`, data: { detail: String(filteredLines(subtitles, s.number).length), title: `The lines of ${label(s.number)}` }, run: () => onfilter(s.number) })),
  ]);
  const filterValue = $derived(filter === "all" ? 0 : filter === "unsure" ? -1 : filter);
  const filterText = $derived(filter === "all" ? "All" : filter === "unsure" ? "Unsure" : `${filter} ${label(filter)}`);
</script>

{#snippet jobBox(name: string, percent: number, data: string, aria: string, estimate: boolean)}
  <div class="size-meter sub-job" data-state={view === "download" ? "downloading" : "running"} role="status" aria-live="polite">
    <span class="label">{name}</span>
    <div class="size-meter-figure" title={estimate ? "An estimate: the voice split gives no exact progress" : undefined}>
      <span data-content>{estimate ? "~" : ""}{percent}%</span>
    </div>
    <div class="progress" role="progressbar" aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100" aria-valuetext={estimate ? `About ${percent}%` : undefined} aria-label={aria}>
      <div class="progress-fill" style:--progress={percent / 100}></div>
    </div>
    <div class="size-meter-format"><span data-content>{data}</span></div>
  </div>
{/snippet}

{#if view === "model"}
  {@const bytes = model ? modelBytes(model) : { done: 0, total: 0 }}
  <div class="size-meter sub-job" data-state="none" role="status">
    <span class="label"
      >Model<Help subject="Model" text="The speech model is a file of {gb(bytes.total)} GB that fn8 downloads once and then uses with no network." end /></span
    >
    <div class="size-meter-figure"><span data-content>{gb(bytes.total)}</span><small data-content>GB</small></div>
    <div class="size-meter-none"><Mark kind="info" /><span>Not downloaded</span></div>
  </div>
  {#if model?.state === "failed"}
    <InfoBar kind="error" title="Download failed" tip={model.reason === "disk_full" ? `The disk has less than ${gb(model.disk_bytes)} GB free, so make room and try again.` : FAILED_TIPS[model.reason]}>
      {#snippet actions()}<button class="btn" type="button" onclick={ondownload}>Retry</button>{/snippet}
    </InfoBar>
  {/if}
  <div class="export-actions">
    <div class="action-row">
      <button class="btn btn--primary btn--large btn--block" type="button" onclick={ondownload}><span>Download</span></button>
      <Help subject="Download" text="Download gets the speech model, and then fn8 makes the subtitles of this clip." end up />
    </div>
  </div>
{:else if view === "download" && model?.state === "downloading"}
  {@render jobBox("Downloading", downloadPercent(model), `${wholeMb(model.done_bytes)}/${wholeMb(model.total_bytes)} MB`, "Download progress", false)}
  <div class="export-actions">
    <div class="action-row"><button class="btn btn--large btn--block" type="button" onclick={oncanceldownload}><span>Cancel</span></button></div>
  </div>
{:else if view === "running" && job?.state.kind === "running"}
  {@const part = job.state.step}
  {#if part?.step === "splitting"}
    <!-- The voice split gives no exact progress (WP-SB4): the percent is an estimate, and it says so. -->
    {@render jobBox("Splitting voices", percentOf(job), `~${(part.done_ms / 1000).toFixed(1)}/${(part.total_ms / 1000).toFixed(1)} s · ${trackName(part.track)}`, "Subtitles progress", true)}
  {:else if part}
    {@render jobBox("Transcribing", percentOf(job), `${(part.done_ms / 1000).toFixed(1)}/${(part.total_ms / 1000).toFixed(1)} s · ${trackName(part.track)}`, "Subtitles progress", false)}
  {:else}
    {@render jobBox("Transcribing", percentOf(job), `${(job.state.done_ms / 1000).toFixed(1)}/${(job.state.total_ms / 1000).toFixed(1)} s · ${voiceText}`, "Subtitles progress", false)}
  {/if}
  {#if gameRecords}
    <InfoBar kind="warning" title="Game running" tip="A subtitles job uses the processor and can lower the FPS of the game." />
  {/if}
  <div class="export-actions">
    <div class="action-row"><button class="btn btn--large btn--block" type="button" onclick={oncanceljob}><span>Cancel</span></button></div>
  </div>
{:else if view === "queued"}
  <div class="size-meter sub-job" data-state="queued" role="status">
    <span class="label">Subtitles</span>
    <div class="size-meter-none"><Mark kind="wait" /><span>Queued</span></div>
  </div>
  <div class="export-actions">
    <div class="action-row"><button class="btn btn--large btn--block" type="button" onclick={oncanceljob}><span>Cancel</span></button></div>
  </div>
{:else if view === "done" && style && position}
  <div class="sub-style" role="group" aria-label="Style" data-style={style.kind}>
    <div class="sub-name"><span class="label">Style</span><Help subject="Style" text="Line shows 1 or 2 rows of text, and Word pop shows 1 to 3 large words." end /></div>
    <div class="sub-control">
      <Segmented
        options={[
          { value: "line" as SubtitleKind, label: "Line" },
          { value: "pop" as SubtitleKind, label: "Word pop" },
        ]}
        value={style.kind}
        aria="Style"
        onchange={(kind) => onstyle({ kind })}
      />
    </div>
    <div class="sub-name"><span class="label">Size</span></div>
    <div class="sub-control">
      <Segmented
        options={[
          { value: "s" as SubtitleSize, label: "S" },
          { value: "m" as SubtitleSize, label: "M" },
          { value: "l" as SubtitleSize, label: "L" },
        ]}
        value={style.size}
        aria="Size"
        onchange={(size) => onstyle({ size })}
      />
    </div>
    <div class="sub-name"><span class="label">Font</span></div>
    <div class="sub-control">
      {#if fontMissing}
        <span class="mark mark--mid" role="img" aria-label="Missing" title="This font is not on this PC, so fn8 uses Cascadia Mono"><Icon name="bang" /></span>
      {/if}
      <Select options={fontOptions} value={style.font} aria="Font" end list onpreview={onpreviewfont} onchange={(font) => onstyle({ font })} />
    </div>
    <div class="sub-name" title="The color of the current word in Word pop"><span class="label">Highlight</span></div>
    <div class="sub-control">
      <ColorControl name="Highlight" hexName="Highlight" palette={PALETTE} value={style.highlight} disabled={style.kind === "line"} onchange={(highlight, key) => onstyle({ highlight }, key)} />
    </div>
    <div class="sub-name"><span class="label">Position</span><Help subject="Position" text="Drag the subtitles on the picture, or use the arrow keys for steps of 1%." end /></div>
    <div class="sub-control"><span data-content>{Math.round(position.x * 100)}% · {Math.round(position.y * 100)}%</span></div>
  </div>
  {#if speaker}
    {@const name = speakerLabel(speaker, ownName)}
    <div class="spk-block" role="group" aria-label="Speaker" data-speaker={speaker.number}>
      <div class="panel-row">
        <span class="label">Speaker</span>
        <Help subject="Speaker" text="fn8 keeps the voice of a speaker with a name on this PC, so the name comes back." end />
        <span class="spk-cell" data-content>{speaker.number}</span>
        <SpeakerName
          number={speaker.number}
          label={name}
          typing={renaming}
          voices={knownVoices}
          refused={speaker.not_voices ?? []}
          onselect={() => {}}
          onstart={onrename}
          onend={(typed) => onrenameend(typed)}
          ontake={(voice) => onrenameend(null, voice)}
        />
        <!-- svelte-ignore a11y_no_static_element_interactions -- in the open list of Merge into, the number of a speaker takes it, as in the tools row -->
        <div
          class="spk-block-end menu-anchor"
          onkeydown={(event) => {
            const target = mergeOpen ? mergeItems.find((item) => item.data?.detail === event.key) : undefined;
            if (!target) return;
            event.preventDefault();
            event.stopPropagation();
            mergeOpen = false;
            onmenu(false);
            target.run();
          }}
        >
          <button class="icon-btn" type="button" aria-label="More" title="More" aria-haspopup="menu" aria-expanded={menuOpen} bind:this={speakerButton} onclick={() => onmenu(!menuOpen)}
            ><Icon name="more" /></button
          >
          {#if menuOpen && !mergeOpen}
            <Menu
              items={speakerItems}
              aria="Speaker {speaker.number}: {name}"
              end
              onclose={(chosen) => {
                onmenu(false);
                if (!chosen) speakerButton?.focus();
              }}
            />
          {/if}
          {#if menuOpen && mergeOpen}
            <Menu
              items={mergeItems}
              aria="Merge into"
              end
              onclose={(chosen) => {
                mergeOpen = false;
                onmenu(false);
                if (!chosen) speakerButton?.focus();
              }}
            />
          {/if}
        </div>
      </div>
      <div class="panel-row spk-color" title="The color of the lines of {name}">
        <span class="label">Color</span>
        <div class="spk-block-end">
          <ColorControl
            name="Color"
            hexName="Color of {name}"
            palette={SPEAKER_COLORS}
            value={speaker.color}
            speakerColors
            onchange={(color, key) => onspeaker({ kind: "color", speaker: speaker.number, color }, key)}
          />
        </div>
      </div>
      {#if speaker.recognized}
        <div class="panel-row spk-voice">
          <span class="voice-mark" role="img" aria-label="Recognized" title="fn8 recognized the voice of {name}"><Icon name="voice" /></span>
          <span>Recognized</span>
          <button class="btn" type="button" title="This voice is not {name}" onclick={() => onspeaker({ kind: "not_voice", speaker: speaker.number })}>Not <span data-content>{name}</span></button>
        </div>
      {/if}
    </div>
  {/if}
  {#if overLimit(subtitles)}
    <InfoBar
      kind="warning"
      title="Speaker limit"
      detail="{voicesFound} voices"
      tip="fn8 found {voicesFound} voices, so the lines of the {dropped === 1 ? 'shortest voice' : `${dropped} shortest voices`} went to the nearest voice."
    />
  {:else if notSplit && voiceModel?.state === "ready"}
    <InfoBar kind="info" title="Not split" tip="All {oldClip ? 'Mix' : 'Discord'} lines have one speaker, because fn8 did not split the voices of this clip yet.">
      {#snippet actions()}<button class="btn" type="button" disabled={!canSplitVoices} onclick={onsplitvoices}>Split voices</button>{/snippet}
    </InfoBar>
  {:else if notSplit && voiceModel?.state === "downloading"}
    <InfoBar kind="info" title="Voice model" detail="{tenthMb(voiceModel.done_bytes)}/{tenthMb(voiceModel.total_bytes)} MB">
      {#snippet actions()}<button class="btn" type="button" onclick={oncancelvoice}>Cancel</button>{/snippet}
    </InfoBar>
  {:else if notSplit && voiceModel && (voiceModel.state === "none" || voiceModel.state === "failed")}
    <InfoBar
      kind={voiceModel.state === "failed" ? "error" : "info"}
      title={voiceModel.state === "failed" ? "Download failed" : "Voice model"}
      tip={voiceModel.state === "failed" ? FAILED_TIPS[voiceModel.reason] : `The voice model is a file of ${tenthMb(voiceModel.download_bytes)} MB that finds who speaks, and fn8 downloads it after a click.`}
    >
      {#snippet actions()}<button class="btn" type="button" onclick={ondownloadvoice}>{voiceModel.state === "failed" ? "Retry" : "Download"}</button>{/snippet}
    </InfoBar>
  {/if}
  <div class="sub-head">
    <span class="label">Lines</span>
    <span class="sub-count" data-content>{filter === "all" ? lines.length : `${shown.length}/${lines.length}`}</span>
    {#if oldClip}<span class="kind-tag" title="From the mixed sound">Mix</span>{/if}
    <Help
      subject="Lines"
      text={oldClip ? "These lines come from the mixed sound, so game sound can give wrong words." : "Each line shows while its words sound, and a click on a line moves the playhead to it."}
      end
    />
    <div class="sub-head-end">
      {#if lanes.length > 1}
        <span class="menu-anchor">
          <button
            class="select spk-filter"
            type="button"
            aria-haspopup="listbox"
            aria-expanded={filterOpen}
            aria-label="Lines of"
            title="Show the lines of one speaker"
            data-filter={filterValue}
            bind:this={filterButton}
            onclick={() => (filterOpen = !filterOpen)}
            ><span class="spk-item">{#if typeof filter === "number"}<span class="spk-cell" data-content>{filter}</span><span data-content>{label(filter)}</span>{:else}<span
                  >{filterText}</span
                >{/if}</span
            ><Icon name="down" /></button
          >
          {#if filterOpen}
            <Menu
              items={filterItems}
              aria="Lines of"
              end
              list
              onclose={(chosen) => {
                filterOpen = false;
                if (!chosen) filterButton?.focus();
              }}
            />
          {/if}
        </span>
      {/if}
      <span class="menu-anchor">
        <button class="icon-btn" type="button" aria-label="More" title="More" aria-haspopup="menu" aria-expanded={moreOpen} bind:this={moreButton} onclick={() => (moreOpen = !moreOpen)}
          ><Icon name="more" /></button
        >
        {#if moreOpen}
          <Menu
            aria="Subtitles"
            end
            items={[
              { label: "Split voices", disabled: !canSplitVoices, run: onsplitvoices },
              { label: "Reset style", run: onresetstyle },
              null,
              { label: "Remove subtitles", run: onremovesubtitles },
            ]}
            onclose={(chosen) => {
              moreOpen = false;
              if (!chosen) moreButton?.focus();
            }}
          />
        {/if}
      </span>
    </div>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul class="sub-list sub-list--speakers" role="listbox" aria-label="Lines" bind:this={list} onkeydown={onListKey}>
    {#each shown as index (index)}
      {@const l = lines[index]}
      {@const number = lineSpeaker(l)}
      {@const hidden = speakerOf(subtitles, number)?.hidden ?? false}
      {@const off = hidden || trackMuted(edits, l.track)}
      {@const doubt = l.unsure !== undefined && !off}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <li
        class="sub-row"
        class:is-off={off}
        role="option"
        aria-selected={selected === index}
        tabindex={(selected ?? shown[0]) === index ? 0 : -1}
        title="{clock(l.start_ms)} to {clock(l.end_ms)} · {label(number)}{hidden ? '. This speaker is hidden.' : doubt ? '. fn8 is not sure of the speaker.' : ''}"
        data-line={index + 1}
        data-speaker={number}
        onclick={() => onselect(index)}
        ondblclick={() => {
          onselect(index);
          ontyping(true);
        }}
      >
        <span class="sub-time" data-content>{clock(l.start_ms)}</span>
        <span class="spk-cell" class:is-unsure={doubt} data-content>{number}</span>
        {#if editing && selected === index}
          <input
            class="sub-edit"
            type="text"
            value={lineText(l)}
            aria-label="Words of line {index + 1}"
            bind:this={input}
            oninput={(event) => {
              oncaret(wordsBefore(event.currentTarget));
              onwords(event.currentTarget.value);
            }}
            onkeyup={(event) => oncaret(wordsBefore(event.currentTarget))}
            onclick={(event) => oncaret(wordsBefore(event.currentTarget))}
            onkeydown={onTypingKey}
            onblur={() => ontyping(false)}
          />
        {:else}
          <span class="sub-text" data-content>{lineText(l)}</span>
        {/if}
      </li>
    {/each}
  </ul>
{:else}
  {#if view === "novoice"}
    <InfoBar kind="info" title="No voice track" tip="This clip has no Mic track and no Discord track, so fn8 has no voice for subtitles." />
  {:else if view === "failed"}
    <InfoBar kind="error" title="Subtitles failed" tip={SUBTITLES_FAILED}>
      {#snippet actions()}<button class="btn" type="button" onclick={onstart}>Retry</button>{/snippet}
    </InfoBar>
  {:else if view === "nospeech"}
    <InfoBar kind="info" title="No speech" tip={oldClip ? "fn8 found no speech in the mixed sound of this clip." : "fn8 found no speech in the Mic and Discord tracks of this clip."} />
  {:else}
    <InfoBar kind="info" title="No subtitles" />
  {/if}
  <div class="export-actions">
    <div class="action-row">
      <button class="btn btn--primary btn--large btn--block" type="button" disabled={view === "novoice"} onclick={onstart}><span>Start</span><span class="hint">U</span></button>
      <Help subject="Start" text={startTip} end up />
    </div>
  </div>
{/if}
