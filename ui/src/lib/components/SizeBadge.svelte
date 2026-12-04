<script lang="ts">
  import { sizeBadge } from "../format";

  let { bytes, limit }: { bytes: number; limit: number | null } = $props();
  const badge = $derived(sizeBadge(bytes, limit));
</script>

<span class="size-badge" class:size-over={badge.over} class:size-ok={!badge.over}>{badge.text}</span>
