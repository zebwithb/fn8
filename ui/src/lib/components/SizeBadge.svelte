<script lang="ts">
  import { sizeBadge } from "../format";
  import Icon from "./Icon.svelte";

  let { bytes, limit, title }: { bytes: number; limit: number; title?: string } = $props();
  const badge = $derived(sizeBadge(bytes, limit));
</script>

<span class="badge-size {badge.over ? 'badge-size--over' : 'badge-size--ok'}" {title}>
  <span class="badge-mark"><Icon name={badge.over ? "cross" : "check"} /></span>
  <span class="badge-text" data-content
    ><span class="visually-hidden">{badge.over ? "Over the limit: " : "Fits: "}</span>{badge.text}</span
  >
</span>
