//! Acceptance tests of WP-AC6: the list `Highlights` (`docs/workplan/WP-AC6.md`).
//!
//! Temp folders and a fake recycler only. Invented data: the games are Valorant and
//! Overwatch 2.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use fn8_library::{
    ClipFilter, ClipHighlights, HIGHLIGHT_MEMORY_LIMIT, HIGHLIGHTS_FOLDER, Library, LibraryError,
    LocalStamp, Recycler, Render, clip_path, edited_path, highlight_path, staged_edited_path,
};
use fn8_types::clip::ClipMeta;
use fn8_types::edit::{ClipEdits, Transcript};
use fn8_types::highlight::{HighlightKind, HighlightLabel, HighlightMark};
use fn8_types::tracks::tracks_path;
use tempfile::TempDir;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Moves recycled files into a bin folder, records them, can fail for chosen paths (a file
/// in use), and can restore a file to its old place (the user restores it from the Recycle
/// Bin).
struct BinRecycler {
    bin: PathBuf,
    moved: RefCell<Vec<(PathBuf, PathBuf)>>,
    in_use: Vec<PathBuf>,
}

impl BinRecycler {
    fn new(bin: PathBuf) -> Self {
        Self::in_use(bin, Vec::new())
    }

    fn in_use(bin: PathBuf, in_use: Vec<PathBuf>) -> Self {
        fs::create_dir_all(&bin).unwrap();
        Self {
            bin,
            moved: RefCell::new(Vec::new()),
            in_use,
        }
    }

    fn recycled(&self) -> Vec<PathBuf> {
        self.moved.borrow().iter().map(|(o, _)| o.clone()).collect()
    }

    fn restore(&self, original: &Path) {
        let moved = self.moved.borrow();
        let (_, binned) = moved.iter().find(|(o, _)| o == original).unwrap();
        fs::rename(binned, original).unwrap();
    }
}

impl Recycler for BinRecycler {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        if self.in_use.iter().any(|p| p == path) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the file is open in another program",
            ));
        }
        // A name that no other recycler of the test run uses.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let binned = self.bin.join(format!(
            "{}-{}",
            NEXT.fetch_add(1, Ordering::Relaxed),
            path.file_name().unwrap().to_string_lossy()
        ));
        fs::rename(path, &binned)?;
        self.moved.borrow_mut().push((path.to_path_buf(), binned));
        Ok(())
    }
}

fn make_box(box_type: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = ((8 + payload.len()) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(box_type);
    out.extend_from_slice(payload);
    out
}

/// A small MP4 file that the scan reads: 30 s, 1600x900.
fn mp4_bytes() -> Vec<u8> {
    let mut mvhd = vec![0u8; 100];
    mvhd[12..16].copy_from_slice(&1_000u32.to_be_bytes());
    mvhd[16..20].copy_from_slice(&30_000u32.to_be_bytes());
    let mut tkhd = vec![0u8; 84];
    tkhd[3] = 3;
    tkhd[12..16].copy_from_slice(&1u32.to_be_bytes());
    tkhd[76..80].copy_from_slice(&(1600u32 << 16).to_be_bytes());
    tkhd[80..84].copy_from_slice(&(900u32 << 16).to_be_bytes());
    let mut hdlr = vec![0u8; 25];
    hdlr[8..12].copy_from_slice(b"vide");
    let mut trak = make_box(b"tkhd", &tkhd);
    trak.extend_from_slice(&make_box(b"mdia", &make_box(b"hdlr", &hdlr)));
    let mut moov = make_box(b"mvhd", &mvhd);
    moov.extend_from_slice(&make_box(b"trak", &trak));
    let mut out = make_box(b"ftyp", b"isom\0\0\x02\0isomiso2avc1mp41");
    out.extend_from_slice(&make_box(b"moov", &moov));
    out.extend_from_slice(&make_box(b"mdat", &[0xAA; 64]));
    out
}

struct Env {
    dir: TempDir,
    db: PathBuf,
    root: PathBuf,
    lib: Library,
}

fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("library.db");
    let root = dir.path().join("clips");
    fs::create_dir_all(&root).unwrap();
    let lib = Library::open(&db, &root).unwrap();
    Env { dir, db, root, lib }
}

impl Env {
    fn bin(&self) -> BinRecycler {
        BinRecycler::new(self.dir.path().join("bin"))
    }

    fn second_library(&self) -> Library {
        Library::open(&self.db, &self.root).unwrap()
    }

    /// A clip of the list, saved `n` seconds after the start of the evening, with a file of
    /// `bytes` bytes (the index counts `bytes` as its size).
    fn listed(
        &self,
        game: &str,
        n: u32,
        label: HighlightLabel,
        marks: &[HighlightMark],
    ) -> PathBuf {
        self.listed_sized(game, n, label, marks, None)
    }

    fn listed_sized(
        &self,
        game: &str,
        n: u32,
        label: HighlightLabel,
        marks: &[HighlightMark],
        indexed_bytes: Option<u64>,
    ) -> PathBuf {
        let path = highlight_path(&self.root, game, stamp(n));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, mp4_bytes()).unwrap();
        let bytes = indexed_bytes.unwrap_or_else(|| file_len(&path));
        self.lib
            .add_highlight(&meta(&path, game, n, bytes), label, marks)
            .unwrap();
        path
    }

    /// An F8 clip of the list `Clips`.
    fn f8(&self, game: &str, n: u32, indexed_bytes: Option<u64>) -> PathBuf {
        let path = clip_path(&self.root, game, stamp(n));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, mp4_bytes()).unwrap();
        let bytes = indexed_bytes.unwrap_or_else(|| file_len(&path));
        self.lib.add(&meta(&path, game, n, bytes)).unwrap();
        path
    }

    fn data(&self, path: &Path) -> ClipHighlights {
        self.lib.highlights(path).unwrap().unwrap()
    }
}

fn stamp(n: u32) -> LocalStamp {
    LocalStamp {
        year: 2026,
        month: 12,
        day: 7,
        hour: (20 + n / 3600) as u8,
        minute: ((n / 60) % 60) as u8,
        second: (n % 60) as u8,
    }
}

/// The time of the clip saved `n` seconds after 2026-12-07 20:00 UTC.
fn created(n: u32) -> i64 {
    1_796_673_600_000 + i64::from(n) * 1_000
}

fn meta(path: &Path, game: &str, n: u32, bytes: u64) -> ClipMeta {
    ClipMeta {
        path: path.to_path_buf(),
        game: game.to_owned(),
        created_unix_ms: created(n),
        duration_ms: 30_000,
        bytes,
        limit_bytes: Some(20_000_000),
        width: 1600,
        height: 900,
        fps: 60,
        favorite: false,
        title: None,
        tracks: Vec::new(),
        bookmarks: Vec::new(),
    }
}

fn file_len(path: &Path) -> u64 {
    fs::metadata(path).unwrap().len()
}

fn kill(at_ms: u32) -> HighlightMark {
    HighlightMark {
        kind: HighlightKind::Kill,
        at_ms,
    }
}

fn death(at_ms: u32) -> HighlightMark {
    HighlightMark {
        kind: HighlightKind::Death,
        at_ms,
    }
}

fn two_kills() -> HighlightLabel {
    HighlightLabel::Kills { count: 2 }
}

fn listed_paths(lib: &Library) -> Vec<PathBuf> {
    lib.all_highlights()
        .unwrap()
        .into_iter()
        .filter(|(_, h)| h.listed)
        .map(|(p, _)| p)
        .collect()
}

// ---------------------------------------------------------------------------
// Rule 1: the folder, and a game named `Highlights`
// ---------------------------------------------------------------------------

#[test]
fn a_highlight_lives_in_the_folder_highlights_and_a_game_named_highlights_gets_another_folder() {
    let env = env();
    let path = highlight_path(&env.root, "Valorant", stamp(5));
    assert_eq!(
        path,
        env.root
            .join(HIGHLIGHTS_FOLDER)
            .join("Valorant 2026-12-07 20-00-05.mp4")
    );
    assert_eq!(env.lib.highlights_folder(), env.root.join("Highlights"));
    // The collision rule of `clip_path`.
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"x").unwrap();
    assert_eq!(
        highlight_path(&env.root, "Valorant", stamp(5)),
        env.root
            .join("Highlights")
            .join("Valorant 2026-12-07 20-00-05 (2).mp4")
    );
    fs::remove_file(&path).unwrap();

    // The game `Highlights` saves to `Highlights (game)`, and the scan reads it back.
    let game_clip = clip_path(&env.root, "Highlights", stamp(6));
    assert_eq!(
        game_clip,
        env.root
            .join("Highlights (game)")
            .join("Highlights 2026-12-07 20-00-06.mp4")
    );
    let odd_clip = clip_path(&env.root, "highlights (game)", stamp(7));
    assert_eq!(
        odd_clip.parent().unwrap(),
        env.root.join("highlights (game) (game)")
    );
    for p in [&game_clip, &odd_clip] {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, mp4_bytes()).unwrap();
    }
    let report = env.lib.scan().unwrap();
    assert_eq!(report.added.len(), 2, "{report:?}");
    assert_eq!(env.lib.get(&game_clip).unwrap().unwrap().game, "Highlights");
    assert_eq!(
        env.lib.get(&odd_clip).unwrap().unwrap().game,
        "highlights (game)"
    );
    assert!(!env.data(&game_clip).listed);
    assert!(!env.data(&odd_clip).listed);
    // No clip of the index has the game of the folder `Highlights`.
    let listed = env.listed("Valorant", 8, HighlightLabel::Kill, &[kill(26_000)]);
    env.lib.scan().unwrap();
    assert_eq!(env.lib.get(&listed).unwrap().unwrap().game, "Valorant");

    // `add_highlight` takes only a file directly in the folder `Highlights`.
    let outside = env
        .root
        .join("Valorant")
        .join("Valorant 2026-12-07 20-00-09.mp4");
    let err = env
        .lib
        .add_highlight(
            &meta(&outside, "Valorant", 9, 10),
            HighlightLabel::Kill,
            &[],
        )
        .unwrap_err();
    assert!(matches!(err, LibraryError::OutsideHighlights(_)), "{err:?}");
    let nested = env.root.join("Highlights").join("old").join("a.mp4");
    let err = env
        .lib
        .add_highlight(&meta(&nested, "Valorant", 9, 10), HighlightLabel::Kill, &[])
        .unwrap_err();
    assert!(matches!(err, LibraryError::OutsideHighlights(_)), "{err:?}");
    assert!(env.lib.get(&outside).unwrap().is_none());
}

// ---------------------------------------------------------------------------
// Rules 2 and 3: the index, label and marks in both lists
// ---------------------------------------------------------------------------

#[test]
fn label_and_marks_are_stored_for_both_lists_and_list_gives_both_lists() {
    let env = env();
    let marks = [kill(17_000), kill(26_000)];
    let auto = env.listed("Valorant", 10, two_kills(), &marks);
    let f8 = env.f8("Valorant", 20, None);

    assert_eq!(
        env.data(&auto),
        ClipHighlights {
            label: Some(two_kills()),
            marks: marks.to_vec(),
            listed: true,
            kept: false,
            touched: false,
        }
    );
    assert_eq!(env.data(&f8), ClipHighlights::default());
    assert_eq!(
        env.lib.highlights(&env.root.join("none.mp4")).unwrap(),
        None
    );

    // An F8 clip of a game with a detector gets a label and marks; it stays in `Clips`.
    env.lib
        .set_highlights(&f8, Some(HighlightLabel::Kill), &[kill(26_000)])
        .unwrap();
    let data = env.data(&f8);
    assert_eq!(data.label, Some(HighlightLabel::Kill));
    assert!(!data.listed);

    // `list`, `records` and `get` give the clips of both lists, newest first.
    let list: Vec<PathBuf> = env
        .lib
        .list(&ClipFilter::default())
        .unwrap()
        .into_iter()
        .map(|m| m.path)
        .collect();
    assert_eq!(list, vec![f8.clone(), auto.clone()]);
    assert_eq!(env.lib.records().unwrap().len(), 2);
    let all = env.lib.all_highlights().unwrap();
    assert_eq!(
        all.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(),
        vec![f8.clone(), auto.clone()]
    );

    // `None` and no marks remove them.
    env.lib.set_highlights(&f8, None, &[]).unwrap();
    assert_eq!(env.data(&f8), ClipHighlights::default());
    assert_eq!(env.lib.all_highlights().unwrap().len(), 1);
    assert!(matches!(
        env.lib
            .set_highlights(&env.root.join("none.mp4"), None, &[]),
        Err(LibraryError::NotFound(_))
    ));

    // The recorder adds the same clip again: the label changes, the list stays.
    env.lib.touch(&auto).unwrap();
    env.lib
        .add_highlight(
            &meta(&auto, "Valorant", 10, file_len(&auto)),
            HighlightLabel::Kills { count: 3 },
            &marks,
        )
        .unwrap();
    let data = env.data(&auto);
    assert_eq!(data.label, Some(HighlightLabel::Kills { count: 3 }));
    assert!(data.listed && data.touched, "touched never goes back");
}

// ---------------------------------------------------------------------------
// Rule 4: touched
// ---------------------------------------------------------------------------

#[test]
fn touch_and_each_write_of_the_user_set_touched_and_it_never_goes_back() {
    let env = env();
    let make = |n: u32| env.listed("Valorant", n, HighlightLabel::Kill, &[kill(26_000)]);

    let a = make(1);
    env.lib.touch(&a).unwrap();
    assert!(env.data(&a).touched);

    let b = make(2);
    env.lib.set_title(&b, Some("Sam on Ascent")).unwrap();
    assert!(env.data(&b).touched, "a new title");

    let c = make(3);
    let renamed = env.lib.rename_file(&c, "Sam ace").unwrap();
    assert!(env.data(&renamed).touched, "a new file name");
    assert!(env.data(&renamed).listed, "a rename keeps the list");

    let d = make(4);
    env.lib
        .set_edits(&d, Some(&ClipEdits::new(30_000)))
        .unwrap();
    assert!(env.data(&d).touched, "edits");

    let e = make(5);
    let staged = staged_edited_path(&e);
    fs::write(&staged, b"render").unwrap();
    env.lib
        .save_edited(&e, &staged, &render(), &env.bin())
        .unwrap();
    assert!(env.data(&e).touched, "an edited version");

    let f = make(6);
    env.lib
        .set_transcript(&f, Some(&empty_transcript()))
        .unwrap();
    assert!(env.data(&f).touched, "a subtitles job read it");

    let g = make(7);
    env.lib.set_export_target(&g, Some("{}")).unwrap();
    assert!(env.data(&g).touched, "an export read it");

    // The recorder writes that are no use of the user do not touch.
    let h = make(8);
    env.lib.set_auto_subtitles(&h, false).unwrap();
    env.lib.set_tracks(&h, &[]).unwrap();
    env.lib
        .set_highlights(&h, Some(HighlightLabel::Kill), &[kill(1)])
        .unwrap();
    env.lib.add(&env.lib.get(&h).unwrap().unwrap()).unwrap();
    assert!(!env.data(&h).touched);

    // It never goes back: an `add` of the recorder on a touched clip keeps it.
    env.lib.add(&env.lib.get(&a).unwrap().unwrap()).unwrap();
    assert!(env.data(&a).touched);
    assert!(matches!(
        env.lib.touch(&env.root.join("none.mp4")),
        Err(LibraryError::NotFound(_))
    ));
}

fn render() -> Render {
    Render {
        duration_ms: 20_000,
        width: 1280,
        height: 720,
        fps: 60,
        limit_bytes: Some(20_000_000),
        edits: ClipEdits::new(30_000),
        target: None,
    }
}

// ---------------------------------------------------------------------------
// Rule 5: Keep and Undo
// ---------------------------------------------------------------------------

#[test]
fn keep_moves_the_clip_with_its_files_and_values_and_undo_puts_it_back_in_its_place() {
    let env = env();
    let older = env.listed("Valorant", 10, HighlightLabel::Kill, &[kill(26_000)]);
    let clip = env.listed("Valorant", 20, two_kills(), &[kill(17_000), kill(26_000)]);
    let newer = env.listed("Valorant", 30, HighlightLabel::Death, &[death(26_000)]);
    let order_before = listed_paths(&env.lib);
    assert_eq!(
        order_before,
        vec![newer.clone(), clip.clone(), older.clone()]
    );

    // The clip has a tracks file, an edited version, a title and a transcript.
    fs::write(tracks_path(&clip), b"tracks").unwrap();
    env.lib.set_tracks(&clip, &[]).unwrap();
    let staged = staged_edited_path(&clip);
    fs::write(&staged, b"edited").unwrap();
    env.lib
        .save_edited(&clip, &staged, &render(), &env.bin())
        .unwrap();
    env.lib.set_title(&clip, Some("Sam double")).unwrap();
    let transcript = empty_transcript();
    env.lib.set_transcript(&clip, Some(&transcript)).unwrap();
    let record_before = env.lib.record(&clip).unwrap().unwrap();
    let listed_bytes = env.lib.highlights_bytes().unwrap();

    // The name is taken in the game folder.
    let taken = env.root.join("Valorant").join(clip.file_name().unwrap());
    fs::create_dir_all(taken.parent().unwrap()).unwrap();
    fs::write(&taken, b"another clip").unwrap();

    let kept = env.lib.keep(&clip).unwrap();
    assert_eq!(
        kept,
        env.root
            .join("Valorant")
            .join("Valorant 2026-12-07 20-00-20 (2).mp4")
    );
    assert!(kept.is_file() && tracks_path(&kept).is_file() && edited_path(&kept).is_file());
    assert!(!clip.exists() && !tracks_path(&clip).exists() && !edited_path(&clip).exists());
    assert_eq!(fs::read(&taken).unwrap(), b"another clip");
    let data = env.data(&kept);
    assert_eq!(data.label, Some(two_kills()));
    assert_eq!(data.marks, vec![kill(17_000), kill(26_000)]);
    assert!(!data.listed && data.kept && data.touched);
    let record = env.lib.record(&kept).unwrap().unwrap();
    assert!(!record.meta.favorite, "Keep does not set the favorite");
    assert_eq!(record.meta.title.as_deref(), Some("Sam double"));
    assert_eq!(record.edits, record_before.edits);
    assert_eq!(record.edited.as_ref().unwrap().path, edited_path(&kept));
    assert_eq!(env.lib.transcript(&kept).unwrap(), Some(transcript.clone()));
    assert_eq!(
        env.lib.get(&kept).unwrap().unwrap().tracks,
        record_before.meta.tracks
    );
    // The sizes move from the list to `Clips`.
    let clip_bytes = record_before.meta.bytes + 6 + 6;
    assert_eq!(
        env.lib.highlights_bytes().unwrap(),
        listed_bytes - clip_bytes
    );
    assert_eq!(env.lib.total_bytes().unwrap(), clip_bytes);
    assert_eq!(listed_paths(&env.lib), vec![newer.clone(), older.clone()]);
    // A kept clip is not in the list: a second Keep is refused.
    assert!(matches!(
        env.lib.keep(&kept),
        Err(LibraryError::NotListed(_))
    ));
    // An F8 clip is not a kept clip: Undo is refused.
    let f8 = env.f8("Valorant", 40, None);
    assert!(matches!(env.lib.unkeep(&f8), Err(LibraryError::NotKept(_))));

    // Undo: back in the list, at its old place in the order.
    let back = env.lib.unkeep(&kept).unwrap();
    assert_eq!(back.parent().unwrap(), env.root.join("Highlights"));
    assert!(back.is_file() && tracks_path(&back).is_file() && edited_path(&back).is_file());
    assert!(!kept.exists());
    assert_eq!(listed_paths(&env.lib), vec![newer, back.clone(), older]);
    let data = env.data(&back);
    assert!(data.listed && !data.kept && data.touched);
    assert_eq!(data.label, Some(two_kills()));
    assert_eq!(env.lib.highlights_bytes().unwrap(), listed_bytes);
    assert_eq!(env.lib.transcript(&back).unwrap(), Some(transcript));
}

// ---------------------------------------------------------------------------
// Rule 6: the cap
// ---------------------------------------------------------------------------

const MB10: u64 = 10_000_000;

#[test]
fn the_cap_takes_the_oldest_clips_of_the_list_only_and_skips_a_clip_in_use() {
    let env = env();
    let list: Vec<PathBuf> = (1..=5)
        .map(|n| {
            env.listed_sized(
                "Valorant",
                n * 10,
                HighlightLabel::Kill,
                &[kill(26_000)],
                Some(MB10),
            )
        })
        .collect();
    fs::write(tracks_path(&list[1]), b"tracks").unwrap();
    // An older F8 clip and an older kept clip are never taken by the cap of the list.
    let f8 = env.f8("Valorant", 1, Some(MB10));
    let kept_source = env.listed_sized("Valorant", 2, HighlightLabel::Kill, &[kill(1)], Some(MB10));
    let kept = env.lib.keep(&kept_source).unwrap();
    assert_eq!(env.lib.highlights_bytes().unwrap(), 5 * MB10);

    // Under the cap: nothing goes.
    let bin = env.bin();
    assert!(
        env.lib
            .enforce_highlights_cap(5 * MB10, &bin)
            .unwrap()
            .is_empty()
    );
    assert!(bin.recycled().is_empty());

    // The oldest clip is open in the editor: it stays, and the next oldest go.
    let bin = BinRecycler::in_use(env.dir.path().join("bin2"), vec![list[0].clone()]);
    let removed = env.lib.enforce_highlights_cap(3 * MB10, &bin).unwrap();
    assert_eq!(removed, vec![list[1].clone(), list[2].clone()]);
    assert_eq!(
        bin.recycled(),
        vec![list[1].clone(), tracks_path(&list[1]), list[2].clone()]
    );
    assert_eq!(env.lib.highlights_bytes().unwrap(), 3 * MB10);
    assert!(list[0].is_file() && env.data(&list[0]).listed);
    assert!(f8.is_file() && kept.is_file());
    assert!(env.lib.get(&list[1]).unwrap().is_none());

    // A cap of 0 takes each clip that can move, and never a clip of `Clips`.
    let bin = env.bin();
    let removed = env.lib.enforce_highlights_cap(0, &bin).unwrap();
    assert_eq!(
        removed,
        vec![list[0].clone(), list[3].clone(), list[4].clone()]
    );
    assert_eq!(env.lib.highlights_bytes().unwrap(), 0);
    assert!(f8.is_file() && kept.is_file());
    assert_eq!(env.lib.total_bytes().unwrap(), 2 * MB10);

    // A clip of the list whose file is gone loses its row and is not in the result.
    let gone = env.listed_sized(
        "Valorant",
        100,
        HighlightLabel::Kill,
        &[kill(1)],
        Some(MB10),
    );
    fs::remove_file(&gone).unwrap();
    let removed = env.lib.enforce_highlights_cap(0, &env.bin()).unwrap();
    assert!(removed.is_empty());
    assert!(env.lib.get(&gone).unwrap().is_none());
    assert_eq!(env.lib.highlights_bytes().unwrap(), 0);
}

#[test]
fn the_storage_cap_of_clips_never_counts_or_takes_a_clip_of_the_list() {
    let env = env();
    let auto_old = env.listed_sized("Valorant", 1, HighlightLabel::Kill, &[kill(1)], Some(MB10));
    let f8_a = env.f8("Valorant", 2, Some(MB10));
    let auto_new = env.listed_sized("Valorant", 3, HighlightLabel::Kill, &[kill(1)], Some(MB10));
    let f8_b = env.f8("Valorant", 4, Some(MB10));
    assert_eq!(env.lib.total_bytes().unwrap(), 2 * MB10);
    assert_eq!(env.lib.highlights_bytes().unwrap(), 2 * MB10);

    let bin = env.bin();
    let removed = env.lib.enforce_cap(0, &bin).unwrap();
    assert_eq!(removed, vec![f8_a, f8_b]);
    assert!(auto_old.is_file() && auto_new.is_file());
    assert_eq!(env.lib.total_bytes().unwrap(), 0);
    assert_eq!(env.lib.highlights_bytes().unwrap(), 2 * MB10);
}

// ---------------------------------------------------------------------------
// Rule 7: Expires next
// ---------------------------------------------------------------------------

#[test]
fn expires_next_gives_the_oldest_clips_that_the_room_needs() {
    let env = env();
    let list: Vec<PathBuf> = (1..=5)
        .map(|n| env.listed_sized("Valorant", n, HighlightLabel::Kill, &[kill(1)], Some(MB10)))
        .collect();
    let _f8 = env.f8("Valorant", 0, Some(MB10));
    // 50 MB in the list, a cap of 50 MB, room for 15 MB: the 2 oldest clips.
    assert_eq!(
        env.lib.expiring_highlights(5 * MB10, 15_000_000).unwrap(),
        vec![list[0].clone(), list[1].clone()]
    );
    // Room for exactly 1 clip.
    assert_eq!(
        env.lib.expiring_highlights(5 * MB10, MB10).unwrap(),
        vec![list[0].clone()]
    );
    // Enough free room: no clip.
    assert!(
        env.lib
            .expiring_highlights(10 * MB10, 5 * MB10)
            .unwrap()
            .is_empty()
    );
    assert!(env.lib.expiring_highlights(5 * MB10, 0).unwrap().is_empty());
    // More room than the list: each clip.
    assert_eq!(env.lib.expiring_highlights(MB10, 100 * MB10).unwrap(), list);
    // The prediction matches the cap.
    let cap = 5 * MB10;
    let expected = env.lib.expiring_highlights(cap, 15_000_000).unwrap();
    for n in 6..=7 {
        env.listed_sized(
            "Valorant",
            n,
            HighlightLabel::Kill,
            &[kill(1)],
            Some(7_500_000),
        );
    }
    assert_eq!(
        env.lib.enforce_highlights_cap(cap, &env.bin()).unwrap(),
        expected
    );
}

// ---------------------------------------------------------------------------
// Rules 8 and 9: restore, and a file with no stored label
// ---------------------------------------------------------------------------

#[test]
fn a_restored_clip_is_in_the_list_again_with_its_label_marks_and_time() {
    let env = env();
    let marks = [kill(17_000), kill(26_000)];
    let capped = env.listed("Valorant", 1, two_kills(), &marks);
    let removed = env.listed("Overwatch 2", 2, HighlightLabel::Kill, &[kill(26_000)]);
    let explorer = env.listed("Valorant", 3, HighlightLabel::Death, &[death(26_000)]);
    let keep = env.listed("Valorant", 4, HighlightLabel::Kill, &[kill(26_000)]);
    let kept_bytes = file_len(&keep);

    // The cap takes 1 clip, the user deletes 1 in the app and 1 in Explorer.
    let bin = env.bin();
    let cap = env.lib.highlights_bytes().unwrap() - 1;
    assert_eq!(
        env.lib.enforce_highlights_cap(cap, &bin).unwrap(),
        vec![capped.clone()]
    );
    env.lib.remove(&removed, &bin).unwrap();
    bin.recycle(&explorer).unwrap();
    env.lib.scan().unwrap();
    assert!(env.lib.get(&explorer).unwrap().is_none());
    assert_eq!(env.lib.highlights_bytes().unwrap(), kept_bytes);

    // The user restores the 3 files from the Recycle Bin. Windows gives each file a new time.
    for path in [&capped, &removed, &explorer] {
        bin.restore(path);
    }
    let report = env.lib.scan().unwrap();
    assert_eq!(report.added.len(), 3, "{report:?}");
    let capped_data = env.data(&capped);
    assert_eq!(capped_data.label, Some(two_kills()));
    assert_eq!(capped_data.marks, marks.to_vec());
    assert!(capped_data.listed && capped_data.touched);
    assert_eq!(env.data(&removed).label, Some(HighlightLabel::Kill));
    assert_eq!(env.lib.get(&removed).unwrap().unwrap().game, "Overwatch 2");
    assert_eq!(env.data(&explorer).label, Some(HighlightLabel::Death));
    // Its old time: it is one of the oldest clips, so it expires first again.
    assert_eq!(
        env.lib.get(&capped).unwrap().unwrap().created_unix_ms,
        created(1)
    );
    assert_eq!(
        env.lib
            .expiring_highlights(env.lib.highlights_bytes().unwrap(), 1)
            .unwrap(),
        vec![capped.clone()]
    );

    // The `Undo` of a delete in the app adds the row again: the label comes back too.
    let bin = env.bin();
    env.lib.remove(&removed, &bin).unwrap();
    bin.restore(&removed);
    env.lib
        .add(&meta(&removed, "Overwatch 2", 2, file_len(&removed)))
        .unwrap();
    let data = env.data(&removed);
    assert_eq!(data.label, Some(HighlightLabel::Kill));
    assert!(data.listed && data.touched);
}

#[test]
fn the_memory_keeps_the_label_of_the_newest_2000_recycled_clips() {
    let env = env();
    let count = HIGHLIGHT_MEMORY_LIMIT + 1;
    let paths: Vec<PathBuf> = (0..count)
        .map(|n| env.listed("Valorant", n, HighlightLabel::Kill, &[kill(n)]))
        .collect();
    let bin = env.bin();
    let removed = env.lib.enforce_highlights_cap(0, &bin).unwrap();
    assert_eq!(removed.len(), count as usize);

    let oldest = &paths[0];
    let second = &paths[1];
    let newest = &paths[count as usize - 1];
    for path in [oldest, second, newest] {
        bin.restore(path);
    }
    env.lib.scan().unwrap();
    // The oldest is the 2,001st newest: the index forgot its label. It is still in the list.
    let data = env.data(oldest);
    assert!(data.listed && data.label.is_none() && data.marks.is_empty());
    assert_eq!(env.data(second).marks, vec![kill(1)]);
    assert_eq!(env.data(newest).marks, vec![kill(count - 1)]);
}

#[test]
fn a_file_in_the_folder_with_no_stored_label_is_in_the_list_with_the_game_of_its_name() {
    let env = env();
    let folder = env.root.join("Highlights");
    fs::create_dir_all(folder.join("old")).unwrap();
    let named = folder.join("Overwatch 2 2026-12-07 21-30-05 (2).mp4");
    let odd = folder.join("my best clip.mp4");
    let nested = folder.join("old").join("Valorant 2026-12-07 21-30-05.mp4");
    for p in [&named, &odd, &nested] {
        fs::write(p, mp4_bytes()).unwrap();
    }
    let report = env.lib.scan().unwrap();
    assert_eq!(report.added.len(), 3, "{report:?}");

    assert_eq!(env.lib.get(&named).unwrap().unwrap().game, "Overwatch 2");
    assert_eq!(env.lib.get(&odd).unwrap().unwrap().game, "Unknown");
    assert_eq!(env.lib.get(&nested).unwrap().unwrap().game, "Valorant");
    for p in [&named, &odd] {
        let data = env.data(p);
        assert!(data.listed && data.touched, "{}", p.display());
        assert!(data.label.is_none() && data.marks.is_empty());
    }
    // A file in a folder below `Highlights` is not in the list.
    assert!(!env.data(&nested).listed);
    assert_eq!(
        env.lib.highlights_bytes().unwrap(),
        file_len(&named) + file_len(&odd)
    );
    assert_eq!(env.lib.total_bytes().unwrap(), file_len(&nested));
}

// ---------------------------------------------------------------------------
// Rule 10: the replace and its guards
// ---------------------------------------------------------------------------

/// A pair: an older clip `KILL` (kill at 0:26) and a newer clip `2 KILLS` that shows it.
fn pair(env: &Env) -> (PathBuf, PathBuf) {
    let old = env.listed("Valorant", 32, HighlightLabel::Kill, &[kill(26_000)]);
    fs::write(tracks_path(&old), b"tracks").unwrap();
    let new = env.listed("Valorant", 41, two_kills(), &[kill(17_000), kill(26_000)]);
    (old, new)
}

fn assert_stays(env: &Env, new: &Path, old: &Path, why: &str) {
    let deleted = env
        .lib
        .replace_highlights(new, &[old.to_path_buf()])
        .unwrap();
    assert!(deleted.is_empty(), "{why}: {deleted:?}");
    assert!(old.is_file(), "{why}: the file stays");
    assert!(env.lib.get(old).unwrap().is_some(), "{why}: the row stays");
}

#[test]
fn the_replace_deletes_the_old_clip_for_good() {
    let env = env();
    let (old, new) = pair(&env);
    let other = env.listed("Valorant", 33, HighlightLabel::Kill, &[kill(20_000)]);

    let deleted = env
        .lib
        .replace_highlights(&new, &[old.clone(), other.clone()])
        .unwrap();
    assert_eq!(deleted, vec![old.clone(), other.clone()]);
    assert!(!old.exists() && !tracks_path(&old).exists());
    assert!(env.lib.get(&old).unwrap().is_none());
    assert!(new.is_file());
    assert_eq!(env.lib.highlights_bytes().unwrap(), file_len(&new));
    assert_eq!(listed_paths(&env.lib), vec![new.clone()]);
    // Nothing went to a recycler and nothing is kept for a restore: a file at the old path
    // gets no label.
    fs::write(&old, mp4_bytes()).unwrap();
    env.lib.scan().unwrap();
    assert!(env.data(&old).label.is_none());
}

#[test]
fn each_guard_of_the_replace_keeps_the_old_clip() {
    // Kept.
    let env = env();
    let (old, new) = pair(&env);
    let kept = env.lib.keep(&old).unwrap();
    assert_stays(&env, &new, &kept, "kept");

    // Touched.
    let env = self::env();
    let (old, new) = pair(&env);
    env.lib.touch(&old).unwrap();
    assert_stays(&env, &new, &old, "touched");

    // Outside the folder `Highlights` of this clip folder: the clip folder changed.
    let env = self::env();
    let (old, _) = pair(&env);
    let new_root = env.dir.path().join("new clips");
    let lib2 = Library::open(&env.db, &new_root).unwrap();
    let new2 = highlight_path(&new_root, "Valorant", stamp(41));
    fs::create_dir_all(new2.parent().unwrap()).unwrap();
    fs::write(&new2, mp4_bytes()).unwrap();
    lib2.add_highlight(
        &meta(&new2, "Valorant", 41, file_len(&new2)),
        two_kills(),
        &[kill(17_000), kill(26_000)],
    )
    .unwrap();
    assert!(
        lib2.replace_highlights(&new2, std::slice::from_ref(&old))
            .unwrap()
            .is_empty()
    );
    assert!(old.is_file());
    // A path that leaves the folder with `..`.
    let f8 = env.f8("Valorant", 30, None);
    let sneaky = env
        .root
        .join("Highlights")
        .join("..")
        .join("Valorant")
        .join(f8.file_name().unwrap());
    let new = env.listed("Valorant", 42, two_kills(), &[kill(1)]);
    assert!(
        env.lib
            .replace_highlights(&new, &[sneaky])
            .unwrap()
            .is_empty()
    );
    assert!(f8.is_file());
    // An F8 clip: not in the list.
    assert_stays(&env, &new, &f8, "an F8 clip");

    // The new clip is not in the index.
    let env = self::env();
    let (old, _) = pair(&env);
    let unknown = highlight_path(&env.root, "Valorant", stamp(50));
    fs::write(&unknown, mp4_bytes()).unwrap();
    assert_stays(&env, &unknown, &old, "the new clip is not in the index");

    // The new clip is not in the list (an F8 clip replaces no clip).
    let f8 = env.f8("Valorant", 51, None);
    assert_stays(&env, &f8, &old, "the new clip is an F8 clip");

    // The new file is missing.
    let env = self::env();
    let (old, new) = pair(&env);
    fs::remove_file(&new).unwrap();
    assert_stays(&env, &new, &old, "the new file is missing");

    // The new file is empty, and its row says 0 bytes.
    let env = self::env();
    let (old, _) = pair(&env);
    let empty = highlight_path(&env.root, "Valorant", stamp(52));
    fs::write(&empty, b"").unwrap();
    env.lib
        .add_highlight(&meta(&empty, "Valorant", 52, 0), two_kills(), &[kill(1)])
        .unwrap();
    assert_stays(&env, &empty, &old, "the new file is empty");

    // The new file does not have the size of its row (the save did not end).
    let env = self::env();
    let (old, new) = pair(&env);
    fs::write(&new, b"half a file").unwrap();
    assert_stays(&env, &new, &old, "the new file is not whole");

    // No clip replaces a clip `DEATH`.
    let env = self::env();
    let old = env.listed("Valorant", 30, HighlightLabel::Death, &[death(26_000)]);
    let new = env.listed(
        "Valorant",
        48,
        HighlightLabel::Kill,
        &[death(8_000), kill(26_000)],
    );
    assert_stays(&env, &new, &old, "a clip DEATH");

    // A clip with no marks.
    let env = self::env();
    let old = env.listed("Valorant", 30, HighlightLabel::Kill, &[]);
    let new = env.listed("Valorant", 40, two_kills(), &[kill(16_000), kill(26_000)]);
    assert_stays(&env, &new, &old, "no marks");

    // The old clip is newer than the new clip.
    let env = self::env();
    let new = env.listed("Valorant", 30, two_kills(), &[kill(16_000), kill(26_000)]);
    let old = env.listed("Valorant", 40, HighlightLabel::Kill, &[kill(26_000)]);
    assert_stays(&env, &new, &old, "the old clip is newer");

    // The new clip itself.
    assert_stays(&env, &new, &new, "the new clip itself");

    // A file of the old clip in use (open with no `FILE_SHARE_DELETE`): the delete fails,
    // the clip and its row stay.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let env = self::env();
        let (old, new) = pair(&env);
        // FILE_SHARE_READ only.
        let open = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&old)
            .unwrap();
        assert_stays(&env, &new, &old, "the old file is open");
        drop(open);
    }
}

#[test]
fn a_touch_of_the_app_right_before_the_replace_wins() {
    let env = env();
    let (old, new) = pair(&env);
    // The app has its own `Library` on the same index (another program).
    let app = env.second_library();
    app.touch(&old).unwrap();
    assert_stays(&env, &new, &old, "touched by the app");
    // A Keep of the app right before the replace wins too.
    let (old2, new2) = {
        let o = env.listed("Valorant", 60, HighlightLabel::Kill, &[kill(26_000)]);
        let n = env.listed("Valorant", 69, two_kills(), &[kill(17_000), kill(26_000)]);
        (o, n)
    };
    let kept = app.keep(&old2).unwrap();
    let deleted = env
        .lib
        .replace_highlights(&new2, std::slice::from_ref(&old2))
        .unwrap();
    assert!(deleted.is_empty());
    assert!(kept.is_file());
}

// ---------------------------------------------------------------------------
// Two programs on one index
// ---------------------------------------------------------------------------

#[test]
fn the_recorder_and_the_app_work_on_one_index_at_the_same_time() {
    let env = env();
    let clip_bytes = mp4_bytes().len() as u64;
    let cap = 20 * clip_bytes;
    let barrier = Arc::new(Barrier::new(2));
    let done = Arc::new(AtomicBool::new(false));

    let recorder = {
        let (db, root, bin) = (env.db.clone(), env.root.clone(), env.dir.path().join("bin"));
        let (barrier, done) = (Arc::clone(&barrier), Arc::clone(&done));
        thread::spawn(move || -> Vec<PathBuf> {
            let lib = Library::open(&db, &root).unwrap();
            let recycler = BinRecycler::new(bin);
            barrier.wait();
            let mut added = Vec::new();
            for n in 0..50u32 {
                let path = highlight_path(&root, "Valorant", stamp(n));
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, mp4_bytes()).unwrap();
                lib.add_highlight(
                    &meta(&path, "Valorant", n, clip_bytes),
                    HighlightLabel::Kill,
                    &[kill(26_000)],
                )
                .unwrap_or_else(|e| panic!("add {n}: {e}"));
                lib.enforce_highlights_cap(cap, &recycler)
                    .unwrap_or_else(|e| panic!("cap {n}: {e}"));
                added.push(path);
            }
            done.store(true, Ordering::SeqCst);
            assert!(recycler.recycled().iter().all(|p| !p.exists()));
            recycler.recycled()
        })
    };

    let app = {
        let (db, root) = (env.db.clone(), env.root.clone());
        let (barrier, done) = (Arc::clone(&barrier), Arc::clone(&done));
        thread::spawn(move || -> (usize, usize, usize) {
            let lib = Library::open(&db, &root).unwrap();
            barrier.wait();
            let (mut kept, mut touched, mut lost_race) = (0, 0, 0);
            let mut round = 0usize;
            while !done.load(Ordering::SeqCst) {
                for (path, data) in lib.all_highlights().unwrap() {
                    if !data.listed {
                        continue;
                    }
                    round += 1;
                    // At most 10 Keeps, so that the list grows over the cap and the cap runs.
                    let result = if kept < 10 && round.is_multiple_of(3) {
                        lib.keep(&path).map(|_| kept += 1)
                    } else {
                        lib.touch(&path).map(|_| touched += 1)
                    };
                    match result {
                        Ok(()) => {}
                        // The cap took the clip between the read and the request.
                        Err(LibraryError::NotFound(_) | LibraryError::NotListed(_)) => {
                            lost_race += 1;
                        }
                        Err(err) => panic!("app request failed: {err}"),
                    }
                }
            }
            (kept, touched, lost_race)
        })
    };

    let recycled = recorder.join().expect("the recorder thread panicked");
    let (kept, touched, lost_race) = app.join().expect("the app thread panicked");
    eprintln!(
        "recycled={}, kept={kept}, touched={touched}, requests that lost the race={lost_race}",
        recycled.len()
    );

    // No lost clip: each of the 50 clips is in the list, kept, or in the recycler.
    let all = env.lib.all_highlights().unwrap();
    let listed: Vec<&PathBuf> = all
        .iter()
        .filter(|(_, h)| h.listed)
        .map(|(p, _)| p)
        .collect();
    let kept_rows: Vec<&PathBuf> = all.iter().filter(|(_, h)| h.kept).map(|(p, _)| p).collect();
    assert_eq!(kept_rows.len(), kept);
    assert!(kept > 0, "the app kept clips during the run");
    assert!(!recycled.is_empty(), "the cap ran during the run");
    assert_eq!(listed.len() + kept_rows.len() + recycled.len(), 50);
    for p in listed.iter().chain(kept_rows.iter()) {
        assert!(
            p.is_file(),
            "{} is in the index and on the disk",
            p.display()
        );
    }
    // The sizes agree with the files.
    let folder_bytes = |dir: &Path| -> u64 {
        fs::read_dir(dir)
            .map(|rd| rd.map(|e| e.unwrap().metadata().unwrap().len()).sum())
            .unwrap_or(0)
    };
    assert_eq!(
        env.lib.highlights_bytes().unwrap(),
        folder_bytes(&env.root.join("Highlights"))
    );
    assert_eq!(
        env.lib.total_bytes().unwrap(),
        folder_bytes(&env.root.join("Valorant"))
    );
    assert!(env.lib.highlights_bytes().unwrap() <= cap);
    // A scan finds nothing that the index does not know.
    let report = env.lib.scan().unwrap();
    assert!(
        report.added.is_empty() && report.removed.is_empty(),
        "{report:?}"
    );
}

// ---------------------------------------------------------------------------
// WP-AC10: the cap holds no lock of the index while a file moves
// ---------------------------------------------------------------------------

/// A recycler of a slow Recycle Bin (an antivirus, a slow disk): each move takes 2 s.
/// `in_move` is true while a move runs.
struct SlowRecycler {
    bin: BinRecycler,
    in_move: Arc<AtomicBool>,
}

impl Recycler for SlowRecycler {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        self.in_move.store(true, Ordering::SeqCst);
        thread::sleep(Duration::from_secs(2));
        let result = self.bin.recycle(path);
        self.in_move.store(false, Ordering::SeqCst);
        result
    }
}

#[test]
fn an_f8_save_and_a_touch_never_wait_for_a_move_of_the_cap() {
    let env = env();
    let list: Vec<PathBuf> = (1..=4)
        .map(|n| env.listed_sized("Valorant", n, HighlightLabel::Kill, &[kill(1)], Some(MB10)))
        .collect();
    let app = env.second_library();
    let in_move = Arc::new(AtomicBool::new(false));
    let limit = Duration::from_millis(200);

    thread::scope(|scope| {
        let cap = {
            let (lib, in_move, bin) = (&env.lib, Arc::clone(&in_move), env.dir.path().join("bin"));
            scope.spawn(move || {
                let recycler = SlowRecycler {
                    bin: BinRecycler::new(bin),
                    in_move,
                };
                // 3 clips over the cap: 3 moves of 2 s.
                lib.enforce_highlights_cap(MB10, &recycler).unwrap()
            })
        };
        let started = Instant::now();
        while !in_move.load(Ordering::SeqCst) {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "the cap did not move"
            );
            thread::sleep(Duration::from_millis(1));
        }
        for round in 0..5u32 {
            // An F8 save of the recorder on the same `Library`.
            let path = clip_path(&env.root, "Valorant", stamp(100 + round));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, mp4_bytes()).unwrap();
            let meta = meta(&path, "Valorant", 100 + round, file_len(&path));
            let at = Instant::now();
            env.lib.add(&meta).unwrap();
            let add = at.elapsed();
            // A touch of the app on a second `Library` of the same index.
            let at = Instant::now();
            app.touch(&list[3]).unwrap();
            let touch = at.elapsed();
            assert!(
                in_move.load(Ordering::SeqCst),
                "round {round}: the move still runs"
            );
            assert!(add <= limit, "round {round}: add waited {add:?}");
            assert!(touch <= limit, "round {round}: touch waited {touch:?}");
            eprintln!("round {round}: add {add:?}, touch {touch:?}, during a move of 2 s");
        }
        let removed = cap.join().unwrap();
        assert_eq!(removed, list[..3].to_vec());
    });
    assert_eq!(env.lib.highlights_bytes().unwrap(), MB10);
    assert!(list[3].is_file() && env.data(&list[3]).touched);
    assert_eq!(env.lib.list(&ClipFilter::default()).unwrap().len(), 6);
}

/// A recycler that lets the app press `Keep` on `target` right before it tries the move.
struct KeepFirstRecycler {
    bin: BinRecycler,
    app: Library,
    target: PathBuf,
    kept: RefCell<Option<Result<PathBuf, LibraryError>>>,
}

impl Recycler for KeepFirstRecycler {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        if path == self.target {
            *self.kept.borrow_mut() = Some(self.app.keep(path));
        }
        self.bin.recycle(path)
    }
}

#[test]
fn a_keep_that_moves_the_file_first_wins_over_the_cap() {
    let env = env();
    let marks = [kill(1_000), kill(9_000)];
    let list: Vec<PathBuf> = (1..=3)
        .map(|n| env.listed_sized("Valorant", n, two_kills(), &marks, Some(MB10)))
        .collect();
    fs::write(tracks_path(&list[0]), b"tracks").unwrap();
    let recycler = KeepFirstRecycler {
        bin: env.bin(),
        app: env.second_library(),
        target: list[0].clone(),
        kept: RefCell::new(None),
    };

    let removed = env.lib.enforce_highlights_cap(MB10, &recycler).unwrap();

    let kept = recycler
        .kept
        .borrow_mut()
        .take()
        .expect("the recycler pressed Keep")
        .expect("Keep wins");
    // The kept clip is not in the result, and the next oldest clip went in its place.
    assert_eq!(removed, vec![list[1].clone()]);
    assert_eq!(recycler.bin.recycled(), vec![list[1].clone()]);
    assert_eq!(
        kept,
        env.root.join("Valorant").join(list[0].file_name().unwrap())
    );
    assert!(kept.is_file() && tracks_path(&kept).is_file());
    assert!(!list[0].exists() && !tracks_path(&list[0]).exists());
    let data = env.data(&kept);
    assert!(data.kept && !data.listed);
    assert_eq!(data.label, Some(two_kills()));
    assert_eq!(data.marks, marks.to_vec());
    assert!(env.lib.get(&list[0]).unwrap().is_none());
    assert_eq!(env.lib.total_bytes().unwrap(), MB10);
    assert_eq!(listed_paths(&env.lib), vec![list[2].clone()]);
}

/// A recycler that signals after it moved `target`, then waits for the test before it
/// returns: the row of the clip is still in the index during the wait.
struct SignalRecycler {
    bin: BinRecycler,
    target: PathBuf,
    moved: mpsc::Sender<()>,
    resume: mpsc::Receiver<()>,
}

impl Recycler for SignalRecycler {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        self.bin.recycle(path)?;
        if path == self.target {
            self.moved.send(()).unwrap();
            self.resume.recv().unwrap();
        }
        Ok(())
    }
}

#[test]
fn a_keep_after_the_cap_moved_the_file_gives_an_error_and_moves_nothing() {
    let env = env();
    let list: Vec<PathBuf> = (1..=2)
        .map(|n| env.listed_sized("Valorant", n, HighlightLabel::Kill, &[kill(1)], Some(MB10)))
        .collect();
    fs::write(tracks_path(&list[0]), b"tracks").unwrap();
    let app = env.second_library();
    let (moved_tx, moved_rx) = mpsc::channel();
    let (resume_tx, resume_rx) = mpsc::channel();

    thread::scope(|scope| {
        // Owned by the closure: a failed assert drops it, so the cap thread ends too.
        let resume_tx = resume_tx;
        let cap = {
            let (lib, bin, target) = (&env.lib, env.dir.path().join("bin"), list[0].clone());
            scope.spawn(move || {
                let recycler = SignalRecycler {
                    bin: BinRecycler::new(bin),
                    target,
                    moved: moved_tx,
                    resume: resume_rx,
                };
                lib.enforce_highlights_cap(MB10, &recycler).unwrap()
            })
        };
        moved_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the cap moved the clip");
        // The row is still in the index: the cap removes it after the move.
        assert!(app.highlights(&list[0]).unwrap().unwrap().listed);
        let result = app.keep(&list[0]);
        assert!(
            matches!(&result, Err(LibraryError::NotFound(p)) if *p == list[0]),
            "{result:?}"
        );
        let game_folder = env.root.join("Valorant");
        let files = fs::read_dir(&game_folder).map_or(0, Iterator::count);
        assert_eq!(files, 0, "Keep moved nothing to the game folder");
        resume_tx.send(()).unwrap();
        assert_eq!(cap.join().unwrap(), vec![list[0].clone()]);
    });
    assert!(env.lib.get(&list[0]).unwrap().is_none());
    assert!(app.highlights(&list[0]).unwrap().is_none());
    assert!(!list[0].exists() && !tracks_path(&list[0]).exists());
    assert_eq!(listed_paths(&env.lib), vec![list[1].clone()]);
    assert_eq!(env.lib.highlights_bytes().unwrap(), MB10);
}

// ---------------------------------------------------------------------------
// Cost (release build): `cargo test -p fn8-library --release -- --ignored cost_`
// ---------------------------------------------------------------------------

fn median_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(f64::total_cmp);
    (samples[samples.len() / 2 - 1] + samples[samples.len() / 2]) / 2.0
}

#[test]
#[ignore = "cost test: run in a release build"]
fn cost_cap_and_replace_with_600_clips_in_the_list() {
    let env = env();
    let mut n = 0u32;
    let mut next = |env: &Env, label: HighlightLabel, marks: &[HighlightMark]| {
        n += 1;
        env.listed("Valorant", n, label, marks)
    };
    for _ in 0..600 {
        next(&env, HighlightLabel::Kill, &[kill(26_000)]);
    }
    let clip_bytes = mp4_bytes().len() as u64;
    let cap = 600 * clip_bytes;
    let bin = env.bin();

    let mut cap_ms = Vec::new();
    let mut replace_ms = Vec::new();
    for _ in 0..20 {
        // 2 clips over the cap.
        next(&env, HighlightLabel::Kill, &[kill(26_000)]);
        let old_a = next(&env, HighlightLabel::Kill, &[kill(26_000)]);
        let started = Instant::now();
        let removed = env.lib.enforce_highlights_cap(cap, &bin).unwrap();
        cap_ms.push(started.elapsed().as_secs_f64() * 1_000.0);
        assert_eq!(removed.len(), 2);

        // A new clip that replaces 2 clips; the list stays at 600 clips.
        let old_b = next(&env, HighlightLabel::Kill, &[kill(26_000)]);
        let new = next(
            &env,
            HighlightLabel::Kills { count: 3 },
            &[kill(1), kill(2), kill(3)],
        );
        let started = Instant::now();
        let deleted = env.lib.replace_highlights(&new, &[old_a, old_b]).unwrap();
        replace_ms.push(started.elapsed().as_secs_f64() * 1_000.0);
        assert_eq!(deleted.len(), 2);
        assert_eq!(listed_paths(&env.lib).len(), 600 + 1 - 2 + 1);
        // Back to 600 for the next run.
        env.lib.enforce_highlights_cap(cap, &bin).unwrap();
    }
    let (cap_median, replace_median) = (median_ms(cap_ms.clone()), median_ms(replace_ms.clone()));
    let max = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
    eprintln!(
        "cost with 600 clips in the list, median of 20 runs: enforce_highlights_cap (2 over) \
         {cap_median:.3} ms (max {:.3}), replace_highlights (2 clips) {replace_median:.3} ms \
         (max {:.3})",
        max(&cap_ms),
        max(&replace_ms)
    );
    assert!(
        cap_median <= 20.0,
        "enforce_highlights_cap: {cap_median} ms"
    );
    assert!(
        replace_median <= 20.0,
        "replace_highlights: {replace_median} ms"
    );
}

fn empty_transcript() -> Transcript {
    Transcript {
        lines: Vec::new(),
        tracks: vec![fn8_types::edit::VoiceTrack::Mic],
        split: None,
    }
}
