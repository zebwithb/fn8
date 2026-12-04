# WP-T4: live system checks (pipe security, Recycle Bin, cursor capture)

Lane: Gemini 4 Neon, thought level high (agy). Wave 1b. Depends on: wave 1 (merged).

## Goal

Wave 1 left 3 checks that no automatic test covered. The owner asked: "can you autonomously test most of these?" This package turns each one into a `live_` test that runs on the owner PC without anything visible.

## Your files

- `crates/fn8-ipc/tests/live_security.rs`
- `crates/fn8-library/tests/live_recycle_bin.rs`
- `crates/fn8-capture/tests/live_cursor.rs`
- `[dev-dependencies]` and `windows` features in those 3 crates' `Cargo.toml` (only `workspace = true` entries)

## Read first

1. `docs/workplan/wave1-review.md`: the WP-P1, WP-L1 and WP-V1 entries ("not verified" lines).
2. `crates/fn8-ipc/src/win.rs` (the DACL `D:P(A;;GA;;;<user SID>)`), `crates/fn8-library/src/recycler.rs`, `crates/fn8-capture/src/capture.rs`.

## Deliver

1. `live_pipe_denies_other_principal` (fn8-ipc):
   - Bind a server on a unique pipe name.
   - Control: a normal client connects.
   - On a separate thread, impersonate a restricted copy of the own token (`CreateRestrictedToken` with the user SID as a deny-only SID) and open the pipe with `CreateFileW`. Expect `ERROR_ACCESS_DENIED`.
   - Read the security descriptor of the live pipe (for example `GetSecurityInfo` on the server handle, or `GetNamedSecurityInfoW` on `\\.\pipe\<name>`) and compare its DACL with the expected SDDL.
   - Show once (do not commit it) that the test fails when the DACL grants Everyone (`WD`).
2. `live_trash_recycler_round_trip` (fn8-library):
   - Make a file `%TEMP%\fn8-test-<random>.mp4` with a few bytes.
   - Send it to the Recycle Bin with `TrashRecycler`. Check that the path is gone.
   - Find exactly one Recycle Bin item with that name and parent folder (`trash::os_limited::list`). Purge exactly that item (`trash::os_limited::purge_all`). Check that it is gone from the list.
   - Never restore, purge or read other items beyond their name and parent. If `os_limited` is not available on Windows in `trash` 5.4, stop and report.
3. `live_cursor_capture_toggle` (fn8-capture):
   - Run only when `FN8_ALLOW_LIVE_CAPTURE=1` (see COMMON.md desktop rule 3). Otherwise print "skipped" and pass.
   - Read `GetCursorPos`. If the cursor is not on the primary monitor, print "skipped: cursor not on the primary monitor" and pass.
   - Capture one frame with `IsCursorCaptureEnabled = true` and one with `false`, close together in time. Copy both to CPU memory (a staging texture). Never write a frame to disk.
   - Compare a 64 x 64 region around the cursor (convert the cursor position to monitor pixels, with DPI) and a control region of the same size far from the cursor. Pass when the cursor region differs and the control region is almost the same. The owner may move the mouse or the screen may change, so try up to 3 times and pass on 2 of 3.
   - Show once (do not commit it) that the test fails when both captures use the same cursor setting.

## Acceptance

1. `cargo clippy` with `-D warnings` and `cargo test` pass for the 3 crates.
2. `cargo test -p fn8-ipc -p fn8-library -- --ignored live_` passes. With `FN8_ALLOW_LIVE_CAPTURE=1` set for that command only, `cargo test -p fn8-capture --test live_cursor -- --ignored` passes or prints a clear skip reason.
3. The Recycle Bin holds no `fn8-test-*` item after the tests.
4. Report the 2 mutation checks (the failing output lines).
