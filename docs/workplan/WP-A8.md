# WP-A8: `Balance`: the sound sources of a clip about equally loud (the port of rule S, the save, the tracks file, the export and the editor sound)

Lane: Opus 5.5, thinking high (omp). Depends on: `docs/research/clip-sound-balance.md` (sections 5.2, 8 and 11) and the contract commit `2315e29` (`audio.balance`, `AudioConfig::loudness_step`, `TrackId::gain_key`, the rules of the tracks file in `crates/fn8-types/src/tracks.rs`). WP-U13 (the switch in Settings) runs at the same time. It touches none of your files.

## Goal

The owner said (2026-12-09): "loudness should be default off, might mess it up too much, normalizing sound night be better for example different speaker volumes but still equalized". The measured cause: fn8 records each program before the mixer software of the PC. So in the clips of the owner the game is 21 to 34 LU under the voices of the friends. `Loudness` moves the whole clip by 1 gain and cannot change that.

A measurement package made examples (WP-A7). The owner heard 6 files and answered. The game against the voices: "Files 2 and 3 are both good. I hear no clear difference." File 2 had each source equally loud. File 3 had the voices 6 over the game. The owner did not choose the file as recorded. The game alone, 30 louder: "Good." Then the owner chose: "Build the rule for the sources (my advice). Agents build it into fn8. I get a test package and test 1 session." The name of the switch is `Balance`.

You build the rule into the save of a clip. After your package the integrator makes a test package, and the owner tests 1 session by ear. So each save with the rule must say in the log what the rule did, with its numbers.

Respect the worry of the owner: "might mess it up too much". The rule changes a clip only while `audio.balance` is on (it is off by default). It never changes the sound of the tracks file.

Read first: the document, sections 5.1, 5.2, 8 and 11. Then `crates/fn8-types/src/tracks.rs` (the rules of the file), `crates/fn8/src/save.rs`, `crates/fn8-media/src/loudness.rs` (how `Loudness` puts new sound into a clip), `crates/fn8-media/src/tracks.rs`, `crates/fn8-media/src/aac.rs`, and `crates/fn8-export/src/audio.rs` (`mix_tracks`, `limit`).

## The rule (binding)

It is rule S of the document, variant `S-eq`, with the correction of section 11: each source is measured as it plays in the mix. No number changes, and no new test comes.

1. The sources are the tracks of the clip: `Game`, `Discord`, `Music`, `Mic`. A track with 1 channel plays on both channels of the mix, with the same samples.
2. The meter is BS.1770-4 integrated loudness, as `fn8_media::measure_loudness`. The level of a source is its loudness as it plays: a track with 2 channels as it is, and a track with 1 channel on 2 channels. That is 3.01 LU over the track alone.
3. The frame levels of a track: the K-weighted mean power of each 20 ms, summed over the channels of the track itself, as `-0.691 + 10 * log10(power)`, not below -140. The noise floor of a track is the 10th percentile of its frame levels.
4. The test for real sound. `Game` and `Music`: the frames over max(-70, floor + 15) are 1.0 s or more in total. `Discord` and `Mic`: 1 run or more of 0.5 s or more of frames over max(-55, floor + 15), where a gap shorter than 0.25 s is filled first.
5. The gain of a source is -20 LUFS minus its level, held inside its limits. The limits: -20 to +30 dB for `Game` and `Music`, -20 to +20 dB for `Discord` and `Mic`. A source that is silent for the meter gets 0 dB. A source with no real sound never gets a gain above 0 dB.
6. The mix is the sum of the sources, each with its gain. The mix gain is -16 LUFS minus the loudness of this sum, held inside -6 to +6 dB. A silent sum gets 0 dB.
7. The limiter of the export (`limit` in `crates/fn8-export/src/audio.rs`, ceiling -1 dBFS) runs on the mix with its gain. If it changes more than 1% of the sample values, the mix gain goes down by 1 dB and the limiter runs again, 10 times at most. A sample value counts as changed when it differs by more than 1e-7.
8. The result is the mix after the limiter.

On the 14 clips of the owner the results are at -24 to -18 LUFS. That is under the -16 of step 6. The cause is step 7. One peak over the ceiling changes about 0.9 s of samples by the 1e-7 test, because the release of the limiter ends slowly. That is more than 1% of a clip of 30 s. So in each of the 14 clips the mix gain goes down until the limiter changes no sample at all (1 to 8 steps), and the rule changes the sound by plain gains only. Do not repair this: the owner heard this rule, and the owner decides by ear after the test session.

## The reference

The reference is private Python. The task text gives its folder. `reference.py` is the whole rule in 60 lines. `a7lib.py` has the meter, the frame levels, the runs and the port of the limiter. `s-eq.json` has the numbers of the rule for the 14 clips of the owner, by clip number (`c01` to `c14`), with the share of the limiter at each step.

The Rust rule gives the numbers of this code. Where this brief and the code differ, the code decides: say so in your final message.

## Decisions of the integrator

They are fixed. If one cannot hold, stop and write why.

1. The place is `fn8::save::write_clip`, before the size check, where the loudness step is today. With `balance` on and 1 track or more with sound, the rule makes a new mix from the PCM of the tracks of the cut clip (the 16-bit track ring), and fn8 encodes it 1 time. The live packets of the mix are not used for this clip. Both kinds of save pass here: the key press and the automatic save of Highlights.
2. While `balance` is on, `normalize` has no effect. Read `AudioConfig::loudness_step()`, never `normalize` alone. With `balance` on and no track with sound, the clip keeps its live sound, and no loudness step runs. The clip also keeps its live packets when the rule changes nothing: each gain of the report is 0 dB and the limiter changes no sample. Then fn8 encodes nothing.
3. The rule measures the tracks over the time of the cut clip, before the size check drops a GOP. `Loudness` does the same today.
4. The encoder of the new mix: the coder `fast` with intensity stereo off (`aac_is` 0) and each other switch at its default, at the bitrate of the live sound of the clip. The integrator measured this (waveform SNR, the pinned FFmpeg, 256 kbps, 3 sounds): `fast` 34.5 / 26.0 / 26.4 dB. `fast` with `aac_is` 0: 48.0 / 34.5 / 34.5 dB, in 341 to 354 ms for 29 s. `twoloop`: 46.3 / 29.8 / 34.3 dB, in 507 to 804 ms. `AacEncoder::new_fast` (the second encode of `Loudness`) does not change in this package.
5. The time of the new sound. A sound at time t of a track is at time t of the clip, within 1 ms. The sound of the clip starts and ends within 1 AAC frame of the live sound of today. So the muxer, the size check and the tracks file keep their rules.
6. The tracks file. The sound of each track and its encoder do not change. The metadata `fn8_gain_db` is the mix gain after step 7. The metadata `TrackId::gain_key()` of each track in the file is the gain of that source. With `balance` off the file has no track key, as today. The number form is the form of today (`+3.50`).
7. The readers. `read_tracks` gives the gain of each track. A reader applies to a track the gain of the track plus the gain of the mix. The 3 readers of today do so: `mix_tracks` of the export, and `track_levels` and `decode_track` of the app (`crates/fn8-ui/src/real.rs`). A file with no track key reads as today. Make it hard to use the mix gain alone by mistake.
8. The limiter has 1 home. Move `limit` with its numbers to `fn8-media`. The export uses it from there. Its output does not change by 1 bit.
9. The export keeps its rule: edits that change no level copy the sound of the clip, so a clip with `Balance` keeps its saved mix. Edits that change a level sum the tracks with their gains and limit at -1 dBFS, as today.
10. Nothing changes while fn8 records: not the mixer, not the live encoder, not the track ring, not the track encoder.
11. A flag `--balance on|off` beside `--normalize`, with the same rules. It is for the tests and for the test builds of the owner.
12. No new dependency. No text and no design of the app changes in this package.

## What to build

### Part A: the rule (`crates/fn8-media`, a new module)

1. Pure code on PCM: no FFmpeg call, no file, no thread.
2. The numbers of the rule as 1 type. Each number has a doc comment with its source (`Measured: ...` or `Fixed by the owner's test: ...`). The defaults are the numbers of this brief.
3. The report of 1 run, with numbers only: for each source its level as it plays, its noise floor, the seconds of its test, if it has real sound, and its gain. For the mix: the loudness of the sum, the mix gain, the count of steps, the share of the limiter at each step, and the loudness and the peak of the result. It has a `Display` of 1 log line.
4. The input is the PCM of the tracks of 1 clip, each with its start time and its channels. The output is the mix (2 channels) and the report.
5. Do not hold a float copy of each track at the same time: read the 16-bit PCM in passes. Say in your final message which buffers a save holds, with their sizes for a clip of 30 s and of 120 s.
6. An example `balance_file` in `crates/fn8-media/examples`: it reads a tracks file, runs the rule on its decoded tracks, prints the report as 1 JSON line, and with `--out <file>` it writes the mix as a sound file. The integrator uses it for the review.

### Part B: the save (`crates/fn8`)

1. `SaveTarget` gets the switch. The 2 places that make a `SaveTarget` in `app.rs` set it from the settings. `write_clip` runs the rule (decisions 1 to 5).
2. `SavedClip` gets the report of the rule. The tracks that wait for their file get the gain of each track.
3. The log. The save line of today gets a short part for the rule, in the place of the part of `Loudness`. One more line gives the whole report, and the time of the rule and of the encode in ms. For example: `Balance: Game -49.8 LUFS +28.4 dB, Discord -21.7 LUFS +1.7 dB, Mic -25.8 LUFS +5.8 dB (real), Music silent | sum -17.5 LUFS, mix +1.5 dB after 0 steps, limiter 0.31% | result -20.1 LUFS, peak -1.0 dBFS | rule 38 ms, encode 290 ms`. A source with no real sound says so.
4. The flag of decision 11 in `cli.rs` and `settings.rs`, and its row in the flag table of `docs/clip-test.md`.

### Part C: the tracks file and its readers

1. `write_tracks` writes the keys of decision 6. `read_tracks` reads them (decision 7).
2. `mix_tracks` of the export applies the gain of each track.
3. `track_levels` and `decode_track` of the app give the total gain of the track. Change only these 2 functions and their test in `crates/fn8-ui/src/real.rs`.

## Tests (each test fails without its change)

No test opens a sound device: no capture, no playback, no microphone. Each sound is made by code, with a fixed seed.

The rule (`fn8-media`):

1. A track with 1 channel reads 3.01 LU over the same track alone, and its gain follows that level.
2. A game at about -50 LUFS with a voice at about -22 LUFS: the game gets +30 dB (the limit) and the voice its exact gain. Each limit holds on each side, for each source.
3. The test for real sound. A game with 0.5 s of sound over its floor: no gain above 0 dB. With 1.0 s: its gain. A microphone with 1 click of 0.2 s: no gain above 0 dB. With 1 run of 0.6 s: its gain. With 2 runs of 0.3 s and a gap of 0.1 s: its gain. With a gap of 0.3 s: no gain above 0 dB.
4. Digital silence on each track: each gain is 0, the report has no value that is not a number, and the clip keeps its live sound.
5. The mix gain stays inside -6 to +6 dB. A mix with peaks that make the limiter change more than 1% of the samples: the count of steps is over 0, each step is 1 dB, and the count never passes 10.
6. The limiter after the move: its output on a fixed signal is equal, sample for sample, to the output before the move. Take the expected values before you move it. The tests of the export of today pass.
7. Reference vectors. Make 6 clips or more by code (a quiet game with loud voices, a game alone, a microphone alone, a source with no real sound, a mix that needs steps, a track that starts late). Write each as a tracks file. Run `reference.py` on these files. The Rust rule on the decoded tracks of the same files gives the same result: the same answer of the test for real sound for each source, each gain within 0.05 dB, the same count of steps, and the loudness of the result within 0.1 LU. Put the numbers of the reference into the test as constants, with the command that made them.

The save (`fn8`, with rings made by code as the tests of today):

8. With `balance` on, the sound of the saved clip is the sum of the tracks with the gains of the report. Decode the clip and compare it with the sum that the test computes from its own PCM. Set the limit of the difference from a measurement, so that a gain that is wrong by 1 dB fails the test. Give both numbers.
9. A click at a known time in a track is at that time in the sound of the clip, within 1 ms.
10. The tracks file of that clip: each track decodes to the same samples as with `balance` off. The metadata has the mix gain and the key of each track, and `read_tracks` gives them back.
11. With `balance` and `normalize` off: the sound packets of the clip are the live packets, byte for byte, and the tracks file has no track key.
12. With `balance` and `normalize` both on: the rule runs, no loudness step runs, and the sound is encoded 1 time.
13. A clip over its size limit with `balance` on: the file fits the limit, and tests 9 and 10 hold for it.
14. The automatic save of Highlights with `balance` on gives a clip with the rule.

The readers (tests 15 and 16 test the sound part of the export alone, with no video encode and no GPU):

15. The export of a clip that was saved with `balance`, with 1 lane at -6 dB: the sound is the sum of the tracks with their gains and the lane volume, limited. The test fails when `mix_tracks` drops the gain of a track.
16. The export of that clip with no level change copies the sound packets of the clip.
17. The app: `track_levels` and `decode_track` give the total gain of the track. For a file with no track key they give the values of today.
18. A tracks file from before this package (no track key) reads with the gain 0 for each track.

The encoder:

19. The encoder of the new mix has intensity stereo off. Make a loud signal by code whose 2 channels differ above 6 kHz, encode it at 256 kbps, and measure the waveform SNR from 5.7 to 20 kHz. The test fails with the encoder of `new_fast`. Give the number of each encoder.

The cost (release builds):

20. The save of a clip of 30 s with 4 tracks and 256 kbps sound, the median of 5: with `balance` on it takes no more than the same save with `normalize` on plus 25%, and no more than 1000 ms (`docs/PLAN.md`: a file on disk 1 s or less after the key). A test with a `cost_` name fails when one of the 2 limits does not hold. Print the 3 times (off, `normalize`, `balance`) for 30 s, 60 s and 120 s. The clips of 60 s and 120 s have no limit: give their numbers. In the clips of the owner the rule needs 1 to 8 steps: make the test clip need 5 steps or more, and do not run the whole limiter where a cheaper test gives the same answer.
21. The rule alone (no encode) for 30 s with 4 tracks: print its time. The document guessed 20 to 50 ms. It is not a limit.

Private parity (`#[ignore]`, a name that starts with `private_`, the folders from 2 environment variables that the task text names):

22. For each of the 14 clips of the owner: decode the tracks of its tracks file, run the Rust rule, and compare with `s-eq.json`. The same answer of the test for real sound for each source, each gain within 0.05 dB, the same count of steps, the mix gain within 0.05 dB, the loudness of the result within 0.1 LU, and the last share of the limiter within 0.002. Report the largest difference of each number and the count of clips that pass. If a number differs, find the cause before you report. Print numbers and clip numbers only.

Checks:

23. `cargo fmt --all --check`. `cargo clippy --all-targets -- -D warnings` for `fn8-types`, `fn8-media`, `fn8-export`, `fn8-library`, `fn8-subtitles`, `fn8-ui` and `fn8`. `cargo test` for `fn8-media`, `fn8-export`, `fn8-ui` and `fn8`. You change no file of `ui/`, so its checks are not yours.

## Deliver

1. The code, the tests and the doc comments (the doc comment of `crates/fn8-media/src/lib.rs` and of `crates/fn8/src/lib.rs` with each new public item). Commit after each part, so that a stop of your run loses little.
2. Your final message: each new public item with its signature, each number of the rule that you ported, each test count, the numbers of tests 7, 8, 19, 20, 21 and 22, the buffers of part A point 5, each new log line with 1 example, and each place where the Rust rule differs from the reference or from this brief, with the reason.

## Your files

- `crates/fn8-media/**`.
- `crates/fn8/src/save.rs`, and in `crates/fn8/src/app.rs`, `cli.rs`, `settings.rs`, `lib.rs`, `highlights/auto.rs` and `highlights/list.rs` only what the parts above need. `crates/fn8/tests/**`.
- `crates/fn8-export/src/audio.rs`, and in the rest of `crates/fn8-export` only what the move of the limiter and the gains of the tracks need.
- `crates/fn8-ui/src/real.rs`: only `track_levels`, `decode_track` and their test.
- Each other caller of a function whose signature you change, in the whole workspace: only the call.
- `docs/clip-test.md` (the flag table).
- `scratch/a8/**` in your checkout (gitignored): your tools and outputs.

Read-only: everything else. This includes `crates/fn8-types`, `ui/**`, `design/**`, `CHANGELOG.md`, `Cargo.lock`, the clip folder of the owner and the private folders of the measurement.

## Rules

1. COMMON.md applies. Note section 3.7: the repository is public.
2. The clips of the owner hold the voices of other people. They never leave this PC. No sound of a clip, no name of a clip, no name of a game of a clip, no time of a clip and no name of a person goes into a file that git tracks, into a test name, into a log that you keep or into your report. Write no sound of a clip of the owner into any file: test 22 prints numbers only.
3. The private folders and the clip folder are read-only. Run a Python tool with `python -B`.
4. Never play a sound, never open a microphone, never show a window. Never start, stop or change the installed `fn8.exe` and `fn8-ui.exe`. Do not run `fn8.exe` of your build: the integrator does that at the merge. Run no `gpu_` test.
5. Run each build, each test and each long script through `scripts/low.cmd`: the owner may play.
6. The disk has little room. The task text names a build folder that has the dependencies built: use it for each cargo call. Read the free space of the drive before each release build. Under 6 GB: stop and report. Build with `-p <crate>`, not the whole workspace.
7. Give counts in your report, not time estimates. Mark a number that is a proxy as a proxy, and a thing that you did not measure as not measured. A waveform SNR is a proxy: no agent can hear a file.

## Not in this package

A rule for each friend or for each utterance (the owner: "I hear no difference."), a rule while fn8 records, a change of the numbers of the rule, a repair of the loudness of the result, a change of `AacEncoder::new_fast`, the switch in Settings and each text of the app (WP-U13), `fn8-types`, a run of the recorder, the test package, and `CHANGELOG.md`.
