//! The bar of a low or full drive (WP-MD2, `ui/src/lib/disk.ts`).
//!
//! The recorder reads the free space of the drive of the clip folder (`Status::disk`). Under
//! 5 GB free the bar warns; under the next clip plus 500 MB fn8 saves no clip, and the bar is an
//! error.

use fn8_types::ipc::{DiskState, Status};

use crate::format::gb;

/// Severity kind of the disk info bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskBarKind {
    /// Drive has under 5 GB free (`Disk low`).
    Warning,
    /// Drive has too little space to save a clip (`Disk full`).
    Error,
}

/// What the low-disk or full-disk bar shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskBarView {
    /// Info bar severity.
    pub kind: DiskBarKind,
    /// Short 2-word title: `"Disk low"` or `"Disk full"`.
    pub title: &'static str,
    /// Free space formatted in gigabytes, for example `"3.2 GB"`.
    pub detail: String,
    /// One-sentence tooltip explanation.
    pub tip: &'static str,
}

/// The bar for the recorder status, or `None` when the drive has room or the recorder is absent.
pub fn disk_bar(status: Option<&Status>) -> Option<DiskBarView> {
    let disk = status?.disk;
    if disk.state == DiskState::Ok {
        return None;
    }
    let detail = format!("{} GB", gb(disk.free_bytes));
    match disk.state {
        DiskState::Ok => None,
        DiskState::Low => Some(DiskBarView {
            kind: DiskBarKind::Warning,
            title: "Disk low",
            detail,
            tip: "The clip folder has under 5 GB free, so free some space soon.",
        }),
        DiskState::Full => Some(DiskBarView {
            kind: DiskBarKind::Error,
            title: "Disk full",
            detail,
            tip: "fn8 saves no clip until the clip folder has room again.",
        }),
    }
}

#[cfg(test)]
mod tests {
    use fn8_types::ipc::DiskStatus;

    use super::*;

    fn with_disk(state: DiskState, free_bytes: u64) -> Status {
        Status {
            disk: DiskStatus { state, free_bytes },
            ..Status::default()
        }
    }

    #[test]
    fn a_drive_with_room_no_recorder_and_an_older_recorder_show_no_bar() {
        assert_eq!(
            disk_bar(Some(&with_disk(DiskState::Ok, 412_300_000_000))),
            None
        );
        assert_eq!(disk_bar(None), None);
        // An older recorder sends no `disk` field, which deserializes as `DiskState::Ok`.
        assert_eq!(disk_bar(Some(&Status::default())), None);
    }

    #[test]
    fn low_is_a_warning_and_full_is_an_error_each_with_the_free_space_in_gb() {
        assert_eq!(
            disk_bar(Some(&with_disk(DiskState::Low, 3_200_000_000))),
            Some(DiskBarView {
                kind: DiskBarKind::Warning,
                title: "Disk low",
                detail: "3.2 GB".into(),
                tip: "The clip folder has under 5 GB free, so free some space soon.",
            })
        );
        let full = disk_bar(Some(&with_disk(DiskState::Full, 412_000_000))).unwrap();
        assert_eq!(full.kind, DiskBarKind::Error);
        assert_eq!(full.title, "Disk full");
        assert_eq!(full.detail, "0.4 GB");
        assert_eq!(
            full.tip,
            "fn8 saves no clip until the clip folder has room again."
        );
    }
}
