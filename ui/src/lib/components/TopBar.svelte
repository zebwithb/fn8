<script lang="ts">
  import { app, errorText, refreshStatus, showSnack } from "../app.svelte";
  import { backend } from "../backend";
  import { clipEncode } from "../budget";
  import { limitMb } from "../format";
  import type { IconName } from "../icons";
  import Icon from "./Icon.svelte";
  import Switch from "./Switch.svelte";

  // The top bar: fn8, the tabs, the recorder status and the Buffer switch
  // (design/v2/spec.md sections 3.2 and 3.3). The first run shows fn8 and Setup only.
  let { active }: { active: "library" | "settings" | "setup" } = $props();

  interface View {
    icon: IconName;
    text: string;
    full: string;
    error?: boolean;
    absent?: boolean;
  }

  const view = $derived.by((): View | null => {
    const status = app.status;
    if (status === undefined) return null;
    if (status === null) return { icon: "state-off", text: "Not running", full: "The recorder is not running", absent: true };
    switch (status.state) {
      case "off":
        return { icon: "state-off", text: "Off", full: "Off. Starts when a game has focus." };
      case "buffering": {
        // The size rule of the config (design/v2/spec.md section 15.5 rule 4): `100 MB`, `20 Mbps`, `Quality 80`.
        const size = app.config ? clipEncode(app.config).size : null;
        const rule =
          size?.kind === "bitrate"
            ? `${limitMb(size.bps)} Mbps`
            : size?.kind === "quality"
              ? `Quality ${size.quality}`
              : status.limit_bytes === 0
                ? "No limit"
                : `${limitMb(status.limit_bytes)} MB`;
        const parts = [...(status.game ? [status.game] : []), `${status.clip_seconds} s`, rule];
        return { icon: "state-buffering", text: parts.join(" · "), full: `Buffering: ${parts.join(", ")}` };
      }
      case "saving":
        return { icon: "state-saving", text: "Saving", full: "Saving clip" };
      case "error": {
        const text = status.error ?? "Error";
        return { icon: "state-error", text, full: `Error: ${text}`, error: true };
      }
    }
  });

  const bufferOn = $derived(app.status?.state === "buffering" || app.status?.state === "saving");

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
      <div class="status" class:status--error={view.error} role="status" aria-label={view.full} title={view.full}>
        <Icon name={view.icon} />
        {#if view.absent}
          <span>{view.text}</span>
          <button class="btn" type="button" onclick={start}>Start</button>
        {:else}
          <span data-content>{view.text}</span>
        {/if}
      </div>
    {:else}
      <div class="status"></div>
    {/if}
    <Switch label="Buffer" aria="Buffer" checked={bufferOn} disabled={!app.status} onchange={setBuffer} />
  {/if}
</header>
