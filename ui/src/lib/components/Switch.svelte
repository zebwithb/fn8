<script lang="ts">
  import { onMount, tick } from "svelte";

  import { syncIndicator } from "../motion";

  // A switch with 2 cells, Off and On. The cell of the current state is inverse.
  let {
    checked,
    aria,
    label = "",
    disabled = false,
    onchange,
  }: {
    checked: boolean;
    aria: string;
    label?: string;
    disabled?: boolean;
    onchange: (on: boolean) => void;
  } = $props();

  let cells = $state<HTMLElement | null>(null);
  let pill = $state<HTMLElement | null>(null);
  let mounted = false;
  let prevChecked: boolean | null = null;

  function place(animate: boolean) {
    const active = disabled ? null : (cells?.querySelector<HTMLElement>(checked ? ".switch-cell--on" : ".switch-cell--off") ?? null);
    syncIndicator(pill, active, animate);
  }

  $effect(() => {
    const current = checked;
    const isDisabled = disabled;
    const animate = mounted && !isDisabled && prevChecked !== null && prevChecked !== current;
    prevChecked = current;
    void tick().then(() => place(animate));
  });

  onMount(() => {
    mounted = true;
    place(false);
    if (!cells || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => place(false));
    ro.observe(cells);
    return () => ro.disconnect();
  });
</script>

<label class="switch">
  {#if label}<span>{label}</span>{/if}
  <input
    class="visually-hidden"
    type="checkbox"
    role="switch"
    aria-label={aria}
    {checked}
    onchange={(event) => onchange(event.currentTarget.checked)}
    {disabled}
  />
  <span class="switch-cells is-motion" aria-hidden="true" bind:this={cells}
    ><span class="motion-pill" aria-hidden="true" bind:this={pill}></span><span class="switch-cell switch-cell--off">Off</span><span class="switch-cell switch-cell--on">On</span></span
  >
</label>
