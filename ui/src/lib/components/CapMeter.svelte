<script lang="ts">
  import { capMeter, TIPS } from "../highlights";
  import type { HighlightsUsage } from "../types";
  import Help from "./Help.svelte";

  // The cap meter at the bottom of the sidebar of the list Highlights (design/v2/spec.md section
  // 20.5): the size of the list and the cap, as a figure and a bar. It has no state "full" of its
  // own: a full list is the normal state after some weeks.
  let { usage }: { usage: HighlightsUsage } = $props();

  const meter = $derived(capMeter(usage.used_bytes, usage.cap_bytes));
</script>

<div class="storage cap-meter">
  <span class="label">Cap<Help subject="Cap" text={TIPS.capMeter} up /></span>
  <span data-content>{meter.text}</span>
  <div class="progress" role="progressbar" aria-label="Highlights" aria-valuenow={Math.round(meter.percent)} aria-valuemin="0" aria-valuemax="100">
    <div class="progress-fill" style:--progress={meter.percent / 100}></div>
  </div>
</div>
