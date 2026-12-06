<script lang="ts">
  // A slider from `min` (0 by default) to 100. Pointer drag, arrow keys (1), Page keys (10), Home and End.
  let {
    value,
    aria,
    small = false,
    min = 0,
    onchange,
  }: { value: number; aria: string; small?: boolean; min?: number; onchange: (value: number) => void } = $props();

  let track = $state<HTMLElement | null>(null);

  function fromPointer(event: PointerEvent) {
    if (!track) return;
    const box = track.getBoundingClientRect();
    onchange(Math.max(Math.round(Math.min(Math.max((event.clientX - box.left) / box.width, 0), 1) * 100), min));
  }

  function onpointerdown(event: PointerEvent) {
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    fromPointer(event);
  }

  function onkeydown(event: KeyboardEvent) {
    const steps: Record<string, number> = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, PageUp: 10, PageDown: -10 };
    let next: number | null = null;
    if (event.key in steps) next = value + steps[event.key];
    if (event.key === "Home") next = min;
    if (event.key === "End") next = 100;
    if (next === null) return;
    event.preventDefault();
    event.stopPropagation();
    onchange(Math.min(Math.max(next, min), 100));
  }
</script>

<div
  class="slider"
  class:slider--small={small}
  role="slider"
  tabindex="0"
  aria-label={aria}
  aria-valuenow={value}
  aria-valuemin={min}
  aria-valuemax="100"
  bind:this={track}
  {onpointerdown}
  onpointermove={(event) => event.buttons === 1 && fromPointer(event)}
  {onkeydown}
>
  <div class="slider-track"></div>
  <div class="slider-fill" style:width="{value}%"></div>
  <div class="slider-thumb" style:left="{value}%"></div>
</div>
