<script lang="ts">
  import { onMount } from "svelte";

  import { backend } from "../backend";
  import { MIC_ASK_MS, MIC_CELLS, MIC_FLOOR_DB, MIC_HOT, MicBallistics, type MicFrame, micState, micView } from "../mic_level";
  import type { MicHealth } from "../types";
  import Help from "./Help.svelte";
  import Mark from "./Mark.svelte";

  // The row `Mic level` of Settings > Audio (design/v2/spec.md section 25, way 2): the app reads
  // the microphone while this row shows and the window is visible. The row asks the app every 5 s
  // and stops the stream when it leaves, when the window hides and when `Microphone` goes off.
  // The bar is data, not an animation: no transition, and the DOM changes only when the count of
  // the lit cells, the peak mark or the state changes (section 25.7).

  /**
   * `microphone`: `audio.microphone`. `device`: `audio.microphone_device`; `filter`: `audio.noise_suppression` (the bar
   * then shows the level after the noise filter). A change of `device` or `filter` opens the stream again. `held`:
   * push-to-talk is set and its key is up (`Status::mic_held`, WP-MD5): the row shows `Held`, because a clip gets no voice.
   */
  let {
    microphone,
    device,
    filter,
    held = false,
  }: { microphone: boolean; device: string | null; filter: boolean; held?: boolean } = $props();

  const CELLS = Array.from({ length: MIC_CELLS }, (_, index) => index + 1);
  const ballistics = new MicBallistics();
  /** The state of the stream of the app; `null` up to the first reading after an ask. */
  let health = $state<MicHealth | null>(null);
  let frame = $state.raw<MicFrame>({ shown: MIC_FLOOR_DB, peak: MIC_FLOOR_DB });
  /** True while this row asks the app for the level. */
  let watching = false;

  const view = $derived(micView(micState(microphone, health, held), frame));
  // Each part on its own, so that an equal value writes nothing.
  const rowState = $derived(view.state);
  const live = $derived(view.state === "live");
  const lit = $derived(view.lit);
  const peakCell = $derived(view.peakCell);
  const readout = $derived(view.readout);
  const loud = $derived(view.loud);
  const valueNow = $derived(view.valueNow);
  const valueText = $derived(view.valueText);
  const tip = $derived(view.tip);
  const word = $derived(view.word);
  const mark = $derived(view.mark);

  /** The asks to the app, one after the other: a stop of the old stream lands before the next ask. */
  let pending: Promise<void> = Promise.resolve();

  function ask(on: boolean) {
    watching = on;
    pending = pending
      .then(() => backend.watchMic(on))
      .catch((err: unknown) => console.warn(err instanceof Error ? err.message : String(err)));
  }

  onMount(() =>
    backend.onEvent((event) => {
      if (event.type !== "mic_level" || !watching) return;
      health = event.health;
      const next = event.health === "open" ? ballistics.push(event.peak_db) : ballistics.reset();
      if (next.shown !== frame.shown || next.peak !== frame.peak) frame = next;
    }),
  );

  // The lease: an ask now and every 5 s while the row shows with `Microphone` on; a stop when it
  // leaves, when the window hides, and before the stream opens on a new device.
  $effect(() => {
    void device;
    void filter;
    if (!microphone) return;
    health = null;
    frame = ballistics.reset();
    const visible = () => document.visibilityState === "visible";
    const onVisibility = () => ask(visible());
    const onFocus = () => ask(true);
    ask(visible());
    const timer = window.setInterval(() => {
      if (visible()) ask(true);
    }, MIC_ASK_MS);
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("focus", onFocus);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("focus", onFocus);
      ask(false);
    };
  });
</script>

<div class="setting" data-mic={rowState} data-mic-source="app">
  <div class="setting-name"><span>Mic level</span><Help subject="Mic level" text={tip} /></div>
  <div class="setting-control">
    <div class="mic-text">
      <span class="mic-state" role="status"
        >{#if mark}<Mark kind={mark} />{/if}{#if word}<span>{word}</span>{/if}</span
      >{#if loud}<span class="mic-loud" aria-hidden="true">Loud</span>{/if}{#if readout !== null}<span class="mic-readout" aria-hidden="true" data-content
          >{readout}</span
        >{/if}
    </div>
    <div
      class="mic-meter"
      class:mic-meter--idle={!live}
      role="meter"
      aria-label="Mic level"
      aria-valuemin={MIC_FLOOR_DB}
      aria-valuemax="0"
      aria-valuenow={valueNow}
      aria-valuetext={valueText}
    >
      <span class="mic-cells" aria-hidden="true"
        >{#each CELLS as cell (cell)}<i
            class="mic-cell"
            class:mic-cell--hot={cell > MIC_CELLS - MIC_HOT}
            class:is-lit={cell <= lit}
            class:is-peak={cell === peakCell && cell > lit}
          ></i>{/each}</span
      >
    </div>
  </div>
</div>
