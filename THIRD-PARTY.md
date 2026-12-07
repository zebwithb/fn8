# Third-party software in fn8 releases

| Component | Version | License | Source |
|---|---|---|---|
| FFmpeg (shared DLLs) | n8.1.3-1018-g945159fc5b, LGPL build | LGPL-2.1-or-later ([text](licenses/FFmpeg-LGPL-2.1.txt)) | [FFmpeg 945159fc5b](https://github.com/FFmpeg/FFmpeg/tree/945159fc5b), [build](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/tag/autobuild-2026-11-30-12-45) |
| rife-ncnn-vulkan (Smooth export) | 20221029, model rife-v4.6 | MIT (`LICENSE-rife-ncnn-vulkan.txt`) | [nihui/rife-ncnn-vulkan](https://github.com/nihui/rife-ncnn-vulkan) |
| sherpa-onnx (subtitles: `sherpa-onnx-c-api.dll`) | 2.0.3, prebuilt `win-x64-shared-MT-Release` | Apache-2.0 ([text](licenses/sherpa-onnx-Apache-2.0.txt)) | [k2-fsa/sherpa-onnx v2.0.3](https://github.com/k2-fsa/sherpa-onnx/releases/tag/v2.0.3) |
| ONNX Runtime (subtitles: `onnxruntime.dll`) | 1.28.2, from the sherpa-onnx 2.0.3 package | MIT ([text](licenses/onnxruntime-MIT.txt)) | [microsoft/onnxruntime](https://github.com/microsoft/onnxruntime) |
| Parakeet TDT 0.6B v3 (speech model, downloaded on first use, not shipped) | int8 ONNX export | CC-BY-4.0, NVIDIA ([notice](licenses/Parakeet-TDT-0.6B-v3-CC-BY-4.0.txt), [license](https://creativecommons.org/licenses/by/4.0/)); int8 ONNX export by k2-fsa | [nvidia/parakeet-tdt-0.6b-v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), [k2-fsa asr-models](https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models) |
| Silero VAD (voice detection, downloaded with the model, not shipped) | `silero_vad.onnx` of sherpa-onnx | MIT ([text](licenses/silero-vad-MIT.txt)) | [snakers4/silero-vad](https://github.com/snakers4/silero-vad) |
| OpenCV (the method and the constants of its 8-bit Lab colour conversion, written again in Rust for the kill feed detector; no OpenCV file is shipped) | 4.10.0 | Apache-2.0 ([text](LICENSE-APACHE), [copyright notices](https://github.com/opencv/opencv/blob/4.10.0/COPYRIGHT)) | [opencv/opencv 4.10.0](https://github.com/opencv/opencv/tree/4.10.0): `modules/imgproc/src/color_lab.cpp`, `modules/core/src/softfloat.cpp` |

The FFmpeg DLLs are unmodified and loaded at run time. You can replace them with your own build of the same version.

Rust and JavaScript dependencies are listed in `Cargo.lock` and `ui/bun.lock`, under their own licenses: permissive ones (MIT, Apache-2.0, BSD, ISC, Zlib, BSL-1.0, Unicode-3.0, CDLA-Permissive-2.0 and similar), and MPL-2.0 for `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext` and `selectors` (unmodified; source on crates.io).
