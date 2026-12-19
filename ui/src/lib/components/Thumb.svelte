<script lang="ts">
  import type { Attachment } from "svelte/attachments";

  import { backend } from "../backend";
  import { releaseMedia } from "../card_preview";

  // The picture of a card. With `thumb` (the cached JPEG of fn8-ui, WP-U14): an <img>, no
  // video player. Without it, or when the picture does not load (a deleted file): the frame
  // at 1 s of the video, which loads only when the card scrolls into view, so a long library
  // stays light. `playing` (WP-MD3): a muted loop of the clip over the picture, made only while
  // it plays and freed after. `onbroken`: a video of the card does not play.
  // `version`: the file and its size; a new file at the same path gets a new preview element.
  let {
    path,
    version,
    thumb,
    playing = false,
    onbroken,
  }: { path: string; version?: string; thumb?: string; playing?: boolean; onbroken?: () => void } = $props();

  let box = $state<HTMLElement | null>(null);
  let seen = $state(false);
  /** The `thumb` that did not load. A new `thumb` gets its own try. */
  let broken = $state<string | null>(null);
  const picture = $derived(thumb !== undefined && thumb !== broken ? thumb : null);
  /** The preview shows its first frame: until then the picture stays visible. */
  let started = $state(false);

  /** Frees the source of the preview when it leaves the page. */
  const release: Attachment<HTMLVideoElement> = (video) => () => {
    started = false;
    releaseMedia(video);
  };

  $effect(() => {
    if (picture !== null || seen || !box) return;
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
  {#if picture !== null}
    <img src={backend.mediaUrl(picture)} alt="" loading="lazy" decoding="async" draggable="false" onerror={() => (broken = picture)} />
  {:else if seen}
    <video src="{backend.mediaUrl(path)}#t=1" preload="metadata" muted tabindex="-1" aria-hidden="true" onerror={() => onbroken?.()}></video>
  {/if}
  {#if playing}
    <!-- A new file (an export ends during the hover) gets a new element, so the old source is released. -->
    {#key version ?? path}
    <video
      class="thumb-preview"
      class:is-started={started}
      src={backend.mediaUrl(path)}
      autoplay
      muted
      loop
      playsinline
      disablepictureinpicture
      preload="auto"
      tabindex="-1"
      aria-hidden="true"
      onplaying={() => (started = true)}
      onerror={(event) => event.currentTarget.hasAttribute("src") && onbroken?.()}
      {@attach release}
    ></video>
    {/key}
  {/if}
</div>
