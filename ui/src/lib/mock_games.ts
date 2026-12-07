// The rules of the recorder for the buffer mode `Off`, `Auto`, `On` (`GameController` in
// crates/fn8/src/game.rs, docs/games.md "The buffer follows the games"), for the mock backend.
// The mock has one game at a time: the game that runs and has focus.

import type { BufferMode } from "./types";

/** A game of the mock recorder: its name and its program. */
export interface MockGame {
  name: string;
  path: string;
}

/** What the buffer records: a game, the desktop, or nothing. */
export type Wanted = MockGame | "desktop" | null;

export class MockGames {
  /** The armed game that `Off` stopped, until it ends: `Auto` and `On` arm it again. */
  private stopped: MockGame | null = null;
  private armed: MockGame | null = null;
  /** The game that runs and has focus. */
  private focus: MockGame | null = null;

  /** `mode`: the selected mode. `desktop`: `capture.desktop`. `canArm`: the index decides "record" for this game (`games.auto_arm`, `allow`, `deny`). */
  constructor(
    public mode: BufferMode,
    public desktop: boolean,
    private readonly canArm: (game: MockGame) => boolean,
  ) {}

  /** The armed game; else the desktop in `On`, or in `Auto` with `desktop`; else nothing. */
  wanted(): Wanted {
    if (this.armed) return this.armed;
    return this.mode === "on" || (this.mode === "auto" && this.desktop) ? "desktop" : null;
  }

  /** A game starts and gets focus. */
  gameStarts(game: MockGame) {
    this.focus = game;
    this.decide();
  }

  /** The game that has focus ends. */
  gameEnds() {
    const game = this.focus;
    this.focus = null;
    if (game === null) return;
    if (this.stopped?.path === game.path) this.stopped = null;
    if (this.armed?.path === game.path) this.armed = null;
  }

  /** Selects `mode`. `Off` stops the armed game; `Auto` and `On` arm the stopped game, else the game in front. */
  setMode(mode: BufferMode) {
    this.mode = mode;
    if (mode === "off") {
      this.stopped = this.armed ?? this.stopped;
      this.armed = null;
      return;
    }
    const stopped = this.stopped;
    this.stopped = null;
    if (this.armed) return;
    if (stopped) this.armed = stopped;
    else this.decide();
  }

  /** New detection rules: an armed game that the index does not record any more disarms. */
  recheck() {
    if (this.armed && !this.canArm(this.armed)) this.armed = null;
  }

  private decide() {
    const game = this.focus;
    if (this.mode === "off" || game === null || this.armed?.path === game.path || !this.canArm(game)) return;
    this.armed = game;
  }
}
