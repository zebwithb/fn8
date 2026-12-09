# WP-A7: measure a balance of the sound sources in a clip, and equal voices (examples that the owner can hear, no product code)

Lane: Opus 5.5, thinking high (omp). Depends on: the code of WP-A4 and WP-A6 (`crates/fn8-audio/src/mixer.rs`, `crates/fn8-media/src/tracks.rs`, `loudness.rs` and `aac.rs`, `crates/fn8/src/save.rs`, `crates/fn8-export/src/audio.rs`) and `design/v2/spec.md` sections 6.13 and 13.4. No product code. No other package of the audio work runs at the same time.

## Goal

The owner said, in this order:

1. 2026-12-06: "game audio, discord audio and music audio were all getting recorded, but i would like to split them all". Since then fn8 keeps each source as its own track next to the clip (WP-A4, WP-A6).
2. 2026-12-07: "audio sounds from the game sound like it's in lower quality than the original sound".
3. 2026-12-09: "would like to set the default sound quality to 256 (double current default)". Done: the sound of a clip is 256 kbps by default.
4. 2026-12-09: "loudness should be default off, might mess it up too much, normalizing sound night be better for example different speaker volumes but still equalized". Done: `Loudness` is off by default.

Then the integrator measured the clips of the owner (point 1 of "What is known") and asked with a form: "What must fn8 make equally loud in a clip?" The owner chose this answer (binding):

"The sources, and also each friend in Discord: a quiet friend gets as loud as a loud friend. First, the same test. No change in fn8 yet."

"The same test" is the text of the answer above it in the form: "First, 1 agent tests this on my clips and makes examples that I can hear. No change in fn8 yet." The form named the sources: the game, the friends, the music and the microphone of the owner, at "about the same level". The owner did not choose "Nothing more now. A clip stays as recorded." The owner did not choose the sources alone.

You are that agent. You answer 3 questions with numbers, and you make examples that the owner can hear:

1. **The sources.** Which rule gives the game, the friends in Discord, the music and the microphone about the same level in each clip?
2. **The friends.** Which rule makes a quiet friend as loud as a loud friend? fn8 has all friends in 1 track (`Discord`).
3. **The place in fn8.** Where must the rule run, so that the sound stays good and the cost stays low?

The worry of the owner is in the words "might mess it up too much", and the owner asked 2 times for better sound. So a rule is not ready when a listener can hear that it makes the sound worse: noise that comes up in a pause, a level that moves up and down with each word, a word that starts too hard, distortion, a voice that gets thin. Find such faults and give their numbers. "Not ready", with the numbers that show it, is a valid result. You write no product code, and you change no file of the repository but your document.

## What is known

1. **The levels in the clips of the owner.** The integrator measured each clip that has a tracks file (14 clips, 30 s each, 2026-12-09, FFmpeg `ebur128`, integrated loudness in LUFS):
   1. `Game`: -58.0 to -41.2 in 14 of 14 clips.
   2. `Discord`: 8 clips have voices, at -25.8 to -17.9. The loudness range of this track is 8 to 20 LU.
   3. `Mic`: -31.7 to -26.4 in 10 clips. The others: -10.9 (1 clip, peak -0.7 dBFS), -41.5 and -47.7 (almost no speech), and 1 silent clip.
   4. `Music`: silent in each clip.
   5. The game is 21 to 34 LU under the friends in each of the 8 clips with voices. The microphone is 2 to 10 LU under the friends in 7 of them.
   6. The mix of a clip: -47.8 to -8.1. A clip with only game sound: -47.8.
2. **The cause.** fn8 records each program with a process loopback. That is the sound before a mixer program (for example SteelSeries Sonar) or the volume control of Windows changes its level. So a clip does not have the balance that the player hears. Another PC can have a loud game and quiet friends: the rule must work in both directions.
3. **The mix of the clip.** `MultiStreamMixer` (`crates/fn8-audio/src/mixer.rs`) sums the sources with no gain and limits each sample to -1.0..1.0. The recorder encodes this mix while it records, with the FFmpeg `aac` encoder and the coder `twoloop`, at the audio bitrate (256 kbps by default, 128 kbps before 2026-12-09 and in each clip of the owner). The packets go into the ring, and a save copies them. The MP4 has this 1 track, because Discord plays only the first track.
4. **The tracks.** `TrackRing` (`crates/fn8-media/src/tracks.rs`) keeps each source as 16-bit PCM at 48 kHz for the clip length and 5 s. After a save, `write_tracks` encodes them into `<clip name>.tracks.m4a`: 96 kbps for `Game`, `Discord` and `Music` (stereo), 64 kbps for `Mic` (mono), coder `fast` with no PNS, TNS, intensity stereo and mid/side stereo. Your data are these tracks. They went through that encoder at their low level. A build in fn8 has the PCM of the ring.
5. **`Loudness`** (`audio.normalize`, off by default): `fn8_media::normalize_audio` decodes the mix of the clip, measures it (BS.1770-4), and sets 1 gain for the whole clip: target -16 LUFS, sample peak at most -1 dBFS, gain from -20 to +30 dB, no change within 0.5 dB. Then it encodes the sound a second time (coder `fast`). The tracks file stores this gain (`fn8_gain_db`), and its tracks hold the sound before the gain. 4 of the 14 clips have a gain (+2.69 to +24.01 dB).
6. **The editor.** Each track has a volume from -24 to +12 dB (`GAIN_DB_MIN`, `GAIN_DB_MAX` in `crates/fn8-types/src/edit.rs`) and a mute. An export with a changed volume mixes the tracks of the tracks file and limits the mix at -1 dBFS (`mix_tracks` and `limit` in `crates/fn8-export/src/audio.rs`: 5 ms ahead, release 80 ms). Rule 5 of spec section 13.4: the sum of the tracks with the stored gain gives the mix of the clip.
7. **Cost today.** A save of the owner takes 88 to 114 ms with `Loudness` off (10 saves) and 510 to 699 ms with it on (3 saves). The limit of the plan: the file is on the disk 1 s or less after F8, at 50 MB and 30 s (`docs/PLAN.md` section 7). A clip can be 120 s long. The encoder of the live mix uses about 1.6% of one core at 128 kbps, and 0.4 to 1.0 points more at 256 kbps. The coder `fast` needs about 10 ms for each second of sound, and `twoloop` 22 to 35 ms (a debug build, 2026-12-09).
8. **Not known.** [INFERENCE] A game at -50 LUFS can lose quality in 2 places before a gain: in the 16-bit ring, and in the encoder (alone in its track, or in the mix under voices that are 30 LU louder). A gain after that place raises the fault with the sound. This can be the cause of the words of the owner in point 2 of the goal. Part B measures it.

## Part A: the data

1. Measure each clip that has a tracks file with your own tool. Check your numbers against point 1 above. For each track give: the integrated loudness, the sample peak, the part of the time with sound, and the level of the track in the pauses (its noise floor).
2. For `Discord` and `Mic`: find each utterance (a run of speech of 0.5 s or more), and give its loudness. Give the count of utterances and the spread of their loudness (from the 10% value to the 90% value) for each clip and for all clips.
3. Do the utterances of `Discord` form 2 or more level groups (a loud friend and a quiet friend)? Say how sure this is with 4 minutes of data. Use the level and, if you need it, a plain feature of the voice. Do not use a speech-to-text model.
4. Say what the data cannot show: music (silent in each clip), a PC with no mixer program, a clip longer than 30 s, more than a few friends.

## Part B: 2 tests with sound that you make by code

These tests show where a gain must sit. Use sound with tones, hard starts and a wide band, and a noise signal. Give band levels up to 20 kHz and a signal to noise number, not only 1 total number.

1. **The 16-bit ring.** Put a signal at -50 LUFS into 16-bit PCM as `TrackRing::push` does (no dither), then raise it by 30 dB. Compare it with the same signal that got the gain first.
2. **The encoder.** Use the pinned FFmpeg (the same `aac` encoder that fn8 links) with the coders and switches of point 3 and point 4 of "What is known".
   1. A signal at -50 LUFS alone, at 96 kbps with the track switches. Then +30 dB. Against: the gain first.
   2. The same signal in a mix with a voice-like signal at -20 LUFS, at 128 kbps and at 256 kbps with `twoloop`. Give the noise of the encoder (the decoded mix minus the mix before the encoder, with the time aligned) against the level of the quiet signal, for each band. Give it for the parts where the loud signal has a pause, and for the parts where it has sound.
   3. The second encode of `Loudness` on the same mix, for the size of that loss.
3. Say for each place if a listener can hear the loss after the gain, with the reason. Say what this means for your examples (they come from the encoded tracks) and for the place of the rule in fn8.

## Part C: the rules

Fix each rule and each number before you make the examples. Write each rule as numbered steps with its numbers in one place.

1. **The sources.** A gain for each source of a clip, from the sound of that clip. Decide and give reasons for:
   1. the target of each source. Make 2 variants: each source at the same loudness, and the voices 6 LU over the game and the music;
   2. a source with no real sound in the clip (the microphone with only breath, a game in a menu): the rule must not raise its noise. Give the test and its limit;
   3. the largest gain up and down for each kind of source;
   4. the level of the result (the mix after the gains) and the limiter. The result must not clip.
2. **The friends.** A rule for the `Discord` track, and the same rule for `Mic`. Measure 2 candidates or more, for example:
   1. one gain for each utterance, with the whole clip known (a save knows the whole clip), and a slow change only in a pause;
   2. a rule that knows only the past (it can run while fn8 records);
   3. one gain for each friend, if Part A shows that the friends can be told apart.
3. **The numbers of each rule on each clip.** Fix these before the run, and give your limits for "ready":
   1. the loudness of each source after the rule, against its target;
   2. the spread of the utterances before and after;
   3. the level in the pauses before and after (noise that comes up);
   4. the largest change of the gain inside 1 utterance, and in 1 s;
   5. the peak of the result, and the part of the samples that the limiter changes.
4. For each part of a rule that has 1 clip as its reason: 1 run with the part and 1 run with no such part, on all clips.

## Part D: the examples

1. Take 3 clips or more that have friends and the game. Put the clip that shows the difference best first.
2. For each clip make 4 sound files of the whole clip:
   1. `A`: as recorded. For a clip with a stored gain, `A` is the sum of its tracks with no gain;
   2. `B`: `Loudness` as fn8 does it today (the 1 gain of point 5, on the sound of the clip);
   3. `C`: the sources rule (the variant that you advise);
   4. `D`: the sources rule and the friends rule.
3. Add 1 clip with only game sound: `A`, `B` and `C`.
4. Format: AAC-LC, 256 kbps, 48 kHz, stereo, `.m4a`, sound only. Names: `<number>-<A to D>-<word>.m4a`, for example `01-C-sources.m4a`. No game name, no date and no name of a person in a file name.
5. Write `index.json` next to them: for each file the clip number, the variant, the loudness of the file, and the loudness of each source before and after.
6. Draw 1 picture for each example clip: bars of each source before and after, with no name of a person (the picture of the integrator in the private folder is the pattern).
7. Make also the other variant of point C.1.1 for the first clip (`C2`), so that the owner can choose by ear.
8. You cannot hear the files. So check each file with numbers: no clipping, the length, the loudness, and the values of point C.3.

## Part E: the place in fn8

No code. Say with file and function names where the rule can run, and what each place costs:

1. at a save, from the PCM of the track ring, with 1 encode of the new mix (then the live packets of the mix are not used for the clip);
2. while fn8 records, as a gain for each source before the mix and before the ring;
3. a mix of both (for example a gain for each source while fn8 records, and the friends rule at a save).

For each place give: the count of encodes of the saved sound, the work at a save for 30 s and for 120 s against the limit of 1 s (measure the encode time with the pinned FFmpeg, and estimate the rest from the count of samples), the work while fn8 records, and the memory. Then say what must change with it: the size budget (`fn8_types::budget::video_bitrate`), `Loudness`, the gain in the tracks file and rule 5 of spec section 13.4, the tracks that the editor shows, the automatic saves of Highlights, and the export. Give 1 advice, and name what is not measured.

End with 3 questions for the owner or fewer, each with your advice and 1 example.

## The private data

1. The clips of the owner hold the voices of other people. They never leave this PC: no network, no upload, no cloud tool. Read the clip folder only. Never write into it.
2. Put each private file (the examples, the index, the pictures, your tables for each clip, your tools) into the private folder that your task text names. Nothing of it goes into git.
3. Never play a sound, never open a sound device, never open a microphone. Do not run a speech-to-text model on the clips, and do not write down what a person says.
4. Your document names a clip by a number only (`c01` to `c14`): no game name, no time, no name of a person, no path of a home folder.
5. Start each run of more than a few seconds through `scripts/low.cmd`. Build no Rust code: the disk has 14 GB free. Use the pinned FFmpeg and Python (numpy, scipy, soundfile and librosa are installed). Install nothing.

## Your files

`docs/research/clip-sound-balance.md` (new). Nothing else in git.

The document has these parts: the question and the answer in 10 lines or fewer, the data (Part A), the 2 tests (Part B), each rule as numbered steps with its numbers (Part C), the numbers of each rule on each clip, the examples as a table of numbers (no sound in git), the place in fn8 (Part E), what is not measured, and the questions for the owner. Write it in Simplified Technical English.

## Acceptance

1. The document has each part above, and each number in it comes from a run that the document names.
2. The levels of Part A agree with point 1 of "What is known", or the document gives the cause of each difference.
3. Part B gives a clear yes or no for each place: can a listener hear the loss after a gain of 30 dB?
4. Each rule has its numbers fixed before the examples, and the document says so with the order of the work.
5. The examples exist for 3 clips with friends or more and 1 clip with only game sound. No file clips, each file has the length of its clip within 0.1 s, and `index.json` has each file.
6. The document says for each rule: ready or not ready, with the numbers of point C.3 against your limits.
7. `git status` of your worktree shows only your document. The private folder holds no file in git.

## Final message

As `docs/workplan/COMMON.md` section 5. Add: the path of each example file with 1 line for each (the clip number, the variant, the loudness), the advice in 5 lines or fewer, and the questions for the owner.
