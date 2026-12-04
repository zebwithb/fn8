<script lang="ts">
  import { onMount } from "svelte";

  import { backend } from "../backend";

  // The thumbnail of a clip: the frame at 1 s of its video. The video loads
  // only when the card scrolls into view, so a long library stays light.
  let { path }: { path: string } = $props();

  let box = $state<HTMLElement | null>(null);
  let seen = $state(false);

  onMount(() => {
    if (!box) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          seen = true;
          observer.disconnect();
        }
      },
      { rootMargin: "200px" },
    );
    observer.observe(box);
    return () => observer.disconnect();
  });
</script>

<div class="thumb-picture" bind:this={box}>
  {#if seen}
    <video src="{backend.mediaUrl(path)}#t=1" preload="metadata" muted tabindex="-1" aria-hidden="true"></video>
  {/if}
</div>
