<script lang="ts">
  import { onMount, tick } from "svelte";
  import { SvelteMap, SvelteSet } from "svelte/reactivity";

  import { app, claimJob, CONFIRM_MS, doneSnack, errorText, markReverted, runPcCheck, showSnack } from "../app.svelte";
  import { modeOf, noVideoView } from "../buffer";
  import { backend } from "../backend";
  import ClipCard from "../components/ClipCard.svelte";
  import Help from "../components/Help.svelte";
  import Icon from "../components/Icon.svelte";
  import InfoBar from "../components/InfoBar.svelte";
  import KeysList from "../components/KeysList.svelte";
  import Mark from "../components/Mark.svelte";
  import type { MenuItem } from "../components/Menu.svelte";
  import Select from "../components/Select.svelte";
  import StatusBar from "../components/StatusBar.svelte";
  import UpdateBar from "../components/UpdateBar.svelte";
  import { newEdits, validateEdits } from "../edits";
  import { followExport, originalOf } from "../exports";
  import { dayKey, dayLabel, limitMb, mb, storageText, timeOfDay, vkLabel } from "../format";
  import type { BufferMode, ClipEdits, ClipFilter, ClipMeta, ClipSort, StorageUsage } from "../types";
  import { fitTarget } from "../versions";

  /** `Retry` of an error bar: asks for the mode that the user selected again (`On` after an `Off`), which restarts the buffer. */
  function retry(mode: BufferMode) {
    backend.setBufferMode(mode === "off" ? "on" : mode).then(
      (status) => (app.status = status),
      () => {},
    );
  }

  // The library (design/v2/spec.md section 5): the game list, the storage,
  // the toolbar or the selection toolbar, info bars and the clip grid.

  /** The grid changes this long after the last key in the search field. */
  const SEARCH_DELAY_MS = 150;
  const KEYS: [string, string][] = [
    ["Enter", "Edit"],
    ["Space", "Select"],
    ["Ctrl+C", "Copy"],
    ["F", "Favorite"],
    ["F2", "Rename"],
    ["Del", "Delete"],
    ["Ctrl+Z", "Undo"],
    ["Ctrl+A", "Select all"],
    ["/", "Search"],
    ["Q", "Queue"],
    ["Ctrl+,", "Settings"],
  ];
  const SORTS: { value: ClipSort; label: string }[] = [
    { value: "newest", label: "Newest" },
    { value: "oldest", label: "Oldest" },
    { value: "largest", label: "Largest" },
    { value: "smallest", label: "Smallest" },
  ];
  const TIP_CAP = "Over the cap, fn8 moves the oldest clips to the Recycle Bin, but favorites stay.";
  const TIP_NO_CAP = "No storage cap is set, so fn8 never deletes clips.";

  let all = $state<ClipMeta[]>([]);
  let clips = $state<ClipMeta[]>([]);
  let loaded = $state(false);
  let storage = $state<StorageUsage | null>(null);
  let game = $state<string | null>(null);
  let favoritesOnly = $state(false);
  let searchText = $state("");
  let query = $state("");
  let sort = $state<ClipSort>("newest");

  const selected = new SvelteSet<string>();
  let anchor: string | null = null;
  let focusPath = $state<string | null>(null);
  let menuPath = $state<string | null>(null);
  let renamingPath = $state<string | null>(null);
  let copiedPath = $state<string | null>(null);
  const newPaths = new SvelteSet<string>();
  /** The export job of each card with a Fit (`-1` while the queue takes it), for its foot and its Cancel. */
  const fitJobs = new SvelteMap<string, number>();
  let lastDeleted: ClipMeta[] = [];

  let saveError = $state<string | null>(null);
  let overNotice = $state<ClipMeta | null>(null);
  let fitError = $state<ClipMeta | null>(null);
  let showDetails = $state(false);

  let search = $state<HTMLInputElement | null>(null);
  let scroller = $state<HTMLElement | null>(null);
  let gameList = $state<HTMLElement | null>(null);

  /** A clip with a limit that it is over. A clip with no limit (Bitrate or Quality) is never over. */
  const isOver = (clip: ClipMeta) => clip.limit_bytes !== null && clip.bytes > clip.limit_bytes;
  const games = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const clip of all) counts.set(clip.game, (counts.get(clip.game) ?? 0) + 1);
    return [...counts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  });
  const favoriteCount = $derived(all.filter((clip) => clip.favorite && (game === null || clip.game === game)).length);
  const grouped = $derived(sort === "newest" || sort === "oldest");
  const groups = $derived.by(() => {
    if (!grouped) return [{ key: "all", label: "", clips }];
    const result: { key: string; label: string; clips: ClipMeta[] }[] = [];
    for (const clip of clips) {
      const key = dayKey(clip.created_unix_ms);
      const last = result[result.length - 1];
      if (last?.key === key) last.clips.push(clip);
      else result.push({ key, label: dayLabel(clip.created_unix_ms), clips: [clip] });
    }
    return result;
  });
  const selection = $derived(clips.filter((clip) => selected.has(clip.path)));
  const selectionOver = $derived(selection.filter(isOver));
  const key = $derived(vkLabel(app.config?.hotkey.save_vk ?? 0x77));

  function filter(): ClipFilter {
    return { game, favorites_only: favoritesOnly, query: query.trim() || null, sort };
  }

  async function refresh() {
    try {
      const [found, everything, usage] = await Promise.all([
        backend.listClips(filter()),
        backend.listClips({ game: null, favorites_only: false, query: null, sort: "newest" }),
        backend.storageUsage(),
      ]);
      clips = found;
      all = everything;
      storage = usage;
      loaded = true;
      for (const path of [...selected]) if (!found.some((clip) => clip.path === path)) selected.delete(path);
      if (focusPath === null || !found.some((clip) => clip.path === focusPath)) focusPath = found[0]?.path ?? null;
    } catch (err) {
      showSnack({ icon: "cross", text: "Failed" });
      console.warn(errorText(err));
    }
  }

  // The grid follows the filter. The search text applies 150 ms after the last key.
  $effect(() => {
    void [game, favoritesOnly, query, sort];
    void refresh();
  });
  $effect(() => {
    const text = searchText;
    const timer = setTimeout(() => (query = text), SEARCH_DELAY_MS);
    return () => clearTimeout(timer);
  });

  function flash(set: SvelteSet<string>, path: string) {
    set.add(path);
    setTimeout(() => set.delete(path), CONFIRM_MS);
  }

  /** The stored edits of `clip` that fit its original, else no edits: the edits of a Save or a Save as new from a card. */
  async function storedEdits(clip: ClipMeta): Promise<ClipEdits> {
    const durationMs = originalOf(clip).duration_ms;
    const stored = await backend.getClipEdits(clip.path);
    return stored !== null && validateEdits(stored, durationMs) === null ? stored : newEdits(durationMs);
  }

  /** The foot of a card with a Fit: `queued`, or the part of the export that is done. */
  function fitOf(clip: ClipMeta): { queued: boolean; part: number } | null {
    const id = fitJobs.get(clip.path);
    if (id === undefined) return null;
    const state = app.jobs.find((job) => job.id === id)?.state;
    if (state?.kind === "queued") return { queued: true, part: 0 };
    if (state?.kind === "running" && state.total_ms > 0) return { queued: false, part: state.done_ms / state.total_ms };
    return { queued: false, part: 0 };
  }

  function edit(clip: ClipMeta) {
    location.hash = `#/editor/${encodeURIComponent(clip.path)}`;
  }

  async function copy(paths: string[]) {
    if (paths.length === 0) return;
    try {
      await backend.copyToClipboard(paths);
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
      return;
    }
    const one = paths.length === 1 ? clips.find((clip) => clip.path === paths[0]) : undefined;
    if (one && isOver(one)) {
      showSnack({ icon: "cross", text: `Over ${limitMb(one.limit_bytes ?? 0)} MB`, action: { label: "Fit", primary: true, run: () => fit([one]) } });
    } else {
      showSnack({ icon: "check", text: "Copied", keys: ["Ctrl", "V"] });
    }
    if (one) {
      copiedPath = one.path;
      setTimeout(() => copiedPath === one.path && (copiedPath = null), CONFIRM_MS);
    }
  }

  async function favorite(targets: ClipMeta[]) {
    const on = targets.some((clip) => !clip.favorite);
    try {
      for (const clip of targets) await backend.setFavorite(clip.path, on);
    } catch {
      showSnack({ icon: "cross", text: "Failed" });
    }
    await refresh();
  }

  async function remove(targets: ClipMeta[]) {
    if (targets.length === 0) return;
    const flat = clips.map((clip) => clip.path);
    const last = Math.max(...targets.map((clip) => flat.indexOf(clip.path)));
    const next = clips.slice(last + 1).find((clip) => !targets.includes(clip)) ?? clips.find((clip) => !targets.includes(clip));
    const deleted: ClipMeta[] = [];
    for (const clip of targets) {
      try {
        deleted.push((await backend.deleteClip(clip.path)).clip);
        selected.delete(clip.path);
      } catch {
        showSnack({ icon: "cross", text: "Failed" });
      }
    }
    if (deleted.length === 0) return;
    lastDeleted = deleted;
    focusPath = next?.path ?? null;
    await refresh();
    showSnack({ icon: null, text: "Deleted", undo: true, action: { label: "Undo", hint: "Ctrl+Z", run: undo } });
    await focusCard(focusPath);
  }

  async function undo() {
    const restore = lastDeleted;
    lastDeleted = [];
    for (const clip of restore) {
      try {
        await backend.undoDelete(clip.path);
      } catch {
        showSnack({ icon: "cross", text: "Failed" });
      }
    }
    if (app.snack?.text === "Deleted") app.snack = null;
    await refresh();
  }

  async function rename(clip: ClipMeta, title: string | null | undefined) {
    renamingPath = null;
    if (title !== undefined && title !== clip.title) {
      try {
        await backend.setTitle(clip.path, title);
      } catch {
        showSnack({ icon: "cross", text: "Failed" });
      }
      await refresh();
    }
    await focusCard(clip.path);
  }

  /**
   * Add a Fit of each clip to the export queue, in order: a Save of its stored edits with the
   * Fit target of the limit of its card (design/v2/spec.md section 16.16, question 4: the
   * owner said yes). The result stays 1 card. A Fit copies nothing: the clipboard follows its
   * clip (section 16.6). The card shows the job; the queue shows no snackbar for it.
   */
  async function fit(targets: ClipMeta[]) {
    for (const clip of targets) if (!fitJobs.has(clip.path)) {
      fitJobs.set(clip.path, -1);
      fitError = null;
      try {
        const job = await followExport(backend, {
          clip_path: clip.path,
          edits: await storedEdits(clip),
          target: fitTarget(clip.limit_bytes),
          copy_to_clipboard: false,
          keyframe_copy: false,
          output: "save",
        });
        claimJob(job.id);
        // Cancel during the add: the card has no job any more.
        if (!fitJobs.has(clip.path)) void backend.cancelExportJob(job.id);
        else fitJobs.set(clip.path, job.id);
        void finishFit(clip, job.id, job.done);
      } catch {
        fitJobs.delete(clip.path);
        fitError = clip;
      }
    }
  }

  async function finishFit(clip: ClipMeta, id: number, done: Promise<ClipMeta>) {
    try {
      await done;
      const job = app.jobs.find((j) => j.id === id);
      if (job) doneSnack(job);
      if (overNotice?.path === clip.path) overNotice = null;
    } catch (err) {
      if (errorText(err) !== "cancelled") fitError = clip;
    }
    fitJobs.delete(clip.path);
  }

  /** `Save as new` of a card with an edited version: its stored edits and the target of its edited version make a new clip (spec section 16.8 rule 5). */
  async function saveAsNew(clip: ClipMeta) {
    try {
      await backend.queueExport({
        clip_path: clip.path,
        edits: await storedEdits(clip),
        target: clip.edited?.target ?? clip.last_target ?? fitTarget(clip.limit_bytes),
        copy_to_clipboard: false,
        keyframe_copy: false,
        output: "save_as_new",
      });
    } catch (err) {
      showSnack({ icon: "cross", text: "Failed" });
      console.warn(errorText(err));
    }
  }

  /** `Original` of a card: the edited version goes, the edits stay, and the card shows the original (spec section 16.8 rule 4). */
  async function revert(clip: ClipMeta) {
    try {
      const back = await backend.revertToOriginal(clip.path);
      markReverted(clip.path);
      await refresh();
      flash(newPaths, clip.path);
      showSnack({ icon: "check", text: "Original", badge: { bytes: back.bytes, limit: back.limit_bytes } });
    } catch (err) {
      showSnack({ icon: "cross", text: "Failed" });
      console.warn(errorText(err));
    }
  }

  async function cancelFit(clip: ClipMeta) {
    const job = fitJobs.get(clip.path);
    fitJobs.delete(clip.path);
    if (job !== undefined && job >= 0) await backend.cancelExportJob(job);
  }

  function menuFor(clip: ClipMeta): (MenuItem | null)[] {
    const items: (MenuItem | null)[] = [
      { label: "Copy", hint: "Ctrl+C", run: () => copy([clip.path]) },
      { label: "Edit", hint: "Enter", run: () => edit(clip) },
      { label: "Select", hint: "Space", run: () => toggle(clip) },
      { label: clip.favorite ? "Unfavorite" : "Favorite", hint: "F", run: () => favorite([clip]) },
      { label: "Rename", hint: "F2", run: () => (renamingPath = clip.path) },
      { label: "Folder", run: () => void backend.openFolder(clip.path) },
      null,
      ...(clip.edited ? [{ label: "Save as new", run: () => saveAsNew(clip) }, { label: "Original", run: () => revert(clip) }, null] : []),
      { label: "Delete", hint: "Del", run: () => remove([clip]) },
    ];
    if (isOver(clip)) items.unshift({ label: "Fit", run: () => fit([clip]) });
    return items;
  }

  /** The done jobs that the library knows: a job that is done now changes a card (Save) or adds one (Save as new). */
  let doneJobs: Set<number> | null = null;
  $effect(() => {
    const done = app.jobs.filter((job) => job.state.kind === "done");
    const known = doneJobs;
    doneJobs = new Set(done.map((job) => job.id));
    const fresh = known === null ? [] : done.filter((job) => !known.has(job.id));
    if (fresh.length === 0) return;
    // The card of the result shows the frame of a new clip for 2 s (spec section 16.8 rule 6).
    void refresh().then(() => {
      for (const job of fresh) if (job.state.kind === "done") flash(newPaths, job.state.clip.path);
    });
  });

  function toggle(clip: ClipMeta) {
    if (selected.has(clip.path)) selected.delete(clip.path);
    else selected.add(clip.path);
    anchor = clip.path;
  }

  function selectRange(to: ClipMeta) {
    const flat = clips.map((clip) => clip.path);
    const from = anchor === null ? flat.indexOf(to.path) : flat.indexOf(anchor);
    const at = flat.indexOf(to.path);
    for (const path of flat.slice(Math.min(from, at), Math.max(from, at) + 1)) selected.add(path);
  }

  function activate(clip: ClipMeta, event: MouseEvent) {
    focusPath = clip.path;
    if (event.shiftKey) selectRange(clip);
    else if (event.ctrlKey || event.metaKey || selected.size > 0) toggle(clip);
    else edit(clip);
  }

  function dragStart(clip: ClipMeta, event: DragEvent) {
    const paths = selected.has(clip.path) ? clips.filter((c) => selected.has(c.path)).map((c) => c.path) : [clip.path];
    if (backend.isMock) {
      event.dataTransfer?.setData("text/plain", paths.join("\n"));
    } else {
      // The OS drag starts in Rust, so the browser drag must not start.
      event.preventDefault();
    }
    void backend.startDrag(paths);
  }

  async function focusCard(path: string | null) {
    focusPath = path;
    await tick();
    if (path === null) return;
    const card = scroller?.querySelector<HTMLElement>(`.clip-card[data-path="${CSS.escape(path)}"]`);
    card?.focus();
    card?.scrollIntoView({ block: "nearest" });
  }

  function columns(): number {
    const grid = scroller?.querySelector<HTMLElement>(".clip-grid");
    return grid ? getComputedStyle(grid).gridTemplateColumns.split(" ").length : 1;
  }

  function onGridKey(event: KeyboardEvent, clip: ClipMeta) {
    if (renamingPath !== null || event.target !== event.currentTarget) return;
    const flat = clips;
    const at = flat.indexOf(clip);
    const ctrl = event.ctrlKey || event.metaKey;
    const moves: Record<string, number> = {
      ArrowRight: at + 1,
      ArrowLeft: at - 1,
      ArrowDown: at + columns(),
      ArrowUp: at - columns(),
      Home: 0,
      End: flat.length - 1,
    };
    if (event.key in moves && !ctrl) {
      const next = flat[Math.min(Math.max(moves[event.key], 0), flat.length - 1)];
      if (event.shiftKey && next) {
        if (anchor === null) anchor = clip.path;
        selectRange(next);
      }
      void focusCard(next?.path ?? null);
    } else if (event.key === "Enter") edit(clip);
    else if (event.key === " ") toggle(clip);
    else if (ctrl && event.key.toLowerCase() === "c") void copy(selected.size > 0 ? selection.map((c) => c.path) : [clip.path]);
    else if (!ctrl && event.key.toLowerCase() === "f") void favorite(selected.size > 0 ? selection : [clip]);
    else if (event.key === "F2") renamingPath = clip.path;
    else if (event.key === "Delete") void remove(selected.size > 0 ? selection : [clip]);
    else if ((event.shiftKey && event.key === "F10") || event.key === "ContextMenu") menuPath = clip.path;
    else return;
    event.preventDefault();
  }

  /** Shortcuts of the whole screen. A letter key is off while a text field has the focus. */
  function onWindowKey(event: KeyboardEvent) {
    if (app.keysOpen || event.defaultPrevented) return;
    const typing = event.target instanceof HTMLInputElement && event.target.type === "text";
    const ctrl = event.ctrlKey || event.metaKey;
    if (ctrl && event.key.toLowerCase() === "a" && !typing) {
      for (const clip of clips) selected.add(clip.path);
    } else if (ctrl && event.key.toLowerCase() === "z" && !typing && lastDeleted.length > 0) {
      void undo();
    } else if ((event.key === "/" && !typing) || (ctrl && event.key.toLowerCase() === "f")) {
      search?.focus();
    } else if (event.key === "Escape" && !typing && selected.size > 0) {
      selected.clear();
    } else if (ctrl && event.key.toLowerCase() === "c" && !typing && selected.size > 0) {
      void copy(selection.map((clip) => clip.path));
    } else if (event.key === "Delete" && !typing && selected.size > 0) {
      void remove(selection);
    } else return;
    event.preventDefault();
  }

  function onSearchKey(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    if (searchText !== "") {
      searchText = "";
      query = "";
    } else void focusCard(focusPath);
  }

  function onGameKey(event: KeyboardEvent) {
    const names: (string | null)[] = [null, ...games.map(([name]) => name)];
    const at = names.indexOf(game);
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    game = names[Math.min(Math.max(at + step, 0), names.length - 1)];
    void tick().then(() => gameList?.querySelector<HTMLElement>('[aria-current="true"]')?.focus());
  }

  function clearFilters() {
    searchText = "";
    query = "";
    favoritesOnly = false;
    game = null;
  }

  onMount(() => {
    const stop = backend.onEvent(async (event) => {
      if (event.type === "clip_saved") {
        await refresh();
        flash(newPaths, event.path);
        const clip = all.find((c) => c.path === event.path);
        if (clip && isOver(clip)) overNotice = clip;
      } else if (event.type === "recorder_error") {
        saveError = event.message;
      }
    });
    window.addEventListener("keydown", onWindowKey);
    return () => {
      stop();
      window.removeEventListener("keydown", onWindowKey);
    };
  });
</script>

<div class="library-body">
  <aside class="sidebar" aria-label="Games">
    <nav class="sidebar-section">
      <span class="label">Games</span>
      <ul bind:this={gameList}>
        <li>
          <a
            class="nav-item"
            href="#/library"
            aria-current={game === null ? "true" : undefined}
            tabindex={game === null ? 0 : -1}
            onclick={(event) => {
              event.preventDefault();
              game = null;
            }}
            onkeydown={onGameKey}><span>All games</span><span class="nav-count" data-content>{all.length}</span></a
          >
        </li>
        {#each games as [name, count] (name)}
          <li>
            <a
              class="nav-item"
              href="#/library"
              aria-current={game === name ? "true" : undefined}
              tabindex={game === name ? 0 : -1}
              onclick={(event) => {
                event.preventDefault();
                game = name;
              }}
              onkeydown={onGameKey}><span data-content>{name}</span><span class="nav-count" data-content>{count}</span></a
            >
          </li>
        {/each}
      </ul>
    </nav>
    {#if storage}
      <div class="storage">
        <span class="label">Storage<Help subject="Storage" text={storage.cap_bytes === null ? TIP_NO_CAP : TIP_CAP} up /></span>
        <span data-content>{storageText(storage.used_bytes, storage.cap_bytes)}</span>
        {#if storage.cap_bytes !== null}
          {@const percent = Math.min(100, (storage.used_bytes / storage.cap_bytes) * 100)}
          <div class="progress" role="progressbar" aria-label="Storage" aria-valuenow={Math.round(percent)} aria-valuemin="0" aria-valuemax="100">
            <div class="progress-fill" style:width="{percent}%"></div>
          </div>
        {/if}
      </div>
    {/if}
  </aside>

  <section class="library-main" aria-label="Clips">
    {#if loaded && all.length === 0}
      <div class="empty">
        <span class="keycap keycap--hero" data-content>{key}</span>
        <p class="empty-line">
          No clips yet<Help subject="No clips yet" text="Press {key} in a game to save the last {app.config?.clip.seconds ?? 30} s here." />
        </p>
        <button class="btn" type="button" onclick={() => (location.hash = "#/settings/save/test")}>Test {key}</button>
      </div>
    {:else}
      {#if selected.size > 0}
        {@const allFavorite = selection.every((clip) => clip.favorite)}
        <div class="toolbar toolbar--selection" role="toolbar" aria-label="Selected clips">
          <span class="selection-count"><span data-content>{selection.length}</span>selected</span>
          <span class="toolbar-count" data-content>{mb(selection.reduce((sum, clip) => sum + clip.bytes, 0))} MB</span>
          {#if selectionOver.length > 0}
            <span class="badge-size badge-size--over" title="Clips over their limit"
              ><span class="badge-mark"><Icon name="cross" /></span><span class="badge-text" data-content
                ><span class="visually-hidden">Over the limit: </span>{selectionOver.length}</span
              ></span
            >
          {/if}
          <button class="btn btn--primary" type="button" onclick={() => copy(selection.map((clip) => clip.path))}
            >Copy<span class="hint">Ctrl+C</span></button
          >
          <button
            class="icon-btn"
            type="button"
            aria-label={allFavorite ? "Unfavorite" : "Favorite"}
            title="{allFavorite ? 'Unfavorite' : 'Favorite'} (F)"
            onclick={() => favorite(selection)}><Icon name={allFavorite ? "star" : "star-off"} /><span class="hint">F</span></button
          >
          <button class="btn" type="button" title="Fit each selected clip that is over its limit" disabled={selectionOver.length === 0} onclick={() => fit(selectionOver)}
            >Fit</button
          >
          <button class="icon-btn" type="button" aria-label="Delete" title="Delete (Del)" onclick={() => remove(selection)}
            ><Icon name="bin" /><span class="hint">Del</span></button
          >
          <div class="toolbar-end">
            <button class="icon-btn icon-btn--quiet" type="button" aria-label="Clear selection" title="Clear selection (Esc)" onclick={() => selected.clear()}
              ><Icon name="cross" /><span class="hint">Esc</span></button
            >
          </div>
        </div>
      {:else}
        <div class="toolbar" role="toolbar" aria-label="Clips">
          <label class="search">
            <span class="kbd">/</span>
            <input type="text" placeholder="Search" aria-label="Search clips" bind:value={searchText} bind:this={search} onkeydown={onSearchKey} />
          </label>
          <Select options={SORTS} value={sort} aria="Sort" onchange={(value) => (sort = value)} />
          <button
            class="btn"
            type="button"
            aria-pressed={favoritesOnly}
            aria-label="Favorites only"
            title="Favorites only"
            onclick={() => (favoritesOnly = !favoritesOnly)}><Icon name={favoritesOnly ? "star" : "star-off"} /><span data-content>{favoriteCount}</span></button
          >
          {#if query.trim()}
            <div class="toolbar-end"><span class="toolbar-count" data-content>{clips.length}/{all.length}</span></div>
          {/if}
        </div>
      {/if}

      {#if app.status?.state === "error" && /no frames/i.test(app.status.error ?? "")}
        <InfoBar kind="warning" title="No frames" tip="Set the game to borderless mode, because exclusive full screen can stop the capture." />
      {:else if app.status?.state === "error" && noVideoView(app.status, timeOfDay(app.errorAt ?? Date.now()))}
        <!-- The restart did not help (design/v2/spec.md section 21.7): Retry asks for the mode again, PC check opens the section and runs it. -->
        {@const bar = noVideoView(app.status, timeOfDay(app.errorAt ?? Date.now()))!}
        {@const status = app.status}
        <InfoBar kind="error" title={bar.title} titleIsData detail={bar.detail} tip={bar.tip}>
          {#snippet actions()}
            <button class="btn btn--primary" type="button" onclick={() => retry(modeOf(status))}>Retry</button>
            <button class="btn" type="button" onclick={() => ((location.hash = "#/settings/pc-check"), void runPcCheck())}>PC check</button>
          {/snippet}
        </InfoBar>
      {:else if app.status?.state === "error"}
        {@const status = app.status}
        <InfoBar kind="error" title={status.error ?? "Error"} titleIsData tip="fn8 cannot save clips now, but your saved clips are safe.">
          {#snippet actions()}
            <button class="btn btn--primary" type="button" onclick={() => retry(modeOf(status))}>Retry</button>
            <button class="btn" type="button" aria-expanded={showDetails} onclick={() => (showDetails = !showDetails)}>Details</button>
          {/snippet}
        </InfoBar>
        {#if showDetails}
          <pre class="details" data-content>{status.encoder}{"\n"}{status.error ?? ""}</pre>
        {/if}
      {:else if saveError}
        <InfoBar kind="error" title="Save failed" detail={saveError} tip="fn8 cannot write to the clip folder, but the buffer is still on.">
          {#snippet actions()}
            <button class="btn btn--primary" type="button" onclick={() => (location.hash = "#/settings/storage")}>Change folder</button>
          {/snippet}
        </InfoBar>
      {:else if fitError}
        {@const failed = fitError}
        <InfoBar kind="error" title="Export failed" tip="The encoder returned an error, and the original clip did not change.">
          {#snippet actions()}
            <button class="btn" type="button" onclick={() => fit([failed])}>Retry</button>
          {/snippet}
        </InfoBar>
      {:else if overNotice}
        {@const over = overNotice}
        <InfoBar
          kind="warning"
          title="Over {limitMb(over.limit_bytes ?? 0)} MB"
          detail="{over.game} · {timeOfDay(over.created_unix_ms)} · {mb(over.bytes)} MB"
          tip="Discord rejects this clip, but Fit makes a smaller copy and keeps the original."
        >
          {#snippet actions()}
            <button class="btn btn--primary" type="button" aria-label="Fit {limitMb(over.limit_bytes ?? 0)} MB" onclick={() => fit([over])}>Fit</button>
          {/snippet}
        </InfoBar>
      {/if}
      <UpdateBar />

      <div class="clip-scroll" bind:this={scroller}>
        {#if loaded && clips.length === 0}
          <p class="no-match"><Mark kind="info" />No match<button class="btn" type="button" onclick={clearFilters}>Clear</button></p>
        {/if}
        {#each groups as group (group.key)}
          {#if grouped}
            <h2 class="day-header"><span class="label">{group.label}</span><span class="day-meta" data-content>{group.clips.length}</span></h2>
          {:else}
            <div class="grid-gap"></div>
          {/if}
          <div
            class="clip-grid"
            class:is-selecting={selected.size > 0}
            role="listbox"
            aria-multiselectable="true"
            aria-label={grouped ? group.label : "Clips"}
          >
            {#each group.clips as clip (clip.path)}
              <ClipCard
                {clip}
                limit={clip.limit_bytes}
                {query}
                selected={selected.has(clip.path)}
                isNew={newPaths.has(clip.path)}
                copied={copiedPath === clip.path}
                fit={fitOf(clip)}
                renaming={renamingPath === clip.path}
                focusable={focusPath === clip.path}
                menu={menuPath === clip.path ? menuFor(clip) : null}
                onactivate={(event) => activate(clip, event)}
                onfavorite={() => favorite([clip])}
                onmore={() => (menuPath = menuPath === clip.path ? null : clip.path)}
                onmenuclose={(chosen) => {
                  menuPath = null;
                  if (!chosen) void focusCard(clip.path);
                }}
                oncopy={() => copy([clip.path])}
                onfit={() => fit([clip])}
                oncancelfit={() => cancelFit(clip)}
                onrename={(title) => rename(clip, title)}
                ondragstart={(event) => dragStart(clip, event)}
                onfocus={() => (focusPath = clip.path)}
                onkeydown={(event: KeyboardEvent) => onGridKey(event, clip)}
              />
            {/each}
          </div>
        {/each}
      </div>
    {/if}
  </section>
</div>
{#if app.keysOpen}<KeysList items={KEYS} />{/if}
<StatusBar mode={selected.size > 0 ? "Select" : "Library"}>
  {#if storage}
    <button class="link path" type="button" aria-label="Open folder" title="Open folder" data-content onclick={() => storage && backend.openFolder(storage.clip_folder)}
      >{storage.clip_folder}</button
    >
  {/if}
</StatusBar>
