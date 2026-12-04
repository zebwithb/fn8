//! Throwaway diagnostic: where does a game's sound go, and does process loopback hear it?
//!
//! `cargo run -p fn8-audio --example audio_probe -- <game pid> [seconds]`
//! Opens no microphone and renders nothing. Prints audio sessions per render device and the
//! level of process loopback and of each render device's loopback.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use std::time::{Duration, Instant};
    use wasapi::*;

    let mut args = std::env::args().skip(1);
    let pid: u32 = args
        .next()
        .and_then(|a| a.parse().ok())
        .expect("usage: audio_probe <pid> [seconds]");
    let secs: u64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(3);
    initialize_mta().ok().unwrap();

    let enumerator = DeviceEnumerator::new().unwrap();
    let default_id = enumerator
        .get_default_device(Direction::Render)
        .unwrap()
        .get_id()
        .unwrap();
    let devices = enumerator.get_device_collection(Direction::Render).unwrap();
    let mut render = Vec::new();
    for i in 0..devices.get_nbr_devices().unwrap() {
        let dev = devices.get_device_at_index(i).unwrap();
        let name = dev.get_friendlyname().unwrap_or_default();
        let id = dev.get_id().unwrap_or_default();
        println!(
            "render device {i}: {name}{}",
            if id == default_id { "  [DEFAULT]" } else { "" }
        );
        if let Ok(mgr) = dev.get_iaudiosessionmanager()
            && let Ok(sessions) = mgr.get_audiosessionenumerator()
        {
            for s in 0..sessions.get_count().unwrap_or(0) {
                if let Ok(ctl) = sessions.get_session(s) {
                    let spid = ctl.get_process_id().unwrap_or(0);
                    let state = ctl
                        .get_state()
                        .map(|st| format!("{st:?}"))
                        .unwrap_or_default();
                    let exe = process_name(spid);
                    if state != "Expired" && spid != 0 {
                        println!("    session pid {spid} ({exe}) {state}");
                    }
                }
            }
        }
        render.push((name, dev));
    }

    let format = WaveFormat::new(32, 32, SampleType::Float, 48000, 2, None);
    let measure = |mut client: AudioClient, label: &str| {
        let mode = StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: 0,
        };
        if let Err(e) = client.initialize_client(&format, Direction::Capture, mode, None) {
            println!("{label}: init failed: {e}");
            return;
        }
        let event = client.set_get_eventhandle().unwrap();
        let capture = client.get_audiocaptureclient().unwrap();
        client.start_stream().unwrap();
        let (mut sumsq, mut n, mut peak, mut packets, mut silent) = (0f64, 0u64, 0f32, 0u32, 0u32);
        let mut buf = vec![0u8; 48000 * 8];
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(secs) {
            let _ = event.wait_for_event(100);
            while let Ok(Some(frames)) = capture.get_next_packet_size() {
                if frames == 0 {
                    break;
                }
                let need = frames as usize * 8;
                if buf.len() < need {
                    buf.resize(need, 0);
                }
                let Ok((got, info)) = capture.read_from_device(&mut buf[..need]) else {
                    break;
                };
                packets += 1;
                if info.flags.silent {
                    silent += 1;
                }
                for c in buf[..got as usize * 8].as_chunks::<4>().0 {
                    let v = f32::from_le_bytes(*c);
                    sumsq += f64::from(v) * f64::from(v);
                    n += 1;
                    peak = peak.max(v.abs());
                }
            }
        }
        let _ = client.stop_stream();
        let rms = if n > 0 {
            (sumsq / n as f64).sqrt()
        } else {
            0.0
        };
        let db = |x: f64| {
            if x > 0.0 {
                20.0 * x.log10()
            } else {
                f64::NEG_INFINITY
            }
        };
        println!(
            "{label}: packets {packets} (silent flag {silent}), frames {}, RMS {:.1} dBFS, peak {:.1} dBFS",
            n / 2,
            db(rms),
            db(f64::from(peak))
        );
    };

    match AudioClient::new_application_loopback_client(pid, true) {
        Ok(c) => measure(
            c,
            &format!("process loopback pid {pid} ({})", process_name(pid)),
        ),
        Err(e) => println!("process loopback pid {pid}: {e}"),
    }
    for (name, dev) in &render {
        if let Ok(c) = dev.get_iaudioclient() {
            measure(c, &format!("device loopback '{name}'"));
        }
    }

    fn process_name(pid: u32) -> String {
        fn8_audio::list_running_processes()
            .ok()
            .and_then(|list| list.into_iter().find(|p| p.pid == pid).map(|p| p.exe))
            .unwrap_or_else(|| "?".into())
    }
}
