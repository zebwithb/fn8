<script lang="ts">
  import { backend } from "../backend";
  import { duration, fileName, fileStem, timeOfDay } from "../format";
  import type { ClipMeta } from "../types";
  import SizeBadge from "./SizeBadge.svelte";

  let {
    clip,
    onchange,
    ondelete,
    onnotice,
  }: {
    clip: ClipMeta;
    /** The backend returned a new version of this clip. */
    onchange: (old: ClipMeta, updated: ClipMeta) => void;
    ondelete: (clip: ClipMeta) => void;
    onnotice: (text: string) => void;
  } = $props();

  let renaming = $state(false);
  let newName = $state("");
  const title = $derived(clip.title ?? fileName(clip.path));

  async function run(action: () => Promise<void>) {
    try {
      await action();
    } catch (err) {
      onnotice(String(err));
    }
  }

  const copy = () =>
    run(async () => {
      await backend.copyToClipboard(clip.path);
      onnotice(`Copied ${title}. Paste it in Discord with Ctrl+V.`);
    });

  const toggleFavorite = () => run(async () => onchange(clip, await backend.setFavorite(clip.path, !clip.favorite)));

  function startRename() {
    newName = fileStem(clip.path);
    renaming = true;
  }

  const rename = (event: SubmitEvent) => {
    event.preventDefault();
    return run(async () => {
      onchange(clip, await backend.renameClip(clip.path, newName));
      renaming = false;
    });
  };

  // Tauri: the OS drag starts in Rust, so the browser drag must not start.
  // Mock: the browser drag carries the path as text.
  function drag(event: DragEvent) {
    if (backend.isMock) {
      event.dataTransfer?.setData("text/plain", clip.path);
    } else {
      event.preventDefault();
    }
    run(() => backend.startDrag(clip.path));
  }
</script>

<article class="clip-card" draggable="true" ondragstart={drag} aria-label={title}>
  <a class="clip-open" href={`#/clip/${encodeURIComponent(clip.path)}`} draggable="false">
    <video class="clip-thumb" src={`${backend.mediaUrl(clip.path)}#t=1`} preload="metadata" muted tabindex="-1"></video>
    <h3 class="clip-title">{title}</h3>
  </a>
  <p class="clip-meta">
    <span class="clip-game">{clip.game}</span>,
    <span class="clip-length">{duration(clip.duration_ms)}</span>,
    <time datetime={new Date(clip.created_unix_ms).toISOString()}>{timeOfDay(clip.created_unix_ms)}</time>
  </p>
  <SizeBadge bytes={clip.bytes} limit={clip.limit_bytes} />
  {#if renaming}
    <form class="clip-rename" onsubmit={rename}>
      <label>File name <input type="text" bind:value={newName} required /></label>
      <button type="submit">Save name</button>
      <button type="button" onclick={() => (renaming = false)}>Cancel</button>
    </form>
  {/if}
  <div class="clip-actions">
    <button type="button" onclick={copy}>Copy</button>
    <button type="button" onclick={toggleFavorite} aria-pressed={clip.favorite}>
      {clip.favorite ? "Favorite" : "Mark favorite"}
    </button>
    <button type="button" onclick={startRename} disabled={renaming}>Rename</button>
    <button type="button" onclick={() => ondelete(clip)}>Delete</button>
  </div>
</article>
