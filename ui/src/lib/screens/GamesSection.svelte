<script lang="ts" module>
  /** The Keys list while the section Games shows (design/v2/spec.md section 14.11). */
  export const GAMES_KEYS: [string, string][] = [
    ["Tab", "Next"],
    ["Up/Down", "Move"],
    ["Space", "On/Off"],
    ["Del", "Remove"],
    ["Shift+F10", "More"],
    ["A", "Add game"],
    ["/", "Search"],
    ["Ctrl+Z", "Undo"],
    ["Ctrl+1", "Library"],
  ];
</script>

<script lang="ts">
  import { onMount, tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";

  import { app, CONFIRM_MS, showSnack } from "../app.svelte";
  import { backend } from "../backend";
  import { nowView } from "../buffer";
  import GameSettings, { type GameDefaults } from "../components/GameSettings.svelte";
  import Help from "../components/Help.svelte";
  import Icon from "../components/Icon.svelte";
  import Mark from "../components/Mark.svelte";
  import Menu, { type MenuItem } from "../components/Menu.svelte";
  import Switch from "../components/Switch.svelte";
  import { clipLength, folderOf } from "../format";
  import {
    addFolder,
    addGame,
    entryFits,
    ignore,
    indexRows,
    lastPart,
    type Lists,
    listsOf,
    matches,
    newGamesIn,
    NO_OVERRIDE,
    normalize,
    overrideOf,
    removeEntry,
    removeFolder,
    restore,
    type Row,
    setEntry,
    setGame,
    setOverride,
  } from "../games";
  import type { GameOverride, GameScan, GamesConfig } from "../types";

  // Settings > Games (design/v2/spec.md section 14): Auto start, Now, Folders and the index.
  // games.ts gives the rows and each change of the lists; `save` writes the config file
  // (`restartsBuffer`: the change starts the buffer again, so Settings shows `Buffer restarts`
  // while `restarts` is true).

  let {
    games,
    defaults,
    restarts,
    save,
  }: {
    games: GamesConfig;
    defaults: GameDefaults;
    restarts: boolean;
    save: (games: GamesConfig, restartsBuffer?: boolean) => Promise<boolean>;
  } = $props();

  const TIP_AUTO_START = "The buffer starts when a game window has focus and stays on until the game closes.";
  const TIP_FOLDERS = "Folders with games that have no launcher: each folder inside is one game.";
  const TIP_INDEX = "Games from your launchers, folders and programs: a game that is on starts the buffer in each window size.";
  const TIP_INDEX_AUTO_OFF = "Auto start is off, so only an added program that is on starts the buffer.";
  const TIP_NO_GAMES = "fn8 found no launcher game, so add a folder or a program, and a fullscreen program still starts the buffer.";
  /** The height of one row of the index (spec 14.3). */
  const ROW_PX = 32;

  let scan = $state<GameScan | null>(null);
  let query = $state("");
  let offOnly = $state(false);
  /** The rows that were off when `Off` was pressed: a row that the user turns on stays visible. */
  const offShown = new SvelteSet<string>();
  /** The row whose switch holds the Tab stop of the index. */
  let focusKey = $state<string | null>(null);
  /** Rows with the frame of a new row, for 2 s. */
  const newKeys = new SvelteSet<string>();
  /** The lists before the last action with `Undo`, while its snackbar shows. */
  let undoLists = $state<Lists | null>(null);
  let menuItems = $state<(MenuItem | null)[] | null>(null);
  let menuOpen = $state(false);
  let list = $state<HTMLElement | null>(null);
  let search = $state<HTMLInputElement | null>(null);
  let addButton = $state<HTMLButtonElement | null>(null);
  let folderCells = $state<HTMLElement | null>(null);
  /** The row whose menu `More` is open, and whether it opens upward (a row in the lower half of the index). */
  let more = $state<{ key: string; up: boolean } | null>(null);
  /** The row whose panel `Settings` shows in the place of the index (WP-MD7). */
  let panelKey = $state<string | null>(null);

  const rows = $derived(scan ? indexRows(games, scan) : []);
  const shown = $derived(rows.filter((row) => matches(row, query) && (!offOnly || !row.on || offShown.has(row.key))));
  const offCount = $derived(rows.filter((row) => !row.on).length);
  const filtered = $derived(query.trim() !== "" || offOnly);
  const tabKey = $derived(shown.some((row) => row.key === focusKey) ? focusKey : (shown[0]?.key ?? null));
  const missing = $derived(new Set((scan?.missing_folders ?? []).map(normalize)));
  /** The folders of the settings, each text one time: a file that the user edits by hand can have a folder 2 times. */
  const folders = $derived([...new Set(games.folders)]);
  const foldersTip = $derived.by(() => {
    const gone = folders.filter((folder) => missing.has(normalize(folder)));
    if (gone.length === 1) return `fn8 cannot open ${gone[0]}, so its games are not in the index until the drive is back.`;
    if (gone.length > 1) return `fn8 cannot open ${gone.length} folders, so their games are not in the index until the drives are back.`;
    return TIP_FOLDERS;
  });
  const now = $derived(nowView(app.status));
  /** The row of the open panel: `null` when no panel is open, or when its row went away. */
  const panelRow = $derived(rows.find((row) => row.key === panelKey) ?? null);

  /** The settings that the override of a game changes, for the `title` of its tag `Custom`. */
  function ownText(own: GameOverride): string {
    const parts: string[] = [];
    if (own.clip_seconds !== null) parts.push(clipLength(own.clip_seconds));
    if (own.profile !== null) parts.push(defaults.profiles.find((option) => option.value === own.profile)?.label ?? own.profile);
    if (own.microphone !== null) parts.push(`Mic ${own.microphone ? "on" : "off"}`);
    if (own.discord_voice !== null) parts.push(`Discord ${own.discord_voice ? "on" : "off"}`);
    return `Custom settings: ${parts.join(", ")}`;
  }

  /** Opens the menu `More` of `row`, below the row, or above it in the lower half of the index. */
  function openMore(row: Row) {
    if (more?.key === row.key) {
      more = null;
      return;
    }
    const item = list?.querySelector<HTMLElement>(`[data-key="${CSS.escape(row.key)}"]`);
    const box = list?.getBoundingClientRect();
    const up = item !== null && item !== undefined && box !== undefined && item.getBoundingClientRect().bottom > box.top + box.height / 2;
    more = { key: row.key, up };
  }

  function closeMore(chosen: boolean) {
    const key = more?.key ?? null;
    more = null;
    if (!chosen) void focusRow(key);
  }

  function openPanel(row: Row) {
    focusKey = row.key;
    panelKey = row.key;
  }

  function closePanel() {
    const key = panelKey;
    panelKey = null;
    void focusRow(key);
  }

  /**
   * Writes `own` for the game of `row`. A new length or profile of the game that records now
   * starts the buffer again, as the same change in Settings > Clip does (`Buffer restarts`).
   */
  function setOwn(row: Row, own: GameOverride) {
    const before = overrideOf(games, row) ?? NO_OVERRIDE;
    const program = app.status?.game_path ?? null;
    const recording = program !== null && entryFits(row.title, program);
    const rebuilds =
      (before.clip_seconds ?? defaults.seconds) !== (own.clip_seconds ?? defaults.seconds) || (before.profile ?? defaults.profile) !== (own.profile ?? defaults.profile);
    void save(setOverride(games, row, own), recording && rebuilds);
  }

  async function rescan(): Promise<GameScan | null> {
    try {
      scan = await backend.scanGames();
    } catch {
      scan = scan ?? { games: [], missing_folders: [] };
    }
    return scan;
  }

  /** The frame of a new row for 2 s, and the index scrolls to it. */
  async function flash(keys: string[], scrollTo = true) {
    for (const key of keys) newKeys.add(key);
    setTimeout(() => keys.forEach((key) => newKeys.delete(key)), CONFIRM_MS);
    if (!scrollTo || keys.length === 0) return;
    await tick();
    list?.querySelector<HTMLElement>(`[data-key="${CSS.escape(keys[0])}"]`)?.scrollIntoView({ block: "nearest" });
  }

  /** A snackbar with `Undo` (8 s). Undo and Ctrl+Z set the 3 lists of `before` again. */
  function offerUndo(text: string, detail: string, before: Lists) {
    undoLists = before;
    showSnack({ icon: null, text, detail, undo: true, action: { label: "Undo", hint: "Ctrl+Z", run: undo } });
  }

  async function undo() {
    const before = undoLists;
    if (before === null) return;
    undoLists = null;
    const foldersChanged = before.folders.join("\n") !== games.folders.join("\n");
    if ((await save(restore(games, before))) && foldersChanged) await rescan();
  }

  function toggle(row: Row) {
    if (row.locked) return;
    void save(row.game ? setGame(games, row.game, !row.on) : setEntry(games, row.entry ?? "", !row.on));
  }

  async function remove(row: Row) {
    if (row.entry === null) return;
    const before = listsOf(games);
    const at = shown.findIndex((item) => item.key === row.key);
    if (!(await save(removeEntry(games, row.entry)))) return;
    offerUndo("Removed", row.name, before);
    focusKey = shown[Math.min(at, shown.length - 1)]?.key ?? null;
    await focusRow(focusKey);
  }

  async function ignoreNow() {
    const program = app.status?.game_path;
    if (!program || !scan) return;
    const before = listsOf(games);
    const change = ignore(games, scan, program);
    if (!(await save(change.games))) return;
    await flash([change.row]);
    offerUndo("Ignored", change.name, before);
  }

  async function addProgram(program: string) {
    if (!scan) return;
    const change = addGame(games, scan, program);
    const same = change.games.allow.join("\n") === games.allow.join("\n") && change.games.deny.join("\n") === games.deny.join("\n");
    if (!same && !(await save(change.games))) return;
    query = "";
    offOnly = false;
    focusKey = change.row;
    await flash([change.row]);
  }

  async function browse() {
    const program = await backend.pickProgram().catch(() => null);
    if (program) await addProgram(program);
  }

  async function openMenu() {
    if (menuOpen) return;
    menuOpen = true;
    let programs: { exe: string; path: string }[] = [];
    try {
      programs = await backend.gamePrograms();
    } catch {
      programs = [];
    }
    menuItems = [
      ...programs.map((program): MenuItem => ({
        label: program.exe,
        data: { detail: lastPart(folderOf(program.path)), title: program.path },
        run: () => void addProgram(program.path),
      })),
      ...(programs.length > 0 ? [null] : []),
      { label: "Browse…", run: () => void browse() },
    ];
  }

  function closeMenu(chosen: boolean) {
    menuOpen = false;
    menuItems = null;
    if (!chosen) addButton?.focus();
  }

  async function addFolderNow() {
    const folder = await backend.pickFolder(null).catch(() => null);
    if (!folder) return;
    if (!(await backend.checkGameFolder(folder).catch(() => false))) {
      showSnack({ icon: "cross", text: "Not a game folder" });
      return;
    }
    const next = addFolder(games, folder);
    if (next === null) {
      const at = folders.findIndex((known) => normalize(known) === normalize(folder));
      folderCells?.querySelectorAll<HTMLElement>(".exe button")[at]?.focus();
      return;
    }
    const before = scan ?? { games: [], missing_folders: [] };
    if (!(await save(next))) return;
    const after = await rescan();
    const found = after ? newGamesIn(before, after, folder) : [];
    await flash(found.map((game) => `game:${game.id}`));
    showSnack({ icon: "check", text: "Folder added", detail: `${found.length} ${found.length === 1 ? "game" : "games"}` });
  }

  async function removeFolderNow(folder: string) {
    const before = listsOf(games);
    if (!(await save(removeFolder(games, folder)))) return;
    await rescan();
    offerUndo("Removed", folder, before);
  }

  async function focusRow(key: string | null) {
    await tick();
    if (key === null) return;
    const toggle = list?.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"] .game-toggle`);
    toggle?.focus();
    toggle?.scrollIntoView({ block: "nearest" });
  }

  /** The index is one Tab stop: Up, Down, Home, End, Page Up and Page Down move the focus. */
  function onListKey(event: KeyboardEvent) {
    const at = shown.findIndex((row) => row.key === tabKey);
    const page = Math.max(1, Math.floor((list?.clientHeight ?? ROW_PX) / ROW_PX) - 1);
    const moves: Record<string, number> = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: shown.length - 1, PageDown: at + page, PageUp: at - page };
    const row = shown[at];
    if (event.key in moves && !event.ctrlKey && !event.altKey) {
      const next = shown[Math.min(Math.max(moves[event.key], 0), shown.length - 1)];
      focusKey = next?.key ?? null;
      void focusRow(focusKey);
    } else if (event.key === "Delete" && row?.entry !== null && row !== undefined) {
      void remove(row);
    } else if ((event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey)) && row !== undefined) {
      openMore(row);
    } else return;
    event.preventDefault();
  }

  function onSearchKey(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    if (query !== "") query = "";
    else void focusRow(tabKey);
  }

  /** The keys of the section. A letter key is off while a text field has the focus. */
  function onWindowKey(event: KeyboardEvent) {
    // The panel of a game shows in the place of the head of the index: its keys are off.
    if (app.keysOpen || event.defaultPrevented || panelRow !== null) return;
    const typing = event.target instanceof HTMLInputElement && event.target.type === "text";
    const ctrl = event.ctrlKey || event.metaKey;
    if (!ctrl && !event.altKey && !typing && event.key.toLowerCase() === "a") void openMenu();
    else if ((event.key === "/" && !typing) || (ctrl && event.key.toLowerCase() === "f")) search?.focus();
    else if (ctrl && event.key.toLowerCase() === "z" && !typing && undoLists !== null && app.snack?.undo) void undo();
    else return;
    event.preventDefault();
  }

  function setOffOnly(on: boolean) {
    offOnly = on;
    offShown.clear();
    if (on) for (const row of rows) if (!row.on) offShown.add(row.key);
  }

  /** The name with the found text in a mark element. */
  function parts(name: string): [string, string, string] {
    const text = query.trim();
    const at = text === "" ? -1 : name.toLowerCase().indexOf(text.toLowerCase());
    return at < 0 ? [name, "", ""] : [name.slice(0, at), name.slice(at, at + text.length), name.slice(at + text.length)];
  }

  $effect(() => {
    // The undo of a snackbar ends with the snackbar.
    if (!app.snack?.undo) undoLists = null;
  });

  onMount(() => {
    void rescan();
    window.addEventListener("keydown", onWindowKey);
    return () => window.removeEventListener("keydown", onWindowKey);
  });
</script>

<div class="setting">
  <div class="setting-name"><span>Auto start</span><Help subject="Auto start" text={TIP_AUTO_START} /></div>
  <div class="setting-control">
    <Switch aria="Auto start" checked={games.auto_arm} onchange={(on) => save({ ...games, auto_arm: on })} />
  </div>
</div>
<div class="setting">
  <div class="setting-name"><span>Now</span><Help subject="Now" text={now.tip} /></div>
  <div class="setting-control">
    {#if now.game}
      <Icon name={now.icon} /><span data-content>{now.game}</span>
      <button
        class="btn"
        type="button"
        aria-label="Ignore {now.game}"
        title="Ignore {now.game}: fn8 never records it"
        disabled={!app.status?.game_path || scan === null}
        onclick={ignoreNow}>Ignore</button
      >
    {:else if now.kind === "desktop"}
      <Icon name={now.icon} /><span class="kind-tag">Desktop</span>
    {:else}
      <Icon name={now.icon} /><span>None</span>
    {/if}
  </div>
</div>
<div class="setting">
  <div class="setting-name"><span>Folders</span><Help subject="Folders" text={foldersTip} /></div>
  <div class="setting-control" bind:this={folderCells}>
    {#each folders as folder (folder)}
      {@const gone = missing.has(normalize(folder))}
      <span class="exe" class:exe--missing={gone} title={gone ? `${folder} is missing` : folder}
        >{#if gone}<span class="mark mark--mid" role="img" aria-label="Missing"><Icon name="bang" /></span>{/if}<span class="exe-path" data-content
          >{folder}</span
        ><button type="button" aria-label="Remove {folder}" onclick={() => removeFolderNow(folder)}><Icon name="cross" /></button></span
      >
    {/each}
    <button class="btn" type="button" onclick={addFolderNow}><Icon name="plus" />Add folder</button>
  </div>
</div>
<!-- The panel `Settings` of a game (WP-MD7) shows in the place of the head and of the index. -->
{#if panelRow === null}
  <div class="game-head">
    <div class="setting-name">
      <span>Index</span><Help subject="Index" text={games.auto_arm ? TIP_INDEX : TIP_INDEX_AUTO_OFF} /><span class="game-count" data-content
        >{filtered ? `${shown.length}/${rows.length}` : rows.length}</span
      >
    </div>
    <div class="game-head-end">
      {#if offCount > 0 || offOnly}
        <button class="btn" type="button" aria-pressed={offOnly} aria-label="Off only" title="Off only" onclick={() => setOffOnly(!offOnly)}
          >Off<span data-content>{offCount}</span></button
        >
      {/if}
      <label class="search">
        <span class="kbd">/</span>
        <input type="text" placeholder="Search" aria-label="Search games" bind:value={query} bind:this={search} onkeydown={onSearchKey} />
      </label>
      <span class="menu-anchor">
        <button
          class="btn"
          class:is-press={menuOpen}
          type="button"
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          title="Add a program as a game (A)"
          bind:this={addButton}
          onclick={() => (menuOpen ? closeMenu(false) : openMenu())}><Icon name="plus" />Add game<span class="hint">A</span></button
        >
        {#if menuItems}
          <Menu items={menuItems} aria="Add game" end onclose={closeMenu} />
        {/if}
      </span>
    </div>
  </div>
{/if}
{#if panelRow}
  <GameSettings
    name={panelRow.name}
    own={overrideOf(games, panelRow) ?? NO_OVERRIDE}
    {defaults}
    {restarts}
    onchange={(own) => setOwn(panelRow, own)}
    onclose={closePanel}
  />
{:else if scan !== null && rows.length === 0}
  <div class="game-empty"><Mark kind="info" /><span>No games</span><Help subject="No games" text={TIP_NO_GAMES} /></div>
{:else if scan !== null && shown.length === 0}
  <div class="game-empty">
    <Mark kind="info" /><span>No match</span><button
      class="btn"
      type="button"
      onclick={() => {
        query = "";
        setOffOnly(false);
      }}>Clear</button
    >
  </div>
{:else}
  <ul class="game-list" aria-label="Index" bind:this={list}>
    {#each shown as row (row.key)}
      {@const [before, found, after] = parts(row.name)}
      {@const own = overrideOf(games, row)}
      <li class="game" class:is-new={newKeys.has(row.key)} aria-label="{row.name}, {row.source}" title={row.title} data-key={row.key}>
        <span class="game-name" data-content>{before}{#if found}<mark>{found}</mark>{/if}{after}</span>
        {#if own}<span class="kind-tag game-custom" title={ownText(own)}>Custom</span>{/if}
        <span class="game-source">{row.source}</span>
        {#if row.entry !== null}
          <button class="icon-btn icon-btn--quiet game-remove" type="button" aria-label="Remove {row.name}" title="Remove {row.name}" tabindex="-1" onclick={() => remove(row)}
            ><Icon name="cross" /></button
          >
        {:else}
          <span class="game-remove"></span>
        {/if}
        <button
          class="game-toggle"
          type="button"
          role="switch"
          aria-checked={row.on}
          aria-label="Record {row.name}"
          aria-disabled={row.locked ? "true" : undefined}
          tabindex={row.key === tabKey ? 0 : -1}
          onfocus={() => (focusKey = row.key)}
          onclick={() => toggle(row)}
          onkeydown={onListKey}
          ><span class="switch-cells" aria-hidden="true"
            ><span class="switch-cell switch-cell--off">Off</span><span class="switch-cell switch-cell--on">On</span></span
          ></button
        >
        <span class="menu-anchor game-more">
          <button
            class="icon-btn icon-btn--quiet"
            type="button"
            aria-label="More for {row.name}"
            title="More (Shift+F10)"
            aria-haspopup="menu"
            aria-expanded={more?.key === row.key}
            tabindex="-1"
            onclick={() => openMore(row)}><Icon name="more" /></button
          >
          {#if more?.key === row.key}
            <Menu items={[{ label: "Settings", run: () => openPanel(row) }]} aria="More for {row.name}" end up={more.up} onclose={closeMore} />
          {/if}
        </span>
      </li>
    {/each}
  </ul>
{/if}
