# Owner tests

These four tests check parts of fn8 that need a real game, Discord, or the Windows tray. Run each test in a PowerShell window at the root of the fn8 folder.

## Before Test 1 (one-time setup)

PresentMon needs permission to read frame timing events. Do these steps once on your PC:

1. Open PowerShell as Administrator.
2. Run this command to add your Windows user to the Performance Log Users group:

```powershell
net localgroup "Performance Log Users" "$env:USERNAME" /add
```

3. Sign out of Windows and sign back in.
4. Open a normal PowerShell window in the fn8 folder.
5. Run the self-test to check that the test script works:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-ab.ps1 -SelfTest
```

6. Make sure the last line says `All 8 self-test cases passed.`

The first time you record a run, `scripts/perf-ab.ps1` downloads PresentMon `v2.6.0` into `%LOCALAPPDATA%\fn8-dev\presentmon\` and checks its SHA-256 hash.

---

## Test 1: FPS cost A/B

When to run: at M0 (with `spike.exe`) and at M2 (with `fn8.exe`).

Run this test in two games:
- One GPU-limited game (for example, a modern 3D game at high settings).
- One esports game (for example, Valorant, CS2, or Rocket League).

Use borderless windowed mode if exclusive fullscreen freezes capture on Windows 11. Close other screen recorders and overlays before you start. Stand in the same static game scene for all three labels (`off`, `shadowplay`, `fn8`).

### Part A: Prepare the folder name

Replace `<game.exe>` with the exact game executable name (for example, `Valorant-Win64-Shipping.exe`). Use one output folder for each game:
- GPU-limited game: `scratch\perf\gpu-test`
- Esports game: `scratch\perf\esports-test`

### Part B: Run label `off`

1. Turn off NVIDIA Instant Replay (ShadowPlay).
2. Close the recorder (`spike.exe` or `fn8.exe`).
3. Start the game and load into your test scene.
4. Run this command in PowerShell:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-ab.ps1 -Label off -Process <game.exe> -Seconds 60 -Runs 3 -Out scratch\perf\gpu-test
```

5. Play or stay in the static test scene until the command finishes all 3 runs (about 3 minutes).

### Part C: Run label `shadowplay`

1. Turn on NVIDIA Instant Replay (ShadowPlay) with the same clip length and resolution target.
2. Keep the recorder closed.
3. Stay in the same game and scene.
4. Run this command in PowerShell:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-ab.ps1 -Label shadowplay -Process <game.exe> -Seconds 60 -Runs 3 -Out scratch\perf\gpu-test
```

5. Wait until the command finishes all 3 runs.

### Part D: Run label `fn8`

1. Turn off NVIDIA Instant Replay (ShadowPlay).
2. Start the recorder:
   - At M0, open a second PowerShell window and start the spike in live mode for 210 seconds:

```powershell
$env:FN8_ALLOW_LIVE_CAPTURE = "1"
cargo run --release -p fn8-encode --example spike -- --seconds 210 --out scratch\spike.mp4
```

   - At M2 and later, start `fn8.exe` and make sure a game is in focus so the buffer is on.
3. Return to your first PowerShell window and run:
   - At M0:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-ab.ps1 -Label fn8 -Process <game.exe> -Recorder spike.exe -Seconds 60 -Runs 3 -Out scratch\perf\gpu-test
```

   - At M2 and later:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-ab.ps1 -Label fn8 -Process <game.exe> -Seconds 60 -Runs 3 -Out scratch\perf\gpu-test
```

4. Click back into the game and stay in the same test scene until the command finishes all 3 runs.

### Part E: Compare the results

1. Run this command in PowerShell:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-ab.ps1 -Compare scratch\perf\gpu-test
```

2. Check that the last line says `RESULT: PASS`.
3. Repeat Parts A to E with `scratch\perf\esports-test` for the esports game.

### Pass limits

- fn8 average FPS cost is at most 3.0%.
- fn8 average FPS cost is at most ShadowPlay average FPS cost + 1.0 percentage point.
- fn8 1% low FPS cost is at most 5.0%.
- Recorder mean CPU is at most 1.0% of total CPU.
- Recorder peak working set is at most 150.0 MB (1 MB = 1,000,000 bytes).
- Neither `fn8-ui.exe` nor a `msedgewebview2.exe` child of fn8 runs during play.

### What to paste back

1. The full `-Compare` output for the GPU-limited game.
2. The full `-Compare` output for the esports game.
3. For each game: game name, display mode (borderless or fullscreen), resolution, and ShadowPlay bitrate setting.
4. At M0: the last 10 lines of the spike window. They show `frames_held`, the number of frames that the budget guard repeated.

---

## Test 2: Ctrl+V of a saved clip into Discord

When to run: at M1 (first clip save) and at M3 (with the UI library).

1. Start the recorder (`fn8.exe`) and a game.
2. Play for 30 seconds so the buffer is full.
3. Press `F8` to save a clip.
4. Wait 2 seconds for the save sound.
5. Open Discord and click a private channel or DM message box.
6. Press `Ctrl+V` in the Discord message box.
7. Check if Discord attaches the MP4 file.
8. Send the message in your private channel and play the clip inside Discord.
9. Check the file size of the clip in `%USERPROFILE%\Videos\fn8\`:
   - 20 MB preset must be 20,000,000 bytes or less.
   - 50 MB preset must be 50,000,000 bytes or less.
10. Test the fallback (drag-out):
    - Open `%USERPROFILE%\Videos\fn8\<Game>\` in File Explorer (or open the clip card in `fn8-ui.exe` at M3).
    - Drag the `.mp4` file into the Discord message box.
    - Check if Discord attaches and plays the video.

### What to paste back

1. Did `Ctrl+V` attach the clip in Discord? (Yes or No.)
2. Did the uploaded video play with audio inside Discord? (Yes or No.)
3. Did drag-out attach and play the clip? (Yes or No.)
4. The exact file size in bytes and the preset you used (20 MB or 50 MB).
5. Any error message from Discord.

---

## Test 3: F8 in a game that runs as administrator

When to run: at M1 (Raw Input test) and at M4 (admin mode).

1. Start `fn8.exe` as a normal user (not as administrator).
2. Start a game that runs as administrator (or a game whose anti-cheat launcher runs the game elevated).
3. Play inside the game for at least 10 seconds so the buffer has frames.
4. Press `F8` while the game window has focus.
5. Wait 2 seconds.
6. Listen for the save sound and check if a new `.mp4` file appeared in `%USERPROFILE%\Videos\fn8\`.
7. Check if the game itself still received the `F8` key (if the game uses `F8` for anything).

### What to paste back

1. Game name and whether the game runs as administrator.
2. Did `F8` save a clip while the game had focus? (Yes or No.)
3. Did the game still receive `F8`? (Yes or No, or Not applicable.)

---

## Test 4: Tray icon states and save sound

When to run: at M2 (once the tray app exists).

1. Start `fn8.exe` with no game running.
2. Look at the tray icon. Check that the tray icon is gray (Off state) and no sound plays.
3. Hover the mouse over the tray icon. Read the tooltip.
4. Press `F8` while the buffer is Off. Check that:
   - The tray icon turns red (Error state).
   - The error sound plays once.
   - The tooltip says `Buffer is off`.
5. Start a game and click its window so the game has focus.
6. Alt+Tab or check the tray icon on a second monitor. Check that the tray icon shows a green dot (Buffering state) and no sound plays.
7. Click back into the game and press `F8`. Check that:
   - The tray icon flashes white for 1 second (Saving state).
   - The save sound plays when the clip is written to disk.
   - You can hear the save sound clearly over game audio.
8. Right-click the tray icon and check that the menu shows the status line, `Save clip (F8)`, `Buffer on/off`, `Open library`, `Settings`, and `Quit`.

### What to paste back

1. For each state (`Off`, `Buffering`, `Saving`, `Error`): did the tray icon match? (Yes or No.)
2. Did the save sound play on save and was the volume clear over game audio? (Yes or No.)
3. Did the error sound play once on `F8` while Off, and did the tooltip show `Buffer is off`? (Yes or No.)
4. Any state that looked wrong or changed too slowly.

---

## Test 5: Game detection and game names

When to run: after the update with the game list in Settings > Games (0.1.178 or later). The rules are in [games.md](games.md).

1. Start a game from each launcher that you use (for example Steam, Riot, Battle.net) in windowed or "windowed fullscreen" mode.
2. Click the game window. Check that the tray icon shows the Buffering state, and that the fn8 app shows the name of the game and not the name of its program file.
3. Press `F8`. Check that the clip is in the folder with the name of the game.
4. Open Settings > Games. Click `Add folder` and choose your folder of games without a launcher. Check that the message gives the count of games. Start a game from that folder. Check that fn8 records it with the name of its folder.
5. Click `Add folder` and choose `Documents`. Check the message `Not a game folder`.
6. Start a program that is not in `Index`. Click `Add game`, then the program. Check that it has a row with the source `Added`, and that fn8 records it.
7. While fn8 records a program, click `Ignore` next to `Now`. Check that the buffer stops at once and that the row is `Off`. Then set its switch to `On`.
8. Turn a game `Off` with its switch. Start the game. Check that the buffer does not start. Then set its switch to `On`.
9. Open a capture tool or a browser in fullscreen. Check that the buffer does not start.

### What to paste back

1. For each game: the launcher, the window mode, and whether the buffer started. (Yes or No.)
2. Each game with a wrong name, and the name of its clip folder.
3. Each program that started the buffer and is not a game.
4. Each control of Settings > Games that did not work with the mouse or with the keyboard.

---

## Test 6: App icon

When to run: after the update with the new app icon (0.1.188 or later). Where Windows shows which picture: [the icon notes](../design/v2/icons/app/README.md).

1. Open fn8. Look at the icon at the left end of the title bar. Check that you can read "F8".
2. Look at the fn8 button on the taskbar. Check that the key has a gray front side.
3. Look at the `fn8` shortcut on the Desktop and in the Start menu. Check that each one shows the same key.

### What to paste back

1. For each place (title bar, taskbar, Desktop, Start menu): does it show the new icon? (Yes or No.)
2. Each place where the icon is not sharp enough for you.
