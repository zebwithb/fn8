<script lang="ts">
  import { app } from "../app.svelte";
  import { diskBar } from "../disk";
  import InfoBar from "./InfoBar.svelte";

  // The bar `Disk low` or `Disk full` (WP-MD2): the free space of the drive of the clip folder,
  // and the button `Storage` (Settings > Storage, where the clip folder and the cap are).
  const bar = $derived(diskBar(app.status));
</script>

{#if bar}
  <InfoBar kind={bar.kind} title={bar.title} detail={bar.detail} tip={bar.tip}>
    {#snippet actions()}
      <button class="btn" type="button" onclick={() => (location.hash = "#/settings/storage")}>Storage</button>
    {/snippet}
  </InfoBar>
{/if}
