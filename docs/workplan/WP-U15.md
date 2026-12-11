# WP-U15: build the `Mic level` bar of Settings > Audio, way 2 (the app reads the microphone while the page is open)

Lane: Opus 5.5, thinking high (omp). Depends on: design section 25 of `design/v2/spec.md` (WP-D18, merged), WP-A9 (`crates/fn8-audio/src/mic_watch.rs`: the reopen and the states of the microphone of the recorder).

## Goal

The owner's clips of 1 session had a `Mic` track of only zeros. The owner said (2026-12-11): "also would like to add a mic check", chose a level bar in Settings > Audio, saw the design of WP-D18, and answered its 3 questions:

1. Where does the bar get its sound? "B: the app opens the mic while Settings > Audio is open, also with the buffer off. It can move while clips stay silent." (way 2; NOT the recommended way 1, the recorder, and NOT both).
2. Keep the number next to the bar (for example -9 dB)? "Yes".
3. The look and the words `Mic level`, `Loud`, `Muted`, `Reconnecting`, `Cannot open`: "Yes: build it".

So you build section 25 with way 2: `fn8-ui.exe` opens its own capture stream on the microphone of `Mic device` while Settings > Audio is visible, and shows its level. The design says what way 2 changes: the tooltip of `Microphone` (section 25.3), state 3 and the tooltip of state 7 (section 25.6). The states 4 to 6 (`Cannot open`, `Reconnecting`, `Muted`) come from the stream of the app, with the same rules as `mic_watch.rs` (reopen after a read error or 2 s with no packet, retry every 2 s, `Muted` after 10 s of only silent packets or only zero samples).

## Change

1. **The stream (Rust, `crates/fn8-ui`, with a small public API in `crates/fn8-audio` if you need one):** open a shared-mode WASAPI capture stream on the configured device (`audio.microphone_device`, or the default device, as the recorder resolves it) when the app asks for it, and close it when the app stops asking. A lease: the page asks every 5 s, and the stream closes 15 s after the last ask, and at once when the page or the window closes or is hidden. The peak of each 100 ms window, in dB, rounded, clamped to -60 to 0 (-60 for only zeros), goes to the page about 10 times each second. A change of `Mic device` reopens the stream on the new device. With `Microphone` off, no stream opens.
2. **The page (`ui/`):** the row `Mic level` of section 25.4 to 25.9, its states (section 25.6 with the way 2 changes), its motion (section 25.7), its screen reader rules (section 25.8), and the number of the peak. Reuse the components and the styles that WP-D18 added to `design/v2/components.css`.
3. The text of the spec: in section 25.13, write the owner's 3 answers (the words above) and mark way 2 as the chosen way.

## Your files

- `crates/fn8-ui/**`, `crates/fn8-audio/src/lib.rs` and a new file in `crates/fn8-audio/src/` for a public meter API, if you need it (do not change `capture.rs` or `mic_watch.rs`: the recorder must stay as it is).
- `ui/**`
- `design/v2/spec.md` (section 25 only)

Read-only: everything else. No change of `fn8-types` unless the page needs a new command type there: then say so in your report. No CHANGELOG entry.

## Checks

Through `scripts/low.cmd`: `cargo fmt --all --check`, `cargo clippy -p fn8-ui -p fn8-audio --all-targets -- -D warnings`, `cargo test -p fn8-ui -p fn8-audio`, the checks of `ui/` (its `check` and `test` scripts), and a screenshot of the page in the mock of `ui/` (headless) in each state of section 25.6, dark and light, as Markdown images with absolute paths in your report.

## Deliver

Commits on your branch, and a final message with the API, the lease, the states as built, the screenshots, the check results with counts, what stays not measured (the CPU cost of the stream, a real microphone), and each point in which you did not follow this brief.

## Rules

1. COMMON.md applies. Note section 3.7. **Never open a real microphone**: tests use a fake stream. Listing the devices with no stream is allowed. Play no sound. Start nothing that the owner can see or hear: browsers run headless, and you never start `fn8-ui.exe` with a window.
2. Run each build and each test through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.
