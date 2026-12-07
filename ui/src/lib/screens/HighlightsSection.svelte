<script lang="ts">
  import { onMount, tick } from "svelte";

  import { app } from "../app.svelte";
  import { backend } from "../backend";
  import Help from "../components/Help.svelte";
  import Icon from "../components/Icon.svelte";
  import InfoBar from "../components/InfoBar.svelte";
  import LostBar from "../components/LostBar.svelte";
  import Mark from "../components/Mark.svelte";
  import Switch from "../components/Switch.svelte";
  import { mb } from "../format";
  import { DETECT_WORDS, gameRows, KIND_ROWS, kindRows, setGame, TIPS } from "../highlights";
  import type { HighlightGame, HighlightsConfig, HighlightsUsage } from "../types";

  // Settings > Highlights (design/v2/spec.md section 20.4): Save highlights, Reads, the rows of
  // the kinds that the detectors give, Cap with the info bar Clips expire, Sound, and the list
  // Games with the state of each game. Each change writes the settings, and the recorder reloads
  // them (`save`, as each other row). With Save highlights off the section has 2 rows.

  let { highlights, save }: { highlights: HighlightsConfig; save: (highlights: HighlightsConfig) => Promise<boolean> } = $props();

  /** The first use opens the tooltip of Reads one time (spec section 20.4, rule 3). The window keeps the mark. */
  const INTRODUCED_KEY = "fn8.highlights.introduced";
  /** 1 GB = 1,000,000,000 bytes; the field takes whole numbers from 1 to 100. */
  const GB = 1_000_000_000;
  const MIN_GB = 1;
  const MAX_GB = 100;

  let games = $state<HighlightGame[]>([]);
  let usage = $state<HighlightsUsage | null>(null);
  /** The cap before the last change of the field, for `Undo` of the info bar. */
  let undoCap = $state<number | null>(null);
  let readsBox = $state<HTMLElement | null>(null);
  let list = $state<HTMLElement | null>(null);
  let focusName = $state<string | null>(null);

  const kinds = $derived(kindRows(games));
  const rows = $derived(gameRows(games, app.status, highlights));
  const tabName = $derived(rows.some((row) => row.name === focusName && !row.locked) ? focusName : (rows.find((row) => !row.locked)?.name ?? null));
  const capGb = $derived(Math.round(highlights.cap_bytes / GB));

  async function readUsage() {
    usage = await backend.highlightsUsage().catch(() => null);
  }

  async function setEnabled(on: boolean) {
    if (!(await save({ ...highlights, enabled: on })) || !on) return;
    if (localStorage.getItem(INTRODUCED_KEY) !== null) return;
    localStorage.setItem(INTRODUCED_KEY, "1");
    await tick();
    readsBox?.querySelector<HTMLElement>(".help-glyph")?.focus();
  }

  async function setCap(value: number) {
    const gb = Math.min(Math.max(Math.round(value), MIN_GB), MAX_GB);
    if (!Number.isFinite(value) || gb === capGb) return;
    const before = highlights.cap_bytes;
    if (await save({ ...highlights, cap_bytes: gb * GB })) undoCap = before;
    await readUsage();
  }

  async function undo() {
    if (undoCap === null) return;
    const cap = undoCap;
    undoCap = null;
    await save({ ...highlights, cap_bytes: cap });
    await readUsage();
  }

  async function focusRow(name: string | null) {
    await tick();
    if (name !== null) list?.querySelector<HTMLElement>(`[data-name="${CSS.escape(name)}"] .game-toggle`)?.focus();
  }

  /** The list is one Tab stop: Up and Down move, Space changes the switch (spec section 20.11, rule 5). */
  function onListKey(event: KeyboardEvent) {
    const open = rows.filter((row) => !row.locked);
    const at = open.findIndex((row) => row.name === tabName);
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    focusName = open[Math.min(Math.max(at + step, 0), open.length - 1)]?.name ?? null;
    void focusRow(focusName);
  }

  onMount(() => {
    void backend.highlightGames().then((found) => (games = found));
    void readUsage();
  });
</script>

{#snippet kindSwitch(key: (typeof KIND_ROWS)[number]["key"], name: string)}
  <Switch aria={name} checked={highlights[key]} onchange={(on) => save({ ...highlights, [key]: on })} />
{/snippet}

<div class="setting" data-highlights={highlights.enabled ? "on" : "off"}>
  <div class="setting-name"><span>Save highlights</span><Help subject="Save highlights" text={TIPS.save} /></div>
  <div class="setting-control"><Switch aria="Save highlights" checked={highlights.enabled} onchange={setEnabled} /></div>
</div>
<div class="setting">
  <div class="setting-name" bind:this={readsBox}><span>Reads</span><Help subject="Reads" text={TIPS.reads} /></div>
  <div class="setting-control"><span>Own recording only</span></div>
</div>
{#if highlights.enabled}
  {#each KIND_ROWS.filter((row) => kinds.includes(row.key)) as row (row.key)}
    <div class="setting" data-highlight-kind>
      <div class="setting-name"><span>{row.name}</span><Help subject={row.name} text={row.tip} /></div>
      <div class="setting-control">{@render kindSwitch(row.key, row.name)}</div>
    </div>
  {/each}
  <div class="setting">
    <div class="setting-name"><span>Cap</span><Help subject="Cap" text={TIPS.cap} /></div>
    <div class="setting-control">
      <input
        class="input input--number"
        type="text"
        inputmode="numeric"
        aria-label="Cap in GB"
        value={capGb}
        onchange={(event) => void setCap(Number(event.currentTarget.value.trim()))}
        onkeydown={(event) => event.key === "Enter" && event.currentTarget.blur()}
      /><span class="field-unit">GB</span>
    </div>
  </div>
  {#if usage && usage.over_count > 0}
    {@const over = usage}
    <InfoBar kind="warning" title="Clips expire" detail="{over.over_count} {over.over_count === 1 ? 'clip' : 'clips'} · {mb(over.over_bytes)} MB" tip={TIPS.expire}>
      {#snippet actions()}
        {#if undoCap !== null}<button class="btn" type="button" onclick={undo}>Undo</button>{/if}
      {/snippet}
    </InfoBar>
  {/if}
  <div class="setting">
    <div class="setting-name"><span>Sound</span><Help subject="Sound" text={TIPS.sound} /></div>
    <div class="setting-control"><Switch aria="Sound" checked={highlights.sound} onchange={(on) => save({ ...highlights, sound: on })} /></div>
  </div>
  <div class="game-head">
    <div class="setting-name">
      <span>Games</span><Help subject="Games" text={TIPS.games} /><span class="game-count" data-content>{games.length}</span>
    </div>
  </div>
  <ul class="game-list highlight-games" aria-label="Games with highlights" bind:this={list}>
    {#each rows as row (row.name)}
      {@const words = DETECT_WORDS[row.detect]}
      <li
        class="game highlight-game"
        data-detect={row.detect}
        data-name={row.name}
        aria-label="{row.name}, {row.detect === 'off' ? 'off' : words.text.toLowerCase()}"
        title={row.title}
      >
        <span class="highlight-now">{#if row.records}<Icon name="state-buffering" />{/if}</span>
        <span class="game-name" data-content>{row.name}</span>
        <span class="highlight-state">{#if words.mark}<Mark kind={words.mark} />{/if}{#if words.text}<span>{words.text}</span>{/if}</span>
        <button
          class="game-toggle"
          type="button"
          role="switch"
          aria-checked={row.on}
          aria-label="Highlights in {row.name}"
          disabled={row.locked}
          tabindex={row.name === tabName ? 0 : -1}
          onfocus={() => (focusName = row.name)}
          onclick={() => save(setGame(highlights, row.name, !row.on))}
          onkeydown={onListKey}
          ><span class="switch-cells" aria-hidden="true"
            ><span class="switch-cell switch-cell--off">Off</span><span class="switch-cell switch-cell--on">On</span></span
          ></button
        >
      </li>
    {/each}
  </ul>
  <LostBar />
{/if}
