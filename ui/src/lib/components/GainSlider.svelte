<script lang="ts">
  import { GAIN_DB_MAX, GAIN_DB_MIN } from "../edits";
  import { gainText } from "../waveform";

  // The volume of a sound lane (design/v2/spec.md section 6.13 rule 3): -24 to
  // +12 dB in steps of 1 dB, a mark at 0 dB. A double-click sets 0 dB. Left and
  // Right change it by 1 dB, Home and End go to the ends.
  let {
    value,
    aria,
    disabled = false,
    onchange,
  }: { value: number; aria: string; disabled?: boolean; onchange: (value: number) => void } = $props();

  let track = $state<HTMLElement | null>(null);
  const range = GAIN_DB_MAX - GAIN_DB_MIN;
  const percent = (db: number) => `${((db - GAIN_DB_MIN) / range) * 100}%`;
  const set = (db: number) => onchange(Math.min(Math.max(Math.round(db), GAIN_DB_MIN), GAIN_DB_MAX));

  function fromPointer(event: PointerEvent) {
    if (!track) return;
    const box = track.getBoundingClientRect();
    set(GAIN_DB_MIN + Math.min(Math.max((event.clientX - box.left) / box.width, 0), 1) * range);
  }

  function onkeydown(event: KeyboardEvent) {
    const steps: Record<string, number> = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, PageUp: 6, PageDown: -6 };
    let next: number | null = null;
    if (event.key in steps) next = value + steps[event.key];
    if (event.key === "Home") next = GAIN_DB_MIN;
    if (event.key === "End") next = GAIN_DB_MAX;
    if (next === null || disabled) return;
    event.preventDefault();
    event.stopPropagation();
    set(next);
  }
</script>

<div
  class="slider slider--lane"
  role="slider"
  tabindex={disabled ? -1 : 0}
  aria-label={aria}
  aria-valuemin={GAIN_DB_MIN}
  aria-valuemax={GAIN_DB_MAX}
  aria-valuenow={value}
  aria-valuetext={gainText(value)}
  aria-disabled={disabled}
  bind:this={track}
  onpointerdown={(event) => {
    if (disabled || event.button !== 0) return;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    fromPointer(event);
  }}
  onpointermove={(event) => !disabled && event.buttons === 1 && fromPointer(event)}
  ondblclick={() => !disabled && set(0)}
  {onkeydown}
>
  <div class="slider-track"></div>
  <div class="slider-zero" style:left={percent(0)}></div>
  <div class="slider-fill" style:width={percent(value)}></div>
  <div class="slider-thumb" style:left={percent(value)}></div>
</div>
