# Developer setup (Windows)

fn8 builds FFmpeg bindings with `rsmpeg`. The build needs FFmpeg headers, import libraries and `libclang.dll`. The tests and examples need the FFmpeg DLLs. One script installs all of them.

## Set up a checkout

Do these steps once in each checkout. A new git worktree is a new checkout.

1. Open a terminal in the checkout.
2. Run `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev-setup.ps1`.
3. Make sure that the last line is `All checks passed.`
4. Run `cargo check`, `cargo test` or `cargo run --example <name>` as usual.

The script needs no admin rights. It does not change environment variables, PATH or the registry. You can run it again at any time. When the tools are already present, it only refreshes the links and checks the files.

## What the script does

1. It downloads the pinned FFmpeg, libclang and rife-ncnn-vulkan archives into `%LOCALAPPDATA%\fn8-dev\`.
2. It checks the SHA-256 of each archive. A wrong hash stops the script.
3. It extracts the tools into versioned folders:
   - `%LOCALAPPDATA%\fn8-dev\ffmpeg-8.1.3-lgpl-shared-20261130\` (`bin`, `include`, `lib`)
   - `%LOCALAPPDATA%\fn8-dev\libclang-18.1.1\libclang.dll`
   - `%LOCALAPPDATA%\fn8-dev\rife-ncnn-vulkan-20221029\`: the Smooth helper of `fn8-export`. The script keeps 4 items of the 431 MB archive: `rife-ncnn-vulkan.exe`, `vcomp140.dll`, the model folder `rife-v4.6` and the license, as `LICENSE-rife-ncnn-vulkan.txt`.
4. It makes the folder `<checkout>\.dev\` and fills it with hardlinks to the DLLs, the import libraries (`.lib`), the headers, `libclang.dll` and the 5 files of the Smooth helper (164 files). Hardlinks use no extra disk space. `ffmpeg.exe` and `ffprobe.exe` are not linked: run them from `%LOCALAPPDATA%\fn8-dev\ffmpeg-8.1.3-lgpl-shared-20261130\bin\`. The tests of `fn8-export` find the Smooth helper in `.dev\rife-ncnn-vulkan-20221029\`. `scripts/publish.ps1` copies it next to `fn8-ui.exe`.
5. It runs the checks of `-Check` (see below).

When several worktrees run the script at the same time, one run installs and the other runs wait.

## Check a checkout

1. Run `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev-setup.ps1 -Check`.
2. Read the exit code. 0 means that all checks passed. 1 means that one or more checks failed.

`-Check` downloads nothing and changes nothing. It fails when:

- `.dev` is missing, or `.dev` is a junction or a symbolic link.
- A file in `.dev` is missing, or its size or time differs from the file in `%LOCALAPPDATA%\fn8-dev`.
- A pinned file (7 DLLs, 7 import libraries, `ffmpeg.exe`, `libclang.dll`, the 5 files of the Smooth helper) has a wrong SHA-256.
- `.cargo\config.toml` or `scripts\with-dev-path.cmd` names a different tool folder than the script.
- `ffmpeg.exe` does not list the encoders `h264_nvenc`, `av1_nvenc` and `aac`, the muxer `mp4` or the hwaccel `d3d11va`.
- The FFmpeg build has `--enable-gpl` or `--enable-nonfree`.

## Pinned versions

| Tool | Version | Source | SHA-256 |
|---|---|---|---|
| FFmpeg | n8.1.3-1018-g945159fc5b, win64, LGPL (v3), shared | [FFmpeg-Builds release autobuild-2026-11-30-12-45](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/tag/autobuild-2026-11-30-12-45), asset `ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-shared-8.1.zip` | `ee25bbe9f737686b2184ff119cada3f3db3371e73d9a5839c63feaee84537d4e` |
| libclang | 18.1.1 | [PyPI `libclang` wheel](https://pypi.org/project/libclang/18.1.1/) `libclang-18.1.1-py2.py3-none-win_amd64.whl` | `4dd2d3b82fab35e2bf9ca717d7b63ac990a3519c7e312f19fa8e86dcc712f7fb` |
| rife-ncnn-vulkan (MIT) | 20221029, Windows, model `rife-v4.6` | [GitHub release 20221029](https://github.com/nihui/rife-ncnn-vulkan/releases/tag/20221029), asset `rife-ncnn-vulkan-20221029-windows.zip` | `d8e4d772d26cd8006ef0ad0bc82eb191b53c68677d1ae2f42506d74cbbbea606` |
| Rust | 1.100.1 | `rust-toolchain.toml` (rustup installs it on the first build) | |

`scripts/dev-setup.ps1` also pins the SHA-256 of each extracted DLL, import library, `ffmpeg.exe`, `libclang.dll` and each file of the Smooth helper.

The FFmpeg libraries are libavcodec 62, libavformat 62 and libavutil 60. FFmpeg 8.0 has the same major versions, so `rsmpeg` 0.18.0+ffmpeg.8.0 works with this 8.1 build.

## How Cargo finds the tools

`.cargo/config.toml` sets these variables for build scripts. `relative = true` makes each path relative to the checkout root, so the paths work from any folder in any checkout.

| Variable | Value | Read by |
|---|---|---|
| `FFMPEG_INCLUDE_DIR` | `.dev\ffmpeg-8.1.3-lgpl-shared-20261130\include` | `rusty_ffmpeg` build script, bindgen input |
| `FFMPEG_LIBS_DIR` | `.dev\ffmpeg-8.1.3-lgpl-shared-20261130\lib` | `rusty_ffmpeg` build script, link search path |
| `FFMPEG_LINK_MODE` | `dynamic` | `rusty_ffmpeg` build script |
| `LIBCLANG_PATH` | `.dev\libclang-18.1.1` | `clang-sys` (used by bindgen) |

The config also sets `[build] jobs = 6`, because several agents build at the same time on one 16-thread PC.

The `rusty_ffmpeg` 0.16.7+ffmpeg.8 build script (dependency of `rsmpeg` 0.18.0) works like this:

- `build.rs` lines 301-322 (`EnvVars::init`) read `FFMPEG_INCLUDE_DIR`, `FFMPEG_DLL_PATH`, `FFMPEG_PKG_CONFIG_PATH`, `FFMPEG_LIBS_DIR`, `FFMPEG_BINDING_PATH` and `FFMPEG_LINK_MODE`.
- Lines 587-597 (`main`): when `FFMPEG_DLL_PATH` is set, the script uses `dynamic_linking`. Otherwise it uses `linking`.
- Lines 542-558 (`linking`, Windows part): with `FFMPEG_LIBS_DIR`, the script links `avcodec`, `avdevice`, `avfilter`, `avformat`, `avutil`, `swresample` and `swscale` (lines 9-19) from that folder. The link mode is `FFMPEG_LINK_MODE`, and the default is `static` (line 548). Then it copies `FFMPEG_BINDING_PATH`, or it runs bindgen on `FFMPEG_INCLUDE_DIR`.
- Lines 226-275 (`generate_bindings`): bindgen runs clang with `-I<FFMPEG_INCLUDE_DIR>`. bindgen loads `libclang.dll` through `clang-sys`, which reads `LIBCLANG_PATH`.

## How tests and examples find the DLLs

`cargo run`, `cargo test` and `cargo bench` start each program through the runner `scripts/with-dev-path.cmd` (`target.x86_64-pc-windows-msvc.runner`). The runner puts `.dev\ffmpeg-8.1.3-lgpl-shared-20261130\bin` first on PATH for the child process only. Then it runs the program. It runs in the same console as Cargo and opens no window.

Cargo resolves a runner path that contains a slash from the folder that holds `.cargo\`. So the runner works from any folder in the checkout. This was tested with `cargo test` from a subfolder.

## Change a pin

1. Change the URL, the archive SHA-256 and the folder name in `scripts/dev-setup.ps1`.
2. Change the same folder name in `.cargo/config.toml` and `scripts/with-dev-path.cmd`.
3. Run the script once. Copy the new file hashes into `$FileHashes` in the script.
4. Run the script with `-Check`. Make sure that it exits with 0.

The script removes tool folders of old pins from `.dev`. It keeps the old folders in `%LOCALAPPDATA%\fn8-dev`, so older checkouts still build.

## Known traps

- Do not make `.dev` a junction. `git worktree remove` follows a junction and deletes the files in the target folder. This was tested with Git 2.39.2.windows.1. A junction would empty `%LOCALAPPDATA%\fn8-dev` for all checkouts. The script replaces an old `.dev` junction with a folder of hardlinks.
- A program that you start directly from `target\debug` stops with exit code `0xC0000135` (DLL not found). Start it with `cargo run` or `cargo test`, or through `scripts\with-dev-path.cmd <program>`.
- Do not set `FFMPEG_DLL_PATH`. With it, the build script links from the DLL folder, and that folder has no `.lib` files.
- Do not remove `FFMPEG_LINK_MODE = dynamic`. The default mode is `static`, and this FFmpeg build has only shared libraries.
- The config uses `force = true`. A variable with the same name in your environment has no effect. Change `.cargo/config.toml` instead.
- The runner passes arguments through `cmd.exe`. Do not use `&`, `|`, `<`, `>`, `^` or `%` in test filter arguments.
- The runner applies only to the target `x86_64-pc-windows-msvc`.
- The `libclang` wheel has no clang resource headers. clang uses the MSVC and Windows SDK headers of the Visual Studio Build Tools. The Rust MSVC toolchain needs these tools already.
- FFmpeg-Builds deletes daily releases after some weeks. It keeps the month-end releases. Pin only a month-end release.
- The FFmpeg build is LGPL version 3 (`--enable-version3`). It has no GPL and no nonfree parts.
