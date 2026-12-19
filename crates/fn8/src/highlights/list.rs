//! The list `Highlights` after an automatic save (WP-AC7, part 4): the replace (spec 20.3,
//! rules 6 to 8), the cap (spec 20.5), and the label of an F8 clip, on a thread of their
//! own (`fn8-highlights-list`).
//!
//! The order after each automatic save that is whole (spec 20.15, decision 16): the save
//! thread wrote the file and its row (`Library::add_highlight`); this thread then calls
//! `Library::replace_highlights`, then `Library::enforce_highlights_cap`, then tells the main
//! loop. It runs at the normal priority, not in the background mode: a thread in background
//! mode that holds the lock of the index could hold back the index write of an F8 save. It is
//! not the save thread, so an F8 press during a slow cap starts its save at once.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Context;
use crossbeam_channel::Sender;
use fn8_highlights::{LEAD, ListedClip, Switches, replaced};
use fn8_library::{Library, Recycler, TrashRecycler};
use fn8_types::highlight::{HighlightLabel, HighlightMark};

use crate::highlights::auto::SavedHighlight;
use crate::out::say;

/// The clips of the list `Highlights` that this run saved, for the replace. A clip of an
/// earlier run is never replaced: the capture times are valid only inside one run.
#[derive(Debug, Default)]
pub struct ListBook {
    clips: Vec<SavedHighlight>,
}

/// What the replace and the cap did after one automatic save.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    /// The older clips that the new clip replaced: deleted for good.
    pub replaced: Vec<PathBuf>,
    /// The oldest clips of the list that went to the Recycle Bin for the cap.
    pub expired: Vec<PathBuf>,
    /// Why the replace or the cap stopped, or `None`.
    pub error: Option<String>,
}

impl ListBook {
    /// The replace, then the cap, after the save of `clip` (its file and its row are whole).
    /// `switches`: the switches of the settings at the save. `cap`: the cap in bytes at the
    /// save (`HighlightsConfig::cap`).
    pub fn add(
        &mut self,
        library: &Library,
        recycler: &dyn Recycler,
        clip: SavedHighlight,
        switches: &Switches,
        cap: u64,
    ) -> Listed {
        let mut listed = Listed::default();
        let new = ListedClip {
            start: clip.start,
            label: clip.label,
            highlights: &clip.highlights,
            touched: false,
        };
        let older: Vec<ListedClip> = self
            .clips
            .iter()
            .map(|old| ListedClip {
                start: old.start,
                label: old.label,
                highlights: &old.highlights,
                touched: false,
            })
            .collect();
        let candidates: Vec<PathBuf> = replaced(&new, &older, switches)
            .into_iter()
            .map(|i| self.clips[i].path.clone())
            .collect();
        // The library is the guard: a clip that it does not delete (touched, kept, a death)
        // stays.
        match library.replace_highlights(&clip.path, &candidates) {
            Ok(deleted) => listed.replaced = deleted,
            Err(e) => listed.error = Some(format!("the replace failed: {e}")),
        }
        if listed.error.is_none() {
            match library.enforce_highlights_cap(cap, recycler) {
                Ok(expired) => listed.expired = expired,
                Err(e) => listed.error = Some(format!("the cap failed: {e}")),
            }
        }
        let gone = |path: &Path| {
            listed
                .replaced
                .iter()
                .chain(&listed.expired)
                .any(|p| p == path)
        };
        // A later clip starts after this clip, so it can replace only a clip whose first
        // highlight is `LEAD` or more after the start of this clip.
        let horizon = clip.start + LEAD;
        self.clips.retain(|old| {
            !gone(&old.path) && old.highlights.iter().map(|h| h.at).min() >= Some(horizon)
        });
        if !gone(&clip.path) {
            self.clips.push(clip);
        }
        listed
    }
}

/// The Recycle Bin of Windows (`fn8_library::TrashRecycler`). The crate `trash` needs COM on
/// the calling thread and panics when it cannot have it: this recycler turns such a panic
/// into an error, so the clip stays and the list thread runs on.
#[derive(Clone, Copy, Debug, Default)]
pub struct RecycleBin;

impl Recycler for RecycleBin {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        std::panic::catch_unwind(|| TrashRecycler.recycle(path)).unwrap_or_else(|_| {
            Err(io::Error::other(
                "the Recycle Bin call failed (no COM on this thread)",
            ))
        })
    }
}

/// A job of the list thread.
#[derive(Debug)]
pub enum ListJob {
    /// An automatic save is whole: the replace, then the cap.
    Added {
        /// The index of the clip folder of the save.
        library: Arc<Library>,
        /// The new clip.
        clip: SavedHighlight,
        /// The switches at the save.
        switches: Switches,
        /// The cap in bytes at the save.
        cap: u64,
    },
    /// The label and the marks of an F8 clip (spec 20.3, "F8 and a highlight", rule 3).
    Label {
        /// The index of the clip folder of the save.
        library: Arc<Library>,
        /// The F8 clip.
        path: PathBuf,
        /// Its label.
        label: HighlightLabel,
        /// Its marks.
        marks: Vec<HighlightMark>,
    },
}

/// An automatic save that the list thread finished: `Event::HighlightSaved`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListDone {
    /// The new clip.
    pub path: PathBuf,
    /// Its size.
    pub bytes: u64,
    /// The clips that it replaced.
    pub replaced: Vec<PathBuf>,
    /// The count of the clips that went to the Recycle Bin for the cap.
    pub expired: u32,
}

/// The list thread.
pub struct ListThread {
    jobs: Option<Sender<ListJob>>,
    thread: Option<JoinHandle<()>>,
}

impl ListThread {
    /// Starts the thread `fn8-highlights-list` with `recycler` for the cap. `done` gets each
    /// automatic save that it finished.
    pub fn start(
        recycler: Box<dyn Recycler + Send>,
        done: Arc<dyn Fn(ListDone) + Send + Sync>,
    ) -> anyhow::Result<ListThread> {
        let (jobs, receiver) = crossbeam_channel::unbounded::<ListJob>();
        let thread = std::thread::Builder::new()
            .name("fn8-highlights-list".into())
            .spawn(move || {
                let mut book = ListBook::default();
                for job in receiver {
                    if let Some(finished) = run_job(&mut book, recycler.as_ref(), job) {
                        done(finished);
                    }
                }
            })
            .context("cannot start the thread of the list Highlights")?;
        Ok(ListThread {
            jobs: Some(jobs),
            thread: Some(thread),
        })
    }

    /// A sender of jobs, for the save thread.
    pub fn sender(&self) -> Option<Sender<ListJob>> {
        self.jobs.clone()
    }

    /// Queues `job`.
    pub fn send(&self, job: ListJob) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    /// Ends the thread after its queued jobs, waiting at most `limit`. Returns false when
    /// the jobs did not end in time (the thread then ends with the process).
    pub fn finish(mut self, limit: Duration) -> bool {
        self.jobs = None;
        let Some(thread) = self.thread.take() else {
            return true;
        };
        let deadline = Instant::now() + limit;
        while !thread.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        if thread.is_finished() {
            let _ = thread.join();
            true
        } else {
            false
        }
    }
}

/// One job, with its log line.
fn run_job(book: &mut ListBook, recycler: &dyn Recycler, job: ListJob) -> Option<ListDone> {
    match job {
        ListJob::Added {
            library,
            clip,
            switches,
            cap,
        } => {
            let line = saved_line(&clip);
            let (path, bytes) = (clip.path.clone(), clip.bytes);
            let listed = book.add(&library, recycler, clip, &switches, cap);
            say!(
                "{line} | {} replaced | {} expired",
                listed.replaced.len(),
                listed.expired.len()
            );
            for old in &listed.replaced {
                say!("Highlight replaced: {}", file_name(old));
            }
            if let Some(error) = &listed.error {
                say!("Highlights: {error}.");
            }
            Some(ListDone {
                path,
                bytes,
                replaced: listed.replaced,
                expired: u32::try_from(listed.expired.len()).unwrap_or(u32::MAX),
            })
        }
        ListJob::Label {
            library,
            path,
            label,
            marks,
        } => {
            match library.set_highlights(&path, Some(label), &marks) {
                Ok(()) => say!(
                    "F8 clip {} shows highlights: {}, {} marks.",
                    file_name(&path),
                    label.text(),
                    marks.len()
                ),
                Err(e) => say!(
                    "F8 clip {}: the label {} was not saved: {e}",
                    file_name(&path),
                    label.text()
                ),
            }
            None
        }
    }
}

/// The start of the log line of an automatic save: the file name, the size, the save time
/// and the label.
fn saved_line(clip: &SavedHighlight) -> String {
    format!(
        "Highlight saved: {} | {:.2} MB{} | saved in {} ms | {}",
        file_name(&clip.path),
        clip.bytes as f64 / 1e6,
        if clip.over_limit {
            " OVER THE LIMIT"
        } else {
            ""
        },
        clip.save_time.as_millis(),
        clip.label.text()
    )
}

/// The file name of `path`.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use fn8_highlights::Highlight;
    use fn8_types::Ticks;
    use fn8_types::clip::ClipMeta;
    use fn8_types::highlight::HighlightKind;

    use super::*;
    use crate::save::tests::make_quiet_ring_clip;
    use crate::save::{SaveTarget, save_clip};
    use crate::saver::{SaveWork, Saver};

    /// A recycler that moves each file into a folder of the test, after `delay`, and keeps
    /// the list of the files that it took.
    struct FakeBin {
        dir: PathBuf,
        delay: Duration,
        took: Mutex<Vec<PathBuf>>,
    }

    impl FakeBin {
        fn new(dir: &Path, delay: Duration) -> FakeBin {
            std::fs::create_dir_all(dir).unwrap();
            FakeBin {
                dir: dir.to_path_buf(),
                delay,
                took: Mutex::new(Vec::new()),
            }
        }

        fn took(&self) -> Vec<PathBuf> {
            self.took.lock().unwrap().clone()
        }
    }

    impl Recycler for FakeBin {
        fn recycle(&self, path: &Path) -> io::Result<()> {
            std::thread::sleep(self.delay);
            std::fs::rename(path, self.dir.join(path.file_name().unwrap()))?;
            self.took.lock().unwrap().push(path.to_path_buf());
            Ok(())
        }
    }

    fn kill(s: i64) -> Highlight {
        Highlight {
            kind: HighlightKind::Kill,
            at: Ticks::from_secs(s),
        }
    }

    fn death(s: i64) -> Highlight {
        Highlight {
            kind: HighlightKind::Death,
            at: Ticks::from_secs(s),
        }
    }

    /// A clip of the list `Highlights` on the disk and in the index, as the save thread adds
    /// it: `bytes` bytes, a clip from `start` s with `highlights`, made at `created_ms`.
    fn add(
        library: &Library,
        name: &str,
        bytes: usize,
        start: i64,
        label: HighlightLabel,
        highlights: &[Highlight],
        created_ms: i64,
    ) -> SavedHighlight {
        let path = library.highlights_folder().join(format!("{name}.mp4"));
        std::fs::create_dir_all(library.highlights_folder()).unwrap();
        std::fs::write(&path, vec![7u8; bytes]).unwrap();
        let start = Ticks::from_secs(start);
        let marks: Vec<HighlightMark> = highlights
            .iter()
            .map(|h| HighlightMark {
                kind: h.kind,
                at_ms: (h.at - start).as_millis() as u32,
            })
            .collect();
        let meta = ClipMeta {
            path: path.clone(),
            game: "VALORANT".into(),
            created_unix_ms: created_ms,
            duration_ms: 30_000,
            bytes: bytes as u64,
            limit_bytes: Some(20_000_000),
            width: 1920,
            height: 1080,
            fps: 60,
            favorite: false,
            title: None,
            tracks: Vec::new(),
            bookmarks: Vec::new(),
        };
        library.add_highlight(&meta, label, &marks).unwrap();
        SavedHighlight {
            path,
            bytes: bytes as u64,
            start,
            label,
            highlights: highlights.to_vec(),
            save_time: Duration::from_millis(100),
            over_limit: false,
        }
    }

    fn listed_paths(library: &Library) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = library
            .all_highlights()
            .unwrap()
            .into_iter()
            .filter(|(_, h)| h.listed)
            .map(|(p, _)| p)
            .collect();
        paths.sort();
        paths
    }

    /// WP-AC7, test 4: the order of decision 16 with a real index. The new clip `2 KILLS`
    /// replaces the clip `KILL` of its first kill (deleted for good, not in the Recycle Bin),
    /// then the cap moves the oldest clip to the recycler. A clip `DEATH` is never replaced.
    /// The event names the replaced clip and counts the expired clip.
    #[test]
    fn the_replace_then_the_cap_in_the_order_of_decision_16() {
        let dir = tempfile::tempdir().unwrap();
        let library = Arc::new(Library::open(&dir.path().join("lib.db"), dir.path()).unwrap());
        let bin = FakeBin::new(&dir.path().join("bin"), Duration::ZERO);
        let switches = Switches::default();
        let mut book = ListBook::default();
        let mb = 1_000_000;
        // An old clip of another run: never replaced (no data in the book), the cap takes it.
        let other = add(
            &library,
            "other",
            4 * mb,
            -100,
            HighlightLabel::Kill,
            &[kill(-90)],
            1,
        );
        let death_clip = add(
            &library,
            "death",
            mb,
            -20,
            HighlightLabel::Death,
            &[death(5)],
            2,
        );
        book.add(&library, &bin, death_clip.clone(), &switches, u64::MAX);
        let first = add(
            &library,
            "kill",
            mb,
            -16,
            HighlightLabel::Kill,
            &[kill(10)],
            3,
        );
        let listed = book.add(&library, &bin, first.clone(), &switches, u64::MAX);
        assert_eq!(listed, Listed::default());

        // The second kill, 9 s later: its clip starts at -7 s, 17 s before the first kill.
        let second = add(
            &library,
            "two kills",
            2 * mb,
            -7,
            HighlightLabel::Kills { count: 2 },
            &[death(5), kill(10), kill(19)],
            4,
        );
        let cap = 4 * mb as u64;
        let done = run_job(
            &mut book,
            &bin,
            ListJob::Added {
                library: Arc::clone(&library),
                clip: second.clone(),
                switches,
                cap,
            },
        )
        .unwrap();
        assert_eq!(done.replaced, vec![first.path.clone()]);
        assert_eq!(done.expired, 1);
        assert_eq!(done.path, second.path);
        assert_eq!(done.bytes, 2 * mb as u64);
        // Replaced for good; the oldest clip went to the recycler, the death clip stays.
        assert!(!first.path.exists());
        assert_eq!(bin.took(), vec![other.path.clone()]);
        assert_eq!(listed_paths(&library), {
            let mut want = vec![death_clip.path.clone(), second.path.clone()];
            want.sort();
            want
        });
        assert!(library.highlights_bytes().unwrap() <= cap);
    }

    /// WP-AC7, test 4: a clip that the user kept or touched stays; with `Multi-kill` off no
    /// clip replaces a clip.
    #[test]
    fn a_kept_or_touched_clip_stays() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
        let bin = FakeBin::new(&dir.path().join("bin"), Duration::ZERO);
        let switches = Switches::default();
        let mut book = ListBook::default();
        let touched = add(
            &library,
            "touched",
            1000,
            -16,
            HighlightLabel::Kill,
            &[kill(10)],
            1,
        );
        book.add(&library, &bin, touched.clone(), &switches, u64::MAX);
        let kept = add(
            &library,
            "kept",
            1000,
            -15,
            HighlightLabel::Kill,
            &[kill(11)],
            2,
        );
        book.add(&library, &bin, kept.clone(), &switches, u64::MAX);
        library.touch(&touched.path).unwrap();
        let kept_now = library.keep(&kept.path).unwrap();

        let new = add(
            &library,
            "new",
            1000,
            -7,
            HighlightLabel::Kills { count: 3 },
            &[kill(10), kill(11), kill(19)],
            3,
        );
        let listed = book.add(&library, &bin, new, &switches, u64::MAX);
        assert_eq!(listed.replaced, Vec::<PathBuf>::new());
        assert!(touched.path.exists() && kept_now.exists());
        assert!(library.highlights(&kept_now).unwrap().unwrap().kept);

        // `Multi-kill` off: no clip replaces a clip.
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(&dir.path().join("lib.db"), dir.path()).unwrap();
        let single = Switches {
            kill: true,
            multi_kill: false,
            ..Switches::default()
        };
        let mut book = ListBook::default();
        let one = add(
            &library,
            "one",
            1000,
            -16,
            HighlightLabel::Kill,
            &[kill(10)],
            1,
        );
        book.add(&library, &bin, one.clone(), &single, u64::MAX);
        let two = add(
            &library,
            "two",
            1000,
            -7,
            HighlightLabel::Kill,
            &[kill(10), kill(19)],
            2,
        );
        assert!(
            book.add(&library, &bin, two, &single, u64::MAX)
                .replaced
                .is_empty()
        );
        assert!(one.path.exists());
    }

    /// WP-AC7, test 4: with a recycler that takes 2 s for each clip and 3 clips over the cap,
    /// an F8 press during the cap gives its clip in the save time of a normal F8 save plus
    /// 0.5 s or less: the cap runs on the list thread and holds no lock of the index while a
    /// file moves.
    #[test]
    fn an_f8_save_during_a_slow_cap_takes_its_normal_time() {
        const LIMIT: Duration = Duration::from_millis(500);
        let dir = tempfile::tempdir().unwrap();
        let library = Arc::new(Library::open(&dir.path().join("lib.db"), dir.path()).unwrap());
        let (ring, tracks, press) = make_quiet_ring_clip(4);
        let (ring, tracks) = (Arc::new(ring), Arc::new(tracks));
        let target = SaveTarget {
            out_dir: dir.path().to_path_buf(),
            game_name: "VALORANT".into(),
            seconds: 4,
            limit_bytes: Some(20_000_000),
            normalize: false,
            balance: false,
            long: false,
        };
        let (done_tx, done) = crossbeam_channel::unbounded();
        let saver: Saver<(), ()> = Saver::start(
            {
                let (library, target) = (Arc::clone(&library), target.clone());
                let (ring, tracks) = (Arc::clone(&ring), Arc::clone(&tracks));
                move |_work: SaveWork<(), ()>| {
                    let started = Instant::now();
                    save_clip(&ring, &tracks, &library, &target, press).unwrap();
                    started.elapsed()
                }
            },
            move |took| done_tx.send(took).unwrap(),
        )
        .unwrap();
        let f8 = || {
            saver.request(()).unwrap();
            done.recv_timeout(Duration::from_secs(20)).unwrap()
        };
        // The save time of a normal F8 save (the best of 2, the first one warms the encoder
        // of the test packets and the disk).
        let normal = f8().min(f8());

        // 3 old clips of 1 MB over a cap of 1 MB.
        for (i, name) in ["a", "b", "c"].iter().enumerate() {
            add(
                &library,
                name,
                1_000_000,
                -100,
                HighlightLabel::Kill,
                &[kill(-90)],
                i as i64,
            );
        }
        let new = add(
            &library,
            "new",
            1_000_000,
            0,
            HighlightLabel::Kill,
            &[kill(10)],
            9,
        );
        let bin = FakeBin::new(&dir.path().join("bin"), Duration::from_secs(2));
        let (listed_tx, listed) = crossbeam_channel::unbounded();
        let list = ListThread::start(
            Box::new(bin),
            Arc::new(move |done| listed_tx.send(done).unwrap()),
        )
        .unwrap();
        list.send(ListJob::Added {
            library: Arc::clone(&library),
            clip: new,
            switches: Switches::default(),
            cap: 1_000_000,
        });
        // The cap moves its first file now.
        std::thread::sleep(Duration::from_millis(300));
        let during = f8();
        let done = listed.recv_timeout(Duration::from_secs(20)).unwrap();
        println!(
            "F8 save: normal {normal:?}, during the cap {during:?}; the cap expired {}",
            done.expired
        );
        assert_eq!(done.expired, 3);
        assert!(
            during <= normal + LIMIT,
            "F8 during the cap took {during:?}, normal {normal:?} + {LIMIT:?}"
        );
        assert!(list.finish(Duration::from_secs(5)));
        assert!(saver.finish(Duration::from_secs(5)));
    }

    /// WP-AC7, test 9 (live, the real Recycle Bin): the cap moves 1 small clip that the test
    /// made in a temp folder to the Recycle Bin of Windows through `TrashRecycler`, on the
    /// list thread of the recorder (with the multithreaded apartment of `fn8.exe` alive). The
    /// test finds exactly that item in the Recycle Bin and purges it. Run:
    /// `scripts\low.cmd cargo test -p fn8 --lib -- --ignored live_the_cap`.
    #[test]
    #[ignore = "live: the real Recycle Bin, 1 file that the test made, purged at the end"]
    fn live_the_cap_moves_one_clip_to_the_real_recycle_bin_and_the_test_purges_it() {
        crate::win::keep_mta_alive();
        let dir = tempfile::Builder::new()
            .prefix("fn8-ac7-live-")
            .tempdir_in(std::env::temp_dir())
            .unwrap();
        let library = Arc::new(Library::open(&dir.path().join("lib.db"), dir.path()).unwrap());
        let stamp = std::process::id();
        let old = add(
            &library,
            &format!("fn8-test-old-{stamp}"),
            1000,
            -100,
            HighlightLabel::Kill,
            &[kill(-90)],
            1,
        );
        let new = add(
            &library,
            &format!("fn8-test-new-{stamp}"),
            1000,
            0,
            HighlightLabel::Kill,
            &[kill(10)],
            2,
        );
        let (done_tx, done) = crossbeam_channel::unbounded();
        let list = ListThread::start(
            Box::new(RecycleBin),
            Arc::new(move |listed| done_tx.send(listed).unwrap()),
        )
        .unwrap();
        let started = Instant::now();
        list.send(ListJob::Added {
            library: Arc::clone(&library),
            clip: new.clone(),
            switches: Switches::default(),
            cap: 1500,
        });
        let listed = done.recv_timeout(Duration::from_secs(30)).unwrap();
        let took = started.elapsed();
        assert!(list.finish(Duration::from_secs(5)));
        println!("the cap moved 1 clip to the Recycle Bin in {took:?}");
        assert_eq!(listed.expired, 1);
        assert!(!old.path.exists() && new.path.exists());

        let name = old.path.file_name().unwrap().to_owned();
        let parent = old.path.parent().unwrap().to_path_buf();
        let same_dir = |a: &Path| {
            let clean = |p: &Path| {
                let text = p.to_string_lossy().to_lowercase();
                text.trim_start_matches(r"\\?\")
                    .trim_end_matches('\\')
                    .to_owned()
            };
            clean(a) == clean(&std::fs::canonicalize(&parent).unwrap_or(parent.clone()))
                || clean(a) == clean(&parent)
        };
        let items: Vec<trash::TrashItem> = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .filter(|item| item.name == name && same_dir(&item.original_parent))
            .collect();
        assert_eq!(items.len(), 1, "exactly the 1 item of the test");
        trash::os_limited::purge_all(items).unwrap();
        let left = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .filter(|item| item.name == name && same_dir(&item.original_parent))
            .count();
        assert_eq!(left, 0, "the item of the test is purged");
    }
}
