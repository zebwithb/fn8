# WP-MD5: push-to-talk for the microphone

Lane: Opus 5.5, thinking high (omp). Read `COMMON.md`, then `WP-MD.md`, then this file. Wave 2: starts from `main` after WP-MD1 (key chords) merged.

## Goal

Medal has push-to-talk for the microphone: the mic is in the clip only while a key is held. fn8 records the mic all the time, so keyboard noise and side talk go into each clip. Gap rating: S.

## Change

1. **Setting.** `audio.push_to_talk: Option<KeyChord>` (default `None` = off, the mic records as today). Reuse `KeyChord` (`fn8-types`), `ChordMatcher` (`fn8-input`) and `KeyRecorder.svelte` from WP-MD1. Do not add a second key type or a second recorder component.
2. **Hold, not press.** The hotkey thread reports the key down and the key up of the push-to-talk chord as new `InputEvent` variants. The game still receives the key (Raw Input, inputsink). While the key is up, the mic samples become zero before the mic reaches its track and the mix (after the noise filter of WP-MD4 if it is on). A 20 ms fade at each edge, no click. A release tail of 150 ms keeps the end of a word.
3. **Stuck key guard.** A lost key-up (focus to a secure desktop) must not leave the mic open: at each key-down of the push-to-talk chord, sync the modifier state as WP-MD1 does, and close the gate if no key-down arrives and `GetAsyncKeyState` says the key is up at the next 1 s check while the gate is open.
4. **Settings > Audio.** Row `Push to talk` after `Noise filter`: the key recorder with `Change`, `Off`, `Test`. Disabled while `Microphone` is off. Help glyph with 1 sentence. A clash with the save key or the long key shows `Same key`.
5. **Mic level bar.** While push-to-talk is set and the key is up, the bar shows the state `Held` (1 word, gray), so the user sees why a clip has no mic. Use the existing state machinery of `MicLevel`.

## Your files

- `crates/fn8-input/**`, `crates/fn8-audio/**` (the gate, next to the mic path), `crates/fn8/**` (wiring only)
- `crates/fn8-types/src/config.rs` (`AudioConfig.push_to_talk`), `crates/fn8-types/src/ipc.rs` only if the status needs the gate state, the fixtures and the TypeScript contract
- `crates/fn8-ui/**`, `ui/**`
- `design/v2/spec.md` (control and tooltip rows of `Push to talk` only)

## Acceptance

- Tests: the gate (open, closed, fade length, release tail, no click: the largest sample step at an edge stays under the step of a 20 ms linear fade), the stuck-key guard, an old config loads with push-to-talk off, the clash check.
- CPU of the gate: under 0.05 % of one core (release measurement, ignored test `measure_`).
- The usual checks, and screenshots of the row (off, set, mic off, the bar in `Held`), dark and light. Never open a real microphone.
