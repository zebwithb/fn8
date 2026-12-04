# fn8 research: capture and encode (checked 2026-12-04)

## 1. Recommendation table

| Choice | Crate/API + version | License | Maturity | Why |
|---|---|---|---|---|
| Win32/WinRT bindings | `windows` **0.62.2** (0.101.0 exists, released 2026-11-30) | MIT OR Apache-2.0 | Microsoft. 442M downloads ([crates.io](https://crates.io/api/v1/crates/windows/versions?per_page=4)) | 0.62 is what `windows-capture` 2.0.1 and Backsight use ([deps](https://crates.io/api/v1/crates/windows-capture/2.0.1/dependencies), [Backsight Cargo.toml](https://raw.githubusercontent.com/backsight-app/backsight/main/Cargo.toml)). Treat 0.101 as an upgrade task. |
| Capture | Direct Windows.Graphics.Capture via `windows` (no wrapper crate) | n/a | Used by Backsight and Hindsight | fn8 must create the D3D11 device on the encoder's adapter and own pool/pacing. `windows-capture` blocks both (see below). |
| Scale + BGRA→NV12 | `ID3D11VideoProcessor` / `VideoProcessorBlt` | n/a | Used by Backsight, Hindsight and Rewind | One blit does both scale and conversion. It reads the WGC texture directly on NVIDIA, with no copy and no per-frame allocation ([Backsight pipeline](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/architecture/capture-pipeline.md)). |
| Encode + mux (spike and production) | FFmpeg 8.x **LGPL shared DLLs**, `h264_nvenc`, through `rsmpeg` **0.18.0+ffmpeg.8.0** (2025-08-24, MIT, 351k dl). Alternative: `ffmpeg-sys-next` **9.1.1** (2026-11-11, WTFPL) | FFmpeg LGPL-2.1+ | Backsight uses rsmpeg 0.18 `ffmpeg8`. Hindsight uses ffmpeg-sys-next. | Zero-copy D3D11 frames into NVENC. Full rate-control and GOP control. One libavformat for ring-buffer remux. AMF/QSV available later through the same API. |
| NVENC headers | Bundled inside FFmpeg (`nv-codec-headers`, SDK 13.1.15, driver ≥ 610) | MIT (header only) | [README](https://raw.githubusercontent.com/FFmpeg/nv-codec-headers/master/README) | The app needs no NVIDIA SDK download. |

## 2. Rejected alternatives

- **`windows-capture` 2.0.1** (MIT, 535★, 3.4M dl, 2026-08-08). Both `start` and `start_free_threaded` call `create_d3d_device()` with adapter `None`, so you cannot pick the adapter ([capture.rs](https://github.com/NiiightmareXD/windows-capture/blob/main/src/capture.rs), [d3d11.rs](https://github.com/NiiightmareXD/windows-capture/blob/main/src/d3d11.rs)). The frame pool has 1 buffer ([graphics_capture_api.rs](https://github.com/NiiightmareXD/windows-capture/blob/main/src/graphics_capture_api.rs)). Its encoder is WinRT `MediaTranscoder` with no GOP setting and no packet access ([encoder.rs](https://github.com/NiiightmareXD/windows-capture/blob/main/src/encoder.rs)), so it cannot feed a packet ring buffer. It is a good source of code to read.
- **`nvidia-video-codec-sdk` 0.4.0** (MIT, 34★, 23.7k dl, last release 2025-09-15). The safe API has only `Encoder::initialize_with_cuda` ([docs.rs](https://docs.rs/nvidia-video-codec-sdk/0.4.0/nvidia_video_codec_sdk/safe/struct.Encoder.html)), so there is no D3D11 device. It pins SDK 12.1 and links `nvEncodeAPI.lib` from a local SDK install ([README](https://github.com/ViliamVadocz/nvidia-video-codec-sdk)). D3D11 input would mean raw `sys` calls plus a muxer of our own.
- **Media Foundation hardware MFT**. It works and is vendor-neutral. Rewind uses `MFTEnumEx(MFT_ENUM_FLAG_HARDWARE|ASYNCMFT)`, `IMFDXGIDeviceManager`, `MFCreateDXGISurfaceBuffer`, `CODECAPI_AVEncMPVGOPSize`, `CODECAPI_AVEncCommonMaxBitRate` and `CODECAPI_AVLowLatencyMode` ([capture.rs](https://github.com/BioBuch/Rewind/blob/main/src/capture.rs)). The cost: an async MFT event model ([MS hardware MFTs](https://learn.microsoft.com/en-us/windows/win32/medfound/hardware-mfts)), per-vendor ICodecAPI support (INFERENCE), and an MP4 muxer of our own (or `IMFSinkWriter`). Keep it as a fallback for non-NVIDIA GPUs only.
- **`ffmpeg-next` 9.1.0** (WTFPL, 2026-11-11). Its safe wrapper hides hwcontext. Hindsight and Backsight both use raw FFI for `AVHWFramesContext` (INFERENCE from their code). Use the raw layer.
- **GPL FFmpeg build**. fn8 does not need x264, and LGPL keeps the app license open. The nonfree list is only `cuda_nvcc`/`cuda_sdk`, so NVENC is fine under LGPL ([configure](https://github.com/FFmpeg/FFmpeg/blob/master/configure), [legal](https://ffmpeg.org/legal.html)).
- **DXGI Desktop Duplication as the primary path**. It fails with `DXGI_ERROR_UNSUPPORTED` on the discrete GPU of hybrid laptops ([MS KB](https://learn.microsoft.com/en-us/troubleshoot/windows-client/shell-experience/error-when-dda-capable-app-is-against-gpu)). Keep it as a fallback for the WGC cursor bug below.
- **OBS-style game-capture hook**. It injects a DLL into the game. OBS has to keep anti-cheat vendors (EAC for THE FINALS/Fortnite) whitelisting its hook signing certificate ([OBS KB](https://obsproject.com/kb/capture-hook-certificate-update)). This violates the user's no-injection rule.
- **Pixel/compute shader for SDR NV12**. It needs two render targets (Y and UV) plus scaling code. Use a shader only for HDR→P010 or tonemap, where the video processor cannot do it (Backsight `hdr.rs`, [pipeline](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/architecture/capture-pipeline.md)).

## 3. Answers

**Q1 Capture.**
- Monitor capture: `IGraphicsCaptureItemInterop::CreateForMonitor`. Window capture: `CreateForWindow`. A window item captures the extended frame bounds.
- Exclusive fullscreen is the problem case. Window capture cannot see true exclusive fullscreen. OBS #14021 reports that monitor capture (WGC and DDA) freezes on 24H2+ exclusive fullscreen. Backsight detects this case and tells the user to use borderless ([platform-notes](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/reference/platform-notes.md), VERIFIED as their notes, not tested by me).
- Border: `IsBorderRequired` exists from build 20348. The docs say a borderless capture needs `GraphicsCaptureAccess.RequestAccessAsync(Borderless)` ([MS](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired)). Backsight reports that unpackaged apps on 24H2+ get no border without that call. Guard the call with `ApiInformation::IsPropertyPresent`.
- Cursor: `IsCursorCaptureEnabled`. Hindsight reports that WGC can hide the cursor in OpenGL/Vulkan fullscreen games, which is why its default is DDA ([README](https://github.com/TheOriUHD/hindsight)).
- Frame rate: `MinUpdateInterval` exists only on 26100+ ([MS](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.minupdateinterval)). It is a minimum gap, so a value near 1/fps gives fewer frames than fps (15 ms gave about 51 fps). Backsight uses half the frame interval. Hindsight uses 1 ms (`TimeSpan{10_000}`) ([wgc.rs](https://github.com/TheOriUHD/hindsight/blob/main/crates/capture/src/wgc.rs)).
- Pacing (300 fps game, 60 fps clip): run a QPC pacer at the clip rate. Convert only the newest frame per tick, drop the rest, and repeat the last frame when nothing arrived (WGC delivers frames on change only). `SystemRelativeTime` is in 100 ns QPC units.
- HDR: use the `R16G16B16A16Float` pool format and a shader tonemap to SDR.
- Multi-GPU laptops: create the device on the encoder adapter with `IDXGIFactory6::EnumAdapterByGpuPreference`. WGC copies across adapters inside dwm.exe; DDA cannot do that.

**Q2.** Use `VideoProcessorBlt` with a cached `ID3D11VideoProcessorInputView` on the WGC pool texture and a reused NV12 output. The frame stays on the GPU. Backsight measured about +1.2 FPS points for conversion over WGC alone. Shader cost was not measured (INFERENCE: similar or worse). Set the output color space to BT.709 limited. With black bars, set the background color in YCbCr ([platform-notes](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/reference/platform-notes.md)).

**Q3 NVENC paths.**

| | (a) SDK direct | (b) FFmpeg nvenc | (c) MF MFT |
|---|---|---|---|
| D3D11 zero copy | Yes in the C API (`NV_ENC_DEVICE_TYPE_DIRECTX`). The Rust crate is CUDA only. | Yes: `AV_PIX_FMT_D3D11` hw frames, and nvenc registers them as `NV_ENC_INPUT_RESOURCE_TYPE_DIRECTX` ([nvenc.c](https://github.com/FFmpeg/FFmpeg/blob/master/libavcodec/nvenc.c) L381, L2295) | Yes: `IMFDXGIDeviceManager` + `MFCreateDXGISurfaceBuffer` |
| Rate control for size | Full | `rc=cbr`, or `vbr` + `b`/`maxrate`/`bufsize` | `CODECAPI_AVEncCommonRateControlMode` (CBR/PeakConstrainedVBR) + `MeanBitRate`/`MaxBitRate`/`BufferSize` |
| GOP/keyframes | Full | `g`; `forced-idr=1` needed for a flagged IDR | `CODECAPI_AVEncMPVGOPSize` |
| Low latency | tuning info | `tune=ll/ull`, `preset p1–p7` | `CODECAPI_AVLowLatencyMode` |
| License | MIT headers | LGPL DLLs | OS component |
| Build pain | Own bindgen and muxer | Ship FFmpeg DLLs; bindgen needs libclang (Hindsight vendors both by script) | Pure `windows` crate |
| Portability | NVIDIA only | NVENC/AMF/QSV through one API | All vendors |

**Q4. Spike stack:** `windows` 0.62.2 WGC (monitor, free-threaded pool) → `ID3D11VideoProcessor` NV12 → FFmpeg 8.x LGPL `h264_nvenc` through `rsmpeg` 0.18 raw FFI with D3D11VA hw frames on our device → libavformat MP4.

**Production:** the same pipeline, with packets in a RAM ring and a keyframe-aligned remux. Put the encoder behind a trait. Add an MF MFT backend only if AMF/QSV through FFmpeg fall short.

**Spike killer:** total game FPS cost above 3%. Backsight measured WGC monitor capture alone at about 2.3% (1440p, GPU-bound), conversion at +1.2 points and NVENC at +2–3 more ([platform-notes](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/reference/platform-notes.md)). ShadowPlay parity may not be reachable with WGC. Measure it with PresentMon on spike day 1.

**Q5 Existing Rust recorders.**

| Project | Capture | Convert | Encode/mux | Notes |
|---|---|---|---|---|
| [Backsight](https://github.com/backsight-app/backsight) (GPL-3, Tauri) | `windows` 0.62 WGC | VideoProcessor, HDR compute | `rsmpeg` 0.18 FFmpeg 8 (GPL build) | Best documented reference |
| [Hindsight](https://github.com/TheOriUHD/hindsight) (PolyForm NC) | DDA default, WGC option | VideoProcessor | `ffmpeg-sys-next`, `*_nvenc`/`*_amf`/`*_mf`, FFmpeg 8.1 LGPL | Default key **F8**, Raw Input `RIDEV_INPUTSINK` |
| [Rewind](https://github.com/BioBuch/Rewind) (GPL-3) | `windows` 0.58 WGC + DDA | VideoProcessor | Media Foundation MFT, no FFmpeg | egui UI that exits fully when closed |
| [replayed](https://github.com/FisiFla/replayed) (MIT/Apache) | WGC | n/a | FFmpeg, 2 s disk segments | Pre-alpha |

Do not copy GPL or PolyForm code. Use these projects for reading only (INFERENCE about license compatibility with fn8's future license).

## 4. Risks and unknowns

1. VERIFIED ([Backsight notes](https://raw.githubusercontent.com/backsight-app/backsight/main/docs/reference/platform-notes.md)): the WGC FPS floor is about 2.3%, and NVENC features that run on CUDA (AQ, lookahead, multipass) cost 0.8–1.6 points. Turn them off by default (`spatial-aq=0`, `rc-lookahead=0`, `multipass=disabled`).
2. VERIFIED (same source): FFmpeg 8.1 `nvenc.c` never calls the D3D11VA lock. Wrap `avcodec_send_frame`/`receive_packet` in `ID3D11Multithread::Enter/Leave`, and set `SetMultithreadProtected(TRUE)`.
3. VERIFIED (same source): set the hw frames pool `initial_pool_size=0`. The driver rejects NV12 arrays with more than 2 slices that lack `D3D11_BIND_DECODER`.
4. VERIFIED (same source): rsmpeg 0.18 `AVCodecContext::open(Some(dict))` double-frees on failure. Call `avcodec_open2` raw.
5. VERIFIED (same source): the first NVENC open takes 6–10 s. Warm it up at startup, not on the hotkey.
6. VERIFIED (same source): a forced keyframe needs `forced-idr=1`. Set `g` explicitly (for example 1–2 s) so ring cuts land on IDR frames.
7. VERIFIED (same source): `send` sometimes blocks 8–50 ms per frame on some PCs, cause unknown.
8. INFERENCE: CBR at the size target (20 MB/30 s ≈ 5.3 Mbps total, 50 MB/30 s ≈ 13.3 Mbps) works with a fixed ring. Audio bitrate must come out of the budget.
9. VERIFIED ([MS](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired)): the borderless consent rule is documented for packaged apps. Unpackaged behavior comes from Backsight testing only.

## 5. API names for the implementer

- **Device:** `CreateDXGIFactory2`, `IDXGIFactory6::EnumAdapterByGpuPreference`, `D3D11CreateDevice` (flags `BGRA_SUPPORT | VIDEO_SUPPORT`), `ID3D11Multithread::SetMultithreadProtected`, `CreateDirect3D11DeviceFromDXGIDevice` → `IDirect3DDevice`.
- **WGC:** `IGraphicsCaptureItemInterop::CreateForMonitor`, `Direct3D11CaptureFramePool::CreateFreeThreaded` (2 buffers, `B8G8R8A8UIntNormalized`), `FrameArrived`, `TryGetNextFrame`, `Direct3D11CaptureFrame::Surface/SystemRelativeTime/ContentSize`, `Recreate`, `GraphicsCaptureSession::{IsBorderRequired, IsCursorCaptureEnabled, MinUpdateInterval, StartCapture}`, `ApiInformation::IsPropertyPresent`, `IDirect3DDxgiInterfaceAccess::GetInterface`.
- **Convert:** `ID3D11VideoDevice::{CreateVideoProcessorEnumerator, CreateVideoProcessor, CreateVideoProcessorInputView, CreateVideoProcessorOutputView}`, `ID3D11VideoContext::{VideoProcessorBlt, VideoProcessorSetStreamFrameFormat, VideoProcessorSetStreamAutoProcessingMode, VideoProcessorSetOutputColorSpace, VideoProcessorSetStreamSourceRect/DestRect}`, `CopySubresourceRegion`.
- **FFmpeg:** `av_hwdevice_ctx_alloc(AV_HWDEVICE_TYPE_D3D11VA)`, set `AVD3D11VADeviceContext.device`, `av_hwdevice_ctx_init`, `av_hwframe_ctx_alloc` (`format=AV_PIX_FMT_D3D11`, `sw_format=NV12`), `av_hwframe_get_buffer` (`data[0]`=texture, `data[1]`=index), `avcodec_find_encoder_by_name("h264_nvenc")`, options `preset, tune, rc, b, maxrate, bufsize, g, bf, forced-idr, spatial-aq, rc-lookahead, multipass`, `avcodec_send_frame/receive_packet`, `avformat_alloc_output_context2("mp4")`, `av_interleaved_write_frame`, `movflags=+faststart`.
- **Fallback:** `IDXGIOutput1::DuplicateOutput`, `IDXGIOutputDuplication::AcquireNextFrame`. MF: `MFTEnumEx`, `MFCreateDXGIDeviceManager`, `MFT_MESSAGE_SET_D3D_MANAGER`, `MF_TRANSFORM_ASYNC_UNLOCK`, `ICodecAPI::SetValue(CODECAPI_*)`.
