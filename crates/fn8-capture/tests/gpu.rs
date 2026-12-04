//! GPU tests for the converter and the synthetic source. They use the real GPU but no
//! window and no screen capture. Run them with `cargo test -p fn8-capture -- --ignored`.
#![cfg(windows)]

use fn8_capture::{GpuDevice, Nv12Converter, SyntheticMode, SyntheticSource, letterbox};
use windows::Win32::Foundation::S_OK;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_QUERY_DATA_TIMESTAMP_DISJOINT, D3D11_QUERY_DESC,
    D3D11_QUERY_TIMESTAMP, D3D11_QUERY_TIMESTAMP_DISJOINT, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, ID3D11Asynchronous, ID3D11Query, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC,
};
use windows_core::Interface;

fn texture(
    device: &GpuDevice,
    width: u32,
    height: u32,
    format: DXGI_FORMAT,
    staging: bool,
) -> ID3D11Texture2D {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: if staging {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: if staging {
            0
        } else if format == DXGI_FORMAT_NV12 {
            D3D11_BIND_RENDER_TARGET.0 as u32
        } else {
            (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32
        },
        CPUAccessFlags: if staging {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: valid description and out pointer.
    unsafe {
        device
            .device()
            .CreateTexture2D(&desc, None, Some(&mut texture))
    }
    .unwrap();
    texture.unwrap()
}

fn solid_bgra(device: &GpuDevice, width: u32, height: u32, rgba: [f32; 4]) -> ID3D11Texture2D {
    let t = texture(device, width, height, DXGI_FORMAT_B8G8R8A8_UNORM, false);
    let mut rtv = None;
    // SAFETY: `t` is a render target of this device.
    unsafe {
        device
            .device()
            .CreateRenderTargetView(&t, None, Some(&mut rtv))
            .unwrap();
        device
            .context()
            .ClearRenderTargetView(rtv.as_ref().unwrap(), &rgba);
    }
    t
}

/// Y, Cb, Cr at pixel (x, y) of an NV12 texture.
struct Nv12Image {
    width: usize,
    height: usize,
    pitch: usize,
    bytes: Vec<u8>,
}

impl Nv12Image {
    fn read(device: &GpuDevice, nv12: &ID3D11Texture2D, width: u32, height: u32) -> Nv12Image {
        let staging = texture(device, width, height, DXGI_FORMAT_NV12, true);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: same size and format; the mapping is read inside the block and then released.
        unsafe {
            device.context().CopyResource(&staging, nv12);
            device
                .context()
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .unwrap();
            let pitch = mapped.RowPitch as usize;
            let len = pitch * height as usize * 3 / 2;
            let bytes = std::slice::from_raw_parts(mapped.pData as *const u8, len).to_vec();
            device.context().Unmap(&staging, 0);
            Nv12Image {
                width: width as usize,
                height: height as usize,
                pitch,
                bytes,
            }
        }
    }

    fn yuv(&self, x: usize, y: usize) -> (u8, u8, u8) {
        assert!(x < self.width && y < self.height);
        let luma = self.bytes[y * self.pitch + x];
        let uv = self.pitch * self.height + (y / 2) * self.pitch + (x / 2) * 2;
        (luma, self.bytes[uv], self.bytes[uv + 1])
    }
}

fn assert_near(actual: (u8, u8, u8), expected: (u8, u8, u8), what: &str) {
    let close = |a: u8, e: u8| a.abs_diff(e) <= 2;
    assert!(
        close(actual.0, expected.0) && close(actual.1, expected.1) && close(actual.2, expected.2),
        "{what}: got YCbCr {actual:?}, expected {expected:?} (+-2)"
    );
}

#[test]
#[ignore = "GPU"]
fn gpu_converter_bt709_limited_with_black_bars() {
    let device = GpuDevice::new_high_performance().unwrap();
    let (ow, oh) = (1600, 900);
    let output = texture(&device, ow, oh, DXGI_FORMAT_NV12, false);
    let mut converter = Nv12Converter::new(&device, ow, oh).unwrap();

    // 16:10 source: bars left and right.
    let (sw, sh) = (1920, 1200);
    let bars = letterbox(sw, sh, ow, oh);
    assert_eq!((bars.left, bars.right), (80, 1520));

    // BT.709 limited range: white (235, 128, 128), black (16, 128, 128),
    // red Y = 16 + 219 * 0.2126 = 62.6, Cb = 128 - 112 * 0.2126 / 0.9278 = 102.3, Cr = 240.
    let cases = [
        ([1.0, 1.0, 1.0, 1.0], (235, 128, 128), "white"),
        ([1.0, 0.0, 0.0, 1.0], (63, 102, 240), "red"),
    ];
    for (rgba, expected, name) in cases {
        let input = solid_bgra(&device, sw, sh, rgba);
        converter.blit(&input, sw, sh, &output, 0).unwrap();
        let image = Nv12Image::read(&device, &output, ow, oh);
        assert_near(image.yuv(800, 450), expected, name);
        assert_near(image.yuv(bars.left as usize + 2, 10), expected, name);
        assert_near(
            image.yuv(bars.right as usize - 3, oh as usize - 10),
            expected,
            name,
        );
        for (x, y) in [
            (10, 450),
            (bars.left as usize - 2, 10),
            (bars.right as usize + 1, 899),
            (1599, 0),
        ] {
            assert_near(
                image.yuv(x, y),
                (16, 128, 128),
                &format!("{name} bar at ({x}, {y})"),
            );
        }
    }

    // A smaller content size inside a larger texture: only the content is scaled.
    let input = solid_bgra(&device, 2560, 1440, [1.0, 1.0, 1.0, 1.0]);
    converter.blit(&input, 1440, 1440, &output, 0).unwrap();
    let image = Nv12Image::read(&device, &output, ow, oh);
    let square = letterbox(1440, 1440, ow, oh);
    assert_eq!((square.left, square.right), (350, 1250));
    assert_near(image.yuv(800, 450), (235, 128, 128), "square content");
    assert_near(image.yuv(340, 450), (16, 128, 128), "square left bar");
    assert_near(image.yuv(1260, 450), (16, 128, 128), "square right bar");
}

#[test]
#[ignore = "GPU"]
fn gpu_synthetic_frames_change() {
    let device = GpuDevice::new_high_performance().unwrap();
    for mode in [SyntheticMode::Pattern, SyntheticMode::Noise] {
        let mut source = SyntheticSource::new(&device, 640, 360, mode).unwrap();
        let mut converter = Nv12Converter::new(&device, 640, 360).unwrap();
        let output = texture(&device, 640, 360, DXGI_FORMAT_NV12, false);
        let mut frames = Vec::new();
        for _ in 0..3 {
            let input = source.next_frame().clone();
            converter.blit(&input, 640, 360, &output, 0).unwrap();
            frames.push(Nv12Image::read(&device, &output, 640, 360).bytes);
        }
        assert_ne!(frames[0], frames[1], "{mode:?}");
        assert_ne!(frames[1], frames[2], "{mode:?}");
        assert_eq!(source.frames_drawn(), 3);
    }
}

fn query(
    device: &GpuDevice,
    kind: windows::Win32::Graphics::Direct3D11::D3D11_QUERY,
) -> ID3D11Query {
    let mut q = None;
    // SAFETY: valid description and out pointer.
    unsafe {
        device.device().CreateQuery(
            &D3D11_QUERY_DESC {
                Query: kind,
                MiscFlags: 0,
            },
            Some(&mut q),
        )
    }
    .unwrap();
    q.unwrap()
}

/// Polls a query until the GPU wrote its result.
fn query_data<T: Default>(device: &GpuDevice, query: &ID3D11Query) -> T {
    let mut data = T::default();
    let asynchronous: ID3D11Asynchronous = query.cast().unwrap();
    let context = device.context();
    let started = std::time::Instant::now();
    loop {
        // SAFETY: `data` has the size of the query result. The raw call returns S_FALSE while
        // the result is not ready; the wrapper would turn S_FALSE into Ok.
        let hr = unsafe {
            (Interface::vtable(context).GetData)(
                context.as_raw(),
                asynchronous.as_raw(),
                (&mut data as *mut T).cast(),
                size_of::<T>() as u32,
                0,
            )
        };
        if hr == S_OK {
            return data;
        }
        assert!(hr.is_ok(), "GetData failed: {hr:?}");
        assert!(started.elapsed().as_secs() < 5, "GPU query timed out");
        std::thread::yield_now();
    }
}

/// GPU time of one VideoProcessorBlt, from D3D11 timestamp queries. Returns (mean, p95) in ms.
fn blit_gpu_time(device: &GpuDevice, source: (u32, u32), output: (u32, u32)) -> (f64, f64) {
    const RUNS: usize = 200;
    const WARMUP: usize = 30;
    let mut synthetic =
        SyntheticSource::new(device, source.0, source.1, SyntheticMode::Pattern).unwrap();
    let mut converter = Nv12Converter::new(device, output.0, output.1).unwrap();
    let target = texture(device, output.0, output.1, DXGI_FORMAT_NV12, false);
    let context = device.context();
    for _ in 0..WARMUP {
        let input = synthetic.next_frame().clone();
        converter
            .blit(&input, source.0, source.1, &target, 0)
            .unwrap();
    }
    let disjoint = query(device, D3D11_QUERY_TIMESTAMP_DISJOINT);
    let stamps: Vec<(ID3D11Query, ID3D11Query)> = (0..RUNS)
        .map(|_| {
            (
                query(device, D3D11_QUERY_TIMESTAMP),
                query(device, D3D11_QUERY_TIMESTAMP),
            )
        })
        .collect();
    // SAFETY: the queries belong to this device; Begin and End are paired.
    unsafe { context.Begin(&disjoint) };
    for (start, end) in &stamps {
        let input = synthetic.next_frame().clone();
        // SAFETY: as above.
        unsafe { context.End(start) };
        converter
            .blit(&input, source.0, source.1, &target, 0)
            .unwrap();
        // SAFETY: as above.
        unsafe { context.End(end) };
    }
    // SAFETY: as above.
    unsafe { context.End(&disjoint) };
    let clock: D3D11_QUERY_DATA_TIMESTAMP_DISJOINT = query_data(device, &disjoint);
    assert!(
        !clock.Disjoint.as_bool(),
        "GPU clock changed during the measurement; run again"
    );
    let mut ms: Vec<f64> = stamps
        .iter()
        .map(|(start, end)| {
            let (a, b): (u64, u64) = (query_data(device, start), query_data(device, end));
            (b - a) as f64 * 1000.0 / clock.Frequency as f64
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    let mean = ms.iter().sum::<f64>() / ms.len() as f64;
    let p95 = ms[ms.len() * 95 / 100];
    (mean, p95)
}

/// Mean GPU time per blit must stay under 1 ms (6 % of a 60 fps frame) in both cases.
#[test]
#[ignore = "GPU"]
fn gpu_blit_timing() {
    let device = GpuDevice::new_high_performance().unwrap();
    println!("adapter: {}", device.adapter_name());
    for (source, output) in [((2560, 1440), (1600, 900)), ((1920, 1080), (1920, 1080))] {
        let (mean, p95) = blit_gpu_time(&device, source, output);
        println!(
            "VideoProcessorBlt {}x{} -> {}x{}: mean {mean:.3} ms, p95 {p95:.3} ms",
            source.0, source.1, output.0, output.1
        );
        assert!(
            mean < 1.0,
            "blit {source:?} -> {output:?} mean {mean:.3} ms"
        );
    }
}
