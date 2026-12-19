# Medal wave (WP-MD*): rules for every package of this wave

Read `docs/workplan/COMMON.md` first. It applies in full. Note section 3.7 (public repository). This file adds the rules of the Medal wave.

## 1. The owner's direction

The owner asked (2026-12-19) for a comparison of fn8 with Medal.tv: "Medal has some very good UI and user-friendliness and a lot of features like that that we might overlook really easily." The gaps were rated by tier. This wave builds the gaps with the best tier that do not break a product rule.

Product rules that bind each package (from the owner, unchanged):

1. FPS cost first. The recorder stays lean. A new live step in the recorder gets a CPU limit test.
2. No account, no upload, no ads, no injection into a game, no overlay over the game, no Windows toast.
3. Clips fit Discord (20 MB free, 50 MB Nitro Basic, 1 MB = 1,000,000 bytes).
4. The look (owner): "a sleek black and white, modern terminal like vibes (clean sharp edges -> no rounded edges)". Grayscale only, `border-radius: 0`, monospace, text-first controls.
5. Concise (owner): "it's way too verbose ... explanation can be solved with little symbols or helps symbols". Labels of 1 to 3 words. No visible text node over 6 words, except data. Each settings row = label + control + help glyph (`Help.svelte`). Each add or start action is a button with words, not a bare symbol.
6. A new setting is off by default when it changes what a clip contains or what the PC does, unless the brief says otherwise. Old settings files must load unchanged (`#[serde(default)]`).

## 2. Shared files

Several packages of this wave add to the same shared files. Keep each change additive and small so the integrator can merge them:

- `crates/fn8-types/src/config.rs`, `crates/fn8-types/src/ipc.rs`: add fields only in the section your brief names. Never rename or remove a field.
- The fixtures and the TypeScript contract (`crates/fn8-ui/tests/fixtures/*`, `ui/src/lib/types.ts`, `ui/src/lib/contract.test.ts`, the key list in `crates/fn8-ui/tests/contract.rs`): regenerate them with `FN8_UPDATE_FIXTURES=1` and commit them.
- `ui/src/lib/screens/Settings.svelte`: add your rows inside your section only.
- `CHANGELOG.md`: do not edit. The integrator writes the release notes.

## 3. Checks and the disk

1. Build in the shared warm target folder that the task text names: `CARGO_TARGET_DIR=<that folder> scripts/low.cmd cargo ...`. Set the variable only in front of each command. Cargo locks the folder, so a build can wait for another one. That is normal.
2. Before each build, run `df -h /c`. If drive C: has less than 8 GB free, stop and report `BLOCKED disk`.
3. Run no `gpu_` and no `live_` test. The integrator runs them when no game runs.
4. UI packages: `cd ui && bun run check && bun test`, then `bun run design-check` once at the end (about 11 minutes). Give the screenshots of the new states (dark and light, from the headless mock) as Markdown images with absolute paths in your final message. The owner sees the screens before the merge.
5. Last line of the final message: `WP-MD<n> DONE branch=<branch> head=<short sha>` or `WP-MD<n> BLOCKED <reason>`.

## 4. The packages

| Id | Gap (tier) | Wave |
|---|---|---|
| WP-MD1 | Save key with modifiers and mouse buttons (S+), long clip key (S+) | 1 |
| WP-MD2 | Low-disk warning and save guard (S) | 1 |
| WP-MD3 | Hover preview (S-) and status marks on clip cards (A) | 1 |
| WP-MD4 | Noise suppression on the mic (A+) | 1 |
| WP-MD5 | Push-to-talk for the mic (S) | 2, after WP-MD1 |
| WP-MD6 | Bookmark key and marks on the timeline (A) | 2, after WP-MD1 |
| WP-MD7 | Settings for each game (A+) | 2, after WP-MD1 |
