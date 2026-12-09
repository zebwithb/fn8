# WP-U14: the pictures of the clip cards from a cache (no video player for each card)

Lane: Opus 5.5, thinking high (omp). Depends on: `master` at `dd4cb3c`. No other package runs in `crates/` or `ui/`.

## Goal

The owner said (2026-12-09): "switching from game to editor makes it look a little slow, the thumbnails load in, possible to optimize that with caching or other techniques?"

The cause, found by the integrator:

1. `ui/src/lib/components/Thumb.svelte` shows the picture of a card with a `<video>` element (`#t=1`, `preload="metadata"`). So each card in view opens its clip file (about 19 MB) and decodes one 1080p frame. No cache exists.
2. The decode runs in the WebView, on the video decoder of the GPU that the game uses at the same time.
3. [INFERENCE, not measured] When the window was behind the game, the WebView releases the players that do nothing. When the owner comes back, each player loads its frame again. This is the effect that the owner sees at each switch.

You build a cache of small pictures. `fn8-ui` makes one JPEG for each clip, one time, on the CPU, in a background thread. A card then shows an `<img>`. The grid has no video player for a clip that has its picture.

Measured by the integrator with a command-line FFmpeg on 4 clips of this PC (1 thread, software decode, picture 480 px wide): 68 to 193 ms for each clip with the start of the program, 11 to 20 KB for each picture. The clips of the recorder have a key frame each second and the `moov` box at the start.

Read first: `ui/src/lib/components/Thumb.svelte`, `ClipCard.svelte`, `ui/src/lib/screens/Library.svelte` (`refresh`, `onMount`), `ui/src/lib/backend.ts` (`mediaUrl`, `onEvent`), `crates/fn8-ui/src/real.rs` (`list_clips`, `data_dir`), `crates/fn8-ui/src/types.rs` (`LibraryClip`, `UiEvent`), `crates/fn8-ui/src/lib.rs` (`run_with_backend`: the asset scope and the event sink), `crates/fn8-ui/src/highlights.rs` (`ClipHolds`: why a reader with delete sharing matters), `crates/fn8-export/src/av.rs` and `probe.rs` (the FFmpeg helpers).

## Decisions of the integrator

They are fixed. If one cannot hold, stop and write why.

1. The picture. One JPEG for each clip file. Its width is 640 px, or the width of the video when that is smaller. The aspect of the video stays. The height is even. Never scale up.
2. The frame. The key frame at 1 s, or the last key frame before 1 s. A clip shorter than 1 s gives its first frame. Decode exactly 1 frame: do not decode forward to 1 s. (For a clip of the recorder this is the frame of today. For an export with longer key frame distance it is the first frame.)
3. CPU only. Software decoders of the pinned FFmpeg (`libdav1d` for AV1, the native `h264`), `swscale`, the `mjpeg` encoder. No hardware device context, no D3D11, no CUDA, no GPU call of any kind. The colors must be right: convert the range and the matrix of the video (BT.709 limited, for example) to the full-range JPEG.
4. The file access. Open the clip with a Rust `File` (it shares read, write and delete) and give FFmpeg a custom AVIO context on it. FFmpeg must not open the path itself: its own open does not share delete, and then the cap of `Highlights` and a rename by the owner can fail. A clip that goes away during the read gives an error and no picture.
5. The place. The folder `thumbs` next to `library.db` (`%LOCALAPPDATA%\fn8\thumbs` in the app, a temp folder in a test). The file name is a hash of the clip path, the size and the modified time of the file, plus `.jpg`. The name holds no clip name and no game name. A changed clip file gets a new name by itself. Write to a temp name in the same folder, then rename.
6. The worker. One background thread in `fn8-ui`, started with the backend. It makes 1 picture at a time, the newest clip first. The decoder uses 1 thread. The thread runs with the background mode of Windows (`THREAD_MODE_BACKGROUND_BEGIN`) or, if that cannot hold, with the lowest thread priority: a game must not feel it. A clip that failed is not tried again in the same run of the app.
7. The trigger. `list_clips` of the real backend. For each clip of the answer: if the picture file exists, the clip gets `thumb`. If not, the clip goes into the queue of the worker (one time). There is no other trigger. The UI calls `list_clips` at each start and after each save, so a new clip gets its picture while the window is behind the game.
8. The contract, additive.
   1. `LibraryClip.thumb: Option<PathBuf>`, with `#[serde(default, skip_serializing_if = "Option::is_none")]`: the picture of the version that the card shows (the edited version when the clip has one, else the clip).
   2. `UiEvent::ThumbReady { path, thumb }` (`{ type: "thumb_ready", path, thumb }`): the worker made the picture of the clip `path`. `path` is the path of the clip (the card), not of the edited version.
   3. The same 2 changes in `ui/src/lib/types.ts`. The mock backend sends no `thumb` and no event.
9. The card. With `thumb`: `<img src={backend.mediaUrl(thumb)} alt="" loading="lazy" decoding="async" draggable="false">`, no `<video>`, no observer. Without `thumb`: the `<video>` of today, unchanged. So the mock, the mockup pages and each screenshot of `design/v2` stay as they are.
10. The event in the library. `Library.svelte` puts the `thumb` of the event into the clip of its lists. It does not call `refresh`, and the card is not made again (the same DOM node).
11. The asset scope. `run_with_backend` allows the folder `thumbs` (not recursive) next to the clip folder. The CSP already allows `asset:` for `img-src`: do not change it.
12. Clean-up. At the start of the worker, one time: delete each file of the folder `thumbs` that belongs to no clip and no edited version of the library (both lists), and each temp file. Delete nothing outside the folder `thumbs`.
13. The recorder (`crates/fn8`) does not change. It makes no picture: its FPS cost is the main goal of fn8.
14. No new text, no new setting, no new look in the app.

## What to build

### Part A: one picture from one clip (`crates/fn8-export/src/thumb.rs`, new)

1. `pub fn thumbnail(clip: &Path, max_width: u32) -> Result<Thumbnail, ...>` by decisions 1 to 4. `Thumbnail` holds the JPEG bytes, the width, the height and the count of the frames that the decoder gave (for the tests).
2. Export it from `lib.rs` with a doc comment. Use the error type of the crate, or a small own type if that is cleaner.

### Part B: the cache and the worker (`crates/fn8-ui/src/thumbs.rs`, new)

1. The key and the file name (decision 5), the lookup, the queue, the worker (decision 6), the clean-up (decision 12).
2. `list_clips` of `real.rs` by decision 7. The cost of the lookup for 1,000 clips must stay small: do not open a clip file in `list_clips`. One `metadata` call for a clip, or facts that the library already has.
3. The event of decision 8.2 through the event sink that the backend already has.
4. `lib.rs`: decision 11.
5. The log: no line for each picture. Write 1 line at `info` when the queue is empty again (the count of the pictures, the total time in ms, the count of the failures), and 1 line at `warn` with the cause for each failure. No clip name in a line at `info`.

### Part C: the app (`ui/`)

1. `types.ts`, `Thumb.svelte`, `ClipCard.svelte`, `Library.svelte`, `ui/src/styles/app.css` (the rule of `.thumb video` also for `.thumb img`) by decisions 8 to 10.
2. The mock backend: a way for a check to give a clip a `thumb` and to send `thumb_ready` (a test hook, off by default). The picture of the hook is a file of `ui/mock-public` or a data URL that you make with invented content.

## Tests (each test fails without its change, none uses the GPU, none shows a window)

The tests make their own small clips with software encoders of the pinned FFmpeg (AV1 and H.264), in a temp folder. Give each second of a test clip its own plain color, so a test can tell which frame it got. If the pinned FFmpeg has no software encoder for a codec, stop and report.

Part A:
1. AV1 and H.264, key frame each second: the picture has the color of second 1 (each channel within 6 of 255 of the expected value: this also catches a wrong range or matrix), the JPEG decodes, and the decoder gave exactly 1 frame.
2. Key frame distance of 5 s: the color of second 0, exactly 1 frame.
3. A clip of 0.5 s: its first frame.
4. Sizes: 1920x1080 gives 640x360. 1922x1112 gives 640 wide and an even height. 320x180 stays 320x180.
5. While the reader holds the clip open, a rename and a delete of the clip file succeed. The call then returns an error or a picture, and it does not panic.
6. A file that is no video, and a video cut in the middle: an error, no panic, no file left open.

Part B (temp folders, no real library of this PC):
1. The key: equal for the same path, size and time. Other when one of the 3 changes. The file name holds no part of the clip name.
2. `list_clips`: `thumb` for a clip with a picture file, none without. For a clip with an edited version: the picture of the edited file.
3. After a `list_clips` with 3 clips without pictures: 3 files, 3 events `ThumbReady` (one for each clip, with the path of the clip), the newest clip first. A second `list_clips` while the worker runs queues nothing twice.
4. A clip that fails: 1 warning, no event, no second try in the same run, and the next clip of the queue still gets its picture.
5. The clean-up: a picture of a deleted clip and a left temp file go away. The picture of a clip of each list stays.
6. A temp file is never the `thumb` of a clip.
7. The shape tests of the contract (`crates/fn8-ui/tests/contract.rs`, `ui/src/lib/contract.test.ts`, the fixtures): `clips.json` does not change, and the events fixture gets 1 case `thumb_ready`. Follow the pattern of `highlight_saved`.

Part C (headless Edge, muted, as the other `*-check.ts` scripts; a new `ui/scripts/thumbs-check.ts` and the script `thumbs-check` in `ui/package.json`):
1. Default mock: each card of the grid has a `<video>` and no `<img>` (today's state).
2. With the hook: a card with `thumb` has an `<img>` that loaded (`naturalWidth > 0`), and the grid has no `<video>` for it.
3. The event `thumb_ready` for a card without picture: the card gets the `<img>`, its `<video>` goes away, and the card element is the same DOM node as before.
4. The checks of today pass: `bun run check`, `bun test`, `bun run design-check` (no page and no screenshot of `design/v2` changes).

## Measure and report (numbers, not tests)

1. With the clips of this PC, read-only: a throwaway example or test that is not committed. For each clip the time of `thumbnail` and the bytes. Report the count, the median, the maximum and the sum, in a debug build. Write the pictures to a temp folder and delete it at the end. Name no clip and no game in a file, a commit or the report.
2. The time of `list_clips` for a library of 1,000 clips (temp data) with and without picture files.
3. Say plainly what is not verified: the real window after a switch from a game (only the owner can see it), the memory of the WebView, the effect on the FPS of a game.

## Deliver

1. The 3 parts and their tests. One commit or more with a clear subject.
2. Your final message: each file that changed with 1 line, each check with its counts, the numbers of the measurement, each place where you differ from this brief with the reason, and the list of what is not verified.

## Your files

- `crates/fn8-export/src/thumb.rs` (new), `crates/fn8-export/src/lib.rs` (the module line, the export and its doc comment only), `crates/fn8-export/tests/thumb.rs` (new, if you want the tests there).
- `crates/fn8-ui/src/thumbs.rs` (new), and in `crates/fn8-ui`: `src/lib.rs`, `src/real.rs`, `src/types.rs`, `src/backend.rs` (only what the contract needs), `tests/contract.rs`, `Cargo.toml` (only `name.workspace = true` lines).
- `ui/src/lib/components/Thumb.svelte`, `ui/src/lib/components/ClipCard.svelte` (only the line of `Thumb`), `ui/src/lib/screens/Library.svelte` (only the event), `ui/src/lib/types.ts`, `ui/src/lib/mock.ts` (only the hook), `ui/src/lib/contract.test.ts`, `ui/src/lib/fixtures/events.json`, `ui/src/styles/app.css` (1 rule), `ui/scripts/thumbs-check.ts` (new), `ui/package.json` (1 script line), `ui/mock-public/` (1 small picture, if you need it).
- `Cargo.lock`, if Cargo changes it.

Read-only: everything else. This includes `crates/fn8` (the recorder), `crates/fn8-types`, `crates/fn8-library`, `design/**`, `docs/**` and `CHANGELOG.md`.

## Rules

1. COMMON.md applies. Note section 3.7: the repository is public.
2. The owner plays a game now. Run each `cargo`, `bun` and long `python` command through `scripts/low.cmd`, 1 heavy command at one time. Build only what you need: `-p fn8-export` and `-p fn8-ui`, debug only, no release build, no `--workspace`.
3. Never use the GPU: no `gpu_` test, no `live_` test, no hardware decoder, no recorder run.
4. Never start, stop or change the installed `fn8.exe` and `fn8-ui.exe`. Never start a window. The browser of a check runs headless and muted.
5. The task text gives you a build folder, a disk limit and 2 rules for another measurement that runs on this PC. They are binding.
6. Give counts in your report, not time estimates.

## Not in this package

A picture made by the recorder at the save, a hover preview, pictures for the film strip of the editor, a setting or a size limit for the cache, keeping the app in memory after a close, the test package, and `CHANGELOG.md`.
