// The sound and the speed of the editor player in headless Edge (WP-U3 acceptance 4).
//
// 1. The mix graph of 3 synthetic tracks (tones of 300, 500 and 700 Hz) renders
//    in an OfflineAudioContext with the code of the player (src/lib/audio.ts):
//    - muting a lane removes its tone from the mix: more than 40 dB down, and
//      the other tones stay within 0.5 dB;
//    - a 2x part of 4 s takes 2 s of the mix, and keeps its pitch.
// 2. The editor plays a clip with a 2x part from 0:02 to 0:06: the playhead
//    crosses the part in half the time (2.0 s within 15%), and the video plays
//    at 2x during the part. The page gets a stand-in AudioContext, so no sound
//    stream opens (COMMON.md section 2 rule 1).
//
// Run: bun run player-check. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium } from "playwright-core";
import { createServer } from "vite";

import type * as AudioModule from "../src/lib/audio";
import type * as EditsModule from "../src/lib/edits";
import type { ClipEdits } from "../src/lib/types";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 120_000;
const MALENIA = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Elden Ring\\Elden Ring 2026-12-03 23-05-41.mp4");

const deadline = setTimeout(() => {
  console.error(`Time limit of ${TIME_LIMIT_MS / 1000} s reached.`);
  process.exit(1);
}, TIME_LIMIT_MS);

const failures: string[] = [];
const expect = (ok: boolean, text: string) => {
  if (!ok) failures.push(text);
};

/** Runs in the page: renders the mix graph offline and measures it. */
async function renderChecks() {
  // The function runs in the browser page: the modules come from the Vite server there, so a static import cannot work.
  const audioModule: string = "/src/lib/audio.ts";
  const editsModule: string = "/src/lib/edits.ts";
  const audio = (await import(/* @vite-ignore */ audioModule)) as typeof AudioModule;
  const model = (await import(/* @vite-ignore */ editsModule)) as typeof EditsModule;
  const RATE = 48_000;
  const SECONDS = 8;
  const tone = (hz: number) => {
    const buffer = new AudioBuffer({ length: RATE * SECONDS, numberOfChannels: 1, sampleRate: RATE });
    const data = buffer.getChannelData(0);
    for (let i = 0; i < data.length; i += 1) data[i] = 0.2 * Math.sin((2 * Math.PI * hz * i) / RATE);
    return buffer;
  };
  const buffers = [tone(300), tone(500), tone(700)];
  const render = async (edits: ClipEdits, muted: boolean[]) => {
    const context = new OfflineAudioContext(1, RATE * SECONDS, RATE);
    const output = audio.limiter(context, context.destination);
    const lanes = buffers.map((buffer, i) => ({ buffer, startMs: 0, fileGainDb: 0, gainDb: 0, muted: muted[i] }));
    audio.startMix(context, lanes, edits, 0, 0, output, new audio.StretchCache());
    return (await context.startRendering()).getChannelData(0);
  };
  const power = (samples: Float32Array, hz: number, fromS: number, toS: number) => {
    const k = 2 * Math.cos((2 * Math.PI * hz) / RATE);
    let s1 = 0;
    let s2 = 0;
    for (let i = Math.round(fromS * RATE); i < Math.round(toS * RATE); i += 1) [s1, s2] = [samples[i] + k * s1 - s2, s1];
    return 10 * Math.log10(Math.max(s1 * s1 + s2 * s2 - k * s1 * s2, 1e-20));
  };
  const rmsDb = (samples: Float32Array, fromS: number, toS: number) => {
    let sum = 0;
    const from = Math.round(fromS * RATE);
    const to = Math.round(toS * RATE);
    for (let i = from; i < to; i += 1) sum += samples[i] * samples[i];
    return 10 * Math.log10(Math.max(sum / (to - from), 1e-20));
  };
  const whole = model.newEdits(SECONDS * 1000);
  const all = await render(whole, [false, false, false]);
  const noMic = await render(whole, [false, false, true]);
  const tones = [300, 500, 700];
  const level = (samples: Float32Array) => tones.map((hz) => power(samples, hz, 1, 7));
  let fast = model.splitAt(model.splitAt(whole, 2_000, 1000 / 60), 6_000, 1000 / 60);
  fast = model.setSpeed(fast, 3_000, "2x");
  const sped = await render(fast, [false, true, true]);
  return {
    all: level(all),
    noMic: level(noMic),
    exportMs: model.outputMs(fast),
    soundInPart: rmsDb(sped, 2.1, 3.9),
    soundAfterEnd: rmsDb(sped, 6.1, 7.9),
    pitchInPart: [300, 600, 150].map((hz) => power(sped, hz, 2.2, 3.8)),
  };
}

const server = await createServer({ root: ROOT, mode: "mock", logLevel: "warn", server: { port: 0, strictPort: false, host: "127.0.0.1" } });
await server.listen();
const base = server.resolvedUrls?.local[0];
if (!base) throw new Error("Vite did not report a URL");
const browser = await chromium.launch({ channel: "msedge", headless: true, args: ["--mute-audio", "--autoplay-policy=no-user-gesture-required"] });
try {
  // 1. The mix graph, offline.
  const offline = await browser.newPage();
  await offline.goto(`${base}?theme=dark#/library`);
  const r = await offline.evaluate(renderChecks);
  const micDrop = r.all[2] - r.noMic[2];
  expect(micDrop > 40, `muting Mic lowered its tone by ${micDrop.toFixed(1)} dB, expected more than 40 dB`);
  for (const [index, name] of [
    [0, "Game"],
    [1, "Discord"],
  ] as const) {
    const change = Math.abs(r.all[index] - r.noMic[index]);
    expect(change < 0.5, `muting Mic changed ${name} by ${change.toFixed(2)} dB, expected less than 0.5 dB`);
  }
  expect(r.exportMs === 6_000, `the export with a 4 s part at 2x is ${r.exportMs} ms, expected 6000`);
  expect(r.soundInPart > -30, `the 2x part has no sound in the mix: ${r.soundInPart.toFixed(1)} dB`);
  expect(r.soundAfterEnd < -80, `the mix has sound after its end at 6.0 s: ${r.soundAfterEnd.toFixed(1)} dB, so the 2x part took more than half its time`);
  const [same, octaveUp, octaveDown] = r.pitchInPart;
  expect(same > octaveUp + 20 && same > octaveDown + 20, `the 2x part does not keep its pitch: 300 Hz ${same.toFixed(1)}, 600 Hz ${octaveUp.toFixed(1)}, 150 Hz ${octaveDown.toFixed(1)} dB`);
  await offline.close();

  // 2. The player of the editor, with a stand-in AudioContext whose clock is the page clock.
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  await page.addInitScript(() => {
    class Param {
      value = 1;
      setValueAtTime(value: number) {
        this.value = value;
      }
    }
    class Node {
      gain = new Param();
      connect() {}
      disconnect() {}
      start() {}
      stop() {}
      constructor(_context?: unknown, options?: { gain?: number }) {
        if (options?.gain !== undefined) this.gain.value = options.gain;
      }
    }
    class StandInContext {
      destination = new Node();
      get currentTime() {
        return performance.now() / 1000;
      }
      async resume() {}
      async close() {}
      createMediaElementSource() {
        return new Node();
      }
    }
    Object.assign(window, { AudioContext: StandInContext, GainNode: Node, AudioBufferSourceNode: Node, DynamicsCompressorNode: Node });
  });
  await page.goto(`${base}?theme=dark${MALENIA}`);
  await page.locator(".wave-peak").first().waitFor();
  // Parts 0:00 to 0:02, 0:02 to 0:06 at 2x, 0:06 to the end. The mock video is 8 s long.
  for (let i = 0; i < 2; i += 1) await page.keyboard.press("ArrowRight");
  await page.keyboard.press("s");
  for (let i = 0; i < 4; i += 1) await page.keyboard.press("ArrowRight");
  await page.keyboard.press("s");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("]");
  await page.locator(".speed", { hasText: "2x" }).waitFor();
  for (let i = 0; i < 6; i += 1) await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Space");
  const samples = await page.evaluate(async () => {
    const out: { t: number; ms: number; rate: number; video: number }[] = [];
    const grab = document.querySelector<HTMLElement>(".playhead-grab")!;
    const over = grab.parentElement!;
    const video = document.querySelector<HTMLVideoElement>(".player video")!;
    const started = performance.now();
    while (performance.now() - started < 5_000) {
      const overRect = over.getBoundingClientRect();
      const lineRect = grab.querySelector<HTMLElement>(".playhead")!.getBoundingClientRect();
      const ms = ((lineRect.left + lineRect.width / 2 - overRect.left) / overRect.width) * 60_000;
      out.push({ t: performance.now(), ms, rate: video.playbackRate, video: video.currentTime * 1000 });
      const { promise, resolve } = Promise.withResolvers<void>();
      setTimeout(resolve, 20);
      await promise;
    }
    return out;
  });
  await page.keyboard.press("Space");
  if (process.env.FN8_DEBUG) console.log(samples.filter((_, i) => i % 10 === 0).map((s) => `${(s.t - samples[0].t).toFixed(0)}:${s.ms.toFixed(0)}/${s.video.toFixed(0)}x${s.rate}`).join(" "));
  const crossing = (ms: number) => samples.find((s) => s.ms >= ms);
  const enter = crossing(2_000);
  const leave = crossing(6_000);
  if (!enter || !leave) failures.push(`the playhead did not cross the 2x part: last ${samples.at(-1)?.ms.toFixed(0)} ms`);
  else {
    const took = leave.t - enter.t;
    expect(Math.abs(took - 2_000) <= 300, `the 2x part from 0:02 to 0:06 took ${took.toFixed(0)} ms, expected 2000 +/- 300`);
    const inside = samples.filter((s) => s.ms > 2_300 && s.ms < 5_700);
    expect(inside.length > 0 && inside.every((s) => s.rate === 2), `the video rate in the 2x part: ${[...new Set(inside.map((s) => s.rate))].join(", ")}`);
    const outside = samples.filter((s) => s.ms > 300 && s.ms < 1_700);
    expect(outside.length > 0 && outside.every((s) => s.rate === 1), `the video rate before the part: ${[...new Set(outside.map((s) => s.rate))].join(", ")}`);
    const drift = Math.max(...inside.map((s) => Math.abs(s.video - s.ms)));
    expect(drift < 250, `the video is ${drift.toFixed(0)} ms away from the sound in the 2x part`);
    console.log(`2x part: ${took.toFixed(0)} ms for 4.0 s of clip; video drift ${drift.toFixed(0)} ms`);
  }
  console.log(
    `mute Mic: -${micDrop.toFixed(1)} dB on 700 Hz; Game and Discord change ${Math.abs(r.all[0] - r.noMic[0]).toFixed(2)} and ${Math.abs(r.all[1] - r.noMic[1]).toFixed(2)} dB; ` +
      `2x: export ${r.exportMs} ms, after the end ${r.soundAfterEnd.toFixed(1)} dB, pitch 300 Hz ${(same - Math.max(octaveUp, octaveDown)).toFixed(1)} dB above the octaves`,
  );
} finally {
  await browser.close();
  await server.close();
  clearTimeout(deadline);
}

if (failures.length > 0) {
  console.error(`${failures.length} failure(s):\n${failures.join("\n")}`);
  process.exit(1);
}
console.log("player-check: 0 failures");
