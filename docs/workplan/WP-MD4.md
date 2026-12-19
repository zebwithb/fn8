# WP-MD4: noise suppression on the microphone

Lane: Opus 5.5, thinking high (omp). Read `COMMON.md`, then `WP-MD.md`, then this file.

## Goal

Medal has a noise suppression slider next to the microphone. fn8 records the mic as it is: keyboard clicks, fans and room noise go into each clip. Gap rating: A+.

## Change

1. **Suppressor.** Use `nnnoiseless` (a pure Rust port of RNNoise, BSD-3-Clause; no model download, no native library). You may add it to the root `[workspace.dependencies]` (this one line is granted) and add a row to `THIRD-PARTY.md`. If the crate does not build or its license is not BSD/MIT/Apache, stop and report `BLOCKED`.
2. **Where.** Run it on the mic samples in the recorder, before the mic reaches its track and the mix, so the live clip, the `Mic` track and the editor all get the cleaned sound. RNNoise works on 480-sample frames at 48 kHz mono: resample or buffer as needed, and keep the added delay at 10 ms or less. The other sources never pass through it.
3. **Setting.** `audio.noise_suppression`, off by default (it changes what a clip contains). Settings > Audio row `Noise filter` (`Off`, `On`) after `Mic device`, with a help glyph. A change applies at the next restart of the mic stream, the same way a change of `Mic device` applies. With `Microphone` off, the row is disabled.
4. **Mic level bar.** The `Mic level` bar of Settings > Audio shows the level after the filter when the filter is on, so the user sees what a clip gets.

## Cost limits (tests that fail above the limit)

- CPU: under 1.0 % of one core for 1 mono stream at 48 kHz, measured in a release build over 10 s of test noise (`cargo test --release ... -- --ignored measure_`). Report the number.
- A test with a synthetic voice-like tone plus white noise: the filter lowers the noise floor by 10 dB or more and keeps the tone level within 3 dB.

## Your files

- `crates/fn8-audio/**` (a new `denoise.rs` and the mic path), `crates/fn8/**` (only where the mic stream is built and the setting is read)
- `crates/fn8-types/src/config.rs` (`AudioConfig` only), the fixtures and the TypeScript contract
- `crates/fn8-ui/**` (the app's mic level stream, so the bar shows the filtered level)
- `ui/**` (the row)
- root `Cargo.toml` (`[workspace.dependencies]`, 1 line), `Cargo.lock`, `THIRD-PARTY.md` (1 row)

## Acceptance

- The 2 tests above, the usual checks, and screenshots of Settings > Audio with the row, dark and light. Never open a real microphone: tests use generated samples.
