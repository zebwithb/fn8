<script lang="ts">
  import { app, errorText, showSnack } from "../app.svelte";
  import { backend } from "../backend";
  import { noteLines, versionText } from "../format";
  import InfoBar from "./InfoBar.svelte";

  // The info bar of a newer complete package in the local update folder
  // (docs/install.md). The help glyph shows its notes in 5 lines or fewer.
  // Install starts fn8-update.exe, and the app exits; the updater starts the
  // new version.
  let installing = $state(false);

  async function install() {
    installing = true;
    try {
      await backend.installUpdate();
    } catch (err) {
      installing = false;
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Update failed" });
    }
  }
</script>

{#if app.update}
  {@const update = app.update}
  <InfoBar kind="info" title="Update ready" detail={versionText(update.version, update.sha)} tipLines={noteLines(update.notes)}>
    {#snippet actions()}
      <button class="btn btn--primary" type="button" disabled={installing} onclick={install}>Install</button>
    {/snippet}
  </InfoBar>
{/if}
