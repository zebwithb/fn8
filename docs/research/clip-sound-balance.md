# Clip sound balance: the sources and the friends (WP-A7)

Status: research, 2026-12-09. Sections 1 to 11 changed no product code. The data are the 14 clips of the owner that have a tracks file, named `c01` to `c14` (oldest first). The clips, the examples, the tables and the tools stay on the PC of the owner, outside git. Section 11 is the review by the integrator. It corrects the level of the microphone (3 LU, point 2.1) and the cause in section 4.4 (point 2.3). Section 12 is the build of the rule for the sources (`Balance`) after the owner heard the examples, and its review.

## 1. The question and the answer

The owner asked: "The sources, and also each friend in Discord: a quiet friend gets as loud as a loud friend."

1. The sources: rule S (each source to -20 LUFS from the whole clip, then 1 mix gain and the limiter of the export) puts each source with real sound within 1 LU of its target or at its cap in 14 of 14 clips. The game gets +21 to +30 dB (the cap of +30 dB in 9 clips). Rule S is not ready: 1 clip fails the limiter limit, and each result is 1 to 10 LU under -16 LUFS, because the limit on the limiter lowers the whole mix.
2. The friends: rule F1 (1 gain for each utterance, the whole clip known, a change only in a pause) takes the spread of the friends from 9.5 to 0.1 LU (`c09`) and from 6.8 to 0.1 LU (`c04`). It changes no gain inside a word, keeps the noise in the pauses under its limit and makes no hard start. It is not ready by the fixed limits: 1 clip and the spread over all clips miss the limit of 3 LU.
3. A rule with the past only (F2) moves the level inside words by up to 11.6 dB: not ready. A rule for each friend: not possible with these data (25 s of friends' speech).
4. The place: at a save, from the PCM of the track ring, with 1 encode. Not on the encoded mix (the game detail under the voices is gone, section 4.3), and not as a second encode (11 dB less SNR at 256 kbps, section 4.4). A save of 30 s then needs about 0.6 to 1.0 s, a save of 120 s more than 1 s (the encode measured with the FFmpeg CLI, the rest estimated).
5. The owner decides by ear: 20 examples, 5 clips.

## 2. The order of the work

1. Read the code and the spec. Write the tools: a BS.1770-4 meter, an utterance detector, a port of the export limiter.
2. Check the meter against FFmpeg `ebur128` (section 3.1).
3. Measure the 14 clips (Part A, section 3).
4. Run the 2 tests with sound made by code (Part B, section 4).
5. Fix each rule and each limit (Part C, section 5). Time of the fix: before any run of a rule on a clip.
6. Run each rule on all 14 clips. Before the full run, 1 code check ran on `c09`. It found no bug, and no rule or limit changed after it. The tie-break for the advised variant was fixed after that code check and before the full run.
7. Make the examples (Part D, section 7). No rule and no limit changed after the run of step 6.
8. Measure the encode times (Part E, section 8).

Thus each number of sections 6 and 7 comes from rules that were fixed before the run. The only numbers that were seen before the full run are the 12 rows of `c09`.

## 3. The data (Part A)

### 3.1 The meter

The tool measures the BS.1770-4 integrated loudness with its own filters and gates. Against FFmpeg `ebur128` on 5 tracks and 5 clip mixes (`c05`, `c08`, `c10`, `c12`, `c13`), the largest difference is 0.04 LU (limit 0.2 LU).

### 3.2 The levels of each track

Run: `part_a.py` (each track decoded from the tracks file with the pinned FFmpeg). Units: loudness in LUFS, peak in dBFS. "Sound" is the part of the 20 ms frames that are 15 dB or more over the floor of the track and over -70 LUFS. "Floor" is the 10th percentile of the 20 ms frame levels (K-weighted). -140 is digital zero.

| Clip | Stored gain | Game: LUFS, peak, sound, floor | Discord: LUFS, peak, sound | Mic: LUFS, peak, sound | Clip mix: LUFS |
|---|---|---|---|---|---|
| c01 | +24.01 | -50.5, -31.8, 17%, -73.8 | no track | -41.5, -24.8, 5% | -20.4 |
| c02 | +12.33 | -50.6, -32.2, 22%, -76.7 | no track | -29.1, -13.5, 4% | -20.6 |
| c03 | +2.69 | -50.9, -34.6, 33%, -76.6 | -19.9, -5.7, 15% | -29.8, -3.5, 7% | -19.2 |
| c04 | +6.50 | -51.5, -28.6, 24%, -73.7 | -24.6, -7.6, 14% | -27.0, -9.5, 13% | -18.2 |
| c05 | 0 | -46.8, -28.8, 2%, -56.1 | -25.8, -8.5, 5% | -28.2, -11.5, 6% | -26.8 |
| c06 | 0 | -41.2, -22.1, 24%, -73.2 | -20.4, -5.7, 4% | -26.4, -6.6, 19% | -23.3 |
| c07 | 0 | -45.3, -25.4, 56%, -71.1 | silent | -29.1, -11.3, 2% | -36.7 |
| c08 | 0 | -51.2, -28.3, 24%, -81.3 | -17.9, -5.4, 11% | -47.7, -26.2, 2% | -19.1 |
| c09 | 0 | -52.7, -35.7, 30%, -74.3 | -25.6, -10.2, 14% | -30.6, -10.7, 13% | -26.6 |
| c10 | 0 | -50.0, -28.0, 26%, -73.2 | -21.9, -5.9, 13% | -29.0, -9.2, 7% | -23.1 |
| c11 | 0 | -58.0, -37.2, 5%, -67.9 | -24.4, -6.1, 15% | -27.4, -3.7, 12% | -24.2 |
| c12 | 0 | -47.7, -31.1, 31%, -69.7 | silent | silent (peak -89.4) | -47.8 |
| c13 | 0 | -48.1, -29.7, 19%, -60.7 | silent | -31.7, -19.9, 2% | -41.2 |
| c14 | 0 | -56.4, -36.7, 13%, -86.6 | silent | -10.9, -0.7, 9% | -8.1 |

Other facts:

1. The floor of `Discord` and of `Mic` is digital zero (-140) in each clip. Discord and the microphone path send zeros in a pause. Thus a gain does not raise a noise floor in most pauses of these tracks.
2. `Music` has no sound in any clip (0% sound). 4 clips have a faint signal of -65.8 to -69.8 LUFS in it (`c05`, `c08`, `c10`, `c11`).
3. `c01` and `c02` have no `Discord` and `Music` track (an older version of fn8).
4. The 4 clips with a stored gain: the sum of the tracks with the stored gain is within 0.08 LU of the clip mix. Thus rule 5 of spec section 13.4 holds on the clips of the owner.

Comparison with point 1 of "What is known" of the brief: each number agrees within 0.05 LU (the rounding of FFmpeg). There is 1 difference of words: the brief says that `Music` is silent. It has no sound, but 4 clips have the faint signal of point 2.

### 3.3 The utterances

Run: `part_a.py`, `part_a3.py`. The detector: a 20 ms frame is active when it is 15 dB over the floor and over -55 LUFS. Gaps shorter than 0.25 s are filled. An utterance is a run of 0.5 s or more. Its loudness is the mean power of its active frames.

| Track | Utterances | Clips | Speech | Spread, all clips (p10 to p90) | Spread inside a clip (deviation from the clip median, p10 to p90) |
|---|---|---|---|---|---|
| Discord | 23 | 8 | 24.9 s | -31.5 to -18.2 LUFS (13.4 LU) | 6.5 LU |
| Mic | 27 | 13 | 27.6 s | -31.1 to -24.5 LUFS (6.6 LU) | 3.5 LU |

The spread of `Discord` in each clip (count, p10 to p90): `c03` 3, 15.8 LU (1 of the 3 is a short sound with a centroid of 2.7 kHz, possibly not a voice). `c04` 4, 6.8 LU. `c05` 2, 0.6 LU. `c06` 1. `c08` 2, 0.9 LU. `c09` 5, 9.5 LU. `c10` 2, 5.2 LU. `c11` 4, 3.3 LU.

Thus in 3 clips (`c03`, `c04`, `c09`) one utterance is 7 to 16 LU quieter than another one. That is the "quiet friend" of the owner.

### 3.4 Level groups in Discord (a loud friend and a quiet friend)

Method (`part_a3.py`): the deviation of each utterance from the median of its clip. 2 groups by the best split of the sorted values (3 utterances or more in each group). Ashman's D measures the separation. Then 4000 draws of 1 normal group with the same count and spread give the chance that 1 group alone gives the same D. The same with the median pitch (YIN, 70 to 400 Hz) of each utterance.

| Feature | Ashman's D | Groups | Chance from 1 group |
|---|---|---|---|
| Level | 2.97 | 3 and 20 | 99.8% |
| Pitch | 4.99 | 3 and 20 | 19.9% |

The level of an utterance does not follow its pitch (Spearman 0.05). The median level of the low-pitch group is 1.2 LU over the high-pitch group.

Result: the data do not show 2 level groups. 4 minutes of clips hold only 25 s of Discord speech in 23 utterances, and most clips have 1 to 5 utterances. That is too little to tell friends apart. Thus a rule with 1 gain for each friend (C.2.3) cannot be built from these data. It is not measured.

### 3.5 What the data cannot show

1. Music: the `Music` track has no sound in any clip.
2. A PC with no mixer program: then the game can be louder than the friends. The rules of section 5 work in both directions, but no clip shows it.
3. A clip longer than 30 s: each clip is 29 to 30 s long.
4. More than a few friends: no clip shows 3 or more voices that can be told apart.
5. Long speech: the longest Discord utterance is 2.8 s.

## 4. The 2 tests with sound made by code (Part B)

Run: `synth.py`. The signals (stereo, 48 kHz, 12 s):

1. `G` (like a game) at -50 LUFS: 3 decaying tones (220 Hz, 1.5 kHz, 9 kHz), hard starts (noise bursts, 1 ms attack, 150 ms decay), a wide pink-noise bed, and a pause of 1.5 s with only the tail of a decay.
2. `V` (like a voice) at -20 LUFS: a harmonic sound (140 Hz, harmonics to 8 kHz, 3 formants), syllables at 4 Hz, 1.6 s on and 1.0 s off, short hiss (4 to 10 kHz).

The numbers are band levels (STFT, octave bands from 22 Hz to 20 kHz) of the signal and of the error, and their difference (SNR). The error is the result minus the exact signal, with the time aligned. A waveform SNR is a proxy: an AAC encoder hides its noise under the signal, so a low SNR is not always audible. The useful number is the difference between 2 places of the same gain.

Bands: 1 = 22-44 Hz, 2 = 44-88, 3 = 88-177, 4 = 177-355, 5 = 355-710, 6 = 710-1420, 7 = 1420-2840, 8 = 2840-5680, 9 = 5680-11360, 10 = 11360-20000 Hz.

### 4.1 The 16-bit ring, then +30 dB

`G` at -50 LUFS goes into 16-bit PCM as `TrackRing::push` does (limit to -1..1, times 32767, round, no dither). Then +30 dB. Against: +30 dB first, then 16 bits.

| Case | SNR in bands 1 to 10 (dB) | Total SNR | Error level |
|---|---|---|---|
| Ring, then +30 dB | 49 45 44 58 48 47 50 48 48 45 | 44.7 dB | -71.1 dBFS RMS, -65 LUFS |
| +30 dB first | 79 75 74 93 78 78 81 78 78 75 | 74.7 dB | -101.1 dBFS RMS |
| Ring, then +30 dB, only the tail of a decay | -36 -31 -10 21 -51 -66 13 -118 5 -142 | | the tail is 4 steps (LSB) or less |

The rounding error of the ring is -95 LUFS before a gain. The floor of the game in the clips is -56 to -87 LUFS (section 3.2). Thus the error is 8 to 39 dB under the quietest parts of the game in each clip. After +30 dB it is at -65 LUFS, 44 LU or more under a clip at -21 LUFS. Only the tail of a decay at 4 steps or less gets a large error (SNR 21 dB and less in the bands of its tones).

Answer: no. A listener cannot hear the loss of the ring after +30 dB in normal game sound, because the error stays 8 to 39 dB under the floor of the game itself. The tail of a sound that fades to silence gets distortion at 4 steps or less: after the gain it plays at about -60 LUFS. For the owner: listen for a grainy end of a fading sound in example 05 `C` (game +30 dB).

### 4.2 The track encoder, then +30 dB

The pinned FFmpeg `aac`, coder `fast`, 96 kbps, PNS, TNS, intensity stereo and mid/side stereo off (the switches of `AacEncoder::new_track`).

| Case | SNR in bands 1 to 10 (dB) | Total SNR |
|---|---|---|
| Encoder at -50 LUFS, then +30 dB | 11 7 4 17 8 7 9 6 5 3 | 5.4 dB |
| +30 dB first, then the encoder | 10 6 4 17 8 7 10 6 5 3 | 5.4 dB |
| 16-bit ring, encoder, then +30 dB (a tracks file) | 10 6 4 17 8 8 10 6 5 3 | 5.3 dB |
| Encoder, then +30 dB, only the tail of a decay | -4 -9 -7 26 -7 -37 31 -39 28 -49 | |
| +30 dB first, only the tail of a decay | -1 -9 5 45 -6 -30 40 -39 36 -49 | |

The 2 places give the same error within 1.1 dB in each band. The low total SNR (5 dB) is the same in both places: it is the normal noise of a perceptual encoder at 96 kbps on noise-like sound (a proxy, see above). Only the tail of a decay gets 8 to 20 dB less SNR in the bands of its tones (bands 4, 7 and 9) when the gain comes after the encoder.

Answer: no for normal game sound. The encoder of a track does not lose more at -50 LUFS than at -20 LUFS. The tail of a fading sound loses 8 to 20 dB of SNR. For the owner: the same check as in 4.1.

### 4.3 The live mix: a quiet game under loud voices

`G` at -50 LUFS plus `V` at -20 LUFS, coder `twoloop` (the live encoder). The SNR is the level of `G` against the noise of the encoder, in each band.

| Bitrate and case | V pauses: SNR bands 1 to 10 (dB) | V sounds: SNR bands 1 to 10 (dB) |
|---|---|---|
| 128 kbps, game at -50 | 16 13 10 23 14 13 16 13 12 10 | -12 -16 -21 -5 -20 -18 -12 -12 -12 1 |
| 256 kbps, game at -50 | 19 16 16 30 17 16 20 18 18 18 | -11 -15 -17 0 -16 -11 -3 0 0 10 |
| 128 kbps, game +30 dB before the mix | 15 13 10 22 13 12 15 12 12 10 | 12 10 5 19 4 7 12 9 9 7 |
| 256 kbps, game +30 dB before the mix | 18 16 15 30 15 15 18 17 19 18 | 16 14 10 25 12 12 16 16 18 16 |

While a voice sounds, the noise of the encoder is up to 21 dB (128 kbps) and 17 dB (256 kbps) louder than the quiet game in its own bands. The encoder may do this, because the voice hides the noise. But the game detail is gone from the mix. No gain after the encoder can return it. With the gain before the mix, the game keeps an SNR of 4 to 25 dB, the same as alone (4.2).

Answer: yes. A gain of +30 dB for the game is not possible on the encoded mix (1 track), and the game detail under the voices is lost in it. This is a probable part of the words of the owner on 2026-12-07 ("lower quality than the original sound") [INFERENCE: not proven by a listener]. Thus a balance rule must use the separate sources (the ring or the sources before the mix), never the encoded mix.

### 4.4 The second encode of `Loudness`

The decoded live mix gets 1 gain (the rule of `normalize_audio`: +4.1 dB here) and goes through the coder `fast` again at the same bitrate.

| Bitrate | Total SNR of the mix, 1 encode (`twoloop`) | After the second encode (`fast`) |
|---|---|---|
| 128 kbps | 22.7 dB | 19.3 dB |
| 256 kbps | 30.1 dB | 18.9 dB |

At 256 kbps the second encode removes most of the gain of the higher bitrate: the result is at the level of 128 kbps. Bands 9 and 10 (5.7 to 20 kHz) have an SNR of 7 dB and 4 dB after it.

A check (`b23_check.py`) shows that the time alignment is correct (a shift of 1 sample lowers the SNR by 6 dB), and that PNS is not the cause (the same result with `aac_pns` 0). With `twoloop` as the second coder, the second encode alone has an SNR of 27.8 dB (bands 9 and 10: 18 and 14 dB), against 19.3 dB with `fast`. As the first and only encode of the same mix at 256 kbps, `fast` gives 39.8 dB and `twoloop` 30.1 dB (`part_e.py`). Thus the loss comes from the second generation with `fast`, not from the coder `fast` as such. A waveform SNR does not rank 2 coders by ear.

Answer: yes, at 256 kbps. The second encode of `Loudness` costs 11 dB of SNR (a waveform proxy), most of it above 5.7 kHz. A rule at a save must encode the sound 1 time, from the PCM. For the owner: compare example `B` (made here with 1 encode from the tracks, so it does not have this loss) with a clip that fn8 saves with `Loudness` on.

### 4.5 What this means

1. For the examples: they come from the tracks files (16 bits, then `fast` at 96 kbps). Sections 4.1 and 4.2 show that a gain after these steps adds no loss to normal sound. Thus the examples show the sound of the rules fairly, with 2 limits: a tracks file has the quality of 96 kbps, and each example is a second generation (the tracks file, then the example at 256 kbps with `twoloop`). A rule in fn8 that uses the PCM of the ring sounds the same or better.
2. For the place of the rule in fn8: the gain can come after the ring (at a save) or before the mix (while fn8 records). It must not come after the live encoder.

## 5. The rules (Part C)

Each rule and each number below was fixed before any run of a rule on a clip (section 2).

### 5.1 Common terms

1. Frame: 20 ms at 48 kHz.
2. Frame level: the K-weighted power of the frame (the filter of BS.1770-4, channel weight 1.0), in dB, with the offset -0.691. Digital zero is -140.
3. Floor: the 10th percentile of the frame levels of a track.
4. Utterance detector (for `Discord` and `Mic`): a frame is active when its level is over max(floor + 15 dB, -55 LUFS). Gaps shorter than 0.25 s are filled. An utterance is a run of 0.5 s or more. Its loudness is the mean power of its active frames.

### 5.2 Rule S: the sources

1. For each track, measure L: the BS.1770-4 integrated loudness of the track over the clip.
2. Test for real sound. `Game` and `Music`: real sound when 1.0 s or more of frames are over max(floor + 15 dB, -70 LUFS). `Discord` and `Mic`: real sound when the utterances are 0.5 s or longer together. A source with no real sound can get a gain down, never up.
3. Set the target of each source. Variant `S-eq`: each source at -20 LUFS. Variant `S-voice`: `Discord` and `Mic` at -19 LUFS, `Game` and `Music` at -25 LUFS (the voices 6 LU over the game).
4. Set the gain g = target - L, limited to -20..+30 dB for `Game` and `Music` and to -20..+20 dB for `Discord` and `Mic`. A silent track gets no gain.
5. Mix: the sum of each track times its gain. The mono `Mic` goes to both channels.
6. Mix gain m = -16 - (loudness of the mix), limited to -6..+6 dB.
7. Limit the mix with the limiter of the export (`fn8_export::audio::limit`: ceiling -1 dBFS, look-ahead 5 ms, release 80 ms). If the limiter changes more than 1% of the samples, lower m by 1 dB and limit again (10 times or fewer).

Reasons: -20 LUFS for each source gives a mix near -16 LUFS when 2 or 3 sources sound at the same time. The cap of +30 dB is the cap of `Loudness`, and Part B shows that a gain of +30 dB after the ring and the track encoder adds no audible loss to normal sound. The caps of the voices are lower, because the voices are already near the target (2 to 12 LU from it). The test of step 2 keeps the noise of a source with no real sound at its level.

### 5.3 Rule F1: the friends, with the whole clip known

F1 runs before rule S, on `Discord` and on `Mic`, at a save (the save knows the whole clip).

1. Find the utterances. Ls = the loudness of all utterances of the track together.
2. Set a gain for each utterance: g_u = Ls - L_u, limited to -9..+9 dB. A gain under 1 dB (either sign) becomes 0.
3. Keep the gain constant from 50 ms before the start to 50 ms after the end of each utterance.
4. Between 2 utterances, move the gain in a straight line in the middle of the pause, over min(200 ms, pause - 100 ms). Before the first utterance and after the last one, keep the value of that utterance.
5. A short sound (a run under 0.5 s) gets the gain curve at its time. It gets no value of its own.

### 5.4 Rule F2: the friends, with the past only

F2 can run while fn8 records.

1. For each frame, find the active state as the detector does, but with the past only: the floor is the 10th percentile of the last 10 s, and a hold of 0.25 s replaces the gap fill.
2. E = the mean power of the active frames of the last 1.0 s. With fewer than 10 active frames in that time, the gain holds.
3. Target g* = -23 - E, limited to -9..+9 dB. (A rule with the past only cannot know the level of the clip. Rule S sets the source level after it.)
4. Move the gain toward g* by 6 dB/s or less, only in active frames. In a pause, the gain holds.

### 5.5 Rule F3: 1 gain for each friend

Not run. Section 3.4 shows no level groups in the data.

### 5.6 The limits for "ready"

1. Source level: each source with real sound is within 1.0 LU of its target after rule S (before the mix gain), or its gain is at a cap.
2. Spread of the utterances (p10 to p90) after a friends rule: 3.0 LU or less in each clip with 3 utterances or more, and 3.0 LU or less over all clips together (for each track).
3. Noise in the pauses: the 90th percentile of the frame levels of `Discord` and `Mic` outside the utterances, after all gains, is at most 3 dB over the level before, or at most -60 LUFS.
4. Gain change: 2.0 dB or less inside 1 utterance (over its active frames). 12 dB or less within 1 s (between 2 active frames). 1.0 dB or less in the 100 ms before an utterance starts (no hard start).
5. The result: a sample peak of -1.0 dBFS or less after the limiter. The limiter changes 1% of the samples or less, and lowers the level by 6 dB or less. Each example file: a sample peak under 0 dBFS, the length of the clip within 0.1 s, and the loudness within 1 LU of the result before the encode.

Limits 1, 3 and 5 apply to rule S. Limits 2, 3, 4 and 5 apply to a friends rule. The choice of the advised variant (fixed before the full run): the variant with fewer failures over rule S alone and rule S with F1. With the same count: `S-voice`.

## 6. The numbers of each rule on each clip

Run: `run_c.py` (14 clips, 12 runs each: 2 variants, no friends rule or F1 or F2, the test for real sound of the game on or off), `evaluate_c.py`.

### 6.1 The count of failures

| Run | Failures | Failed limits |
|---|---|---|
| `S-eq` | 8 | limit 5: `c03`, the limiter changes 1.77% of the samples. Limit 2 in 7 tracks (no friends rule, for comparison only) |
| `S-eq` + F1 | 3 | limit 2: `c03` Discord 15.8 to 8.6 LU. Over all clips: Discord 8.2 LU, Mic 6.1 LU |
| `S-eq` + F2 | 28 | limit 4: 20 of 22 speech tracks change more than 2 dB inside an utterance (up to 11.6 dB). Limit 2: 6 clips and over all clips |
| `S-voice` | 8 | limit 5: `c03`, 2.39%. Limit 2 in 7 tracks (for comparison only) |
| `S-voice` + F1 | 4 | limit 5: `c03`, 1.99%. Limit 2: `c03`, and over all clips (Discord 6.2 LU, Mic 7.4 LU) |
| `S-voice` + F2 | 29 | as `S-eq` + F2, and limit 5 in `c03` |

No run fails limit 1 (the source level) or limit 3 (noise in the pauses). The runs with the test for real sound off have the same counts. The advised variant by the fixed choice: `S-eq` (8 + 3 = 11 failures against 8 + 4 = 12). The margin is 1 failure in 1 clip. Thus the examples give `S-voice` as `C2` for example 01, and the owner chooses by ear.

### 6.2 Rule S (`S-eq`) on each clip

Source: loudness before, after rule S (before the mix gain), and the gain. "cap" means the gain is at its cap. "Result" is the loudness of the mix after the mix gain and the limiter.

| Clip | Game | Discord | Mic | Mix gain | Result | Limiter changes |
|---|---|---|---|---|---|---|
| c01 | -50.5 to -20.7 (+30.0, cap) | no track | -41.5 to -22.0 (+20.0, cap) | -1.1 | -21.0 | 0% |
| c02 | -50.6 to -21.0 (+30.0, cap) | no track | -29.1 to -20.0 (+9.1) | +0.5 | -20.0 | 0% |
| c03 | -50.9 to -21.0 (+30.0, cap) | -19.9 to -20.0 (-0.1) | -29.8 to -20.0 (+9.8) | -7.1 | -26.0 | 1.77% (fails) |
| c04 | -51.5 to -21.7 (+30.0, cap) | -24.6 to -20.0 (+4.6) | -27.0 to -20.0 (+7.0) | -2.5 | -21.0 | 0% |
| c05 | -46.8, no real sound, no gain | -25.8 to -20.0 (+5.8) | -28.2 to -20.0 (+8.2) | +1.4 | -17.0 | 0% |
| c06 | -41.2 to -20.1 (+21.2) | -20.4 to -20.0 (+0.4) | -26.4 to -20.1 (+6.4) | -1.7 | -19.0 | 0% |
| c07 | -45.3 to -20.0 (+25.3) | silent | -29.1 to -20.0 (+9.1) | -1.5 | -21.0 | 0% |
| c08 | -51.2 to -21.2 (+30.0, cap) | -17.9 to -20.0 (-2.1) | -47.7 to -27.7 (+20.0, cap) | -3.2 | -24.0 | 0% |
| c09 | -52.7 to -22.8 (+30.0, cap) | -25.6 to -20.1 (+5.6) | -30.6 to -20.0 (+10.6) | -1.6 | -21.0 | 0% |
| c10 | -50.0 to -20.2 (+30.0, cap) | -21.9 to -20.0 (+1.9) | -29.0 to -20.0 (+9.0) | -3.1 | -22.0 | 0% |
| c11 | -58.0 to -28.0 (+30.0, cap) | -24.4 to -20.0 (+4.4) | -27.4 to -20.0 (+7.4) | -5.6 | -24.0 | 0% |
| c12 | -47.7 to -20.0 (+27.7) | silent | silent | +2.0 | -18.0 | 0% |
| c13 | -48.0 to -20.0 (+28.1) | silent | -31.7 to -20.0 (+11.7) | -0.3 | -20.0 | 0% |
| c14 | -56.4 to -26.8 (+30.0, cap) | silent | -10.9 to -20.0 (-9.1) | +5.0 | -18.1 | 0% |

Notes:

1. The game is at its cap of +30 dB in 9 of 14 clips. With `S-voice` (game target -25) it is at its cap in 2 clips (`c11`, `c14`).
2. A game at its cap is up to 0.3 LU under L + 30: after the gain, more blocks pass the absolute gate of -70 LUFS.
3. Step 7 lowers the mix gain in each of the 14 clips: the results are -26 to -17 LUFS, not -16. At the mix gain of step 6 the limiter changes more than 1% of the samples in each clip, because its release of 80 ms counts after each peak. The peaks come from game sounds with hard starts at up to +30 dB, and in `c03` from a microphone with a peak 26 dB over its loudness (-3.5 dBFS at -29.8 LUFS), raised by 9.8 dB. In `c03` 10 steps of 1 dB are not enough.
4. The level in the pauses of `Discord` and `Mic` stays at -86 LUFS or lower in each clip. The largest rise is in `c01` `Mic` (+19 dB, from -105 to -86 LUFS). That is 65 LU under the result.

Verdict for rule S: not ready. It fails limit 5 in 1 of 14 clips (`c03`), and step 7 makes each result 1 to 10 LU quieter than -16 LUFS. The cause is known: the peaks of single sources after their gain. A fix (a peak limit for each source before the mix, or a looser limit 5b) is not measured.

### 6.3 Rule F1 with rule S (`S-eq` + F1) on each clip

Spread: the spread of the utterances (p10 to p90) before and after, and the count of utterances. Pause: the 90th percentile of the frame levels outside the utterances, before and after (LUFS). Change: the largest gain change inside 1 utterance, and within 1 s.

| Clip | Discord spread | Mic spread | Discord pause | Mic pause | Change inside, in 1 s (dB) | Result | Limiter |
|---|---|---|---|---|---|---|---|
| c01 | no track | 0.0 to 0.0 (1) | no track | -105 to -86 | 0.0, 0.0 | -21.0 | 0% |
| c02 | no track | 0.0 to 0.0 (1) | no track | -140 to -130 | 0.0, 0.0 | -20.0 | 0% |
| c03 | 15.8 to 8.6 (3) (fails) | 5.3 to 0.0 (3) | -112 to -110 | -105 to -100 | 0.0, 9.0 | -25.0 | 0% |
| c04 | 6.8 to 0.1 (4) | 3.8 to 0.0 (3) | -140 to -132 | -99 to -93 | 0.0, 0.0 | -21.0 | 0% |
| c05 | 0.6 to 0.6 (2) | 0.1 to 0.1 (2) | -140 to -133 | -115 to -105 | 0.0, 0.0 | -17.0 | 0% |
| c06 | 0.0 to 0.0 (1) | 2.3 to 0.3 (4) | -140 to -140 | -99 to -93 | 0.0, 1.2 | -18.0 | 0% |
| c07 | silent | 0.0 to 0.0 (1) | silent | -140 to -132 | 0.0, 0.0 | -21.0 | 0% |
| c08 | 0.9 to 0.9 (2) | 0.0 to 0.0 (1) | -140 to -140 | -140 to -123 | 0.0, 0.0 | -24.0 | 0% |
| c09 | 9.5 to 0.1 (5) | 1.9 to 1.2 (3) | -119 to -110 | -98 to -89 | 0.0, 0.9 | -20.0 | 0% |
| c10 | 5.2 to 0.0 (2) | 1.4 to 0.5 (3) | -140 to -136 | -140 to -134 | 0.0, 0.0 | -23.0 | 0% |
| c11 | 3.3 to 0.0 (4) | 3.4 to 0.3 (3) | -114 to -116 | -98 to -95 | 0.0, 0.0 | -23.0 | 0% |
| c12 | silent | silent | silent | silent | none | -18.0 | 0% |
| c13 | silent | 0.0 to 0.0 (1) | silent | -126 to -115 | 0.0, 0.0 | -20.0 | 0% |
| c14 | silent | 0.0 to 0.0 (1) | silent | -140 to -140 | 0.0, 0.0 | -18.1 | 0% |

Notes:

1. `c03`: 1 of the 3 utterances is a short sound (0.58 s, centroid 2.7 kHz) 19 LU under the others. The cap of +9 dB stops it. To raise a short sound that is possibly not a voice by 19 dB is a fault that a listener can hear, so the cap does its work. But the limit fails.
2. Over all clips the spread is 8.2 LU (Discord) and 6.1 LU (Mic). Without the mix gain of step 7 of rule S it is 3.8 and 2.1 LU. Thus most of it comes from step 7 (results from -25 to -17 LUFS), not from F1.
3. The gain changes only in pauses: 0.0 dB inside each utterance, 0.0 dB in the 100 ms before each start. The largest change within 1 s is 9.0 dB, in a pause of `c03`.
4. The first 300 ms of an utterance are up to 5.8 dB over the whole utterance (`c04` Discord). The number is the same before and after F1, because F1 does not change the gain inside an utterance.
5. The detector of these numbers is the detector of F1. Thus limit 2 and limit 4 are measured with the rule's own view of speech: a proxy. An ear can find a word that the detector did not find.

Verdict for F1: not ready by the fixed limits (limit 2 fails in `c03` and over all clips). It passes each limit of a fault that a listener can hear (limits 3, 4 and 5) in all 14 clips. For the owner: does `D` sound worse than `C` anywhere?

### 6.4 Rule F2 (past only)

F2 fails limit 4 in 20 of the 21 speech tracks with utterances: the gain moves 2.3 to 11.6 dB inside 1 utterance (`c14` Mic: 11.6 dB, `c08` Discord: 6.5 dB). The spread gets larger in 6 of the 10 speech tracks with 3 utterances or more (Discord `c09` 9.5 to 11.0 LU). Over all clips: Discord 12.6 LU (11.4 with no friends rule). The cause: the utterances are 0.5 to 2.8 s long, and a rule with the past only needs about 1 s to measure a voice. Thus it acts in the middle of the next words.

Verdict for F2: not ready. A rule with the past only cannot make a quiet friend as loud as a loud friend in these clips. It makes a level that moves with each word.

### 6.5 The test for real sound of the game (C.4)

The test has 1 clip as its reason (`c05`: a steady game sound, -46.8 LUFS, with 0.6 s of frames over its floor + 15 dB). Runs with and without it, on all 14 clips: only `c05` changes. With the test, its game stays at -46.8 LUFS. Without it, the game gets +26.8 dB (`S-eq`) or +21.8 dB (`S-voice`). The failure counts do not change. The limits do not show which is better: for the owner (no example has `c05`).

## 7. The examples (Part D)

Run: `make_examples.py S-eq`. 20 files, AAC-LC, 256 kbps, 48 kHz, stereo, `.m4a` (the pinned FFmpeg, coder `twoloop`). Each file is the whole clip. `A` is the sum of the tracks with no gain (also for `c04`, which has a stored gain of +6.50 dB). `B` is `Loudness` as fn8 does it today (1 gain on `A`). `C` is rule S (`S-eq`). `D` is F1, then rule S. `C2` is rule S with `S-voice`. The levels of the sources are inside the file, in LUFS.

| File | Clip | Variant | File LUFS | Peak dBFS | Game | Discord | Mic | Rule |
|---|---|---|---|---|---|---|---|---|
| `01-A-recorded.m4a` | c09 | A | -26.7 | -10.3 | -52.7 | -25.6 | -30.6 | sum of the tracks, no gain |
| `01-B-loudness.m4a` | c09 | B | -17.5 | -1.0 | -43.5 | -16.3 | -21.3 | `Loudness`, 1 gain +9.26 dB |
| `01-C-sources.m4a` | c09 | C | -21.0 | -1.7 | -24.3 | -21.7 | -21.6 | `S-eq`, mix gain -1.6 dB |
| `01-D-friends.m4a` | c09 | D | -20.0 | -1.1 | -23.5 | -20.8 | -20.8 | `S-eq` + F1, mix gain -0.8 dB |
| `01-C2-sources-voices.m4a` | c09 | C2 | -22.0 | -1.9 | -27.9 | -21.9 | -21.8 | `S-voice`, mix gain -2.8 dB |
| `02-A-recorded.m4a` | c04 | A | -24.7 | -7.6 | -51.5 | -24.6 | -27.0 | sum of the tracks, no gain |
| `02-B-loudness.m4a` | c04 | B | -18.1 | -1.0 | -44.9 | -18.1 | -20.5 | `Loudness`, 1 gain +6.55 dB |
| `02-C-sources.m4a` | c04 | C | -21.0 | -1.1 | -24.2 | -22.5 | -22.5 | `S-eq`, mix gain -2.5 dB |
| `02-D-friends.m4a` | c04 | D | -21.0 | -1.2 | -24.2 | -22.6 | -22.7 | `S-eq` + F1, mix gain -2.6 dB |
| `03-A-recorded.m4a` | c11 | A | -24.1 | -3.7 | -58.0 | -24.4 | -27.4 | sum of the tracks, no gain |
| `03-B-loudness.m4a` | c11 | B | -21.4 | -1.0 | -55.3 | -21.7 | -24.7 | `Loudness`, 1 gain +2.71 dB |
| `03-C-sources.m4a` | c11 | C | -24.0 | -1.8 | -33.5 | -25.6 | -25.6 | `S-eq`, mix gain -5.6 dB |
| `03-D-friends.m4a` | c11 | D | -23.0 | -2.0 | -32.5 | -24.5 | -24.5 | `S-eq` + F1, mix gain -4.5 dB |
| `04-A-recorded.m4a` | c10 | A | -23.2 | -5.9 | -50.0 | -21.9 | -29.0 | sum of the tracks, no gain |
| `04-B-loudness.m4a` | c10 | B | -18.3 | -1.0 | -45.1 | -17.0 | -24.1 | `Loudness`, 1 gain +4.92 dB |
| `04-C-sources.m4a` | c10 | C | -22.0 | -1.0 | -23.3 | -23.1 | -23.1 | `S-eq`, mix gain -3.1 dB |
| `04-D-friends.m4a` | c10 | D | -23.0 | -2.0 | -24.4 | -24.2 | -24.2 | `S-eq` + F1, mix gain -4.2 dB |
| `05-A-recorded.m4a` | c12 | A | -47.8 | -31.1 | -47.7 | silent | silent | sum of the tracks, no gain |
| `05-B-loudness.m4a` | c12 | B | -17.7 | -1.1 | -17.7 | silent | silent | `Loudness`, 1 gain +30.00 dB |
| `05-C-sources.m4a` | c12 | C | -18.0 | -1.4 | -18.0 | silent | silent | `S-eq`, mix gain +2.0 dB |

The order: example 01 shows the difference best. It has the largest spread of real voices (9.5 LU over 5 utterances), so `C` against `D` is clear, and the game moves by 28 LU. Example 02 has the second largest spread (6.8 LU). Example 03 has the quietest game (-58 LUFS, at its cap). In example 04 the friends are 7 LU over the microphone, and 2 utterances are 5 LU apart. Example 05 has only game sound.

The number checks (`make_examples.py`, all 20 files pass):

1. No clipping: the decoded sample peak is -1.0 dBFS or lower in each file.
2. The length: each file has the length of its clip (difference 0.000 s, limit 0.1 s).
3. The loudness: each file is within 0.02 LU of the result before the encode (limit 1 LU).
4. The values of C.3: section 6 (the files are the runs `S-eq`, `S-eq` + F1 and `S-voice` of those clips).

A limit of the examples for the ear: `C` and `D` are 1.6 to 4.7 LU quieter than `B` in examples 01 to 04 (step 7 of rule S). A louder file often sounds better. Thus the owner must compare at the same volume or keep this in mind.

## 8. The place in fn8 (Part E)

### 8.1 Measured costs

Run: `part_e.py`. The pinned FFmpeg CLI, 1 thread, below-normal priority, median of 3. The input is the sum of the tracks of `c09`, repeated to 120 s. The times include the read of a WAV file and the write of the `.m4a` file.

| Encode | 30 s | 120 s | Per second of sound |
|---|---|---|---|
| `twoloop`, 256 kbps, stereo (the live mix) | 795 ms | 3070 ms | 26 ms |
| `twoloop`, 128 kbps, stereo | 504 ms | 2056 ms | 17 ms |
| `fast`, 256 kbps, stereo | 477 ms | 1873 ms | 16 ms |
| `fast`, 96 kbps, stereo, track switches (1 track of the tracks file) | 204 ms | 794 ms | 7 ms |
| `fast`, 64 kbps, mono, track switches (`Mic`) | 116 ms | 445 ms | 4 ms |
| Decode of the 256 kbps file | 32 ms | 129 ms | 1 ms |

These agree with point 7 of the brief (`twoloop` 22 to 35 ms for each second, a debug build). [INFERENCE] The rest of a rule at a save (the meter, the detector, the gains, the limiter) is a few passes over 30 s x 48 kHz x 7 channels = 10 million samples: about 20 to 50 ms in a release build, from the count of samples. Not measured in Rust.

### 8.2 The 3 places

| | 1. At a save, from the ring PCM, 1 encode | 2. While fn8 records, a gain for each source before the mix and the ring | 3. Both: source gains while recording, F1 at a save |
|---|---|---|---|
| Where | `fn8::save::write_clip` (in place of `normalize_audio`): read the PCM of `TrackRing::clip`, run F1 and rule S, encode the new mix with `AacEncoder`, put it in `ClipPackets.audio` before the mux | `fn8_audio::capture::run_audio_worker` / `MultiStreamMixer::push_samples`: a gain for each stream before `add_samples`. The groups (`emit_until_split`) and the ring get the sound after the gain | 2 for rule S, and 1 for F1 |
| Encodes of the saved sound | 1 (the live packets of the mix are not used for the clip) | 1 (the live encode) | 1 (a new encode at the save, because F1 changes `Discord`) |
| Work at a save, 30 s | about 0.1 s today + 0.48 s (`fast`) or 0.80 s (`twoloop`) + about 0.05 s: 0.63 to 0.95 s, against 1 s | none new | as 1 |
| Work at a save, 120 s | 0.1 s + 1.87 s (`fast`) or 3.07 s (`twoloop`) + about 0.2 s: over 1 s | none new | as 1 |
| Work while fn8 records | none new | [INFERENCE] a meter and a gain for each source: about 7 channels x 48 kHz x 20 operations = 7 million operations each second, under 0.1% of 1 core. Not measured | as 2 |
| Memory | none new if the rule reads the 16-bit ring in 2 passes. A copy in `f32` is 40 MB for 30 s and 161 MB for 120 s | none new | as 1 |
| Rule that can run there | S and F1 (whole clip) | Only rules with the past only. F2 is not ready (section 6.4). A rule S with the past only is not measured | S with the past only (not measured), F1 |
| Sound | Gain after the 16-bit ring: no audible loss (4.1). No second encode | Gain before the ring and the encoder: the best place for the sound (4.1, 4.3) | as 2 for S |

Place 3 has the save cost of place 1 and the open rule of place 2. Thus it has no advantage, unless F1 runs only in the editor.

### 8.3 What must change with it

1. The size budget (`fn8_types::budget::video_bitrate`): no change. The clip keeps 1 sound track at the same bitrate.
2. `Loudness`: rule S includes a mix gain (step 6) and the limiter (step 7). Thus the rule replaces the 1 gain and the second encode of `normalize_audio`. Keep 1 setting, off by default.
3. The gain in the tracks file and rule 5 of spec section 13.4: today 1 number (`fn8_gain_db`). The rule needs 1 gain for each track, the curve of F1 for `Discord` and `Mic` (2 points for each pause, under 100 points in 30 s), and the mix gain. Rule 5 becomes: the sum of the tracks with their gains and curves, then the mix gain and the limiter, gives the mix of the clip. The limiter makes this true within the limiter work, not exactly.
4. The tracks that the editor shows: keep the tracks as recorded and apply the stored gains in the player and the export. Then the user can return to the sound as recorded. The lane volume (-24..+12 dB) cannot hold a gain of +30 dB, so the stored gain must be a separate value under the lane volume.
5. The automatic saves of Highlights: each save then encodes 30 s of sound again (0.48 to 0.80 s of 1 core) while the game runs. That is a cost while the owner plays, and the FPS cost is the main goal. Measure it with the FPS test of fn8 before the rule is on for automatic saves.
6. The export: `mix_tracks` must apply the stored gains and curves before the lane volumes. The limiter of the export (-1 dBFS) is the same as step 7.

### 8.4 Advice

Do not ship a rule now. If the owner likes `C` or `D` by ear, build place 1 as an opt-in setting in place of `Loudness`: F1 and rule S at a save, from the PCM of the ring, with 1 encode (`fast`: 0.48 s for 30 s). Before that, fix the 2 known misses: a peak limit for each source before the mix (so that step 7 does not lower the whole clip), and a test that keeps a short non-voice sound out of F1. Keep F2 and any rule with the past only out of fn8.

Not measured: the save time in a release build of fn8 with a game running, the FPS cost of the extra encode for Highlights, a rule S with the past only, and each claim about the sound that only an ear can decide.

## 9. What is not measured

1. The sound by ear. No person heard the examples. Each claim about an audible fault uses a number as a proxy (section 4: waveform SNR. Section 6: the detector of F1).
2. A rule with 1 gain for each friend (C.2.3): the data cannot tell friends apart (section 3.4).
3. Music: the `Music` track has no sound in any clip.
4. A PC with no mixer program, where the game can be louder than the friends.
5. Clips longer than 30 s, and clips with 3 or more friends who talk.
6. The rule in Rust: the save time, the memory and the CPU work in fn8 are estimates from the CLI and the count of samples.
7. The FPS cost of an extra encode at each automatic save of Highlights.
8. The fixes of section 8.4 (a peak limit for each source, a test for short non-voice sounds): not run, because the rules were fixed before the run.

## 10. Questions for the owner

1. Which file sounds best in example 01: `C` (all sources the same), `C2` (the voices 6 over the game) or `B` (today)? Advice: `C`, the variant of the fixed choice, unless the friends are harder to hear in `C` than in `C2`. The numbers are only 1 failure apart. Example: `01-C-sources.m4a` against `01-C2-sources-voices.m4a`.
2. Does `D` (each voice the same) sound worse than `C` anywhere, for example a word that jumps or noise in a pause? Advice: if not, keep F1. Example: `01-D-friends.m4a` against `01-C-sources.m4a`, and `02-D-friends.m4a` against `02-C-sources.m4a`.
3. Is the game too loud in `05-C-sources.m4a` (the game raised by 29.7 dB), or does the end of a sound that fades out sound grainy? Advice: if it sounds good, keep the cap of +30 dB. Example: `05-C-sources.m4a` against `05-B-loudness.m4a`.

## 11. Review by the integrator (2026-12-09)

The integrator checked the work with its own tools (private, outside git). Each number in this section is from a run of the integrator. A waveform SNR is a proxy, as in section 4.

1. What holds.
   1. The data. The levels of section 3.2 agree with the levels that the integrator measured before the package (the brief, point 1 of "What is known").
   2. The examples. For each of the 20 files, FFmpeg `ebur128` gives the loudness and the peak of the index, and the length is the length of the tracks of the clip. A least-squares fit of each decoded file to the decoded tracks of its clip gives the gain of each source in the file. Each gain is the gain of the rule within 0.1 dB. Example `01-C`: the game +28.40 dB, the friends +4.02 dB, the microphone +8.99 dB. The rule gives +30.0, +5.6 and +10.6 dB with a mix gain of -1.6 dB.
   3. Rule F1 in the files. The same fit in windows of 1 s shows 1 gain for each utterance, and no change inside an utterance. In `01-D` the 5 utterances of the friends get +1.3 to +12.6 dB, and they then play within 0.2 LU of each other.
   4. The limiter. The port of the delegate does the same steps as `fn8_export::audio::limit`: the need of each frame, the lowest need in the window, the mean over the same window, the release, the clamp.
   5. Section 4.1 follows from the step of 16 bits: an error of -101.1 dBFS RMS, and -71.1 dBFS after +30 dB.
   6. Section 4.2, again with other sound. A game-like sound made by other code: 6.3 dB with the gain after the encoder, and 6.3 dB with the gain first. The game track of `c12`: 17.7 dB and 18.7 dB. So the gain after the encoder of a track costs 1 dB or less.
   7. The clip folder of the owner did not change: the same 33 files, sizes and times before and after the run. The branch holds only this document, and the document names no game, no clip time and no person.
   8. The order of the work, by the times of the files. The file of the rules changed last at 12:19 UTC. The first run of a rule on a clip (`c09`) ended at 12:20 UTC. The full run ended at 12:34 UTC. The examples were made from 12:39 UTC. So no rule changed after a run. The times in the notes of the delegate are not clock times: they span 2 hours, and the run took 34 minutes. For the limits there is only the note of the delegate, because the file that counts them changed last at 12:34 UTC. No limit makes a rule pass.

2. What the review corrects.
   1. **The microphone plays 3 LU louder than the tables say.** The microphone track has 1 channel, and the rule measures the track alone. In the mix the track plays on both channels, and BS.1770-4 then reads 3.0 LU more. So rule S put the microphone 3 LU over its target. In `01-C` the friends play at -21.7 LUFS and the microphone at -18.6 LUFS (the table of section 7 says -21.6). Add 3.0 LU to each level of `Mic` in sections 3.2, 6.2 and 7, and in the brief. In the recording of `c09` the owner is 2 LU under the friends, not 5.
   2. The rules again, with the microphone measured as it plays (3 changed lines in a copy of the rule file). These numbers are not clean, because the rule changed after its first run. `S-eq` passes limit 5 in 14 of 14 clips: in `c03` the limiter changes 0% of the samples (1.77% before). Its results are -24 to -18 LUFS. `S-voice` fails limit 5 in `c03` (2.0%). `S-eq` + F1 keeps 3 failures of limit 2: `c03` Discord (15.8 to 8.6 LU), and the spread over all clips (Discord 8.5 LU, Mic 4.6 LU).
   3. **Section 4.4 names the wrong cause.** The loss is real on real sound. The sum of the tracks of `c09` with the gain of `Loudness` (+9.3 dB), at 256 kbps: 1 encode with `twoloop` gives 45.8 dB. The second encode with `fast` leaves 35.2 dB, with 17 dB in band 9 and 7 dB in band 10. But 1 encode with `fast` of the same sound, with the gain first, gives 34.5 dB. And with intensity stereo off (`aac_is` 0) the second encode leaves 43.7 dB. So the cause is the intensity stereo of the coder `fast` on a loud mix, not the second generation. On the sound made by code of the integrator, the second encode costs 0.5 dB.
   4. So the advice of section 8.4 needs 1 more condition: the 1 encode at a save must not use `fast` with its default switches. 3 sounds at 256 kbps: the recording of `c09` with the gain of `Loudness`, and 2 decoded files of a rule. `fast`: 34.5, 26.0 and 26.4 dB, with 8 to 16 dB in bands 9 and 10. `fast` with intensity stereo off: 48.0, 34.5 and 34.5 dB, with 24 to 38 dB in bands 9 and 10. `twoloop`: 46.3, 29.8 and 34.3 dB. The time of 1 FFmpeg run for 29 s of sound: 341 to 354 ms for `fast` with intensity stereo off, and 507 to 804 ms for `twoloop`. The same switch is a candidate for the second encode of `Loudness` (`AacEncoder::new_fast`). Nobody heard the difference.

3. The listening set for the owner (private). The integrator made it with the tools of the delegate and 2 changes.
   1. Each source is measured as it plays (point 2.1).
   2. The files of one example have the same loudness, so that only the balance differs: a plain gain for each file, and no limiter for it. In the first examples `C`, `C2` and `D` were up to 2 LU apart and 1.6 to 4.7 LU under `B`, and a louder file often sounds better.
   3. 16 files: 4 examples, each with the recording, `S-eq`, `S-voice` and `S-eq` + F1. The checks of point 1.2 ran on each file. Each source plays within 0.35 LU of the level in the index. The files of an example are within 0.1 LU of each other. No file clips.
   4. The owner gets 3 questions, each with its own clip. The game against the voices: `c10` as recorded, with `S-eq` and with `S-voice`. Each friend equally loud: `c09` with `S-eq`, with and without F1. The game alone with +30 dB: `c12`, the file `05-C` of the delegate.

4. Decisions of the integrator.
   1. No rule goes into fn8 before the owner answers by ear.
   2. If the owner wants a rule, a next package measures 4 points before a build.
      1. The level of the result. With the microphone measured as it plays, step 7 of rule S leaves the result 2 to 8 LU under -16 LUFS.
      2. A peak limit for each source.
      3. A test that keeps a short sound that is not a voice out of F1.
      4. The switches of the encoder at a save (point 2.4).
   3. The place stays as section 8.4 advises: at a save, from the sound of the track ring, with 1 encode. Not measured: the save time in fn8, and the cost of the encode at the automatic saves of Highlights.
   4. From now on, a level of a source is its level as the source plays in the mix, on 2 channels.

## 12. The build: `Balance` (2026-12-09)

The owner heard 6 files of the listening set and answered. Then 2 packages built the rule for the sources: WP-A8 (the engine) and WP-U13 (the switch in Settings). Each number in this section is from a run of the integrator, if the text does not say other. A waveform SNR is a proxy, as in section 4.

1. The answers of the owner.
   1. The game against the voices: "Files 2 and 3 are both good. I hear no clear difference." File 2 had `S-eq`, and file 3 had `S-voice`. The owner did not choose file 1, the recording.
   2. Each friend equally loud: "I hear no difference." So rule F1 is not built.
   3. The game alone with +30 dB: "Good."
   4. Then: "Build the rule for the sources (my advice). Agents build it into fn8. I get a test package and test 1 session." The switch has the name `Balance`.

2. Decisions of the integrator before the build.
   1. The product rule is `S-eq` with each source measured as it plays (point 2.1 of section 11): the rule of the files that the owner heard. No number changed. Point 4.2 of section 11 asked for 4 measurements before a build. They did not run, because the owner heard this rule and chose it. They stay open for a later change of the rule.
   2. A fact about step 7 of rule S, from the reference on the 14 clips. The loop ends only when the limiter changes no sample at all: after 1 to 8 steps of 1 dB. One peak over the ceiling counts as about 0.9 s of changed samples, because the release ends slowly and the test counts each change over 1e-7. That is more than 1% of a clip of 30 s. So the rule changes a clip by plain gains only, and the results are at -24 to -18 LUFS, with peaks at -2.0 to -1.1 dBFS.
   3. The place is the save of a clip (`fn8::save::write_clip`), before the size check. The key press and the automatic save of Highlights both pass there. The rule reads the 16-bit sound of the track ring, and fn8 encodes the new mix 1 time with the coder `fast` and intensity stereo off (point 2.4 of section 11).
   4. `audio.balance` is off by default. While it is on, `audio.normalize` has no effect (`AudioConfig::loudness_step`).
   5. The tracks file keeps each track as recorded. Its metadata holds the gain of the mix (`fn8_gain_db`) and the gain of each track (`fn8_gain_db_game`, `_discord`, `_music`, `_mic`). The export and the app apply both to a track. So the editor shows and plays the balanced levels, as the clip plays. A file with no track key reads as before.

3. What the review checked.
   1. The rule against the reference on the 14 clips of the owner: 14 of 14 pass. The steps are equal (1 to 8), and each source has the same answer of the test for real sound. The largest differences: a gain 2.2e-13 dB, the mix gain 3.7e-7 dB, the loudness of the result 3.6e-7 LU, the last share of the limiter 0.
   2. The 6 test clips made by code. The reference of the integrator gives the constants of the test (the largest difference is 0.00004 dB, the rounding of the constants).
   3. A null test with the sound that the owner heard. For the 4 clips of the listening set, the mix of the Rust rule is the `S-eq` listening file times 1 gain: -0.01 dB for 3 clips, and -1.02 dB for `c09`, whose file was made 1 LU quieter (point 3.2 of section 11). The rest after the fit is 35 to 43 dB under the mix. That rest is the AAC coding of the listening file. So fn8 makes the sound that the owner heard.
   4. The limiter moved to `fn8-media` and became 1 streaming pass. The test keeps a copy of the code of before the move, and the integrator compared that copy with the old code (equal text). On 3 hash sounds, 8 shapes and 300 sounds from a fixed seed the output is equal bit for bit, and the count of the changed values is the count on a limited copy.
   5. The save (tests of the package, run again). The sound of a clip with `Balance` is the sum of the tracks with the gains of the report: a waveform SNR of 48.8 dB against the sum of the test, and 27.6 dB at most with 1 gain wrong by 1 dB (numbers of the delegate, the limit is 38 dB). A click is at its time within 1 ms. The tracks decode to the same samples as with `Balance` off. With both switches off the clip has the live packets, byte for byte.
   6. The cost, in a release build, while a game ran on the same PC (so the numbers are high and noisy). The save of a clip of 30 s with 4 tracks and 256 kbps sound, the median of 5: 27 ms with no sound step, 557 ms with `Loudness`, 619 ms with `Balance`. A clip of 60 s: 1009 ms and 1205 ms. A clip of 120 s: 3292 ms and 2746 ms. The rule alone takes 135 ms for 30 s. Section 8.1 guessed 20 to 50 ms.
   7. The switch. The check of the row passes. 6 wrong versions of the row give 9 failures of that check.

4. What the review changed.
   1. A save with `Balance` gave no clip when the rule failed. Now the clip keeps its live sound, and the save line says `balance failed`.
   2. The rule placed each block of the track ring at its own nearest frame. 2 blocks whose times differ by a part of a frame could leave a hole of 1 frame. A block that starts less than 1 frame from the end of the block before it now follows that block with no gap. [INFERENCE, from the code of the mixer] The blocks of 1 recording have times on 1 frame grid, so the hole needed a new start of the sound capture inside the clip.
   3. 3 doc comments said that the app gives a track the loudness gain of the mix. It gives the total gain of the track.

5. Where the product rule differs from the reference.
   1. The limiter of fn8 computes in 32-bit floats. After a limited peak its gain stops about 0.001 dB under 1 and stays there. So each later sample over about -61 dBFS counts as changed, and 1 limited peak before the last 1% of a clip gives a step. The reference computes in 64-bit floats, and there 1 peak counts as about 0.9 s. For a clip of 30 s both give the same steps (14 of 14 clips, 6 of 6 test clips). [INFERENCE, not run] For a clip of 120 s the reference accepts 1 limited peak (0.9 s is 0.75% of it), and fn8 takes 1 more step of 1 dB.
   2. A track that starts late. fn8 places it at its time. The reference starts each decoded track at 0. No clip of the owner has such a track.
   3. The gap fill of the speech test is 12 frames (0.24 s), as the reference code rounds it.

6. Not verified.
   1. Nobody heard a clip that fn8 made with the rule. The owner decides in a test session.
   2. The FPS cost of a save with the rule while a game runs: about 0.1 s of rule and 0.4 s of encode on 1 core for a clip of 30 s. The automatic saves of Highlights have the same cost.
   3. The recorder with the rule on a real game.
   4. A save of a clip of 60 s or more takes more than 1 s with the rule.
   5. The 4 points of section 11, point 4.2: the level of the result, a peak limit for each source, the encoder switches by ear, and the test of F1.
