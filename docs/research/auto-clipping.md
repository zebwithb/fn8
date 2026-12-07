# Auto-clipping: how other recorders do it, and what fn8 can do better

Date: 2026-12-07. Research only. No code changed.

After this research the owner decided the feature (2026-12-07). The design is `design/v2/spec.md` section 20 (`Highlights`). Section 8 below is the proposal of that time. The design changed 1 point of it: a clip always has the clip length of the settings, and a newer clip replaces an older clip that shows the same kills.

Sections 11 and 12 (added 2026-12-07) are about Overwatch 2: how other recorders find its highlights, and a first look on 1 private test clip.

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

## 11. Overwatch 2: how other recorders find the highlights (added 2026-12-07)

The integrator read 12 public pages on 2026-12-07. Each quote is from the page that its line names. No source code of another recorder was opened.

1. **The game saves highlights itself.**
   - Patch notes of the publisher (July 2017): the game makes "Today’s Top 5" by itself, a key can "capture 12 seconds of your own gameplay", the game keeps "up to 36 recently-captured highlights", and the player exports a highlight "as a video file".
   - The game shows 1 `Play of the Game` for each match. Medal: "Play of the Game shows one highlight per match, and it is usually not yours."
   - Not checked: the same numbers in the game of today.
2. **A client program gets the events from the game. The method is not public.**
   - Overwolf GEP has the events `match_start`, `match_end`, `round_start`, `round_end`, `respawn`, `elimination` ("Elimination is performed."), `death` and `assist`. It has no event for a final blow and none for the Play of the Game. Its roster data gives the damage of each player with 2 decimals (the example of the page: 5318.73). The scoreboard of the game shows whole numbers, so this data does not come from the picture (an inference).
   - Outplayed runs on Overwolf: "In Highlights mode, Outplayed can automatically capture supported moments such as eliminations, assists, victories and deaths." "Capture runs on the Overwolf client while you play."
   - A weak point of this way: a user request of 2023-01-04 with 497 votes says "not sure if the API changed for Overwatch 2, but the app does not allow for highlights for kills or assist anymore." The answer of 2023-07-19: "Released in version 104.0.4430". So Outplayed had no kill highlights in this game for 6 months or more.
   - Medal lists these events for the game: Manual Highlight, Top5, Play of the Game, Final Blow, Elimination, Assist, Death. "Medal listens to the game’s own match data or replay system". "Streamer Mode hides the match information Medal uses to catch events, and most supported games also need their own replay system turned on because Medal builds on it."
3. **A program reads the picture on the PC.**
   - Segra (beta for this game; from its documents): "Overwatch integration reads the screen." "Segra reads the notices below the crosshair by color, so it works with any game language". "Red elimination notices create kill or assist bookmarks. `ELIMINATED X'S TURRET` and other deployable eliminations are ignored". "To tell a kill from an assist, Segra uses OCR to compare the kill feed with your player name under the health bar. If your name can't be read, the event is bookmarked as a kill". "The grey `YOU WERE ELIMINATED BY` or `YOU HAVE DIED` notice creates a death bookmark. If no death notice was seen, the kill cam bar at the top of the screen is used instead". "Nothing is counted during the kill cam, while spectating, or during Play of the Game". "Kills and assists only work with color blind mode turned off."
   - SteelSeries Moments ("Early Access" for this game) clips these events: "Play of the game", "Team Kill" ("Any time your team kills the entire team in a short time span"), "Multikill" ("Any time you earn 2 or more eliminations in a rapid succession.") and "Elimination". It needs a picture of 1920x1080, 2560x1440, 3840x2160, 1600x900 or 1366x768 ("Ratio 16:9"), "Default Color Settings", the language English, and no HDR of Windows 11. Limits of this kind fit a program that reads the picture (an inference).
4. **A service reads a stream in the cloud.** Eklipse says that it finds "team wipes, clutch plays, or epic POTGs" in a stream of the game.
5. NVIDIA Highlights does not have the game: a blog that counts the list of NVIDIA (45 games on 2026-11-12) says that Overwatch is not on it.
6. No product gives an accuracy number or a cost number for this game.

What fn8 takes from this:

1. Only way 3 fits the rules of fn8: no program part in the game, no client program, no upload, the own recording only. It is the way of the Valorant detector.
2. The game has 2 signs for a kill: the notice below the crosshair and the kill feed. The notice also shows for a kill that another player finished.
3. The limits that the 2 picture readers state are a test list: the colour settings of the game, the language, the size and the shape of the picture, HDR, an object such as a turret, the kill cam, the view of a teammate, the Play of the Game.
4. The kinds are not the kinds of Valorant. The game gives an `Elimination` to each player who did damage to the target, and the last hit is a `Final Blow`. Other recorders also clip `Play of the Game`, `Team Kill` and `Multikill`.
5. A text reader for the name of the player is a weak point ("If your name can't be read, the event is bookmarked as a kill"). fn8 has no text reader.

Sources of this section:

- The publisher: https://overwatch.blizzard.com/en-us/news/patch-notes/live/2017/07/
- Overwolf GEP: https://dev.overwolf.com/ow-native/live-game-data-gep/supported-games/overwatch/
- Outplayed: https://outplayed.tv/games/overwatch , https://ideas.outplayed.tv/ideas/OP-I-9072
- Medal: https://medal.tv/auto-clipping , https://medal.tv/developer/overwatch-2
- Segra: https://docs.segra.tv/configuration/game-integration
- SteelSeries: https://support.steelseries.com/hc/en-us/articles/10454576566029-Auto-clip-Overwatch-2-with-SteelSeries-Moments
- Eklipse: https://eklipse.gg/use-case/overwatch2-highlights/
- The count of the list of NVIDIA: https://clip.dor.gg/en/blog/nvidia-highlights-supported-games

## 12. Overwatch 2: first look on 1 private test clip (added 2026-12-07)

Data: 1 private test clip of the practice range (29 s, 1600 x 900, 60 frames each second, AV1 at 5.0 Mbit/s). The integrator read it at 2 samples each second, by eye, and took the places of the signs with plain colour masks. No detector ran. The clip has no other player: it shows where the signs are, and it does not show how good a rule is.

1. The clip has 8 kills of the player: 2 single kills, then 6 kills that the game counts from `DOUBLE KILL` to `SEXTUPLE KILL`.
2. **The notice below the crosshair.** One red box for each kill, with an icon, the name of the target and a number. The box is in the middle of the width (x 0.50). It is 0.09 to 0.12 of the width wide (the width follows the name) and 0.027 of the height high. Its top is at y 0.70. For 2 or more kills in a short time the game writes a line above the boxes: then the first box is at y 0.74, and the next box is at y 0.78. A box stays 2.0 to 2.5 s (4 to 6 samples).
3. **The kill feed at the top right.** One row for each kill: a blue plate with the name and the hero icon of the killer, an icon of the weapon or the ability, an arrow, and a red plate with the hero icon and the name of the target. The right end of a row is at x 0.98 to 0.99. The left end of the blue plate is at x 0.75 or more in this clip. A row is 0.033 of the height high, the rows are 0.038 of the height apart, and the first row is at y 0.03. A new row comes at the top. A row stays about 6.5 s (13 samples). The clip shows 4 rows at most.
4. **The name of the player.** The HUD at the bottom left shows a portrait of the hero of the player, and the name of the player on a plate below the health bar (about x 0.09 to 0.21, y 0.88 to 0.93). A kill feed row shows the same name beside the hero icon. The 2 names have about the same size (a letter is 10 to 11 px high at 900p). The name at the bottom left is tilted by some degrees. The portrait at the bottom left and the hero icon of the kill feed are different pictures of the hero.
5. Each row of this clip is a row of the player. So the clip does not show which part of a row is the mark of the own row. A bright streak at the left end of the blue plate is in each row of the clip.
6. With a fast move of the camera, the codec blurs both signs in single samples. The live recorder reads pictures with no compression.
7. Not in the clip: a death, an assist, a teammate, an enemy player, a real fight, the kill cam, the Play of the Game.
