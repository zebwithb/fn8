# WP-MD2: low-disk warning and save guard

Lane: Opus 5.5, thinking high (omp). Read `COMMON.md`, then `WP-MD.md`, then this file.

## Goal

Medal warns "Free up space to save clips" when the disk is low. fn8 reports low disk only inside the PC check, and a save on a full disk can fail or leave a broken file. Gap rating: S. No overlay and no Windows toast (product rule): the warning is in the fn8 window, the tray tooltip, the log and the error sound.

## Change

1. **Recorder (`crates/fn8`).** Read the free space of the drive of the clip folder (`GetDiskFreeSpaceExW`) every 30 s while the buffer runs, and right before each save (F8 and Highlights). State `ok`, `low` (free space under 5 GB) or `full` (free space under the expected clip size plus 500 MB; the expected size is the size limit, or the bytes in the ring when no limit applies).
2. A save in state `full` does not start: fn8 plays the error sound, writes a log line with the free bytes, and reports a press result of a new kind `disk_full`. A save in state `low` proceeds.
3. **Status.** Add `Status.disk` with `state` and `free_bytes` (see `WP-MD.md` section 2). A change of the state sends the status at once.
4. **Export (`crates/fn8-ui`).** The export queue checks the same rule before a job starts. A job that would not fit fails with the error kind `disk_full` and stays in the queue to retry.
5. **Window (`ui/`).** In state `low` or `full`, a bar (reuse the style of `InfoBar.svelte`) shows `Disk low 3.2 GB` or `Disk full`, with the button `Storage` (opens Settings > Storage) and the help glyph. The `Last F8` row shows the `disk_full` result in 1 to 3 words.
6. **Tray.** The tray tooltip names the state in state `low` or `full` (`fn8: disk low`).

## Your files

- `crates/fn8/**` (a new `disk.rs` and the start of the save path; do not touch the hotkey code)
- `crates/fn8-types/src/ipc.rs` (`Status.disk` and the press result kind only), the fixtures and the TypeScript contract
- `crates/fn8-ui/**` (the export check), `crates/fn8-shell/**` (the tray tooltip, if it lives there)
- `ui/**` (the bar, the `Last F8` text)

## Acceptance

- Tests with a fake free-space source: the 3 states and their limits, a refused save writes no file and gives `disk_full`, the export check, the status change on a state change.
- The 30 s check costs under 0.01 % of one core (a test that measures 1,000 reads).
- The usual checks and the screenshots of the bar in both states.
