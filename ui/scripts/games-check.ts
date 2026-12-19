// Settings > Games in headless Edge with the browser mock (WP-U4 acceptance 5,
// design/v2/spec.md section 14). The real list logic (src/lib/games.ts) runs in the page.
//
// 1. A opens the menu of Add game. Down and Enter add the program: its row is on, with the
//    source Added, and games.allow has its full path.
// 2. Space turns a game off: games.deny has the folder of the game (spec 14.5).
// 3. Del removes an added program. The snackbar has Undo, and Ctrl+Z gives the lists of before.
// 4. / puts the focus in Search. The text filters the list, and Esc clears it. Off shows only
//    the rows that are off.
// 5. Ignore gives a row that is off, Now shows None, and the snackbar has Undo.
// 6. Add folder gives the cell and the snackbar with the count. A refused folder gives
//    Not a game folder and writes nothing.
// 7. The path of spec 14.8: 2 clicks from the section to a program in the index.
// 8. WP-MD7: Shift+F10 opens the menu More of a game and Enter its panel Settings. A change
//    writes only games.overrides, the row gets the tag Custom, Esc goes back to the index, and
//    Reset removes the override.
// 9. A new length for the game that records now shows Buffer restarts in the panel; a new
//    microphone does not.
// 10. Remove of an added program removes its override, and Ctrl+Z gives both back.
//
// Run: bun run games-check. Nothing opens on the desktop. Exit code 1 on a failure.

import { resolve } from "node:path";

import { chromium, type Page } from "playwright-core";
import { createServer } from "vite";

import type { GamesConfig } from "../src/lib/types";

const ROOT = resolve(import.meta.dir, "..");
const TIME_LIMIT_MS = 120_000;
const POE = "C:\\Program Files (x86)\\Grinding Gear Games\\Path of Exile\\PathOfExile.exe";
const CODE = "C:\\Program Files\\Microsoft VS Code\\Code.exe";

const deadline = setTimeout(() => {
  console.error(`Time limit of ${TIME_LIMIT_MS / 1000} s reached.`);
  process.exit(1);
}, TIME_LIMIT_MS);

const failures: string[] = [];
let passed = 0;
const expect = (ok: boolean, text: string) => {
  if (ok) passed += 1;
  else failures.push(text);
};

const server = await createServer({ root: ROOT, mode: "mock", logLevel: "warn", server: { port: 0, strictPort: false, host: "127.0.0.1" } });
await server.listen();
const base = server.resolvedUrls?.local[0];
if (!base) throw new Error("Vite did not report a URL");
const browser = await chromium.launch({ channel: "msedge", headless: true, args: ["--mute-audio"] });

/** The section Games of a new page with the mock scenario `scenario`. */
async function open(scenario = "default"): Promise<Page> {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.on("pageerror", (err) => failures.push(`${scenario}: page error ${err.message}`));
  await page.goto(`${base}?theme=dark&mock=${scenario}#/settings/games`);
  await page.locator(".game").first().waitFor();
  return page;
}

/** The games settings in the mock config file. */
const games = (page: Page) => page.evaluate(async () => (await window.fn8Mock!.readConfig()).games) as Promise<GamesConfig>;
const row = (page: Page, name: string) => page.locator(".game", { has: page.locator(".game-name", { hasText: new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`) }) });
const isOn = async (page: Page, name: string) => (await row(page, name).locator(".game-toggle").getAttribute("aria-checked")) === "true";

try {
  // 1. A, Down, Enter.
  {
    const page = await open("no-game");
    await page.keyboard.press("a");
    const menu = page.getByRole("menu", { name: "Add game" });
    await menu.waitFor();
    expect((await page.getByRole("button", { name: /Add game/ }).getAttribute("aria-expanded")) === "true", "1: Add game is not aria-expanded while the menu is open");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await row(page, "Code.exe").waitFor();
    expect(await isOn(page, "Code.exe"), "1: the added program is not on");
    expect((await row(page, "Code.exe").locator(".game-source").textContent()) === "Added", "1: the source of the added program is not Added");
    expect((await games(page)).allow.includes(CODE), `1: games.allow has no full path: ${JSON.stringify((await games(page)).allow)}`);
    // The menu closes with its exit move (out:shutter), so it leaves the page a moment later.
    const closed = await menu.waitFor({ state: "detached", timeout: 2_000 }).then(
      () => true,
      () => false,
    );
    expect(closed, "1: the menu stays open after Enter");
    await page.close();
  }

  // 2. Space turns a game off.
  {
    const page = await open();
    const before = await games(page);
    await row(page, "Rocket League").locator(".game-toggle").focus();
    await page.keyboard.press("Space");
    await page.getByRole("switch", { name: "Record Rocket League", checked: false }).waitFor();
    const after = await games(page);
    expect(
      JSON.stringify(after.deny) === JSON.stringify([...before.deny, "C:\\Program Files\\Epic Games\\Rocket League"]),
      `2: games.deny after Space: ${JSON.stringify(after.deny)}`,
    );
    expect(JSON.stringify(after.allow) === JSON.stringify(before.allow), "2: games.allow changed");
    // Down moves the focus to the next game, and Space turns it back on with the first row.
    await page.keyboard.press("ArrowDown");
    expect((await page.evaluate(() => document.activeElement?.getAttribute("aria-label"))) === "Record Valorant", "2: Down did not move to the next game");
    await page.keyboard.press("ArrowUp");
    await page.keyboard.press("Space");
    await page.getByRole("switch", { name: "Record Rocket League", checked: true }).waitFor();
    expect(JSON.stringify((await games(page)).deny) === JSON.stringify(before.deny), "2: on again does not give the deny list of before");
    await page.close();
  }

  // 3. Del, Undo with Ctrl+Z.
  {
    const page = await open();
    const before = await games(page);
    await row(page, "osu!.exe").locator(".game-toggle").focus();
    await page.keyboard.press("Delete");
    await page.locator(".snackbar", { hasText: "Removed" }).waitFor();
    expect((await row(page, "osu!.exe").count()) === 0, "3: the removed program still has a row");
    expect((await page.locator(".snackbar").getByRole("button", { name: /Undo/ }).count()) === 1, "3: the snackbar has no Undo");
    expect(!(await games(page)).allow.includes("osu!.exe"), "3: games.allow still has the entry");
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press("Control+z");
    await row(page, "osu!.exe").waitFor();
    expect(JSON.stringify(await games(page)) === JSON.stringify(before), "3: Ctrl+Z does not give the lists of before");
    await page.close();
  }

  // 4. Search and Off.
  {
    const page = await open("games-many");
    await page.keyboard.press("/");
    expect((await page.evaluate(() => document.activeElement?.getAttribute("aria-label"))) === "Search games", "4: / does not focus Search");
    await page.keyboard.type("ha");
    await page.locator(".game-count", { hasText: "3/44" }).waitFor();
    expect((await page.locator(".game").count()) === 3, `4: 'ha' shows ${await page.locator(".game").count()} rows, expected 3`);
    expect((await page.locator(".game mark").first().textContent())?.toLowerCase() === "ha", "4: the found text is not marked");
    await page.keyboard.press("Escape");
    expect((await page.getByRole("textbox", { name: "Search games" }).inputValue()) === "", "4: Esc does not clear the search");
    expect((await page.locator(".game").count()) === 44, "4: the list does not show 44 rows after Esc");
    await row(page, "Dota 2").locator(".game-toggle").click();
    await row(page, "PUBG").locator(".game-toggle").click();
    const off = page.getByRole("button", { name: "Off only" });
    expect((await off.textContent())?.includes("2") ?? false, "4: Off does not count 2 rows");
    await off.click();
    expect((await off.getAttribute("aria-pressed")) === "true", "4: Off is not pressed");
    expect((await page.locator(".game").count()) === 2, `4: Off shows ${await page.locator(".game").count()} rows, expected 2`);
    expect((await page.locator(".game-count").textContent()) === "2/44", "4: the count with Off is not 2/44");
    // A row that the user turns on stays visible until the filter changes.
    await row(page, "PUBG").locator(".game-toggle").click();
    expect((await page.locator(".game").count()) === 2, "4: a row turned on left the Off list");
    await page.close();
  }

  // 5. Ignore.
  {
    const page = await open("capture-tool");
    await page.getByRole("button", { name: "Ignore ShareX" }).click();
    await page.locator(".snackbar", { hasText: "Ignored" }).waitFor();
    await row(page, "ShareX.exe").waitFor();
    expect(!(await isOn(page, "ShareX.exe")), "5: the ignored program is not off");
    expect((await page.locator(".setting", { hasText: "Now" }).locator(".setting-control").textContent())?.includes("None") ?? false, "5: Now does not show None");
    expect((await page.locator(".snackbar").getByRole("button", { name: /Undo/ }).count()) === 1, "5: the snackbar has no Undo");
    expect((await games(page)).deny.includes("C:\\Program Files\\ShareX\\ShareX.exe"), "5: games.deny has no full path");
    await page.close();
  }

  // 6. Add folder, and a refused folder.
  {
    const page = await open();
    await page.evaluate(() => window.fn8Mock!.queuePicks(["E:\\Itch", "C:\\Users\\Sam\\Documents"]));
    await page.getByRole("button", { name: "Add folder" }).click();
    await page.locator(".snackbar", { hasText: "Folder added" }).waitFor();
    expect((await page.locator(".snackbar").textContent())?.includes("3 games") ?? false, "6: the snackbar does not count 3 games");
    expect((await page.locator(".exe-path", { hasText: "E:\\Itch" }).count()) === 1, "6: no cell for the new folder");
    expect((await page.locator(".game.is-new").count()) === 3, `6: ${await page.locator(".game.is-new").count()} new rows, expected 3`);
    const before = await games(page);
    await page.getByRole("button", { name: "Add folder" }).click();
    await page.locator(".snackbar", { hasText: "Not a game folder" }).waitFor();
    expect(JSON.stringify(await games(page)) === JSON.stringify(before), "6: a refused folder changed the settings");
    await page.close();
  }

  // 7. The shortest path: 2 clicks.
  {
    const page = await open("no-game");
    let clicks = 0;
    await page.getByRole("button", { name: /Add game/ }).click();
    clicks += 1;
    await page.getByRole("menuitem", { name: /PathOfExile\.exe/ }).click();
    clicks += 1;
    await row(page, "PathOfExile.exe").waitFor();
    expect(clicks <= 2 && (await isOn(page, "PathOfExile.exe")), `7: ${clicks} clicks, and the program is not on`);
    expect((await games(page)).allow.includes(POE), "7: games.allow has no full path");
    await page.close();
  }

  // 8. The settings of one game.
  {
    const page = await open();
    const before = await games(page);
    expect((await row(page, "Celeste").locator(".game-custom").count()) === 0, "8: Celeste has the tag Custom before a change");
    await row(page, "Celeste").locator(".game-toggle").focus();
    await page.keyboard.press("Shift+F10");
    await page.getByRole("menu", { name: "More for Celeste" }).waitFor();
    await page.keyboard.press("Enter");
    const panel = page.getByRole("region", { name: "Settings of Celeste" });
    await panel.waitFor();
    expect((await page.locator(".game-list").count()) === 0, "8: the index shows next to the panel");
    await panel.getByRole("button", { name: "Length", exact: true }).click();
    await page.getByRole("menuitemradio", { name: "60 s" }).click();
    await panel.getByRole("radiogroup", { name: "Microphone" }).getByRole("radio", { name: "Off" }).click();
    expect((await panel.getByText("Buffer restarts").count()) === 0, "8: a game that does not record shows Buffer restarts");
    await page.waitForFunction(async () => {
      const own = (await window.fn8Mock!.readConfig()).games.overrides["D:\\Games\\Celeste"];
      return own?.clip_seconds === 60 && own.microphone === false;
    });
    const after = await games(page);
    expect(
      JSON.stringify({ ...after, overrides: before.overrides }) === JSON.stringify(before),
      `8: a change in the panel wrote more than games.overrides: ${JSON.stringify(after)}`,
    );
    expect(
      JSON.stringify(after.overrides["D:\\Games\\Celeste"]) === JSON.stringify({ clip_seconds: 60, profile: null, microphone: false, discord_voice: null }),
      `8: the override of Celeste: ${JSON.stringify(after.overrides)}`,
    );
    expect(JSON.stringify(after.overrides["D:\\Games\\Hollow Knight"]) === JSON.stringify(before.overrides["D:\\Games\\Hollow Knight"]), "8: the override of another game changed");
    await page.keyboard.press("Escape");
    await row(page, "Celeste").locator(".game-custom").waitFor();
    expect(
      (await row(page, "Celeste").locator(".game-custom").getAttribute("title")) === "Custom settings: 60 s, Mic off",
      `8: the title of the tag: ${await row(page, "Celeste").locator(".game-custom").getAttribute("title")}`,
    );
    expect((await page.evaluate(() => document.activeElement?.getAttribute("aria-label"))) === "Record Celeste", "8: Esc does not give the focus back to the row");
    await row(page, "Celeste").getByRole("button", { name: "More for Celeste" }).click();
    await page.getByRole("menuitem", { name: "Settings" }).click();
    await panel.getByRole("button", { name: "Reset" }).click();
    await page.waitForFunction(async () => !("D:\\Games\\Celeste" in (await window.fn8Mock!.readConfig()).games.overrides));
    expect(JSON.stringify(await games(page)) === JSON.stringify(before), "8: Reset does not give the settings of before");
    expect(await panel.getByRole("button", { name: "Reset" }).isDisabled(), "8: Reset is enabled with no override");
    await page.close();
  }

  // 9. A new length for the game that records now: the panel says Buffer restarts.
  {
    const page = await open();
    await row(page, "Valorant").getByRole("button", { name: "More for Valorant" }).click();
    await page.getByRole("menuitem", { name: "Settings" }).click();
    const panel = page.getByRole("region", { name: "Settings of Valorant" });
    await panel.getByRole("radiogroup", { name: "Microphone" }).getByRole("radio", { name: "Off" }).click();
    await page.waitForFunction(async () => (await window.fn8Mock!.readConfig()).games.overrides["C:\\Riot Games\\Valorant"]?.microphone === false);
    expect((await panel.getByText("Buffer restarts").count()) === 0, "9: a new microphone shows Buffer restarts");
    await panel.getByRole("button", { name: "Length", exact: true }).click();
    await page.getByRole("menuitemradio", { name: "60 s" }).click();
    const shown = await panel
      .getByText("Buffer restarts")
      .waitFor({ timeout: 2_000 })
      .then(
        () => true,
        () => false,
      );
    expect(shown, "9: a new length of the game that records shows no Buffer restarts");
    await page.close();
  }

  // 10. Remove of an added program removes its override, and Ctrl+Z gives both back.
  {
    const page = await open();
    await row(page, "osu!.exe").getByRole("button", { name: "More for osu!.exe" }).click();
    await page.getByRole("menuitem", { name: "Settings" }).click();
    const panel = page.getByRole("region", { name: "Settings of osu!.exe" });
    await panel.getByRole("radiogroup", { name: "Discord voice" }).getByRole("radio", { name: "Off" }).click();
    await page.keyboard.press("Escape");
    await row(page, "osu!.exe").locator(".game-custom").waitFor();
    const before = await games(page);
    await page.keyboard.press("Delete");
    await page.locator(".snackbar", { hasText: "Removed" }).waitFor();
    expect(!("osu!.exe" in (await games(page)).overrides), "10: the override of the removed program stays");
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press("Control+z");
    await row(page, "osu!.exe").locator(".game-custom").waitFor();
    expect(JSON.stringify(await games(page)) === JSON.stringify(before), "10: Ctrl+Z does not give the override back");
    await page.close();
  }
} finally {
  await browser.close();
  await server.close();
  clearTimeout(deadline);
}

if (failures.length > 0) {
  console.error(`${failures.length} failure(s):\n${failures.join("\n")}`);
  process.exit(1);
}
console.log(`games-check: ${passed} checks in 10 cases, 0 failures`);
