import { describe, expect, test } from "bun:test";

import { bufferView, nowView, TEXT_AUTO, TEXT_OFF_NEXT_GAME, TEXT_OFF_STAYS } from "./buffer";
import { MockBackend } from "./mock";
import type { Config } from "./types";

const VALORANT = "C:\\Riot Games\\VALORANT\\live\\ShooterGame\\Binaries\\Win64\\VALORANT-Win64-Shipping.exe";

/** The top bar for the status of the mock: the rest word, the switch, the state, the source and the title. */
async function bar(mock: MockBackend) {
  const view = bufferView(await mock.status(), await mock.readConfig());
  return `${view.rest}|${view.checked ? "on" : "off"}|${view.state}|${view.source}|${view.title}`;
}

async function withCapture(mock: MockBackend, change: (config: Config) => void) {
  const config = await mock.readConfig();
  change(config);
  await mock.writeConfig(config);
}

// The table of the clicks of design/v2/spec.md section 17.4, on the rules of the mock recorder (WP-G3).
describe("the Buffer switch follows the games", () => {
  test("Follow games on: Auto, a game, Off until the game ends, the desktop", async () => {
    const mock = new MockBackend("auto");
    expect(await bar(mock)).toBe("auto|off|auto|null|Start now: fn8 records the desktop");
    mock.gameStarts("Valorant", VALORANT);
    expect(await bar(mock)).toBe("auto|on|buffering|game|Stop for this game");
    await mock.setBuffer(false);
    // WP-G3: the game that the user turned off does not start the buffer again, and fn8 still watches.
    expect(await bar(mock)).toBe("auto|off|auto|null|Start now: fn8 records the desktop");
    mock.gameEnds();
    expect(await bar(mock)).toBe("auto|off|auto|null|Start now: fn8 records the desktop");
    await mock.setBuffer(true);
    expect(await bar(mock)).toBe("auto|on|buffering|desktop|Stop: back to Auto");
    mock.gameStarts("Valorant", VALORANT);
    expect(await bar(mock)).toBe("auto|on|buffering|game|Stop for this game");
    mock.gameEnds();
    expect(await bar(mock)).toBe("auto|on|buffering|desktop|Stop: back to Auto");
    await mock.setBuffer(false);
    expect(await bar(mock)).toBe("auto|off|auto|null|Start now: fn8 records the desktop");
  });

  test("Desktop on records the desktop between games, at once", async () => {
    const mock = new MockBackend("auto");
    await withCapture(mock, (config) => (config.capture.desktop = true));
    expect(await bar(mock)).toBe("auto|on|buffering|desktop|Stop: back to Auto");
    mock.gameStarts("Valorant", VALORANT);
    expect((await mock.status())?.game).toBe("Valorant");
    mock.gameEnds();
    expect(await bar(mock)).toBe("auto|on|buffering|desktop|Stop: back to Auto");
  });

  test("Follow games off: the first cell reads Off, and an Off stays until the next click", async () => {
    const mock = new MockBackend("default");
    await withCapture(mock, (config) => (config.capture.auto_buffer = false));
    expect(await bar(mock)).toBe("off|on|buffering|game|Stop: the buffer stays off");
    await mock.setBuffer(false);
    expect(await bar(mock)).toBe("off|off|off|null|Start now");
    expect(bufferView(await mock.status(), await mock.readConfig()).full).toBe(TEXT_OFF_STAYS);
    mock.gameEnds();
    mock.gameStarts("Valorant", VALORANT);
    expect(await bar(mock)).toBe("off|off|off|null|Start now");
    await mock.setBuffer(true);
    expect(await bar(mock)).toBe("off|on|buffering|game|Stop: the buffer stays off");
  });

  test("Follow games on again ends the Off of Follow games off", async () => {
    const mock = new MockBackend("follow-off");
    expect(await bar(mock)).toBe("off|off|off|null|Start now");
    await withCapture(mock, (config) => (config.capture.auto_buffer = true));
    expect(await bar(mock)).toBe("auto|on|buffering|game|Stop for this game");
  });
});

describe("the status text", () => {
  test("Off says what starts the buffer: Follow games and Auto start", async () => {
    const mock = new MockBackend("buffer-off");
    const config = await mock.readConfig();
    expect(bufferView(await mock.status(), config).full).toBe(TEXT_OFF_NEXT_GAME);
    expect(bufferView(await mock.status(), { ...config, games: { ...config.games, auto_arm: false } }).full).toBe(TEXT_OFF_STAYS);
  });

  test("the desktop has the tag and no name, a game has its name and no tag", async () => {
    const desktop = bufferView({ ...(await new MockBackend("desktop").status())! }, null);
    expect([desktop.desktopTag, desktop.text, desktop.full]).toEqual([true, "30 s · 20 MB", "Buffering: the desktop, 30 s, 20 MB"]);
    const game = bufferView(await new MockBackend("default").status(), null);
    expect([game.desktopTag, game.text, game.full]).toEqual([false, "Valorant · 30 s · 20 MB", "Buffering: Valorant, 30 s, 20 MB"]);
    expect(bufferView(await new MockBackend("auto").status(), null).full).toBe(TEXT_AUTO);
  });

  test("no recorder: no state, the switch reads Off and is disabled", () => {
    const view = bufferView(null, null);
    expect([view.state, view.rest, view.disabled, view.checked]).toEqual([null, "off", true, false]);
  });

  test("the row Now has 4 states", async () => {
    expect(nowView(await new MockBackend("default").status()).kind).toBe("game");
    expect(nowView(await new MockBackend("desktop").status()).kind).toBe("desktop");
    expect(nowView(await new MockBackend("auto").status()).kind).toBe("auto");
    expect(nowView(await new MockBackend("follow-off").status()).kind).toBe("off");
  });
});
