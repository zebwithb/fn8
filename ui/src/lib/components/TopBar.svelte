<script lang="ts">
  import { app, errorText, refreshStatus, showSnack } from "../app.svelte";
  import { backend } from "../backend";
  import { bufferView, MODES } from "../buffer";
  import { statusSign } from "../highlights";
  import type { BufferMode } from "../types";
  import Icon from "./Icon.svelte";
  import Mark from "./Mark.svelte";
  import Segmented from "./Segmented.svelte";

  // The top bar: fn8, the tabs, the recorder status and the 3 cells `Off`, `Auto`, `On`
  // (design/v2/spec.md sections 3.2, 17 and 21). The first run shows fn8 and Setup only.
  // The selected cell is `Status.buffer_mode`, the bullet of the tray menu (section 21.9): a click
  // asks for a mode, and the cell moves only when the `Status` of the reply says so.
  let { active }: { active: "library" | "settings" | "setup" } = $props();

  const view = $derived(app.status === undefined ? null : bufferView(app.status, app.config ?? null));
  /** The tag of the highlights at the end of the status while a game records (design/v2/spec.md section 20.6). */
  const sign = $derived(statusSign(app.status));
  /** The name of the game that records: it gets "…" in a narrow top bar, the tag never does. */
  const game = $derived(view?.source === "game" && view.state === "buffering" ? (app.status?.game ?? null) : null);

  async function setMode(mode: BufferMode) {
    if (mode === view?.mode) return;
    try {
      app.status = await backend.setBufferMode(mode);
    } catch (err) {
      showSnack({ icon: "cross", text: errorText(err) === "the recorder is not running" ? "Not running" : "Failed" });
      await refreshStatus();
    }
  }

  async function start() {
    try {
      await backend.startRecorder();
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
    }
    await refreshStatus();
  }

  const tabs = [
    { name: "library", label: "Library", key: "Ctrl+1", href: "#/library" },
    { name: "settings", label: "Settings", key: "Ctrl+,", href: "#/settings" },
  ] as const;
</script>

<header class="topbar">
  <span class="brand">fn8</span>
  {#if active === "setup"}
    <span class="topbar-title">Setup</span>
  {:else}
    <nav class="tabs" aria-label="Screens">
      {#each tabs as tab (tab.name)}
        <a class="tab" href={tab.href} title="{tab.label} ({tab.key})" aria-current={tab.name === active ? "page" : undefined}>{tab.label}</a>
      {/each}
    </nav>
    {#if view}
      <div
        class="status"
        class:status--error={view.error}
        id="buffer-status"
        data-state={view.state}
        data-source={view.source}
        data-health={view.health}
        role="status"
        aria-label={view.state === null && app.recorderRestarts ? "fn8 starts the recorder again." : view.full + (sign?.suffix ?? "")}
        title={view.state === null && app.recorderRestarts ? "fn8 starts the recorder again." : view.full + (sign?.suffix ?? "")}
      >
        {#if view.state === null && app.recorderRestarts}
          <!-- The recorder restarts (the tray item Restart, an update): no Start (spec section 21.7 rule 8). -->
          <Mark kind="wait" /><span>Restarting</span>
        {:else if view.state === null}
          <Icon name="state-off" /><span>{view.text}</span>
          <button class="btn" type="button" onclick={start}>Start</button>
        {:else}
          {#if view.icon}<Icon name={view.icon} />{:else}<Mark kind="wait" />{/if}
          {#if view.desktopTag}<span class="kind-tag">Desktop</span>{/if}
          {#if game !== null && view.text.startsWith(game)}
            <span class="status-text" data-content><span class="status-game">{game}</span><span>{view.text.slice(game.length)}</span></span>
          {:else if view.data}<span data-content>{view.text}</span>{:else}<span>{view.text}</span>{/if}
          {#if sign?.detect === "lost"}<Mark kind="warning" />{/if}
          {#if sign}<span class="highlight-tag" data-detect={sign.detect}>{sign.detect === "watching" ? "Highlights" : "No detection"}</span>{/if}
        {/if}
      </div>
      <div class="inline-control buffer-mode" data-mode={view.mode}>
        <span>Buffer</span>
        <Segmented options={MODES} value={view.mode} aria="Buffer" disabled={view.mode === null} describedby="buffer-status" onchange={setMode} />
      </div>
    {:else}
      <div class="status"></div>
      <div class="inline-control buffer-mode">
        <span>Buffer</span>
        <Segmented options={MODES} value={null} aria="Buffer" disabled onchange={setMode} />
      </div>
    {/if}
  {/if}
</header>
