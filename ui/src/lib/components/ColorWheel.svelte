<script lang="ts">
  import { onMount } from "svelte";

  import { shutter } from "../motion";
  import { CELLS, cellColor, cellOf, cellPath, cellText, moveCell, nearestCell, type WheelCell } from "../wheel";

  // The color wheel of a color control (design/v2/spec.md section 22.19, question 3): a popover
  // with the wheel, the preview square and the value. Only the cells of the wheel and the preview
  // show a hue (they are content of the video, as the fill of a swatch); the frame, the words and
  // the button are gray. A click on a cell or an arrow key sets the color at once. Esc, Enter and
  // `Done` close it, and a click outside too.

  let {
    name,
    value,
    onchange,
    onclose,
  }: {
    /** The name of the color control: `Color of Mira`, `Highlight`. */
    name: string;
    /** The color now, `#RRGGBB`. */
    value: string;
    onchange: (hex: string) => void;
    /** `refocus`: the focus goes back to the button `Wheel` (Esc, Enter, Done). */
    onclose: (refocus: boolean) => void;
  } = $props();

  let pop = $state<HTMLElement | null>(null);
  let face = $state<SVGSVGElement | null>(null);
  const current = $derived(cellOf(value));
  /** The cell of the arrow keys: the cell of the color, else the nearest cell. */
  const focus = $derived(current ?? nearestCell(value));
  const key = (cell: WheelCell) => `${cell.ring}:${cell.hue}`;

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Escape" || event.key === "Enter") {
      event.preventDefault();
      event.stopPropagation();
      onclose(true);
      return;
    }
    const next = moveCell(focus, event.key, event.shiftKey ? 3 : 1);
    if (event.key.startsWith("Arrow")) {
      event.preventDefault();
      event.stopPropagation();
    }
    if (next) onchange(cellColor(next));
  }

  onMount(() => {
    face?.focus();
    const outside = (event: PointerEvent) => {
      if (pop && !pop.contains(event.target as Node) && !(pop.parentElement?.contains(event.target as Node) ?? false)) onclose(false);
    };
    window.addEventListener("pointerdown", outside, true);
    return () => window.removeEventListener("pointerdown", outside, true);
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -- the keys of the popover: Esc closes it from each control -->
<div
  class="wheel-pop"
  role="dialog"
  aria-label="Wheel: {name}"
  tabindex="-1"
  bind:this={pop}
  onkeydown={(event) => event.key === "Escape" && onkeydown(event)}
  in:shutter={{ dir: "down" }}
  out:shutter={{ dir: "down", exit: true }}
>
  <svg
    class="wheel-face"
    viewBox="0 0 100 100"
    role="slider"
    tabindex="0"
    aria-label="Hue and lightness"
    aria-valuemin="0"
    aria-valuemax="345"
    aria-valuenow={focus.hue * 15}
    aria-valuetext={cellText(focus)}
    bind:this={face}
    {onkeydown}
  >
    {#each CELLS as cell (key(cell))}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -- the keys of the wheel are on the slider -->
      <path class="wheel-cell" d={cellPath(cell)} style:fill={cellColor(cell)} onclick={() => onchange(cellColor(cell))} />
    {/each}
    {#if current}
      <path class="wheel-now" d={cellPath(current)} />
    {/if}
  </svg>
  <div class="wheel-side">
    <span class="wheel-preview" role="img" aria-label="Preview" style:background-color={value}></span>
    <span class="wheel-value" data-content>{value}</span>
    {#if current}<span class="wheel-value" data-content>{cellText(current)}</span>{/if}
    <button class="btn" type="button" title="Close the wheel (Enter)" onclick={() => onclose(true)}>Done</button>
  </div>
</div>
