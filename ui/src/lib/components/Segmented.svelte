<script lang="ts" generics="T extends string | number">
  import { onMount, tick } from "svelte";

  import { syncIndicator } from "../motion";

  // Segments: one value of a few. The active segment is inverse. Arrow keys move.
  // `value` `null`: no segment is active (the Buffer cells while no recorder runs).
  // `describedby`: the element whose text describes the group (the recorder status of the top bar).
  let {
    options,
    value,
    aria,
    disabled = false,
    describedby,
    onchange,
  }: {
    options: { value: T; label: string; title?: string }[];
    value: T | null;
    aria: string;
    disabled?: boolean;
    describedby?: string;
    onchange: (value: T) => void;
  } = $props();

  let group = $state<HTMLElement | null>(null);
  let pill = $state<HTMLElement | null>(null);
  let mounted = false;
  let prevValue: T | null = null;

  function place(animate: boolean) {
    const active = value === null || disabled ? null : (group?.querySelector<HTMLElement>('.segment[aria-checked="true"]') ?? null);
    syncIndicator(pill, active, animate);
  }

  $effect(() => {
    const current = value;
    const isDisabled = disabled;
    void options.length;
    const animate = mounted && !isDisabled && prevValue !== null && current !== null && prevValue !== current;
    prevValue = current;
    void tick().then(() => place(animate));
  });

  onMount(() => {
    mounted = true;
    place(false);
    if (!group || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => place(false));
    ro.observe(group);
    return () => ro.disconnect();
  });

  function onkeydown(event: KeyboardEvent) {
    const step = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : event.key === "ArrowLeft" || event.key === "ArrowUp" ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    const index = options.findIndex((option) => option.value === value);
    const next = options[(index + step + options.length) % options.length];
    onchange(next.value);
    requestAnimationFrame(() => group?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus());
  }
</script>

<div class="segmented is-motion" role="radiogroup" aria-label={aria} aria-describedby={describedby} aria-disabled={disabled || undefined} bind:this={group}>
  <span class="motion-pill" aria-hidden="true" bind:this={pill}></span>
  {#each options as option, index (option.value)}
    <button
      class="segment"
      type="button"
      role="radio"
      aria-checked={option.value === value}
      tabindex={option.value === value || (value === null && index === 0) ? 0 : -1}
      title={option.title}
      {disabled}
      onclick={() => onchange(option.value)}
      {onkeydown}>{option.label}</button
    >
  {/each}
</div>
