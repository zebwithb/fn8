<script lang="ts">
  import { plainSize, sizeBadge } from "../format";
  import Icon from "./Icon.svelte";

  // The size of a clip against its limit: a mark and "18.4/20 MB". A clip with no limit
  // (`limit` null: Bitrate or Quality, design/v2/spec.md section 15.5 rule 5) has a frame with
  // the size and no mark. `estimate`: the size is an estimate ("~88.0 MB"). `edited`: the file
  // is the edited version of a clip (spec section 16.5), so the badge starts with the pencil.
  let {
    bytes,
    limit,
    estimate = false,
    edited = false,
    title,
  }: { bytes: number; limit: number | null; estimate?: boolean; edited?: boolean; title?: string } = $props();
  const badge = $derived(limit === null ? null : sizeBadge(bytes, limit));
</script>

{#if badge === null}
  <span class="badge-size" {title}>
    {#if edited}<span class="badge-edit"><Icon name="edit" /></span>{/if}
    <span class="badge-text" data-content><span class="visually-hidden">{edited ? "Edited, size: " : "Size: "}</span>{plainSize(bytes, estimate)}</span>
  </span>
{:else}
  {@const spoken = badge.over ? "over the limit: " : "fits: "}
  <span class="badge-size {badge.over ? 'badge-size--over' : 'badge-size--ok'}" {title}>
    {#if edited}<span class="badge-edit"><Icon name="edit" /></span>{/if}
    <span class="badge-mark"><Icon name={badge.over ? "cross" : "check"} /></span>
    <span class="badge-text" data-content
      ><span class="visually-hidden">{edited ? `Edited, ${spoken}` : spoken.charAt(0).toUpperCase() + spoken.slice(1)}</span>{badge.text}</span
    >
  </span>
{/if}
