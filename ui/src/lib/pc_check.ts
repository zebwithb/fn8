// The PC check on the screens (design/v2/spec.md sections 21.3 to 21.5): the order of the list,
// the counts of the row `Found`, the short name and detail of a finding, its button, and the
// line `PC check` of the first run. The engine is `crates/fn8-ui/src/pc_check.rs` (WP-PC1).

import type { IconName } from "./icons";
import type { FindingLevel, PcCheck, PcFinding, WindowsSettingsPage } from "./types";

/** The levels in the order of a list: the most severe first. `attr`: `data-level` on the screen; `icon` and `cls`: its mark (section 21.12). */
export const LEVELS: { level: FindingLevel; attr: string; word: string; title: string; icon: IconName; cls: string }[] = [
  { level: "blocks", attr: "blocks", word: "Blocks", title: "Blocks: Clips fail until you fix this", icon: "state-error", cls: "mark mark--inv" },
  { level: "may_affect", attr: "may-affect", word: "May affect", title: "May affect: This can cost FPS, sound or a clip", icon: "bang", cls: "mark mark--mid" },
  { level: "info", attr: "info", word: "Info", title: "Info: No action is necessary", icon: "info", cls: "mark" },
];

/** The characters of a name and of a detail that a line shows whole (spec section 21.10). */
export const NAME_LIMIT = 22;
export const DETAIL_LIMIT = 30;
/** The first run shows this many findings at most (spec section 21.5 rule 7). */
export const FIRST_RUN_LIMIT = 5;

export const TIP_LAST_RUN = "fn8 checks this PC when it starts and when a game starts, and it uses no network.";
export const TIP_FOUND = "fn8 looks for other recorders, key conflicts, overlays, sound mixers, PC limits and anti-cheat software.";
export const TIP_FIRST_RUN = "These programs or settings can stop or slow clips, and Settings > PC check shows them again.";
export const TITLE_RUN = "Check this PC again now";

/** The id of the finding of the encoder: the line `Encoder` of the first run shows it (spec section 21.5 rule 3). */
const ENCODER_ID = "encoder";

/** The list of the findings: the most severe level first, and inside a level the order of the engine (`sort` is stable). */
export function sortFindings(findings: PcFinding[]): PcFinding[] {
  const order = LEVELS.map((entry) => entry.level);
  return [...findings].sort((a, b) => order.indexOf(a.level) - order.indexOf(b.level));
}

/** The counts of the row `Found`: one for each level, in the order of `LEVELS`. */
export function countFindings(findings: PcFinding[]): number[] {
  return LEVELS.map(({ level }) => findings.filter((finding) => finding.level === level).length);
}

/** A name or a detail on one line: the whole text up to `limit` characters, else its first `limit - 1` characters and `…`. */
export function shorten(text: string, limit: number): string {
  const chars = [...text];
  return chars.length <= limit ? text : `${chars.slice(0, limit - 1).join("")}…`;
}

/** The button of a finding (spec section 21.4): `Change key` opens Settings > Save, `Open` a page of the Windows settings. */
export type FindingAction =
  | { kind: "key"; label: "Change key"; aria: "Change save key"; title: string }
  | { kind: "windows"; label: "Open"; aria: "Open Windows settings"; title: string; page: WindowsSettingsPage };

/** The button of `finding`, or `null`. The app selects it by the `id` of the engine. */
export function findingAction(finding: PcFinding): FindingAction | null {
  if (finding.id === "save_key_taken") return { kind: "key", label: "Change key", aria: "Change save key", title: "Open Settings > Save and change the key" };
  if (finding.id === "xbox_game_bar") {
    return { kind: "windows", label: "Open", aria: "Open Windows settings", title: "Open Windows Settings > Gaming > Captures", page: "gaming_captures" };
  }
  return null;
}

/** The line `PC check` of step 1 of the first run (spec section 21.5). */
export interface FirstRunLine {
  /** `running`: no result yet; `done`: a result. */
  state: "running" | "done";
  /** The findings below the line: no `Info`, no encoder finding, the most severe first, 5 at most. */
  shown: PcFinding[];
  /** The count of the line: each finding of the levels `Blocks` and `May affect` (without the encoder finding). */
  count: number;
}

/** The line `PC check` for the last result (`undefined` or `null`: no result yet). */
export function firstRunLine(check: PcCheck | null | undefined): FirstRunLine {
  if (!check) return { state: "running", shown: [], count: 0 };
  const relevant = sortFindings(check.findings).filter((finding) => finding.level !== "info" && finding.id !== ENCODER_ID);
  return { state: "done", shown: relevant.slice(0, FIRST_RUN_LIMIT), count: relevant.length };
}
