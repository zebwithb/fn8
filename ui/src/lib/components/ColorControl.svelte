<script lang="ts">
  import { isHex } from "../subtitles";
  import ColorWheel from "./ColorWheel.svelte";

  // One color control of the subtitles (design/v2/spec.md sections 18.8, 22.9 and 22.19): the
  // swatches (a radio group), the button `Wheel` at the end of the swatches that opens the color
  // wheel, and the hex field below them. The swatches and the wheel are content of the video: a
  // hue shows only in their fill. The hex field takes each other color.

  let {
    name,
    hexName,
    palette,
    value,
    disabled = false,
    speakerColors = false,
    onchange,
  }: {
    /** The name of the radio group: `Color`, `Highlight`. */
    name: string;
    /** The name of the color in the popover and of the hex field: `Color of Mira`. */
    hexName: string;
    palette: { name: string; hex: string }[];
    value: string;
    disabled?: boolean;
    /** The 7 colors of the speakers (`data-speaker-colors`). */
    speakerColors?: boolean;
    /** A new color. `key`: changes with the same key in a short time make 1 step of `Undo` (the hex field, the wheel). */
    onchange: (hex: string, key?: string) => void;
  } = $props();

  let open = $state(false);
  let wheelButton = $state<HTMLButtonElement | null>(null);
  const upper = $derived(value.toUpperCase());

  /** The hex field: a valid value applies at once; another value shows the last color again when the field loses the focus. */
  function onHex(field: HTMLInputElement) {
    const typed = field.value.trim().toUpperCase();
    if (isHex(typed)) onchange(typed, `hex-${name}`);
  }
</script>

<div class="color-control">
  <div class="sub-colors" role="radiogroup" aria-label={name} aria-disabled={disabled || undefined} data-speaker-colors={speakerColors || undefined}>
    {#each palette as swatch (swatch.hex)}
      <button
        class="sub-swatch"
        type="button"
        role="radio"
        aria-checked={upper === swatch.hex}
        aria-label={swatch.name}
        title="{swatch.name} · {swatch.hex}"
        {disabled}
        onclick={() => onchange(swatch.hex)}><i style:background={swatch.hex}></i></button
      >
    {/each}
  </div>
  <span class="menu-anchor">
    <button
      class="btn wheel-btn"
      type="button"
      aria-haspopup="dialog"
      aria-expanded={open}
      title="Any color on a wheel"
      {disabled}
      bind:this={wheelButton}
      onclick={() => (open = !open)}>Wheel</button
    >
    {#if open}
      <ColorWheel
        name={hexName}
        value={upper}
        onchange={(hex) => onchange(hex, `wheel-${name}`)}
        onclose={(refocus) => {
          open = false;
          if (refocus) wheelButton?.focus();
        }}
      />
    {/if}
  </span>
  <input
    class="input sub-hex"
    type="text"
    {value}
    maxlength="7"
    aria-label="{name} as a hex value"
    {disabled}
    oninput={(event) => onHex(event.currentTarget)}
    onblur={(event) => (event.currentTarget.value = value)}
    onkeydown={(event) => event.stopPropagation()}
  />
</div>
