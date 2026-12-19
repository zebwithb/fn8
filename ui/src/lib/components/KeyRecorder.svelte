<script lang="ts">
  import type { Snippet } from "svelte";

  import { chordLabel, codeToVk, eventMods, heldModsLabel, isModifierCode, type KeyChord, mouseButtonToVk, reservedKeyName } from "../format";

  // The key recorder (WP-MD1): a keycap and `Change`. While it listens, the next key with its
  // modifiers (Ctrl, Alt, Shift, Win) or a mouse side button becomes the key, and the keycap
  // shows the modifiers that are held so far. Esc cancels. The save key, the long key, the
  // push-to-talk key (WP-MD5) and the later keys of fn8 (bookmark) use this one component.
  // `actions`: the buttons after `Change` (`Test`, `Off`). `name`: the key in the names of the
  // buttons that are not the first one of the page, for example "long key" gives
  // `Change long key`. `disabled`: the key has no effect now (push-to-talk while Microphone
  // is off): the keycap is dim and `Change` is off.
  let {
    vk,
    mods,
    listening = $bindable(false),
    busy = false,
    disabled = false,
    name,
    onpick,
    onreserved,
    actions,
  }: {
    vk: number;
    mods: number;
    listening?: boolean;
    /** A key test runs: the keycap shows the listening look and `Change` is off. */
    busy?: boolean;
    disabled?: boolean;
    name?: string;
    onpick: (chord: KeyChord) => void;
    /** A key that the UI needs (Esc, Enter, Space, Tab): its name. The recorder keeps listening. */
    onreserved?: (key: string) => void;
    actions?: Snippet;
  } = $props();

  /** The modifiers that are down while the recorder listens. */
  let held = $state(0);
  /** The side button that chose the key: its mouseup and auxclick must not go back in the history. */
  let swallowButton: number | null = null;

  const shown = $derived(listening && held !== 0 ? heldModsLabel(held) : vk === 0 ? "Off" : chordLabel(vk, mods));

  function pick(chord: KeyChord) {
    listening = false;
    held = 0;
    onpick(chord);
  }

  // A row that becomes disabled (Microphone off) stops listening: its key would have no effect.
  $effect(() => {
    if (disabled && listening) listening = false;
  });

  // `stopImmediatePropagation`: no other capture listener of the window (a second recorder, the keys of the screen) sees the press.
  function onKeyDown(event: KeyboardEvent) {
    event.preventDefault();
    event.stopImmediatePropagation();
    if (event.key === "Escape") {
      listening = false;
      held = 0;
      return;
    }
    if (isModifierCode(event.code)) {
      held = eventMods(event);
      return;
    }
    const reserved = reservedKeyName(event.code);
    if (reserved) {
      onreserved?.(reserved);
      return;
    }
    const key = codeToVk(event.code);
    if (key !== null) pick({ vk: key, mods: eventMods(event) });
  }

  function onKeyUp(event: KeyboardEvent) {
    if (isModifierCode(event.code)) held = eventMods(event);
  }

  function onMouseDown(event: MouseEvent) {
    const key = mouseButtonToVk(event.button);
    if (key === null) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    swallowButton = event.button;
    pick({ vk: key, mods: eventMods(event) });
  }

  // The `mouseup` and `auxclick` of the side button that chose the key: swallowed, so the window does not go back in the
  // history. The mark ends after the `auxclick`, after the `mouseup` (a timer of 0 lets its `auxclick` come first), and when
  // the window loses the focus (the release came elsewhere).
  function onMouseUp(event: MouseEvent) {
    if (event.button !== swallowButton) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (event.type === "auxclick") swallowButton = null;
    else setTimeout(() => (swallowButton = null), 0);
  }

  function onBlur() {
    swallowButton = null;
  }

  $effect(() => {
    if (!listening) return;
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("mousedown", onMouseDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("mousedown", onMouseDown, true);
      held = 0;
    };
  });

  $effect(() => {
    window.addEventListener("mouseup", onMouseUp, true);
    window.addEventListener("auxclick", onMouseUp, true);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("mouseup", onMouseUp, true);
      window.removeEventListener("auxclick", onMouseUp, true);
      window.removeEventListener("blur", onBlur);
    };
  });
</script>

<span class="keycap" class:keycap--listening={listening || busy} class:dim={(vk === 0 || disabled) && !listening} data-content>{shown}</span>
{#if listening}
  <button class="btn" type="button" aria-label={name ? `Cancel ${name}` : undefined} onclick={() => (listening = false)}>Cancel<span class="hint">Esc</span></button>
{:else}
  <button class="btn" type="button" aria-label={name ? `Change ${name}` : undefined} disabled={busy || disabled} onclick={() => (listening = true)}
    >Change</button
  >
{/if}
{@render actions?.()}
