# Clip test with fn8.exe

This test checks the first fn8 build in a real game. fn8 keeps the last 30 seconds of your main monitor in memory. When you press F8, fn8 saves these 30 seconds as an MP4 file under the Discord limit (20 MB). Then you paste the clip into Discord.

This build shows a tray icon and runs in a PowerShell window. Keep the PowerShell window open so you can copy its text after the test.

The clip sound has three parts. Each part has its own on/off switch:

1. The game sound.
2. The voice chat in Discord (Discord and Discord PTB). Music and browser sound stay out.
3. Your microphone.

When fn8 starts, the `Buffer on` line names the parts that it records, for example `game audio + Discord voice (Discord.exe, DiscordPTB.exe) + microphone`. If Discord starts later, fn8 adds it within 5 seconds.

If you hear your friends twice in a clip, your microphone records your speakers. Use a headset, or add `--mic off`.

## Before the test

1. Put the game on your main monitor. fn8 records only the main monitor.
2. Set the game to borderless window mode, if the game has it. Exclusive fullscreen can stop the screen capture.
3. Keep NVIDIA Instant Replay as it is. This test does not measure the FPS.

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

1. Paste the command into the PowerShell window and press Enter.
2. Make sure that fn8 shows `Waiting for Overwatch.exe. Start the game now.`
3. Start Overwatch.
4. Make sure that fn8 shows `Found Overwatch.exe` and `Buffer on: ...`.
5. Play for at least 30 seconds.
6. Press F8 at a moment that you want to keep.
7. Listen for the save sound. The game also receives F8.
8. Play on. Press F8 again for more clips. Each clip holds the 30 seconds before its key press.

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

When `fn8.exe` runs, an icon shows in the Windows system tray (near the clock). Move the mouse pointer over the icon to see the status tooltip.

| Icon | State |
|---|---|
| Gray ring | Off (waiting for the game, or buffer off) |
| Green ring with a dot | Buffering |
| White disc with an arrow (1 second) | Clip saved |
| Red triangle | Error (the tooltip names the error) |

Click or right-click the tray icon to open the menu:

1. The top line shows the current status.
2. `Save clip (F8)` saves the last 30 seconds, the same as pressing F8.
3. `Buffer on` turns the buffer off or on. Turning it off stops the recorder and clears the buffer in memory.
4. `Open library` opens the clip folder in File Explorer.
5. `Settings` opens `%APPDATA%\fn8\config.toml` in your default editor. If the file does not exist, fn8 creates it with the default settings first.
6. `Quit` stops fn8 cleanly, the same as Ctrl+C.

## Part E: Stop fn8

1. Click the tray icon and select `Quit`. Or click the PowerShell window and press Ctrl+C.
2. Make sure that fn8 shows a line that starts with `Stopped.` and the tray icon disappears.

## Options

Add these flags to the command of Part B, step 1:

| Flag | Result |
|---|---|
| `--limit-mb 50` | Clips up to 50 MB for Discord Nitro Basic. The picture is sharper. |
| `--seconds 15` | Clips of 15 seconds. |
| `--no-sound` | No save sound. |
| `--no-clipboard` | fn8 does not change the clipboard. |
| `--no-tray` | No system tray icon. |
| `--mic off` | No microphone in the clip. |
| `--discord off` | No Discord voice chat in the clip. |
| `--normalize off` | Do not adjust the clip volume on save. |

Without `--game`, fn8 records all sound of the PC, not only the game. That sound already contains Discord. Your microphone is also in the clip, unless you add `--mic off`.

## What to send back

Send these items to the agent after the test:

1. Copy all text in the PowerShell window: select it with the mouse and press Ctrl+C. Paste it in the chat. The `Saved`, `Buffer` and `Stopped.` lines have the numbers that the agent needs.
2. Tell whether you heard the save sound.
3. Tell whether the clip played in Discord, with sound.
4. Tell whether the game felt slower while fn8 ran.
5. Tell whether the tray icon showed each state, flashed on F8, opened its menu, and exited on `Quit`.

If something fails, also send the line that starts with `fn8:`, `Save failed`, `Video stopped` or `No frames`. If the PowerShell window closed, start fn8 again and send the first 10 lines.
