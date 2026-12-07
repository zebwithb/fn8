<script lang="ts">
  import { app, errorText, saveConfig } from "../app.svelte";
  import { lostBar, turnOff } from "../highlights";
  import InfoBar from "./InfoBar.svelte";

  // The info bar `No detection` (design/v2/spec.md section 20.6): fn8 records a game with a
  // detector and cannot read its picture. It shows while `status.highlights.lost` is not null,
  // also after the game closed. Step 1 has 2 reasons and no game update, so the bar has the one
  // button `Turn off` (the brief of WP-AC8, decision 2): the game joins `games_off`.
  const bar = $derived(lostBar(app.status?.highlights, app.config?.highlights));

  async function off(game: string) {
    const config = app.config;
    if (!config) return;
    try {
      const next = $state.snapshot(config);
      await saveConfig({ ...next, highlights: turnOff(next.highlights, game) });
    } catch (err) {
      console.warn(errorText(err));
    }
  }
</script>

{#if bar}
  {@const lost = bar}
  <InfoBar kind="warning" title="No detection" detail={lost.detail} tip={lost.tip}>
    {#snippet actions()}
      <button class="btn" type="button" onclick={() => off(lost.game)}>Turn off</button>
    {/snippet}
  </InfoBar>
{/if}
