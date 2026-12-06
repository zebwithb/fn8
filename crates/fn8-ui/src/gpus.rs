//! The GPU list of Settings > Clip (`design/v2/spec.md` section 15.6).
//!
//! fn8 opens no encoder for the list, so the list adds no GPU work. The encoders of a card
//! come from its PCI vendor and its name, with the facts of `docs/PLAN.md` section 5.4 and
//! `docs/workplan/WP-H1.md`:
//!
//! - NVIDIA: NVENC H.264 on each card; AV1 from the RTX 40 series (Ada) on.
//! - AMD: AMF H.264 on VCN 2.0 and later; AV1 on VCN 4.0 and 5.0 (RX 7000, RX 9000 and the
//!   Radeon 700M and 800M graphics of the Ryzen processors). RX 6300 to 6500 (Navi 24) have no
//!   encoder.
//! - Each other vendor (Intel): none. Intel QSV is not in this version.
//!
//! The encoder line of the recorder (`Status.encoder`) is the measured answer for the card that
//! records, so it wins over the name rule for that card: `(no AV1)` means H.264 only, an
//! `av1_*` encoder means AV1.

use fn8_types::budget::NO_AV1_MARK;
use fn8_types::ipc::Status;

use crate::types::GpuInfo;

/// PCI vendor ID of NVIDIA.
const NVIDIA: u32 = 0x10DE;
/// PCI vendor ID of AMD.
const AMD: u32 = 0x1002;

/// Parts of an NVIDIA name (lower case) of a card with an AV1 encoder: Ada and Blackwell.
const NVIDIA_AV1: [&str; 4] = ["rtx 40", "rtx 50", " ada", "rtx pro"];
/// Parts of an AMD name (lower case) of a card with no encoder: Navi 24.
const AMD_NONE: [&str; 3] = ["rx 6300", "rx 6400", "rx 6500"];
/// Parts of an AMD name (lower case) of a card with an AV1 encoder: VCN 4.0 and 5.0.
const AMD_AV1: [&str; 10] = [
    "rx 7", "rx 9", "740m", "760m", "780m", "880m", "890m", "8040s", "8050s", "8060s",
];

/// The encoders of a card from its vendor and its name: `(h264, av1)`.
pub fn encoders(vendor_id: u32, name: &str) -> (bool, bool) {
    let name = name.to_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    match vendor_id {
        NVIDIA => (true, has(&NVIDIA_AV1)),
        AMD if has(&AMD_NONE) => (false, false),
        AMD => (true, has(&AMD_AV1)),
        _ => (false, false),
    }
}

/// The GPU list: one [`GpuInfo`] for each adapter `(description, PCI vendor ID)`, in the order
/// of `adapters` (high-performance order). `chosen` is `advanced.gpu` while Advanced mode is
/// on. The card that records is `chosen` when it is in the list, else the first card with an
/// encoder; the encoder line of `status` sets its encoders.
pub fn gpu_list(
    adapters: &[(String, u32)],
    chosen: Option<&str>,
    status: Option<&Status>,
) -> Vec<GpuInfo> {
    let mut list: Vec<GpuInfo> = adapters
        .iter()
        .map(|(name, vendor)| {
            let (h264, av1) = encoders(*vendor, name);
            GpuInfo {
                name: name.clone(),
                h264,
                av1,
            }
        })
        .collect();
    let recording = chosen
        .and_then(|name| {
            list.iter()
                .position(|gpu| gpu.name.trim().eq_ignore_ascii_case(name.trim()))
        })
        .or_else(|| list.iter().position(|gpu| gpu.h264));
    let line = status.map(|s| s.encoder.as_str()).unwrap_or("");
    if let Some(gpu) = recording.and_then(|index| list.get_mut(index)) {
        if line.contains(NO_AV1_MARK) {
            (gpu.h264, gpu.av1) = (true, false);
        } else if line.starts_with("av1_") {
            (gpu.h264, gpu.av1) = (true, true);
        }
    }
    list
}

/// The invented cards of the mock backend and the fixture `gpus.json`: the mockup
/// `settings-advanced-gpu.html`.
pub fn sample_gpus() -> Vec<GpuInfo> {
    gpu_list(
        &[
            ("NVIDIA GeForce RTX 4070".into(), NVIDIA),
            ("AMD Radeon RX 7800 XT".into(), AMD),
            ("AMD Radeon RX 6600".into(), AMD),
            ("Intel UHD Graphics 770".into(), 0x8086),
        ],
        None,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vendor_and_the_name_give_the_encoders() {
        let rows = [
            (NVIDIA, "NVIDIA GeForce RTX 4070", (true, true)),
            (NVIDIA, "NVIDIA GeForce RTX 5090", (true, true)),
            (NVIDIA, "NVIDIA RTX 2000 Ada Generation", (true, true)),
            (NVIDIA, "NVIDIA GeForce RTX 3080", (true, false)),
            (NVIDIA, "NVIDIA GeForce GTX 1660 SUPER", (true, false)),
            (AMD, "AMD Radeon RX 7800 XT", (true, true)),
            (AMD, "AMD Radeon RX 9070 XT", (true, true)),
            (AMD, "AMD Radeon 780M Graphics", (true, true)),
            (AMD, "AMD Radeon RX 6600", (true, false)),
            (AMD, "AMD Radeon RX 5700 XT", (true, false)),
            (AMD, "AMD Radeon RX 6500 XT", (false, false)),
            (AMD, "AMD Radeon RX 6400", (false, false)),
            (0x8086, "Intel UHD Graphics 770", (false, false)),
        ];
        for (vendor, name, expected) in rows {
            assert_eq!(encoders(vendor, name), expected, "{name}");
        }
    }

    #[test]
    fn the_encoder_line_of_the_recorder_wins_for_the_card_that_records() {
        let adapters = [
            ("NVIDIA GeForce RTX 4070".to_owned(), NVIDIA),
            ("AMD Radeon RX 7800 XT".to_owned(), AMD),
        ];
        let status = |encoder: &str| Status {
            encoder: encoder.into(),
            ..Status::default()
        };
        // Auto: the first card with an encoder records.
        let no_av1 = status("h264_nvenc (no AV1) 1600x900 60 fps 4.94 Mbps");
        let list = gpu_list(&adapters, None, Some(&no_av1));
        assert_eq!((list[0].h264, list[0].av1), (true, false));
        assert_eq!((list[1].h264, list[1].av1), (true, true));
        // A chosen card: its line, case and spaces of the name do not matter.
        let amd = status("h264_amf (no AV1) 1920x1080 60 fps 4.94 Mbps");
        let list = gpu_list(&adapters, Some(" amd radeon rx 7800 xt"), Some(&amd));
        assert_eq!((list[0].h264, list[0].av1), (true, true));
        assert_eq!((list[1].h264, list[1].av1), (true, false));
        // An older NVIDIA name with an AV1 line: the line wins.
        let old = [("NVIDIA GeForce RTX 3080".to_owned(), NVIDIA)];
        let list = gpu_list(
            &old,
            None,
            Some(&status("av1_nvenc 1920x1080 60 fps 4.94 Mbps")),
        );
        assert!(list[0].av1);
        // No status: the name rule only.
        assert!(!gpu_list(&old, None, None)[0].av1);
    }

    #[test]
    fn the_samples_have_each_encoder_state() {
        let encoders: Vec<(bool, bool)> = sample_gpus().iter().map(|g| (g.h264, g.av1)).collect();
        assert_eq!(
            encoders,
            [(true, true), (true, true), (true, false), (false, false)]
        );
    }
}
