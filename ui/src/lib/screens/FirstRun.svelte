<script lang="ts">
  import { onMount } from "svelte";

  import { app, loadConfig, refreshStatus, runPcCheck, saveConfig } from "../app.svelte";
  import { backend } from "../backend";
  import Help from "../components/Help.svelte";
  import Icon from "../components/Icon.svelte";
  import InfoBar from "../components/InfoBar.svelte";
  import Mark from "../components/Mark.svelte";
  import Slider from "../components/Slider.svelte";
  import StatusBar from "../components/StatusBar.svelte";
  import PcFindings from "../components/PcFindings.svelte";
  import { chordLabel, clipLength } from "../format";
  import { firstRunLine, LEVELS, TIP_FIRST_RUN, TITLE_RUN } from "../pc_check";

  // The first run (design/v2/spec.md section 8): 3 steps, Encoder, Limit, Key. Step 1 has the line
  // `PC check` (section 21.5): no finding stops the first run, so it does not change `blocked`.

  let { step }: { step: number } = $props();

  const NAMES = ["Encoder", "Limit", "Key"];
  const CHOICES = [
    { bytes: 20_000_000, size: "20 MB", name: "Discord free", detail: "1600 x 900 · 60 fps" },
    { bytes: 50_000_000, size: "50 MB", name: "Nitro Basic", detail: "1920 x 1080 · 60 fps" },
  ];

  let checking = $state(true);
  let limit = $state(20_000_000);
  let key = $state<"waiting" | "received" | "missed">("waiting");
  let nextButton = $state<HTMLButtonElement | null>(null);

  const keyName = $derived(chordLabel(app.config?.hotkey.save_vk ?? 0x77, app.config?.hotkey.save_mods ?? 0));
  const seconds = $derived(app.config?.clip.seconds ?? 30);
  const tips = $derived([
    "fn8 records with the encoder of your graphics card, which keeps the FPS cost low.",
    "fn8 makes each clip fit this limit, and you can change it in Settings.",
    `In a game, ${keyName} saves the last ${clipLength(seconds)}, so press ${keyName} now to test it.`,
  ]);
  const recorder = $derived(app.status);
  const encoderFailed = $derived(recorder?.state === "error");
  const blocked = $derived((step === 1 && (checking || !recorder || encoderFailed)) || (step === 3 && key === "waiting"));
  const pc = $derived(firstRunLine(app.pc.check));
  /** The level of the most severe finding below the line, for its mark. */
  const pcLevel = $derived(pc.shown.length > 0 ? LEVELS.find((entry) => entry.level === pc.shown[0].level) : undefined);

  async function check() {
    checking = true;
    await refreshStatus();
    checking = false;
  }

  async function testKey() {
    key = "waiting";
    try {
      key = (await backend.testHotkey()).pressed ? "received" : "missed";
    } catch {
      key = "missed";
    }
  }

  function go(to: number) {
    location.hash = `#/setup/${to}`;
  }

  async function finish(chosen: number) {
    await backend.completeFirstRun(chosen);
    await loadConfig();
    location.hash = "#/library";
  }

  async function startRecorder() {
    await backend.startRecorder().catch(() => {});
    await check();
  }

  $effect(() => {
    if (step !== 3 || key !== "waiting") return;
    if (app.status) void testKey();
    else if (app.status === null) key = "missed";
  });

  $effect(() => {
    if (!blocked) nextButton?.focus();
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Enter" || blocked || (event.target as HTMLElement).closest("button, a, input") !== null) return;
    event.preventDefault();
    if (step < 3) go(step + 1);
    else void finish(limit);
  }

  onMount(() => {
    void check();
    window.addEventListener("keydown", onkeydown);
    return () => window.removeEventListener("keydown", onkeydown);
  });
</script>

<div class="firstrun">
  <ol class="stepper" aria-label="Setup steps">
    {#each NAMES as name, index (name)}
      {@const number = index + 1}
      {#if index > 0}<li class="step-line" aria-hidden="true"></li>{/if}
      <li class="step" class:is-done={number < step} class:is-current={number === step} aria-current={number === step ? "step" : undefined}>
        <span class="step-mark">{#if number < step}<Icon name="check" />{:else}{number}{/if}</span>{name}
        {#if number === step}<Help subject={name} text={tips[index]} />{/if}
      </li>
    {/each}
  </ol>
  <div class="firstrun-body">
    {#if step === 1}
      <ul class="checks">
        <li class="check">
          <Mark kind={checking ? "wait" : recorder ? "ok" : "fail"} /><span class="check-name">Recorder</span>
          {#if !checking && !recorder}
            <span class="check-data" data-content>Not running</span>
            <button class="btn" type="button" onclick={startRecorder}>Start</button>
          {/if}
        </li>
        <li class="check">
          <Mark kind={checking || !recorder ? "wait" : encoderFailed ? "fail" : "ok"} /><span class="check-name">Encoder</span>
          {#if !checking && recorder}
            <span class="check-data" data-content>{encoderFailed ? (recorder.error ?? "") : recorder.encoder}</span>
            {#if encoderFailed}
              <Help subject="Encoder" text="fn8 needs an NVIDIA or AMD graphics card with a video encoder and a current driver." end />
              <button class="btn" type="button" onclick={check}>Retry</button>
            {/if}
          {/if}
        </li>
        <li class="check" data-pc-line={pc.state === "running" || app.pc.running ? "running" : "done"}>
          {#if pc.state === "running" || app.pc.running}
            <Mark kind="wait" />
          {:else if pcLevel}
            <span class={pcLevel.cls} role="img" aria-label={pcLevel.word}><Icon name={pcLevel.icon} /></span>
          {:else}
            <Mark kind="ok" />
          {/if}
          <span class="check-name">PC check</span>
          {#if pc.shown.length > 0}
            <span class="check-data" data-content>{pc.count} found</span>
            <Help subject="PC check" text={TIP_FIRST_RUN} end />
            <button class="btn" type="button" aria-label="Run PC check" title={TITLE_RUN} onclick={() => void runPcCheck()}>Run</button>
          {/if}
        </li>
        {#if pc.shown.length > 0}
          <li class="pc-sub"><PcFindings findings={pc.shown} buttons={false} /></li>
        {/if}
      </ul>
    {:else if step === 2}
      <div class="choices" role="radiogroup" aria-label="Discord upload limit">
        {#each CHOICES as choice (choice.bytes)}
          <label class="choice" class:is-selected={limit === choice.bytes}>
            <input class="visually-hidden" type="radio" name="limit" checked={limit === choice.bytes} onchange={() => (limit = choice.bytes)} />
            <span class="radio-mark"></span>
            <span class="choice-size">{choice.size}</span>
            <span>{choice.name}</span>
            <span class="choice-data" data-content>{choice.detail}</span>
          </label>
        {/each}
      </div>
    {:else}
      <span class="keycap keycap--hero" class:keycap--listening={key !== "received"} class:keycap--pressed={key === "received"} data-content
        >{keyName}</span
      >
      {#if key === "received"}
        <p class="inline-control" role="status"><Mark kind="ok" />Received</p>
        {#if app.config}
          {@const config = app.config}
          <div class="inline-control">
            <Slider value={config.confirm.volume} aria="Sound volume" onchange={(value) => saveConfig({ ...config, confirm: { ...config.confirm, volume: value } })} />
            <span data-content>{config.confirm.volume}</span>
            <button class="icon-btn" type="button" aria-label="Play sound" title="Play sound" onclick={() => backend.playSaveSound(config.confirm.volume)}
              ><Icon name="play" /></button
            >
            <button class="btn" type="button" onclick={() => finish(limit).then(() => (location.hash = "#/settings/save"))}>Change key</button>
          </div>
        {/if}
      {:else if key === "missed"}
        <InfoBar kind="warning" title="No key" detail={keyName} tip="If the game runs as administrator, fn8 cannot see the key.">
          {#snippet actions()}<button class="btn" type="button" onclick={testKey}>Retry</button>{/snippet}
        </InfoBar>
      {:else}
        <p class="inline-control" role="status"><Mark kind="wait" />Press {keyName}</p>
      {/if}
    {/if}
  </div>
  <div class="firstrun-foot">
    <button class="btn btn--quiet" type="button" onclick={() => finish(limit)}>Skip</button>
    <div class="inline-control">
      {#if step > 1}<button class="btn" type="button" onclick={() => go(step - 1)}>Back</button>{/if}
      <button
        class="btn btn--primary"
        type="button"
        disabled={blocked}
        bind:this={nextButton}
        onclick={() => (step < 3 ? go(step + 1) : finish(limit))}>{step < 3 ? "Next" : "Finish"}<span class="hint">Enter</span></button
      >
    </div>
  </div>
</div>
<StatusBar mode="Setup" keys={false}><span data-content>{step}/3</span></StatusBar>
