<script lang="ts">
  import { backend } from "../backend";

  // The picture of a card. With `thumb` (the cached JPEG of fn8-ui, WP-U14): an <img>, no
  // video player. Without it: the frame at 1 s of the video, which loads only when the card
  // scrolls into view, so a long library stays light.
  let { path, thumb }: { path: string; thumb?: string } = $props();

  let box = $state<HTMLElement | null>(null);
  let seen = $state(false);

  $effect(() => {
    if (thumb || seen || !box) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) seen = true;
      },
      { rootMargin: "200px" },
    );
    observer.observe(box);
    return () => observer.disconnect();
  });
</script>

<div class="thumb-picture" bind:this={box}>
  {#if thumb}
    <img src={backend.mediaUrl(thumb)} alt="" loading="lazy" decoding="async" draggable="false" />
  {:else if seen}
    <video src="{backend.mediaUrl(path)}#t=1" preload="metadata" muted tabindex="-1" aria-hidden="true"></video>
  {/if}
</div>
