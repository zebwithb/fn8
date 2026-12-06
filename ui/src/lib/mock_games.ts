// The rules of the recorder for the buffer that follows the games (WP-G3: docs/games.md,
// "The buffer follows the games", and `GameController` in crates/fn8/src/game.rs), for the
// mock backend. The mock has one game at a time: the game that runs and has focus.

/** A game of the mock recorder: its name and its program. */
export interface MockGame {
  name: string;
  path: string;
}

/** `capture.auto_buffer` and `capture.desktop`. */
export interface BufferRules {
  auto_buffer: boolean;
  desktop: boolean;
}

/** What the buffer records: a game, the desktop, or nothing. */
export type Wanted = MockGame | "desktop" | null;

export class MockGames {
  /** Game detection is on. With `auto_buffer` always. */
  enabled = true;
  /** A manual Off: no desktop until the next game arms or a manual On. */
  private heldOff = false;
  /** A manual On without a game: the desktop records while no game is armed. */
  private manualDesktop = false;
  /** With `auto_buffer`: the program of the game that a manual Off stopped. It does not arm again until it ends. */
  private paused: string | null = null;
  private armed: MockGame | null = null;
  /** The game that runs and has focus. */
  private focus: MockGame | null = null;

  /** `canArm`: the index decides "record" for this game (`games.auto_arm`, `allow`, `deny`). */
  constructor(
    private rules: BufferRules,
    private readonly canArm: (game: MockGame) => boolean,
  ) {}

  /** The armed game, else the desktop when detection is on, no manual Off holds, and `desktop` or a manual On asks for it. */
  wanted(): Wanted {
    if (this.armed) return this.armed;
    return this.enabled && !this.heldOff && (this.rules.desktop || this.manualDesktop) ? "desktop" : null;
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
    if (this.paused === game.path) this.paused = null;
    if (this.armed?.path === game.path) this.armed = null;
  }

  /** A manual Off. Without `auto_buffer` detection is off until a manual On. */
  manualOff() {
    this.heldOff = true;
    this.manualDesktop = false;
    if (!this.rules.auto_buffer) {
      this.enabled = false;
      this.armed = null;
      return;
    }
    this.paused = this.armed?.path ?? null;
    this.armed = null;
  }

  /** A manual On: detection on, and the game with focus arms. Else the desktop records. */
  manualOn() {
    this.enabled = true;
    this.heldOff = false;
    this.paused = null;
    if (this.armed) return;
    this.decide();
    if (!this.armed) this.manualDesktop = true;
  }

  /** New rules at once (config reload). `desktop` on ends a manual Off; `auto_buffer` on turns detection on. */
  setRules(rules: BufferRules) {
    const old = this.rules;
    this.rules = rules;
    if (rules.desktop && !old.desktop) this.heldOff = false;
    if (!rules.auto_buffer) {
      this.paused = null;
      return;
    }
    if (this.enabled) return;
    this.enabled = true;
    this.decide();
  }

  /** New detection rules: an armed game that the index does not record any more disarms. */
  recheck() {
    if (this.armed && !this.canArm(this.armed)) this.armed = null;
  }

  private decide() {
    const game = this.focus;
    if (!this.enabled || game === null || this.armed?.path === game.path) return;
    if (!this.canArm(game) || this.paused === game.path) return;
    this.armed = game;
    this.heldOff = false;
    this.paused = null;
    if (!this.rules.auto_buffer) this.manualDesktop = false;
  }
}
