<script lang="ts">
  import { onMount } from "svelte";

  import { backend } from "../backend";
  import { limitMb } from "../format";
  import type { Status } from "../types";

  let status = $state<Status | null>(null);
  let message = $state("");

  const stateLabel: Record<Status["state"], string> = {
    off: "Off",
    buffering: "Buffering",
    saving: "Saving",
    error: "Error",
  };

  async function refresh() {
    try {
      status = await backend.status();
    } catch (err) {
      message = String(err);
    }
  }

  async function toggleBuffer() {
    if (!status) return;
    try {
      status = await backend.setBuffer(status.state === "off");
      message = "";
    } catch (err) {
      message = String(err);
    }
  }

  async function saveNow() {
    try {
      await backend.saveNow();
      message = "Save requested.";
    } catch (err) {
      message = String(err);
    }
  }

  // The status refreshes when the window gets focus. The UI does not poll.
  onMount(() => {
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  });
</script>

<section class="status-bar" aria-label="Recorder status">
  {#if status}
    <p class="status-line" data-state={status.state}>
      <strong>{stateLabel[status.state]}</strong>{#if status.game}: {status.game}{/if}, {status.clip_seconds} s,
      {limitMb(status.limit_bytes)} MB
      {#if status.encoder}<span class="status-encoder">({status.encoder})</span>{/if}
    </p>
    {#if status.error}<p class="status-error" role="alert">{status.error}</p>{/if}
    <button type="button" onclick={toggleBuffer}>{status.state === "off" ? "Buffer on" : "Buffer off"}</button>
    <button type="button" onclick={saveNow} disabled={status.state !== "buffering"}>Save clip</button>
  {:else}
    <p class="status-line">Connecting to the recorder.</p>
  {/if}
  {#if message}<p class="status-message" role="status">{message}</p>{/if}
</section>
