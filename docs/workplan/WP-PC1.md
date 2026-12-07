# WP-PC1: PC check engine (software that can conflict with fn8)

Lane: Opus 5.5, thinking medium (omp). Depends on: WP-LG1 (log export, on master). Runs at the same time as WP-R3 (buffer reliability) and WP-D16 (design).

## Goal

The owner said (2026-12-07): "making sure that the PC that function 8 is running on ensures that every software that is running or might be conflicting is informed to the user in some parts. So I can also check why my version is running and why my friend's one is not running well."

## The owner's choices (form, 2026-12-07, binding)

1. Look for all 5 groups:
   - Other recorders: NVIDIA Instant Replay (NVIDIA App / GeForce Experience / ShadowPlay), Medal, Outplayed (Overwolf), OBS (replay buffer), Steam game recording, Xbox Game Bar captures.
   - F8 taken by another app, or the game runs as administrator while fn8 does not (fn8 then cannot hear F8; see `docs/owner-tests.md` test 3).
   - Overlays and audio mixers: Discord overlay, RivaTuner / MSI Afterburner, SteelSeries Sonar, Voicemeeter.
   - PC state: GPU driver age, video encoder available (NVENC, AMF), free disk space at the clip folder, fullscreen mode of the game, power plan.
   - Anti-cheat (Vanguard, FACEIT, EasyAntiCheat, BattlEye): information only. fn8 does not inject (COMMON 1.4).
2. Where: Settings (section `PC check` with a list and `Run`), the first run, and the log export summary (so the owner can compare his PC with a friend's).
3. When: at the start of the app and when a game starts. No network. Low cost.

## What to build

1. A check module (a new crate `crates/fn8-pccheck` or a module of `fn8-ui`; choose and say why). Each check gives 0 or more findings: `{ id, group, level: blocks | may_affect | info, name (the program or the item, for example "OBS"), detail (short, Simplified Technical English), fix (one action) }`. A finding names what it saw (the process name, the registry value, the number).
2. Detection only from local facts: process list, registry (read only), file versions, DXGI/encoder probe through the existing code (`fn8-encode` self-test or `--self-test`), `GetDiskFreeSpaceEx`, the power plan (`PowerGetActiveScheme`). Use what is cheap. No network, no driver queries that take seconds, no admin rights.
3. For each recorder: report when it is running AND when its own capture or replay feature is on, if a registry or settings file shows it (for example NVIDIA Instant Replay, Xbox Game Bar background recording `HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR`). Say in the detail what it costs (an encoder session, GPU time, a second hotkey).
4. F8: detect another program that registered F8 as a global hotkey if Windows allows it to be found cheaply (for example a `RegisterHotKey` probe for the configured key that is released at once), and detect a running game with a higher integrity level than fn8 (`OpenProcessToken`, `TokenElevation`; a game that refuses the query counts as unknown, not as a finding).
5. Commands: `pc_check() -> PcCheck { at_ms, findings }` (runs the checks, returns within 2 s), and an event `pc_check` when a run ends. Runs at the start of the app and when the recorder status reports a new game (the app already gets `status` events).
6. Log export: add a section `PC check` to `summary.txt` (the findings, most severe first) and `pc_check.json` to the zip (`crates/fn8-ui/src/log_export.rs`). The user name scrub applies.

## Your files

- New crate `crates/fn8-pccheck/**` (if you choose a crate), root `Cargo.toml` (member, `[workspace.dependencies]`), `Cargo.lock`.
- `crates/fn8-ui/src/**` (a new module, commands, the start and game triggers, `log_export.rs`), `crates/fn8-ui/tests/**` and fixtures.
- `ui/src/lib/types.ts` and `ui/src/lib/fixtures/**` for the new types and a fixture `pc_check.json`, so `bun test` stays green. No screens.

WP-R3 works at the same time in `crates/fn8-ui/src/` (Status fields, open-on-Settings, version check). Touch only the lines of `crates/fn8-ui/src/lib.rs` that you need. Do not change `fn8_types::ipc::Status`.

## Acceptance (each item is a test that fails when the limit is exceeded)

1. Each check runs against fakes (a process list, registry values, a disk size) and gives the expected finding, and gives none when the fact is absent. At least one fake per program of the owner's list.
2. A full run on this PC finishes in 2 s or less (a test, `#[ignore]` with prefix `live_`, that prints counts and names only of the groups, no program list of this PC in the repository: COMMON 3.7).
3. `summary.txt` of the log export holds the section `PC check` with the findings in order of level; the scrub test of WP-LG1 still passes with a finding that holds a path.
4. A Rust fixture `pc_check.json` parses with the TS types (exact keys) in `contract.test.ts`.
5. `cargo fmt`, `cargo clippy -p fn8-ui [-p fn8-pccheck] --all-targets -- -D warnings`, `cargo test` on those crates, `cd ui && bun run check && bun test`.

## Rules

1. COMMON.md applies. No window, no sound, no clipboard write, no registry write. The hotkey probe registers and releases at once, with no window. Never start or stop the owner's fn8.
2. Run each build and test through `scripts/low.cmd`. After a fresh checkout run `scripts/dev-setup.ps1` once.
3. The repository is public: fixtures use invented data. Never commit the program list of this PC.
4. Give counts in your report, not time estimates. List the final command, event and type names in your report: the UI package is briefed from them.
