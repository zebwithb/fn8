# Auto-clipping: how other recorders do it, and what fn8 can do better

Date: 2026-12-07. Research only. No code changed.

After this research the owner decided the feature (2026-12-07). The design is `design/v2/spec.md` section 20 (`Highlights`). Section 8 below is the proposal of that time. The design changed 1 point of it: a clip always has the clip length of the settings, and a newer clip replaces an older clip that shows the same kills.

Question: a recorder saves a clip by itself when something good happens in the game. How do other recorders do this, where do they fail, and what can fn8 do better?

Method: 4 research agents (Claude Opus 5.5, low effort) read public sources. The integrator checked 38 claims against their sources (section 9) and ran a first look on test clips (section 6). The 2 games in detail are Valorant and Overwatch 2.

## 1. Result

1. Most recorders do not look at the picture. They get the events from the game or from a client program that runs beside the game.
2. Valorant and Overwatch 2 have no local event source for another program. Only the picture or the sound can give the events.
3. Players complain most about missed clips, clips that cut a multi-kill, a full disk and deleted clips. Valorant players also fear a ban.
4. fn8 can detect the events in its own recording, with no program part in the game and nothing on the screen during the match. Section 8 lists the proposal.

## 2. How recorders get the events

| Way | Products | Weak point |
|---|---|---|
| A. The game tells the recorder | NVIDIA Highlights SDK, Steam `ISteamTimeline`, SteelSeries Moments, Medal web API | Works only in games that add it. NVIDIA: "This is a legacy SDK. Developers may download and continue to use, but it is no longer supported." |
| B. A client program supplies live events | Overwolf GEP (Outplayed, Insights Capture). Medal "listens to the game’s own match data or replay system" | Needs that client. The method is not public. Detection stops without a warning (section 4). |
| C. A program reads the recording | Segra (crops of its own capture, colour and OCR, 4 times per second). Powder (after the session). Xbox Highlight Reels and GamePP (NPU). Eklipse (cloud, streams) | Cost and accuracy are not published. |
| D. A server renders clips from replay files | Allstar | No capture on the PC. Few games. |

Details:

- Steam: a game calls `ISteamTimeline`. "Players can make clips of their own at any point, but this lets the game suggest some options to Steam". Steam writes the markers to disk a few seconds after the game closes (source: Segra's code, Valve does not document the file). So another program cannot use them live.
- SteelSeries Moments: the game sends an HTTP POST to `http://127.0.0.1:<port>/autoclip`.
- Medal: 30 games on 2026-11-12, with Valorant and Overwatch. Valorant events: Kill, 2K, 3K, 4K, Ace, Death, Assist, Knife Kill. "Streamer Mode hides the match information Medal uses to catch events".
- Overwolf GEP: `kill`, `death` and `assist` for Valorant, `elimination`, `death` and `assist` for Overwatch 2, and round and match events for both. The documents do not say how it reads them.
- Segra is open source (GPL-2.0). It reads Valorant and Overwatch from its own capture: "Valorant has no log or API for them". fn8 (MIT OR Apache-2.0) copies no Segra code.
- Local sources with a documented setup exist for other games: Counter-Strike 2 and Dota 2 (Game State Integration), League of Legends (Live Client Data on `127.0.0.1:2999`), Rocket League (Stats API), Minecraft Java (`latest.log`).

## 3. Clip rules of other recorders

- Medal: the game's developer sets the window for each event, for example "15 seconds before and 15 seconds after the event". Medal support: "Auto Clipping length is currently set by the Devs of the game for each event. These cannot be changed anymore."
- Outplayed: a "Before duration" and an "After duration" for each game. Capture modes: Highlights, Full Match, Full Session, Manual.
- No product documents a rule that merges events that are close together.

## 4. What players say

33 posts and comments from 2023 to 2026. The research agent counted the themes. Most posts come from support forums, so complaints are counted too high.

| Theme | Posts | Example |
|---|---|---|
| Missed clips | 11 | "It was random and worked about 10% of the time." |
| Window too short | 3 | Medal support: "the auto clip grabs a short window at the end of the play, so when your kills are spread out across a round, like a slower ace, it only catches the last one or two" |
| Clips that the player did not want | 4 | "Auto Clip is off. But since two days, Medal sets automatic clips in my Overwatch sessions, which is annoying." |
| Full disk, deleted clips | 4 | "It deleted over 100gigs of footage." "by the end of the day I'll end up with over 60GB of deleted clips" |
| CPU load, heavy client | 4 | A user saw the CPU temperature rise from an event parser and turned auto-clipping off. |
| Fear of a ban | 4 | "many players who take valorant seriously actively avoid overwolf/tracker". No post proves a cause. |
| Wishes | 7 | "clips specific highlights (ex. 3k's 4k's Aces) ... half the time im too invested in the moment to remember to use it" |

Players praise markers on a timeline and a short review after the match.

## 5. Signals in Valorant and Overwatch 2

| Signal | Valorant | Overwatch 2 |
|---|---|---|
| Kill picture | Banner at the bottom centre. Weapon skins replace the art. | Red text `<N> KILL` and the target name at the bottom centre. Notices "stay up for about 2.5 s" (Segra). |
| Kill feed | Top right. An entry with the player has "a yellow outline around the player's portrait" (Segra). | Top right. |
| Living players | Header at the top centre, one portrait for each player. | Not checked. |
| Kill sound | At each kill. Weapon skins replace it (66 sets, 425 files in the folder that the wiki links). | A setting. Off by default in the 2022 beta. Today's default: not checked. |
| Announcer | A line when one enemy is left. It also plays for a teammate's kill. | Says the multi-kill. |

## 6. First look on test clips

Data: 3 Valorant clips (6 kills of the player, 1 kill of a teammate) and 1 Overwatch 2 clip. The sample is small. No sound was played. Kill times come from the picture.

- Picture, by eye: the banner shows for 6 of 6 kills, for about 1.5 to 2 s. No detector ran on the picture.
- Kill sound, normalized cross-correlation with the reference files: 4 of 6 kills found, scores 0.17 to 0.54.
- Kill sound, phase-only (whitened) matcher: 5 of 6 found. The miss is under an announcer line.
- A fixed announcer line matches with 0.88 to 0.95. The largest value at any other place is 0.16.
- Trap: the announcer line for one enemy left is at the time of a kill. It also plays for a teammate's kill.
- Some reference files are recordings that contain other sounds.
- Cost of the plain matcher (numpy, 1 thread): 0.2% of one core for each 1 s template at 16 kHz. 425 templates at the same time: about 85%.

Meaning: the picture is the direct signal of the player's own kill. A fixed sound is a cheap second signal and gives the kill number. Sound alone is not reliable.

## 7. Rules of the publishers

- Riot, unapproved use: "In-game apps and overlays that include any real-time data that would improve a player’s performance immediately by altering player behavior".
- Riot takes issue with applications that give a player advantage, for example: "Drawing conclusions for you during gameplay (ie we want to see you play the game first, then analyze and reflect later!)".
- Riot Vanguard: "External tools reading memory will no longer work".
- Blizzard EULA forbids software that "intercepts, collects, reads, or “mines” information generated or stored by the Platform".
- Blizzard (2018): "any third-party application that impedes on the competitive integrity in Overwatch is not allowed".

No text names screen recording or the analysis of a recording. For fn8 this gives 2 rules: read only the own recording, and show nothing to the player during the match.

## 8. Proposal for fn8 (the design is in `design/v2/spec.md` section 20)

1. Detect the events in fn8's own recording: small picture regions and the game sound. No program part in the game, no memory read, no change to game files, no extra client.
2. Show nothing during the match: no overlay, no pop-up, no counter.
3. One clip for one fight: kills that are close together go into one clip that starts before the first kill and ends after the last.
4. Show in the app that detection works for the game. F8 always works.
5. Keep automatic clips in their own tray with a size cap. Never delete a clip that the user kept.
6. Let the user pick the events, for example multi-kills only.
7. Measure the detector on real clips and its FPS cost before the build.

## 9. Checks and limits

Claims that the integrator checked against the source, and all matched: signals and rules (6), products (10: Medal 5, Outplayed 2, SteelSeries, Steam, NVIDIA), players (10 quotes), data (12: Segra 7, Riot 3, Blizzard forum, Flashbacks).

Not verified:

- How Overwolf GEP and Medal read Valorant and Overwatch 2. No primary source.
- The cost and the accuracy of every picture method. No project publishes numbers. One open-source tool states: "720p recordings miss about half the kills".
- The timing of each signal. Ace and death screens. Today's Overwatch 2 sound default.
- Powder, Allstar, Eklipse, Xbox Highlight Reels, GamePP and Insights Capture: an agent read the pages. The integrator did not check them again (the Powder pages were not reachable).
- The local sources for other games in section 2: an agent read them. Not checked again.
- 2 Reddit posts were not reachable for the check (rate limit).
- One comment says that the CPU load stayed after auto-clipping was off.

## 10. Sources

- Medal: https://medal.tv/auto-clipping , https://support.medal.tv/support/solutions/articles/48001152414 , https://medal.tv/portal/docs/auto-clipping
- Outplayed: https://support.outplayed.tv/support/solutions/articles/9000303860 , https://support.outplayed.tv/support/solutions/articles/9000303874
- Overwolf GEP: https://dev.overwolf.com/ow-native/live-game-data-gep/supported-games/valorant/ , https://dev.overwolf.com/ow-native/live-game-data-gep/supported-games/overwatch/
- NVIDIA: https://developer.nvidia.com/highlights
- Steam: https://partner.steamgames.com/doc/api/ISteamTimeline
- SteelSeries: https://github.com/SteelSeries/gamesense-sdk/blob/master/doc/api/sending-moments-events.md
- Segra: https://github.com/Segergren/Segra , https://docs.segra.tv/configuration/game-integration
- Riot: https://developer.riotgames.com/docs/valorant , https://support.riotgames.com/en-us/riot/events/third-party-applications , https://www.riotgames.com/en/DevRel/vanguard-faq
- Blizzard: https://blizzard.com/eula , https://us.forums.blizzard.com/en/overwatch/t/unauthorized-third-party-software/213220
- Valorant kill banners and sounds: https://wiki.playvalorant.com/en-us/Kill_Banners
- Open-source tool with stated limits: https://github.com/nakuljadeja08/valorant-highlights
- Players: https://old.reddit.com/comments/1vh6fsm/_/p24y8vn , https://old.reddit.com/comments/1vgnubh/_/p2145rh , https://old.reddit.com/comments/1vs48g9/_/p8uqvmh , https://old.reddit.com/comments/1x1mskj , https://old.reddit.com/comments/1fz1iai/_/lr0xlgd , https://old.reddit.com/comments/1wrub3j , https://old.reddit.com/comments/1vdnqm5/_/p9qjuil , https://old.reddit.com/comments/10ino06/_/j5icogy , https://old.reddit.com/comments/1x61z0q
