# WP-GP16: the player lets the clip file and its pictures go

Lane: Opus 5.5, thinking high (omp). Depends on: nothing. The 9 screen packages do not change `crates/fn8-player`, and this package changes nothing else.

## Why

The review of the editor (WP-GP6) said that the player keeps the clip file open, so `Keep` and Del of the editor would fail on each real clip. The integrator ran the proof on master on 2026-12-20: a copy of a test clip, an open `Playback` on it, then `std::fs::rename`.

```
the rename of a clip that an open Playback reads: Os { code: 32, kind: Uncategorized,
message: "The process cannot access the file because it is being used by another process." }
```

The web view of the Tauri app holds no such lock, so the old app can move and delete a clip that plays. The lock reaches further than the editor: the Library plays a clip while the pointer rests on its card, and the recorder moves the oldest clips to the Recycle Bin when the storage cap is reached. A clip that plays must never stop that.

The second fault is in the same place. A `Player` that drops leaves its last picture in the picture atlas of GPUI (`crates/fn8-player/src/view.rs` drops old pictures only in a paint). Each opened clip leaves 1 picture of the box size (up to 5.8 MB at 1600 x 900). The Library built a player of its own around this, and the editor has no way out.

## The owner's direction

The order (2026-12-19): "need to swarm a refactor to get rid of html to zed's rust ui framework which is fully in rust". A low FPS cost is the main goal of fn8, so the player must not cost more after this package. The player decodes on the CPU only: no Direct3D video code. The repository is public.

## Your files

Only files under `crates/fn8-player/`. No screen file, no kit file, no file of another crate. If the fix needs a change outside, write a contract change request in your report and stop there.

The public API of the crate stays as it is: 2 screen branches that are not merged yet build against it (`Playback`, `PlayStats`, `Player`, `Video`, `video`, `probe`, `fit`, `ClipInfo`, `VideoCodec`, `PlayerError` and the sound types of `lib.rs`). You only add.

## What to build

1. No handle of the player blocks a rename or a delete of the clip file. This holds for each place that opens the clip (`open_input` in `media.rs` and each caller: `probe`, the decoder of `Playback`, and any other). First check if FFmpeg has an option of its file protocol that gives delete sharing on Windows. If it has none, read the file yourself: a `std::fs::File` opened with the share mode read, write and delete, given to FFmpeg as an input context with your own read and seek functions (the seek function also answers the size question of FFmpeg). Free the buffer and the context on each path, also when the open fails halfway.
2. After a rename, the open player goes on with the same file: it decodes the next frames and it seeks. After a delete, it goes on until it is closed (Windows keeps the data until the last handle closes).
3. A way to give the pictures back: a `Player` method that a screen calls before it drops the player, after which the atlas has no picture of this player (the current one, a pending one, and each one that waits for its drop). Read `view.rs` and choose the shape that serves both users: the editor calls it in the update where it closes the media, and the Library calls it when a hover preview ends. Write the doc comment for a blank reader, with the exact call.
4. Each `unsafe` block has a `SAFETY:` comment that names what holds. A function that FFmpeg calls must not panic across the FFI border.

## Acceptance

1. A test: a copy of a test clip, an open `Playback` that has decoded 1 frame or more, then `std::fs::rename` succeeds, the player decodes 30 more frames and seeks once, and then `std::fs::remove_file` of the moved file succeeds while the player is still open. The test fails on the code of today with OS error 32.
2. The same test with the decoder thread running (a clip that plays), not only a paused one.
3. A test of `probe` beside an open player: both work, and a rename still succeeds.
4. A test of the pictures: after the new call, the player holds 0 pictures and each picture that it gave to GPUI was dropped. The test fails when you remove the drop. Use the hidden GPU test of the crate (`tests/gpu.rs`) if the test platform cannot show it, and say which one you used.
5. Each test that the crate has today passes, with no change of its assertions.
6. The cost: run the perf tests of the crate that exist (`perf_*` in `src/tests.rs`, which use `bench_clips`; their `#[ignore]` text has the command) for 900p60 H.264 before your change and after it, 3 runs each, and give the 6 numbers. The limit is 3 % more CPU time. This is a reading in your report, not a test: say so.
7. No test puts a file into the Recycle Bin of the owner. Say in your report that the move to the Recycle Bin (`trash::delete` in `fn8-library`) was not run.

## Not your work

The screens: the editor and the Library take your new call when they are merged. A loop mode and a cover fit of the player (a request of the Library): not now. The sound output.
