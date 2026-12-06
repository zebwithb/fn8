<script lang="ts">
  import { plainSize, sizeBadge } from "../format";
  import Icon from "./Icon.svelte";

  // The size of a clip against its limit: a mark and "18.4/20 MB". A clip with no limit
  // (`limit` null: Bitrate or Quality, design/v2/spec.md section 15.5 rule 5) has a frame with
  // the size and no mark. `estimate`: the size is an estimate ("~88.0 MB").
  let { bytes, limit, estimate = false, title }: { bytes: number; limit: number | null; estimate?: boolean; title?: string } = $props();
  const badge = $derived(limit === null ? null : sizeBadge(bytes, limit));
</script>

{#if badge === null}
  <span class="badge-size" {title}>
    <span class="badge-text" data-content><span class="visually-hidden">Size: </span>{plainSize(bytes, estimate)}</span>
  </span>
{:else}
  <span class="badge-size {badge.over ? 'badge-size--over' : 'badge-size--ok'}" {title}>
    <span class="badge-mark"><Icon name={badge.over ? "cross" : "check"} /></span>
    <span class="badge-text" data-content
      ><span class="visually-hidden">{badge.over ? "Over the limit: " : "Fits: "}</span>{badge.text}</span
    >
  </span>
{/if}
