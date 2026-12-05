<script lang="ts">
  import type { Snippet } from "svelte";

  import Help from "./Help.svelte";
  import Mark, { type MarkKind } from "./Mark.svelte";

  // One line: a mark, a title of 1 to 3 words, data, a help glyph, buttons.
  let {
    kind,
    title,
    detail = "",
    tip = "",
    tipLines = [],
    titleIsData = false,
    actions,
  }: {
    kind: MarkKind;
    title: string;
    detail?: string;
    tip?: string;
    /** A tooltip of data lines instead of `tip`. */
    tipLines?: string[];
    /** The title is data, for example the error text of the recorder. */
    titleIsData?: boolean;
    actions?: Snippet;
  } = $props();
</script>

<div class="infobar" class:infobar--error={kind === "error" || kind === "fail"} role={kind === "ok" || kind === "info" ? "status" : "alert"}>
  <Mark {kind} />
  <span class="infobar-title" data-content={titleIsData ? "" : undefined}>{title}</span>
  {#if detail}<span class="infobar-data" data-content>{detail}</span>{/if}
  {#if tip || tipLines.length > 0}<Help subject={title} text={tip} lines={tipLines} end />{/if}
  {#if actions}<div class="infobar-actions">{@render actions()}</div>{/if}
</div>
