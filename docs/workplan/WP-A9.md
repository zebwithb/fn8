# WP-A9: the microphone track of a clip is silent (all samples zero) for a whole session

Lane: Opus 5.5, thinking low (omp). Depends on: `crates/fn8-audio/src/capture.rs` (the microphone stream), the mixer and track rings of `fn8-audio`, `crates/fn8/src/save.rs` (the F8 save and the automatic save of Highlights).

## Goal

The owner (2026-12-11): "would also like to see if there's a microphone regression, seemingly, a lot of my recent clips don't pick up my microphone anymore".

The integrator measured the `Mic` track of the 40 newest clips (the tracks file, ffmpeg `ebur128`, read-only). The task text gives the private numbers. The pattern:

1. In 1 session of fn8 0.1.448 (one buffer of 1.5 hours), the 2 F8 clips at the start have a `Mic` track with a noise floor (peak about -87 dBFS): the microphone was live. Each of the 15 automatic clips of the last 53 minutes of that session has a `Mic` track with a peak of `-inf`: each sample is exactly zero. A live microphone never gives exact zeros for 30 s.
2. In the sessions of fn8 0.1.468 (today), the `Mic` track has speech in 8 of 21 clips and a noise floor in the others: the microphone works.
3. The log of the 0.1.448 session has no line about the microphone after the `Buffer on:` line.

So in 1 session the microphone stream stopped giving samples, or gave zeros, and fn8 did not notice. Mixer software gives virtual devices that go away and come back when it restarts.

## Change

1. Find the cause. Candidates: the endpoint of the microphone goes away (`AUDCLNT_E_DEVICE_INVALIDATED`, a change of the default capture device, a restart of a virtual device) and the stream then gives no packets or silent packets; the track ring fills the gap with zeros; the automatic save of Highlights writes the `Mic` track in another way than the F8 save. Read `git log` of the files of the microphone since 2026-12-01: say if a commit changed this behavior (a regression), with its id.
2. Fix it: when the microphone stream stops (an error, or no packet for 2 s while the buffer runs), fn8 logs it once, opens the microphone again (the same device, or the default device if the configured one is gone), and logs the result. A stream that gives only silent packets (the flag `AUDCLNT_BUFFERFLAGS_SILENT`) for 10 s or more: log it once, with no reopen (a muted microphone is valid).
3. Tests with synthetic streams only: a stream that fails, a stream that stops, a stream with silent packets. Never open a real microphone.

## Your files

- `crates/fn8-audio/**`
- `crates/fn8/src/save.rs` only if the save path is the cause.

Read-only: everything else. No CHANGELOG entry.

## Checks

`cargo fmt --all --check`, `cargo clippy -p fn8-audio -p fn8 --all-targets -- -D warnings`, `cargo test -p fn8-audio` and the unit tests of `fn8` that touch the save, each through `scripts/low.cmd`. Run no test marked `ignored`.

## Deliver

Commits on your branch, and a final message with the cause (or the candidates that remain, with the facts for and against each), the regression commit if one exists, the fix, the log lines, the test names, the check results, and each point in which you did not follow this brief.

## Rules

1. COMMON.md applies. Note section 3.7. **Never open a microphone**: no live capture, no `audio_probe` with a microphone. Listing the capture devices with no stream is allowed. Play no sound. Start nothing that the owner can see or hear.
2. Run each build and each test through `scripts/low.cmd`: the owner may play.
3. Give counts in your report, not time estimates.
