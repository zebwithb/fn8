# Third-party software in fn8 releases

| Component | Version | License | Source |
|---|---|---|---|
| FFmpeg (shared DLLs) | n8.1.3-1018-g945159fc5b, LGPL build | LGPL-2.1-or-later ([text](licenses/FFmpeg-LGPL-2.1.txt)) | [FFmpeg 945159fc5b](https://github.com/FFmpeg/FFmpeg/tree/945159fc5b), [build](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/tag/autobuild-2026-11-30-12-45) |
| rife-ncnn-vulkan (Smooth export) | 20221029, model rife-v4.6 | MIT (`LICENSE-rife-ncnn-vulkan.txt`) | [nihui/rife-ncnn-vulkan](https://github.com/nihui/rife-ncnn-vulkan) |

The FFmpeg DLLs are unmodified and loaded at run time. You can replace them with your own build of the same version.

Rust and JavaScript dependencies are listed in `Cargo.lock` and `ui/bun.lock`, under their own licenses: permissive ones (MIT, Apache-2.0, BSD, ISC, Zlib, BSL-1.0, Unicode-3.0, CDLA-Permissive-2.0 and similar), and MPL-2.0 for `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext` and `selectors` (unmodified; source on crates.io).
