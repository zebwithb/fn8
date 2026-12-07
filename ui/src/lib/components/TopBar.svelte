<script lang="ts">
  import { app, errorText, refreshStatus, showSnack } from "../app.svelte";
  import { backend } from "../backend";
  import { bufferView } from "../buffer";
  import { statusSign } from "../highlights";
  import Icon from "./Icon.svelte";
  import Mark from "./Mark.svelte";
  import Switch from "./Switch.svelte";

  // The top bar: fn8, the tabs, the recorder status and the Buffer switch
  // (design/v2/spec.md sections 3.2, 3.3 and 17.4). The first run shows fn8 and Setup only.
  // The status and the switch follow the Status of the recorder: a change between the desktop
  // and a game changes only the status text, with no other sign (spec section 17.6).
  let { active }: { active: "library" | "settings" | "setup" } = $props();

  const view = $derived(app.status === undefined ? null : bufferView(app.status, app.config ?? null));
  /** The tag of the highlights at the end of the status while a game records (design/v2/spec.md section 20.6). */
  const sign = $derived(statusSign(app.status));
  /** The name of the game that records: it gets "…" in a narrow top bar, the tag never does. */
  const game = $derived(view?.source === "game" && view.state === "buffering" ? (app.status?.game ?? null) : null);

  async function setBuffer(on: boolean) {
    try {
      app.status = await backend.setBuffer(on);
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
        role="status"
        aria-label={view.full + (sign?.suffix ?? "")}
        title={view.full + (sign?.suffix ?? "")}
      >
        <Icon name={view.icon} />
        {#if view.state === null}
          <span>{view.text}</span>
          <button class="btn" type="button" onclick={start}>Start</button>
        {:else}
          {#if view.desktopTag}<span class="kind-tag">Desktop</span>{/if}
          {#if game !== null && view.text.startsWith(game)}
            <span class="status-text" data-content><span class="status-game">{game}</span><span>{view.text.slice(game.length)}</span></span>
          {:else if view.data}<span data-content>{view.text}</span>{:else}<span>{view.text}</span>{/if}
          {#if sign?.detect === "lost"}<Mark kind="warning" />{/if}
          {#if sign}<span class="highlight-tag" data-detect={sign.detect}>{sign.detect === "watching" ? "Highlights" : "No detection"}</span>{/if}
        {/if}
      </div>
      <Switch
        label="Buffer"
        aria="Buffer"
        checked={view.checked}
        disabled={view.disabled}
        rest={view.state === null ? undefined : view.rest}
        title={view.title}
        describedby="buffer-status"
        onchange={setBuffer}
      />
    {:else}
      <div class="status"></div>
      <Switch label="Buffer" aria="Buffer" checked={false} disabled onchange={setBuffer} />
    {/if}
  {/if}
</header>
