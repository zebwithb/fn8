//! Live screen capture through the whole video pipeline. It records the primary monitor, so it
//! runs only when `FN8_ALLOW_LIVE_CAPTURE=1` is set (`docs/workplan/COMMON.md` section 2).
//! Without it the test prints a note and checks nothing.
#![cfg(windows)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use fn8_capture::{CaptureTarget, GpuDevice};
use fn8_encode::{EncoderFamily, EncoderSettings, RateControl, VideoPipeline};
use fn8_types::budget::{OutputRule, pick_output};
use fn8_types::config::EncodeProfile;
use fn8_types::media::{Packet, PacketSink};

#[derive(Default)]
struct VecSink(Mutex<Vec<Packet>>);

impl PacketSink for VecSink {
    fn push(&self, packet: Packet) {
        self.0.lock().unwrap().push(packet);
    }
}

#[test]
#[ignore = "live screen capture"]
fn live_pipeline_primary_monitor() {
    if std::env::var("FN8_ALLOW_LIVE_CAPTURE").as_deref() != Ok("1") {
        eprintln!("live_pipeline_primary_monitor: not run, FN8_ALLOW_LIVE_CAPTURE is not 1");
        return;
    }
    let device = GpuDevice::new_high_performance().unwrap();
    let target = CaptureTarget::primary_monitor();
    let (width, height) = target.source_size().unwrap();
    let bitrate = 4_938_666;
    let settings = EncoderSettings::new(
        EncoderFamily::for_vendor(device.vendor_id()).expect("an NVIDIA or AMD GPU"),
        pick_output(
            width,
            height,
            bitrate,
            OutputRule::auto(60),
            EncodeProfile::Classic.encoding(true),
        ),
        RateControl::Bitrate(bitrate),
    );
    let sink = Arc::new(VecSink::default());
    let pipeline = VideoPipeline::start(&device, target, true, &settings, sink.clone()).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let stats = pipeline.stop().unwrap();
    println!("{stats:?}");

    let packets = sink.0.lock().unwrap();
    // 3 s at 60 fps; the first ticks before the first frame produce no packet.
    assert!(packets.len() >= 150, "{} packets", packets.len());
    assert_eq!(
        packets.len() as u64,
        stats.frames_encoded + stats.frames_repeated
    );
    assert!(packets[0].keyframe);
    assert!(
        packets
            .windows(2)
            .all(|w| w[1].pts > w[0].pts && w[1].time > w[0].time),
        "pts and time increase"
    );
    assert!(stats.frames_encoded >= 1);
    assert!(
        stats.ticks_missed < 10,
        "{} ticks missed",
        stats.ticks_missed
    );
}
