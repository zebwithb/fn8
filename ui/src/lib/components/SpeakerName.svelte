<script lang="ts">
  import { tick } from "svelte";

  import { MAX_SPEAKER_NAME } from "../speakers";
  import type { VoiceInfo } from "../types";
  import Icon from "./Icon.svelte";

  // The name of a speaker (design/v2/spec.md section 22.6), in its lane and in the panel. A click
  // selects the speaker; a double-click or Enter starts the typing: a field with a dashed frame.
  // While the user types, a list below the field has each voice that fn8 remembers whose name
  // starts with the typed letters; Down, then Enter takes one. Enter ends the typing, Esc keeps
  // the old name, a click outside ends it. An empty name gives `Speaker` and the number again.

  let {
    number,
    label,
    typing,
    voices,
    refused = [],
    onselect,
    onstart,
    onend,
    ontake,
  }: {
    number: number;
    /** The name that shows (`Speaker 4` for a speaker with no name). */
    label: string;
    /** The user types the name here. */
    typing: boolean;
    /** The voices that fn8 remembers, for the list below the field. */
    voices: VoiceInfo[];
    /** The voices that this speaker is not (`Not Mira`): the list leaves them out. */
    refused?: string[];
    onselect: () => void;
    onstart: () => void;
    /** The end of the typing: the new name, or `null` for Esc. */
    onend: (name: string | null) => void;
    /** A voice of the list. */
    ontake: (voice: string) => void;
  } = $props();

  let field = $state<HTMLInputElement | null>(null);
  let text = $state("");
  /** The voice of the list with the keyboard focus, or -1 (the field). */
  let active = $state(-1);
  let ended = false;
  const matches = $derived(
    text.trim() === "" ? [] : voices.filter((v) => !v.own && !refused.includes(v.id) && v.name.toLowerCase().startsWith(text.trim().toLowerCase()) && v.name !== label).slice(0, 5),
  );

  $effect(() => {
    if (!typing) return;
    ended = false;
    text = label.startsWith("Speaker ") ? "" : label;
    active = -1;
    void tick().then(() => {
      field?.focus();
      field?.select();
    });
  });

  function end(name: string | null) {
    if (ended) return;
    ended = true;
    onend(name);
  }

  function onkeydown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === "ArrowDown" && matches.length > 0) {
      event.preventDefault();
      active = Math.min(active + 1, matches.length - 1);
    } else if (event.key === "ArrowUp" && active >= 0) {
      event.preventDefault();
      active -= 1;
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (active >= 0 && matches[active]) {
        ended = true;
        ontake(matches[active].id);
      } else end(text);
    } else if (event.key === "Escape") {
      event.preventDefault();
      end(null);
    }
  }
</script>

{#if typing}
  <span class="menu-anchor spk-rename-anchor">
    <input
      class="spk-rename"
      type="text"
      aria-label="Name of speaker {number}"
      maxlength={MAX_SPEAKER_NAME}
      bind:value={text}
      bind:this={field}
      oninput={() => (active = -1)}
      {onkeydown}
      onblur={() => end(text)}
    />
    {#if matches.length > 0 && field}
      <!-- Fixed below the field: the list stays outside the head of the lane, which keeps its width. -->
      {@const box = field.getBoundingClientRect()}
      <div class="menu spk-voices" role="menu" aria-label="Voices" style:top="{box.bottom + 4}px" style:left="{box.left}px">
        {#each matches as voice, index (voice.id)}
          <div
            class="menu-item"
            class:is-active={index === active}
            role="menuitem"
            tabindex="-1"
            title="This speaker is {voice.name}"
            onpointerdown={(event) => {
              event.preventDefault();
              ended = true;
              ontake(voice.id);
            }}
            onkeydown={() => {}}
          >
            <span class="spk-item"><Icon name="voice" /><span data-content>{voice.name}</span></span>
          </div>
        {/each}
      </div>
    {/if}
  </span>
{:else}
  <button
    class="spk-name"
    type="button"
    title="{label}: Enter or a double-click changes the name"
    data-content
    onclick={onselect}
    ondblclick={onstart}
    onkeydown={(event) => {
      if (event.key !== "Enter") return;
      event.preventDefault();
      event.stopPropagation();
      onstart();
    }}>{label}</button
  >
{/if}
