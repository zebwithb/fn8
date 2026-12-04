<script lang="ts">
  import type { Snippet } from "svelte";

  import { app } from "../app.svelte";

  // The line at the bottom of each screen: the screen name, one data item, the Keys button.
  let { mode, keys = true, children }: { mode: string; keys?: boolean; children?: Snippet } = $props();
</script>

<footer class="statusbar">
  <span class="statusbar-mode">{mode}</span>
  {@render children?.()}
  {#if keys}
    <span class="statusbar-end"
      ><button class="btn" type="button" aria-haspopup="true" aria-expanded={app.keysOpen} onclick={() => (app.keysOpen = !app.keysOpen)}
        >Keys<span class="hint">?</span></button
      ></span
    >
  {/if}
</footer>
