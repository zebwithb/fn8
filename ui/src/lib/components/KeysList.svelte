<script lang="ts">
  import { shutter } from "../motion";

  // The list of shortcuts of a screen. The Keys button and the key ? open it, Esc closes it.
  let { items }: { items: [string, string][] } = $props();
</script>

<dl class="keys-list" aria-label="Keys" in:shutter={{ dir: "up" }} out:shutter={{ dir: "up", exit: true }}>
  {#each items as [key, label] (key)}
    <dt>{key}</dt>
    <dd>{label}</dd>
  {/each}
</dl>
