<script lang="ts" module>
  /** The state of the tab `Subtitles` (design/v2/spec.md section 18.5). */
  export type SubtitlesState = "done" | "running" | "queued" | "model" | "download" | "novoice" | "failed" | "nospeech" | "empty";
</script>

<script lang="ts">
  import { tick } from "svelte";

  import { clock, gb, seconds } from "../format";
  import {
    blockPosition,
    DEFAULT_FONT,
    downloadPercent,
    FAILED_TIPS,
    isHex,
    lineText,
    modelBytes,
    PALETTE,
    splitWordAt,
    SUBTITLES_FAILED,
    trackMuted,
  } from "../subtitles";
  import type { ClipEdits, FontFamily, ModelState, QueuedExport, SubtitleKind, SubtitleSize, SubtitleStyle, VoiceTrack } from "../types";
  import Help from "./Help.svelte";
  import Icon from "./Icon.svelte";
  import InfoBar from "./InfoBar.svelte";
  import Mark from "./Mark.svelte";
  import Menu from "./Menu.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";

  // The tab `Subtitles` of the right panel of the editor (design/v2/spec.md sections 18.5,
  // 18.8 and 18.9): one state at a time. The model (download), the job (progress), or the
  // style and the lines. The editor owns the edits: each control calls back with the change.

  let {
    view,
    edits,
    model,
    job,
    voices,
    oldClip,
    selected,
    editing,
    playheadMs,
    fonts,
    gameRecords,
    onstart,
    ondownload,
    oncanceldownload,
    oncanceljob,
    onstyle,
    onpreviewfont,
    onselect,
    ontyping,
    onwords,
    onsplit,
    onjoin,
    onremove,
    onresetstyle,
    onremovesubtitles,
  }: {
    view: SubtitlesState;
    edits: ClipEdits;
    model: ModelState | null;
    /** The last subtitles job of this clip. */
    job: QueuedExport | undefined;
    /** The voice tracks of the clip: `Mic` and `Discord`, or `Mix`. */
    voices: VoiceTrack[];
    oldClip: boolean;
    selected: number | null;
    editing: boolean;
    playheadMs: number;
    fonts: FontFamily[];
    /** A game records and a job of the editor runs: the info bar `Game running`. */
    gameRecords: boolean;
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
    /** Split the selected line before word `at` (`null`: at the playhead). */
    onsplit: (at: number | null) => void;
    /** Join line `index` with the line after it. */
    onjoin: (index: number) => void;
    onremove: () => void;
    onresetstyle: () => void;
    onremovesubtitles: () => void;
  } = $props();

  const subtitles = $derived(edits.subtitles);
  const style = $derived(subtitles?.style);
  const lines = $derived(subtitles?.lines ?? []);
  const line = $derived(selected === null ? null : (lines[selected] ?? null));
  const fontMissing = $derived(style !== undefined && fonts.length > 0 && !fonts.some((f) => f.name === style.font));
  const fontOptions = $derived.by(() => {
    const names = fonts.map((f) => f.name);
    if (style && !names.includes(style.font)) names.unshift(style.font);
    if (!names.includes(DEFAULT_FONT)) names.unshift(DEFAULT_FONT);
    return names.map((name) => ({ value: name, label: name }));
  });
  const position = $derived(style ? blockPosition(style) : null);
  const voiceText = $derived(voices.map((v) => ({ mic: "Mic", discord: "Discord", mix: "Mix" })[v]).join(" · "));
  const startTip = $derived(
    oldClip
      ? "Start makes subtitles from the mixed sound of this clip on this PC, and no sound leaves it."
      : "Start makes subtitles from the Mic and Discord tracks on this PC, and no sound leaves it.",
  );
  /** The split at the caret while the user types, or at the playhead. */
  let caretWord = $state<number | null>(null);
  const splitAt = $derived(editing ? caretWord : line ? splitWordAt(line, playheadMs) : null);
  const canSplit = $derived(line !== null && splitAt !== null && splitAt > 0 && splitAt < line.words.length && line.words[splitAt].start_ms - line.start_ms >= 500 && line.end_ms - line.words[splitAt].start_ms >= 500);
  const percentOf = (j: QueuedExport | undefined) => (j?.state.kind === "running" && j.state.total_ms > 0 ? Math.round((j.state.done_ms / j.state.total_ms) * 100) : 0);
  const wholeMb = (bytes: number) => Math.round(bytes / 1_000_000);

  let moreOpen = $state(false);
  let moreButton = $state<HTMLButtonElement | null>(null);
  let list = $state<HTMLElement | null>(null);
  let input = $state<HTMLInputElement | null>(null);

  // The list scrolls to the selected line, and the typing field takes the focus.
  $effect(() => {
    const index = selected;
    if (index === null || !list) return;
    list.querySelector<HTMLElement>(`[data-index="${index}"]`)?.scrollIntoView({ block: "nearest" });
  });
  $effect(() => {
    if (editing && input) {
      input.focus();
      caretWord = wordsBefore(input);
    }
  });

  /** The count of the words before the caret of the field. */
  function wordsBefore(field: HTMLInputElement): number {
    return field.value.slice(0, field.selectionStart ?? 0).split(/\s+/).filter((w) => w !== "").length;
  }

  /** The keys of the typing (spec section 18.9): Enter and Esc end it, Shift+Enter splits, Backspace and Delete at an edge join, Up and Down go to the next line. */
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
    } else if (event.key === "Backspace" && atStart && selected !== null && selected > 0) {
      event.preventDefault();
      onjoin(selected - 1);
    } else if (event.key === "Delete" && atEnd && selected !== null && selected < lines.length - 1) {
      event.preventDefault();
      onjoin(selected);
    } else if ((event.key === "ArrowUp" || event.key === "ArrowDown") && selected !== null) {
      event.preventDefault();
      const next = selected + (event.key === "ArrowDown" ? 1 : -1);
      if (next < 0 || next >= lines.length) return;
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
      const next = selected === null ? 0 : selected + (event.key === "ArrowDown" ? 1 : -1);
      if (next >= 0 && next < lines.length) onselect(next);
    } else if (event.key === "Enter" && selected !== null) {
      event.preventDefault();
      event.stopPropagation();
      ontyping(true);
    }
  }

  /** The hex field: a valid value applies at once; another value shows the last color again when the field loses the focus. */
  function onHex(field: HTMLInputElement, which: "color" | "highlight") {
    const value = field.value.trim().toUpperCase();
    if (isHex(value)) onstyle({ [which]: value }, `hex-${which}`);
  }
</script>

{#snippet palette(which: "color" | "highlight", value: string, off: boolean)}
  {@const name = which === "color" ? "Color" : "Highlight"}
  <div class="sub-colors" role="radiogroup" aria-label={name} aria-disabled={off || undefined}>
    {#each PALETTE as swatch (swatch.hex)}
      <button
        class="sub-swatch"
        type="button"
        role="radio"
        aria-checked={value.toUpperCase() === swatch.hex}
        aria-label={swatch.name}
        title="{swatch.name} · {swatch.hex}"
        disabled={off}
        onclick={() => onstyle({ [which]: swatch.hex })}><i style:background={swatch.hex}></i></button
      >
    {/each}
  </div>
  <input
    class="input sub-hex"
    type="text"
    value={value}
    maxlength="7"
    aria-label="{name} as a hex value"
    disabled={off}
    oninput={(event) => onHex(event.currentTarget, which)}
    onblur={(event) => (event.currentTarget.value = value)}
    onkeydown={(event) => event.stopPropagation()}
  />
{/snippet}

{#snippet jobBox(label: string, percent: number, data: string, aria: string, live: boolean)}
  <div class="size-meter sub-job" data-state={view === "download" ? "downloading" : "running"} role="status" aria-live={live ? "polite" : undefined}>
    <span class="label">{label}</span>
    <div class="size-meter-figure"><span data-content>{percent}%</span></div>
    <div class="progress" role="progressbar" aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100" aria-label={aria}>
      <div class="progress-fill" style:width="{percent}%"></div>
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
  {@render jobBox("Downloading", downloadPercent(model), `${wholeMb(model.done_bytes)}/${wholeMb(model.total_bytes)} MB`, "Download progress", true)}
  <div class="export-actions">
    <div class="action-row"><button class="btn btn--large btn--block" type="button" onclick={oncanceldownload}><span>Cancel</span></button></div>
  </div>
{:else if view === "running" && job?.state.kind === "running"}
  {@render jobBox("Transcribing", percentOf(job), `${(job.state.done_ms / 1000).toFixed(1)}/${(job.state.total_ms / 1000).toFixed(1)} s · ${voiceText}`, "Subtitles progress", true)}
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
    <div class="sub-name" title="The color of the text"><span class="label">Color</span></div>
    <div class="sub-control">{@render palette("color", style.color, false)}</div>
    <div class="sub-name" title="The color of the current word in Word pop"><span class="label">Highlight</span></div>
    <div class="sub-control">{@render palette("highlight", style.highlight, style.kind === "line")}</div>
    <div class="sub-name"><span class="label">Position</span><Help subject="Position" text="Drag the subtitles on the picture, or use the arrow keys for steps of 1%." end /></div>
    <div class="sub-control"><span data-content>{Math.round(position.x * 100)}% · {Math.round(position.y * 100)}%</span></div>
  </div>
  <div class="sub-head">
    <span class="label">Lines</span>
    <span class="sub-count" data-content>{lines.length}</span>
    {#if oldClip}<span class="kind-tag" title="From the mixed sound">Mix</span>{/if}
    <Help
      subject="Lines"
      text={oldClip ? "These lines come from the mixed sound, so game sound can give wrong words." : "Each line shows while its words sound, and a click on a line moves the playhead to it."}
      end
    />
    <div class="sub-head-end menu-anchor">
      <button class="icon-btn" type="button" aria-label="More" title="More" aria-haspopup="menu" aria-expanded={moreOpen} bind:this={moreButton} onclick={() => (moreOpen = !moreOpen)}
        ><Icon name="more" /></button
      >
      {#if moreOpen}
        <Menu
          aria="Subtitles"
          end
          items={[{ label: "Reset style", run: onresetstyle }, null, { label: "Remove subtitles", run: onremovesubtitles }]}
          onclose={(chosen) => {
            moreOpen = false;
            if (!chosen) moreButton?.focus();
          }}
        />
      {/if}
    </div>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul class="sub-list" role="listbox" aria-label="Lines" bind:this={list} onkeydown={onListKey}>
    {#each lines as l, index (index)}
      {@const off = trackMuted(edits, l.track)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <li
        class="sub-row"
        class:is-off={off}
        role="option"
        aria-selected={selected === index}
        tabindex={(selected ?? 0) === index ? 0 : -1}
        title="{clock(l.start_ms)} to {clock(l.end_ms)}"
        data-index={index}
        onclick={() => onselect(index)}
        ondblclick={() => {
          onselect(index);
          ontyping(true);
        }}
      >
        <span class="sub-time" data-content>{clock(l.start_ms)}</span>
        {#if editing && selected === index}
          <input
            class="sub-edit"
            type="text"
            value={lineText(l)}
            aria-label="Words of line {index + 1}"
            bind:this={input}
            oninput={(event) => {
              caretWord = wordsBefore(event.currentTarget);
              onwords(event.currentTarget.value);
            }}
            onkeyup={(event) => (caretWord = wordsBefore(event.currentTarget))}
            onclick={(event) => (caretWord = wordsBefore(event.currentTarget))}
            onkeydown={onTypingKey}
            onblur={() => ontyping(false)}
          />
        {:else}
          <span class="sub-text" data-content>{lineText(l)}</span>
        {/if}
      </li>
    {/each}
  </ul>
  {#if line}
    <div class="sub-tools" role="toolbar" aria-label="Line">
      <div class="panel-row">
        <span class="label">Line</span>
        <span class="sub-range" data-content>{clock(line.start_ms)} · {seconds(line.end_ms - line.start_ms)}</span>
        <button class="btn sub-remove" type="button" title="Remove this line (X)" onclick={onremove}>Remove<span class="hint">X</span></button>
      </div>
      <div class="panel-row">
        <button
          class="btn btn--block"
          type="button"
          title="Split this line at the caret (Shift+Enter)"
          disabled={!canSplit}
          onpointerdown={(event) => event.preventDefault()}
          onclick={() => onsplit(editing ? caretWord : null)}><span>Split</span><span class="hint">Shift+Enter</span></button
        >
        <button
          class="btn btn--block"
          type="button"
          title="Join with the next line (J)"
          disabled={selected === null || selected >= lines.length - 1}
          onpointerdown={(event) => event.preventDefault()}
          onclick={() => selected !== null && onjoin(selected)}><span>Join</span><span class="hint">J</span></button
        >
      </div>
    </div>
  {/if}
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
