<script lang="ts" module>
  import type { EncodeProfile } from "../types";

  /** The global settings that `Default` stands for, and the values of their rows in Settings > Clip and Audio. */
  export interface GameDefaults {
    seconds: number;
    profile: EncodeProfile;
    microphone: boolean;
    discord_voice: boolean;
    lengths: { value: number; label: string }[];
    profiles: { value: EncodeProfile; label: string }[];
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";

  import { clipLength } from "../format";
  import { isEmptyOverride, NO_OVERRIDE } from "../games";
  import type { GameOverride } from "../types";
  import Help from "./Help.svelte";
  import InfoBar from "./InfoBar.svelte";
  import Icon from "./Icon.svelte";
  import Segmented from "./Segmented.svelte";
  import Select from "./Select.svelte";

  // The settings of one game (WP-MD7, design/v2/spec.md section 14.15): 4 rows, each with
  // `Default` (the global setting) and the values of the global row, and `Reset`. Each change
  // gives the new override to `onchange`, which writes `games.overrides` at once. Esc and
  // `Index` close the panel. `restarts`: a change starts the buffer of this game again, so
  // the panel shows `Buffer restarts` as Settings > Clip does.
  let {
    name,
    own,
    defaults,
    restarts,
    onchange,
    onclose,
  }: {
    name: string;
    own: GameOverride;
    defaults: GameDefaults;
    restarts: boolean;
    onchange: (own: GameOverride) => void;
    onclose: () => void;
  } = $props();

  type Choice = "default" | "off" | "on";
  const SWITCH: { value: Choice; label: string }[] = [
    { value: "default", label: "Default" },
    { value: "off", label: "Off" },
    { value: "on", label: "On" },
  ];
  const TIP_FIT = "The size limit and Advanced stay the same for each game, so each clip still fits Discord.";

  const choice = (value: boolean | null): Choice => (value === null ? "default" : value ? "on" : "off");
  const fromChoice = (value: Choice): boolean | null => (value === "default" ? null : value === "on");
  const word = (on: boolean) => (on ? "On" : "Off");
  const lengths = $derived<{ value: number | "default"; label: string }[]>([{ value: "default", label: "Default" }, ...defaults.lengths]);
  const profiles = $derived<{ value: EncodeProfile | "default"; label: string }[]>([{ value: "default", label: "Default" }, ...defaults.profiles]);
  const profileLabel = $derived(defaults.profiles.find((option) => option.value === defaults.profile)?.label ?? defaults.profile);

  let panel = $state<HTMLElement | null>(null);

  const set = (change: Partial<GameOverride>) => onchange({ ...own, ...change });

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    event.preventDefault();
    event.stopPropagation();
    onclose();
  }

  onMount(() => panel?.querySelector<HTMLElement>(".setting-control .select")?.focus());
</script>

{#snippet row(label: string, tip: string, control: import("svelte").Snippet)}
  <div class="setting">
    <div class="setting-name"><span>{label}</span><Help subject={label} text={tip} /></div>
    <div class="setting-control">{@render control()}</div>
  </div>
{/snippet}

{#snippet length()}
  <Select
    options={lengths}
    value={own.clip_seconds ?? "default"}
    aria="Length"
    onchange={(value) => set({ clip_seconds: value === "default" ? null : value })}
  />
{/snippet}
{#snippet profile()}
  <Segmented options={profiles} value={own.profile ?? "default"} aria="Profile" onchange={(value) => set({ profile: value === "default" ? null : value })} />
{/snippet}
{#snippet microphone()}
  <Segmented options={SWITCH} value={choice(own.microphone)} aria="Microphone" onchange={(value) => set({ microphone: fromChoice(value) })} />
{/snippet}
{#snippet discord()}
  <Segmented options={SWITCH} value={choice(own.discord_voice)} aria="Discord voice" onchange={(value) => set({ discord_voice: fromChoice(value) })} />
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="game-panel" aria-label="Settings of {name}" bind:this={panel} {onkeydown}>
  <div class="game-head">
    <div class="setting-name">
      <button class="btn" type="button" title="Back to the index (Esc)" onclick={onclose}><Icon name="back" />Index</button>
      <span class="game-panel-name" data-content>{name}</span><Help subject="Game settings" text={TIP_FIT} />
    </div>
    <div class="game-head-end">
      <button class="btn" type="button" title="Default for each row" disabled={isEmptyOverride(own)} onclick={() => onchange(NO_OVERRIDE)}>Reset</button>
    </div>
  </div>
  {@render row("Length", `Default is ${clipLength(defaults.seconds)}, the length in Clip.`, length)}
  {@render row("Profile", `Default is ${profileLabel}, the profile in Clip.`, profile)}
  {@render row("Microphone", `Default is ${word(defaults.microphone)}, the switch in Audio.`, microphone)}
  {@render row("Discord voice", `Default is ${word(defaults.discord_voice)}, the switch in Audio.`, discord)}
  {#if restarts}
    <InfoBar kind="info" title="Buffer restarts" tip="The buffer starts again with the new settings." />
  {/if}
</section>
