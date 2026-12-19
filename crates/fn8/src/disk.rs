//! The free space of the drive of the clip folder (`docs/workplan/WP-MD2.md`): the low-disk
//! warning and the save guard.
//!
//! - [`DiskWatch`] reads the free space every [`CHECK_EVERY`] while a buffer runs, at the
//!   start of each buffer, and right before each save (F8 and the highlights). The result is
//!   `Status.disk`.
//! - `fn8_types::ipc::DiskState::of`: `full` when the free space is under the expected clip
//!   size plus 500 MB, else `low` under 5 GB, else `ok` (the export queue of the app uses the
//!   same rule). The expected size is the size limit, or the bytes in the ring when no limit
//!   applies ([`expected_clip_bytes`]).
//! - [`DiskWatch::before_save`] refuses a save in the state `full`: the save does not start
//!   and no file exists. A save in the state `low` runs.
//!
//! [`FreeSpace`] is the source of the free bytes: [`SystemFreeSpace`] (Windows), or
//! [`FixedFreeSpace`] for the test flag `--test-free-mb`.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fn8_types::ipc::{DISK_FULL_MARGIN, DISK_LOW_BELOW, DiskState, DiskStatus};

/// The interval of the check while a buffer runs.
pub const CHECK_EVERY: Duration = Duration::from_secs(30);
/// A new read with the same state changes `Status.disk.free_bytes` only by this much or more:
/// the app shows 0.1 GB steps, and the status does not go to the app after each read.
pub const SHOWN_STEP: u64 = 100_000_000;

/// The expected size of the next clip: the size limit, or `ring_bytes` (the bytes in the
/// ring) when no limit applies.
pub fn expected_clip_bytes(limit_bytes: Option<u64>, ring_bytes: usize) -> u64 {
    limit_bytes.unwrap_or(ring_bytes as u64)
}

/// Bytes as GB with 2 decimals for the log, for example `3.20 GB`.
pub fn gb(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / 1e9)
}

/// The source of the free bytes of a drive.
pub trait FreeSpace {
    /// The bytes free for this user on the drive of `folder`. The folder need not exist yet.
    fn free_bytes(&mut self, folder: &Path) -> io::Result<u64>;
}

/// The free bytes from Windows (`GetDiskFreeSpaceExW`) for the nearest folder of `folder`
/// that exists.
#[cfg(windows)]
#[derive(Debug, Default)]
pub struct SystemFreeSpace {
    /// The UTF-16 path of the last read, kept so a read makes no allocation.
    wide: Vec<u16>,
}

#[cfg(windows)]
impl FreeSpace for SystemFreeSpace {
    fn free_bytes(&mut self, folder: &Path) -> io::Result<u64> {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        use windows::core::PCWSTR;

        // A clip folder that fn8 did not make yet: the drive of its nearest parent.
        let existing = folder
            .ancestors()
            .find(|path| path.is_dir())
            .unwrap_or(folder);
        self.wide.clear();
        self.wide.extend(existing.as_os_str().encode_wide());
        self.wide.push(0);
        let mut free = 0u64;
        // SAFETY: `self.wide` is a NUL-terminated path that lives for the call; `free` is a
        // valid output location, and the 2 other outputs are optional.
        unsafe { GetDiskFreeSpaceExW(PCWSTR(self.wide.as_ptr()), Some(&mut free), None, None) }
            .map_err(io::Error::other)?;
        Ok(free)
    }
}

/// A drive with a fixed count of free bytes: the test flag `--test-free-mb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedFreeSpace(pub u64);

impl FreeSpace for FixedFreeSpace {
    fn free_bytes(&mut self, _folder: &Path) -> io::Result<u64> {
        Ok(self.0)
    }
}

/// What [`DiskWatch::before_save`] decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveCheck {
    /// The clip fits: the save starts.
    Fits,
    /// The state is `full`: no save, no file. `free_bytes`: the free bytes of the read.
    Full { free_bytes: u64 },
}

/// The free space of the drive of the clip folder, read at the times of the module doc.
pub struct DiskWatch {
    source: Box<dyn FreeSpace>,
    folder: PathBuf,
    status: DiskStatus,
    /// The next 30 s check, while a buffer runs.
    next_check: Option<Instant>,
    /// The last read failed: its warning is in the log (once until a read works again).
    failed: bool,
}

impl DiskWatch {
    /// A watch of the drive of `folder` (the clip folder) that reads `source`. No check runs
    /// until [`DiskWatch::start`].
    pub fn new(source: Box<dyn FreeSpace>, folder: PathBuf) -> Self {
        Self {
            source,
            folder,
            status: DiskStatus::default(),
            next_check: None,
            failed: false,
        }
    }

    /// `Status.disk`: the last read.
    pub fn status(&self) -> DiskStatus {
        self.status
    }

    /// The time of the next 30 s check, or `None` while no buffer runs.
    pub fn next_check(&self) -> Option<Instant> {
        self.next_check
    }

    /// A buffer starts at `now`: the first check is due at once, then every [`CHECK_EVERY`].
    pub fn start(&mut self, now: Instant) {
        self.next_check = Some(now);
    }

    /// No buffer runs: no 30 s check. `Status.disk` keeps the last read.
    pub fn stop(&mut self) {
        self.next_check = None;
    }

    /// A new clip folder (config reload). While a buffer runs, the next check is due at once.
    pub fn set_folder(&mut self, folder: PathBuf, now: Instant) {
        self.folder = folder;
        if self.next_check.is_some() {
            self.next_check = Some(now);
        }
    }

    /// True when the 30 s check is due at `now`.
    pub fn due(&self, now: Instant) -> bool {
        self.next_check.is_some_and(|at| now >= at)
    }

    /// The 30 s check at `now` for a clip of about `expected_clip` bytes. Returns the log line
    /// when the state changed.
    pub fn check(&mut self, now: Instant, expected_clip: u64) -> Option<String> {
        self.next_check = Some(now + CHECK_EVERY);
        let before = self.status.state;
        self.read(expected_clip)?;
        (self.status.state != before).then(|| self.line(expected_clip))
    }

    /// The check right before a save of a clip of about `expected_clip` bytes. A read that
    /// fails lets the save start: the save itself then reports its error.
    pub fn before_save(&mut self, expected_clip: u64) -> SaveCheck {
        match self.read(expected_clip) {
            Some(free_bytes) if self.status.state == DiskState::Full => {
                SaveCheck::Full { free_bytes }
            }
            _ => SaveCheck::Fits,
        }
    }

    /// The log line of the state: `Disk low: 3.20 GB free on the drive of the clip folder.`
    pub fn line(&self, expected_clip: u64) -> String {
        let free = gb(self.status.free_bytes);
        match self.status.state {
            DiskState::Ok => format!("Disk ok: {free} free on the drive of the clip folder."),
            DiskState::Low => format!(
                "Disk low: {free} free on the drive of the clip folder (under {}).",
                gb(DISK_LOW_BELOW)
            ),
            DiskState::Full => format!(
                "Disk full: {free} free on the drive of the clip folder; a clip needs about {} plus {}. fn8 saves no clip until there is room.",
                gb(expected_clip),
                gb(DISK_FULL_MARGIN)
            ),
        }
    }

    /// Reads the free bytes and updates the status. Returns the free bytes, or `None` when the
    /// read failed (the status stays).
    fn read(&mut self, expected_clip: u64) -> Option<u64> {
        let free = match self.source.free_bytes(&self.folder) {
            Ok(free) => free,
            Err(err) => {
                if !std::mem::replace(&mut self.failed, true) {
                    tracing::warn!(
                        "cannot read the free space of the drive of {}: {err}",
                        self.folder.display()
                    );
                }
                return None;
            }
        };
        self.failed = false;
        let state = DiskState::of(free, expected_clip);
        if state != self.status.state || self.status.free_bytes.abs_diff(free) >= SHOWN_STEP {
            self.status = DiskStatus {
                state,
                free_bytes: free,
            };
        }
        Some(free)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    /// A drive whose free bytes the test sets, and the count of the reads. `None`: the read
    /// fails.
    #[derive(Clone, Default)]
    struct FakeDrive {
        free: Rc<Cell<Option<u64>>>,
        reads: Rc<Cell<u32>>,
    }

    impl FakeDrive {
        fn with(free: u64) -> Self {
            let drive = Self::default();
            drive.free.set(Some(free));
            drive
        }
    }

    impl FreeSpace for FakeDrive {
        fn free_bytes(&mut self, _folder: &Path) -> io::Result<u64> {
            self.reads.set(self.reads.get() + 1);
            self.free
                .get()
                .ok_or_else(|| io::Error::other("the drive is gone"))
        }
    }

    const MB: u64 = 1_000_000;
    const LIMIT: u64 = 20 * MB;
    const FULL_MARGIN: u64 = DISK_FULL_MARGIN;
    const LOW_BELOW: u64 = DISK_LOW_BELOW;
    fn of(free_bytes: u64, expected_clip: u64) -> DiskState {
        DiskState::of(free_bytes, expected_clip)
    }

    #[test]
    fn the_3_states_and_their_limits() {
        // `full`: under the clip plus 500 MB.
        assert_eq!(of(0, LIMIT), DiskState::Full);
        assert_eq!(of(LIMIT + FULL_MARGIN - 1, LIMIT), DiskState::Full);
        // At the clip plus 500 MB: `low`, the save runs.
        assert_eq!(of(LIMIT + FULL_MARGIN, LIMIT), DiskState::Low);
        assert_eq!(of(LOW_BELOW - 1, LIMIT), DiskState::Low);
        // 5 GB and more: `ok`.
        assert_eq!(of(LOW_BELOW, LIMIT), DiskState::Ok);
        assert_eq!(of(u64::MAX, LIMIT), DiskState::Ok);
        // A clip larger than 4.5 GB is `full` before it is `low`.
        assert_eq!(of(LOW_BELOW, 4_600 * MB), DiskState::Full);
        assert_eq!(of(5_200 * MB, 4_600 * MB), DiskState::Ok);
        // No overflow for an absurd clip.
        assert_eq!(of(u64::MAX - 1, u64::MAX), DiskState::Full);

        // The expected size: the limit, else the bytes in the ring.
        assert_eq!(expected_clip_bytes(Some(LIMIT), 900_000_000), LIMIT);
        assert_eq!(expected_clip_bytes(None, 900_000_000), 900 * MB);
    }

    #[test]
    fn a_full_drive_refuses_the_save_and_a_low_drive_lets_it_run() {
        let drive = FakeDrive::with(LIMIT + FULL_MARGIN - 1);
        let mut watch = DiskWatch::new(Box::new(drive.clone()), "clips".into());
        assert_eq!(
            watch.before_save(LIMIT),
            SaveCheck::Full {
                free_bytes: LIMIT + FULL_MARGIN - 1
            }
        );
        assert_eq!(watch.status().state, DiskState::Full);

        drive.free.set(Some(LIMIT + FULL_MARGIN));
        assert_eq!(watch.before_save(LIMIT), SaveCheck::Fits);
        assert_eq!(watch.status().state, DiskState::Low);

        drive.free.set(Some(LOW_BELOW));
        assert_eq!(watch.before_save(LIMIT), SaveCheck::Fits);
        assert_eq!(watch.status().state, DiskState::Ok);

        // A read that fails lets the save start and keeps the status.
        drive.free.set(None);
        assert_eq!(watch.before_save(LIMIT), SaveCheck::Fits);
        assert_eq!(watch.status().state, DiskState::Ok);
        // Each save reads the drive once.
        assert_eq!(drive.reads.get(), 4);
    }

    #[test]
    fn the_check_runs_every_30_s_while_a_buffer_runs_and_reports_each_state_change() {
        let drive = FakeDrive::with(80_000 * MB);
        let mut watch = DiskWatch::new(Box::new(drive.clone()), "clips".into());
        let t0 = Instant::now();
        // No buffer: no check.
        assert_eq!(watch.next_check(), None);
        assert!(!watch.due(t0 + CHECK_EVERY * 10));

        // A buffer starts: the first check is due at once. The state stays `ok`: no line.
        watch.start(t0);
        assert!(watch.due(t0));
        assert_eq!(watch.check(t0, LIMIT), None);
        assert_eq!(
            watch.status(),
            DiskStatus {
                state: DiskState::Ok,
                free_bytes: 80_000 * MB
            }
        );
        assert_eq!(watch.next_check(), Some(t0 + CHECK_EVERY));
        assert!(!watch.due(t0 + CHECK_EVERY - Duration::from_millis(1)));
        assert!(watch.due(t0 + CHECK_EVERY));

        // The drive fills: `low` changes the status at once, with a line.
        drive.free.set(Some(3_200 * MB));
        let line = watch.check(t0 + CHECK_EVERY, LIMIT).unwrap();
        assert_eq!(
            line,
            "Disk low: 3.20 GB free on the drive of the clip folder (under 5.00 GB)."
        );
        assert_eq!(
            watch.status(),
            DiskStatus {
                state: DiskState::Low,
                free_bytes: 3_200 * MB
            }
        );

        // A small change in the same state does not change the status (no message to the app).
        drive.free.set(Some(3_150 * MB));
        assert_eq!(watch.check(t0 + CHECK_EVERY * 2, LIMIT), None);
        assert_eq!(watch.status().free_bytes, 3_200 * MB);
        // A change of 100 MB does, with no line.
        drive.free.set(Some(3_100 * MB));
        assert_eq!(watch.check(t0 + CHECK_EVERY * 3, LIMIT), None);
        assert_eq!(watch.status().free_bytes, 3_100 * MB);

        // `full`, then room again.
        drive.free.set(Some(400 * MB));
        let line = watch.check(t0 + CHECK_EVERY * 4, LIMIT).unwrap();
        assert!(line.starts_with("Disk full: 0.40 GB free"), "{line}");
        assert_eq!(watch.status().state, DiskState::Full);
        drive.free.set(Some(60_000 * MB));
        let line = watch.check(t0 + CHECK_EVERY * 5, LIMIT).unwrap();
        assert_eq!(
            line,
            "Disk ok: 60.00 GB free on the drive of the clip folder."
        );

        // A new clip folder makes the check due at once; the stop ends the checks and keeps
        // the last read.
        watch.set_folder("D:/clips".into(), t0 + CHECK_EVERY * 5);
        assert!(watch.due(t0 + CHECK_EVERY * 5));
        watch.stop();
        assert!(!watch.due(t0 + CHECK_EVERY * 100));
        assert_eq!(watch.status().state, DiskState::Ok);
        watch.set_folder("E:/clips".into(), t0);
        assert_eq!(watch.next_check(), None);
        assert_eq!(drive.reads.get(), 6);
    }

    /// Acceptance: the 30 s check costs under 0.01 % of one core, so one check takes under
    /// 3 ms of CPU time. The loop measures 1,000 real reads of the drive of a temp folder; the
    /// wall time of one thread bounds its CPU time.
    #[cfg(windows)]
    #[test]
    fn the_30_s_check_costs_under_0_01_percent_of_one_core() {
        let dir = std::env::temp_dir();
        let mut watch = DiskWatch::new(Box::new(SystemFreeSpace::default()), dir);
        let t0 = Instant::now();
        watch.start(t0);
        let start = Instant::now();
        for i in 0..1_000u32 {
            watch.check(t0 + CHECK_EVERY * i, LIMIT);
        }
        let per_check = start.elapsed() / 1_000;
        assert!(watch.status().free_bytes > 0, "the read works");
        let budget = CHECK_EVERY.mul_f64(0.0001);
        assert!(
            per_check < budget,
            "one check took {per_check:?}, the budget is {budget:?}"
        );
        println!("one disk check: {per_check:?} (budget {budget:?})");
    }
}
