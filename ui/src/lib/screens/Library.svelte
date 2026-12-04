<script lang="ts">
  import { onMount } from "svelte";

  import { backend } from "../backend";
  import ClipCard from "../components/ClipCard.svelte";
  import { dayKey, fileName, gb } from "../format";
  import type { ClipFilter, ClipMeta, StorageUsage } from "../types";

  let clips = $state<ClipMeta[]>([]);
  let games = $state<string[]>([]);
  let usage = $state<StorageUsage | null>(null);
  let filter = $state<ClipFilter>({ game: null, favorites_only: false, query: null });
  let notice = $state("");
  let lastDeleted = $state<ClipMeta | null>(null);
  let loaded = $state(false);

  /** Clips grouped by local day, newest day first. The list is already newest first. */
  const days = $derived.by(() => {
    const groups = new Map<string, ClipMeta[]>();
    for (const clip of clips) {
      const key = dayKey(clip.created_unix_ms);
      groups.set(key, [...(groups.get(key) ?? []), clip]);
    }
    return [...groups];
  });

  async function load() {
    try {
      const [filtered, all, storage] = await Promise.all([
        backend.listClips($state.snapshot(filter)),
        backend.listClips({ game: null, favorites_only: false, query: null }),
        backend.storageUsage(),
      ]);
      clips = filtered;
      games = [...new Set(all.map((c) => c.game))].sort((a, b) => a.localeCompare(b));
      usage = storage;
    } catch (err) {
      notice = String(err);
    }
    loaded = true;
  }

  function onchange(old: ClipMeta, updated: ClipMeta) {
    clips = clips.map((c) => (c.path === old.path ? updated : c));
  }

  async function ondelete(clip: ClipMeta) {
    try {
      await backend.deleteClip(clip.path);
      lastDeleted = clip;
      notice = `Moved ${clip.title ?? fileName(clip.path)} to the Recycle Bin.`;
      await load();
    } catch (err) {
      notice = String(err);
    }
  }

  async function undo() {
    if (!lastDeleted) return;
    try {
      await backend.undoDelete(lastDeleted.path);
      notice = "Clip restored.";
      lastDeleted = null;
      await load();
    } catch (err) {
      notice = String(err);
    }
  }

  function onnotice(text: string) {
    notice = text;
    lastDeleted = null;
  }

  async function openFolder() {
    if (!usage) return;
    try {
      await backend.openFolder(usage.clip_folder);
    } catch (err) {
      notice = String(err);
    }
  }

  onMount(load);
</script>

<section class="library" aria-labelledby="library-heading">
  <h1 id="library-heading">Library</h1>

  {#if usage}
    <div class="storage">
      {#if usage.cap_bytes !== null}
        <label>
          Storage: {gb(usage.used_bytes)} of {gb(usage.cap_bytes)} GB, {usage.clip_count} clips
          <meter min="0" max={usage.cap_bytes} value={usage.used_bytes}></meter>
        </label>
      {:else}
        <p>Storage: {gb(usage.used_bytes)} GB, {usage.clip_count} clips, no cap</p>
      {/if}
      <button type="button" onclick={openFolder}>Open clip folder</button>
    </div>
  {/if}

  <form class="library-filter" role="search" onsubmit={(e) => (e.preventDefault(), load())}>
    <label>
      Game
      <select bind:value={filter.game} onchange={load}>
        <option value={null}>All games</option>
        {#each games as game (game)}
          <option value={game}>{game}</option>
        {/each}
      </select>
    </label>
    <label><input type="checkbox" bind:checked={filter.favorites_only} onchange={load} /> Favorites only</label>
    <label>Search <input type="search" bind:value={filter.query} oninput={load} /></label>
  </form>

  {#if notice}
    <p class="notice" role="status">
      {notice}
      {#if lastDeleted}<button type="button" onclick={undo}>Undo</button>{/if}
    </p>
  {/if}

  {#if loaded && clips.length === 0}
    <p class="empty">No clips match. Press the save key in a game to save a clip.</p>
  {/if}

  {#each days as [day, dayClips] (day)}
    <section class="library-day" aria-labelledby={`day-${day}`}>
      <h2 id={`day-${day}`}><time datetime={day}>{day}</time></h2>
      <ul class="clip-grid">
        {#each dayClips as clip (clip.path)}
          <li><ClipCard {clip} {onchange} {ondelete} {onnotice} /></li>
        {/each}
      </ul>
    </section>
  {/each}
</section>
