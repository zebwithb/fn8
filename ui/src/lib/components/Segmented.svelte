<script lang="ts" generics="T extends string | number">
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

<div class="segmented" role="radiogroup" aria-label={aria} aria-describedby={describedby} aria-disabled={disabled || undefined} bind:this={group}>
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
