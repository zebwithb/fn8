<script lang="ts">
  import { app, cancelUpdate, errorText, installUpdate, showSnack } from "../app.svelte";
  import { downloadText, noteLines, versionText } from "../format";
  import InfoBar from "./InfoBar.svelte";

  // The info bar of a newer version (docs/install.md): a package in a local
  // folder or the signed release on GitHub. The help glyph shows its notes in
  // 5 lines or fewer. Install downloads a release first (only the changed
  // files, with progress and Cancel), then starts fn8-update.exe, and the app
  // exits; the updater starts the new version. A failed or cancelled download
  // changes nothing.
  let installing = $state(false);

  async function install() {
    if (!app.update) return;
    installing = true;
    try {
      if (!(await installUpdate(app.update))) installing = false;
    } catch (err) {
      installing = false;
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Update failed" });
    }
  }
</script>

{#if app.update}
  {@const update = app.update}
  {#if app.download}
    {@const download = app.download}
    <InfoBar
      kind="wait"
      title="Downloading"
      detail={download.totalBytes > 0 ? downloadText(download.doneBytes, download.totalBytes) : versionText(update.version, update.sha)}
      tip="fn8 downloads only the changed files, then checks the signature."
    >
      {#snippet actions()}
        <button class="btn" type="button" onclick={() => void cancelUpdate()}>Cancel</button>
      {/snippet}
    </InfoBar>
  {:else}
    <InfoBar kind="info" title="Update ready" detail={versionText(update.version, update.sha)} tipLines={noteLines(update.notes)}>
      {#snippet actions()}
        <button class="btn btn--primary" type="button" disabled={installing} onclick={install}>Install</button>
      {/snippet}
    </InfoBar>
  {/if}
{/if}
