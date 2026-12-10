<script lang="ts">
  import { onMount } from "svelte";

  import { app, errorText, showSnack } from "../app.svelte";
  import { backend } from "../backend";
  import Help from "../components/Help.svelte";
  import Icon from "../components/Icon.svelte";
  import InfoBar from "../components/InfoBar.svelte";
  import Mark from "../components/Mark.svelte";
  import Menu from "../components/Menu.svelte";
  import Switch from "../components/Switch.svelte";
  import { dateText, dayLabel } from "../format";
  import { downloadPercent, FAILED_TIPS } from "../subtitles";
  import type { VoiceInfo } from "../types";

  // Settings > Subtitles below the row `Model` (design/v2/spec.md section 22.10): the row
  // `Voice model`, the switch `Remember voices`, and the list `Voices` with a cross for each
  // voice and `Remove all` in its `More` menu. A remove has `Undo` for 8 s. The voice prints
  // stay on this PC: the list shows no print and no sound.

  let { remember, onremember }: { remember: boolean; onremember: (on: boolean) => void } = $props();

  let voices = $state.raw<VoiceInfo[]>([]);
  let moreOpen = $state(false);
  let moreButton = $state<HTMLButtonElement | null>(null);
  let list = $state<HTMLElement | null>(null);
  /** The row of the list with the keyboard focus (1 Tab stop, Up and Down). */
  let active = $state(0);
  const model = $derived(app.voiceModel);
  const tenthMb = (bytes: number) => (bytes / 1_000_000).toFixed(1);

  async function read() {
    try {
      voices = await backend.listVoices();
      active = Math.min(active, Math.max(voices.length - 1, 0));
    } catch (err) {
      console.warn(errorText(err));
    }
  }

  /** `Download`, `Retry`, `Cancel` and `Remove` of the row `Voice model`. */
  async function modelAction(run: () => Promise<unknown>) {
    try {
      await run();
    } catch (err) {
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  /** The cross of a voice: the snackbar `Voice removed` with the name and `Undo` for 8 s (spec section 22.13). */
  async function remove(voice: VoiceInfo) {
    try {
      await backend.removeVoice(voice.id);
      await read();
      showSnack({ icon: null, text: "Voice removed", detail: voice.name, undo: true, action: { label: "Undo", hint: "Ctrl+Z", run: () => void undo() } });
    } catch (err) {
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  /** `Remove all`: each voice, also the voice of the owner. The snackbar `Voices removed` has the count and `Undo` for 8 s. */
  async function removeAll() {
    try {
      const count = await backend.removeAllVoices();
      await read();
      showSnack({ icon: null, text: "Voices removed", detail: String(count), undo: true, action: { label: "Undo", hint: "Ctrl+Z", run: () => void undo() } });
    } catch (err) {
      console.warn(errorText(err));
      showSnack({ icon: "cross", text: "Failed" });
    }
  }

  async function undo() {
    try {
      await backend.undoRemoveVoices();
      await read();
    } catch (err) {
      console.warn(errorText(err));
    }
  }

  /** The list is 1 Tab stop: Up and Down move, Del removes the voice of the row (spec section 22.10 rule 6). */
  function onListKey(event: KeyboardEvent) {
    const voice = voices[active];
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      active = Math.min(Math.max(active + (event.key === "ArrowDown" ? 1 : -1), 0), voices.length - 1);
      list?.querySelectorAll<HTMLElement>(".voice")[active]?.focus();
    } else if (event.key === "Delete" && voice) void remove(voice);
    else return;
    event.preventDefault();
    event.stopPropagation();
  }

  onMount(() => {
    void read();
  });
</script>

{#if model}
  <div class="setting" data-voice-model={model.state === "failed" ? "none" : model.state}>
    <div class="setting-name">
      <span>Voice model</span><Help
        subject="Voice model"
        text={model.state === "ready"
          ? "The voice model runs on this PC, and Remove gives the disk space back."
          : `The voice model is a file of ${tenthMb(model.state === "downloading" ? model.total_bytes : model.download_bytes)} MB that finds who speaks, and fn8 downloads it after a click.`}
      />
    </div>
    <div class="setting-control">
      {#if model.state === "downloading"}
        {@const percent = downloadPercent(model)}
        <div class="progress model-progress" role="progressbar" aria-label="Download progress" aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100">
          <div class="progress-fill" style:--progress={percent / 100}></div>
        </div>
        <span data-content>{tenthMb(model.done_bytes)}/{tenthMb(model.total_bytes)} MB</span>
        <button class="btn" type="button" onclick={() => modelAction(() => backend.cancelVoiceModelDownload())}>Cancel</button>
      {:else if model.state === "ready"}
        <Mark kind="ok" /><span data-content>{tenthMb(model.disk_bytes)} MB</span>
        <button class="btn" type="button" onclick={() => modelAction(async () => (app.voiceModel = await backend.removeVoiceModel()))}>Remove</button>
      {:else}
        <span data-content>{tenthMb(model.download_bytes)} MB</span>
        <button class="btn" type="button" onclick={() => modelAction(() => backend.downloadVoiceModel())}>Download</button>
      {/if}
    </div>
  </div>
  {#if model.state === "failed"}
    <InfoBar kind="error" title="Download failed" tip={FAILED_TIPS[model.reason]}>
      {#snippet actions()}<button class="btn" type="button" onclick={() => modelAction(() => backend.downloadVoiceModel())}>Retry</button>{/snippet}
    </InfoBar>
  {/if}
{/if}
<div class="setting" data-remember-voices>
  <div class="setting-name">
    <span>Remember voices</span><Help subject="Remember voices" text="fn8 keeps a voice print for each speaker with a name on this PC, and no voice leaves it." />
  </div>
  <div class="setting-control"><Switch aria="Remember voices" checked={remember} onchange={onremember} /></div>
</div>
<div class="voice-head" data-voices={voices.length}>
  <div class="setting-name">
    <span>Voices</span><Help subject="Voices" text="A voice gives a speaker its name in the next clip, and Remove deletes its voice print." />
    <span class="game-count" data-content>{voices.length}</span>
  </div>
  <div class="voice-head-end menu-anchor">
    {#if voices.length > 0}
      <button class="icon-btn" type="button" aria-label="More" title="More" aria-haspopup="menu" aria-expanded={moreOpen} bind:this={moreButton} onclick={() => (moreOpen = !moreOpen)}
        ><Icon name="more" /></button
      >
      {#if moreOpen}
        <Menu
          aria="Voices"
          end
          items={[{ label: "Remove all", run: () => void removeAll() }]}
          onclose={(chosen) => {
            moreOpen = false;
            if (!chosen) moreButton?.focus();
          }}
        />
      {/if}
    {/if}
  </div>
</div>
{#if voices.length > 0}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul class="voice-list" aria-label="Voices" bind:this={list} onkeydown={onListKey}>
    {#each voices as voice, index (voice.id)}
      {@const count = `${voice.clips} ${voice.clips === 1 ? "clip" : "clips"}`}
      {@const day = dayLabel(voice.last_unix_ms) === "Today" ? "Today" : dateText(voice.last_unix_ms)}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <li class="voice" aria-label="{voice.name}, {count}" tabindex={index === active ? 0 : -1} onfocus={() => (active = index)}>
        <Icon name="voice" />
        <span class="voice-name" data-content>{voice.name}</span>
        <span class="voice-data" data-content>{count} · {day}</span>
        <button class="icon-btn icon-btn--quiet voice-remove" type="button" aria-label="Remove {voice.name}" title="Remove {voice.name}" tabindex="-1" onclick={() => void remove(voice)}
          ><Icon name="cross" /></button
        >
      </li>
    {/each}
  </ul>
{:else}
  <p class="voice-empty">No voices</p>
{/if}
