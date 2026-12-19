<script lang="ts">
  import { onMount } from "svelte";

  import { cardMark, markSpoken, markText, type CardMark, type QueueState } from "../card_marks";
  import { duration, fileName, format, limitMb, mb, timeOfDay } from "../format";
  import { cardLabel, isListed } from "../highlights";
  import type { IconName } from "../icons";
  import { isMotionEnabled } from "../motion";
  import type { ClipMeta } from "../types";
  import Highlight from "./Highlight.svelte";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";
  import Mark from "./Mark.svelte";
  import SizeBadge from "./SizeBadge.svelte";
  import Thumb from "./Thumb.svelte";

  /** The symbol of each status mark (WP-MD3). */
  const MARK_ICONS: Record<CardMark["kind"], IconName> = { broken: "cross", export: "play", queued: "more", edited: "edit" };

  // One clip card (design/v2/spec.md section 5.5). The Library owns the
  // selection, the focus, the actions and the hover preview. The card shows them.
  let {
    clip,
    limit,
    query,
    selected,
    isNew,
    copied,
    fit,
    renaming,
    focusable,
    menu,
    onactivate,
    onfavorite,
    onmore,
    onmenuclose,
    oncopy,
    onfit,
    oncancelfit,
    onrename,
    ondragstart,
    onfocus,
    onkeydown,
    expiring = false,
    onkeep,
    queue = null,
    previewing = false,
    onpreview,
  }: {
    clip: ClipMeta;
    /** The limit of the clip, or `null` for a clip with no limit (Bitrate or Quality). */
    limit: number | null;
    query: string;
    selected: boolean;
    isNew: boolean;
    copied: boolean;
    /** The Fit of this card: `queued`, or `part` of it done (0 to 1). `null`: no Fit. */
    fit: { queued: boolean; part: number } | null;
    renaming: boolean;
    /** The card is the Tab stop of the grid. */
    focusable: boolean;
    /** The items of the open card menu, or `null`. */
    menu: (MenuItem | null)[] | null;
    onactivate: (event: MouseEvent) => void;
    onfavorite: () => void;
    onmore: () => void;
    onmenuclose: (chosen: boolean) => void;
    oncopy: () => void;
    onfit: () => void;
    oncancelfit: () => void;
    /** A new title (`null` removes it), or `undefined` to cancel. */
    onrename: (title: string | null | undefined) => void;
    ondragstart: (event: DragEvent) => void;
    onfocus: () => void;
    onkeydown: (event: KeyboardEvent) => void;
    /** A clip of the list Highlights that the cap takes when the next 5 clips arrive (design/v2/spec.md section 20.5). */
    expiring?: boolean;
    /** `Keep` of a clip of the list Highlights. */
    onkeep?: () => void;
    /** The export of the clip in the export queue that the card foot does not show (WP-MD3), or `null`. */
    queue?: QueueState | null;
    /** The picture plays the clip muted (the hover preview, WP-MD3). */
    previewing?: boolean;
    /** The pointer rests on the card (`true`) or leaves it, or its video failed (`false`). */
    onpreview?: (on: boolean) => void;
  } = $props();

  const over = $derived(limit !== null && clip.bytes > limit);
  /** The label of a highlight (`3 kills`): a cell on the picture, and in the name after the game. */
  const highlight = $derived(cardLabel(clip));
  /** A clip of the list Highlights: no star, and `Keep` is the main button. */
  const listed = $derived(isListed(clip));
  /** The file that the picture shows. */
  const shown = $derived(clip.edited?.path ?? clip.path);
  /** The version (file and size) whose video did not play (WP-MD3). A new version, or the same
   * file with a new size, gets its own try. */
  const version = $derived(`${shown}|${clip.bytes}`);
  let brokenVersion = $state<string | null>(null);
  const broken = $derived(brokenVersion === version);
  const mark = $derived(cardMark({ broken, queue, edited: clip.edited !== null }));
  const label = $derived(
    `${clip.title ? `${clip.title}, ` : ""}${clip.game}, ${highlight ? `${highlight}, ` : ""}${Math.round(clip.duration_ms / 1000)} seconds, ` +
      (limit === null ? `${mb(clip.bytes)} megabytes` : `${mb(clip.bytes)} of ${limitMb(limit)} megabytes${over ? ", over the limit" : ""}`) +
      (clip.edited ? ", edited" : "") +
      (mark !== null && mark.kind !== "edited" ? `, ${markSpoken(mark)}` : "") +
      (expiring ? ", expires next" : ""),
  );
  /** The tooltip of the card: the file, its format and, for an edited version, the size of the original (spec section 16.8). */
  const cardTitle = $derived(
    `${fileName(clip.path)} · ${format(clip.width, clip.height, clip.fps)}${clip.edited ? ` · Edited, original ${mb(clip.edited.original.bytes)} MB` : ""}`,
  );
  const favoriteLabel = $derived(clip.favorite ? "Unfavorite" : "Favorite");
  /** Tab order of the controls in the card: only in the card that is the Tab stop. */
  const inner = $derived(focusable ? 0 : -1);

  let input = $state<HTMLInputElement | null>(null);
  let done = false;

  $effect(() => {
    if (renaming && input) {
      done = false;
      input.focus();
      input.select();
    }
  });

  function finishRename(save: boolean) {
    if (done) return;
    done = true;
    onrename(save ? input?.value.trim() || null : undefined);
  }

  onMount(() => () => (done = true));
</script>

<div
  class="clip-card"
  class:is-focus={focusable}
  class:is-selected={selected}
  class:is-new={isNew}
  class:is-expiring={expiring}
  role="option"
  tabindex={focusable ? 0 : -1}
  aria-label={label}
  aria-selected={selected}
  title={cardTitle}
  draggable={!renaming}
  data-path={clip.path}
  onclick={(event) => (event.target as HTMLElement).closest(".thumb-select") === null && onactivate(event)}
  {ondragstart}
  {onkeydown}
  onfocus={(event) => event.target === event.currentTarget && onfocus()}
  onpointerenter={(event) => event.pointerType === "mouse" && !broken && onpreview?.(true)}
  onpointerleave={() => onpreview?.(false)}
  onpointercancel={() => onpreview?.(false)}
>
  <div class="thumb">
    <Thumb
      path={shown}
      {version}
      thumb={clip.thumb}
      playing={previewing && !broken}
      onbroken={() => {
        brokenVersion = version;
        onpreview?.(false);
      }}
    />
    <label class="thumb-cell thumb-select">
      <input
        class="visually-hidden"
        type="checkbox"
        aria-label="Select"
        tabindex={inner}
        checked={selected}
        onchange={() => onactivate(new MouseEvent("click", { ctrlKey: true }))}
      />
      <span class="check-mark"><Icon name="check" /></span>
    </label>
    {#if mark}
      <span
        class="thumb-cell thumb-status"
        data-mark={mark.kind}
        title={markText(mark)}
        style:--progress={mark.kind === "export" ? mark.percent / 100 : undefined}
        ><Icon name={MARK_ICONS[mark.kind]} /><span aria-hidden="true">{markText(mark)}</span><span class="visually-hidden">{markSpoken(mark)}</span></span
      >
    {/if}
    {#if expiring}<span class="thumb-cell thumb-expires">Expires next</span>{/if}
    {#if !listed}
      <button
        class="thumb-cell thumb-fav"
        type="button"
        tabindex={inner}
        aria-label={favoriteLabel}
        title="{favoriteLabel} (F)"
        aria-pressed={clip.favorite}
        onclick={(event) => {
          event.stopPropagation();
          onfavorite();
        }}><Icon name={clip.favorite ? "star" : "star-off"} /></button
      >
    {/if}
    <button
      class="thumb-cell thumb-more"
      type="button"
      tabindex={inner}
      aria-label="More"
      title="More"
      aria-haspopup="menu"
      aria-expanded={menu !== null}
      onclick={(event) => {
        event.stopPropagation();
        onmore();
      }}><Icon name="more" /></button
    >
    {#if highlight}
      <span class="thumb-end"
        ><span class="thumb-cell thumb-highlight">{highlight}</span><span class="thumb-cell thumb-length" data-content>{duration(clip.duration_ms)}</span></span
      >
    {:else}
      <span class="thumb-cell thumb-length" data-content>{duration(clip.duration_ms)}</span>
    {/if}
  </div>
  {#if menu}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div class="card-menu" role="presentation" onclick={(event) => event.stopPropagation()}>
      <Menu items={menu} aria="Clip" onclose={onmenuclose} />
    </div>
  {/if}
  <div class="card-body">
    {#if renaming}
      <input
        class="input input--title"
        type="text"
        value={clip.title ?? ""}
        placeholder={clip.game}
        maxlength="80"
        aria-label="Clip title"
        bind:this={input}
        onclick={(event) => event.stopPropagation()}
        onkeydown={(event) => {
          event.stopPropagation();
          if (event.key === "Enter") finishRename(true);
          if (event.key === "Escape") finishRename(false);
        }}
        onblur={() => finishRename(true)}
      />
    {:else}
      <h3 class="card-title" data-content><Highlight text={clip.title ?? clip.game} {query} /></h3>
    {/if}
    <p class="card-meta" data-content>
      {#if clip.title}<Highlight text={clip.game} {query} /> · {timeOfDay(clip.created_unix_ms)}{:else}{timeOfDay(clip.created_unix_ms)}{/if}
    </p>
  </div>
  <div class="card-foot">
    {#if fit !== null && fit.queued}
      <span class="card-progress"><Mark kind="wait" /><span>Queued</span></span>
    {:else if fit !== null}
      <div class="card-progress">
        <span data-content>{Math.round(fit.part * 100)}%</span>
        <div class="progress" role="progressbar" aria-valuenow={Math.round(fit.part * 100)} aria-valuemin="0" aria-valuemax="100" aria-label="Fit {limitMb(limit ?? 0)} MB">
          <div class="progress-fill" style:--progress={fit.part}></div>
        </div>
      </div>
    {/if}
    {#if fit !== null}
      <button
        class="btn"
        type="button"
        tabindex={inner}
        onclick={(event) => {
          event.stopPropagation();
          oncancelfit();
        }}>Cancel</button
      >
    {:else}
      <SizeBadge bytes={clip.bytes} {limit} edited={clip.edited !== null} />
      {#if listed}
        <button
          class="btn keep-btn"
          type="button"
          tabindex={inner}
          title="Keep (K)"
          onclick={(event) => {
            event.stopPropagation();
            onkeep?.();
          }}>Keep</button
        >
      {:else if over}
        <button
          class="btn btn--primary"
          type="button"
          tabindex={inner}
          aria-label="Fit {limitMb(limit ?? 0)} MB"
          title="Fit {limitMb(limit ?? 0)} MB"
          onclick={(event) => {
            event.stopPropagation();
            onfit();
          }}>Fit</button
        >
      {:else if copied}
        <button class="btn" type="button" tabindex={inner} aria-live="polite" onclick={(event) => event.stopPropagation()}
          ><span class="copied-ico" class:is-entering={isMotionEnabled()}><Icon name="check" /></span>Copied</button
        >
      {:else}
        <button
          class="btn"
          type="button"
          tabindex={inner}
          onclick={(event) => {
            event.stopPropagation();
            oncopy();
          }}>Copy</button
        >
      {/if}
    {/if}
  </div>
</div>
