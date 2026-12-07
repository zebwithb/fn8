<script lang="ts">
  import { backend } from "../backend";
  import { DETAIL_LIMIT, findingAction, LEVELS, NAME_LIMIT, shorten } from "../pc_check";
  import type { PcFinding } from "../types";
  import Help from "./Help.svelte";
  import Icon from "./Icon.svelte";

  // The list of the findings of the PC check (design/v2/spec.md section 21.4): one line for each
  // finding, in the order that it gets (the caller sorts it). A line: the mark of its level, the
  // name and the detail (shortened, with the whole text in the title and for a screen reader), a
  // help glyph with the fix, and 1 button or none. `buttons`: false in the first run (section 21.5).
  let { findings, buttons = true }: { findings: PcFinding[]; buttons?: boolean } = $props();

  /** The fix of a finding with no action: the level says that no action is necessary. */
  const NO_FIX = "No action is necessary.";

  function act(finding: PcFinding) {
    const action = findingAction(finding);
    // `Change key` opens Settings > Save with the row Key in the state of `Change` (spec section 21.4).
    if (action?.kind === "key") location.hash = "#/settings/save/change";
    else if (action?.kind === "windows") void backend.openWindowsSettings(action.page).catch(() => {});
  }
</script>

{#snippet text(whole: string, limit: number, cls: string)}
  {@const short = shorten(whole, limit)}
  {#if short === whole}
    <span class={cls} title={whole} data-content>{whole}</span>
  {:else}
    <span class={cls} title={whole} data-content><span aria-hidden="true">{short}</span><span class="visually-hidden">{whole}</span></span>
  {/if}
{/snippet}

<ul class="pc-list" aria-label="Findings">
  {#each findings as finding (`${finding.id}:${finding.name}`)}
    {@const level = LEVELS.find((entry) => entry.level === finding.level) ?? LEVELS[2]}
    {@const action = buttons ? findingAction(finding) : null}
    <li class="pc-finding" data-level={level.attr}>
      <span class={level.cls} role="img" aria-label={level.word}><Icon name={level.icon} /></span>
      {@render text(finding.name, NAME_LIMIT, "pc-name")}
      {@render text(finding.detail, DETAIL_LIMIT, "pc-detail")}
      <Help subject={finding.name} text={finding.fix ?? NO_FIX} end />
      {#if action}
        <button class="btn" type="button" aria-label={action.aria} title={action.title} onclick={() => act(finding)}>{action.label}</button>
      {/if}
    </li>
  {/each}
</ul>
