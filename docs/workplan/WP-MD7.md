# WP-MD7: settings for each game

Lane: Opus 5.5, thinking high (omp). Read `COMMON.md`, then `WP-MD.md`, then this file. Wave 2: starts from `main` after WP-MD1 merged.

## Goal

Medal lets the user change the settings for one game, with a reset to the default. fn8 has one set of settings for all games, plus the allow and deny lists. Gap rating: A+. Use cases: a longer clip for a slow game, the `Sharp` profile for a game where the picture matters, no mic in a single-player game.

## Change

1. **Config.** `games.overrides`: a map from the game key that the recorder already uses for a detected game (the program file name, lower case) to a small override with only these optional fields: `clip_seconds`, `profile`, `microphone`, `discord_voice`. Missing field = the global setting. Old files load with an empty map.
2. **Recorder.** When a game arms, the recorder uses the global settings with the override of that game. A change of the override reloads like a change of the global setting. The log line of the arm names the fields that the override changed.
3. **Settings > Games.** Each game in the list gets a `Settings` action (in its `...` menu, per the owner's rule that secondary actions go there). It opens a short panel with the 4 rows, each with the choice `Default` plus the values of the global row, and a `Reset` button. A game with an override shows a small mark in the list.
4. Keep the size limit and the Advanced settings global (no override): they decide the Discord fit.

## Your files

- `crates/fn8/**` (settings resolution at arm time), `crates/fn8-games/**` only if the game key lives there
- `crates/fn8-types/src/config.rs` (`GamesConfig.overrides` and its type), the fixtures and the TypeScript contract
- `crates/fn8-ui/**`, `ui/**` (`GamesSection.svelte` and a new panel component)
- `design/v2/spec.md` (the panel only)

## Acceptance

- Tests: resolution (no override, partial override, reset), an old config loads unchanged, a reload with a changed override changes the next arm and not the running buffer's clip length mid-clip (state which behavior you built), the panel writes only the override.
- The usual checks, and screenshots of the list with a mark and of the panel, dark and light.
