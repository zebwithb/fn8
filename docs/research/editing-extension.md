# Editing after the clip: review, reel, hand-off, montage

Date: 2026-12-20. Research only. No code changed, no design decided.

Question: Highlights saves many clips with no work of the user, and their quality as gameplay is uneven. Which editing workflows fit this pile (a review, a reel of several clips, a montage with music, a short, a hand-off to CapCut or another editor), and how can the editing part be optional?

Method: 8 research agents read public sources and the code (7 on Claude Opus 5.5, 1 independent pass on Claude Fable 5.2). One agent measured 25 public videos on the CPU and read the captions of 7 tutorials. The integrator checked the main claims of each report against its sources and counted the library index of the test PC (counts only). Section 11 lists the checks and the limits. The 8 reports and the notes of the checks are work files and are not in the repository.

## 1. Result

The first problem is the pile, not the missing editor. On the test PC, Highlights put 357 clips in its list in 10.5 days, and the owner kept 5. Users of other recorders describe the same pile, and the three largest products answered it in November 2026 with the play session as the unit, not with a montage tool.

The reports agree on an order of work. A session view that shows the best clips first and lets the user keep or drop each clip with one key comes first, because each later step needs picked clips. A plain reel (several clips of one session in one file that fits Discord, hard cuts, no music) is the cheapest test of the wish for several clips in one video, and it needs no new dependency. A hand-off folder gives the look of a styled montage to an external editor. A styled montage inside fn8, with beat sync and speed ramps, is the most work, has the weakest evidence of use and needs GPU measurements that this research did not run.

A separate download for the editing part saves almost nothing, because the bundled FFmpeg already holds each filter that a reel needs. The useful meaning of "optional" is a switch in Settings, with content (a beat model, music, templates) that downloads on first use.

## 2. The pile

The library index of the test PC shows how Highlights output looks after 10.5 days of play. Three clips in four have the same label, so the label does not sort the pile, and the user left almost no sign of which clips are good.

| Fact | Value |
|---|---|
| Clips in the list `Highlights` | 357 (6.86 GB of the 10 GB cap) |
| Label `2 KILLS` | 266 (75%) |
| Labels `3 KILLS`, `4 KILLS`, `5 KILLS`, `6 KILLS` | 63, 23, 4, 1 |
| Labels `ACE`, `CLUTCH`, `DEATH` | 0 |
| Clips kept, favorites, presses of the mark key | 5, 0, 0 |
| Clips that expired | 42 |
| Play sessions (a gap of 30 minutes ends a session) | 33, with 9 clips in the median and 44 in the largest |

A clip was opened, copied or renamed more often when it had more kills: 12% of the `2 KILLS` clips, 17% of `3 KILLS`, 30% of `4 KILLS`. The time between the kills showed no effect (14% to 16% in each band). The mark behind these shares is also set by a rename or a job, so they are a proxy for interest and not a measure of it.

## 3. What players do with clips

Most clips go to friends, and most clips go nowhere. Medal's head of revenue said in 2025 that "the majority of our users share within their circle of friends off platform - in places like group chats, discord etc." and that Medal builds "a platform to save memories", not one "to make you famous". Medal's own pages give 210 million clips shared to other platforms in 12 months; set against its count of clips made, that is at most about one clip in six (two periods and two pages, so a proxy). No survey splits clip users by purpose. The table is the estimate of the independent pass from vendor statements, product decisions and forum voices.

| Use | How common | Basis |
|---|---|---|
| Send one good clip to friends now | Most common | Vendor statement, vendor numbers, user voices |
| Keep the memory of a night with friends | Common | The products of Discord and Medal |
| Review the own play | Minority | One voice, one coaching guide, the replay tool of the game |
| One short each week for a small channel | Minority | Threads of streamers |
| A montage a few times each year | Rare | Allstar permits 1 to 5 montages a month by plan; forum reactions |

The complaint that repeats is the review of automatic clips. One Medal user writes: "I save about 50 clips after I'm done gaming and I have to sift through them all." Another stopped with "40gb of useless clips". Users also leave a recorder for ads, memory use and lost frames. No source showed users who left because of an editor, which supports an editing part that costs nothing while it is off.

## 4. What other products do after the clip

Five patterns exist, and only the last two start from automatic clips. The first report of this research said that no local product makes an automatic reel. A second pass refuted that: Insights Capture, Clipper and Outplayed do.

| Pattern | Examples | What the user does |
|---|---|---|
| Pick and join | SteelSeries Moments (up to 50 clips, fades), Medal, StreamLadder | Ticks clips, presses one button |
| Project timeline | Outplayed editor, Medal editor | Builds a small project with layers |
| Cloud automatic edit | Allstar, Eklipse, OpusClip | Nothing; paid, with a watermark or a monthly limit |
| Session card | Medal (2026-11-15), Discord Auto Clips (2026-11-23) | Opens one card with the clips of one session |
| Local event reel | Insights Capture, Outplayed `Supercut`, Clipper `Auto edit` | Presses one button; the recorder cuts around the events it knows |

Discord Auto Clips is the new neighbor. It records on the PC, saves a clip when a small model hears laughter or a shout in the voice channel, keeps "a maximum of three highlights per gaming session", and shares nothing without a choice. The founders of Powder built it. Its game events cover Counter-Strike 2, Dota 2, League of Legends and Rocket League. In Valorant and Overwatch 2 it has only the voices, so the kill detection of fn8, its separate sound tracks and its control of size stay an advantage there.

Clipper is the closest product to fn8. Its own pages list a replay buffer, clips on laughter in voice chat, a session highlight, separate tracks, a send to Discord inside the size limit, and an edit that puts kills on the beat of a music file, on the PC, in a paid plan with an account. These are vendor claims; no user voice was found.

The products that closed all carried cloud cost. Powder ended in 2026 ("we can no longer sustain the app"), and Athenascope and Plays.tv before it. The demand for an automatic reel is real and small: the request on Medal's board has 71 votes after 5 years. The complaints about automatic montages are about the choice of clips. One user got "a 0 kills highlight" from Allstar. Outplayed can delete a clip that a project uses, so a reel in fn8 must protect its clips from the expiry of the list.

## 5. Finding the good clips

fn8 already stores a free score, and its best new signal is the voices. The kill count and the mark times are in the index. The detector throws away the rest: its confidence numbers go to the log only, it reads no headshot or weapon icon, and the index knows no round, match or session. Reading round state from the picture was measured as unreliable in the detector research.

| Signal | Cost | State |
|---|---|---|
| Kill count, presses of the mark key | None | Stored today |
| Session (gap between clips) | None | Derived from the clip times |
| Confidence of the detector | One schema step | Seen, not stored |
| Level of the microphone and Discord tracks after each kill, against the median of the clip | Sound decode on the CPU after the match | Not built; nobody measured it on real clips |
| Laughter and shout tagger (YAMNet, 3.7 million weights) | A small model on the CPU | License file not read in full |
| Words near the kill | The speech model that fn8 ships | Costly for each clip; for top clips only |
| Headshots, round state, camera motion, a vision model | A new detector for each game, or GPU time | Not worth the cost now |

The voices are the signal that others bet on. Discord's recorder rests on laughter and shouts, and Eklipse says it scores a voice peak together with game sound. fn8 keeps the microphone and the Discord voices apart from the game sound, so it can measure the reaction after the save with no cost in the match. The trap is a player who talks through the whole match, which is why the measure compares the seconds after a kill with the same clip. A learned model of the user's taste has nothing to learn from yet (5 kept clips).

The review itself must make the labels. The proposed flow is a queue for each session, sorted by the score. One key plays only the seconds around each kill, one key keeps the clip, one key drops it. Watching 357 clips whole takes about 2.9 hours of playback; the windows around the kills cut that to about a third (an estimate from the stored clip lengths, not a measured user time). The weights of each proposed score are invented, and only real picks can prove them.

## 6. A reel

A reel is the smallest form of several clips in one video: the picked clips of one session, each cut around its marks, joined with hard cuts in time order, exported as one file inside the Discord limit. It is what Outplayed calls `Supercut`, made from data that fn8 already stores.

The export assumes one source file in 6 places (`ExportJob::source`, `probe::Source`, `timeline::Span`, the decoder of `reencode.rs`, the sound in `run.rs` and `audio.rs`, `plan_source`). Its core already picks each output frame by source time, so clips with different sizes and frame rates cost almost nothing extra. A reel changes 7 of the 16 modules of `fn8-export`, adds one type (`Sequence`) to `fn8-types`, one schema step to the library, a playlist to the player and one screen. It needs no new dependency: `xfade`, `concat`, `acrossfade`, `sidechaincompress`, `loudnorm` and `lut3d` are in the bundled LGPL FFmpeg. The same `Sequence` type can later carry templates, beat sync and the hand-off of section 9. The design spec says today that fn8 edits one clip (section 13.5 of `design/v2/spec.md`), so a reel is a change of the spec.

The size limit sets the length. The table uses the AV1 floor of 0.035 bits per pixel from the budget research and the default sound of 256 kbit/s.

| Limit | 1080p60 | 720p60 |
|---|---|---|
| 20 MB | about 34 s | about 73 s |
| 50 MB | about 86 s | about 182 s |

A reel of 20 MB at 1080p60 thus holds 3 or 4 moments. Three things are open. The seconds to keep before and after a kill could not be measured on public reels (the kill feed is unreadable at the size that was downloaded), so the first rule (3 s before the first kill, 1.5 s after the last) is a working value. The speed of an export with several clips is an inference from the single-clip numbers. And a fade between clips has no GPU filter for CUDA or D3D11 frames in this FFmpeg build, so it must use the path that the text overlay uses (download, blend on the CPU, upload); new GPU code carries the risk of the driver reset of 2026-12-06. `Smooth` must run for each clip before the join, because a blend across a hard cut makes a ghost frame.

Music decides if a public video stays online. YouTube blocks a Short of more than 1 minute with any active copyright claim. The music track that fn8 records from the player of the user is a commercial recording, so it must be off by default in each export for a public platform. fn8 cannot ship tracks of NCS or StreamBeats (both forbid redistribution); it can ship CC0 or CC BY tracks with a credit, or read a file that the user picks. Riot and Blizzard permit videos of the own play; a template must hold no game logo or official art.

## 7. A styled montage

A styled montage is a different product from a reel, and its craft is not the cut. The measured edits are short and fast, and the tutorials of their editors say that the kill sits on the beat, placed by a change of speed inside the clip.

| Measure | Value | Basis |
|---|---|---|
| Length | 18 to 112 s (6 of 7 edits) | 7 public edits of Valorant and Overwatch |
| Shot length | about 2 beats in 4 edits, 3 to 5 beats in 2 | Hand counts, one window of 20 s each |
| Cuts on the beat | No better than chance in 5 of 6 | Weak: the cut detector fails on flashes and blur |
| Slowest speed at the kill | 5 to 10%, eased, never a frozen frame | Captions of 4 tutorials |
| Source frame rate of the tutorials | 500 to 600 FPS | One tutorial |

Three facts follow for fn8. A program that only cuts on beats copies the wrong thing. A slow part below about 25% needs frames that fn8 does not record, so it needs the `Smooth` path and GPU time. And the mark of Highlights is the time when the line of the kill feed appears, a few frames after the shot (one tutorial syncs to the muzzle flash for this reason), so a sync engine needs an offset for each game, which nobody measured.

Two beat finders fit the license of fn8: `stratum-dsp` (MIT OR Apache-2.0, no model) and `beat-this` (MIT, a model of 10 MB). aubio (GPL-3), Essentia (AGPL-3) and the models of madmom (non-commercial) do not fit. CapCut on the desktop has `Auto Cut` with `Beat Sync`; it finds beats and knows nothing about kills.

The evidence that viewers want template edits is thin in both directions. Two Reddit threads prefer plain play to effects, and other voices defend the styled edit as its own genre. The masks, grades, title animation and extra footage in the measured edits are the taste of one editor. These belong in an external editor.

## 8. A short

The common vertical short needs a camera, which fn8 does not record. In a sample of 9 gaming shorts, 8 put a facecam above the gameplay, 6 showed a hook text or a caption in the first 1.5 s at the line between the two parts, and the length was 17 to 40 s. The sample is mostly streamer channels. The short that fn8 can make is the one in nine: a full-height center crop with a label at the top and captions with speakers. fn8 has the 9:16 crop, text and subtitles for one clip today, so this is a preset and not an engine. A layout with a scaled-up kill feed is possible only in fn8, and it appeared in none of the 9.

## 9. Hand-off to an external editor

A rough cut in open formats reaches every large editor except CapCut. CapCut imports no timeline format, its project folder has no documentation, CapCut 10 rejects project files that a tool wrote, and its terms forbid reverse engineering.

| Editor | Imports | Notes |
|---|---|---|
| DaVinci Resolve (free) | OTIO, FCP7 XML, FCPXML | Reads H.264, AV1 and AAC on Windows. Scripting moved to the paid edition in 21.1 |
| Premiere Pro | FCP7 XML | Reads no AV1: such clips need a new H.264 encode |
| Kdenlive | OTIO, with markers | |
| CapCut | No timeline format | A folder of clips works; a written project breaks with each version |

The advised hand-off is a folder: numbered copies of the clips with no new encode, one sound file for each track (editors split a file with several sound streams badly), the timeline as OTIO and as FCP7 XML, and the marks as a list. fn8 writes both formats itself from the `Sequence` type, because the Rust crate for OTIO is a placeholder from 2020. fn8 clips have a constant frame rate (the tick number is the timestamp, `crates/fn8-encode/src/pipeline.rs`), so they do not drift in an editor as screen recordings with a variable rate do. How Resolve shows a speed change, a crop or a text after the import is not tested; that needs a person with an installed editor, and the test PC has none of these editors.

## 10. What "optional" can mean

The engine is not what makes fn8 large. Package 0.1.536 is 242 MB, and the FFmpeg libraries are 167 MB of it. The code of a reel is a few MB at most (an inference).

| Way | The base saves | Cost |
|---|---|---|
| A switch in Settings, engine in the app | Nothing to notice | None; code that does not run costs no time |
| Content on first use (beat model, music, templates, color tables) | All content bytes | The pattern of the speech model: a download with a SHA-256 that the app knows |
| A second package, or an engine that downloads | A few MB | Two release and update paths |
| A plugin interface for code of others | Nothing | A public interface to keep stable, and code of others with the rights of the user |
| A hand-off as the extension | Everything after the export | The user needs an editor |

## 11. Directions

Four directions follow from the evidence, in the order in which each one makes the next one useful. None is decided.

A session review comes first: the list `Highlights` grouped by session, sorted by a score, with keys to play the kill windows, keep and drop. It changes the library (sessions, a score, one schema step), the player (a jump between marks) and one screen, with no new dependency. It is also the test bed for the voice signal, which needs one measurement on real sound tracks. It fails if, after 5 sessions, the clips that the user keeps are mostly outside the top of the order.

A reel is second: the picked clips of a session in one file for Discord, as section 6 describes. It fails if the user makes fewer than one reel each week after 3 weeks.

A hand-off folder is third, and it shares the `Sequence` type with the reel. It is useful only to a user with an editor on the PC.

A styled montage in fn8 is last. It needs a beat finder, speed ramps with `Smooth`, the offset of the kill mark for each game, music with a clear license, demo videos for the owner to judge, and measurements on the GPU. A short preset for one clip is a small side step that does not depend on the others.

Three things look like traps: a timeline editor for several clips inside fn8, output that nobody picked (a montage after each session, a post to a channel through a webhook, which also ends "fn8 never uploads"), and a heavy model that rates plays.

## 12. Checks and limits

The integrator checked these claims against their sources: the session card and match recaps in Medal's changelog; the Outplayed delete fault and `Supercut`; the pages of Insights Capture and Clipper; the farewell note of Powder; the Medal request with 71 votes; the Discord blog and FAQ for Auto Clips; the YouTube rule for Shorts; the terms of NCS and StreamBeats; the filter list of the bundled FFmpeg and the package sizes; the two code locations of the export and the spec line; the licenses of both beat finders on crates.io; the OTIO placeholder crate; the constant frame rate in the encoder code; the counts of the library index; the arithmetic of each table; the frame sheet of the 9 shorts and 5 tutorial quotes in the caption files.

The first report covered 6 of 14 named products, and its first answer was wrong; a second agent closed that gap. The first craft report measured no video; a second agent measured 25. One claim was too strong and is weakened here ("players prefer clean reels" rests on single threads).

Not verified or not measured: how often each use of clips occurs; use numbers of any session card, reel or montage; the voice signal on real clips; the seconds around a kill in good reels; the speed of an export with several clips and the CPU cost of a fade or a color table; the accuracy of the beat finders on montage music; the delay of the kill feed after the shot; the import of speed, crop and text in each editor; which CapCut functions are free; the prices of Allstar from its own page; the montage function of the NVIDIA app today.

The independent pass has two limits. It ran on a Claude model as the other agents did, because the quota of the planned Gemini model was used. And it saw a short summary of four reports through a notes file, so it is less independent than planned. It marks each place where that matters.

## 13. Sources

Products and use:

- Medal changelog (session card 2026-11-15, recaps 2026-11-27): https://medal.tv/changelog
- Medal, numbers for advertisers: https://medal.tv/grow
- Interview with Medal's head of revenue (2025-07-18): https://martechedge.com/interview/medal-svp-on-gaming-clips-fast-channels--creator-monetization
- Medal request "Automontage highlight reels": https://feedback.medal.tv/1010
- Discord, Introducing Auto Clips (2026-11-23): https://discord.com/blog/introducing-auto-clips
- Discord, Clips and Auto Clips FAQ: https://support.discord.com/hc/en-us/articles/16861982215703-Clips-and-Auto-Clips-FAQ
- Outplayed, Supercut: https://support.outplayed.tv/support/solutions/articles/9000303867-how-to-use-the-supercut-feature
- Outplayed, video editor and automatic storage: https://support.overwolf.com/support/solutions/articles/9000284658-how-to-use-the-outplayed-video-editor
- Insights Capture: https://insights.gg/insights-capture
- Clipper, automatic edit: https://clippergg.com/en/auto-edit/
- SteelSeries Moments, montage: https://steelseries.com/blog/montage-video-editing-of-your-gaming-clips-with-moments
- Allstar, montage limits by plan: https://help.allstar.gg/hc/en-us/articles/12075547684375-How-can-I-make-a-montage-in-Allstar
- Powder, farewell note: https://docs.google.com/document/d/1p8TjN7bCRdOnhrD5DjG02pmoGi4ylsGKmdCS-YV4jrg
- The pile of automatic clips, user voices: https://www.reddit.com/r/MedalTV/comments/k0d8rc/how_to_turn_off_auto_clipping_on_medal and https://www.reddit.com/r/MedalTV/comments/zg5iaq/medal_keeps_randomly_clipping/
- Montage style, user voices: https://www.reddit.com/r/VALORANT/comments/17j03xe/cjaiye_and_other_valorant_montage_edits_are_kinda and https://www.reddit.com/r/VALORANT/comments/rsv2gj/never_understood_people_hyping_up_overly_edited

Ranking:

- Eklipse, how it picks moments: https://eklipse.gg/help/how-gameplay-intelligence-picks-moments/
- YAMNet: https://github.com/tensorflow/models/tree/master/research/audioset/yamnet
- Audio and transcript fusion for highlights (SoccerNet): https://www.scitepress.org/Papers/2026/145852/145852.pdf

Music, platforms, publishers:

- YouTube Help, Shorts of up to 3 minutes and claims: https://support.google.com/youtube/answer/15424877?hl=en
- NCS terms: https://ncs.io/usage-policy/terms
- StreamBeats license: https://streambeats.com/licensing/
- Riot Games, Legal Jibber Jabber: https://www.riotgames.com/en/legal
- Blizzard video policy: https://www.blizzard.com/en-us/legal/2068564f-f427-4c1c-8664-c107c90b34d5/blizzard-video-policy

Hand-off:

- CapCut and timeline formats: https://timelinehop.com/capcut-export-xml/
- CapCut project files by version: https://github.com/renezander030/capcut-cli/blob/master/docs/version-support.md
- CapCut terms of service: https://www.capcut.com/clause/terms-of-service?country=US&lang=en
- DaVinci Resolve 21.1, scripting: https://agentcut.dev/blog/resolve-free-21-1-python-scripts-missing/index.md
- DaVinci Resolve 21, codec list: https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_21_Supported_Codec_List.pdf
- Kdenlive, OTIO import: https://docs.kdenlive.org/en/user_interface/menu/file_menu.html
- OTIO crate (placeholder): https://crates.io/crates/opentimelineio

Engine:

- FFmpeg filters: https://ffmpeg.org/ffmpeg-filters.html
- `stratum-dsp`: https://crates.io/crates/stratum-dsp
- `beat-this`: https://crates.io/crates/beat-this

Measured videos and tutorials (a plain reel, a styled montage, two shorts, two tutorials; the full list of 25 is in the work files):

- https://www.youtube.com/watch?v=-UrGkvRLYHg
- https://www.youtube.com/watch?v=FEKdk-cPVmg
- https://www.youtube.com/watch?v=rAhk38Ztl2A
- https://www.youtube.com/watch?v=yeTCasWvQqc
- https://www.youtube.com/watch?v=LeCaEezFPeg
- https://www.youtube.com/watch?v=_Ue4tvstuik
