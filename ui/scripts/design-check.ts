// The design rules of design/v2 on the real app (WP-U2 acceptance 2 and 3).
//
// 1. A self-test: each rule must report one bad input that the script puts
//    into a page. If a rule misses its bad input, the script fails.
// 2. Each screen and state of the app in mock mode, dark and light, at
//    1280 x 800, in headless Edge. The script fails on any of these:
//    - radius: a computed border-radius above 0 px (also in style rules);
//    - color: a UI color with R, G and B not equal (video and canvas excluded);
//    - words: a visible text node of more than 6 words that is not data
//      (data has the attribute data-content);
//    - help: a help glyph whose tooltip is visible by default, does not show
//      on keyboard focus, or has no role="tooltip";
//    - name: a button with no word and no aria-label;
//    - overflow: the page, or a container that must not cut off its
//      content, is wider than its box;
//    - lanes: a sound lane without a named group, a named waveform or exactly
//      one mute toggle with aria-pressed, or with a look that disagrees with
//      aria-pressed (design/v2/spec.md section 13.3);
//    - games: a row of the index of Settings > Games without a name that holds
//      the name it shows, or without exactly 1 switch that is a button, names
//      the game, has a state and looks like that state (spec section 14.12);
//    - queue: a job of the export queue without a state, a name with its clip
//      and its state, the mark of its state, exactly 1 progress bar that shows
//      its value (only while it runs) and exactly 1 Cancel button that names
//      the clip (only while it runs or waits); a queue without a name or
//      outside the window; a Queue button that disagrees with the open queue or
//      with the count of the jobs that run or wait (spec section 15.12);
//    - games-list: an index that has no name, does not scroll, ends below the
//      window or makes a container or the page higher than its box;
//    - versions (design/v2/spec.md section 16.14): a pencil on a size badge
//      without the hidden word Edited (or the reverse), a card that says edited
//      without the pencil, a Save button with no state or that is the primary
//      button in a state other than `save`, a Save meter that disagrees with its
//      percent, Original on or off against the edited version, a Copy button
//      that does not say what the state of Save needs, a job of the wrong kind;
//    - buffer: a top bar whose recorder status and the 3 cells Off, Auto, On
//      disagree: a state, exactly 1 selected cell that is the mode of the group
//      and looks different, Auto selected for the status Auto, no Auto for Off,
//      no Off while the buffer records, a source and the tag Desktop only for
//      the desktop, a name, a symbol, aria-describedby and a title on each cell
//      (design/v2/spec.md sections 17.12 and 21.16);
//    - pc check (design/v2/spec.md section 21.13): a finding with no level, the
//      wrong mark, a name over 22 or a detail over 30 characters, a short text
//      with no title or no whole text for a screen reader, not 1 help glyph, 2
//      buttons or a button with no name; a list with no name or not the most
//      severe level first; counts of Found that are not those of the list; Nothing
//      found next to a finding; Checking or a count before the first result; a
//      Run button that is busy when idle; no time or no network in the tooltip of
//      Last run; a line PC check of the first run with an Info finding, a button,
//      the wrong count or mark, or Next off; a status Restarting or No video with
//      the wrong health, mark or name;
//    - subtitles (design/v2/spec.md section 18.17): a palette with no name or 2
//      checked swatches, a swatch that is not a named radio button of 24 x 24 px
//      or less inside a palette, a lane whose count, names, ends or times
//      disagree, tabs with no selected tab or a panel with another name, a list
//      and a lane with other lines, a picture with another style or size, outside
//      the picture, Word pop without 1 to 3 words and 1 current word, Line with
//      more than 2 rows, a model or job state whose bar, value and figure differ,
//      a row Model with the wrong button, Auto subtitles on with no model, and a
//      subtitles job with a size badge or a name without its target;
//    - logs (design/v2/spec.md section 19.12): a row Logs with no state, not
//      exactly 1 path (none only with Open disabled), a path that breaks the
//      48 character rule, has no title or no whole path for a screen reader or
//      is cut off, no buttons Open and Export with their names, Exporting or a
//      busy button that disagrees with the state, a busy button that is
//      disabled or looks like Open, a tooltip without the privacy rule; a row
//      Last with no state, a word, a mark or a time that is not of its state;
//    - highlights (design/v2/spec.md section 20.14, the rule "mockups:
//      highlights" of design/v2/check.py): the 2 tabs of the lists and the
//      list that shows, a tab that cuts off its text, a label that is not of
//      the 5 forms or not in the name of its card, a card of the list without
//      its label or 1 Keep button or with a star, Expires next (the cell, the
//      dashed frame, the name, the pressed count), the cap meter (bar, value
//      and figure within 2%), the state of each game with its mark, symbol
//      and switch, Save highlights off with a kind or a game (or on with
//      none), the tag of the status (only while a game records, its name and
//      mark), a tag that is not whole, and the highlights lane (name, count,
//      each mark a named button at its time with its word and its line);
//    - console: a console error, a page error or a failed request.
//    The words rule also fails on a source of a game (.game-source) of more
//    than 3 words and on a button of more than 2 words (the one exception is the
//    owner's `Save as new`). The overflow rule also covers the head of the
//    index, each row, each folder cell, the target of a job, and the height of
//    the export panel.
// 3. Side-by-side sheets in scratch/u2/: the app next to each mockup of
//    design/v2/screens/, dark and light. The editor sheets (WP-U3) also go to
//    scratch/u3/sheets/.
//
// Run: bun run design-check. Nothing opens on the desktop: the browser is
// headless and muted, and no state plays sound. Exit code 1 when a check fails.
// DESIGN_CHECK_ONLY=<text> checks only the states whose name has the text, with
// no self-test (for work on a few screens); the full run checks each state.

import { mkdir, readFile, rm } from "node:fs/promises";
import { resolve } from "node:path";

import { chromium, type Browser, type Page } from "playwright-core";
import { createServer } from "vite";

const ROOT = resolve(import.meta.dir, "..");
const OUT = resolve(ROOT, "../scratch/u2");
const OUT_EDITOR = resolve(ROOT, "../scratch/u3/sheets");
const DESIGN = resolve(ROOT, "../design/v2/screenshots");
const WIDTH = 1280;
const HEIGHT = 800;
const TIME_LIMIT_MS = 1_800_000;
/** `DESIGN_CHECK_ONLY`: check only the states whose name has this text, with no self-test. */
const ONLY = process.env.DESIGN_CHECK_ONLY ?? "";
/** The fixed time of the mock data: Friday 4 December 2026, 22:00 in Amsterdam. */
const NOW = new Date("2026-12-04T21:00:00Z");
/** The new clip of the "over" mockup: 21:52:33. */
const NOW_OVER = new Date("2026-12-04T20:52:33Z");
const THEMES = ["dark", "light"] as const;
type Theme = (typeof THEMES)[number];

/** The containers whose content must not be wider than the container (design/v2/check.py). */
const NO_OVERFLOW_X =
  ".topbar, .tab, .status, .toolbar, .statusbar, .sidebar, .nav-item, .card-foot, .card-progress, .editor-header, " +
  ".transport, .panel, .target, .size-meter, .size-meter-format, .export-actions, .action-row, .result, .result-row, " +
  ".setting, .setting-control, .firstrun-body, .firstrun-foot, .choices, .choice, .stepper, .check, .infobar, .snackbar, " +
  ".menu-item, .custom-fields, .keys-list, .badge-size, .btn, .icon-btn, .segmented, .switch, .tip, " +
  ".tools, .tool-group, .tl-head, .lane-row, .speed, .cut-tag, .video-text-tools, .panel-row, " +
  ".game-head, .game-head-end, .game, .exe, .clip-output, .size-meter-none, .statusbar-end, .queue, .queue-head, .queue-head-end, .job, .job-end, .job-target, " +
  ".panel-tabs, .sub-style, .sub-control, .sub-head, .sub-row, .sub-tools, .list-tabs, .list-tab, .thumb-end, .highlight-state, .highlight-game, .cap-meter, " +
  ".spk-row, .spk-block, .spk-voice, .voice-head, .voice, .color-control, .wheel-pop";
/** A label (the source of a game) has 3 words or fewer (design/v2/spec.md section 14.12). */
const LABEL_LIMIT = 3;
const WORD_LIMIT = 6;
/** The button names of 3 words that the owner used (design/v2/check.py `buttonNames`). Each other button has 2 words or fewer. */
const BUTTON_NAMES = ["Save as new"];

const deadline = setTimeout(() => {
  console.error(`Time limit of ${TIME_LIMIT_MS / 1000} s reached.`);
  process.exit(1);
}, TIME_LIMIT_MS);

/** The rules, run in the page. Returns one line for each problem, with the rule name first. */
function pageRules([noOverflowX, wordLimit, width, height, labelLimit, buttonNames]: [string, number, number, number, number, string[]]): string[] {
  const problems = new Set<string>();
  const describe = (element: Element) => {
    const name = typeof element.className === "string" ? element.className : (element.getAttribute("class") ?? "");
    return `<${element.tagName.toLowerCase()}${name ? ` class="${name}"` : ""}>`;
  };
  const RGB = /rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:\s*[,/]\s*([\d.]+))?\s*\)/g;
  const COLOR_PROPERTIES = [
    "color",
    "background-color",
    "border-top-color",
    "border-right-color",
    "border-bottom-color",
    "border-left-color",
    "outline-color",
    "text-decoration-color",
    "caret-color",
    "fill",
    "stroke",
    "background-image",
    "box-shadow",
    "text-shadow",
  ];
  const RADIUS = ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"];
  const isZero = (value: string) => (value.match(/-?\d*\.?\d+/g) ?? ["x"]).every((n) => Number(n) === 0);
  const hue = (value: string) => {
    for (const match of value.matchAll(RGB)) {
      if (match[4] !== undefined && Number(match[4]) === 0) continue;
      if (!(match[1] === match[2] && match[2] === match[3])) return match[0];
    }
    return null;
  };
  // The subtitles on the picture are content of the video (design/v2/spec.md section 18.16), and so is the fill of a color swatch.
  // The color wheel (section 22.19, question 3) is content too: only the fill of its cells and its preview square, in its popover.
  const content = (element: Element) => element.closest("video, canvas, .video-subs") !== null;
  const swatchFill = (element: Element) => element.matches(".sub-colors > .sub-swatch > i");
  const wheelFill = (element: Element, property: string) =>
    (property === "fill" && element.matches(".wheel-pop[role=dialog] .wheel-face > .wheel-cell")) ||
    (property === "background-color" && element.matches(".wheel-pop[role=dialog] .wheel-preview"));

  // Radius and color of each element and its ::before and ::after.
  for (const element of document.body.querySelectorAll("*")) {
    if (element.tagName === "SCRIPT" || element.tagName === "STYLE" || content(element)) continue;
    for (const pseudo of [null, "::before", "::after"]) {
      const style = getComputedStyle(element, pseudo);
      if (pseudo && (style.content === "none" || style.content === "normal")) continue;
      for (const property of RADIUS) {
        const value = style.getPropertyValue(property);
        if (!isZero(value)) problems.add(`radius: ${describe(element)}${pseudo ?? ""} ${property} is ${value}`);
      }
      for (const property of COLOR_PROPERTIES) {
        if (property === "background-color" && pseudo === null && swatchFill(element)) continue;
        if (pseudo === null && wheelFill(element, property)) continue;
        const found = hue(style.getPropertyValue(property));
        if (found) problems.add(`color: ${describe(element)}${pseudo ?? ""} ${property} ${found} has a hue`);
      }
    }
  }
  // Style rules: also the states that the page does not show now (hover, focus, menus).
  const probe = document.createElement("div");
  document.body.appendChild(probe);
  const resolveValue = (property: string, value: string) => {
    probe.style.cssText = "";
    probe.style.setProperty(property, value);
    return getComputedStyle(probe).getPropertyValue(property);
  };
  const checkRules = (rules: CSSRuleList) => {
    for (const rule of rules) {
      if ("cssRules" in rule && !("selectorText" in rule)) {
        checkRules((rule as CSSGroupingRule).cssRules);
        continue;
      }
      if (!(rule instanceof CSSStyleRule)) continue;
      for (const property of rule.style) {
        const value = rule.style.getPropertyValue(property);
        if (property.includes("radius") && !isZero(resolveValue(property, value))) {
          problems.add(`radius: rule '${rule.selectorText}' sets ${property}: ${value}`);
        }
        if (COLOR_PROPERTIES.includes(property) || property.startsWith("--")) {
          const found = hue(property.startsWith("--") ? resolveValue("color", value.trim()) : resolveValue(property, value));
          if (found) problems.add(`color: rule '${rule.selectorText}' sets ${property}: ${value}`);
        }
      }
    }
  };
  for (const sheet of document.styleSheets) checkRules(sheet.cssRules);
  probe.remove();

  // Words: visible text that is not data, not a tooltip, not a key hint.
  const visible = (element: Element) => {
    if (element.closest(".visually-hidden") !== null) return false;
    const style = getComputedStyle(element);
    if (style.display === "none" || style.visibility !== "visible") return false;
    const box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0;
  };
  const countWords = (text: string) => (text.match(/\S+/g) ?? []).filter((word) => /[\p{L}\p{N}]/u.test(word)).length;
  for (const element of document.body.querySelectorAll("*")) {
    if (element.closest("[data-content], [role=tooltip], .hint, .kbd, script, style") !== null || !visible(element)) continue;
    let own = "";
    for (const node of element.childNodes) if (node.nodeType === Node.TEXT_NODE) own += ` ${node.textContent}`;
    if (countWords(own) > wordLimit) {
      problems.add(`words: ${describe(element)} '${own.trim().replace(/\s+/g, " ").slice(0, 60)}' has ${countWords(own)} words`);
    }
  }

  // Help glyphs: a name, keyboard focus, a tooltip hidden until hover or focus.
  for (const glyph of document.body.querySelectorAll<HTMLElement>(".help-glyph")) {
    const where = `${describe(glyph)} '${glyph.getAttribute("aria-label") ?? ""}'`;
    const id = glyph.getAttribute("aria-describedby");
    const tip = id ? document.getElementById(id) : null;
    if (!tip || tip.getAttribute("role") !== "tooltip") {
      problems.add(`help: ${where} has no tooltip with role="tooltip"`);
      continue;
    }
    if (glyph.tabIndex < 0 || (glyph as HTMLButtonElement).disabled) problems.add(`help: ${where} is not reachable by keyboard`);
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    if (visible(tip)) problems.add(`help: ${where}: the tooltip is visible by default`);
    glyph.focus();
    if (document.activeElement !== glyph || !visible(tip)) problems.add(`help: ${where}: the tooltip does not show on keyboard focus`);
    glyph.blur();
  }

  // A button with no word needs an aria-label.
  for (const control of document.body.querySelectorAll("button, a[href], [role=button], [role=menuitem]")) {
    const copy = control.cloneNode(true) as Element;
    for (const part of copy.querySelectorAll(".hint, svg")) part.remove();
    if (countWords(copy.textContent ?? "") > 0) continue;
    if ((control.getAttribute("aria-label") ?? "").trim() === "") problems.add(`name: ${describe(control)} has no word and no aria-label`);
  }
  // A button has 2 words or fewer. The one name of 3 words is the name that the owner used
  // (design/v2/check.py `buttonNames`: `Save as new`). Data, key hints and hidden text do not count.
  for (const control of document.body.querySelectorAll("button, .btn, .icon-btn, [role=button], [role=menuitem]")) {
    if (control.closest("[data-content], [role=tooltip]") !== null || !visible(control)) continue;
    const copy = control.cloneNode(true) as Element;
    for (const part of copy.querySelectorAll("[data-content], [role=tooltip], .hint, .kbd, .visually-hidden, svg")) part.remove();
    const text = (copy.textContent ?? "").trim().replace(/\s+/g, " ");
    if (countWords(text) > 2 && !buttonNames.includes(text)) problems.add(`words: ${describe(control)} the button '${text.slice(0, 60)}' has ${countWords(text)} words, the limit is 2`);
  }

  // Sound lanes (design/v2/spec.md section 13.3): a named group, a named waveform, exactly one mute
  // toggle that is a button with aria-pressed, and the outline look exactly when it is pressed.
  for (const lane of document.querySelectorAll(".lane")) {
    const where = `${describe(lane)} '${lane.getAttribute("aria-label") ?? ""}'`;
    if (lane.getAttribute("role") !== "group" || !(lane.getAttribute("aria-label") ?? "").trim()) problems.add(`lanes: ${where} is not a group with a name`);
    const wave = lane.querySelector("svg.wave");
    if (!wave || wave.getAttribute("role") !== "img" || !(wave.getAttribute("aria-label") ?? "").trim()) problems.add(`lanes: ${where} has no waveform image with a name`);
    const toggles = lane.querySelectorAll(".lane-mute");
    if (toggles.length !== 1) {
      problems.add(`lanes: ${where} has ${toggles.length} mute toggles`);
      continue;
    }
    const toggle = toggles[0];
    const pressed = toggle.getAttribute("aria-pressed");
    if (toggle.tagName !== "BUTTON") problems.add(`lanes: ${where}: the mute toggle is not a button`);
    if (pressed !== "true" && pressed !== "false") problems.add(`lanes: ${where}: the mute toggle has no aria-pressed`);
    const peak = lane.querySelector(".wave-peak");
    if (peak && (getComputedStyle(peak).fill === "none") !== (pressed === "true")) problems.add(`lanes: ${where}: the waveform look does not match aria-pressed`);
  }
  for (const part of document.querySelectorAll("svg.wave, .lane-mute")) {
    if (!part.closest(".lane")) problems.add(`lanes: ${describe(part)} is outside a lane`);
  }

  // The index of Settings > Games (design/v2/spec.md section 14.12).
  const nameOf = (element: Element) => (element.getAttribute("aria-label") ?? "").trim();
  for (const game of document.querySelectorAll(".game")) {
    const name = (game.querySelector(".game-name")?.textContent ?? "").trim();
    const where = `${describe(game)} '${name}'`;
    if (name === "") problems.add(`games: ${where}: the game shows no name (.game-name)`);
    if (nameOf(game) === "") problems.add(`games: ${where}: the game has no accessible name (aria-label)`);
    else if (name !== "" && !nameOf(game).includes(name)) problems.add(`games: ${where}: the accessible name '${nameOf(game)}' does not contain the name of the game`);
    const source = (game.querySelector(".game-source")?.textContent ?? "").trim();
    if (countWords(source) > labelLimit) problems.add(`words: ${where}: the source '${source}' is not a label of ${labelLimit} words or fewer`);
    const toggles = game.querySelectorAll(".game-toggle");
    if (toggles.length !== 1) {
      problems.add(`games: ${where}: a game must have 1 switch, this game has ${toggles.length}`);
      continue;
    }
    const toggle = toggles[0];
    if (toggle.tagName !== "BUTTON") problems.add(`games: ${where}: the switch is not a button`);
    if (name === "" || !nameOf(toggle).includes(name)) problems.add(`games: ${where}: the switch '${nameOf(toggle)}' does not name the game`);
    const state = toggle.getAttribute("aria-checked") ?? toggle.getAttribute("aria-pressed");
    if (state !== "true" && state !== "false") {
      problems.add(`games: ${where}: the switch has no state (aria-checked or aria-pressed, "true" or "false")`);
      continue;
    }
    const on = toggle.querySelector(".switch-cell--on");
    const off = toggle.querySelector(".switch-cell--off");
    if (on === null || off === null) {
      problems.add(`games: ${where}: the switch does not have the 2 cells Off and On`);
      continue;
    }
    const weight = (cell: Element) => Number(getComputedStyle(cell).fontWeight);
    const shown = weight(on) > weight(off) ? "true" : weight(off) > weight(on) ? "false" : "";
    if (shown !== state) problems.add(`games: ${where}: the look of the switch does not show its state (${state === "true" ? "on" : "off"})`);
  }
  for (const toggle of document.querySelectorAll(".game-toggle")) {
    if (toggle.closest(".game") === null) problems.add(`games: ${describe(toggle)}: a game switch is outside a game`);
  }
  for (const list of document.querySelectorAll(".game-list")) {
    const where = describe(list);
    const count = list.querySelectorAll(".game").length;
    if (nameOf(list) === "") problems.add(`games-list: ${where}: the game list has no accessible name (aria-label)`);
    const overflow = getComputedStyle(list).overflowY;
    if (overflow !== "auto" && overflow !== "scroll") problems.add(`games-list: ${where}: the game list does not scroll (overflow-y is ${overflow})`);
    const bottom = Math.round(list.getBoundingClientRect().bottom);
    if (bottom > height) problems.add(`games-list: ${where}: ${count} games end at ${bottom} px in a window of ${height} px`);
    for (let parent = list.parentElement; parent !== null; parent = parent.parentElement) {
      if (parent.scrollHeight > parent.clientHeight + 1) {
        problems.add(`games-list: ${where}: ${count} games make ${describe(parent)} ${parent.scrollHeight} px high in a box of ${parent.clientHeight} px: the list must scroll, not the page`);
        break;
      }
    }
  }
  // The export queue (design/v2/spec.md section 15.12): a state, a name and a mark for each job, the controls of its state,
  // and a Queue button that agrees with the list.
  const JOB_MARKS: Record<string, string> = { running: "Running", queued: "Waiting", done: "OK", failed: "Failed", cancelled: "Cancelled" };
  for (const job of document.querySelectorAll(".job")) {
    const name = (job.querySelector(".job-name")?.textContent ?? "").trim();
    const where = `${describe(job)} '${name}'`;
    const state = job.getAttribute("data-state") ?? "";
    if (name === "") problems.add(`queue: ${where}: the job shows no name (.job-name)`);
    if (!(state in JOB_MARKS)) {
      problems.add(`queue: ${where}: the job has no state (data-state: running, queued, done, failed or cancelled)`);
      continue;
    }
    const label = nameOf(job);
    if (name === "" || !label.includes(name) || !label.includes(state)) problems.add(`queue: ${where}: the accessible name '${label}' does not contain the name and the state of the job (${state})`);
    const marks = job.querySelectorAll(".mark");
    if (marks.length !== 1 || marks[0].getAttribute("aria-label") !== JOB_MARKS[state]) problems.add(`queue: ${where}: the mark does not show the state (${state})`);
    const bars = job.querySelectorAll("[role=progressbar]");
    if ((state === "running") !== (bars.length === 1)) problems.add(`queue: ${where}: only a job that runs has a progress bar, and it has 1 (${state}, ${bars.length})`);
    for (const bar of bars) {
      const value = Number(bar.getAttribute("aria-valuenow"));
      const fill = bar.querySelector(".progress-fill");
      const shown = fill === null || bar.clientWidth === 0 ? Number.NaN : (fill.getBoundingClientRect().width / bar.clientWidth) * 100;
      if (!(value >= 0 && value <= 100) || !(Math.abs(shown - value) <= 2)) problems.add(`queue: ${where}: the progress bar shows ${Math.round(shown)}% and its value is ${value}`);
    }
    const cancels = job.querySelectorAll(".job-cancel");
    if ((state === "running" || state === "queued") !== (cancels.length === 1)) {
      problems.add(`queue: ${where}: a job that runs or waits has 1 Cancel button, a finished job has none (${state}, ${cancels.length})`);
    }
    for (const cancel of cancels) {
      if (cancel.tagName !== "BUTTON" || name === "" || !nameOf(cancel).includes(name)) problems.add(`queue: ${where}: the Cancel button '${nameOf(cancel)}' is not a button that names the clip`);
    }
  }
  const queues = [...document.querySelectorAll(".queue")];
  for (const queue of queues) {
    const where = describe(queue);
    if (queue.getAttribute("role") !== "dialog" || nameOf(queue) === "") problems.add(`queue: ${where}: the queue has no accessible name (role="dialog" with an aria-label)`);
    const list = queue.querySelector(".job-list");
    if (list !== null && nameOf(list) === "") problems.add(`queue: ${where}: the list of the jobs has no accessible name (aria-label)`);
    const box = queue.getBoundingClientRect();
    if (box.left < 0 || box.top < 0 || box.right > width || box.bottom > height) problems.add(`queue: ${where}: the queue is not inside the window`);
  }
  for (const button of document.querySelectorAll(".queue-btn")) {
    const where = describe(button);
    const expanded = button.getAttribute("aria-expanded");
    if (button.tagName !== "BUTTON" || nameOf(button) === "") problems.add(`queue: ${where}: the Queue button is not a button with an accessible name`);
    if (expanded !== (queues.length > 0 ? "true" : "false")) problems.add(`queue: ${where}: aria-expanded is ${expanded}, and the queue is ${queues.length > 0 ? "open" : "closed"}`);
    const count = button.querySelector(".queue-count");
    if (queues.length > 0) {
      const todo = document.querySelectorAll('.job[data-state="running"], .job[data-state="queued"]').length;
      const shown = count === null ? 0 : Number(count.textContent);
      if (shown !== todo) problems.add(`queue: ${where}: the Queue button shows ${shown} jobs, and ${todo} jobs run or wait`);
    }
  }
  // Clip versions (design/v2/spec.md section 16.14, the rule of design/v2/check.py): the pencil of
  // an edited version, the states of Save and Copy, the kind of a job.
  for (const badge of document.querySelectorAll(".badge-size")) {
    const pencil = badge.querySelector(".badge-edit") !== null;
    const says = /\bEdited\b/.test(badge.querySelector(".visually-hidden")?.textContent ?? "");
    if (pencil !== says) problems.add(`versions: ${describe(badge)} '${(badge.textContent ?? "").trim()}': the pencil cell and the hidden word 'Edited' do not agree (${pencil ? "a pencil" : "no pencil"})`);
  }
  for (const card of document.querySelectorAll(".clip-card")) {
    const badge = card.querySelector(".badge-size");
    if (badge === null) continue;
    const pencil = badge.querySelector(".badge-edit") !== null;
    if (pencil !== /, edited\b/.test(nameOf(card))) problems.add(`versions: ${describe(card)}: the accessible name '${nameOf(card)}' and the pencil of the size badge do not agree (${pencil ? "a pencil" : "no pencil"})`);
  }
  const SAVE_STATES = ["save", "none", "saved", "queued", "running"];
  for (const save of document.querySelectorAll<HTMLButtonElement>(".save-btn")) {
    const state = save.getAttribute("data-state") ?? "";
    const where = `${describe(save)} '${nameOf(save)}'`;
    if (!SAVE_STATES.includes(state)) {
      problems.add(`versions: ${where}: the Save button has no state (data-state: save, none, saved, queued or running)`);
      continue;
    }
    const primary = save.classList.contains("btn--primary") && !save.disabled && save.getAttribute("aria-disabled") !== "true";
    if ((state === "save") !== primary) problems.add(`versions: ${where}: only Save with edits that are not saved is the primary button and takes a click (${state})`);
    if (state === "running") {
      const meter = save.querySelector(".queue-meter");
      const fill = save.querySelector(".queue-meter-fill");
      const percent = Number((nameOf(save).match(/(\d+)%/) ?? [])[1]);
      const shown = meter === null || fill === null || meter.clientWidth === 0 ? Number.NaN : (fill.getBoundingClientRect().width / meter.clientWidth) * 100;
      if (!(Math.abs(shown - percent) <= 2)) problems.add(`versions: ${where}: the meter of Save shows ${Math.round(shown)}% and its name says ${percent}%`);
    }
    const editor = save.closest(".editor");
    if (editor === null) continue;
    const edited = editor.querySelector(".editor-header .badge-edit") !== null;
    const original = editor.querySelector<HTMLButtonElement>("button.original-btn");
    if (original === null) problems.add(`versions: ${where}: the panel has no Original button (button.original-btn)`);
    else if (original.disabled === edited) problems.add(`versions: ${where}: Original is ${original.disabled ? "off" : "on"}, and the clip has ${edited ? "an" : "no"} edited version`);
    if (state === "saved" && !edited) problems.add(`versions: ${where}: the button says Saved, and the size badge of the header has no pencil`);
    if (state === "none" && edited) problems.add(`versions: ${where}: the button has nothing to save, and the clip has an edited version`);
    const copy = editor.querySelector(".editor-header button.copy-btn");
    if (copy === null) {
      problems.add(`versions: ${where}: the header has no Copy button (button.copy-btn)`);
      continue;
    }
    const copies = copy.getAttribute("data-copies");
    const want = state === "saved" ? "edited" : state === "none" ? "original" : "save";
    if (copies !== want) problems.add(`versions: ${where}: Copy says '${copies}', and the state of Save (${state}) needs '${want}' (data-copies)`);
    const busy = copy.getAttribute("aria-busy") === "true";
    if (busy && state !== "queued" && state !== "running") problems.add(`versions: ${where}: Copy waits for a Save job, and Save is not queued or running (${state})`);
    if (!busy && (copy.querySelector("svg") !== null) !== (copies !== "original")) problems.add(`versions: ${where}: the pencil of Copy shows only when Copy gives the edited clip ('${copies}')`);
  }
  for (const job of document.querySelectorAll(".job[data-kind]")) {
    const kind = job.getAttribute("data-kind");
    const label = nameOf(job);
    const where = `${describe(job)} '${label}'`;
    if (kind === "subtitles") continue;
    if (kind !== "save" && kind !== "new") {
      problems.add(`versions: ${where}: the kind of the job is '${kind}' (data-kind: save, new or subtitles)`);
      continue;
    }
    if ((kind === "new") !== (job.querySelector(".kind-tag") !== null)) problems.add(`versions: ${where}: only a Save as new job has the tag New (${kind})`);
    if (!label.includes("Save") || label.includes("Save as new") !== (kind === "new")) problems.add(`versions: ${where}: the accessible name does not say ${kind === "new" ? "Save as new" : "Save"}`);
    const badge = job.querySelector(".badge-size");
    if (badge !== null && (badge.querySelector(".badge-edit") !== null) !== (kind === "save")) {
      problems.add(`versions: ${where}: the size badge of a done Save has the pencil, and the badge of a new clip has none (${kind})`);
    }
  }
  // The buffer mode (design/v2/spec.md sections 17.12 and 21.16): the recorder status and the 3 cells Off, Auto, On of a top bar agree.
  const BUFFER_STATES = ["off", "auto", "buffering", "saving", "error"];
  const BUFFER_MODES = ["Off", "Auto", "On"];
  for (const bar of document.querySelectorAll(".topbar")) {
    const status = bar.querySelector(".status");
    const cells = bar.querySelector(".buffer-mode");
    if (status === null || cells === null) continue; // the top bar of the first run
    const state = status.getAttribute("data-state");
    const mode = cells.getAttribute("data-mode");
    if (state === null && mode === null) continue; // no recorder runs: Not running or Restarting, and no cell is selected
    const full = nameOf(status);
    const where = `${describe(status)} '${full}'`;
    if (state === null || !BUFFER_STATES.includes(state)) {
      problems.add(`buffer: ${where}: the status has no state (data-state: off, auto, buffering, saving or error)`);
      continue;
    }
    const group = cells.querySelector('[role="radiogroup"]');
    const radios = group === null ? [] : [...group.querySelectorAll('[role="radio"]')];
    if (group === null || radios.map((radio) => (radio.textContent ?? "").trim()).join() !== BUFFER_MODES.join()) {
      problems.add(`buffer: ${where}: the Buffer cells are not a group of the 3 cells Off, Auto and On`);
      continue;
    }
    const checked = radios.filter((radio) => radio.getAttribute("aria-checked") === "true");
    if (checked.length !== 1 || (checked[0].textContent ?? "").trim().toLowerCase() !== mode) {
      problems.add(`buffer: ${where}: 1 cell is selected, and it is the mode of the group (data-mode: ${mode})`);
      continue;
    }
    // The selected cell is inverse: its look differs from each other cell.
    const look = (cell: Element) => {
      const style = getComputedStyle(cell);
      return `${style.backgroundColor}|${style.color}|${style.fontWeight}`;
    };
    if (radios.some((radio) => radio !== checked[0] && look(radio) === look(checked[0]))) {
      problems.add(`buffer: ${where}: the look of the cells does not show the selected cell (${mode})`);
    }
    const records = state === "buffering" || state === "saving";
    if (state === "auto" && mode !== "auto") problems.add(`buffer: ${where}: the status says Auto, and the selected cell is ${mode}`);
    if (state === "off" && mode === "auto") problems.add(`buffer: ${where}: the status says Off, and the selected cell is Auto`);
    if (records && mode === "off") problems.add(`buffer: ${where}: the buffer records, and the selected cell is Off`);
    if (state === "auto" && !/^Auto\b/.test(full)) problems.add(`buffer: ${where}: the name of the status does not say Auto`);
    if (state === "off" && !/^Off\b/.test(full)) problems.add(`buffer: ${where}: the name of the status does not say Off`);
    const source = status.getAttribute("data-source");
    if (records !== (source === "game" || source === "desktop")) {
      problems.add(`buffer: ${where}: a status that records has a source (data-source: game or desktop), and each other status has none (${state}, ${source})`);
    }
    const tag = status.querySelector(".kind-tag") !== null;
    if (tag !== (state === "buffering" && source === "desktop")) {
      problems.add(`buffer: ${where}: only a buffer that records the desktop has the tag Desktop (${source}, ${tag ? "a tag" : "no tag"})`);
    }
    if (source === "desktop" && !/desktop/i.test(full)) problems.add(`buffer: ${where}: the name of the status does not say that the desktop records`);
    if (status.querySelector("svg") === null) problems.add(`buffer: ${where}: the status has no symbol`);
    if (status.id === "" || group.getAttribute("aria-describedby") !== status.id) {
      problems.add(`buffer: ${where}: the Buffer cells do not point to the status (aria-describedby)`);
    }
    if (radios.some((radio) => (radio.getAttribute("title") ?? "").trim() === "")) problems.add(`buffer: ${where}: a cell does not say what its mode does (title)`);
  }
  // Subtitles (design/v2/spec.md section 18.17): the palettes, the lane, the tabs, the list, the style, the picture, the model, the job.
  const box = (element: Element) => element.getBoundingClientRect();
  for (const palette of document.querySelectorAll(".sub-colors")) {
    const where = `${describe(palette)} '${nameOf(palette)}'`;
    const swatches = [...palette.querySelectorAll<HTMLButtonElement>(".sub-swatch")];
    if (nameOf(palette) === "" || palette.getAttribute("role") !== "radiogroup") problems.add(`subtitles: ${where}: a palette is not a radio group with a name`);
    if (swatches.filter((s) => s.getAttribute("aria-checked") === "true").length > 1) problems.add(`subtitles: ${where}: a palette has 2 checked swatches`);
    if (palette.getAttribute("aria-disabled") === "true" && swatches.some((s) => !s.disabled)) problems.add(`subtitles: ${where}: the palette is off, and a swatch takes a click`);
  }
  for (const swatch of document.querySelectorAll(".sub-swatch")) {
    const where = `${describe(swatch)} '${nameOf(swatch)}'`;
    if (swatch.closest(".sub-colors") === null) problems.add(`subtitles: ${where}: a swatch is outside a palette`);
    const state = swatch.getAttribute("aria-checked");
    if (swatch.getAttribute("role") !== "radio" || nameOf(swatch) === "" || (state !== "true" && state !== "false")) problems.add(`subtitles: ${where}: a swatch is not a radio button with a name and a state`);
    if (box(swatch).width > 24 || box(swatch).height > 24) problems.add(`subtitles: ${where}: a swatch is ${Math.round(box(swatch).width)} x ${Math.round(box(swatch).height)} px, the limit is 24 x 24 px`);
  }
  const lane = document.querySelector(".tl-row--subs");
  const bars = [...document.querySelectorAll(".sub-bar")];
  const laneSelected = bars.findIndex((bar) => bar.classList.contains("is-selected"));
  if (lane !== null) {
    const where = describe(lane);
    if (lane.getAttribute("role") !== "group" || nameOf(lane) === "") problems.add(`subtitles: ${where}: the subtitle lane is not a group with a name`);
    const count = Number(lane.querySelector(".tl-head-data")?.textContent);
    if (count !== bars.length) problems.add(`subtitles: ${where}: the head says ${count} lines, and the lane has ${bars.length} bars`);
    // 2 lines of 2 speakers can show at the same time (spec section 22.8 rule 10): their bars have half the height, so they
    // do not lie on each other. 2 bars that lie on each other are 2 lines that overlap.
    bars.forEach((bar, index) => {
      if (nameOf(bar) === "") problems.add(`subtitles: ${describe(bar)}: a bar of the lane has no name`);
      for (const other of bars.slice(0, index)) {
        const across = Math.min(box(bar).right, box(other).right) - Math.max(box(bar).left, box(other).left);
        const down = Math.min(box(bar).bottom, box(other).bottom) - Math.max(box(bar).top, box(other).top);
        if (across > 1 && down > 0) problems.add(`subtitles: ${describe(bar)} '${nameOf(bar)}': 2 lines overlap in time`);
      }
    });
    const selected = bars.filter((bar) => bar.classList.contains("is-selected")).length;
    if (selected > 1) problems.add(`subtitles: ${where}: ${selected} bars are selected`);
    const ends = lane.querySelectorAll(".sub-end[role=slider]").length;
    if (ends !== (selected === 1 ? 2 : 0)) problems.add(`subtitles: ${where}: the lane has ${ends} ends of a line, and ${selected} selected bars`);
  }
  for (const tabs of document.querySelectorAll(".panel-tabs")) {
    const chosen = [...tabs.querySelectorAll('[role="tab"][aria-selected="true"]')];
    if (chosen.length !== 1) {
      problems.add(`subtitles: ${describe(tabs)}: the tabs have ${chosen.length} selected tabs`);
      continue;
    }
    const panel = tabs.closest(".panel");
    const tab = (chosen[0].textContent ?? "").trim();
    if (panel !== null && nameOf(panel) !== tab) problems.add(`subtitles: ${describe(panel)}: the panel is named '${nameOf(panel)}', and the selected tab is ${tab}`);
    if (panel !== null && tab === "Export" && panel.querySelector(".sub-style, .sub-list, .sub-job") !== null) problems.add(`subtitles: ${describe(panel)}: the panel shows Subtitles while the tab Export is selected`);
  }
  const list = document.querySelector(".sub-list");
  if (list !== null && lane !== null) {
    const rows = [...list.querySelectorAll('[role="option"]')];
    if (rows.length !== bars.length) problems.add(`subtitles: ${describe(list)}: the list has ${rows.length} lines, and the lane has ${bars.length}`);
    const listSelected = rows.findIndex((row) => row.getAttribute("aria-selected") === "true");
    if (listSelected !== laneSelected) problems.add(`subtitles: ${describe(list)}: the selected line is ${listSelected + 1} in the list and ${laneSelected + 1} in the lane`);
  }
  const styleGroup = document.querySelector(".sub-style");
  const kindOfPanel = styleGroup?.getAttribute("data-style") ?? null;
  if (styleGroup !== null) {
    if (kindOfPanel !== "line" && kindOfPanel !== "pop") problems.add(`subtitles: ${describe(styleGroup)}: the style is '${kindOfPanel}', not Line or Word pop`);
    const highlight = styleGroup.querySelector('.sub-colors[aria-label="Highlight"]');
    if (highlight !== null && (highlight.getAttribute("aria-disabled") === "true") !== (kindOfPanel === "line")) problems.add(`subtitles: ${describe(highlight)}: Highlight is ${kindOfPanel === "line" ? "on for Line" : "off for Word pop"}`);
  }
  for (const subs of document.querySelectorAll(".video-subs")) {
    const where = describe(subs);
    const kind = subs.getAttribute("data-style");
    if (kind !== "line" && kind !== "pop") {
      problems.add(`subtitles: ${where}: the subtitles on the picture have no style (data-style)`);
      continue;
    }
    if (kindOfPanel !== null && kind !== kindOfPanel) problems.add(`subtitles: ${where}: the picture shows ${kind}, and the panel says ${kindOfPanel}`);
    const size = document.querySelector('.sub-style .segmented[aria-label="Size"] [aria-checked="true"]')?.textContent?.trim();
    if (size !== undefined && subs.getAttribute("data-size") !== size) problems.add(`subtitles: ${where}: the picture shows the size ${subs.getAttribute("data-size")}, and the panel says ${size}`);
    const area = subs.closest(".picture")?.querySelector(".crop-frame") ?? subs.closest(".picture");
    if (area === null || area === undefined) problems.add(`subtitles: ${where}: the subtitles are outside a picture`);
    else {
      const outer = box(area);
      const inner = box(subs);
      if (inner.left < outer.left - 1 || inner.right > outer.right + 1 || inner.top < outer.top - 1 || inner.bottom > outer.bottom + 1) problems.add(`subtitles: ${where}: the subtitles are not inside the picture (or the crop frame)`);
    }
    if (kind === "pop") {
      const words = subs.querySelectorAll("span").length;
      const now = subs.querySelectorAll(".is-now").length;
      if (words < 1 || words > 3 || now !== 1) problems.add(`subtitles: ${where}: Word pop shows ${words} words with ${now} current words (1 to 3 words, 1 current word)`);
    } else if (subs.querySelectorAll("br").length > 1) problems.add(`subtitles: ${where}: Line shows ${subs.querySelectorAll("br").length + 1} rows, the limit is 2`);
  }
  for (const job of document.querySelectorAll(".sub-job")) {
    const where = describe(job);
    const state = job.getAttribute("data-state") ?? "";
    if (!["none", "downloading", "running", "queued"].includes(state)) {
      problems.add(`subtitles: ${where}: a state of the model or of the job has no state (data-state)`);
      continue;
    }
    const progress = job.querySelectorAll("[role=progressbar]");
    const moves = state === "downloading" || state === "running";
    if (progress.length !== (moves ? 1 : 0)) problems.add(`subtitles: ${where}: ${progress.length} progress bars while the state is ${state}`);
    for (const bar of progress) {
      const value = Number(bar.getAttribute("aria-valuenow"));
      const fill = bar.querySelector(".progress-fill");
      const shown = fill === null || bar.clientWidth === 0 ? Number.NaN : (box(fill).width / bar.clientWidth) * 100;
      // `~84%`: the voice split gives an estimate of its progress (WP-SB4), and the figure says so.
      const figure = Number((job.querySelector(".size-meter-figure")?.textContent ?? "").replace(/[~%]/g, ""));
      if (!(Math.abs(shown - value) <= 2) || !(Math.abs(figure - value) <= 2)) problems.add(`subtitles: ${where}: the bar shows ${Math.round(shown)}%, its value is ${value} and the figure says ${figure}%`);
    }
  }
  const model = document.querySelector("[data-model]");
  if (model !== null) {
    const state = model.getAttribute("data-model");
    const want = state === "downloading" ? "Cancel" : state === "ready" ? "Remove" : "Download";
    const buttons = [...model.querySelectorAll(".setting-control button")].map((b) => (b.textContent ?? "").trim());
    if (buttons.length !== 1 || buttons[0] !== want) problems.add(`subtitles: ${describe(model)}: the row Model has the buttons [${buttons.join(", ")}], and its state ${state} has 1 button ${want}`);
    if ((model.querySelector("[role=progressbar]") !== null) !== (state === "downloading")) problems.add(`subtitles: ${describe(model)}: a progress bar in the state ${state}`);
    const auto = document.querySelector<HTMLInputElement>('[data-auto-subtitles] input[role="switch"]');
    if (auto !== null && state !== "ready" && (auto.checked || !auto.disabled)) problems.add(`subtitles: Auto subtitles is ${auto.checked ? "on" : "not disabled"} while the model is not ready`);
  }
  for (const job of document.querySelectorAll('.job[data-kind="subtitles"]')) {
    const where = `${describe(job)} '${nameOf(job)}'`;
    const target = (job.querySelector(".job-target")?.textContent ?? "").trim();
    if (target !== "Subtitles" && target !== "Auto subtitles" && target !== "Split voices") problems.add(`subtitles: ${where}: a subtitles job has the target '${target}'`);
    else if (!nameOf(job).includes(`, ${target},`)) problems.add(`subtitles: ${where}: the name of a subtitles job does not say its target`);
    if (job.querySelector(".badge-size, .kind-tag") !== null) problems.add(`subtitles: ${where}: a subtitles job makes no clip, so it has no size badge and no tag`);
  }
  // Speakers (design/v2/spec.md section 22.16, the rule "mockups: speakers" of design/v2/check.py): the speaker lanes of the
  // workspace, the row of the video, the heights, the list, the filter, the tools row, the speaker of the panel, the picture,
  // the row Voice model and the list Voices. The color wheel (section 22.19, question 3): its popover and its keys.
  const SPEAKER_LIMIT = 7;
  const WORKSPACE_LIMIT = 252;
  const PLAYER_LIMIT = 160;
  const laneOf = (bar: Element) => bar.closest(".tl-row--speaker")?.getAttribute("data-speaker") ?? "";
  for (const timeline of document.querySelectorAll(".timeline--workspace")) {
    const where = describe(timeline);
    const lanes = [...timeline.querySelectorAll(".tl-row--speaker")];
    if (lanes.length < 1 || lanes.length > SPEAKER_LIMIT) problems.add(`speakers: ${where}: the workspace has ${lanes.length} speaker lanes, it has 1 to ${SPEAKER_LIMIT}`);
    const count = timeline.querySelector(".tl-row--ruler .tl-head [data-content]");
    if (count === null || Number(count.textContent) !== lanes.length) problems.add(`speakers: ${where}: the head shows ${count?.textContent?.trim() ?? "no count"}, and the workspace has ${lanes.length} speaker lanes`);
    let last = 0;
    for (const lane of lanes) {
      const number = Number(lane.getAttribute("data-speaker"));
      const laneWhere = `${describe(lane)} '${nameOf(lane)}'`;
      if (lane.getAttribute("role") !== "group" || nameOf(lane) === "") problems.add(`speakers: ${laneWhere}: a speaker lane has no accessible name (role="group" with an aria-label)`);
      if (!(number >= 1 && number <= SPEAKER_LIMIT) || number <= last) problems.add(`speakers: ${laneWhere}: the lanes are in the order of their numbers ('${number}' after ${last})`);
      last = Math.max(last, number);
      const cell = lane.querySelector(".tl-head .spk-cell");
      if (cell === null || Number(cell.textContent) !== number) problems.add(`speakers: ${laneWhere}: the head does not show the number ${number} of the speaker`);
      const name = lane.querySelector(".tl-head .spk-name, .tl-head .spk-rename");
      if (name === null || (name.matches(".spk-name") && (name.textContent ?? "").trim() === "")) problems.add(`speakers: ${laneWhere}: the head shows no name`);
      const folds = [...lane.querySelectorAll(".tl-head .fold-btn")];
      const open = lane.classList.contains("is-unfolded");
      if (folds.length !== 1 || folds[0].tagName !== "BUTTON" || folds[0].getAttribute("aria-expanded") !== String(open)) problems.add(`speakers: ${laneWhere}: a lane has 1 fold button with the state of the lane`);
      if (Math.abs(box(lane).height - (open ? 44 : 24)) > 1) problems.add(`speakers: ${laneWhere}: ${open ? "an unfolded" : "a folded"} lane is ${open ? 44 : 24} px high (${Math.round(box(lane).height)} px)`);
      const laneBars = [...lane.querySelectorAll(".sub-bar")];
      const hides = [...lane.querySelectorAll(".tl-head .spk-hide")];
      const pressed = hides.length === 1 ? hides[0].getAttribute("aria-pressed") : null;
      if (hides.length !== 1 || hides[0].tagName !== "BUTTON" || nameOf(hides[0]) === "" || (pressed !== "true" && pressed !== "false")) {
        problems.add(`speakers: ${laneWhere}: a lane has 1 hide toggle: a button with a name and a pressed state`);
      } else {
        const outlines = laneBars.filter((bar) => {
          const style = getComputedStyle(bar);
          return bar.classList.contains("is-off") && style.borderTopStyle === "dashed" && /^rgba\(.*, 0\)$|^transparent$/.test(style.backgroundColor);
        }).length;
        if ((pressed === "true") !== lane.classList.contains("is-hidden") || (pressed === "true" && outlines !== laneBars.length)) {
          problems.add(`speakers: ${laneWhere}: the bars do not show the state of the hide toggle (hidden: each bar is a dashed outline with no fill)`);
        }
      }
      if (laneBars.length === 0) problems.add(`speakers: ${laneWhere}: a speaker with no line has no lane`);
      laneBars.forEach((bar, index) => {
        if (bar.tagName !== "BUTTON" || nameOf(bar) === "" || !bar.hasAttribute("data-line")) problems.add(`speakers: ${laneWhere}: a line is not a button with a name and its number`);
        for (const other of laneBars.slice(0, index)) {
          if (Math.min(box(bar).right, box(other).right) - Math.max(box(bar).left, box(other).left) > 1) problems.add(`speakers: ${laneWhere}: 2 lines of one speaker overlap in time ('${nameOf(bar)}')`);
        }
      });
    }
    const chosen = [...timeline.querySelectorAll(".tl-row--speaker .sub-bar.is-selected")];
    const ends = timeline.querySelectorAll(".sub-end").length;
    const moves = chosen.some((bar) => bar.classList.contains("is-moving"));
    if (chosen.length > 1 || ends !== (chosen.length === 1 && !moves ? 2 : 0)) problems.add(`speakers: ${where}: 1 line at most is selected, and only it has 2 ends (${chosen.length} selected, ${ends} ends)`);
    const clip = timeline.querySelector(".tl-row--clip");
    const folded = timeline.getAttribute("data-clip-lanes") === "folded";
    const sound = timeline.querySelectorAll(".lane").length;
    const clipFold = clip?.querySelector(".fold-btn") ?? null;
    if (clip === null || clipFold === null || clipFold.getAttribute("aria-expanded") !== String(!folded)) {
      problems.add(`speakers: ${where}: the row of the video has a fold button with the state of the video and the sound lanes (data-clip-lanes)`);
    } else if (folded ? sound !== 0 || box(clip).height > 24 : sound === 0) {
      problems.add(`speakers: ${where}: folded, the video and the sound lanes are 1 row of 24 px at most, and unfolded, the sound lanes show (${sound} sound lanes)`);
    }
    const editor = timeline.closest(".editor");
    if (editor !== null) {
      if (folded && lanes.every((lane) => !lane.classList.contains("is-unfolded")) && box(timeline).height > WORKSPACE_LIMIT + 1) {
        problems.add(`speakers: ${where}: the folded workspace is ${Math.round(box(timeline).height)} px high, the limit is ${WORKSPACE_LIMIT} px`);
      }
      const player = editor.querySelector(".player");
      if (player !== null && box(player).height < PLAYER_LIMIT - 1) problems.add(`speakers: ${where}: the player is ${Math.round(box(player).height)} px high, the limit is ${PLAYER_LIMIT} px`);
    }
  }
  for (const editor of document.querySelectorAll(".editor")) {
    const timeline = editor.querySelector(".timeline--workspace");
    if (timeline === null) continue;
    const where = describe(timeline);
    const panel = editor.querySelector(".panel");
    if (panel === null || panel.getAttribute("aria-label") !== "Subtitles") problems.add(`speakers: ${where}: the workspace shows only while the tab Subtitles shows`);
    const mode = document.querySelector(".statusbar-mode");
    if (mode !== null && (mode.textContent ?? "").trim() !== "Subtitles") problems.add(`speakers: ${where}: the status bar says '${(mode.textContent ?? "").trim()}' in the workspace Subtitles`);
    const laneBars = [...timeline.querySelectorAll(".tl-row--speaker .sub-bar")];
    const byLine = new Map(laneBars.map((bar) => [bar.getAttribute("data-line"), bar]));
    const selectedBar = laneBars.find((bar) => bar.classList.contains("is-selected")) ?? null;
    const lineList = editor.querySelector(".sub-list");
    if (lineList !== null) {
      const rows = [...lineList.querySelectorAll(".sub-row")];
      const by = editor.querySelector(".spk-filter")?.getAttribute("data-filter") ?? "0";
      for (const row of rows) {
        const line = row.getAttribute("data-line");
        const bar = byLine.get(line);
        const cell = row.querySelector(".spk-cell");
        const speaker = row.getAttribute("data-speaker") ?? "";
        if (bar === undefined || laneOf(bar) !== speaker || cell === null || (cell.textContent ?? "").trim() !== speaker) {
          problems.add(`speakers: ${describe(lineList)}: the row of line ${line} shows the speaker '${cell?.textContent?.trim() ?? ""}', and its bar is in the lane '${bar === undefined ? "" : laneOf(bar)}'`);
        }
        if (Number(by) > 0 && speaker !== by) problems.add(`speakers: ${describe(lineList)}: the list shows the lines of speaker ${by}, and it has a line of speaker ${speaker}`);
        if (by === "-1" && row.querySelector(".spk-cell.is-unsure") === null && !row.classList.contains("is-off")) problems.add(`speakers: ${describe(lineList)}: the filter Unsure shows line ${line}, a line that is sure`);
      }
      const expected = Number(by) > 0 ? laneBars.filter((bar) => laneOf(bar) === by).length : by === "0" ? laneBars.length : rows.length;
      if (rows.length !== expected) problems.add(`speakers: ${describe(lineList)}: the list has ${rows.length} lines, and the lanes have ${expected}`);
      const row = rows.find((item) => item.getAttribute("aria-selected") === "true");
      const rowLine = row?.getAttribute("data-line") ?? "";
      const barLine = selectedBar?.getAttribute("data-line") ?? "";
      const listed = rows.some((item) => item.getAttribute("data-line") === barLine);
      if (rowLine !== (listed ? barLine : "")) problems.add(`speakers: ${describe(lineList)}: line '${rowLine}' is selected in the list, and line '${barLine}' in the lanes`);
    }
    const group = editor.querySelector('.tools--lines [role="radiogroup"]');
    if (group === null) problems.add(`speakers: ${where}: the workspace has no tools row with the cells of the speakers (.tools--lines)`);
    else {
      const cells = [...group.querySelectorAll<HTMLButtonElement>('[role="radio"]')];
      const numbers = cells.map((cell) => (cell.textContent ?? "").trim());
      for (const lane of timeline.querySelectorAll(".tl-row--speaker")) {
        if (!numbers.includes(lane.getAttribute("data-speaker") ?? "")) problems.add(`speakers: ${describe(group)}: the tools row has no cell for speaker ${lane.getAttribute("data-speaker")}`);
      }
      if (cells.some((cell) => nameOf(cell) === "")) problems.add(`speakers: ${describe(group)}: a cell does not name its speaker (aria-label)`);
      const checked = cells.filter((cell) => cell.getAttribute("aria-checked") === "true").map((cell) => (cell.textContent ?? "").trim()).join();
      const want = selectedBar === null ? "" : laneOf(selectedBar);
      if (checked !== want) problems.add(`speakers: ${describe(group)}: the checked cell is '${checked}', and the speaker of the selected line is '${want}'`);
      if (selectedBar === null && cells.some((cell) => !cell.disabled)) problems.add(`speakers: ${describe(group)}: with no selected line, a cell takes no click`);
    }
    const current = [...timeline.querySelectorAll(".tl-row--speaker.is-current")].map((lane) => lane.getAttribute("data-speaker")).join();
    if (selectedBar !== null && current !== laneOf(selectedBar)) problems.add(`speakers: ${where}: the current lane is '${current}', and the selected line is a line of speaker ${laneOf(selectedBar)}`);
    const block = editor.querySelector(".spk-block");
    const shows = block?.getAttribute("data-speaker") ?? "";
    if (shows !== current) problems.add(`speakers: ${where}: the panel shows the speaker '${shows}', and the current lane is '${current}'`);
    if (block !== null) {
      const cell = block.querySelector(".spk-cell");
      if (cell === null || (cell.textContent ?? "").trim() !== shows) problems.add(`speakers: ${describe(block)}: the speaker of the panel does not show its number ${shows}`);
      const swatches = block.querySelectorAll("[data-speaker-colors] .sub-swatch").length;
      if (swatches !== SPEAKER_LIMIT) problems.add(`speakers: ${describe(block)}: the palette of a speaker has ${swatches} colors, it has ${SPEAKER_LIMIT}`);
    }
    const playhead = timeline.querySelector(".playhead");
    const picture = editor.querySelector(".player .picture");
    if (playhead !== null && picture !== null) {
      const at = box(playhead).left + box(playhead).width / 2;
      const live = laneBars
        .filter((bar) => box(bar).left <= at && at < box(bar).right && !bar.classList.contains("is-off"))
        .map((bar) => bar.getAttribute("data-line"))
        .sort();
      const shown = [...picture.querySelectorAll(".video-subs")].map((subs) => subs.getAttribute("data-line")).sort();
      if (live.length <= 2 && live.join() !== shown.join()) problems.add(`speakers: ${where}: the lines at the playhead that are not hidden are '${live.join()}', and the picture shows '${shown.join()}'`);
    }
  }
  for (const picture of document.querySelectorAll(".player .picture")) {
    const shown = [...picture.querySelectorAll(".video-subs")];
    const where = describe(picture);
    if (shown.length > 2) problems.add(`speakers: ${where}: a picture shows ${shown.length} lines at the same time, the limit is 2`);
    if (shown.length !== 2) continue;
    const slots = shown.map((subs) => subs.getAttribute("data-slot")).sort().join();
    if (slots !== "lower,upper") problems.add(`speakers: ${where}: 2 lines at the same time have the slots lower and upper ('${slots}')`);
    if (shown[0].getAttribute("data-speaker") === shown[1].getAttribute("data-speaker")) problems.add(`speakers: ${where}: 2 lines at the same time are lines of 2 speakers`);
    const [first, second] = shown.map((subs) => box(subs));
    if (Math.min(first.bottom, second.bottom) - Math.max(first.top, second.top) > 1 && Math.min(first.right, second.right) - Math.max(first.left, second.left) > 1) {
      problems.add(`speakers: ${where}: 2 lines at the same time lie on each other`);
    }
    for (const subs of shown) {
      if (subs.getAttribute("data-style") === "line" && subs.querySelectorAll("br").length > 0) problems.add(`speakers: ${where}: a line that shows with a second line has 1 row`);
    }
  }
  const VOICE_BUTTONS: Record<string, string> = { none: "Download", downloading: "Cancel", ready: "Remove" };
  for (const row of document.querySelectorAll("[data-voice-model]")) {
    const state = row.getAttribute("data-voice-model") ?? "";
    const buttons = [...row.querySelectorAll(".setting-control button")].map((button) => (button.textContent ?? "").trim());
    const moving = row.querySelectorAll("[role=progressbar]").length;
    if (!(state in VOICE_BUTTONS) || buttons.length !== 1 || buttons[0] !== VOICE_BUTTONS[state] || (state === "downloading") !== (moving === 1)) {
      problems.add(`speakers: ${describe(row)} '${state}': the row Voice model has the 1 button of its state, and a progress bar only while the download runs ('${buttons.join("', '")}', ${moving} bars)`);
    }
  }
  for (const head of document.querySelectorAll(".voice-head")) {
    const next = head.nextElementSibling;
    const voices = next?.matches(".voice-list") ? [...next.querySelectorAll(".voice")] : [];
    const count = head.querySelector("[data-content]");
    if (count === null || Number(count.textContent) !== voices.length || (voices.length === 0 && !next?.matches(".voice-empty"))) {
      problems.add(`speakers: ${describe(head)}: the head shows ${count?.textContent?.trim() ?? "no count"} voices, and the list has ${voices.length} (with no voice, the list reads No voices)`);
    }
    for (const voice of voices) {
      const name = (voice.querySelector(".voice-name")?.textContent ?? "").trim();
      const remove = voice.querySelector("button");
      if (name === "" || !nameOf(voice).includes(name) || remove === null || nameOf(remove) !== `Remove ${name}`) problems.add(`speakers: ${describe(voice)} '${name}': a voice has a name, an accessible name with it, and a button Remove that names it`);
    }
  }
  // The color wheel: only in its popover (a dialog with a name), a slider with a name and a value, its preview square, and 1 cell of the color now at most.
  for (const face of document.querySelectorAll(".wheel-face")) {
    const pop = face.closest(".wheel-pop");
    if (pop === null || pop.getAttribute("role") !== "dialog" || nameOf(pop) === "") problems.add(`wheel: ${describe(face)}: the wheel is outside a popover with role="dialog" and a name`);
    if (face.getAttribute("role") !== "slider" || nameOf(face) === "" || !face.hasAttribute("aria-valuetext")) problems.add(`wheel: ${describe(face)}: the wheel is not a slider with a name and a value (aria-valuetext)`);
    if (face.querySelectorAll(".wheel-now").length > 1) problems.add(`wheel: ${describe(face)}: 2 cells are the color now`);
    if (pop !== null && pop.querySelectorAll(".wheel-preview").length !== 1) problems.add(`wheel: ${describe(pop)}: the popover has no preview square`);
  }
  for (const preview of document.querySelectorAll(".wheel-preview")) {
    if (preview.closest(".wheel-pop[role=dialog]") === null) problems.add(`wheel: ${describe(preview)}: a preview square is outside the popover of a wheel`);
  }
  // Log export (design/v2/spec.md section 19.12): the rows Logs and Last F8 of Settings > App, the rule of design/v2/check.py.
  const PATH_LIMIT = 48;
  const PATH_HEAD = 15;
  for (const row of document.querySelectorAll("[data-logs]")) {
    const state = row.getAttribute("data-logs");
    const where = `${describe(row)} '${state}'`;
    if (state !== "idle" && state !== "running") {
      problems.add(`logs: ${where}: the row Logs has no state (data-logs: idle or running)`);
      continue;
    }
    const buttons = [...row.querySelectorAll<HTMLButtonElement>("button.btn")];
    const open = buttons.filter((button) => (button.textContent ?? "").trim() === "Open");
    const paths = [...row.querySelectorAll<HTMLElement>(".path")];
    // When `log_folder` fails, the row shows no path and Open is disabled (section 19.4 rule 7).
    const noFolder = paths.length === 0 && open.length === 1 && open[0].disabled;
    if (paths.length !== 1 && !noFolder) {
      problems.add(`logs: ${where}: the row Logs shows 1 path (${paths.length})`);
    } else if (paths.length === 1) {
      const path = paths[0];
      const full = path.getAttribute("title") ?? "";
      const shown = (path.querySelector('[aria-hidden="true"]') ?? path).textContent ?? "";
      const spoken = path.querySelector(".visually-hidden");
      const expected = full.length <= PATH_LIMIT ? full : full.slice(0, PATH_HEAD) + "…" + full.slice(full.length - (PATH_LIMIT - PATH_HEAD - 1));
      if (full === "") problems.add(`logs: ${where}: the path has no title with the whole path`);
      if (shown.length > PATH_LIMIT) problems.add(`logs: ${where}: the path shows ${shown.length} characters, the limit is ${PATH_LIMIT}`);
      else if (full !== "" && shown !== expected) problems.add(`logs: ${where}: the path shows '${shown}', and the rule gives '${expected}'`);
      if (full !== "" && shown !== full && (spoken === null || spoken.textContent !== full)) problems.add(`logs: ${where}: a short path has no whole path for a screen reader`);
      if (path.clientWidth > 0 && path.scrollWidth > path.clientWidth) problems.add(`logs: ${where}: the row cuts off the path at its end (${path.scrollWidth} px in ${path.clientWidth} px)`);
    }
    const exports = buttons.filter((button) => button.classList.contains("log-export"));
    if (buttons.length !== 2 || open.length !== 1 || exports.length !== 1) {
      problems.add(`logs: ${where}: the row has the 2 buttons Open and Export (${buttons.length} buttons)`);
      continue;
    }
    if (open[0].getAttribute("aria-label") !== "Open log folder") problems.add(`logs: ${where}: the button Open has the name 'Open log folder' ('${open[0].getAttribute("aria-label") ?? ""}')`);
    const button = exports[0];
    const word = (button.textContent ?? "").trim();
    const busy = button.getAttribute("aria-busy") === "true";
    if (button.getAttribute("aria-label") !== "Export logs") problems.add(`logs: ${where}: the button Export has the name 'Export logs' ('${button.getAttribute("aria-label") ?? ""}')`);
    if (busy !== (state === "running") || word !== (busy ? "Exporting" : "Export")) {
      problems.add(`logs: ${where}: the button reads Exporting and is busy only while the export runs ('${word}', busy: ${busy})`);
    }
    if (busy && (button.disabled || button.getAttribute("aria-disabled") !== "true")) problems.add(`logs: ${where}: a busy button keeps the focus: aria-disabled, not disabled`);
    if (busy && getComputedStyle(button).backgroundColor === getComputedStyle(open[0]).backgroundColor) problems.add(`logs: ${where}: a busy button must look different from the button Open`);
    const text = row.querySelector('.setting-name [role="tooltip"]')?.textContent ?? "";
    if (!text.includes("user name") || !text.includes("PC name")) problems.add(`logs: ${where}: the tooltip must say that fn8 replaces the user name and the PC name`);
  }
  // state: [the name of the mark, the word]. A state with a mark is a press: it has a time.
  const PRESSES: Record<string, [string, string]> = {
    none: ["", "None"],
    saving: ["Waiting", "Saving"],
    saved: ["OK", "Saved"],
    "buffer-off": ["Failed", "Buffer off"],
    "save-failed": ["Failed", "Save failed"],
    "no-frames": ["Failed", "No frames"],
    "disk-full": ["Failed", "Disk full"],
    test: ["Info", "Test"],
    "not-running": ["", "Not running"],
  };
  const PRESS_TIME = /^(?:[A-Z][a-z]{2} \d{1,2} [A-Z][a-z]{2}(?: \d{4})? · )?\d{2}:\d{2}:\d{2}$/;
  for (const row of document.querySelectorAll("[data-press]")) {
    const state = row.getAttribute("data-press") ?? "";
    const where = `${describe(row)} '${state}'`;
    const control = row.querySelector(".setting-control");
    if (!(state in PRESSES) || control === null) {
      problems.add(`logs: ${where}: the row of the last press has no state (data-press: ${Object.keys(PRESSES).join(", ")})`);
      continue;
    }
    const [markName, word] = PRESSES[state];
    const marks = [...control.querySelectorAll(".mark")].map((mark) => mark.getAttribute("aria-label") ?? "");
    const words = [...control.children].filter((child) => !child.matches(".mark, [data-content]")).map((child) => (child.textContent ?? "").trim());
    const times = [...control.querySelectorAll("[data-content]")].map((time) => (time.textContent ?? "").trim());
    const label = (row.querySelector(".setting-name > span")?.textContent ?? "").trim();
    if (!/^Last \S.*$/.test(label)) problems.add(`logs: ${where}: the row has the name Last and the save key, for example 'Last F8'`);
    if (words.length !== 1 || words[0] !== word) problems.add(`logs: ${where}: the result reads '${word}' ('${words.join("', '")}')`);
    if (marks.join() !== markName) problems.add(`logs: ${where}: the mark of this result is '${markName || "none"}' ('${marks.join("', '") || "none"}')`);
    if ((markName !== "") !== (times.length === 1) || times.some((time) => !PRESS_TIME.test(time))) {
      problems.add(`logs: ${where}: a press has 1 time of the form 21:28:41, and a state with no press has none ('${times.join("', '")}')`);
    }
  }
  // The PC check and the buffer health (design/v2/spec.md section 21.13, the rule `mockups: pc check` of design/v2/check.py).
  const ownWords = (element: Element) => {
    const copy = element.cloneNode(true) as Element;
    for (const part of copy.querySelectorAll("[data-content], [role=tooltip], .hint, .kbd, .visually-hidden, svg")) part.remove();
    return copy.textContent ?? "";
  };
  // level: [the word and the name of the mark, the class of the mark]. The order is the order of a list.
  const PC_LEVELS: Record<string, [string, string]> = { blocks: ["Blocks", "mark--inv"], "may-affect": ["May affect", "mark--mid"], info: ["Info", ""] };
  const PC_ORDER = Object.keys(PC_LEVELS);
  const PC_LIMITS: [string, number][] = [
    [".pc-name", 22],
    [".pc-detail", 30],
  ];
  // A finding: a level and its mark, a name and a detail that follow the rule of the length, 1 help glyph with the fix, 1 button or none.
  for (const row of document.querySelectorAll(".pc-finding")) {
    const level = row.getAttribute("data-level") ?? "";
    const title = row.querySelector(":scope > .pc-name");
    const where = `${describe(row)} '${title?.getAttribute("title") ?? (title?.textContent ?? "").trim()}'`;
    if (!(level in PC_LEVELS)) {
      problems.add(`pc check: ${where}: the finding has no level (data-level: ${PC_ORDER.join(", ")})`);
      continue;
    }
    const [word, markClass] = PC_LEVELS[level];
    const marks = [...row.querySelectorAll(":scope > .mark")];
    if (marks.length !== 1 || marks[0].getAttribute("aria-label") !== word || ["mark--inv", "mark--mid"].some((name) => marks[0].classList.contains(name) !== (name === markClass))) {
      problems.add(`pc check: ${where}: the mark does not show the level '${word}'`);
    }
    for (const [selector, limit] of PC_LIMITS) {
      const cell = row.querySelector(`:scope > ${selector}`);
      if (cell === null) {
        problems.add(`pc check: ${where}: the finding has no ${selector}`);
        continue;
      }
      const whole = cell.getAttribute("title") ?? "";
      const shown = (cell.querySelector('[aria-hidden="true"]') ?? cell).textContent ?? "";
      const spoken = cell.querySelector(".visually-hidden");
      const expected = [...whole].length <= limit ? whole : [...whole].slice(0, limit - 1).join("") + "…";
      if (whole === "") problems.add(`pc check: ${where}: ${selector} has no title with the whole text`);
      else if ([...shown].length > limit) problems.add(`pc check: ${where}: ${selector} shows ${[...shown].length} characters, the limit is ${limit}`);
      else if (shown !== expected) problems.add(`pc check: ${where}: ${selector} shows '${shown}', and the rule gives '${expected}'`);
      if (whole !== "" && shown !== whole && spoken?.textContent !== whole) problems.add(`pc check: ${where}: ${selector} has no whole text for a screen reader`);
    }
    const glyphs = row.querySelectorAll(":scope > .help > .help-glyph").length;
    if (glyphs !== 1) problems.add(`pc check: ${where}: a finding has 1 help glyph with its fix (${glyphs})`);
    const buttons = [...row.querySelectorAll(":scope > .btn")];
    if (buttons.length > 1) problems.add(`pc check: ${where}: a finding has 1 button or none (${buttons.length})`);
    for (const button of buttons) {
      if ((button.getAttribute("aria-label") ?? "").trim() === "") problems.add(`pc check: ${where}: the button '${(button.textContent ?? "").trim()}' has no name that says what it opens (aria-label)`);
    }
  }
  // A list: a name, 1 finding or more, and the most severe level first.
  for (const list of document.querySelectorAll(".pc-list")) {
    const levels = [...list.querySelectorAll(":scope > .pc-finding")].map((row) => PC_ORDER.indexOf(row.getAttribute("data-level") ?? ""));
    if (nameOf(list) === "") problems.add(`pc check: ${describe(list)}: the list of the findings has no accessible name`);
    if (levels.length === 0) problems.add(`pc check: ${describe(list)}: a list with no finding does not show`);
    if (levels.some((value, index) => index > 0 && value < levels[index - 1])) problems.add(`pc check: ${describe(list)}: the list does not have the most severe level first`);
  }
  // The row Found: 1 count for each level, equal to the list. With no finding the place of the list says so.
  for (const found of document.querySelectorAll("[data-pc-found]")) {
    const state = found.getAttribute("data-pc-found");
    const where = `${describe(found)} '${state}'`;
    const rows = [...found.querySelectorAll(".pc-finding")];
    const cells = [...found.querySelectorAll(".pc-level")];
    const empty = [...found.querySelectorAll(".pc-empty")].map((element) => ownWords(element).trim());
    if (state === "first") {
      if (cells.length !== 0 || rows.length !== 0 || empty.join() !== "Checking") problems.add(`pc check: ${where}: before the first result, the row shows no count and no finding, and the list reads Checking`);
      continue;
    }
    if (state !== "done") {
      problems.add(`pc check: ${where}: the row Found has no state (data-pc-found: done or first)`);
      continue;
    }
    if (cells.map((cell) => cell.getAttribute("data-level")).join() !== PC_ORDER.join()) {
      problems.add(`pc check: ${where}: the row Found has 1 count for each level, in the order ${PC_ORDER.join(", ")}`);
      continue;
    }
    for (const cell of cells) {
      const [word] = PC_LEVELS[cell.getAttribute("data-level") ?? ""];
      const count = rows.filter((row) => row.getAttribute("data-level") === cell.getAttribute("data-level")).length;
      const shown = cell.querySelector("[data-content]");
      if (shown === null || (shown.textContent ?? "").trim() !== String(count) || cell.getAttribute("data-count") !== String(count)) {
        problems.add(`pc check: ${where}: the count of ${word} is ${shown === null ? "missing" : (shown.textContent ?? "").trim()}, and the list has ${count}`);
      }
      if (ownWords(cell).trim() !== word) problems.add(`pc check: ${where}: the count of the level ${word} has the word '${ownWords(cell).trim()}'`);
    }
    if (empty.length > 1 || (rows.length === 0) !== (empty.join() === "Nothing found")) {
      problems.add(`pc check: ${where}: the list reads Nothing found only when it has no finding (${rows.length} findings, '${empty.join("', '")}')`);
    }
  }
  // The row Last run: a state, the button Run that is busy only during a run, 1 time after the first result, and a tooltip that names the network.
  for (const row of document.querySelectorAll("[data-pc-run]")) {
    const state = row.getAttribute("data-pc-run") ?? "";
    const where = `${describe(row)} '${state}'`;
    const buttons = [...row.querySelectorAll<HTMLButtonElement>("button.pc-run")];
    if (!["idle", "running", "first"].includes(state) || buttons.length !== 1) {
      problems.add(`pc check: ${where}: the row Last run has a state (data-pc-run: idle, running or first) and 1 button Run`);
      continue;
    }
    const button = buttons[0];
    const word = (button.textContent ?? "").trim();
    const busy = button.getAttribute("aria-busy") === "true";
    if (button.getAttribute("aria-label") !== "Run PC check") problems.add(`pc check: ${where}: the button Run has the name 'Run PC check' ('${button.getAttribute("aria-label") ?? ""}')`);
    if (busy !== (state !== "idle") || word !== (busy ? "Running" : "Run")) {
      problems.add(`pc check: ${where}: the button reads Running and is busy only while a run is in progress ('${word}', busy: ${busy})`);
    }
    if (busy && (button.disabled || button.getAttribute("aria-disabled") !== "true")) problems.add(`pc check: ${where}: a busy button keeps the focus: aria-disabled, not disabled`);
    const times = [...row.querySelectorAll(".setting-control [data-content]")].map((time) => (time.textContent ?? "").trim());
    if (times.length !== (state === "first" ? 0 : 1) || times.some((time) => !PRESS_TIME.test(time))) {
      problems.add(`pc check: ${where}: the row shows 1 time of the form 21:30:04, and none before the first result ('${times.join("', '")}')`);
    }
    const tip = row.querySelector('.setting-name [role="tooltip"]');
    if (tip === null || !(tip.textContent ?? "").includes("no network")) problems.add(`pc check: ${where}: the tooltip must say that the check uses no network`);
  }
  // First run: the line PC check has the mark of its most severe finding, the count, no Info finding and no button in a finding. Next stays on.
  for (const line of document.querySelectorAll("[data-pc-line]")) {
    const state = line.getAttribute("data-pc-line");
    const where = `${describe(line)} '${state}'`;
    const next = line.nextElementSibling;
    const rows = next?.matches(".pc-sub") ? [...next.querySelectorAll(".pc-finding")] : [];
    const markName = line.querySelector(":scope > .mark")?.getAttribute("aria-label") ?? "";
    if (rows.some((row) => row.getAttribute("data-level") === "info")) problems.add(`pc check: ${where}: the first run shows no finding of the level Info`);
    if (rows.some((row) => row.querySelector(".btn") !== null)) problems.add(`pc check: ${where}: a finding of the first run has no button`);
    const first = rows.length === 0 ? "" : (rows[0].getAttribute("data-level") ?? "");
    const want = state === "running" ? "Waiting" : rows.length === 0 ? "OK" : first in PC_LEVELS ? PC_LEVELS[first][0] : "";
    if (markName !== want) problems.add(`pc check: ${where}: the mark of the line PC check is '${want}' ('${markName}')`);
    const count = line.querySelector("[data-content]");
    const number = count === null ? NaN : Number(((count.textContent ?? "").trim().match(/^(\d+) found$/) ?? [])[1]);
    if (rows.length > 5) problems.add(`pc check: ${where}: the first run shows 5 findings at most (${rows.length})`);
    if (rows.length > 0 && number !== rows.length && !(rows.length === 5 && number > 5)) problems.add(`pc check: ${where}: the line shows the count of its findings (${rows.length} found)`);
    const failed = document.querySelector('.check > .mark[aria-label="Failed"]') !== null;
    if (!failed && [...document.querySelectorAll<HTMLButtonElement>(".firstrun-foot .btn--primary")].some((button) => button.disabled)) {
      problems.add(`pc check: ${where}: a finding does not stop the first run: Next stays on`);
    }
  }
  // Buffer health: the recorder status while the buffer is on and gets no video, and after a restart that did not help.
  for (const status of document.querySelectorAll(".topbar .status[data-state]")) {
    const health = status.getAttribute("data-health");
    const word = ownWords(status).trim();
    const waits = status.querySelector(".mark--wait") !== null;
    const full = nameOf(status);
    const where = `${describe(status)} '${full}'`;
    if (health === null) {
      if (waits || word === "Restarting") problems.add(`pc check: ${where}: a status that says Restarting has data-health="restarting"`);
    } else if (health === "restarting") {
      if (status.getAttribute("data-state") !== "buffering" || !waits || word !== "Restarting" || !/no video/i.test(full) || !/restart/i.test(full)) {
        problems.add(`pc check: ${where}: a buffer that restarts has the state buffering, the waiting mark, the word Restarting, and a name that says no video and restarts`);
      }
    } else if (health === "stalled") {
      if (status.getAttribute("data-state") !== "error" || !status.classList.contains("status--error") || !/^Error: /.test(full)) {
        problems.add(`pc check: ${where}: a buffer whose restart did not help has the state error and a name that starts with Error`);
      }
    } else {
      problems.add(`pc check: ${where}: data-health is restarting or stalled ('${health}')`);
    }
  }
  // Horizontal overflow of the page and of the containers that must not cut off their content.
  if (document.documentElement.scrollWidth > width) problems.add(`overflow: the page is ${document.documentElement.scrollWidth} px wide`);
  for (const element of document.querySelectorAll(noOverflowX)) {
    if (!visible(element)) continue;
    if (element.scrollWidth > element.clientWidth + 1) {
      problems.add(`overflow: ${describe(element)} content ${element.scrollWidth} px, box ${element.clientWidth} px`);
    }
  }
  // The export panel fits the window: its content (the highest panel has 4 buttons in 3 rows) is not higher than the panel.
  for (const panel of document.querySelectorAll(".panel")) {
    if (visible(panel) && panel.scrollHeight > panel.clientHeight + 1) problems.add(`overflow: ${describe(panel)} content ${panel.scrollHeight} px high, box ${panel.clientHeight} px`);
  }

  // ---- Highlights (design/v2/spec.md sections 20.12 and 20.14, the rule "mockups: highlights" of design/v2/check.py).
  const add = (text: string) => problems.add(`highlights: ${text}`);
  // The 2 lists of the library: the tabs Clips and Highlights, 1 selected tab, and the list that shows agrees.
  for (const tabs of document.body.querySelectorAll(".list-tabs")) {
    const all = [...tabs.querySelectorAll('[role="tab"]')];
    const selected = all.filter((tab) => tab.getAttribute("aria-selected") === "true");
    const names = all.map((tab) => ownWords(tab).trim()).join(", ");
    if (tabs.getAttribute("role") !== "tablist" || names !== "Clips, Highlights" || selected.length !== 1) {
      add(`${describe(tabs)}: the lists must be a tablist with the tabs Clips and Highlights and 1 selected tab ('${names}', ${selected.length} selected)`);
      continue;
    }
    const shows = ownWords(selected[0]).trim();
    const main = document.body.querySelector(".library-main");
    if (main === null || main.getAttribute("data-list") !== shows.toLowerCase()) add(`${describe(tabs)}: the tab ${shows} is selected, and the list '${main?.getAttribute("data-list")}' shows`);
  }
  // A tab of the lists shows its whole text: the word and the count are inside the tab.
  for (const tab of document.body.querySelectorAll(".list-tab")) {
    const range = document.createRange();
    range.selectNodeContents(tab);
    const text = range.getBoundingClientRect();
    const box = tab.getBoundingClientRect();
    if (text.left < box.left - 0.5 || text.right > box.right + 0.5) add(`${describe(tab)} '${tab.textContent?.trim()}': the tab cuts off its text (${Math.round(text.width)} px in ${Math.round(box.width)} px)`);
  }
  // The label of a clip with a highlight: 1 of the 5 forms, and the accessible name of the card has it.
  const HIGHLIGHT_LABEL = /^(Kill|([2-9]|[1-9]\d) kills|Ace|Clutch|Death)$/;
  for (const cell of document.body.querySelectorAll(".thumb-highlight")) {
    const text = (cell.textContent ?? "").trim();
    const card = cell.closest(".clip-card");
    if (!HIGHLIGHT_LABEL.test(text)) add(`${describe(cell)}: the label '${text}' is not Kill, <2 or more> kills, Ace, Clutch or Death`);
    if (card === null || !nameOf(card).includes(`, ${text},`)) add(`${describe(cell)}: the accessible name of the card does not have the label '${text}'`);
  }
  // A card of the list Highlights: a label, 1 Keep button, no star.
  for (const card of document.body.querySelectorAll('.library-main[data-list="highlights"] .clip-card')) {
    const where = `${describe(card)} '${nameOf(card)}'`;
    if (card.querySelector(".thumb-highlight") === null) add(`${where}: a clip of the list Highlights has no label`);
    if (card.querySelectorAll(".card-foot .keep-btn").length !== 1) add(`${where}: a clip of the list Highlights must have 1 Keep button`);
    if (card.querySelector(".thumb-fav") !== null) add(`${where}: a clip of the list Highlights has a star`);
  }
  // A clip that expires next: the cell, the dashed frame and the accessible name agree.
  for (const card of document.body.querySelectorAll(".clip-card")) {
    const cell = card.querySelector(".thumb-expires") !== null;
    const frame = card.classList.contains("is-expiring") && getComputedStyle(card).borderTopStyle === "dashed";
    const says = /, expires next\b/.test(nameOf(card));
    if (cell !== frame || cell !== says) add(`${describe(card)} '${nameOf(card)}': the cell Expires next, the dashed frame and the accessible name do not agree`);
  }
  for (const button of document.body.querySelectorAll(".expires-btn")) {
    const pressed = button.getAttribute("aria-pressed");
    const figure = button.querySelector("[data-content]");
    const count = figure === null ? NaN : Number(figure.textContent);
    if (button.tagName !== "BUTTON" || (pressed !== "true" && pressed !== "false") || !(count >= 1)) {
      add(`${describe(button)}: Expires next must be a button with a pressed state and a count of 1 or more (${pressed}, ${count})`);
      continue;
    }
    const main = button.closest(".library-main");
    if (main === null || pressed !== "true") continue;
    const cards = [...main.querySelectorAll(".clip-card")];
    const expiring = cards.filter((card) => card.classList.contains("is-expiring")).length;
    if (cards.length !== count || expiring !== count) add(`${describe(button)}: Expires next is pressed with the count ${count}, and the list shows ${cards.length} clips, ${expiring} of them with the frame`);
  }
  // The cap meter: the bar, its value and the figure agree within 2%.
  for (const meter of document.body.querySelectorAll(".cap-meter")) {
    const bar = meter.querySelector("[role=progressbar]");
    const fill = bar?.querySelector<HTMLElement>(".progress-fill") ?? null;
    const data = meter.querySelector(":scope > [data-content]");
    const figure = (data?.textContent ?? "").trim().match(/^([\d.]+)\/([\d.]+) GB$/);
    if (bar === null || fill === null || figure === null || nameOf(bar) === "") {
      add(`${describe(meter)}: the cap meter must have a figure as '3.0/10 GB' and a progress bar with a name`);
      continue;
    }
    const value = Number(bar.getAttribute("aria-valuenow"));
    const shown = bar.clientWidth === 0 ? NaN : (fill.getBoundingClientRect().width / bar.clientWidth) * 100;
    const used = (Number(figure[1]) / Number(figure[2])) * 100;
    if (!(Math.abs(shown - value) <= 2) || !(Math.abs(used - value) <= 2)) add(`${describe(meter)}: the bar shows ${Math.round(shown)}%, its value is ${value}, and the figure is ${Math.round(used)}% of the cap`);
  }
  // Settings > Highlights: the state of each game, its mark, the symbol of the game that records now, and its switch.
  const DETECT_MARKS: Record<string, string> = { ready: "", watching: "OK", lost: "Warning", unsupported: "Info", off: "" };
  for (const list of document.body.querySelectorAll(".highlight-games")) {
    let now = 0;
    for (const game of list.querySelectorAll(".highlight-game")) {
      const detect = game.getAttribute("data-detect") ?? "";
      const where = `${describe(game)} '${nameOf(game)}'`;
      if (!(detect in DETECT_MARKS)) {
        add(`${where}: the game has no state (data-detect: ready, watching, lost, unsupported or off)`);
        continue;
      }
      const marks = [...game.querySelectorAll(".highlight-state .mark")];
      const shown = marks.length === 1 ? marks[0].getAttribute("aria-label") : marks.length === 0 ? "" : "2 marks";
      if (shown !== DETECT_MARKS[detect]) add(`${where}: the mark does not show the state (${detect}, '${shown}')`);
      const records = detect === "watching" || detect === "lost" || detect === "unsupported";
      if ((game.querySelector(".highlight-now svg") !== null) !== records) add(`${where}: only the game that records now has the symbol of Buffering (${detect})`);
      if (records) now += 1;
      const toggle = game.querySelector<HTMLButtonElement>(".game-toggle");
      if (toggle === null) {
        add(`${where}: the game has no switch`);
        continue;
      }
      const on = toggle.getAttribute("aria-checked") === "true";
      if (detect === "unsupported" && (on || !toggle.disabled)) add(`${where}: a game with no detector must have a switch that is off and disabled`);
      if (detect !== "unsupported" && (on === (detect === "off") || toggle.disabled)) add(`${where}: the state is ${detect}, and the switch is ${toggle.disabled ? "disabled" : on ? "on" : "off"}`);
    }
    if (now > 1) add(`${describe(list)}: ${now} games record now, the limit is 1`);
  }
  // The row Save highlights: off shows no kind and no game; on shows the kinds of the detectors and the games.
  for (const row of document.body.querySelectorAll(".setting[data-highlights]")) {
    const state = row.getAttribute("data-highlights");
    const input = row.querySelector<HTMLInputElement>('input[role="switch"]');
    const group = row.parentElement;
    const kinds = group?.querySelectorAll("[data-highlight-kind]").length ?? 0;
    const games = group?.querySelectorAll(".highlight-game").length ?? 0;
    if ((state !== "on" && state !== "off") || input === null || input.checked !== (state === "on")) {
      add(`${describe(row)}: the row Save highlights must have a state (data-highlights: on or off) that agrees with its switch`);
    } else if (state === "off" && kinds + games > 0) {
      add(`${describe(row)}: Save highlights is off, and the section shows ${kinds} highlights and ${games} games`);
    } else if (state === "on" && (kinds === 0 || games === 0)) {
      add(`${describe(row)}: Save highlights is on, and the section shows ${kinds} highlights and ${games} games`);
    }
  }
  // The recorder status: the sign of the highlights shows only while a game records, and the name of the status says it.
  for (const tag of document.body.querySelectorAll(".status .highlight-tag")) {
    const status = tag.closest(".status") as Element;
    const detect = tag.getAttribute("data-detect");
    const full = nameOf(status);
    const where = `${describe(status)} '${full}'`;
    const marks = [...status.querySelectorAll(".mark")].map((mark) => mark.getAttribute("aria-label")).join(", ");
    if (status.getAttribute("data-state") !== "buffering" || status.getAttribute("data-source") !== "game") add(`${where}: the sign of the highlights shows only while a game records`);
    if (detect === "watching") {
      if (!/, highlights on$/.test(full) || marks !== "") add(`${where}: the tag HIGHLIGHTS has no mark, and the name of the status ends with 'highlights on'`);
    } else if (detect === "lost") {
      if (!/, no highlight detection$/.test(full) || marks !== "Warning") add(`${where}: the tag NO DETECTION has the warning mark, and the name of the status ends with 'no highlight detection'`);
    } else add(`${where}: the sign of the highlights has no state (data-detect: watching or lost)`);
  }
  // A tag of the highlights (HIGHLIGHTS, NO DETECTION, 3 KILLS) is whole, and inside the recorder status.
  for (const tag of document.body.querySelectorAll(".highlight-tag")) {
    const range = document.createRange();
    range.selectNodeContents(tag);
    const text = range.getBoundingClientRect();
    const box = tag.getBoundingClientRect();
    const frame = tag.closest(".status")?.getBoundingClientRect() ?? box;
    if (text.left < box.left - 0.5 || text.right > box.right + 0.5 || box.left < frame.left - 0.5 || box.right > frame.right + 0.5) {
      add(`${describe(tag)} '${tag.textContent?.trim()}': the tag cuts off its text (${Math.round(text.width)} px in ${Math.round(box.width)} px)`);
    }
  }
  // The highlights lane: a name, a count, and each mark is a button with its kind, its name and its word, at its time, with a line.
  const MARK_NAMES: Record<string, string> = { kill: "Kill", death: "Death", ace: "Ace", clutch: "Clutch" };
  for (const lane of document.body.querySelectorAll(".tl-row--highlights")) {
    const where = describe(lane);
    if (lane.getAttribute("role") !== "group" || nameOf(lane) === "") add(`${where}: the highlights lane has no accessible name (role="group" with an aria-label)`);
    const marks = [...lane.querySelectorAll(".highlight-mark")];
    const count = lane.querySelector(".tl-head [data-content]");
    if (count === null || Number(count.textContent) !== marks.length) add(`${where}: the head shows ${count?.textContent?.trim() ?? "no count"}, and the lane has ${marks.length} marks`);
    const timeline = lane.closest(".timeline");
    const seconds = timeline === null ? NaN : Number(getComputedStyle(timeline).getPropertyValue("--seconds"));
    const body = lane.querySelector(".tl-body");
    const lines = timeline?.querySelectorAll(".tl-over .highlight-line").length ?? 0;
    if (lines !== marks.length) add(`${where}: the lane has ${marks.length} marks and ${lines} lines to the video`);
    for (const mark of marks) {
      const kind = mark.getAttribute("data-kind") ?? "";
      const name = nameOf(mark);
      const time = name.match(/^(\w+) at (\d+):(\d\d\.\d)$/);
      if (mark.tagName !== "BUTTON" || !(kind in MARK_NAMES) || time === null || time[1] !== MARK_NAMES[kind]) {
        add(`${where}: the mark '${name}' is not a button with a kind (data-kind) and a name as 'Kill at 0:19.0'`);
        continue;
      }
      const word = (mark.textContent ?? "").trim();
      if (word !== (kind === "ace" || kind === "clutch" ? MARK_NAMES[kind] : "")) add(`${where}: the mark '${name}' shows the word '${word}': only an ace and a clutch have their word`);
      const icon = mark.querySelector("svg");
      if (icon === null || body === null) {
        add(`${where}: the mark '${name}' has no symbol`);
        continue;
      }
      const frame = body.getBoundingClientRect();
      const box = icon.getBoundingClientRect();
      const want = frame.left + ((Number(time[2]) * 60 + Number(time[3])) / seconds) * frame.width;
      const off = box.left + box.width / 2 - want;
      if (!(Math.abs(off) <= 2)) add(`${where}: the mark '${name}' is not at its time (${Math.round(off)} px)`);
    }
  }
  return [...problems];
}

/** One state of the app. `mockup`: the design file that shows the same state. */
interface State {
  name: string;
  scenario?: string;
  hash: string;
  mockup?: string;
  clock?: Date;
  /** The mock video (8 s) acts as a 60 s video, so the playhead can reach each time of the clip. */
  long?: boolean;
  setup?: (page: Page) => Promise<void>;
}

/** The bar of a low or full drive (WP-MD2) with the tooltip of its help glyph. */
function diskHelp(title: string) {
  return async (page: Page) => {
    await page.locator(".infobar", { hasText: title }).waitFor();
    await page.getByRole("button", { name: `Help: ${title}` }).focus();
  };
}

const MALENIA_PATH = "C:\\Users\\Sam\\Videos\\fn8\\Elden Ring\\Elden Ring 2026-12-03 23-05-41.mp4";
const MALENIA = "#/editor/" + encodeURIComponent(MALENIA_PATH);
const CEILING = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Rocket League\\Rocket League 2026-12-04 19-58-33.mp4");
const MIRAGE = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Counter-Strike 2\\Counter-Strike 2 2026-12-04 20-47-33.mp4");
const WIDOW = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Overwatch 2\\Overwatch 2 2026-12-02 22-10-33.mp4");

const card = (page: Page, title: string) => page.locator(".clip-card", { hasText: title }).first();

const blur = (page: Page) => page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());

const CLUTCH_PATH = "C:\\Users\\Sam\\Videos\\fn8\\Valorant\\Valorant 2026-12-04 21-30-33.mp4";
const CLUTCH = "#/editor/" + encodeURIComponent(CLUTCH_PATH);
/** The clip `Team wipe` of the mockups of section 22 (scenarios `speakers*`) and the clip `Ninja defuse` (scenario `speakers-1`). */
const TEAM_WIPE = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Overwatch 2\\Overwatch 2 2026-12-05 21-14-08.mp4");
const NINJA_DEFUSE = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Valorant\\Valorant 2026-12-04 21-12-33.mp4");

/** The clip `3 KILLS` of the mockups (21:41:33): the newest clip of the list of the scenario `highlights`. */
const THREE_KILLS_PATH = "C:\\Users\\Sam\\Videos\\fn8\\Highlights\\Valorant 2026-12-04 21-41-33.mp4";
const THREE_KILLS = "#/editor/" + encodeURIComponent(THREE_KILLS_PATH);

/** Open the export queue with its key and wait for its list. */
async function openQueue(page: Page) {
  await page.locator(".queue-btn").waitFor();
  await page.keyboard.press("q");
  await page.locator(".queue").waitFor();
}

/** The Custom target of the editor with Advanced on, the size mode `mode`, and the resolution 720p (the clip is 1600 x 900) for Limit and Bitrate. */
async function customAdvanced(page: Page, mode: "Limit" | "Bitrate" | "Quality") {
  await page.locator(".size-meter").waitFor();
  await page.keyboard.press("4");
  await page.locator(".custom-fields").waitFor();
  await page.getByRole("radiogroup", { name: "Size", exact: true }).getByRole("radio", { name: mode }).click();
  if (mode === "Limit") {
    await page.getByRole("spinbutton", { name: "Limit in MB" }).fill("100");
    await page.getByRole("spinbutton", { name: "Limit in MB" }).press("Tab");
  }
  if (mode !== "Quality") {
    await page.getByRole("button", { name: "Resolution", exact: true }).click();
    await page.getByRole("menu", { name: "Resolution" }).getByText("720p", { exact: true }).click();
  }
  await page.mouse.move(1, 1);
}

/** Move the selection handles to whole seconds with their keys. */
async function select(page: Page, startS: number, endS: number, durationS = 60) {
  const start = page.getByRole("slider", { name: "Clip start" });
  await start.focus();
  for (let i = 0; i < startS; i += 1) await start.press("ArrowRight");
  const end = page.getByRole("slider", { name: "Clip end" });
  await end.focus();
  for (let i = 0; i < durationS - endS; i += 1) await end.press("ArrowLeft");
  await blur(page);
}

/** Move the playhead from 0:00 to `ms` with the keys: 1 s, then 1 frame (60 fps). */
async function seekTo(page: Page, ms: number) {
  await blur(page);
  for (let i = 0; i < 60; i += 1) await page.keyboard.press("ArrowLeft");
  for (let i = 0; i < Math.floor(ms / 1000); i += 1) await page.keyboard.press("ArrowRight");
  for (let i = 0; i < Math.round(((ms % 1000) * 60) / 1000); i += 1) await page.keyboard.press(".");
}

/** Split at each time, then remove the parts at `remove`, as a user does with S and X. */
async function cut(page: Page, splitsMs: number[], removeMs: number[] = []) {
  for (const ms of splitsMs) {
    await seekTo(page, ms);
    await page.keyboard.press("s");
  }
  for (const ms of removeMs) {
    await seekTo(page, ms);
    await page.keyboard.press("x");
  }
}

/** The editor of the Malenia clip with Fit 20 MB and the selection 0:12 to 0:46, as in the mockup. */
async function malenia(page: Page) {
  await page.locator(".size-meter").waitFor();
  await page.keyboard.press("2");
  await select(page, 12, 46);
  await page.locator(".size-meter small", { hasText: "/20 MB" }).waitFor();
}

/** The marks of the mark key (WP-MD6) lie inside the video row, never in a lane above it or the ruler, and come after the dark of the removed ranges. */
async function ticksInVideo(page: Page) {
  const problem = await page.evaluate(() => {
    const video = document.querySelector(".tl-row--video .filmstrip")?.getBoundingClientRect();
    if (!video) return "no video row";
    for (const tick of document.querySelectorAll(".bookmark-tick")) {
      const box = tick.getBoundingClientRect();
      if (box.top < video.top - 0.5 || box.bottom > video.bottom + 0.5) return `${tick.getAttribute("aria-label")}: ${box.top}-${box.bottom} px, video ${video.top}-${video.bottom} px`;
      const dim = [...document.querySelectorAll(".tl-drop, .kept")].find((d) => d.compareDocumentPosition(tick) & Node.DOCUMENT_POSITION_PRECEDING);
      if (dim) return `${tick.getAttribute("aria-label")} comes before .${dim.className}`;
      if (tick.getAttribute("tabindex") !== "-1") return `${tick.getAttribute("aria-label")} is in the tab order`;
    }
    return null;
  });
  expectThat(problem === null, `mark ticks: ${problem}`);
}

const STATES: State[] = [
  {
    name: "library",
    hash: "#/library",
    mockup: "library",
    setup: async (page) => {
      await card(page, "Ceiling shot").getByRole("button", { name: "Copy" }).click();
      await card(page, "Clutch 1v3 on Ascent").hover();
    },
  },
  {
    name: "library-select",
    hash: "#/library",
    mockup: "library-select",
    setup: async (page) => {
      for (const title of ["Clutch 1v3 on Ascent", "Ace on Mirage", "Malenia, finally"]) await card(page, title).click({ modifiers: ["Control"] });
      await page.mouse.move(0, HEIGHT - 1);
    },
  },
  {
    name: "library-search",
    hash: "#/library",
    mockup: "library-search",
    setup: async (page) => {
      await page.keyboard.press("/");
      await page.keyboard.type("shot");
      await page.locator(".toolbar-count").waitFor();
      await page.getByRole("button", { name: "Sort" }).click();
    },
  },
  { name: "library-empty", scenario: "empty", hash: "#/library", mockup: "library-empty" },
  { name: "library-error", scenario: "encoder-error", hash: "#/library", mockup: "library-error" },
  { name: "library-save-failed", scenario: "save-failed", hash: "#/library", mockup: "library-save-failed" },
  { name: "library-over", scenario: "over", hash: "#/library", mockup: "library-over", clock: NOW_OVER },
  { name: "library-no-frames", scenario: "no-frames", hash: "#/library" },
  // WP-MD2: the drive of the clip folder is low, then full (no mockup yet: the owner sees the screenshots).
  { name: "library-disk-low", scenario: "disk-low", hash: "#/library", setup: diskHelp("Disk low") },
  { name: "library-disk-full", scenario: "disk-full", hash: "#/library", setup: diskHelp("Disk full") },
  { name: "library-empty-disk-full", scenario: "empty-disk-full", hash: "#/library" },
  { name: "library-no-recorder", scenario: "no-recorder", hash: "#/library" },
  {
    name: "library-sort-largest",
    hash: "#/library",
    setup: async (page) => {
      await page.getByRole("button", { name: "Sort" }).click();
      await page.getByRole("menuitemradio", { name: "Largest" }).click();
    },
  },
  {
    name: "library-menu-over",
    hash: "#/library",
    setup: async (page) => {
      await card(page, "Ace on Mirage").hover();
      await card(page, "Ace on Mirage").getByRole("button", { name: "More" }).click();
    },
  },
  {
    name: "library-no-match",
    hash: "#/library",
    setup: async (page) => {
      await page.keyboard.press("/");
      await page.keyboard.type("nothing like this");
      await page.getByText("No match").waitFor();
    },
  },
  {
    name: "library-deleted",
    hash: "#/library",
    setup: async (page) => {
      await card(page, "Double save").focus();
      await page.keyboard.press("Delete");
      await page.getByRole("button", { name: /Undo/ }).waitFor();
    },
  },
  {
    name: "library-rename",
    hash: "#/library",
    setup: async (page) => {
      await card(page, "Ceiling shot").focus();
      await page.keyboard.press("F2");
      await page.getByRole("textbox", { name: "Clip title" }).waitFor();
    },
  },
  {
    name: "library-fit",
    scenario: "export-slow",
    hash: "#/library",
    setup: async (page) => {
      await card(page, "Ace on Mirage").getByRole("button", { name: "Fit 20 MB" }).click();
      await page.locator(".card-progress").waitFor();
    },
  },
  { name: "library-keys", hash: "#/library", setup: async (page) => page.keyboard.press("?") },
  {
    name: "editor",
    hash: MALENIA,
    mockup: "editor",
    long: true,
    setup: async (page) => {
      // The 3 lanes: Discord at -6 dB, Mic muted, the playhead at 0:23.4.
      await malenia(page);
      const discord = page.getByRole("slider", { name: "Discord volume" });
      await discord.focus();
      for (let i = 0; i < 6; i += 1) await discord.press("ArrowLeft");
      await blur(page);
      await page.keyboard.press("Shift+Digit3");
      await seekTo(page, 23_400);
      await page.locator(".lane-gain", { hasText: "-6 dB" }).waitFor();
      await page.locator(".wave-peak").first().waitFor();
    },
  },
  {
    name: "editor-cuts",
    hash: MALENIA,
    mockup: "editor-cuts",
    long: true,
    setup: async (page) => {
      // A removed part 0:20 to 0:26 in the selection 0:08 to 0:52, the playhead on the split at 0:26.
      await page.locator(".size-meter").waitFor();
      await select(page, 8, 52);
      await cut(page, [20_000, 26_000], [23_000]);
      await seekTo(page, 26_000);
      await page.locator(".cut-tag").waitFor();
      await page.locator(".transport-end span", { hasText: "38.0 s" }).waitFor();
      await page.locator(".size-meter-format", { hasText: "38.0 s" }).waitFor();
    },
  },
  {
    name: "editor-speed",
    hash: MALENIA,
    mockup: "editor-speed",
    long: true,
    setup: async (page) => {
      // 6.0 s removed, 6.0 s at 2x and 6.0 s at 0.5x: the export is 41.0 s.
      await page.locator(".size-meter").waitFor();
      await page.keyboard.press("2");
      await select(page, 8, 52);
      await cut(page, [14_000, 20_000, 26_000, 34_000, 40_000], [23_000]);
      await seekTo(page, 10_000);
      await page.keyboard.press("]");
      await seekTo(page, 37_200);
      await page.keyboard.press("[");
      await page.locator(".transport-end span", { hasText: "41.0 s" }).waitFor();
      await page.locator(".speed", { hasText: "0.5x" }).waitFor();
    },
  },
  {
    name: "editor-crop",
    hash: MALENIA,
    mockup: "editor-crop",
    long: true,
    setup: async (page) => {
      // The 9:16 frame and the text item FINALLY from 0:36 to 0:44, selected.
      await page.locator(".size-meter").waitFor();
      await select(page, 12, 46);
      await seekTo(page, 36_000);
      await page.keyboard.press("t");
      await page.keyboard.type("FINALLY");
      await page.keyboard.press("Enter");
      const over = (await page.locator(".tl-over").boundingBox())!;
      const grip = (await page.locator(".text-bar-end--end").boundingBox())!;
      await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2);
      await page.mouse.down();
      await page.mouse.move(over.x + (44 / 60) * over.width, grip.y + grip.height / 2, { steps: 8 });
      await page.mouse.up();
      await page.keyboard.press("c");
      await seekTo(page, 38_000);
      await page.locator(".tl-head-data", { hasText: "8.0 s" }).waitFor();
      await page.locator(".crop-format", { hasText: "506 x 900" }).waitFor();
    },
  },
  {
    name: "editor-mix",
    hash: WIDOW,
    mockup: "editor-mix",
    long: true,
    setup: async (page) => {
      // An old clip: one Mix lane. The playhead at 0:11.3.
      await page.locator(".size-meter").waitFor();
      await seekTo(page, 11_300);
      await page.getByRole("group", { name: "Mix track" }).locator(".wave-peak").waitFor();
    },
  },
  {
    name: "editor-edits-over",
    hash: MALENIA,
    mockup: "editor-edits-over",
    long: true,
    setup: async (page) => {
      // The whole clip with 9.0 s at 0.5x: 69.0 s, over the limit of Original.
      await page.locator(".size-meter").waitFor();
      await page.keyboard.press("1");
      await cut(page, [31_000, 40_000]);
      await seekTo(page, 35_000);
      await page.keyboard.press("[");
      await page.locator(".size-meter-over-by").waitFor();
    },
  },
  {
    name: "editor-over",
    hash: MIRAGE,
    mockup: "editor-over",
    setup: async (page) => {
      await page.locator(".size-meter").waitFor();
      await page.keyboard.press("1");
      await page.locator(".size-meter-over-by").waitFor();
    },
  },
  // Clip versions (WP-U7): the states of the mockups of design/v2/spec.md section 16.
  {
    name: "editor-save",
    hash: MALENIA,
    mockup: "editor-save",
    setup: malenia,
  },
  {
    name: "editor-save-running",
    scenario: "export-slow",
    hash: MALENIA,
    mockup: "editor-save-running",
    setup: async (page) => {
      await malenia(page);
      await page.keyboard.press("Control+s");
      // `export-slow` stops at 62 %; the meter then ends its transition.
      await page.locator('.save-btn[aria-label="Save: running, 62%"]').waitFor();
      await page.waitForTimeout(400);
    },
  },
  {
    name: "editor-saved",
    hash: MALENIA,
    mockup: "editor-saved",
    setup: async (page) => {
      // F8 put the original on the clipboard: the clipboard follows the clip.
      await page.evaluate((path) => window.fn8Mock!.setClipboard([path]), MALENIA_PATH);
      await malenia(page);
      await page.keyboard.press("Control+s");
      await page.locator('.save-btn[data-state="saved"]').waitFor();
      await page.locator(".snackbar", { hasText: "Copied" }).waitFor();
    },
  },
  {
    name: "editor-copy-waiting",
    scenario: "export-slow",
    hash: MALENIA,
    mockup: "editor-copy-waiting",
    setup: async (page) => {
      // A job of a different clip runs, so the Save of the copy waits.
      await page.evaluate(async (path) => {
        const edits = { start_ms: 0, end_ms: 30_000, parts: [{ start_ms: 0, end_ms: 30_000, removed: false, speed: "1x" as const }], crop_9x16: null, texts: [], tracks: [], mix_gain_db: 0, mix_muted: false, smooth: false };
        await window.fn8Mock!.queueExport({ clip_path: path, edits, target: { kind: "fit_20mb" }, copy_to_clipboard: false, keyframe_copy: false, output: "save" });
      }, CLUTCH_PATH);
      await malenia(page);
      await page.keyboard.press("Control+c");
      await page.locator(".snackbar", { hasText: "Copy queued" }).waitFor();
    },
  },
  {
    name: "editor-original",
    hash: MALENIA,
    mockup: "editor-original",
    setup: async (page) => {
      await malenia(page);
      await page.keyboard.press("Control+s");
      await page.locator('.save-btn[data-state="saved"]').waitFor();
      await page.locator(".original-btn").click();
      await page.locator(".snackbar", { hasText: "Original" }).waitFor();
    },
  },
  {
    name: "editor-save-none",
    hash: CEILING,
    mockup: "editor-save-none",
    setup: async (page) => void (await page.locator('.save-btn[data-state="none"]').waitFor()),
  },
  {
    name: "editor-quick-cut",
    hash: MALENIA,
    mockup: "editor-quick-cut",
    setup: async (page) => {
      await malenia(page);
      await page.getByRole("button", { name: "Quick cut", exact: true }).hover();
    },
  },
  {
    name: "editor-keys",
    hash: MALENIA,
    mockup: "editor-save-keys",
    setup: async (page) => {
      await malenia(page);
      await page.keyboard.press("?");
    },
  },
  {
    name: "editor-failed",
    scenario: "export-failed",
    hash: MALENIA,
    setup: async (page) => {
      await malenia(page);
      await page.keyboard.press("Control+Enter");
      await page.getByText("Export failed").waitFor();
    },
  },
  {
    name: "editor-custom",
    hash: MALENIA,
    setup: async (page) => {
      await page.locator(".size-meter").waitFor();
      await page.keyboard.press("4");
      await page.locator(".custom-fields").waitFor();
    },
  },
  {
    name: "editor-menu",
    hash: MALENIA,
    setup: async (page) => {
      await page.locator(".size-meter").waitFor();
      await page.getByRole("button", { name: "More" }).click();
    },
  },
  {
    name: "editor-text-typing",
    hash: MALENIA,
    setup: async (page) => {
      // A text item while the user types: a dashed frame and a caret.
      await page.locator(".size-meter").waitFor();
      await seekTo(page, 2_000);
      await page.keyboard.press("t");
      await page.keyboard.type("GG");
      await page.locator(".video-text.is-editing").waitFor();
    },
  },
  {
    name: "editor-split-handle",
    hash: MALENIA,
    setup: async (page) => {
      // A split at 0:03: S on the split reads Join, then the focused split line shows its ✕.
      await page.locator(".size-meter").waitFor();
      for (let i = 0; i < 3; i += 1) await page.keyboard.press("ArrowRight");
      await page.keyboard.press("s");
      await page.locator(".tools button", { hasText: "Join" }).waitFor();
      await page.keyboard.press("ArrowRight");
      await page.locator(".tools button", { hasText: "Split" }).waitFor();
      await page.getByRole("button", { name: "Remove split 0:03.0" }).focus();
      await page.locator(".split-remove").waitFor({ state: "visible" });
    },
  },
  {
    name: "settings",
    hash: "#/settings/clip",
    mockup: "settings",
    setup: async (page) => page.getByRole("button", { name: "Help: Limit" }).hover(),
  },
  { name: "settings-capture", hash: "#/settings/capture", mockup: "settings-capture" },
  // The buffer mode Off, Auto, On (design/v2/spec.md sections 17.2 and 21.2).
  { name: "buffer-auto", scenario: "auto", hash: "#/library", mockup: "buffer-auto" },
  { name: "buffer-game", hash: "#/library", mockup: "buffer-game" },
  { name: "buffer-desktop", scenario: "desktop", hash: "#/library", mockup: "buffer-desktop" },
  { name: "buffer-off", scenario: "buffer-off", hash: "#/library", mockup: "buffer-off" },
  { name: "buffer-on", scenario: "buffer-on", hash: "#/library", mockup: "buffer-on" },
  { name: "buffer-restarting", scenario: "buffer-restarting", hash: "#/library", mockup: "buffer-restarting" },
  { name: "buffer-no-video", scenario: "buffer-no-video", hash: "#/library", mockup: "buffer-no-video" },
  {
    name: "settings-capture-desktop",
    scenario: "desktop",
    hash: "#/settings/capture",
    mockup: "settings-capture-desktop",
    setup: async (page) => page.getByRole("button", { name: "Help: Desktop" }).hover(),
  },
  // The PC check (design/v2/spec.md section 21.2): Settings > PC check and step 1 of the first run.
  ...PC_CHECK_STATES(),
  { name: "settings-games-now-desktop", scenario: "desktop", hash: "#/settings/games" },
  { name: "settings-games-now-auto", scenario: "auto", hash: "#/settings/games" },
  { name: "settings-audio", hash: "#/settings/audio", mockup: "settings-audio" },
  { name: "settings-save", hash: "#/settings/save", mockup: "settings-save" },
  { name: "settings-storage", hash: "#/settings/storage", mockup: "settings-storage" },
  { name: "settings-games", hash: "#/settings/games", mockup: "settings-games" },
  { name: "settings-app", hash: "#/settings/app", mockup: "settings-app" },
  {
    name: "settings-limit-custom",
    hash: "#/settings/clip",
    setup: async (page) => page.getByRole("radio", { name: "Custom" }).click(),
  },
  {
    name: "settings-save-listening",
    hash: "#/settings/save",
    setup: async (page) => page.getByRole("button", { name: "Change", exact: true }).click(),
  },
  {
    name: "settings-save-game-key",
    hash: "#/settings/save",
    setup: async (page) => {
      await page.getByRole("button", { name: "Change", exact: true }).click();
      await page.keyboard.press("g");
      await page.getByText("Game key").waitFor();
    },
  },
  {
    name: "settings-save-tested",
    hash: "#/settings/save",
    setup: async (page) => {
      await page.getByRole("button", { name: "Test", exact: true }).click();
      await page.keyboard.press("F8");
      await page.getByText("F8 works").waitFor();
    },
  },
  // WP-MD1: a chord while the modifiers are held, the long key Ctrl+F9 with 5 min, and a mouse side button as the save key.
  {
    name: "settings-save-chord-held",
    hash: "#/settings/save",
    setup: async (page) => {
      await page.getByRole("button", { name: "Change", exact: true }).click();
      await page.keyboard.down("Control");
      await page.keyboard.down("Shift");
      await page.getByText("Ctrl+Shift+…").waitFor();
    },
  },
  {
    name: "settings-save-long-key",
    hash: "#/settings/save",
    setup: async (page) => {
      await page.getByRole("button", { name: "Change long key" }).click();
      await page.keyboard.press("Control+F9");
      await page.getByText("Ctrl+F9").waitFor();
      await page.getByRole("radio", { name: "5 min" }).click();
      await page.getByRole("radio", { name: "5 min", checked: true }).waitFor();
    },
  },
  {
    name: "settings-save-long-help",
    hash: "#/settings/save",
    setup: async (page) => {
      await page.getByRole("button", { name: "Change long key" }).click();
      await page.keyboard.press("Control+F9");
      await page.getByText("Ctrl+F9").waitFor();
      await page.getByRole("radio", { name: "5 min" }).click();
      await page.getByRole("radio", { name: "5 min", checked: true }).waitFor();
      await page.getByRole("button", { name: "Help: Long length" }).hover();
      await page.getByText(/MB of memory at 5 min/).waitFor();
    },
  },
  {
    name: "settings-save-mouse",
    hash: "#/settings/save",
    setup: async (page) => {
      await page.getByRole("button", { name: "Change", exact: true }).click();
      // Playwright presses no side button: the page gets the event of the button "Mouse 4" (button 3).
      await page.evaluate(() => window.dispatchEvent(new MouseEvent("mousedown", { button: 3, bubbles: true })));
      await page.getByText("Mouse 4").waitFor();
    },
  },
  // WP-MD6: the row `Mark key` with Ctrl+F10, the refusal of the save key F8 (`Same key`), and the editor with 3 marks.
  {
    name: "settings-save-mark-key",
    hash: "#/settings/save",
    setup: async (page) => {
      await page.getByRole("button", { name: "Change mark key" }).click();
      await page.keyboard.press("Control+F10");
      await page.getByText("Ctrl+F10").waitFor();
      await page.getByRole("button", { name: "Mark key off" }).waitFor();
      await page.getByRole("button", { name: "Help: Mark key" }).focus();
    },
  },
  {
    name: "settings-save-mark-same",
    hash: "#/settings/save",
    setup: async (page) => {
      await page.getByRole("button", { name: "Change mark key" }).click();
      await page.keyboard.press("F8");
      await page.locator(".infobar", { hasText: "Same key" }).waitFor();
      const keys = (await page.evaluate(() => window.fn8Mock!.readConfig())).hotkey;
      expectThat(keys.bookmark_vk === 0, `the mark key took the save key: ${JSON.stringify(keys)}`);
    },
  },
  {
    name: "editor-bookmarks",
    scenario: "bookmarks",
    hash: MALENIA,
    long: true,
    setup: async (page) => {
      await page.locator(".bookmark-tick").nth(2).waitFor();
      expectThat((await page.locator(".bookmark-tick").count()) === 3, "the Malenia clip does not show 3 marks");
      await seekTo(page, 0);
      const at = () => page.locator(".transport-time b").textContent();
      await page.keyboard.press("b");
      expectThat((await at()) === "0:08.5", `B moves the playhead to ${await at()}, not to the mark at 0:08.5`);
      await page.keyboard.press("b");
      expectThat((await at()) === "0:21.0", `B moves the playhead to ${await at()}, not to the mark at 0:21.0`);
      await page.keyboard.press("Shift+B");
      expectThat((await at()) === "0:08.5", `Shift+B moves the playhead to ${await at()}, not to the mark at 0:08.5`);
      await page.getByRole("button", { name: "Mark at 0:47.3" }).click();
      expectThat((await at()) === "0:47.3", `a click on the mark at 0:47.3 moves the playhead to ${await at()}`);
      expectThat(
        await page.evaluate(() => !document.activeElement?.classList.contains("bookmark-tick")),
        "a clicked mark keeps the focus, so Space seeks again",
      );
      await ticksInVideo(page);
      // The screenshot: each of the 3 ticks free, the playhead between 2 marks.
      await seekTo(page, 30_000);
      await page.mouse.move(0, HEIGHT - 1);
    },
  },
  {
    name: "editor-bookmarks-lanes",
    scenario: "bookmarks",
    hash: CLUTCH,
    long: true,
    setup: async (page) => {
      // 3 marks on a clip with the subtitle lane and the highlights lane: the ticks stay in the video row.
      await page.locator(".tl-row--highlights .highlight-mark").first().waitFor();
      await page.locator(".tl-row--subs .sub-bar").first().waitFor();
      await page.locator(".bookmark-tick").nth(2).waitFor();
      await ticksInVideo(page);
      await seekTo(page, 0);
      await page.keyboard.press("b");
      const at = await page.locator(".transport-time b").textContent();
      expectThat(at === "0:05.2", `B moves the playhead to ${at}, not to the mark at 0:05.2`);
      await seekTo(page, 9_000);
      await page.mouse.move(0, HEIGHT - 1);
    },
  },
  // Settings > Games (WP-U4): the 12 states of the mockups of WP-D8.
  { name: "settings-games-many", scenario: "games-many", hash: "#/settings/games", mockup: "settings-games-many" },
  {
    name: "settings-games-search",
    scenario: "games-many",
    hash: "#/settings/games",
    mockup: "settings-games-search",
    setup: async (page) => {
      await page.locator(".game").first().waitFor();
      await page.keyboard.press("/");
      await page.keyboard.type("ha");
      await page.locator(".game-count", { hasText: "3/44" }).waitFor();
    },
  },
  {
    name: "settings-games-add",
    scenario: "no-game",
    hash: "#/settings/games",
    mockup: "settings-games-add",
    setup: async (page) => {
      await page.locator(".game").first().waitFor();
      await page.getByRole("button", { name: /Add game/ }).click();
      await page.getByRole("menu", { name: "Add game" }).waitFor();
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("ArrowDown");
    },
  },
  {
    name: "settings-games-added",
    scenario: "no-game",
    hash: "#/settings/games",
    mockup: "settings-games-added",
    setup: async (page) => {
      await page.locator(".game").first().waitFor();
      await page.keyboard.press("a");
      await page.getByRole("menu", { name: "Add game" }).waitFor();
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("Enter");
      await page.locator(".game.is-new", { hasText: "PathOfExile.exe" }).waitFor();
    },
  },
  {
    name: "settings-games-folder",
    hash: "#/settings/games",
    mockup: "settings-games-folder",
    setup: async (page) => {
      await page.locator(".game").first().waitFor();
      await page.evaluate(() => window.fn8Mock?.queuePicks(["E:\\Itch"]));
      await page.getByRole("button", { name: "Add folder" }).click();
      await page.locator(".snackbar", { hasText: "Folder added" }).waitFor();
    },
  },
  {
    name: "settings-games-off",
    hash: "#/settings/games",
    mockup: "settings-games-off",
    setup: async (page) => {
      await page.getByRole("switch", { name: "Record Rocket League" }).focus();
      await page.keyboard.press("Space");
      await page.getByRole("switch", { name: "Record Rocket League", checked: false }).waitFor();
    },
  },
  {
    name: "settings-games-ignored",
    scenario: "capture-tool",
    hash: "#/settings/games",
    mockup: "settings-games-ignored",
    setup: async (page) => {
      await page.locator(".game").first().waitFor();
      await page.getByRole("button", { name: "Ignore ShareX" }).click();
      await page.locator(".snackbar", { hasText: "Ignored" }).waitFor();
      await page.mouse.move(0, HEIGHT - 1);
    },
  },
  {
    name: "settings-games-missing",
    scenario: "folder-missing",
    hash: "#/settings/games",
    mockup: "settings-games-missing",
    setup: async (page) => {
      await page.getByRole("img", { name: "Missing" }).waitFor();
      await page.getByRole("button", { name: "Help: Folders" }).focus();
    },
  },
  { name: "settings-games-empty", scenario: "no-games", hash: "#/settings/games", mockup: "settings-games-empty" },
  {
    name: "settings-games-auto-off",
    scenario: "no-game",
    hash: "#/settings/games",
    mockup: "settings-games-auto-off",
    setup: async (page) => {
      await page.getByRole("switch", { name: "Auto start" }).click({ force: true });
      await page.getByRole("switch", { name: "Auto start", checked: false }).waitFor();
      await page.getByRole("button", { name: "Help: Index" }).focus();
    },
  },
  {
    name: "settings-games-keys",
    hash: "#/settings/games",
    mockup: "settings-games-keys",
    setup: async (page) => {
      await page.locator(".game").first().waitFor();
      await page.keyboard.press("?");
    },
  },
  // WP-MD7: the menu More of a game with its own settings (the tag Custom), its panel Settings,
  // and the panel of the game that records now after a new length (Buffer restarts).
  {
    name: "settings-games-more",
    hash: "#/settings/games",
    setup: async (page) => {
      await page.locator(".game-custom").first().waitFor();
      await page.getByRole("button", { name: "More for Hollow Knight" }).click();
      await page.getByRole("menu", { name: "More for Hollow Knight" }).waitFor();
    },
  },
  {
    name: "settings-games-panel",
    hash: "#/settings/games",
    setup: async (page) => {
      await page.getByRole("button", { name: "More for Hollow Knight" }).click();
      await page.getByRole("menuitem", { name: "Settings" }).click();
      await page.getByRole("region", { name: "Settings of Hollow Knight" }).waitFor();
      await page.getByRole("radio", { name: "Sharp" }).click();
      await page.getByRole("radio", { name: "Sharp", checked: true }).waitFor();
      await page.getByRole("button", { name: "Help: Length" }).hover();
    },
  },
  {
    name: "settings-games-panel-restarts",
    hash: "#/settings/games",
    setup: async (page) => {
      await page.getByRole("button", { name: "More for Valorant" }).click();
      await page.getByRole("menuitem", { name: "Settings" }).click();
      const panel = page.getByRole("region", { name: "Settings of Valorant" });
      await panel.getByRole("button", { name: "Length", exact: true }).click();
      await page.getByRole("menuitemradio", { name: "60 s" }).click();
      await panel.getByText("Buffer restarts").waitFor();
    },
  },
  {
    name: "settings-storage-no-cap",
    hash: "#/settings/storage",
    setup: async (page) => page.getByRole("switch", { name: "Cap" }).click({ force: true }),
  },
  // WP-UP1: a newer package in the local update folder, and the first start after the update.
  {
    name: "library-update",
    scenario: "update",
    hash: "#/library",
    setup: async (page) => page.getByRole("button", { name: "Help: Update ready" }).focus(),
  },
  { name: "settings-app-update", scenario: "update", hash: "#/settings/app" },
  {
    name: "settings-app-updated",
    scenario: "updated",
    hash: "#/library",
    setup: async (page) => {
      await page.locator(".snackbar", { hasText: "Updated" }).hover();
    },
  },
  // WP-UP2: the Check button of the row Version, in each state.
  {
    name: "settings-app-checking",
    scenario: "update-none",
    hash: "#/settings/app",
    setup: async (page) => void (await page.getByRole("button", { name: "Checking" }).waitFor()),
  },
  {
    name: "settings-app-up-to-date",
    scenario: "update-none",
    hash: "#/settings/app",
    setup: async (page) => void (await page.getByText("Up to date").waitFor()),
  },
  {
    name: "settings-app-update-ready",
    scenario: "update-ready",
    hash: "#/settings/app",
    setup: async (page) => {
      await page.getByRole("button", { name: "Check", exact: true }).click();
      await page.getByText("Update ready").waitFor();
    },
  },
  {
    name: "settings-app-check-failed",
    scenario: "update-error",
    hash: "#/settings/app",
    setup: async (page) => void (await page.getByText("Check failed").waitFor()),
  },
  { name: "settings-app-dev", scenario: "update-dev", hash: "#/settings/app" },
  // WP-UP3: the download of an online release, with Cancel, and the Online check switch off.
  {
    name: "library-update-downloading",
    scenario: "update-slow",
    hash: "#/library",
    setup: async (page) => {
      await page.getByRole("button", { name: "Install" }).click();
      await page.getByText("12.5/31.8 MB").waitFor();
    },
  },
  {
    name: "settings-app-online-check-off",
    hash: "#/settings/app",
    setup: async (page) => {
      await page.getByRole("switch", { name: "Online check" }).click({ force: true });
      await page.getByRole("switch", { name: "Online check", checked: false }).waitFor();
    },
  },
  // WP-U10: the rows Last F8 and Logs of Settings > App (design/v2/spec.md section 19).
  ...LOG_STATES(),
  { name: "first-run-1", scenario: "first-run", hash: "#/setup/1", mockup: "first-run-1" },
  { name: "first-run-1-failed", scenario: "first-run-failed", hash: "#/setup/1", mockup: "first-run-1-failed" },
  { name: "first-run-2", scenario: "first-run", hash: "#/setup/2", mockup: "first-run-2" },
  { name: "first-run-3", scenario: "first-run", hash: "#/setup/3", mockup: "first-run-3" },
  {
    name: "first-run-3-done",
    scenario: "first-run",
    hash: "#/setup/3",
    mockup: "first-run-3-done",
    setup: async (page) => {
      await page.locator("p", { hasText: "Press F8" }).waitFor();
      await page.keyboard.press("F8");
      await page.getByText("Received").waitFor();
    },
  },
  // Resolution, Advanced, the GPU list and the export queue (WP-U6): the states of the mockups of WP-D10.
  {
    name: "settings-advanced-off",
    hash: "#/settings/clip",
    mockup: "settings-advanced-off",
    setup: async (page) => {
      await page.getByRole("radiogroup", { name: "Resolution", exact: true }).getByRole("radio", { name: "1080p" }).click();
      await page.getByRole("button", { name: "Help: Advanced" }).hover();
    },
  },
  {
    name: "settings-resolution-smaller",
    scenario: "resolution-smaller",
    hash: "#/settings/clip",
    mockup: "settings-resolution-smaller",
    setup: async (page) => page.getByRole("button", { name: "Help: Output" }).hover(),
  },
  {
    name: "settings-resolution-low",
    hash: "#/settings/clip",
    mockup: "settings-resolution-low",
    setup: async (page) => {
      await page.getByRole("radiogroup", { name: "Resolution", exact: true }).getByRole("radio", { name: "1440p" }).click();
      await page.locator(".infobar", { hasText: "Low quality" }).waitFor();
    },
  },
  { name: "settings-advanced", scenario: "advanced", hash: "#/settings/clip", mockup: "settings-advanced" },
  { name: "settings-advanced-bitrate", scenario: "advanced-bitrate", hash: "#/settings/clip", mockup: "settings-advanced-bitrate" },
  {
    name: "settings-advanced-quality",
    scenario: "advanced-quality",
    hash: "#/settings/clip",
    mockup: "settings-advanced-quality",
    setup: async (page) => page.getByRole("button", { name: "Help: Limit" }).hover(),
  },
  {
    name: "settings-advanced-gpu",
    scenario: "advanced-gpu",
    hash: "#/settings/clip",
    mockup: "settings-advanced-gpu",
    setup: async (page) => {
      await page.getByRole("button", { name: "GPU", exact: true }).click();
      await page.getByRole("menu", { name: "GPU" }).waitFor();
    },
  },
  { name: "settings-advanced-amd", scenario: "amd", hash: "#/settings/clip", mockup: "settings-advanced-amd" },
  {
    name: "settings-advanced-no-av1",
    scenario: "amd-no-av1",
    hash: "#/settings/clip",
    mockup: "settings-advanced-no-av1",
    setup: async (page) => page.getByRole("button", { name: "Help: Encoder" }).hover(),
  },
  {
    name: "settings-advanced-no-encoder",
    scenario: "no-encoder",
    hash: "#/settings/clip",
    mockup: "settings-advanced-no-encoder",
    setup: async (page) => page.getByRole("button", { name: "Help: Encoder" }).hover(),
  },
  {
    name: "editor-export-advanced",
    scenario: "advanced",
    hash: CLUTCH,
    mockup: "editor-export-advanced",
    setup: async (page) => customAdvanced(page, "Limit"),
  },
  {
    name: "editor-export-bitrate",
    scenario: "advanced",
    hash: CLUTCH,
    mockup: "editor-export-bitrate",
    setup: async (page) => customAdvanced(page, "Bitrate"),
  },
  {
    name: "editor-export-quality",
    scenario: "advanced",
    hash: CLUTCH,
    mockup: "editor-export-quality",
    setup: async (page) => customAdvanced(page, "Quality"),
  },
  { name: "export-queue", scenario: "queue", hash: "#/library", mockup: "export-queue", setup: openQueue },
  { name: "export-queue-running", scenario: "queue-running", hash: MALENIA, mockup: "export-queue-running", setup: openQueue },
  { name: "export-queue-done", scenario: "queue-done", hash: "#/library", mockup: "export-queue-done", setup: openQueue },
  { name: "export-queue-failed", scenario: "queue-failed", hash: "#/library", mockup: "export-queue-failed", setup: openQueue },
  { name: "export-queue-empty", hash: "#/settings/clip", mockup: "export-queue-empty", setup: openQueue },
  { name: "export-queue-waiting", scenario: "queue-waiting", hash: "#/library", mockup: "export-queue-waiting", setup: openQueue },
  // Clip versions (WP-U7): the library, the card menu, Original, the queue and the highest panel.
  {
    name: "library-edited",
    scenario: "versions",
    hash: "#/library",
    mockup: "library-edited",
    setup: async (page) => {
      // A Save of the Malenia clip is done while the library shows.
      await page.evaluate(async (path) => {
        const mock = window.fn8Mock!;
        mock.exportMs = 100;
        const edits = (await mock.getClipEdits(path))!;
        await mock.queueExport({ clip_path: path, edits, target: { kind: "fit_20mb" }, copy_to_clipboard: false, keyframe_copy: false, output: "save" });
      }, MALENIA_PATH);
      await page.locator(".snackbar", { hasText: "Saved" }).waitFor();
      await page.mouse.move(0, HEIGHT - 1);
    },
  },
  {
    name: "library-edited-menu",
    scenario: "versions",
    hash: "#/library",
    mockup: "library-edited-menu",
    setup: async (page) => {
      await card(page, "Malenia, finally").hover();
      await card(page, "Malenia, finally").getByRole("button", { name: "More" }).click();
      await page.getByRole("menuitem", { name: "Original" }).waitFor();
    },
  },
  {
    name: "library-original",
    scenario: "versions",
    hash: "#/library",
    mockup: "library-original",
    setup: async (page) => {
      await card(page, "Malenia, finally").hover();
      await card(page, "Malenia, finally").getByRole("button", { name: "More" }).click();
      await page.getByRole("menuitem", { name: "Original" }).click();
      await page.locator(".snackbar", { hasText: "Original" }).waitFor();
      await page.mouse.move(0, HEIGHT - 1);
    },
  },
  // The status marks and the hover preview of the clip cards (WP-MD3). No mockup.
  {
    name: "library-card-marks",
    scenario: "card-marks",
    hash: "#/library",
    setup: async (page) => {
      await page.locator('.thumb-status[data-mark="broken"]').waitFor();
      await page.mouse.move(0, HEIGHT - 1);
    },
  },
  {
    name: "library-preview",
    hash: "#/library",
    setup: async (page) => {
      await page.locator(".clip-card .thumb").first().hover();
      await page.locator(".thumb-preview.is-started").waitFor();
    },
  },
  { name: "export-queue-save", scenario: "queue-save", hash: "#/library", mockup: "export-queue-save", setup: openQueue },
  {
    name: "editor-save-advanced",
    scenario: "advanced",
    hash: CLUTCH,
    mockup: "editor-save-advanced",
    setup: async (page) => {
      // An older edited version of Fit 50 MB, then the new target Custom: the edits are not saved.
      await page.locator(".size-meter").waitFor();
      await page.evaluate(() => (window.fn8Mock!.exportMs = 100));
      await select(page, 4, 24, 30);
      await page.keyboard.press("3");
      await page.keyboard.press("Control+s");
      await page.locator('.save-btn[data-state="saved"]').waitFor();
      await customAdvanced(page, "Limit");
      await page.locator('.save-btn[data-state="save"]').waitFor();
    },
  },
  // The subtitles (WP-U9, design/v2/spec.md section 18.2): the tab, the lane, the picture, the model, the job, the settings, the queue.
  ...SUBTITLE_STATES(),
  // Several speakers (WP-U12, design/v2/spec.md section 22.2): the workspace, the lanes, the panel, the picture, the wheel, the settings.
  ...SPEAKER_STATES(),
  // Highlights (WP-AC8, design/v2/spec.md section 20.2): the 13 mockups of the window and the rules of the states between them.
  ...HIGHLIGHT_STATES(),
];

/** `Export` of the row Logs, then the word Exporting (the scenario `logs-slow` keeps it). */
async function startLogExport(page: Page) {
  const button = page.getByRole("button", { name: "Export logs" });
  await button.click();
  await button.filter({ hasText: "Exporting" }).waitFor();
}

/** Settings > PC check and the line PC check of the first run (design/v2/spec.md section 21.2): each state of the 5 mockups and of the sheet. */
function PC_CHECK_STATES(): State[] {
  const PC = "#/settings/pc-check";
  const SHEET = "components-pc-check";
  const list = (page: Page) => page.locator('[data-pc-found="done"]').waitFor();
  /** `Run`, then the word of the button or the info bar that the scenario gives. */
  const run = (done: string) => async (page: Page) => {
    await list(page);
    await page.getByRole("button", { name: "Run PC check" }).click();
    await page.locator(`.pc-run:text("${done}"), .infobar:has-text("${done}")`).first().waitFor();
  };
  return [
    {
      name: "settings-pc-check",
      hash: PC,
      mockup: "settings-pc-check",
      setup: async (page) => {
        await page.locator(".pc-finding").first().waitFor();
        await page.getByRole("button", { name: "Help: Valorant" }).hover();
      },
    },
    { name: "settings-pc-check-clear", scenario: "pc-check-clear", hash: PC, mockup: "settings-pc-check-clear", setup: list },
    { name: "settings-pc-check-running", scenario: "pc-check-running", hash: PC, mockup: "settings-pc-check-running", setup: run("Running") },
    { name: "settings-pc-check-first", scenario: "pc-check-first", hash: PC, mockup: SHEET, setup: async (page) => page.locator('[data-pc-found="first"]').waitFor() },
    { name: "settings-pc-check-failed", scenario: "pc-check-failed", hash: PC, mockup: SHEET, setup: run("PC check failed") },
    { name: "settings-pc-check-long", scenario: "pc-check-long", hash: PC, mockup: SHEET, setup: list },
    { name: "first-run-1-pc", scenario: "first-run-pc", hash: "#/setup/1", mockup: "first-run-1-pc", setup: async (page) => page.locator('[data-pc-line="done"]').waitFor() },
    {
      name: "first-run-1-pc-clear",
      scenario: "first-run-pc-clear",
      hash: "#/setup/1",
      mockup: "first-run-1-pc-clear",
      setup: async (page) => page.locator('[data-pc-line="done"]').waitFor(),
    },
  ];
}

/** The rows Last F8 and Logs (design/v2/spec.md section 19.2): each state of the 6 mockups. The tooltip of a mockup shows on keyboard focus. */
function LOG_STATES(): State[] {
  const APP = "#/settings/app";
  const SHEET = "components-logs";
  const help = (subject: string) => async (page: Page) => {
    await page.locator("[data-press]").waitFor();
    await page.getByRole("button", { name: `Help: ${subject}` }).focus();
  };
  const exported = (text: string) => async (page: Page) => {
    await page.locator("[data-logs] .path").waitFor();
    await page.getByRole("button", { name: "Export logs" }).click();
    await page.locator(".snackbar", { hasText: text }).hover();
  };
  const failed = (title: string) => async (page: Page) => {
    await page.locator("[data-logs] .path").waitFor();
    await page.getByRole("button", { name: "Export logs" }).click();
    await page.locator(".infobar", { hasText: title }).waitFor();
  };
  return [
    { name: "settings-app-logs", hash: APP, mockup: "settings-app-logs", setup: help("Logs") },
    {
      name: "settings-app-logs-running",
      scenario: "logs-slow",
      hash: APP,
      mockup: "settings-app-logs-running",
      setup: async (page) => {
        await startLogExport(page);
        // A second click while the export runs does nothing (spec section 19.4 rule 1), and the focus stays on the button (rule 4).
        await page.getByRole("button", { name: "Export logs" }).click({ force: true });
        await page.waitForTimeout(100);
        const calls = await page.evaluate(() => window.fn8Mock!.audit.logExports);
        if (calls !== 1) throw new Error(`2 clicks on Export started ${calls} exports while the first one ran, the limit is 1`);
        const focus = await page.evaluate(() => document.activeElement?.getAttribute("aria-label"));
        if (focus !== "Export logs") throw new Error(`the focus is on '${focus}' while the export runs, not on Export`);
      },
    },
    { name: "settings-app-logs-done", hash: APP, mockup: "settings-app-logs-done", setup: exported("Copied") },
    { name: "settings-app-logs-saved", scenario: "logs-not-copied", hash: APP, mockup: SHEET, setup: exported("Saved") },
    { name: "settings-app-logs-failed", scenario: "logs-disk-full", hash: APP, mockup: "settings-app-logs-failed", setup: failed("Disk full") },
    { name: "settings-app-logs-no-access", scenario: "logs-no-access", hash: APP, mockup: SHEET, setup: failed("No access") },
    { name: "settings-app-logs-export-failed", scenario: "logs-failed", hash: APP, mockup: SHEET, setup: failed("Export failed") },
    { name: "settings-app-logs-long-path", scenario: "logs-long-path", hash: APP, mockup: SHEET, setup: help("Logs") },
    { name: "settings-app-logs-no-folder", scenario: "logs-no-folder", hash: APP },
    { name: "settings-app-logs-press", scenario: "press-none", hash: APP, mockup: "settings-app-logs-press", setup: help("Last F8") },
    { name: "settings-app-logs-press-old", scenario: "press-old", hash: APP, mockup: SHEET, setup: help("Last F8") },
    { name: "settings-app-logs-press-saving", scenario: "press-saving", hash: APP, mockup: SHEET, setup: help("Last F8") },
    { name: "settings-app-logs-press-buffer-off", scenario: "press-buffer-off", hash: APP, mockup: SHEET, setup: help("Last F8") },
    { name: "settings-app-logs-press-save-failed", scenario: "press-save-failed", hash: APP, mockup: SHEET, setup: help("Last F8") },
    { name: "settings-app-logs-press-no-frames", scenario: "press-no-frames", hash: APP, mockup: SHEET, setup: help("Last F8") },
    { name: "settings-app-logs-press-disk-full", scenario: "press-disk-full", hash: APP, setup: help("Last F8") },
    { name: "settings-app-logs-press-test", scenario: "press-test", hash: APP, mockup: SHEET, setup: help("Last F8") },
    { name: "settings-app-logs-press-other-day", scenario: "press-other-day", hash: APP, mockup: SHEET },
    { name: "settings-app-logs-not-running", scenario: "no-recorder", hash: APP, mockup: SHEET, setup: help("Last F8") },
  ];
}

/** The tab `Subtitles` of the editor: a click on the tab starts no job (spec section 18.4 rule 4). */
async function subtitlesTab(page: Page) {
  await page.getByRole("tab", { name: "Subtitles" }).click();
  await page.locator(".panel[aria-label='Subtitles']").waitFor();
}

/** The editor of the clip of the mockups with the tab `Subtitles`, the playhead at 0:10.1 and line 4 (`he is low, he is one shot`) selected. */
async function lineFour(page: Page) {
  await page.locator(".tl-row--subs").waitFor();
  await page.keyboard.press("u");
  await page.locator(".panel[aria-label='Subtitles']").waitFor({ timeout: 5_000 });
  await seekTo(page, 10_100);
  await page.locator(".sub-row").nth(3).click();
  await page.locator('.sub-row[aria-selected="true"]').waitFor();
  await page.mouse.move(0, HEIGHT - 1);
}

function SUBTITLE_STATES(): State[] {
  const FLICK = "#/editor/" + encodeURIComponent("C:\\Users\\Sam\\Videos\\fn8\\Valorant\\Valorant 2026-12-02 20-31-33.mp4");
  return [
    { name: "editor-subtitles", scenario: "subtitles", hash: CLUTCH, mockup: "editor-subtitles", long: true, setup: lineFour },
    {
      name: "editor-subtitles-pop",
      scenario: "subtitles-pop",
      hash: CLUTCH,
      mockup: "editor-subtitles-pop",
      long: true,
      setup: async (page) => {
        await lineFour(page);
        await page.locator(".video-subs .is-now").waitFor();
        await page.locator(".video-subs").hover();
      },
    },
    {
      name: "editor-subtitles-crop",
      scenario: "subtitles-crop",
      hash: CLUTCH,
      mockup: "editor-subtitles-crop",
      long: true,
      setup: async (page) => {
        await lineFour(page);
        await page.locator(".video-subs .is-now").waitFor();
      },
    },
    {
      name: "editor-subtitles-edit",
      scenario: "subtitles",
      hash: CLUTCH,
      mockup: "editor-subtitles-edit",
      long: true,
      setup: async (page) => {
        await lineFour(page);
        await page.keyboard.press("Enter");
        const field = page.getByRole("textbox", { name: "Words of line 4" });
        await field.waitFor();
        // The caret between `low,` and `he`.
        await field.evaluate((input: HTMLInputElement) => input.setSelectionRange(10, 10));
        await field.press("ArrowRight");
        await field.press("ArrowLeft");
      },
    },
    {
      name: "editor-subtitles-font",
      scenario: "subtitles",
      hash: CLUTCH,
      mockup: "editor-subtitles-font",
      long: true,
      setup: async (page) => {
        await lineFour(page);
        await page.getByRole("button", { name: "Font" }).click();
        await page.getByRole("menuitemradio", { name: "Impact" }).hover();
      },
    },
    {
      name: "editor-subtitles-menu",
      scenario: "subtitles",
      hash: CLUTCH,
      mockup: "editor-subtitles-menu",
      long: true,
      setup: async (page) => {
        await lineFour(page);
        await page.locator(".sub-head").getByRole("button", { name: "More" }).click();
        await page.getByRole("menuitem", { name: "Remove subtitles" }).waitFor();
      },
    },
    {
      name: "editor-subtitles-keys",
      scenario: "subtitles",
      hash: CLUTCH,
      mockup: "editor-subtitles-keys",
      setup: async (page) => {
        await page.locator(".tl-row--subs").waitFor();
        await page.keyboard.press("?");
      },
    },
    {
      name: "editor-subtitles-export",
      scenario: "subtitles",
      hash: CLUTCH,
      mockup: "editor-subtitles-export",
      long: true,
      setup: async (page) => {
        await page.locator(".tl-row--subs").waitFor();
        await seekTo(page, 10_100);
        await page.locator('.save-btn[data-state="save"]').waitFor();
      },
    },
    {
      name: "editor-subtitles-advanced",
      scenario: "advanced",
      hash: CLUTCH,
      mockup: "editor-subtitles-advanced",
      setup: async (page) => {
        // The highest export panel of section 16.4 with the 2 tabs (spec section 18.4 rule 2).
        await page.locator(".size-meter").waitFor();
        await page.evaluate(() => (window.fn8Mock!.exportMs = 100));
        await select(page, 4, 24, 30);
        await page.keyboard.press("3");
        await page.keyboard.press("Control+s");
        await page.locator('.save-btn[data-state="saved"]').waitFor();
        await customAdvanced(page, "Limit");
        await page.locator('.save-btn[data-state="save"]').waitFor();
      },
    },
    { name: "editor-subtitles-empty", hash: CLUTCH, mockup: "editor-subtitles-empty", setup: subtitlesTab },
    { name: "editor-subtitles-model", scenario: "subtitles-model", hash: CLUTCH, mockup: "editor-subtitles-model", setup: subtitlesTab },
    { name: "editor-subtitles-download", scenario: "subtitles-download", hash: CLUTCH, mockup: "editor-subtitles-download", setup: subtitlesTab },
    {
      name: "editor-subtitles-failed",
      scenario: "subtitles-failed",
      hash: CLUTCH,
      mockup: "editor-subtitles-failed",
      setup: async (page) => {
        await subtitlesTab(page);
        await page.locator(".infobar", { hasText: "Download failed" }).waitFor();
      },
    },
    {
      name: "editor-subtitles-running",
      scenario: "subtitles-running",
      hash: CLUTCH,
      mockup: "editor-subtitles-running",
      setup: async (page) => {
        await subtitlesTab(page);
        await page.locator('.sub-job[data-state="running"]').waitFor();
      },
    },
    { name: "editor-subtitles-none", scenario: "subtitles-none", hash: CLUTCH, mockup: "editor-subtitles-none", setup: subtitlesTab },
    {
      name: "editor-subtitles-mix",
      scenario: "subtitles-mix",
      hash: FLICK,
      mockup: "editor-subtitles-mix",
      long: true,
      setup: lineFour,
    },
    {
      // A Start with U: the job of the clip runs, and the tab shows its progress (spec section 18.4 rule 3).
      name: "editor-subtitles-start",
      hash: CLUTCH,
      setup: async (page) => {
        await page.locator(".size-meter").waitFor();
        await page.evaluate(() => (window.fn8Mock!.exportMs = 60_000));
        await page.keyboard.press("u");
        await page.locator('.sub-job[data-state="running"]').waitFor();
      },
    },
    {
      // The lines of a muted track: dashed bars, gray rows with a line through the words (spec section 18.6 rule 10).
      name: "editor-subtitles-muted",
      scenario: "subtitles",
      hash: CLUTCH,
      long: true,
      setup: async (page) => {
        await lineFour(page);
        await page.keyboard.press("Shift+Digit2");
        await page.locator(".sub-bar.is-off").first().waitFor();
      },
    },
    {
      // A clip with only a Game track (spec section 18.5).
      name: "editor-subtitles-no-voice",
      hash: MIRAGE,
      setup: async (page) => {
        await subtitlesTab(page);
        await page.locator(".infobar", { hasText: "No voice track" }).waitFor();
      },
    },
    { name: "settings-subtitles", scenario: "subtitles-model", hash: "#/settings/subtitles", mockup: "settings-subtitles" },
    { name: "settings-subtitles-download", scenario: "subtitles-download", hash: "#/settings/subtitles", mockup: "settings-subtitles-download" },
    { name: "settings-subtitles-failed", scenario: "subtitles-failed", hash: "#/settings/subtitles", mockup: "settings-subtitles-failed" },
    {
      name: "settings-subtitles-ready",
      hash: "#/settings/subtitles",
      mockup: "settings-subtitles-ready",
      setup: async (page) => {
        await page.getByRole("switch", { name: "Auto subtitles" }).click({ force: true });
        await page.locator('[data-auto-subtitles] input[role="switch"]:checked').waitFor({ state: "attached" });
      },
    },
    {
      name: "settings-subtitles-removed",
      hash: "#/settings/subtitles",
      setup: async (page) => {
        // The row Model: the rows Voice model and Voices have buttons Remove too (section 22.10).
        await page.locator('[data-model="ready"]').getByRole("button", { name: "Remove", exact: true }).click();
        await page.locator(".snackbar", { hasText: "Model removed" }).waitFor();
        await page.locator('[data-model="none"]').waitFor();
      },
    },
    { name: "export-queue-subtitles", scenario: "queue-subtitles", hash: "#/library", mockup: "export-queue-subtitles", setup: openQueue },
  ];
}

/** The workspace of a clip with subtitles: U from the tab Export, the playhead at `ms`, and line `line` (1-based) selected; 0 selects no line. */
async function workspaceAt(page: Page, ms: number, line = 0) {
  await page.locator(".tl-row--subs").waitFor();
  await page.keyboard.press("u");
  await page.locator(".timeline--workspace").waitFor({ timeout: 5_000 });
  await seekTo(page, ms);
  if (line > 0) {
    await page.locator(`.sub-row[data-line="${line}"]`).click();
    await page.locator(`.sub-row[data-line="${line}"][aria-selected="true"]`).waitFor();
  }
  await page.mouse.move(0, HEIGHT - 1);
}

/** The lane of speaker `number` in the workspace. */
const laneOf = (page: Page, number: number) => page.locator(`.tl-row--speaker[data-speaker="${number}"]`);

/** The tab Export of the clip of the mockups of section 18 with line 4 selected in the one subtitle lane. */
async function exportLineFour(page: Page) {
  await page.locator(".tl-row--subs").waitFor();
  await seekTo(page, 10_100);
  // Near the start of the bar: the playhead at 0:10.1 lies on its middle.
  await page.locator(".tl-row--subs .sub-bar").nth(3).click({ position: { x: 4, y: 8 } });
  await page.locator(".tl-row--subs .sub-bar.is-selected").waitFor();
  await page.mouse.move(0, HEIGHT - 1);
}

/** The workspace of the clip Team wipe at 0:09.8 with line 7 (Mira) selected: 2 lines on the picture. */
const teamLineSeven = (page: Page) => workspaceAt(page, 9_800, 7);

/** The color wheel of Mira open in the panel. */
async function openWheel(page: Page) {
  await teamLineSeven(page);
  await page.locator(".spk-block").getByRole("button", { name: "Wheel" }).click();
  await page.locator(".wheel-pop").waitFor();
}

/** Settings > Subtitles with the voices that the mock remembers. */
async function voiceRows(page: Page) {
  await page.locator(".voice").first().waitFor();
}

function SPEAKER_STATES(): State[] {
  const SHEET = "components-speakers";
  const team = (setup: (page: Page) => Promise<void>): Pick<State, "scenario" | "hash" | "long" | "setup"> => ({ scenario: "speakers", hash: TEAM_WIPE, long: true, setup });
  return [
    { name: "editor-speakers", mockup: "editor-speakers", ...team((page) => workspaceAt(page, 9_800, 7)) },
    { name: "editor-speakers-2", scenario: "subtitles", hash: CLUTCH, mockup: "editor-speakers-2", long: true, setup: (page) => workspaceAt(page, 10_100, 4) },
    { name: "editor-speakers-1", scenario: "speakers-1", hash: NINJA_DEFUSE, mockup: "editor-speakers-1", long: true, setup: (page) => workspaceAt(page, 6_900, 2) },
    {
      name: "editor-speakers-rename",
      mockup: "editor-speakers-rename",
      ...team(async (page) => {
        await workspaceAt(page, 5_600);
        await laneOf(page, 4).locator(".spk-name").click();
        await page.keyboard.press("Enter");
        await page.getByRole("textbox", { name: "Name of speaker 4" }).pressSequentially("Le");
        await page.getByRole("menu", { name: "Voices" }).getByText("Lena").waitFor();
        await page.keyboard.press("ArrowDown");
      }),
    },
    {
      name: "editor-speakers-menu",
      mockup: "editor-speakers-menu",
      ...team(async (page) => {
        await workspaceAt(page, 12_700);
        await laneOf(page, 7).locator(".spk-name").click();
        await page.locator(".spk-block").getByRole("button", { name: "More" }).click();
        await page.getByRole("menuitem", { name: "Merge into" }).click();
        await page.getByRole("menu", { name: "Merge into" }).getByRole("menuitem", { name: /Mira/ }).hover();
      }),
    },
    {
      name: "editor-speakers-move",
      mockup: "editor-speakers-move",
      ...team(async (page) => {
        await workspaceAt(page, 24_300, 20);
        // A drag of line 20 from the lane of speaker 7 to the lane of Jonas (speaker 3): the drop is not done yet.
        const bar = (await page.locator('.sub-bar[data-line="20"]').boundingBox())!;
        const target = (await laneOf(page, 3).locator(".tl-body").boundingBox())!;
        // Between the playhead at 0:24.3 and the end of the bar: both lie on the bar and take a drag of their own.
        await page.mouse.move(bar.x + bar.width * 0.7, bar.y + bar.height / 2);
        await page.mouse.down();
        await page.mouse.move(bar.x + bar.width * 0.7, target.y + target.height / 2, { steps: 6 });
        await laneOf(page, 3).locator(".sub-drop").waitFor();
      }),
    },
    {
      name: "editor-speakers-hidden",
      mockup: "editor-speakers-hidden",
      ...team(async (page) => {
        await workspaceAt(page, 9_800, 8);
        await page.keyboard.press("Shift+H");
        await page.locator(".tl-row--speaker.is-hidden").nth(5).waitFor();
      }),
    },
    { name: "editor-speakers-pop", scenario: "speakers-pop", hash: TEAM_WIPE, mockup: "editor-speakers-pop", long: true, setup: (page) => workspaceAt(page, 9_800, 7) },
    {
      name: "editor-speakers-unfold",
      mockup: "editor-speakers-unfold",
      ...team(async (page) => {
        await workspaceAt(page, 9_800, 7);
        await page.getByRole("button", { name: "Unfold Mira" }).click();
        await laneOf(page, 2).locator(".spk-wave .wave-peak").waitFor();
        await page.mouse.move(0, HEIGHT - 1);
      }),
    },
    {
      name: "editor-speakers-clip",
      mockup: "editor-speakers-clip",
      ...team(async (page) => {
        await workspaceAt(page, 9_800, 7);
        await page.getByRole("button", { name: "Unfold video and sound" }).click();
        await page.locator(".timeline--workspace .lane").first().waitFor();
        await page.mouse.move(0, HEIGHT - 1);
      }),
    },
    {
      name: "editor-speakers-filter",
      mockup: "editor-speakers-filter",
      ...team(async (page) => {
        await workspaceAt(page, 9_800, 7);
        await page.getByRole("button", { name: "Lines of" }).click();
        await page.getByRole("menu", { name: "Lines of" }).getByText("2 Mira").click();
        await page.locator('.spk-filter[data-filter="2"]').waitFor();
        await page.getByRole("button", { name: "Lines of" }).click();
        await page.getByRole("menu", { name: "Lines of" }).waitFor();
      }),
    },
    {
      name: "editor-speakers-limit",
      scenario: "speakers-limit",
      hash: TEAM_WIPE,
      mockup: "editor-speakers-limit",
      long: true,
      setup: async (page) => {
        await workspaceAt(page, 24_300, 20);
        await page.locator(".infobar", { hasText: "Speaker limit" }).waitFor();
        await page.getByRole("button", { name: "Lines of" }).click();
        await page.getByRole("menu", { name: "Lines of" }).getByText("Unsure").click();
        await page.locator('.spk-filter[data-filter="-1"]').waitFor();
        await page.mouse.move(0, HEIGHT - 1);
      },
    },
    { name: "editor-speakers-mix", scenario: "speakers-mix", hash: WIDOW, mockup: "editor-speakers-mix", long: true, setup: (page) => workspaceAt(page, 11_300, 3) },
    {
      name: "editor-speakers-not-split",
      scenario: "speakers-not-split",
      hash: CLUTCH,
      mockup: "editor-speakers-not-split",
      long: true,
      setup: async (page) => {
        await workspaceAt(page, 10_100, 4);
        await page.locator(".infobar", { hasText: "Not split" }).waitFor();
      },
    },
    {
      // The voice model is not on the disk: the info bar Voice model with Download (spec section 22.11).
      name: "editor-speakers-no-model",
      scenario: "speakers-no-model",
      hash: CLUTCH,
      mockup: SHEET,
      long: true,
      setup: async (page) => {
        await workspaceAt(page, 10_100, 4);
        await page.locator(".infobar", { hasText: "Voice model" }).getByRole("button", { name: "Download" }).waitFor();
      },
    },
    {
      name: "editor-speakers-keys",
      mockup: "editor-speakers-keys",
      ...team(async (page) => {
        await workspaceAt(page, 9_800, 7);
        await page.keyboard.press("?");
        await page.locator(".keys-list").waitFor();
      }),
    },
    {
      name: "editor-speakers-export",
      scenario: "speakers",
      hash: TEAM_WIPE,
      mockup: "editor-speakers-export",
      long: true,
      setup: async (page) => {
        await page.locator(".tl-row--subs").waitFor();
        await seekTo(page, 9_800);
        await page.locator(".tl-row--subs .sub-bar--upper").first().waitFor();
      },
    },
    {
      name: "editor-speakers-running",
      scenario: "speakers-running",
      hash: TEAM_WIPE,
      mockup: "editor-speakers-running",
      setup: async (page) => {
        await subtitlesTab(page);
        await page.locator('.sub-job[data-state="running"]', { hasText: "Splitting voices" }).waitFor();
      },
    },
    {
      name: "editor-speakers-wheel",
      mockup: "editor-speakers-wheel",
      ...team(async (page) => {
        await workspaceAt(page, 9_800, 7);
        await page.locator(".spk-block").getByRole("button", { name: "Wheel" }).click();
        await page.getByRole("dialog", { name: "Wheel: Color of Mira" }).waitFor();
        // The keys of the wheel: Down takes the next ring, Right the next hue; each key sets the color at once.
        await page.keyboard.press("ArrowDown");
        await page.keyboard.press("ArrowRight");
        const value = await page.locator(".wheel-value").first().textContent();
        const hex = await page.getByRole("textbox", { name: "Color as a hex value" }).inputValue();
        expectThat(value === hex && /^#[0-9A-F]{6}$/.test(hex), `the wheel shows ${value}, and the hex field of the speaker has ${hex}`);
        expectThat((await page.locator(".video-subs[data-speaker='2']").getAttribute("style"))?.includes(hex) ?? false, `the line of Mira on the picture does not have the color ${hex} of the wheel`);
        await page.mouse.move(0, HEIGHT - 1);
      }),
    },
    { name: "settings-subtitles-voices", scenario: "speakers", hash: "#/settings/subtitles", mockup: "settings-subtitles-voices", setup: async (page) => void (await page.locator(".voice").first().waitFor()) },
    {
      name: "settings-subtitles-voices-empty",
      scenario: "speakers-voices-empty",
      hash: "#/settings/subtitles",
      mockup: "settings-subtitles-voices-empty",
      setup: async (page) => void (await page.locator(".voice-empty").waitFor()),
    },
    {
      // The cross of a voice: the snackbar Voice removed with the name and Undo (spec section 22.13).
      name: "settings-subtitles-voice-removed",
      scenario: "speakers",
      hash: "#/settings/subtitles",
      mockup: SHEET,
      setup: async (page) => {
        await page.getByRole("button", { name: "Remove Lena" }).click();
        await page.locator(".snackbar", { hasText: "Voice removed" }).waitFor();
        expectThat((await page.locator(".voice").count()) === 4, `Remove of 1 of 5 voices leaves ${await page.locator(".voice").count()} voices in the list`);
      },
    },
  ];
}

/** The tab `Highlights` of the library, and the first card of the list. */
async function highlightsTab(page: Page) {
  await page.locator(".list-tab", { hasText: "Highlights" }).click();
  await page.locator('.library-main[data-list="highlights"]').waitFor();
  await page.locator('.library-main[data-list="highlights"] .clip-card, .library-main[data-list="highlights"] .empty').first().waitFor();
}

/** The list Highlights with `Expires next` pressed. */
async function expiresNext(page: Page) {
  await highlightsTab(page);
  await page.locator(".expires-btn").click();
  await page.locator('.expires-btn[aria-pressed="true"]').waitFor();
}

/** Settings > Highlights with the list of the games (or the 2 rows of a section that is off). */
async function highlightsSection(page: Page) {
  await page.locator(".setting[data-highlights]").waitFor();
  if ((await page.locator('.setting[data-highlights="on"]').count()) > 0) await page.locator(".highlight-game").first().waitFor();
}

/** The editor of the clip `3 KILLS` with its highlights lane. */
async function highlightsLane(page: Page) {
  await page.locator(".tl-row--highlights .highlight-mark").first().waitFor();
}

/** A check of a state: throws with the text when it fails, so the run reports it. */
function expectThat(ok: boolean, text: string) {
  if (!ok) throw new Error(text);
}

function HIGHLIGHT_STATES(): State[] {
  const SHEET = "components-highlights";
  const audit = (page: Page) => page.evaluate(() => window.fn8Mock!.audit);
  const tabCount = (page: Page, name: string) => page.locator(".list-tab", { hasText: name }).locator(".nav-count").textContent();
  return [
    { name: "settings-highlights", scenario: "highlights", hash: "#/settings/highlights", mockup: "settings-highlights", setup: highlightsSection },
    {
      name: "settings-highlights-off",
      hash: "#/settings/highlights",
      mockup: "settings-highlights-off",
      setup: async (page) => {
        await highlightsSection(page);
        await page.getByRole("button", { name: "Help: Save highlights" }).focus();
      },
    },
    {
      name: "settings-highlights-first",
      scenario: "highlights-first",
      hash: "#/settings/highlights",
      mockup: "settings-highlights-first",
      setup: async (page) => {
        await highlightsSection(page);
        await page.getByRole("switch", { name: "Save highlights" }).click({ force: true });
        await page.locator(".highlight-game").first().waitFor();
        // Rule 3 of spec section 20.4: the first time, the tooltip of Reads opens by itself, with the focus on its glyph.
        await page.waitForFunction(() => document.activeElement?.getAttribute("aria-label") === "Help: Reads", null, { timeout: 2_000 });
        const kinds = await page.locator("[data-highlight-kind]").count();
        expectThat(kinds === 5, `the mock has the 5 kinds of the mockups, and the section shows ${kinds}`);
      },
    },
    { name: "settings-highlights-unsupported", scenario: "highlights-unsupported", hash: "#/settings/highlights", mockup: "settings-highlights-unsupported", setup: highlightsSection },
    { name: "settings-highlights-lost", scenario: "highlights-lost", hash: "#/settings/highlights", mockup: "settings-highlights-lost", setup: highlightsSection },
    {
      name: "settings-highlights-turn-off",
      scenario: "highlights-lost",
      hash: "#/settings/highlights",
      mockup: SHEET,
      setup: async (page) => {
        await highlightsSection(page);
        await page.getByRole("button", { name: "Turn off" }).click();
        await page.locator('.highlight-game[data-detect="off"]').waitFor();
        expectThat((await page.locator(".infobar", { hasText: "No detection" }).count()) === 0, "Turn off: the info bar No detection stays");
        expectThat((await page.locator(".status .highlight-tag").count()) === 0, "Turn off: the tag of the status stays");
      },
    },
    {
      name: "settings-highlights-cap",
      scenario: "highlights-full",
      hash: "#/settings/highlights",
      mockup: SHEET,
      setup: async (page) => {
        await highlightsSection(page);
        const cap = page.getByRole("textbox", { name: "Cap in GB" });
        await cap.fill("9");
        await cap.press("Enter");
        const bar = page.locator(".infobar", { hasText: "Clips expire" });
        await bar.waitFor();
        const detail = (await bar.locator(".infobar-data").textContent()) ?? "";
        expectThat(/^\d+ clips · [\d.]+ MB$/.test(detail.trim()), `Clips expire shows '${detail}', not the count and the size`);
        await bar.getByRole("button", { name: "Undo" }).click();
        await bar.waitFor({ state: "detached" });
        expectThat((await cap.inputValue()) === "10", "Undo of Clips expire does not write the old cap");
      },
    },
    {
      name: "library-highlights",
      scenario: "highlights",
      hash: "#/library",
      mockup: "library-highlights",
      setup: async (page) => {
        await highlightsTab(page);
        await page.locator(".clip-card").first().hover();
      },
    },
    { name: "library-highlights-full", scenario: "highlights-full", hash: "#/library", mockup: "library-highlights-full", setup: expiresNext },
    {
      name: "library-highlights-select",
      scenario: "highlights",
      hash: "#/library",
      mockup: "library-highlights-select",
      setup: async (page) => {
        await highlightsTab(page);
        const cards = page.locator(".clip-card");
        for (const index of [0, 1, 2]) await cards.nth(index).click({ modifiers: ["Control"] });
        await page.mouse.move(0, HEIGHT - 1);
        // Touched (spec section 20.3, rule 7): a selected clip of the list is safe from a replace.
        const touched = (await audit(page)).touched;
        const paths = await cards.evaluateAll((all) => all.slice(0, 3).map((card) => card.getAttribute("data-path")));
        expectThat(paths.every((path) => path !== null && touched.includes(path)), `the 3 selected clips are not touched (${touched.length} touches)`);
      },
    },
    {
      name: "library-highlights-kept",
      scenario: "highlights",
      hash: "#/library",
      mockup: "library-highlights-kept",
      setup: async (page) => {
        await highlightsTab(page);
        await page.locator(".clip-card").first().focus();
        await page.keyboard.press("k");
        await page.locator(".snackbar", { hasText: "Kept" }).waitFor();
        expectThat((await tabCount(page, "Highlights")) === "162", "K: the count of Highlights is not 1 lower");
        await page.mouse.move(0, HEIGHT - 1);
      },
    },
    { name: "library-highlights-empty", scenario: "highlights-empty", hash: "#/library", mockup: "library-highlights-empty", setup: highlightsTab },
    {
      name: "library-highlights-clips",
      scenario: "highlights",
      hash: "#/library",
      mockup: "library-highlights-clips",
      setup: async (page) => {
        await highlightsTab(page);
        await page.locator(".clip-card").first().focus();
        await page.keyboard.press("k");
        await page.locator(".snackbar", { hasText: "Kept" }).waitFor();
        await page.keyboard.press("h");
        await page.locator('.library-main[data-list="clips"]').waitFor();
        await page.getByRole("button", { name: "Close" }).click();
        await page.mouse.move(0, HEIGHT - 1);
        const kept = page.locator(".clip-card", { has: page.locator(".thumb-highlight", { hasText: "3 kills" }) });
        expectThat((await kept.count()) === 1 && (await kept.locator(".thumb-fav").count()) === 1, "the kept clip 3 KILLS is not a clip of Clips with its star");
      },
    },
    { name: "library-highlights-lost", scenario: "highlights-lost", hash: "#/library", mockup: "library-highlights-lost", setup: highlightsTab },
    {
      name: "library-highlights-saved",
      scenario: "highlights",
      hash: "#/library",
      mockup: SHEET,
      setup: async (page) => {
        await highlightsTab(page);
        const replaced = await page.locator(".clip-card").first().getAttribute("data-path");
        // The recorder saves a clip by itself, and the new clip replaces the newest card (spec section 20.3, rule 6).
        const made = await page.evaluate((path) => window.fn8Mock!.saveHighlight({ kind: "kills", count: 4 }, 19_500_000, [path ?? ""]).path, replaced);
        await page.locator(`.clip-card.is-new[data-path="${made.replaceAll("\\", "\\\\")}"]`).waitFor();
        expectThat((await page.locator(`.clip-card[data-path="${(replaced ?? "").replaceAll("\\", "\\\\")}"]`).count()) === 0, "the replaced card stays");
        expectThat((await tabCount(page, "Highlights")) === "163", "the count of the tab does not follow the replace");
        expectThat((await page.locator(".snackbar").count()) === 0, "an automatic save shows a snackbar");
      },
    },
    {
      name: "library-no-highlights",
      hash: "#/library",
      setup: async (page) => {
        // Save highlights off and an empty list: the library of section 5, no tab and no new word (spec section 20.5).
        await page.locator(".clip-card").first().waitFor();
        expectThat((await page.locator(".list-tabs, .thumb-highlight, .cap-meter, .expires-btn").count()) === 0, "the library shows a part of the highlights");
        const text = await page.evaluate(() => document.body.innerText);
        expectThat(!/highlight/i.test(text), "the library shows the word Highlights");
      },
    },
    {
      name: "editor-highlights",
      scenario: "highlights",
      hash: THREE_KILLS,
      mockup: "editor-highlights",
      long: true,
      setup: async (page) => {
        await highlightsLane(page);
        await seekTo(page, 14_200);
        // "In use": the editor holds the clip of the list while it shows it (spec section 20.5, the cap, rule 9).
        expectThat((await audit(page)).held.includes(THREE_KILLS_PATH), "the editor does not hold the clip of the list");
        await page.mouse.move(0, HEIGHT - 1);
      },
    },
    {
      name: "editor-highlights-kept",
      scenario: "highlights",
      hash: THREE_KILLS,
      mockup: SHEET,
      long: true,
      setup: async (page) => {
        await highlightsLane(page);
        await seekTo(page, 14_200);
        await page.keyboard.press("n");
        const at = await page.locator(".transport-time b").textContent();
        expectThat(at === "0:19.0", `N moves the playhead to ${at}, not to the kill at 0:19.0`);
        await page.keyboard.press("Shift+N");
        expectThat((await page.locator(".transport-time b").textContent()) === "0:19.0", "Shift+N before the first mark moves the playhead");
        await page.keyboard.press("k");
        await page.locator('.keep-btn[data-state="kept"]').waitFor();
        const held = (await audit(page)).held;
        expectThat(held.length === 1 && held[0].includes("\\Valorant\\"), `Keep in the editor: the editor holds ${held.join(", ")}, not the kept clip`);
        await page.mouse.move(0, HEIGHT - 1);
      },
    },
  ];
}

async function openState(browser: Browser, base: string, state: State, theme: Theme, errors: string[]): Promise<Page> {
  // The PC of the mockups has a screen of 2560 x 1440 (design/v2/spec.md section 15.2): the source of the output format.
  const context = await browser.newContext({
    viewport: { width: WIDTH, height: HEIGHT },
    screen: { width: 2560, height: 1440 },
    timezoneId: "Europe/Amsterdam",
    locale: "en-GB",
  });
  const page = await context.newPage();
  await page.clock.setFixedTime(state.clock ?? NOW);
  if (state.long) {
    // The same stand-in as scripts/timeline-check.ts: each media element reports 60 s and keeps the time it gets.
    await page.addInitScript(() => {
      const times = new WeakMap<HTMLMediaElement, number>();
      Object.defineProperty(HTMLMediaElement.prototype, "duration", { get: () => 60 });
      Object.defineProperty(HTMLMediaElement.prototype, "currentTime", {
        get(this: HTMLMediaElement) {
          return times.get(this) ?? 0;
        },
        set(this: HTMLMediaElement, value: number) {
          times.set(this, value);
          this.dispatchEvent(new Event("seeked"));
        },
      });
    });
  }
  page.on("console", (msg) => {
    if (msg.type() === "error") errors.push(`console: ${state.name} ${theme}: ${msg.text()}`);
  });
  page.on("pageerror", (err) => errors.push(`console: ${state.name} ${theme}: page error ${err.message}`));
  page.on("requestfailed", (req) => {
    // A video that moves to a new source cancels its old range request. That is not an error.
    if (req.failure()?.errorText !== "net::ERR_ABORTED") errors.push(`console: ${state.name} ${theme}: request failed ${req.url()}`);
  });
  page.on("response", (res) => {
    if (res.status() >= 400) errors.push(`console: ${state.name} ${theme}: HTTP ${res.status()} ${res.url()}`);
  });
  const query = new URLSearchParams({ theme, ...(state.scenario ? { mock: state.scenario } : {}) });
  await page.goto(`${base}?${query}${state.hash}`);
  await page.locator(".statusbar").waitFor();
  await page.evaluate(() => document.fonts.ready.then(() => true));
  return page;
}

async function checkState(page: Page): Promise<string[]> {
  return page.evaluate(pageRules, [NO_OVERFLOW_X, WORD_LIMIT, WIDTH, HEIGHT, LABEL_LIMIT, BUTTON_NAMES] as [string, number, number, number, number, string[]]);
}

/** Each rule must find its bad input exactly where the script put it. */
async function selfTest(browser: Browser, base: string): Promise<string[]> {
  const failures: string[] = [];
  const cases: { rule: string; inject: string; hash?: string; scenario?: string; queue?: boolean; prep?: (page: Page) => Promise<void> }[] = [
    { rule: "radius", inject: `document.querySelector(".btn").style.borderRadius = "4px"` },
    { rule: "color", inject: `document.querySelector(".tab").style.color = "rgb(40, 120, 255)"` },
    {
      rule: "words",
      inject: `document.querySelector(".statusbar").append(Object.assign(document.createElement("span"), { textContent: "this label has far more than six words in it" }))`,
    },
    // A button of 3 words that is not the owner's `Save as new`.
    { rule: "words", inject: `document.querySelector(".statusbar").append(Object.assign(document.createElement("button"), { className: "btn", textContent: "Export and copy" }))` },
    // The mockups show an open tooltip with the class is-open (components.css).
    { rule: "help", inject: `document.querySelector(".help").classList.add("is-open")` },
    {
      rule: "name",
      inject: `document.querySelector(".statusbar").append(Object.assign(document.createElement("button"), { innerHTML: '<svg class="ico" viewBox="0 0 16 16"></svg>' }))`,
    },
    { rule: "overflow", inject: `document.querySelector(".statusbar").append(Object.assign(document.createElement("div"), { style: "flex: none; width: 3000px; height: 1px" }))` },
    { rule: "console", inject: `console.error("bad input for the self-test")` },
    // The 6 bad lanes of design/v2/spec.md section 13.3.
    { rule: "lanes", hash: MALENIA, inject: `document.querySelector(".lane").removeAttribute("aria-label")` },
    { rule: "lanes", hash: MALENIA, inject: `document.querySelector(".wave").removeAttribute("aria-label")` },
    { rule: "lanes", hash: MALENIA, inject: `document.querySelector(".lane-mute").removeAttribute("aria-pressed")` },
    {
      rule: "lanes",
      hash: MALENIA,
      inject: `{ const b = document.querySelector(".lane-mute"); const s = document.createElement("span"); s.className = "lane-mute"; s.setAttribute("aria-pressed", "false"); b.replaceWith(s); }`,
    },
    { rule: "lanes", hash: MALENIA, inject: `document.querySelector(".lane-mute").remove()` },
    {
      rule: "lanes",
      hash: MALENIA,
      inject: `{ const lane = document.querySelector(".lane"); lane.querySelector(".lane-mute").setAttribute("aria-pressed", "true"); lane.querySelector(".wave-peak").style.fill = "rgb(136, 136, 136)"; }`,
    },
    // The bad inputs of the index of Settings > Games (design/v2/spec.md section 14.12).
    ...[
      `document.querySelector(".game").removeAttribute("aria-label")`,
      `document.querySelector(".game").setAttribute("aria-label", "Another game, Steam")`,
      `document.querySelector(".game-toggle").removeAttribute("aria-checked")`,
      `document.querySelector(".game-toggle").setAttribute("aria-label", "Record")`,
      `{ const b = document.querySelector(".game-toggle"); const s = document.createElement("span"); s.className = "game-toggle"; s.setAttribute("aria-checked", "true"); s.setAttribute("aria-label", b.getAttribute("aria-label")); s.innerHTML = b.innerHTML; b.replaceWith(s); }`,
      `document.querySelector(".game-toggle").remove()`,
      `{ const t = document.querySelector(".game-toggle"); t.setAttribute("aria-checked", "false"); t.querySelector(".switch-cell--on").style.fontWeight = "700"; t.querySelector(".switch-cell--off").style.fontWeight = "400"; }`,
    ].map((inject) => ({ rule: "games", hash: "#/settings/games", inject })),
    { rule: "words", hash: "#/settings/games", inject: `document.querySelector(".game-source").textContent = "a source of many words"` },
    { rule: "games-list", hash: "#/settings/games", scenario: "games-many", inject: `document.querySelector(".game-list").style.overflowY = "visible"` },
    { rule: "games-list", hash: "#/settings/games", scenario: "games-many", inject: `document.querySelector(".game-list").style.flex = "none"` },
    { rule: "games-list", hash: "#/settings/games", inject: `document.querySelector(".game-list").removeAttribute("aria-label")` },
    // The 10 bad queues of design/v2/spec.md section 15.12, on the open queue of the scenario `queue`.
    ...[
      `document.querySelector('.job[data-state="running"]').removeAttribute("data-state")`,
      `document.querySelector('.job[data-state="running"]').setAttribute("aria-label", "Job 1, Save as new, Fit 20 MB, running")`,
      `document.querySelector('.job[data-state="running"] .mark').setAttribute("aria-label", "OK")`,
      `document.querySelector('.job[data-state="running"] [role=progressbar]').removeAttribute("role")`,
      `{ const f = document.querySelector('.job[data-state="running"] .progress-fill'); f.style.transition = "none"; f.style.setProperty("--progress", "0.2"); }`,
      `document.querySelector('.job[data-state="running"] .job-cancel').setAttribute("aria-label", "Cancel")`,
      `{ const b = document.createElement("button"); b.className = "icon-btn job-cancel"; b.setAttribute("aria-label", "Cancel Ceiling shot"); document.querySelector('.job[data-state="done"] .job-end').append(b); }`,
      `document.querySelector(".queue-btn").setAttribute("aria-expanded", "false")`,
      `document.querySelector(".queue-btn .queue-count").textContent = "7"`,
      `document.querySelector(".queue").style.bottom = "900px"`,
    ].map((inject) => ({ rule: "queue", hash: "#/library", scenario: "queue", queue: true, inject })),
    // The bad versions of design/v2/spec.md section 16.14: the editor of a clip with edits that are not saved, and the queue.
    ...[
      `document.querySelector(".save-btn").removeAttribute("data-state")`,
      `document.querySelector(".save-btn").setAttribute("data-state", "saved")`,
      `document.querySelector(".copy-btn").setAttribute("data-copies", "edited")`,
      `document.querySelector(".original-btn").disabled = false`,
      `document.querySelector(".editor-header .badge-size").prepend(Object.assign(document.createElement("span"), { className: "badge-edit" }))`,
      `document.querySelector(".copy-btn").setAttribute("aria-busy", "true")`,
    ].map((inject) => ({ rule: "versions", hash: MALENIA, inject })),
    ...[
      `document.querySelector('.job[data-kind="new"] .kind-tag').remove()`,
      `document.querySelector('.job[data-kind="save"]').setAttribute("aria-label", "Malenia, finally, Save as new, Fit 20 MB, running, 62%")`,
      `document.querySelector('.job[data-kind="save"][data-state="done"] .badge-edit').remove()`,
    ].map((inject) => ({ rule: "versions", hash: "#/library", scenario: "queue-save", queue: true, inject })),
    // The 13 bad top bars of design/v2/spec.md sections 17.12 and 21.16: the status and the 3 cells Off, Auto, On.
    ...(() => {
      /** Selects the cell `word` (and only it, unless `keep`) and writes the mode of the group. */
      const select = (word: string, keep = false) =>
        `{ const g = document.querySelector(".topbar .buffer-mode"); for (const c of g.querySelectorAll(".segment")) { if (c.textContent.trim() === "${word}") c.setAttribute("aria-checked", "true"); else if (!${keep}) c.setAttribute("aria-checked", "false"); } if (!${keep}) g.setAttribute("data-mode", "${word.toLowerCase()}"); }`;
      return [
        ["auto", select("Off")],
        ["buffer-off", select("Auto")],
        ["default", select("Off")],
        ["auto", select("On", true)],
        ["auto", `document.querySelectorAll(".topbar .segment")[2].remove()`],
        ["auto", `document.querySelector(".topbar .status").removeAttribute("data-state")`],
        ["default", `document.querySelector(".topbar .status").removeAttribute("data-source")`],
        ["default", `document.querySelector(".topbar .status svg").after(Object.assign(document.createElement("span"), { className: "kind-tag", textContent: "Desktop" }))`],
        ["desktop", `document.querySelector(".topbar .status .kind-tag").remove()`],
        ["auto", `document.querySelector(".topbar .status").setAttribute("aria-label", "Off. Starts when a game has focus.")`],
        ["auto", `document.querySelector('.topbar [role="radiogroup"]').removeAttribute("aria-describedby")`],
        ["auto", `document.querySelector(".topbar .segment").removeAttribute("title")`],
        ["auto", `{ const c = document.querySelectorAll(".topbar .segment"); const s = getComputedStyle(c[0]); c[1].style.backgroundColor = s.backgroundColor; c[1].style.color = s.color; c[1].style.fontWeight = s.fontWeight; }`],
      ].map(([scenario, inject]) => ({ rule: "buffer", hash: "#/library", scenario, inject }));
    })(),
    // The bad inputs of the PC check and the buffer health (design/v2/spec.md section 21.13).
    ...(
      [
        [undefined, `document.querySelector(".pc-finding").removeAttribute("data-level")`],
        [undefined, `document.querySelector(".pc-finding .mark").setAttribute("aria-label", "Info")`],
        ["pc-check-long", `document.querySelector('.pc-finding .pc-name [aria-hidden="true"]').textContent = "The Elder Scrolls V: Skyrim"`],
        ["pc-check-long", `document.querySelector(".pc-finding .pc-name .visually-hidden").remove()`],
        [undefined, `document.querySelector(".pc-finding .pc-detail").removeAttribute("title")`],
        [undefined, `document.querySelector(".pc-finding:has(.btn)").append(Object.assign(document.createElement("button"), { className: "btn", textContent: "Open" }))`],
        [undefined, `document.querySelector(".pc-finding .help").remove()`],
        [undefined, `{ const l = document.querySelector(".pc-list"); l.append(l.firstElementChild); }`],
        [undefined, `document.querySelector('.pc-level[data-level="blocks"] [data-content]').textContent = "2"`],
        [undefined, `document.querySelector(".pc-found").append(Object.assign(document.createElement("div"), { className: "pc-empty", textContent: "Nothing found" }))`],
        ["pc-check-clear", `document.querySelector(".pc-empty span:not(.mark)").textContent = "Clear"`],
        ["pc-check-first", `document.querySelector(".pc-empty span:not(.mark)").textContent = "Nothing found"`],
        [undefined, `document.querySelector(".pc-run").setAttribute("aria-busy", "true")`],
        [undefined, `document.querySelector('[data-pc-run] .setting-name [role="tooltip"]').textContent = "fn8 checks this PC."`],
        [undefined, `document.querySelector("[data-pc-run] [data-content]").textContent = "21:30"`],
      ] as [string | undefined, string][]
    ).map(([scenario, inject]) => ({ rule: "pc check", hash: "#/settings/pc-check", scenario, inject })),
    ...[
      `document.querySelector(".pc-sub .pc-finding").setAttribute("data-level", "info")`,
      `document.querySelector(".pc-sub .pc-finding").append(Object.assign(document.createElement("button"), { className: "btn", textContent: "Open", ariaLabel: "Open Windows settings" }))`,
      `document.querySelector('[data-pc-line] [data-content]').textContent = "9 found"`,
      `document.querySelector('[data-pc-line] > .mark').setAttribute("aria-label", "May affect")`,
      `document.querySelector(".firstrun-foot .btn--primary").disabled = true`,
    ].map((inject) => ({ rule: "pc check", hash: "#/setup/1", scenario: "first-run-pc", inject })),
    ...[
      ["buffer-restarting", `document.querySelector(".topbar .status").removeAttribute("data-health")`],
      ["buffer-restarting", `document.querySelector(".topbar .status").setAttribute("aria-label", "Restarting")`],
      ["buffer-no-video", `document.querySelector(".topbar .status").setAttribute("aria-label", "No video")`],
    ].map(([scenario, inject]) => ({ rule: "pc check", hash: "#/library", scenario, inject })),
    // The bad inputs of the subtitles (design/v2/spec.md section 18.17), on the editor of the mockups with line 4 selected:
    // in the workspace Subtitles (section 22.4), and in the one subtitle lane of the tab Export.
    ...[
      `document.querySelector(".sub-swatch").style.height = "40px"`,
      `document.querySelector(".sub-swatch").removeAttribute("role")`,
      `document.querySelectorAll('.sub-colors[aria-label="Color"] .sub-swatch')[1].setAttribute("aria-checked", "true")`,
      `document.querySelector('.sub-colors[aria-label="Highlight"] .sub-swatch').disabled = false`,
      `document.querySelector('.panel-tab[aria-selected="true"]').setAttribute("aria-selected", "false")`,
      `document.querySelector(".video-subs").setAttribute("data-style", "pop")`,
      `document.querySelector('.sub-colors[aria-label="Highlight"]').removeAttribute("aria-disabled")`,
      `document.querySelector(".video-subs").append(document.createElement("br"), document.createElement("br"))`,
      `document.querySelector(".video-subs").style.top = "140%"`,
      `document.querySelector(".video-subs").removeAttribute("data-style")`,
      `document.querySelector(".video-subs").setAttribute("data-size", "L")`,
    ].map((inject) => ({ rule: "subtitles", hash: CLUTCH, scenario: "subtitles", prep: lineFour, inject })),
    ...[
      `document.querySelector(".tl-row--subs").removeAttribute("aria-label")`,
      `document.querySelector(".tl-row--subs .tl-head-data").textContent = "9"`,
      `document.querySelectorAll(".sub-end").forEach((end) => end.remove())`,
      `{ const bars = document.querySelectorAll(".sub-bar"); bars[1].style.left = bars[0].style.left; }`,
      `document.querySelectorAll(".sub-bar")[0].classList.add("is-selected")`,
      `document.querySelector(".panel").setAttribute("aria-label", "Subtitles")`,
      `document.querySelector(".panel").append(Object.assign(document.createElement("ul"), { className: "sub-list" }))`,
    ].map((inject) => ({ rule: "subtitles", hash: CLUTCH, scenario: "subtitles", prep: exportLineFour, inject })),
    // The bad inputs of the speakers (design/v2/spec.md section 22.16) in the workspace of the clip Team wipe, line 7 selected.
    ...[
      `document.querySelector(".sub-row:last-child").remove()`,
      `document.querySelector('.sub-row[aria-selected="true"]').setAttribute("aria-selected", "false")`,
      `document.querySelector(".tl-row--ruler .tl-head-data").textContent = "6"`,
      `document.querySelector('.tl-row--speaker[data-speaker="2"] .fold-btn').setAttribute("aria-expanded", "true")`,
      `document.querySelector('.tl-row--speaker[data-speaker="2"]').style.height = "40px"`,
      `document.querySelector('.tl-row--speaker[data-speaker="3"] .spk-hide').removeAttribute("aria-pressed")`,
      `document.querySelector('.tl-row--speaker[data-speaker="3"] .spk-hide').setAttribute("aria-pressed", "true")`,
      `{ const bars = document.querySelectorAll('.tl-row--speaker[data-speaker="1"] .sub-bar'); bars[1].style.left = bars[0].style.left; }`,
      `document.querySelector('.tl-row--speaker[data-speaker="1"]').before(document.querySelector('.tl-row--speaker[data-speaker="4"]'))`,
      `document.querySelector('.tl-row--speaker[data-speaker="5"] .spk-cell').textContent = "9"`,
      `document.querySelectorAll(".tools--lines .segment").forEach((cell) => cell.setAttribute("aria-checked", cell.textContent.trim() === "1" ? "true" : "false"))`,
      `document.querySelector(".tools--lines .segment").removeAttribute("aria-label")`,
      `document.querySelector(".spk-block").setAttribute("data-speaker", "1")`,
      `document.querySelector("[data-speaker-colors] .sub-swatch").remove()`,
      `document.querySelector(".statusbar-mode").textContent = "Editor"`,
      `document.querySelector(".tl-row--clip .fold-btn").setAttribute("aria-expanded", "true")`,
      `document.querySelector(".timeline--workspace").style.paddingBottom = "200px"`,
      `document.querySelector('.video-subs[data-slot="upper"]').setAttribute("data-slot", "lower")`,
      `document.querySelector('.video-subs[data-slot="upper"]').style.top = document.querySelector('.video-subs[data-slot="lower"]').style.top`,
      `document.querySelector(".player .picture").append(document.querySelector(".video-subs").cloneNode(true))`,
    ].map((inject) => ({ rule: "speakers", hash: TEAM_WIPE, scenario: "speakers", prep: teamLineSeven, inject })),
    { rule: "speakers", hash: "#/settings/subtitles", scenario: "speakers", prep: voiceRows, inject: `document.querySelector(".voice-head [data-content]").textContent = "9"` },
    { rule: "speakers", hash: "#/settings/subtitles", scenario: "speakers", prep: voiceRows, inject: `document.querySelector(".voice .voice-remove").setAttribute("aria-label", "Remove")` },
    { rule: "speakers", hash: "#/settings/subtitles", scenario: "speakers", prep: voiceRows, inject: `document.querySelector("[data-voice-model]").setAttribute("data-voice-model", "none")` },
    // The color wheel (section 22.19, question 3): only its cells and its preview square have a hue, in its popover.
    ...[
      `document.querySelector(".wheel-pop").removeAttribute("aria-label")`,
      `document.querySelector(".wheel-face").removeAttribute("aria-valuetext")`,
      `document.querySelector(".player").append(Object.assign(document.querySelector(".wheel-preview").cloneNode(true), { style: "background-color: rgb(128, 128, 128)" }))`,
    ].map((inject) => ({ rule: "wheel", hash: TEAM_WIPE, scenario: "speakers", prep: openWheel, inject })),
    ...[
      `document.querySelector(".wheel-pop").style.borderColor = "rgb(255, 77, 77)"`,
      `document.querySelector(".wheel-value").style.color = "rgb(51, 224, 255)"`,
      `document.querySelector(".wheel-side .btn").style.backgroundColor = "rgb(92, 255, 92)"`,
    ].map((inject) => ({ rule: "color", hash: TEAM_WIPE, scenario: "speakers", prep: openWheel, inject })),
    { rule: "color", hash: CLUTCH, scenario: "subtitles", prep: lineFour, inject: `document.querySelector(".sub-swatch").style.borderColor = "rgb(255, 230, 0)"` },
    ...[
      `document.querySelector(".video-subs").append(Object.assign(document.createElement("span"), { textContent: "four" }))`,
      `document.querySelector(".video-subs .is-now").classList.remove("is-now")`,
    ].map((inject) => ({ rule: "subtitles", hash: CLUTCH, scenario: "subtitles-pop", prep: lineFour, inject })),
    ...[
      `{ const f = document.querySelector(".sub-job .progress-fill"); f.style.transition = "none"; f.style.setProperty("--progress", "0.2"); }`,
      `document.querySelector(".sub-job .size-meter-figure span").textContent = "50%"`,
      `document.querySelector(".sub-job").removeAttribute("data-state")`,
    ].map((inject) => ({ rule: "subtitles", hash: CLUTCH, scenario: "subtitles-download", prep: subtitlesTab, inject })),
    ...[
      `document.querySelector('[data-auto-subtitles] input').checked = true`,
      `document.querySelector("[data-model] .setting-control").append(Object.assign(document.createElement("button"), { className: "btn", textContent: "Remove" }))`,
    ].map((inject) => ({ rule: "subtitles", hash: "#/settings/subtitles", scenario: "subtitles-model", inject })),
    ...[
      `document.querySelector('.job[data-kind="subtitles"] .job-end').append(Object.assign(document.createElement("span"), { className: "badge-size" }))`,
      `document.querySelector('.job[data-kind="subtitles"]').setAttribute("aria-label", "Flick, running, 62%")`,
    ].map((inject) => ({ rule: "subtitles", hash: "#/library", scenario: "queue-subtitles", queue: true, inject })),
    { rule: "versions", hash: "#/library", scenario: "queue-subtitles", queue: true, inject: `document.querySelector('.job[data-kind="subtitles"]').setAttribute("data-kind", "transcript")` },
    // The bad rows of design/v2/spec.md section 19.12, on Settings > App.
    ...(
      [
        [undefined, `{ const p = document.querySelector("[data-logs] .path"); p.textContent = "E:\\\\Shared PCs\\\\Living room\\\\Sam\\\\AppData\\\\Local\\\\fn8\\\\logs"; p.title = p.textContent; }`],
        ["logs-long-path", `{ const p = document.querySelector("[data-logs] .path"); p.querySelector('[aria-hidden="true"]').textContent = p.title.slice(0, 47) + "…"; }`],
        ["logs-long-path", `document.querySelector("[data-logs] .path .visually-hidden").remove()`],
        [undefined, `document.querySelector("[data-logs] .path").removeAttribute("title")`],
        [undefined, `Object.assign(document.querySelector("[data-logs] .path").style, { display: "inline-block", maxWidth: "120px", overflow: "hidden", whiteSpace: "nowrap" })`],
        [undefined, `document.querySelector('[data-logs] [aria-label="Open log folder"]').remove()`],
        [undefined, `document.querySelector('[data-logs] [aria-label="Open log folder"]').removeAttribute("aria-label")`],
        ["logs-slow", `document.querySelector(".log-export").textContent = "Export"`],
        [undefined, `{ const b = document.querySelector(".log-export"); b.setAttribute("aria-busy", "true"); b.setAttribute("aria-disabled", "true"); b.textContent = "Exporting"; }`],
        ["logs-slow", `document.querySelector(".log-export").disabled = true`],
        ["logs-slow", `document.querySelector(".log-export").style.backgroundColor = getComputedStyle(document.querySelector('[data-logs] [aria-label="Open log folder"]')).backgroundColor`],
        [undefined, `document.querySelector('[data-logs] .setting-name [role="tooltip"]').textContent = "fn8 replaces your user name in the zip."`],
        [undefined, `document.querySelector("[data-logs]").setAttribute("data-logs", "done")`],
        [undefined, `document.querySelector("[data-press] .mark").setAttribute("aria-label", "Failed")`],
        [undefined, `document.querySelector("[data-press] .setting-control [data-content]").remove()`],
        [undefined, `document.querySelector("[data-press] .setting-control [data-content]").textContent = "21:28"`],
        ["press-none", `{ const s = document.createElement("span"); s.setAttribute("data-content", ""); s.textContent = "21:28:41"; document.querySelector("[data-press] .setting-control").append(s); }`],
        [undefined, `document.querySelector("[data-press] .setting-control > span:not(.mark):not([data-content])").textContent = "Buffer off"`],
        [undefined, `document.querySelector("[data-press]").setAttribute("data-press", "done")`],
      ] as [string | undefined, string][]
    ).map(([scenario, inject]) => ({ rule: "logs", hash: "#/settings/app", scenario, prep: scenario === "logs-slow" ? startLogExport : undefined, inject })),
    { rule: "color", hash: "#/settings/app", inject: `document.querySelector(".log-export").style.color = "rgb(59, 130, 246)"` },
    // The bad inputs of the highlights (design/v2/spec.md section 20.14), 1 or more for each line of the rule.
    ...[
      `document.querySelector('.list-tab[aria-selected="true"]').setAttribute("aria-selected", "false")`,
      `document.querySelector(".library-main").setAttribute("data-list", "clips")`,
      `document.querySelector(".thumb-highlight").textContent = "3 KILLZ"`,
      `document.querySelector(".clip-card").setAttribute("aria-label", "Valorant, 30 seconds")`,
      `document.querySelector(".card-foot .keep-btn").remove()`,
      `document.querySelector(".thumb-select").after(Object.assign(document.createElement("button"), { className: "thumb-cell thumb-fav", ariaLabel: "Favorite" }))`,
      `{ const f = document.querySelector(".cap-meter .progress-fill"); f.style.transition = "none"; f.style.setProperty("--progress", "0.9"); }`,
      `document.querySelector(".clip-card").classList.add("is-expiring")`,
    ].map((inject) => ({ rule: "highlights", hash: "#/library", scenario: "highlights", prep: highlightsTab, inject })),
    ...[
      `document.querySelector(".thumb-expires").remove()`,
      `document.querySelector(".expires-btn [data-content]").textContent = "4"`,
    ].map((inject) => ({ rule: "highlights", hash: "#/library", scenario: "highlights-full", prep: expiresNext, inject })),
    ...[
      `document.querySelector('.highlight-game[data-detect="watching"]').setAttribute("data-detect", "ready")`,
      `document.querySelector('.highlight-game[data-detect="watching"] .game-toggle').setAttribute("aria-checked", "false")`,
      `document.querySelector('.highlight-game[data-detect="ready"] .highlight-now').append(document.querySelector(".status svg").cloneNode(true))`,
      `document.querySelector('.setting[data-highlights="on"]').setAttribute("data-highlights", "off")`,
      `document.querySelector(".status").setAttribute("aria-label", "Buffering: Valorant, 30 s, 20 MB")`,
      `Object.assign(document.querySelector(".status .highlight-tag").style, { width: "40px", overflow: "hidden" })`,
    ].map((inject) => ({ rule: "highlights", hash: "#/settings/highlights", scenario: "highlights", prep: highlightsSection, inject })),
    { rule: "highlights", hash: "#/settings/highlights", scenario: "highlights-unsupported", prep: highlightsSection, inject: `document.querySelector('.highlight-game[data-detect="unsupported"] .game-toggle').disabled = false` },
    { rule: "highlights", hash: "#/settings/highlights", scenario: "highlights-lost", prep: highlightsSection, inject: `document.querySelector(".status .mark").remove()` },
    {
      rule: "highlights",
      hash: "#/settings/highlights",
      prep: highlightsSection,
      inject: `document.querySelector('.setting[data-highlights="off"]').after(Object.assign(document.createElement("div"), { className: "setting", innerHTML: "<span data-highlight-kind></span>" }))`,
    },
    ...[
      `document.querySelector(".tl-row--highlights .tl-head-data").textContent = "9"`,
      `document.querySelector(".tl-row--highlights").removeAttribute("aria-label")`,
      `document.querySelector(".highlight-mark").style.left = "10%"`,
      `document.querySelector(".highlight-line").remove()`,
      `document.querySelector(".highlight-mark").setAttribute("aria-label", "Kill at 19 s")`,
      `document.querySelector(".highlight-mark").append(Object.assign(document.createElement("span"), { textContent: "Kill" }))`,
    ].map((inject) => ({ rule: "highlights", hash: THREE_KILLS, scenario: "highlights", prep: highlightsLane, inject })),
  ];
  for (const { rule, inject, hash, scenario, queue, prep } of ONLY ? [] : cases) {
    const errors: string[] = [];
    const page = await openState(browser, base, { name: `self-test ${rule}`, hash: hash ?? "#/settings/clip", scenario, long: prep !== undefined }, "dark", errors);
    if (hash === MALENIA) await page.locator(".wave-peak").first().waitFor();
    if (hash === MALENIA) await page.locator(".save-btn").waitFor();
    if (hash === "#/settings/games") await page.locator(".game").first().waitFor();
    if (hash === "#/settings/app") await page.locator("[data-logs] .path").waitFor();
    // The last result comes from `lastPcCheck` right after the start: wait until the row Found is past `Checking`, but `pc-check-first`.
    if (hash === "#/settings/pc-check") await page.locator(scenario === "pc-check-first" ? "[data-pc-found]" : '[data-pc-found="done"]').waitFor();
    if (hash === "#/setup/1") await page.locator('[data-pc-line="done"]').waitFor();
    if (queue) await openQueue(page);
    await prep?.(page);
    const clean = [...(await checkState(page)), ...errors];
    await page.evaluate(inject);
    await page.waitForTimeout(50);
    const found = [...(await checkState(page)), ...errors].filter((problem) => !clean.includes(problem));
    const hits = found.filter((problem) => problem.startsWith(`${rule}:`));
    const others = found.filter((problem) => !problem.startsWith(`${rule}:`));
    if (hits.length === 0) failures.push(`self-test: the rule '${rule}' did not report its bad input: ${found.join(" | ")}`);
    else console.log(`self-test ${rule}: fails on its bad input: "${hits[0].slice(0, 100)}"`);
    if (rule !== "overflow" && others.length > 0) failures.push(`self-test: the bad input for '${rule}' also tripped: ${others.join(" | ")}`);
    await page.context().close();
  }
  return failures;
}

/** The app screenshot next to the mockup screenshot, with a caption. */
async function sideBySide(browser: Browser, name: string, mockup: string, theme: Theme) {
  const app = (await readFile(`${OUT}/app/${name}-${theme}.png`)).toString("base64");
  const design = (await readFile(`${DESIGN}/${mockup}-${theme}.png`)).toString("base64");
  const page = await browser.newPage({ viewport: { width: WIDTH * 2 + 48, height: HEIGHT + 64 } });
  const background = theme === "dark" ? "#000" : "#fff";
  const text = theme === "dark" ? "#f2f2f2" : "#0a0a0a";
  await page.setContent(
    `<body style="margin:0;padding:16px;background:${background};color:${text};font:13px Consolas,monospace">` +
      `<div style="display:flex;gap:16px"><figure style="margin:0"><figcaption>app: ${name} (${theme})</figcaption>` +
      `<img src="data:image/png;base64,${app}" width="${WIDTH}" height="${HEIGHT}" style="border:1px solid #888"></figure>` +
      `<figure style="margin:0"><figcaption>mockup: design/v2/screens/${mockup}.html</figcaption>` +
      `<img src="data:image/png;base64,${design}" width="${WIDTH}" height="${HEIGHT}" style="border:1px solid #888"></figure></div></body>`,
  );
  // A state of its own mockup keeps the mockup name; several states of one sheet (components-logs) each get a file.
  const file = name === mockup ? mockup : `${mockup}--${name}`;
  await page.screenshot({ path: `${OUT}/${file}-${theme}.png` });
  if (mockup.startsWith("editor")) await page.screenshot({ path: `${OUT_EDITOR}/${file}-${theme}.png` });
  await page.close();
}

// ---- Motion checks (design/v2/spec.md section 23.7 + 23.10 answer 4 + WP-MO2 acceptances 1-4) ----

const MOTION_ALLOWED_PROPS = new Set(["transform", "opacity", "clip-path", "none"]);
const MOTION_DURATION_TOKENS = ["--dur-fast", "--dur-enter", "--dur-exit", "--dur-move", "--dur-screen"] as const;
const MOTION_STATE_LIFETIMES = new Set(["--dur-instant", "--dur-confirm", "--dur-snackbar", "--dur-undo", "--dur-tray-flash"]);
const TIMELINE_SELECTOR_RE =
  /(?:^|[\s,>+~(])(?:\.timeline\b|\.tl-|\.lane(?:[\s.,:>+~[]|$)|\.spk-|\.sub-bar|\.sub-end|\.fold-btn|\.panel-tab|\.filmstrip|\.playhead|\.handle\b|\.ruler\b|\.wave\b|\.cut-|\.speed\b|\.text-bar|\.highlight-mark|\.highlight-line)/;
const HOVER_ACTIVE_RE = /:hover\b|:active\b|\.is-hover\b/;
const LITERAL_TIME_RE = /(?<![a-zA-Z0-9_-])(\d*\.?\d+)(ms|s)\b/gi;
const RAW_TIMING_RE = /\b(?:cubic-bezier\s*\(|steps\s*\(|ease-in-out|ease-in|ease-out|ease)\b/;
const KEYFRAMES_RE = /@keyframes\s+([a-zA-Z0-9_-]+)\s*\{((?:[^{}]|\{[^{}]*\})*)\}/gs;
const CSS_RULE_RE = /([^{}]+)\{([^{}]*)\}/g;

function parseCssMs(raw: string): number | null {
  const m = /^\s*(\d*\.?\d+)(ms|s)\s*$/i.exec(raw);
  if (!m) return null;
  const n = Number(m[1]);
  return m[2].toLowerCase() === "s" ? n * 1000 : n;
}

function cssHueLiterals(text: string): string[] {
  const found: string[] = [];
  for (const m of text.matchAll(/#([0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})\b/g)) {
    const d = m[1];
    const [r, g, b] = d.length <= 4 ? [d[0], d[1], d[2]] : [d.slice(0, 2), d.slice(2, 4), d.slice(4, 6)];
    if (!(r.toLowerCase() === g.toLowerCase() && g.toLowerCase() === b.toLowerCase())) found.push(m[0]);
  }
  for (const m of text.matchAll(/rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)/g)) {
    if (!(m[1] === m[2] && m[2] === m[3])) found.push(`${m[0]})`);
  }
  for (const m of text.matchAll(/\b(?:hsla?|hwb|lab|lch|oklab|oklch|color|color-mix)\(/g)) found.push(`${m[0]}...)`);
  return found;
}

function motionCssProblems(files: Record<string, string>): string[] {
  const problems: string[] = [];
  for (const [name, raw] of Object.entries(files)) {
    const text = raw.replace(/\/\*[\s\S]*?\*\//g, "");
    const isTokens = name.endsWith("tokens.css");
    const isTimelineFile = name === "Timeline.svelte" || name === "SubtitlesPanel.svelte";

    if (isTokens) {
      const rootMatch = /(?:^|\})\s*:root\s*\{([^}]*)\}/.exec(text);
      const rootTokens: Record<string, string> = {};
      if (rootMatch) {
        for (const m of rootMatch[1].matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/g)) rootTokens[m[1]] = m[2].trim();
      }
      const screenMs = parseCssMs(rootTokens["--dur-screen"] ?? "");
      for (const [tok, val] of Object.entries(rootTokens)) {
        if (!tok.startsWith("--dur-") || MOTION_STATE_LIFETIMES.has(tok)) continue;
        const ms = parseCssMs(val);
        if (ms === null) {
          problems.push(`motion-duration: ${name}: ${tok} has non-time value '${val}'`);
          continue;
        }
        if (ms > 300) problems.push(`motion-duration: ${name}: ${tok} is ${val}, above 300ms`);
        if (screenMs !== null && ms > screenMs) problems.push(`motion-duration: ${name}: ${tok} (${val}) exceeds --dur-screen`);
      }
      const rmMatch = /@media\s*\(\s*prefers-reduced-motion\s*:\s*reduce\s*\)\s*\{((?:[^{}]|\{[^{}]*\})*)\}/.exec(text);
      if (!rmMatch) problems.push(`motion-reduced: ${name}: missing @media (prefers-reduced-motion: reduce)`);
      else {
        for (const tok of MOTION_DURATION_TOKENS) {
          if (!new RegExp(`${tok}\\s*:\\s*0m?s\\b`).test(rmMatch[1])) problems.push(`motion-reduced: ${name}: ${tok} missing 0ms in reduced-motion block`);
        }
      }
      const offMatch = /:root\[data-motion="off"\]\s*\{([^}]*)\}/.exec(text);
      if (!offMatch) problems.push(`motion-reduced: ${name}: missing :root[data-motion="off"]`);
      else {
        for (const tok of MOTION_DURATION_TOKENS) {
          if (!new RegExp(`${tok}\\s*:\\s*0m?s\\b`).test(offMatch[1])) problems.push(`motion-reduced: ${name}: ${tok} missing 0ms in [data-motion="off"]`);
        }
      }
    }

    for (const bm of text.matchAll(/cubic-bezier\(\s*([-\d.]+)\s*,\s*([-\d.]+)\s*,\s*([-\d.]+)\s*,\s*([-\d.]+)\s*\)/g)) {
      const y1 = Number(bm[2]);
      const y2 = Number(bm[4]);
      if (y1 < 0 || y1 > 1 || y2 < 0 || y2 > 1) problems.push(`motion-curve: ${name}: overshoot ${bm[0]}`);
    }

    for (const decl of text.matchAll(/\b(animation(?:-iteration-count)?)\s*:\s*([^;{}]+)/g)) {
      if (/\binfinite\b/.test(decl[2])) problems.push(`motion-idle: ${name}: '${decl[1]}: ${decl[2].trim()}' uses infinite`);
    }

    for (const km of text.matchAll(KEYFRAMES_RE)) {
      const [, kname, kbody] = km;
      for (const decl of kbody.matchAll(/([a-z-]+)\s*:\s*([^;{}]+)/g)) {
        const prop = decl[1].trim();
        const val = decl[2].trim();
        if (!MOTION_ALLOWED_PROPS.has(prop)) problems.push(`motion-property: ${name}: @keyframes ${kname} animates '${prop}'`);
        if ((prop === "box-shadow" || prop === "filter" || prop === "backdrop-filter") && val !== "none") {
          problems.push(`motion-grayscale: ${name}: @keyframes ${kname} sets '${prop}: ${val}'`);
        }
        for (const lit of cssHueLiterals(val)) problems.push(`motion-grayscale: ${name}: @keyframes ${kname} introduces hue ${lit}`);
      }
      if (isTimelineFile) problems.push(`motion-timeline-instant: ${name}: @keyframes ${kname} in timeline`);
    }

    const noKf = text.replace(KEYFRAMES_RE, "");
    for (const rm of noKf.matchAll(CSS_RULE_RE)) {
      const selector = rm[1].trim();
      const body = rm[2];
      const isVt = selector.includes("::view-transition");
      const isHoverActive = HOVER_ACTIVE_RE.test(selector);
      const isTimelineSel = isTimelineFile || TIMELINE_SELECTOR_RE.test(selector);
      for (const decl of body.matchAll(/([a-z-]+)\s*:\s*([^;{}]+)/g)) {
        const prop = decl[1].trim();
        const val = decl[2].trim();
        if (isVt) {
          if ((prop === "box-shadow" || prop === "filter" || prop === "backdrop-filter") && val !== "none") {
            problems.push(`motion-grayscale: ${name}: '${selector}' sets '${prop}: ${val}'`);
          }
          for (const lit of cssHueLiterals(val)) problems.push(`motion-grayscale: ${name}: '${selector}' introduces hue ${lit}`);
        }
        if ((prop === "transition" || prop === "transition-property") && val !== "none") {
          if (isTimelineSel) problems.push(`motion-timeline-instant: ${name}: '${selector}' declares '${prop}: ${val}'`);
          for (const part of val.split(",")) {
            const target = part.trim().split(/\s+/)[0];
            if (target && !MOTION_ALLOWED_PROPS.has(target)) problems.push(`motion-property: ${name}: '${selector}' transitions '${target}'`);
          }
        }
        if (prop === "transition" || prop === "transition-duration" || prop === "animation" || prop === "animation-duration") {
          if (isTimelineSel && val !== "none" && !(prop.endsWith("-duration") && parseCssMs(val) === 0)) {
            problems.push(`motion-timeline-instant: ${name}: '${selector}' declares '${prop}: ${val}'`);
          }
          if (isHoverActive && val !== "none") {
            const hasNonZero = /var\(--dur-(?!instant\b)[a-z-]+\)/.test(val) || [...val.matchAll(LITERAL_TIME_RE)].some((m) => Number(m[1]) > 0);
            if (hasNonZero || prop === "animation") problems.push(`motion-instant-input: ${name}: '${selector}' declares '${prop}: ${val}'`);
          }
          if (!isTokens) {
            for (const m of val.matchAll(LITERAL_TIME_RE)) {
              if (Number(m[1]) > 0) problems.push(`motion-duration: ${name}: '${selector}' uses literal '${m[0]}'`);
            }
            const stripped = val.replace(/var\(--[a-z0-9-]+\)/g, "");
            if (RAW_TIMING_RE.test(stripped)) problems.push(`motion-curve: ${name}: '${selector}' uses raw timing curve in '${prop}: ${val}'`);
          }
        }
        if ((prop === "transition-timing-function" || prop === "animation-timing-function") && !isTokens) {
          const stripped = val.replace(/var\(--[a-z0-9-]+\)/g, "");
          if (RAW_TIMING_RE.test(stripped)) problems.push(`motion-curve: ${name}: '${selector}' uses raw timing curve '${val}'`);
        }
      }
    }
  }
  return problems;
}

async function motionChecks(browser: Browser, base: string): Promise<string[]> {
  const failures: string[] = [];

  // 1. Static CSS checks on the real app styles + timeline component styles.
  const uiFiles: Record<string, string> = {
    "tokens.css": await readFile(resolve(ROOT, "src/styles/tokens.css"), "utf8"),
    "components.css": await readFile(resolve(ROOT, "src/styles/components.css"), "utf8"),
    "app.css": await readFile(resolve(ROOT, "src/styles/app.css"), "utf8"),
  };
  for (const svelteName of ["Timeline.svelte", "SubtitlesPanel.svelte"]) {
    const raw = await readFile(resolve(ROOT, `src/lib/components/${svelteName}`), "utf8");
    const style = [...raw.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join("\n");
    if (style.trim()) uiFiles[svelteName] = style;
  }
  const realStatic = motionCssProblems(uiFiles);
  failures.push(...realStatic);

  // Self-test bad inputs for all 8 static motion rules.
  const staticBadCases: [string, Record<string, string>, string][] = [
    ["motion-property", { ...uiFiles, "app.css": `${uiFiles["app.css"]}\n.progress-fill { transition: width var(--dur-fast) linear; }\n` }, "motion-property:"],
    ["motion-property", { ...uiFiles, "app.css": `${uiFiles["app.css"]}\n.card { transition: all var(--dur-enter) linear; }\n` }, "motion-property:"],
    ["motion-duration", { ...uiFiles, "app.css": `${uiFiles["app.css"]}\n.menu { transition: opacity 400ms linear; }\n` }, "motion-duration:"],
    ["motion-duration", { ...uiFiles, "tokens.css": uiFiles["tokens.css"].replace("--dur-screen: 180ms;", "--dur-screen: 450ms;") }, "motion-duration:"],
    ["motion-idle", { ...uiFiles, "app.css": `${uiFiles["app.css"]}\n@keyframes blink { 50% { opacity: 0.4; } } .status { animation: blink var(--dur-fast) linear infinite; }\n` }, "motion-idle:"],
    ["motion-curve", { ...uiFiles, "tokens.css": uiFiles["tokens.css"].replace("cubic-bezier(0.2, 0, 0, 1)", "cubic-bezier(0.34, 1.56, 0.64, 1)") }, "motion-curve:"],
    ["motion-curve", { ...uiFiles, "app.css": `${uiFiles["app.css"]}\n.menu { transition: opacity var(--dur-enter) ease-out; }\n` }, "motion-curve:"],
    ["motion-reduced", { ...uiFiles, "tokens.css": uiFiles["tokens.css"].replace("    --dur-move: 0ms;\r\n", "").replace("    --dur-move: 0ms;\n", "") }, "motion-reduced:"],
    ["motion-grayscale", { ...uiFiles, "app.css": `${uiFiles["app.css"]}\n@keyframes flash { from { color: #3b82f6; } to { color: #ffffff; } }\n` }, "motion-grayscale:"],
    ["motion-instant-input", { ...uiFiles, "app.css": `${uiFiles["app.css"]}\n.btn:hover { transition: opacity var(--dur-fast) linear; }\n` }, "motion-instant-input:"],
    ["motion-timeline-instant", { ...uiFiles, "app.css": `${uiFiles["app.css"]}\n.fold-btn .ico { transition: transform var(--dur-fast) var(--ease-out); }\n` }, "motion-timeline-instant:"],
  ];
  for (const [rule, files, needle] of staticBadCases) {
    const found = motionCssProblems(files);
    if (!found.some((p) => p.startsWith(needle))) failures.push(`self-test ${rule}: did not report bad input`);
  }

  // 2. Browser Rule 8 (motion-no-load-stagger) & Rule 3 (motion-idle after 1 s) on Library, Editor, Settings, FirstRun.
  const screens: [string, string, string | undefined, string][] = [
    ["Library", "#/library", undefined, ".clip-card"],
    ["Editor", MALENIA, undefined, ".editor"],
    ["Settings", "#/settings/app", undefined, ".setting"],
    ["FirstRun", "#/setup/1", "first-run", ".firstrun"],
  ];
  for (const [label, hash, scenario, waitSel] of screens) {
    const pageErrors: string[] = [];
    const page = await openState(browser, base, { name: `motion-mount ${label}`, hash, scenario }, "dark", pageErrors);
    await page.locator(waitSel).first().waitFor();
    const mountAnims = await page.evaluate(() => document.getAnimations().length);
    if (mountAnims > 0) failures.push(`motion-no-load-stagger: ${label} had ${mountAnims} animation(s) on initial mount`);
    if (label !== "FirstRun") {
      await page.waitForTimeout(1000);
      const idleAnims = await page.evaluate(() => document.getAnimations().length);
      if (idleAnims > 0) failures.push(`motion-idle: ${label} had ${idleAnims} animation(s) after 1 s idle`);
    }
    failures.push(...pageErrors);
    await page.context().close();
  }

  // Self-test browser Rule 8 (motion-no-load-stagger) and Rule 3 (motion-idle) bad inputs.
  {
    const page = await openState(browser, base, { name: "self-test motion-mount", hash: "#/library" }, "dark", []);
    await page.locator(".clip-card").first().waitFor();
    await page.addStyleTag({ content: "@keyframes card-in { from { opacity: 0; } to { opacity: 1; } } .clip-card { animation: card-in 5s linear; }" });
    const count = await page.evaluate(() => document.getAnimations().length);
    if (count === 0) failures.push("self-test motion-no-load-stagger: injected mount animation was not detected");
    await page.context().close();
  }
  {
    const page = await openState(browser, base, { name: "self-test motion-idle", hash: "#/library" }, "dark", []);
    await page.locator(".clip-card").first().waitFor();
    await page.addStyleTag({ content: "@keyframes blink { 50% { opacity: 0.4; } } .status { animation: blink 1s linear infinite; }" });
    const count = await page.evaluate(() => document.getAnimations().length);
    if (count === 0) failures.push("self-test motion-idle: injected infinite animation was not detected");
    await page.context().close();
  }

  // 3. Acceptance 3: reducedMotion="reduce" AND ui.motion=false -> all 5 tokens 0ms, clicks start 0 animations.
  for (const mode of ["reduced-media", "setting-off"] as const) {
    const pageErrors: string[] = [];
    const page = await openState(browser, base, { name: `motion-off ${mode}`, hash: "#/library" }, "dark", pageErrors);
    if (mode === "reduced-media") {
      await page.emulateMedia({ reducedMotion: "reduce" });
    } else {
      await page.evaluate(() => (location.hash = "#/settings/app"));
      await page.locator(".settings-group[aria-label=App] .setting").first().waitFor();
      await page.getByRole("switch", { name: "Motion", exact: true }).uncheck({ force: true });
      await page.waitForFunction(() => document.documentElement.dataset.motion === "off");
      await page.evaluate(() => (location.hash = "#/library"));
    }
    await page.locator(".clip-card").first().waitFor();
    await page.waitForTimeout(50);

    const tokenVals = await page.evaluate((tokens) => {
      const s = getComputedStyle(document.documentElement);
      return tokens.map((k) => [k, s.getPropertyValue(k).trim()] as [string, string]);
    }, [...MOTION_DURATION_TOKENS]);
    for (const [tok, val] of tokenVals) {
      if (val !== "0ms" && val !== "0s") failures.push(`motion-reduced (${mode}): ${tok} computed to '${val}', expected 0ms`);
    }

    // Track any animation started during clicks on Queue, More (...), and a clip card.
    const started = async (action: () => Promise<void>) => {
      await action();
      return page.evaluate(() => document.getAnimations().length);
    };
    const qAnims = await started(async () => {
      await page.locator(".queue-btn").click();
      await page.locator(".queue").waitFor();
    });
    if (qAnims > 0) failures.push(`motion-reduced (${mode}): clicking Queue started ${qAnims} animation(s)`);
    await page.locator(".queue-btn").click();
    await page.locator(".queue").waitFor({ state: "detached" });

    const moreAnims = await started(async () => {
      await page.locator(".clip-card").first().hover();
      await page.locator(".clip-card .thumb-more").first().click();
      await page.locator(".menu").waitFor();
    });
    if (moreAnims > 0) failures.push(`motion-reduced (${mode}): clicking ... started ${moreAnims} animation(s)`);
    await page.keyboard.press("Escape");
    await page.locator(".menu").waitFor({ state: "detached" });

    const cardAnims = await started(async () => {
      await page.locator(".clip-card").first().click();
      await page.locator(".editor").waitFor();
    });
    if (cardAnims > 0) failures.push(`motion-reduced (${mode}): clicking a clip card started ${cardAnims} animation(s)`);
    failures.push(...pageErrors);
    await page.context().close();
  }

  // 4. Acceptance 4: Interruption — 2 clicks on a clip card and Esc within 50 ms leave Library shown, 0 errors, next-frame click works.
  {
    const pageErrors: string[] = [];
    const page = await openState(browser, base, { name: "motion-interrupt", hash: "#/library" }, "dark", pageErrors);
    await page.locator(".clip-card").first().waitFor();
    // 2 rapid clicks on a clip card + Escape within 50 ms.
    await page.evaluate(() => {
      const card = document.querySelector<HTMLElement>(".clip-card");
      card?.click();
      window.setTimeout(() => card?.click(), 10);
      window.setTimeout(() => window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })), 25);
    });
    await page.waitForTimeout(300);
    const hashAfterEsc = await page.evaluate(() => location.hash);
    if (hashAfterEsc !== "#/library") failures.push(`motion-interrupt: expected #/library after 2 clicks + Esc, got '${hashAfterEsc}'`);
    const gridCount = await page.locator(".clip-grid").count();
    if (gridCount === 0) failures.push("motion-interrupt: Library grid not shown after Esc");
    // A new click in the next frame works and opens Editor cleanly.
    await page.evaluate(
      () =>
        new Promise<void>((res) =>
          requestAnimationFrame(() => {
            document.querySelector<HTMLElement>(".clip-card")?.click();
            res();
          }),
        ),
    );
    await page.locator(".editor").waitFor({ timeout: 5_000 });
    const editorHash = await page.evaluate(() => location.hash);
    if (!editorHash.startsWith("#/editor/")) failures.push(`motion-interrupt: next-frame click did not open Editor ('${editorHash}')`);
    failures.push(...pageErrors);
    await page.context().close();
  }

  console.log(`motion checks: 9 rules + 13 self-tests + idle/reduced/interrupt verified (${failures.length} problem(s))`);
  return failures;
}

const errors: string[] = [];
await rm(OUT, { recursive: true, force: true });
await mkdir(`${OUT}/app`, { recursive: true });
await rm(OUT_EDITOR, { recursive: true, force: true });
await mkdir(OUT_EDITOR, { recursive: true });
const server = await createServer({
  root: ROOT,
  mode: "mock",
  logLevel: "warn",
  server: { port: 0, strictPort: false, host: "127.0.0.1" },
});
await server.listen();
const base = server.resolvedUrls?.local[0];
if (!base) throw new Error("Vite did not report a URL");

const browser = await chromium.launch({ channel: "msedge", headless: true, args: ["--mute-audio"] });
let checked = 0;
try {
  errors.push(...(await selfTest(browser, base)));
  if (!ONLY) errors.push(...(await motionChecks(browser, base)));
  for (const state of STATES.filter((s) => s.name.includes(ONLY))) {
    for (const theme of THEMES) {
      const pageErrors: string[] = [];
      const page = await openState(browser, base, state, theme, pageErrors);
      try {
        await state.setup?.(page);
      } catch (err) {
        errors.push(`setup: ${state.name} ${theme}: ${err instanceof Error ? err.message.split("\n")[0] : String(err)}`);
      }
      await page.waitForTimeout(250);
      await page.screenshot({ path: `${OUT}/app/${state.name}-${theme}.png` });
      // A hover is for the screenshot only: the help rule needs the pointer away from each glyph.
      await page.mouse.move(1, 1);
      const problems = await checkState(page);
      errors.push(...problems.map((problem) => `${problem} (${state.name}, ${theme})`), ...pageErrors);
      await page.context().close();
      checked += 1;
      if (state.mockup) await sideBySide(browser, state.name, state.mockup, theme);
    }
  }
} finally {
  await browser.close();
  await server.close();
  clearTimeout(deadline);
}

if (errors.length > 0) {
  console.error(`${errors.length} problem(s):\n${errors.join("\n")}`);
  process.exit(1);
}
console.log(`${checked} screens (${STATES.length} states, dark and light), 15 rules, 0 problems. Sheets in ${OUT} and ${OUT_EDITOR}`);
