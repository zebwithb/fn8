# Clip test with fn8.exe

This test checks fn8 in a real game. fn8 waits until a game gets focus. Then it keeps the last 30 seconds of the game window in memory. Other windows, notifications and the desktop stay out of the clip, also after Alt+Tab. When you press F8, fn8 saves these 30 seconds as an MP4 file under the Discord limit (20 MB). Then you paste the clip into Discord.

This build shows a tray icon and runs in a PowerShell window. Keep the PowerShell window open so you can copy its text after the test.

The clip sound has three parts. Each part has its own on/off switch:

1. The game sound.
2. The voice chat in Discord (Discord and Discord PTB). Music and browser sound stay out.
3. Your microphone.

When fn8 starts, the `Buffer on` line names the parts that it records, for example `game audio + Discord voice (Discord.exe, DiscordPTB.exe) + microphone`. If Discord starts later, fn8 adds it within 5 seconds.

If you hear your friends twice in a clip, your microphone records your speakers. Use a headset, or add `--mic off`.

## Before the test

1. Set the game to borderless window mode, if the game has it. In exclusive fullscreen, fn8 can get no picture from the game window. Then fn8 records the whole monitor of the game and tells you why.
2. Keep NVIDIA Instant Replay as it is. This test does not measure the FPS.

## Part A: Make the test build

Do this part once, and again after each fn8 update.

1. Open PowerShell in the fn8 folder.
2. Run this command:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/make-test-build.ps1
```

3. Make sure that the output ends with `Start the clip test with this command:` and one command line.
4. Copy that command line. It looks like this:

```powershell
& "C:\...\fn8\scratch\fn8-test\fn8.exe" --game Overwatch.exe
```

If the script says `FFmpeg is missing`, run `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev-setup.ps1` first. Then do step 2 again.

## Part B: Record a clip

fn8 starts the buffer for a game when the game window gets focus and covers the whole monitor (fullscreen or borderless). The `--game Overwatch.exe` flag also starts it for Overwatch in a window. fn8 stops the buffer when the game ends.

1. Paste the command into the PowerShell window and press Enter.
2. Make sure that fn8 shows `Waiting for a game. fn8 starts the buffer when a game gets focus (window capture).`
3. Start Overwatch and click its window.
4. Make sure that fn8 shows `Game: Overwatch.exe` and `Buffer on: Overwatch (window), ...`.
5. Play for at least 30 seconds.
6. Press Alt+Tab once, look at another window for 5 seconds, and go back to the game.
7. Press F8 at a moment that you want to keep.
8. Listen for the save sound. The game also receives F8.
9. Play on. Press F8 again for more clips. Each clip holds the 30 seconds before its key press.

If fn8 shows `the game window gave no new frame` or `the window capture did not start`, fn8 records the whole monitor of the game from then on. Send that line to the agent.

Each save writes one line in the PowerShell window, for example:

```text
Saved C:\Users\Sam\Videos\fn8\Overwatch\Overwatch 2026-12-04 21-30-05.mp4 | 18.42 / 20 MB | 29.98 s | 0 GOPs dropped | saved in 180 ms | on the clipboard
```

Every 10 seconds, fn8 also writes one status line that starts with `Buffer`.

## Part C: Find the clip

1. Press Windows+R.
2. Type `%USERPROFILE%\Videos\fn8\Overwatch` and press Enter.
3. Make sure that the folder has one MP4 file for each F8 press.
4. Open a clip and watch it. Make sure that you hear the game sound, the Discord voice chat and your voice.
5. Make sure that the clip shows only the game, also at the moment of the Alt+Tab of Part B, step 6. The other window must not be in the clip.

## Part D: Paste the clip into Discord

fn8 puts the last saved clip on the clipboard.

1. Open Discord.
2. Open a chat, for example a direct message to yourself or a test server.
3. Click the message box.
4. Press Ctrl+V. Discord shows the clip as an attachment.
5. Press Enter to send it.
6. Make sure that the clip plays in Discord.

If you saved another clip after the clip that you want, drag the file from the folder of Part C into Discord.

## Tray icon

When `fn8.exe` runs, an icon shows in the Windows system tray (near the clock). Move the mouse pointer over the icon to see the status tooltip. While fn8 records a game, the tooltip names the game and the capture mode, for example `fn8: buffering Overwatch (window) | 30 s, 20 MB | ...`.

| Icon | State |
|---|---|
| Gray ring | Off (waiting for a game, or buffer off) |
| Green ring with a dot | Buffering |
| White disc with an arrow (1 second) | Clip saved |
| Red triangle | Error (the tooltip names the error) |

Click or right-click the tray icon to open the menu:

1. The top line shows the current status.
2. `Save clip (F8)` saves the last 30 seconds, the same as pressing F8.
3. `Buffer on` turns the buffer off or on. Turning it off stops the recorder, clears the buffer in memory, and stops the game detection. Turning it on records the game that has focus. If no game has focus, fn8 records the main monitor (clip folder `Desktop`) until a game gets focus.
4. `Open library` opens the clip folder in File Explorer.
5. `Settings` opens `%APPDATA%\fn8\config.toml` in your default editor. If the file does not exist, fn8 creates it with the default settings first.
6. `Quit` stops fn8 cleanly, the same as Ctrl+C.

## Part E: Control fn8 from the clip library app

The clip library app (`fn8-ui.exe`) connects to the running `fn8.exe`. It shows the live state of fn8 and can turn the buffer off and on.

1. Start fn8 as in Part B. Keep it running.
2. Run the second command that `make-test-build.ps1` showed. It looks like this:

```powershell
& "C:\...\fn8\scratch\fn8-test\fn8-ui.exe"
```

3. Make sure that the app shows the state of fn8, not `Not running`. While fn8 records Overwatch, the state is `Buffering` and the app names `Overwatch.exe`.
4. Turn the buffer off in the app. Make sure that the app shows `Off` and the tray icon turns gray.
5. Turn the buffer on in the app. Make sure that the app shows `Buffering` and the tray icon turns green.
6. Open `Settings` in the app and change the clip length, for example from 30 to 15 seconds. Save.
7. Make sure that the app shows the new clip length. fn8 shows the line `Config reloaded: clip 15 s, ...` and starts the buffer again. The clips in the buffer before the change are lost.
8. Play for 20 seconds and press F8. Make sure that the new clip is about 15 seconds long and shows in the app.
9. In `Settings`, start the save key test and press F8. Make sure that the app shows that it got the key, and that fn8 saves no clip for this press.

Only one fn8 runs for each Windows user. If you start a second `fn8.exe`, it shows `fn8 already runs for this user. This second copy stops now.` and stops. The first fn8 keeps running.

If you plug in a headset or change the default sound device, fn8 starts the audio again within 2 seconds. It shows the line `The default audio device changed. fn8 restarted the audio capture`. The buffer keeps the video.

## Part F: Stop fn8

1. Click the tray icon and select `Quit`. Or click the PowerShell window and press Ctrl+C.
2. Make sure that fn8 shows a line that starts with `Stopped.` and the tray icon disappears.

## Options

Add these flags to the command of Part B, step 1:

| Flag | Result |
|---|---|
| `--limit-mb 50` | Clips up to 50 MB for Discord Nitro Basic. The picture is sharper. |
| `--capture monitor` | Record the whole monitor of the game, not only the game window. |
| `--seconds 15` | Clips of 15 seconds. |
| `--no-sound` | No save sound. |
| `--no-clipboard` | fn8 does not change the clipboard. |
| `--no-tray` | No system tray icon. |
| `--mic off` | No microphone in the clip. |
| `--discord off` | No Discord voice chat in the clip. |
| `--normalize on` | Set each clip to a common loudness on save. Off by default. No effect while `--balance on` is set. |
| `--balance on` | fn8 makes the game, the voices and the music about equally loud in each saved clip. Off by default. The separate tracks stay as recorded. The log line `Balance:` after each save gives the numbers. |

When fn8 records a game, the clip has the sound of that game and the Discord voice chat. Other sound of the PC stays out. Your microphone is also in the clip, unless you add `--mic off`.

## What to send back

Send these items to the agent after the test:

1. Copy all text in the PowerShell window: select it with the mouse and press Ctrl+C. Paste it in the chat. The `Saved`, `Buffer` and `Stopped.` lines have the numbers that the agent needs.
2. Tell whether you heard the save sound.
3. Tell whether the clip played in Discord, with sound.
4. Tell whether the game felt slower while fn8 ran.
5. Tell whether the tray icon showed each state, flashed on F8, opened its menu, and exited on `Quit`.
6. Tell whether fn8 started the buffer by itself when Overwatch got focus, and whether the tooltip named Overwatch.
7. Tell whether the app of Part E showed the live state, turned the buffer off and on, and applied the new clip length.

If something fails, also send the line that starts with `fn8:`, `Save failed`, `Video stopped` or `No frames`. If the PowerShell window closed, start fn8 again and send the first 10 lines.

### Log export

When F8 saves no clip although the buffer is on, use the log export. Open the app, go to Settings > App, and click `Export` in the row `Logs`. fn8 writes `fn8-logs-<date>-<time>.zip` into your Downloads folder and puts the zip on the clipboard. Press Ctrl+V in the chat to attach it. The zip holds `summary.txt` (the last F8 press and its result, the last save, the last warnings, and known signs), the logs of the recorder, the app and the updater, the settings, and the facts of the PC. fn8 replaces your Windows user name with `<user>` and the PC name with `<pc>` in each file. The row `Logs` also shows the log folder (`%LOCALAPPDATA%\fn8\logs`) and opens it. The recorder writes one line for each F8 press, also when the buffer is off: when the log shows no `Save key F8 pressed` line, the game kept the key.
