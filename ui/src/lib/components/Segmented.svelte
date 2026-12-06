<script lang="ts" generics="T extends string | number">
  // Segments: one value of a few. The active segment is inverse. Arrow keys move.
  let {
    options,
    value,
    aria,
    disabled = false,
    onchange,
  }: { options: { value: T; label: string }[]; value: T; aria: string; disabled?: boolean; onchange: (value: T) => void } = $props();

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

<div class="segmented" role="radiogroup" aria-label={aria} aria-disabled={disabled || undefined} bind:this={group}>
  {#each options as option (option.value)}
    <button
      class="segment"
      type="button"
      role="radio"
      aria-checked={option.value === value}
      tabindex={option.value === value ? 0 : -1}
      {disabled}
      onclick={() => onchange(option.value)}
      {onkeydown}>{option.label}</button
    >
  {/each}
</div>
