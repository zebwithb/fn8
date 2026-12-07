//! GPU tests for [`fn8_capture::RegionReader`] (WP-AC5). They use the real GPU with textures
//! that the test makes, no window and no screen capture. The GPU work of the reader is a plain
//! copy into a staging texture and a map. Run them with
//! `cargo test -p fn8-capture --test gpu_region -- --ignored --nocapture`.
#![cfg(windows)]

use std::time::{Duration, Instant};

use fn8_capture::{
    CaptureError, GpuDevice, Nv12Converter, Rect, RegionPicture, RegionReader, SyntheticMode,
    SyntheticSource,
};
use fn8_types::Ticks;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_QUERY,
    D3D11_QUERY_DATA_TIMESTAMP_DISJOINT, D3D11_QUERY_DESC, D3D11_QUERY_TIMESTAMP,
    D3D11_QUERY_TIMESTAMP_DISJOINT, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, ID3D11Asynchronous, ID3D11Query, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_SAMPLE_DESC,
};
use windows_core::Interface;

/// The kill feed region at 1080p and at 1440p (`docs/workplan/WP-AC5.md`).
const FEED_1080: Rect = rect(1305, 75, 614, 378);
const FEED_1440: Rect = rect(1740, 100, 819, 504);

const fn rect(left: u32, top: u32, width: u32, height: u32) -> Rect {
    Rect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

/// The 4 bytes of pixel (x, y) in the test textures: x and y, low byte first. Each pixel of
/// a texture up to 65535 x 65535 is different, so a shifted or wrong row shows.
fn pixel(x: u32, y: u32, salt: u8) -> [u8; 4] {
    [
        x as u8,
        (x >> 8) as u8 ^ salt,
        y as u8,
        (y >> 8) as u8 ^ salt,
    ]
}

/// A texture of `format` with the bytes of [`pixel`], uploaded from memory: no shader.
fn pattern_texture(
    device: &GpuDevice,
    width: u32,
    height: u32,
    format: DXGI_FORMAT,
    salt: u8,
) -> ID3D11Texture2D {
    let bytes: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).flat_map(move |x| pixel(x, y, salt)))
        .collect();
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
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: bytes.as_ptr().cast(),
        SysMemPitch: width * 4,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: valid description, `data` points at `height` rows of `width * 4` bytes that
    // live until the call returns, valid out pointer.
    unsafe {
        device
            .device()
            .CreateTexture2D(&desc, Some(&data), Some(&mut texture))
    }
    .unwrap();
    texture.unwrap()
}

/// Calls `read` until it gives a picture. The reader never waits, so the test does.
fn read_picture(reader: &mut RegionReader, picture: &mut RegionPicture) {
    let started = Instant::now();
    while !reader.read(picture).unwrap() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the copy did not finish in 5 s"
        );
        std::thread::yield_now();
    }
}

/// Checks that `picture` is `area` of a [`pattern_texture`] with `salt`, byte for byte, with
/// the stride of the picture.
fn assert_area(picture: &RegionPicture, area: Rect, salt: u8) {
    assert_eq!(
        (picture.width, picture.height),
        (area.width(), area.height())
    );
    let row = area.width() as usize * 4;
    assert!(picture.stride >= row, "stride {} < {row}", picture.stride);
    assert!(
        picture.bgra.len() >= (picture.height as usize - 1) * picture.stride + row,
        "buffer of {} bytes",
        picture.bgra.len()
    );
    for y in 0..area.height() {
        let start = y as usize * picture.stride;
        let got = &picture.bgra[start..start + row];
        let want: Vec<u8> = (area.left..area.right)
            .flat_map(|x| pixel(x, area.top + y, salt))
            .collect();
        assert!(
            got == want.as_slice(),
            "row {y} of {area:?} differs (stride {})",
            picture.stride
        );
    }
}

fn is_invalid_argument(result: Result<(), CaptureError>) -> bool {
    matches!(result, Err(CaptureError::InvalidArgument(_)))
}

/// Limit 1: the picture equals the rectangle of the texture, byte for byte.
#[test]
#[ignore = "GPU"]
fn gpu_region_exact_pixels() {
    let device = GpuDevice::new_high_performance().unwrap();
    println!("adapter: {}", device.adapter_name());
    let t1080 = pattern_texture(&device, 1920, 1080, DXGI_FORMAT_B8G8R8A8_UNORM, 0);
    let t1440 = pattern_texture(&device, 2560, 1440, DXGI_FORMAT_B8G8R8A8_UNORM, 0);
    let cases = [
        (&t1080, FEED_1080),
        (&t1440, FEED_1440),
        (&t1080, rect(700, 333, 1, 1)),
        (&t1080, rect(1919, 1079, 1, 1)),
        (&t1440, rect(2560 - 301, 1440 - 77, 301, 77)),
    ];
    let mut reader = RegionReader::new(&device);
    let mut picture = RegionPicture::default();
    for (index, (texture, area)) in cases.into_iter().enumerate() {
        let time = Ticks(1_000 + index as i64);
        reader.copy(texture, area, time).unwrap();
        read_picture(&mut reader, &mut picture);
        assert_area(&picture, area, 0);
        assert_eq!(picture.time, time);
        println!(
            "{}x{} at ({}, {}): stride {} bytes",
            area.width(),
            area.height(),
            area.left,
            area.top,
            picture.stride
        );
    }
}

/// Limit 2: the picture has the capture time of its copy, and a second copy before a read
/// replaces the first one.
#[test]
#[ignore = "GPU"]
fn gpu_region_time() {
    let device = GpuDevice::new_high_performance().unwrap();
    let first = pattern_texture(&device, 1920, 1080, DXGI_FORMAT_B8G8R8A8_UNORM, 0);
    let second = pattern_texture(&device, 1920, 1080, DXGI_FORMAT_B8G8R8A8_UNORM, 0x5A);
    let mut reader = RegionReader::new(&device);
    let mut picture = RegionPicture::default();
    assert!(!reader.read(&mut picture).unwrap(), "no copy, no picture");

    reader.copy(&first, FEED_1080, Ticks(10)).unwrap();
    read_picture(&mut reader, &mut picture);
    assert_area(&picture, FEED_1080, 0);
    assert_eq!(picture.time, Ticks(10));
    assert!(!reader.read(&mut picture).unwrap(), "a copy is given once");

    reader.copy(&first, FEED_1080, Ticks(20)).unwrap();
    reader.copy(&second, FEED_1080, Ticks(30)).unwrap();
    read_picture(&mut reader, &mut picture);
    assert_area(&picture, FEED_1080, 0x5A);
    assert_eq!(picture.time, Ticks(30));
    assert!(!reader.read(&mut picture).unwrap());
}

/// Limit 3: a copy of another size makes a new staging texture, and both pictures are right.
#[test]
#[ignore = "GPU"]
fn gpu_region_new_size() {
    let device = GpuDevice::new_high_performance().unwrap();
    let t1080 = pattern_texture(&device, 1920, 1080, DXGI_FORMAT_B8G8R8A8_UNORM, 0);
    let t1440 = pattern_texture(&device, 2560, 1440, DXGI_FORMAT_B8G8R8A8_UNORM, 0);
    let mut reader = RegionReader::new(&device);
    let mut picture = RegionPicture::default();
    reader.copy(&t1080, FEED_1080, Ticks(1)).unwrap();
    read_picture(&mut reader, &mut picture);
    assert_area(&picture, FEED_1080, 0);
    reader.copy(&t1440, FEED_1440, Ticks(2)).unwrap();
    read_picture(&mut reader, &mut picture);
    assert_area(&picture, FEED_1440, 0);
    assert_eq!(picture.time, Ticks(2));
}

/// Limit 4: bad rectangles and a texture of another format give an error, never a panic, and
/// the reader works after them. An error keeps a copy that waits.
#[test]
#[ignore = "GPU"]
fn gpu_region_errors() {
    let device = GpuDevice::new_high_performance().unwrap();
    let bgra = pattern_texture(&device, 1920, 1080, DXGI_FORMAT_B8G8R8A8_UNORM, 0);
    let rgba = pattern_texture(&device, 1920, 1080, DXGI_FORMAT_R8G8B8A8_UNORM, 0);
    let mut reader = RegionReader::new(&device);
    let mut picture = RegionPicture::default();

    reader.copy(&bgra, FEED_1080, Ticks(5)).unwrap();
    let bad = [
        (&bgra, rect(100, 100, 0, 50)),
        (&bgra, rect(100, 100, 50, 0)),
        (
            &bgra,
            Rect {
                left: 200,
                top: 100,
                right: 100,
                bottom: 150,
            },
        ),
        (&bgra, rect(1800, 100, 121, 10)),
        (&bgra, rect(100, 1000, 10, 81)),
        (&bgra, rect(4000, 4000, 10, 10)),
        (&rgba, FEED_1080),
    ];
    for (texture, area) in bad {
        assert!(
            is_invalid_argument(reader.copy(texture, area, Ticks(6))),
            "{area:?} must give an error"
        );
    }
    read_picture(&mut reader, &mut picture);
    assert_area(&picture, FEED_1080, 0);
    assert_eq!(picture.time, Ticks(5), "the errors kept the waiting copy");

    let edge = rect(1920 - 120, 1080 - 80, 120, 80);
    reader.copy(&bgra, edge, Ticks(7)).unwrap();
    read_picture(&mut reader, &mut picture);
    assert_area(&picture, edge, 0);
    assert_eq!(picture.time, Ticks(7));
}

fn median_and_max(values: &mut [f64]) -> (f64, f64) {
    values.sort_by(f64::total_cmp);
    (values[values.len() / 2], values[values.len() - 1])
}

/// Limit 5: `copy` and `read` do not wait for the GPU. 200 rounds at 60 rounds each second,
/// 2560x1440 texture, 819x504 rectangle, a copy in each round and a read in the next round.
#[test]
#[ignore = "GPU"]
fn gpu_region_no_wait() {
    const ROUNDS: usize = 200;
    const ROUND: Duration = Duration::from_nanos(1_000_000_000 / 60);
    let device = GpuDevice::new_high_performance().unwrap();
    let texture = pattern_texture(&device, 2560, 1440, DXGI_FORMAT_B8G8R8A8_UNORM, 0);
    let mut reader = RegionReader::new(&device);
    let mut picture = RegionPicture::default();

    // The first copy makes the staging texture: once for each size, not part of the rounds.
    let started = Instant::now();
    reader.copy(&texture, FEED_1440, Ticks(0)).unwrap();
    let first_copy_ms = started.elapsed().as_secs_f64() * 1000.0;
    read_picture(&mut reader, &mut picture);

    let mut copy_ms = Vec::with_capacity(ROUNDS);
    let mut read_ms = Vec::with_capacity(ROUNDS);
    let mut not_ready = 0usize;
    let mut next = Instant::now();
    for round in 0..ROUNDS {
        next += ROUND;
        if round > 0 {
            let started = Instant::now();
            let got = reader.read(&mut picture).unwrap();
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            if got {
                read_ms.push(ms);
                assert_eq!(picture.time, Ticks(round as i64));
            } else {
                not_ready += 1;
            }
        }
        let started = Instant::now();
        reader
            .copy(&texture, FEED_1440, Ticks(round as i64 + 1))
            .unwrap();
        copy_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    assert_area(&picture, FEED_1440, 0);

    let (copy_median, copy_max) = median_and_max(&mut copy_ms);
    let (read_median, read_max) = median_and_max(&mut read_ms);
    println!("adapter: {}", device.adapter_name());
    println!("first copy (makes the staging texture): {first_copy_ms:.3} ms");
    println!(
        "copy: {} calls, median {copy_median:.3} ms, max {copy_max:.3} ms",
        copy_ms.len()
    );
    println!(
        "read with a picture: {} calls, median {read_median:.3} ms, max {read_max:.3} ms; not ready: {not_ready}",
        read_ms.len()
    );
    assert!(
        read_ms.len() >= ROUNDS * 9 / 10,
        "only {} of {} reads gave a picture",
        read_ms.len(),
        ROUNDS - 1
    );
    assert!(
        copy_median <= 0.2,
        "copy median {copy_median:.3} ms > 0.2 ms"
    );
    assert!(copy_max <= 2.0, "copy max {copy_max:.3} ms > 2 ms");
    assert!(read_median <= 1.0, "read median {read_median:.3} ms > 1 ms");
    assert!(read_max <= 4.0, "read max {read_max:.3} ms > 4 ms");
}

fn query(device: &GpuDevice, kind: D3D11_QUERY) -> ID3D11Query {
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
    let started = Instant::now();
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

fn nv12_target(device: &GpuDevice, width: u32, height: u32) -> ID3D11Texture2D {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        CPUAccessFlags: 0,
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

/// GPU times of the existing recorder step (the NV12 blit of `tests/gpu.rs`
/// `gpu_blit_timing`) with or without a region copy of the same source frame each
/// `REGION_EVERY` frames (2 each second at 60 frames each second).
struct PipelineTime {
    /// Mean GPU time of a frame (the blit, and the region read and copy on its frames), ms.
    frame_mean: f64,
    /// GPU time from the start of the first frame to the end of the last frame, divided by
    /// the frames, ms. Only meaningful without pacing (the GPU has no idle time then).
    span_mean: f64,
    /// Mean GPU time of one region copy alone, ms (0 without the region).
    copy_mean: f64,
    /// Region copies with a valid GPU clock.
    copies: usize,
    /// Frames with a valid GPU clock (the others are not counted).
    frames: usize,
    /// Pictures that the reader gave during the frames.
    pictures: usize,
}

const REGION_EVERY: usize = 30;

/// `paced`: 360 frames at 60 frames each second, as in the recorder; the GPU clock then
/// drops between frames. Not paced: 600 frames as fast as possible, as `gpu_blit_timing`.
fn pipeline_time(
    device: &GpuDevice,
    source: (u32, u32),
    output: (u32, u32),
    region: Option<Rect>,
    paced: bool,
) -> PipelineTime {
    const WARMUP: usize = 30;
    const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
    let runs = if paced { 360 } else { 600 };
    let mut synthetic =
        SyntheticSource::new(device, source.0, source.1, SyntheticMode::Pattern).unwrap();
    let mut converter = Nv12Converter::new(device, output.0, output.1).unwrap();
    let target = nv12_target(device, output.0, output.1);
    let mut reader = RegionReader::new(device);
    let mut picture = RegionPicture::default();
    let context = device.context();
    // A run that is not paced first draws for 400 ms, so that the GPU clock is high: a run
    // right after a paced run started at a low clock (measured 0.29 ms against 0.14 ms).
    let warm = if paced {
        Duration::ZERO
    } else {
        Duration::from_millis(400)
    };
    let started = Instant::now();
    let mut drawn = 0usize;
    while drawn < WARMUP || started.elapsed() < warm {
        let input = synthetic.next_frame().clone();
        converter
            .blit(&input, source.0, source.1, &target, 0)
            .unwrap();
        drawn += 1;
        if drawn.is_multiple_of(REGION_EVERY) {
            if let Some(area) = region {
                reader.copy(&input, area, Ticks(0)).unwrap();
                read_picture(&mut reader, &mut picture);
            }
            // Wait for the GPU, so the queue does not grow without a limit.
            let fence = query(device, D3D11_QUERY_TIMESTAMP);
            // SAFETY: the query belongs to this device.
            unsafe { context.End(&fence) };
            let _: u64 = query_data(device, &fence);
        }
    }
    // One disjoint query for each frame: the GPU clock may change between paced frames.
    let queries: Vec<[ID3D11Query; 4]> = (0..runs)
        .map(|_| {
            [
                query(device, D3D11_QUERY_TIMESTAMP_DISJOINT),
                query(device, D3D11_QUERY_TIMESTAMP),
                query(device, D3D11_QUERY_TIMESTAMP),
                query(device, D3D11_QUERY_TIMESTAMP),
            ]
        })
        .collect();
    let span = query(device, D3D11_QUERY_TIMESTAMP_DISJOINT);
    let mut copy_frames = Vec::new();
    let mut pictures = 0usize;
    let mut next = Instant::now();
    // SAFETY: the queries belong to this device; Begin and End are paired.
    unsafe { context.Begin(&span) };
    for (frame, [disjoint, start, blitted, end]) in queries.iter().enumerate() {
        next += FRAME;
        let input = synthetic.next_frame().clone();
        // SAFETY: as above.
        unsafe {
            context.Begin(disjoint);
            context.End(start);
        }
        converter
            .blit(&input, source.0, source.1, &target, 0)
            .unwrap();
        // SAFETY: as above.
        unsafe { context.End(blitted) };
        if let Some(area) = region {
            // The recorder reads the copy at the next frame, without a wait.
            if reader.read(&mut picture).unwrap() {
                pictures += 1;
            }
            if frame.is_multiple_of(REGION_EVERY) {
                reader.copy(&input, area, Ticks(frame as i64)).unwrap();
                copy_frames.push(frame);
            }
        }
        // SAFETY: as above.
        unsafe {
            context.End(end);
            context.End(disjoint);
        }
        if paced {
            // SAFETY: submits the queued commands; no wait.
            unsafe { context.Flush() };
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    }
    // SAFETY: as above.
    unsafe { context.End(&span) };
    // (start tick, end tick, frame ms, copy ms) of the frames with a valid GPU clock.
    let times: Vec<Option<(u64, u64, f64, f64)>> = queries
        .iter()
        .map(|[disjoint, start, blitted, end]| {
            let clock: D3D11_QUERY_DATA_TIMESTAMP_DISJOINT = query_data(device, disjoint);
            if clock.Disjoint.as_bool() {
                return None;
            }
            let [s, b, e]: [u64; 3] = [start, blitted, end].map(|q| query_data(device, q));
            let ms = |ticks: u64| ticks as f64 * 1000.0 / clock.Frequency as f64;
            Some((s, e, ms(e - s), ms(e - b)))
        })
        .collect();
    let span_clock: D3D11_QUERY_DATA_TIMESTAMP_DISJOINT = query_data(device, &span);
    let span_mean = match (times.first(), times.last()) {
        (Some(Some(first)), Some(Some(last))) if !span_clock.Disjoint.as_bool() => {
            (last.1 - first.0) as f64 * 1000.0 / span_clock.Frequency as f64 / runs as f64
        }
        _ => f64::NAN,
    };
    let frames: Vec<f64> = times.iter().flatten().map(|t| t.2).collect();
    let copies: Vec<f64> = copy_frames
        .iter()
        .filter_map(|&f| times[f].map(|t| t.3))
        .collect();
    assert!(
        frames.len() >= runs * 9 / 10,
        "only {} of {runs} frames had a valid GPU clock",
        frames.len()
    );
    if region.is_some() {
        assert!(!copies.is_empty(), "no region copy had a valid GPU clock");
        if paced {
            assert_eq!(pictures, copy_frames.len(), "each copy gave its picture");
        }
    }
    PipelineTime {
        frame_mean: frames.iter().sum::<f64>() / frames.len() as f64,
        span_mean,
        copy_mean: if copies.is_empty() {
            0.0
        } else {
            copies.iter().sum::<f64>() / copies.len() as f64
        },
        copies: copies.len(),
        frames: frames.len(),
        pictures,
    }
}

/// Limit 6: with a region copy 2 times each second at 60 blits each second, the mean GPU time
/// for each blit is at most 0.05 ms more than without it.
///
/// The limit is checked on frames that are not paced (the method of `gpu_blit_timing`), in
/// the order without, with, without: the GPU clock stays high, and the 2 runs without the
/// region show the noise. Paced at 60 frames each second the GPU clock drops between frames
/// and the mean of 2 runs without the region differed by 3 times (measured), so the paced run
/// only gives the GPU time of one copy at those clocks and proves that each copy gives its
/// picture at the next frame.
#[test]
#[ignore = "GPU"]
fn gpu_region_pipeline_gpu_time() {
    let device = GpuDevice::new_high_performance().unwrap();
    println!("adapter: {}", device.adapter_name());
    for (source, output, area) in [
        ((2560, 1440), (1600, 900), FEED_1440),
        ((1920, 1080), (1920, 1080), FEED_1080),
    ] {
        let name = format!(
            "{}x{} -> {}x{}, region {}x{}",
            source.0,
            source.1,
            output.0,
            output.1,
            area.width(),
            area.height()
        );
        let before = pipeline_time(&device, source, output, None, false);
        let with = pipeline_time(&device, source, output, Some(area), false);
        let after = pipeline_time(&device, source, output, None, false);
        let without = (before.frame_mean + after.frame_mean) / 2.0;
        let added = with.frame_mean - without;
        let span_added = with.span_mean - (before.span_mean + after.span_mean) / 2.0;
        println!(
            "{name}, not paced: blit mean {:.4} and {:.4} ms without the region, {:.4} ms with it \
             ({} frames, {} copies): +{added:.4} ms for each blit; \
             GPU span for each frame {:.4} / {:.4} / {:.4} ms: +{span_added:.4} ms; \
             one copy alone {:.4} ms",
            before.frame_mean,
            after.frame_mean,
            with.frame_mean,
            with.frames,
            with.copies,
            before.span_mean,
            with.span_mean,
            after.span_mean,
            with.copy_mean,
        );
        let paced = pipeline_time(&device, source, output, Some(area), true);
        println!(
            "{name}, paced at 60 each second: one copy alone {:.4} ms over {} copies \
             ({:.5} ms for each blit at 1 copy in {REGION_EVERY}); {} pictures, each at the next frame",
            paced.copy_mean,
            paced.copies,
            paced.copy_mean / REGION_EVERY as f64,
            paced.pictures,
        );
        assert!(
            added <= 0.05,
            "{name}: the region adds {added:.4} ms for each blit"
        );
        assert!(
            paced.copy_mean / REGION_EVERY as f64 <= 0.05,
            "{name}: one copy {:.4} ms at 60 frames each second is more than 0.05 ms for each blit",
            paced.copy_mean
        );
    }
}
