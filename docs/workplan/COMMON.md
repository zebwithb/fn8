# Rules for every fn8 work package

Read this file first. Then read your own brief (`docs/workplan/WP-<id>.md`). These rules are binding.

## 1. The owner's direction

The owner said:

- "I think it would be a better idea to use shadowplay natively in a rust clipping software that aims to create clips under 50mb for easy sharing on discord for example."
- "I always press the f8 key to clip, that's why." (The name fn8 and the default save key F8 come from this.)
- "let's worry about official stuff later." (No license, branding, store, signing or installer work.)

What follows from it:

1. The FPS cost is the main goal. Target: the ShadowPlay level (independent tests: 2 to 3%). Medal costs an estimated 5 to 20%, mostly from app overhead (Electron, ads, social features). Keep the recorder lean.
2. Clips fit Discord: 20 MB (free) and 50 MB (Nitro Basic). 1 MB = 1,000,000 bytes.
3. No uploads, no accounts, no ads. One network use only: the signed update from GitHub Releases (check and download), in the app and the updater. The recorder never uses the network, and no update work runs while a game runs. The user can turn the automatic check off (Settings > App > `Online check`).
4. No injection into game processes, because anti-cheat software can flag it.
5. Documents that the owner reads use Simplified Technical English: short active sentences, numbered steps, one term for one thing, no idioms, no em dashes.

The full design is in `docs/PLAN.md`. The research with sources is in `docs/research/`.

## 2. Desktop rules

The owner uses this PC while you work.

1. Start nothing the owner can see or hear: no windows, no tray icons, no notifications, no sounds, no audio output streams (also not inaudible ones: they appear in the Volume Mixer), no focus changes, no simulated keys or mouse input (`SendInput`), no clipboard writes. Use headless browsers only. A test that must render audio runs only when `FN8_ALLOW_AUDIO_RENDER` is `1`.
2. Never open a microphone.
3. Do not capture the real screen unless the environment variable `FN8_ALLOW_LIVE_CAPTURE` is `1`. The owner allowed short live captures for automated tests on 2026-12-04 ("live ok", then "can you autonomously test most of these?"). The capture is invisible: no border showed. Rules for a live capture: set the variable only for that command, keep each capture at 15 s or less, keep frames in memory or in `scratch/`, delete every captured file after the check, and never copy screen content anywhere else. Use `SyntheticSource` or fixtures when a test does not need the real screen.
4. Registry writes only under `HKCU\Software\fn8-test`. Delete the key at the end of the test. Never write the `Run` key.
5. Never move the owner's files to the Recycle Bin. Tests use temp folders and a fake recycler. Only WP-T4 may send one test file that it made to the real Recycle Bin, and it must purge exactly that item. Put test output in `scratch/` (gitignored) or a temp folder.
6. Give every run a time limit. Close what you start. Never end a process that you did not start.
7. Short GPU runs (NVENC, video processor) are allowed, because they are invisible. Keep each run under 60 s. Mark GPU tests `#[ignore]` and start their names with `gpu_`. Mark tests that touch live Windows audio or input the same way, with the prefix `live_`.
8. No system installs, no admin rights, no changes to environment variables or PATH. FFmpeg and libclang come from `scripts/dev-setup.ps1` (the `.dev` folder). If `.dev` is missing in your checkout, run `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev-setup.ps1`. Read `docs/dev-setup.md` if a build cannot find FFmpeg or libclang.
9. The owner may play a game while you work. Start each build and each test run through `scripts/low.cmd`: below-normal priority and 4 build jobs. Example: `scripts/low.cmd cargo test -p fn8-types`. Use it also for `bun` and `python` runs that take more than a few seconds.
10. Never run the D3D11 export path on the GPU of this PC (`FN8_EXPORT_FORCE_D3D11`, or any new D3D11 video-processor code). On 2026-12-06 one such test reset the NVIDIA driver (System log `nvlddmkm` 153), which can black out the owner's screens. The owner then decided that this path is never tested on this PC. A new GPU code path of any kind needs the owner's yes before its first GPU run, and no texture may have an odd width or height in its chroma plane.

## 3. Git and files

1. You work in your own git worktree, on your own branch. Commit there. Several commits are fine. Do not push, merge, rebase or touch other branches.
2. Edit only the paths under "Your files" in your brief. All other paths are read-only. This includes `crates/fn8-types`, the root `Cargo.toml`, `.cargo/`, `rust-toolchain.toml`, `scripts/dev-setup.ps1` and `docs/` (except files your brief gives you).
3. `Cargo.lock`: commit the changes that Cargo makes. The integrator resolves conflicts.
4. In your own crate `Cargo.toml` you may add dependencies only as `name.workspace = true`, and you may add `windows` features. If you need a crate that the root `[workspace.dependencies]` table does not have, write a contract change request and work without it.
5. Code from Backsight and Rewind (GPL-3) and Hindsight (PolyForm Noncommercial) is for reading only. Do not copy it.
6. Do the work yourself. Start no sub-agents.
7. The repository is public (https://github.com/zebwithb/fn8). Commit no personal data: no Windows user name, no absolute path of a home folder, no email address, no host name, and no list of the programs or games on this PC. Use paths relative to the repository in files. Fixtures and examples use invented data (the user `Sam`, games that everybody knows). Absolute paths belong only in your final chat message.

## 4. Quality

1. Make each acceptance limit a test that fails when the limit is exceeded. A log line is not proof.
2. Before your last commit, run for your crate: `cargo fmt -p <crate>`, `cargo clippy -p <crate> --all-targets -- -D warnings`, `cargo test -p <crate>`. If your crate has `gpu_` or `live_` tests, run them too: `cargo test -p <crate> -- --ignored`.
3. Give each public item a doc comment. Give each `unsafe` block a `// SAFETY:` comment.
4. Shipped code has no `todo!()`, no `unimplemented!()`, no placeholder data and no dead code.
5. The API in your crate's `lib.rs` doc comment is the contract. Keep the names. If the API must change, write a contract change request and explain why.

## 5. Final message

1. Done: what works, in 3 to 5 lines.
2. Checks: each command and its result (pass and fail counts). Include measured numbers.
3. Contract change requests: the exact change to a read-only file and the reason, or "None".
4. Not done, risks, and the tests that only the owner can do.
5. Last line: `WP-<id> DONE branch=<branch> head=<short sha>` or `WP-<id> BLOCKED <one-line reason>`.
