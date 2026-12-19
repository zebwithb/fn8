//! Integration and acceptance tests for `fn8-library`.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use fn8_library::{
    ClipFilter, LATEST_SCHEMA_VERSION, Library, LibraryError, LocalStamp, Mp4Error, Recycler,
    Render, clip_path, edited_path, parse_mp4_bytes, read_mp4_info, read_track_list, sanitize_name,
    staged_edited_path,
};
use fn8_types::clip::ClipMeta;
use fn8_types::edit::ClipEdits;
use fn8_types::tracks::{TrackId, TrackInfo, tracks_path};

// ---------------------------------------------------------------------------
// Test helpers: FakeRecycler & spec-compliant MP4 box builder
// ---------------------------------------------------------------------------

struct FakeRecycler {
    recycled: RefCell<Vec<PathBuf>>,
    remove_from_disk: bool,
    fail_on: Option<PathBuf>,
}

impl FakeRecycler {
    fn new() -> Self {
        Self {
            recycled: RefCell::new(Vec::new()),
            remove_from_disk: true,
            fail_on: None,
        }
    }

    fn failing_on(path: PathBuf) -> Self {
        Self {
            recycled: RefCell::new(Vec::new()),
            remove_from_disk: true,
            fail_on: Some(path),
        }
    }

    fn recycled(&self) -> Vec<PathBuf> {
        self.recycled.borrow().clone()
    }
}

impl Recycler for FakeRecycler {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        if self.fail_on.as_deref() == Some(path) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "simulated recycler failure",
            ));
        }
        self.recycled.borrow_mut().push(path.to_path_buf());
        if self.remove_from_disk && path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

fn make_box(box_type: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let size = (8 + payload.len()) as u32;
    let mut out = Vec::with_capacity(size as usize);
    out.extend_from_slice(&size.to_be_bytes());
    out.extend_from_slice(box_type);
    out.extend_from_slice(payload);
    out
}

fn make_large_box(box_type: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let size = (16 + payload.len()) as u64;
    let mut out = Vec::with_capacity(size as usize);
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(box_type);
    out.extend_from_slice(&size.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

fn make_ftyp() -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(b"isom"); // major_brand
    payload.extend_from_slice(&512u32.to_be_bytes()); // minor_version
    payload.extend_from_slice(b"isomiso2avc1mp41"); // compatible_brands
    make_box(b"ftyp", &payload)
}

fn make_mvhd_v0(timescale: u32, duration: u32) -> Vec<u8> {
    let mut payload = vec![0u8; 100];
    payload[0] = 0; // version 0
    payload[12..16].copy_from_slice(&timescale.to_be_bytes());
    payload[16..20].copy_from_slice(&duration.to_be_bytes());
    // rate = 1.0 (0x00010000), volume = 1.0 (0x0100)
    payload[20..24].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    payload[24..26].copy_from_slice(&0x0100u16.to_be_bytes());
    make_box(b"mvhd", &payload)
}

fn make_mvhd_v1(timescale: u32, duration: u64) -> Vec<u8> {
    let mut payload = vec![0u8; 112];
    payload[0] = 1; // version 1
    payload[20..24].copy_from_slice(&timescale.to_be_bytes());
    payload[24..32].copy_from_slice(&duration.to_be_bytes());
    payload[32..36].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    payload[36..38].copy_from_slice(&0x0100u16.to_be_bytes());
    make_box(b"mvhd", &payload)
}

fn make_tkhd_v0(track_id: u32, width: u32, height: u32) -> Vec<u8> {
    let mut payload = vec![0u8; 84];
    payload[0] = 0; // version 0
    payload[3] = 3; // flags: enabled + in_movie
    payload[12..16].copy_from_slice(&track_id.to_be_bytes());
    payload[76..80].copy_from_slice(&(width << 16).to_be_bytes());
    payload[80..84].copy_from_slice(&(height << 16).to_be_bytes());
    make_box(b"tkhd", &payload)
}

fn make_tkhd_v1(track_id: u32, width: u32, height: u32) -> Vec<u8> {
    let mut payload = vec![0u8; 96];
    payload[0] = 1; // version 1
    payload[3] = 3;
    payload[20..24].copy_from_slice(&track_id.to_be_bytes());
    payload[88..92].copy_from_slice(&(width << 16).to_be_bytes());
    payload[92..96].copy_from_slice(&(height << 16).to_be_bytes());
    make_box(b"tkhd", &payload)
}

fn make_hdlr(handler_type: &[u8; 4]) -> Vec<u8> {
    let mut payload = vec![0u8; 25];
    payload[8..12].copy_from_slice(handler_type);
    make_box(b"hdlr", &payload)
}

fn make_mdhd_v0(timescale: u32, duration: u32) -> Vec<u8> {
    let mut payload = vec![0u8; 24];
    payload[0] = 0;
    payload[12..16].copy_from_slice(&timescale.to_be_bytes());
    payload[16..20].copy_from_slice(&duration.to_be_bytes());
    make_box(b"mdhd", &payload)
}

fn make_stts(entries: &[(u32, u32)]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(8 + entries.len() * 8);
    payload.extend_from_slice(&[0u8; 4]); // version + flags
    payload.extend_from_slice(&(entries.len() as u32).to_be_bytes());
    for &(count, delta) in entries {
        payload.extend_from_slice(&count.to_be_bytes());
        payload.extend_from_slice(&delta.to_be_bytes());
    }
    make_box(b"stts", &payload)
}

fn make_video_trak(
    track_id: u32,
    width: u32,
    height: u32,
    tkhd_v1: bool,
    fps_spec: Option<(u32, u32, u32)>,
) -> Vec<u8> {
    let mut trak_payload = if tkhd_v1 {
        make_tkhd_v1(track_id, width, height)
    } else {
        make_tkhd_v0(track_id, width, height)
    };

    let mut mdia_payload = make_hdlr(b"vide");
    if let Some((mdhd_ts, frame_count, frame_delta)) = fps_spec {
        mdia_payload.extend_from_slice(&make_mdhd_v0(mdhd_ts, frame_count * frame_delta));
        let stbl = make_box(b"stbl", &make_stts(&[(frame_count, frame_delta)]));
        let minf = make_box(b"minf", &stbl);
        mdia_payload.extend_from_slice(&minf);
    }
    trak_payload.extend_from_slice(&make_box(b"mdia", &mdia_payload));

    make_box(b"trak", &trak_payload)
}

fn make_audio_trak(track_id: u32) -> Vec<u8> {
    let mut trak_payload = make_tkhd_v0(track_id, 0, 0);
    let mdia_payload = make_hdlr(b"soun");
    trak_payload.extend_from_slice(&make_box(b"mdia", &mdia_payload));
    make_box(b"trak", &trak_payload)
}

fn build_sample_mp4_v0(
    timescale: u32,
    duration: u32,
    width: u32,
    height: u32,
    fps: Option<u32>,
) -> Vec<u8> {
    let mut moov_payload = make_mvhd_v0(timescale, duration);
    // Put audio track first to ensure parser picks the video track, not track 0.
    moov_payload.extend_from_slice(&make_audio_trak(1));
    let fps_spec = fps.map(|f| (f * 1000, 30 * f, 1000));
    moov_payload.extend_from_slice(&make_video_trak(2, width, height, false, fps_spec));

    let mut out = make_ftyp();
    out.extend_from_slice(&make_box(b"moov", &moov_payload));
    out.extend_from_slice(&make_box(b"mdat", &[0xAA; 64]));
    out
}

fn build_sample_mp4_v1(timescale: u32, duration: u64, width: u32, height: u32) -> Vec<u8> {
    let mut moov_payload = make_mvhd_v1(timescale, duration);
    moov_payload.extend_from_slice(&make_video_trak(1, width, height, true, None));

    let mut out = make_ftyp();
    out.extend_from_slice(&make_box(b"moov", &moov_payload));
    out.extend_from_slice(&make_box(b"mdat", &[0xBB; 32]));
    out
}

/// A tracks file (`<clip name>.tracks.m4a`): one sound track for each `(title, channels)`,
/// with the title as the `hdlr` name and an `mp4a` sample entry, as FFmpeg writes it.
fn build_tracks_file(tracks: &[(&str, u16)]) -> Vec<u8> {
    let mut moov_payload = make_mvhd_v0(1_000, 30_000);
    for (i, &(title, channels)) in tracks.iter().enumerate() {
        let mut hdlr = vec![0u8; 24];
        hdlr[8..12].copy_from_slice(b"soun");
        hdlr.extend_from_slice(title.as_bytes());
        hdlr.push(0);
        // reserved (6), data_reference_index (2), version, revision, vendor (8),
        // channelcount (2), samplesize (2), pre_defined, reserved (4), samplerate (4).
        let mut entry = vec![0u8; 28];
        entry[7] = 1;
        entry[16..18].copy_from_slice(&channels.to_be_bytes());
        entry[18..20].copy_from_slice(&16u16.to_be_bytes());
        entry[24..28].copy_from_slice(&(48_000u32 << 16).to_be_bytes());
        let mut stsd = vec![0u8; 4];
        stsd.extend_from_slice(&1u32.to_be_bytes());
        stsd.extend_from_slice(&make_box(b"mp4a", &entry));
        let stbl = make_box(b"stbl", &make_box(b"stsd", &stsd));
        let mut mdia = make_box(b"hdlr", &hdlr);
        mdia.extend_from_slice(&make_box(b"minf", &stbl));
        let mut trak = make_tkhd_v0(i as u32 + 1, 0, 0);
        trak.extend_from_slice(&make_box(b"mdia", &mdia));
        moov_payload.extend_from_slice(&make_box(b"trak", &trak));
    }
    let mut out = make_ftyp();
    out.extend_from_slice(&make_box(b"moov", &moov_payload));
    out.extend_from_slice(&make_box(b"mdat", &[0xCC; 300]));
    out
}

fn file_len(path: &Path) -> u64 {
    fs::metadata(path).unwrap().len()
}

fn sample_meta(path: PathBuf, game: &str, created_unix_ms: i64, bytes: u64) -> ClipMeta {
    ClipMeta {
        path,
        game: game.to_owned(),
        created_unix_ms,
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

// ---------------------------------------------------------------------------
// Acceptance 1: Index CRUD, filtering, favorite, title, rename, remove
// ---------------------------------------------------------------------------

#[test]
fn index_crud_list_favorite_title_and_rename() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("library.db");
    let clip_root = dir.path().join("clips");
    fs::create_dir_all(clip_root.join("Valorant")).unwrap();
    fs::create_dir_all(clip_root.join("CS2")).unwrap();

    let lib = Library::open(&db_path, &clip_root).unwrap();
    assert_eq!(lib.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
    assert_eq!(lib.total_bytes().unwrap(), 0);

    let p1 = clip_root.join("Valorant").join("val_1.mp4");
    let p2 = clip_root.join("CS2").join("cs2_1.mp4");
    let p3 = clip_root.join("Valorant").join("val_2.mp4");
    fs::write(&p1, b"clip1").unwrap();
    fs::write(&p2, b"clip2").unwrap();
    fs::write(&p3, b"clip3").unwrap();

    let m1 = sample_meta(p1.clone(), "Valorant", 1_000, 10_000_000);
    let m2 = sample_meta(p2.clone(), "CS2", 2_000, 15_000_000);
    let mut m3 = sample_meta(p3.clone(), "Valorant", 3_000, 18_000_000);
    m3.limit_bytes = Some(50_000_000);
    m3.width = 1920;
    m3.height = 1080;

    lib.add(&m1).unwrap();
    lib.add(&m2).unwrap();
    lib.add(&m3).unwrap();

    assert_eq!(lib.get(&p1).unwrap(), Some(m1.clone()));
    assert_eq!(lib.get(&p3).unwrap(), Some(m3.clone()));
    assert_eq!(lib.get(&clip_root.join("missing.mp4")).unwrap(), None);
    assert_eq!(lib.total_bytes().unwrap(), 43_000_000);

    // List all: newest first.
    let all = lib.list(&ClipFilter::default()).unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].path, p3);
    assert_eq!(all[1].path, p2);
    assert_eq!(all[2].path, p1);

    // Filter by game: newest first.
    let val_only = lib
        .list(&ClipFilter {
            game: Some("Valorant".to_owned()),
            favorites_only: false,
        })
        .unwrap();
    assert_eq!(val_only.len(), 2);
    assert_eq!(val_only[0].path, p3);
    assert_eq!(val_only[1].path, p1);

    // Set favorite and filter by favorites_only.
    lib.set_favorite(&p1, true).unwrap();
    lib.set_favorite(&p2, true).unwrap();
    let favs = lib
        .list(&ClipFilter {
            game: None,
            favorites_only: true,
        })
        .unwrap();
    assert_eq!(favs.len(), 2);
    assert_eq!(favs[0].path, p2);
    assert_eq!(favs[1].path, p1);
    assert!(favs[0].favorite && favs[1].favorite);

    // Combined game + favorites filter.
    let val_favs = lib
        .list(&ClipFilter {
            game: Some("Valorant".to_owned()),
            favorites_only: true,
        })
        .unwrap();
    assert_eq!(val_favs.len(), 1);
    assert_eq!(val_favs[0].path, p1);

    // Unset favorite.
    lib.set_favorite(&p2, false).unwrap();
    assert!(!lib.get(&p2).unwrap().unwrap().favorite);

    // Set and clear title.
    lib.set_title(&p1, Some("1v5 Clutch")).unwrap();
    assert_eq!(
        lib.get(&p1).unwrap().unwrap().title.as_deref(),
        Some("1v5 Clutch")
    );
    lib.set_title(&p1, None).unwrap();
    assert_eq!(lib.get(&p1).unwrap().unwrap().title, None);

    // NotFound on missing clip.
    assert!(matches!(
        lib.set_favorite(&clip_root.join("nope.mp4"), true),
        Err(LibraryError::NotFound(_))
    ));
    assert!(matches!(
        lib.set_title(&clip_root.join("nope.mp4"), Some("x")),
        Err(LibraryError::NotFound(_))
    ));

    // Rename file and row together (also checks sanitization of forbidden chars).
    lib.set_title(&p1, Some("Best Ace")).unwrap();
    let renamed = lib.rename_file(&p1, "Ace:Round*12?").unwrap();
    assert_eq!(renamed, clip_root.join("Valorant").join("AceRound12.mp4"));
    assert!(!p1.exists(), "old file should be gone after rename");
    assert!(renamed.exists(), "renamed file must exist on disk");
    assert_eq!(lib.get(&p1).unwrap(), None, "old row should be removed");
    let renamed_meta = lib.get(&renamed).unwrap().unwrap();
    assert_eq!(renamed_meta.path, renamed);
    assert!(
        renamed_meta.favorite,
        "favorite flag preserved across rename"
    );
    assert_eq!(renamed_meta.title.as_deref(), Some("Best Ace"));

    // Rename with a Windows reserved name escapes safely to `_CON.mp4`.
    let reserved_renamed = lib.rename_file(&renamed, "CON").unwrap();
    assert_eq!(
        reserved_renamed,
        clip_root.join("Valorant").join("_CON.mp4")
    );
    assert!(reserved_renamed.exists());
    assert!(!renamed.exists());

    // Invalid empty stem rejected.
    assert!(matches!(
        lib.rename_file(&reserved_renamed, ":::...  "),
        Err(LibraryError::InvalidName(_))
    ));
    assert!(reserved_renamed.exists());

    // Refuses to overwrite an existing clip on rename.
    assert!(matches!(
        lib.rename_file(&reserved_renamed, "val_2"),
        Err(LibraryError::Io(ref e)) if e.kind() == io::ErrorKind::AlreadyExists
    ));

    // Remove uses the recycler and removes the row.
    let recycler = FakeRecycler::new();
    lib.remove(&p2, &recycler).unwrap();
    assert_eq!(recycler.recycled(), vec![p2.clone()]);
    assert!(!p2.exists());
    assert_eq!(lib.get(&p2).unwrap(), None);
    assert_eq!(lib.total_bytes().unwrap(), 28_000_000);

    // If the recycler fails, the index row is NOT removed.
    let failing = FakeRecycler::failing_on(p3.clone());
    assert!(matches!(
        lib.remove(&p3, &failing),
        Err(LibraryError::Io(_))
    ));
    assert!(lib.get(&p3).unwrap().is_some());
    assert!(p3.exists());
}

// ---------------------------------------------------------------------------
// Acceptance 2: Folder scan (adds new MP4s, prunes deleted, skips broken)
// ---------------------------------------------------------------------------

#[test]
fn scan_adds_new_removes_deleted_and_reports_broken() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("library.db");
    let clip_root = dir.path().join("clips");
    let val_dir = clip_root.join("Valorant");
    let apex_dir = clip_root.join("Apex Legends");
    fs::create_dir_all(&val_dir).unwrap();
    fs::create_dir_all(&apex_dir).unwrap();

    let lib = Library::open(&db_path, &clip_root).unwrap();

    // Existing clip in DB whose file is already deleted -> should be removed by scan.
    let deleted_path = val_dir.join("deleted_clip.mp4");
    lib.add(&sample_meta(
        deleted_path.clone(),
        "Valorant",
        100,
        5_000_000,
    ))
    .unwrap();

    // Existing clip in DB whose file still exists -> metadata (favorite/title) preserved.
    let kept_path = val_dir.join("kept.mp4");
    let valid_mp4 = build_sample_mp4_v0(1000, 30_000, 1920, 1080, Some(60));
    fs::write(&kept_path, &valid_mp4).unwrap();
    let mut kept_meta = sample_meta(kept_path.clone(), "Valorant", 200, valid_mp4.len() as u64);
    kept_meta.favorite = true;
    kept_meta.title = Some("Keep me".to_owned());
    lib.add(&kept_meta).unwrap();

    // New valid MP4 in a game subfolder.
    let new_mp4_path = apex_dir.join("Apex Legends 2026-12-04 21-30-05.mp4");
    let new_mp4_bytes = build_sample_mp4_v0(90_000, 90_000 * 15, 2560, 1440, Some(60));
    fs::write(&new_mp4_path, &new_mp4_bytes).unwrap();

    // New valid MP4 directly under clip_root (no game subfolder -> "Unknown").
    let root_mp4_path = clip_root.join("loose.mp4");
    let root_mp4_bytes = build_sample_mp4_v1(1000, 45_000, 1280, 720);
    fs::write(&root_mp4_path, &root_mp4_bytes).unwrap();

    // Broken MP4 files (garbage and truncated).
    let garbage_path = val_dir.join("corrupt.mp4");
    fs::write(&garbage_path, b"not an mp4 file at all").unwrap();

    let truncated_path = apex_dir.join("truncated.mp4");
    fs::write(&truncated_path, &new_mp4_bytes[..24]).unwrap();

    // Non-MP4 files must be ignored (never added or reported as failed).
    fs::write(val_dir.join("in_progress.mp4.part"), b"partial").unwrap();
    fs::write(val_dir.join("notes.txt"), b"hello").unwrap();

    let report = lib.scan().unwrap();

    assert_eq!(report.removed, vec![deleted_path.clone()]);
    assert_eq!(report.added.len(), 2);
    assert!(report.added.contains(&new_mp4_path));
    assert!(report.added.contains(&root_mp4_path));

    assert_eq!(report.failed.len(), 2);
    let failed_paths: Vec<&Path> = report.failed.iter().map(|f| f.path.as_path()).collect();
    assert!(failed_paths.contains(&garbage_path.as_path()));
    assert!(failed_paths.contains(&truncated_path.as_path()));

    // Verify indexed metadata extracted from MP4 boxes.
    let apex_meta = lib.get(&new_mp4_path).unwrap().unwrap();
    assert_eq!(apex_meta.game, "Apex Legends");
    assert_eq!(apex_meta.duration_ms, 15_000);
    assert_eq!(apex_meta.width, 2560);
    assert_eq!(apex_meta.height, 1440);
    assert_eq!(apex_meta.fps, 60);
    assert_eq!(apex_meta.bytes, new_mp4_bytes.len() as u64);

    let root_meta = lib.get(&root_mp4_path).unwrap().unwrap();
    assert_eq!(root_meta.game, "Unknown");
    assert_eq!(root_meta.duration_ms, 45_000);
    assert_eq!(root_meta.width, 1280);
    assert_eq!(root_meta.height, 720);

    // Existing row kept its favorite/title and deleted row is gone.
    assert_eq!(lib.get(&deleted_path).unwrap(), None);
    let kept_after = lib.get(&kept_path).unwrap().unwrap();
    assert!(kept_after.favorite);
    assert_eq!(kept_after.title.as_deref(), Some("Keep me"));

    // Second scan adds/removes nothing.
    let second = lib.scan().unwrap();
    assert!(second.added.is_empty());
    assert!(second.removed.is_empty());
    assert_eq!(second.failed.len(), 2);
}

// ---------------------------------------------------------------------------
// Acceptance 3: MP4 box reader (v0, v1, audio+video, non-faststart, truncated)
// ---------------------------------------------------------------------------

#[test]
fn mp4_reader_parses_v0_and_v1_and_rejects_truncations() {
    // Version 0 mvhd + audio track + video track + fps.
    let mp4_v0 = build_sample_mp4_v0(90_000, 90_000 * 30, 1920, 1080, Some(60));
    let info_v0 = parse_mp4_bytes(&mp4_v0).unwrap();
    assert_eq!(info_v0.timescale, 90_000);
    assert_eq!(info_v0.duration_units, 90_000 * 30);
    assert_eq!(info_v0.duration_ms, 30_000);
    assert_eq!(info_v0.width, 1920);
    assert_eq!(info_v0.height, 1080);
    assert_eq!(info_v0.fps, 60);

    // Version 1 mvhd (64-bit duration > u32::MAX) + version 1 tkhd.
    let dur_v1: u64 = 5_000_000_000; // > u32::MAX, at 100_000_000 Hz = 50 s
    let mp4_v1 = build_sample_mp4_v1(100_000_000, dur_v1, 2560, 1440);
    let info_v1 = parse_mp4_bytes(&mp4_v1).unwrap();
    assert_eq!(info_v1.timescale, 100_000_000);
    assert_eq!(info_v1.duration_units, dur_v1);
    assert_eq!(info_v1.duration_ms, 50_000);
    assert_eq!(info_v1.width, 2560);
    assert_eq!(info_v1.height, 1440);
    assert_eq!(info_v1.fps, 0);

    // Non-faststart layout (mdat before moov) with 64-bit extended box size (`size == 1`).
    let mut non_faststart = make_ftyp();
    non_faststart.extend_from_slice(&make_large_box(b"mdat", &[0x55; 128]));
    let mut moov_payload = make_mvhd_v0(1000, 12_345);
    moov_payload.extend_from_slice(&make_video_trak(1, 1600, 900, false, None));
    non_faststart.extend_from_slice(&make_box(b"moov", &moov_payload));
    let info_nf = parse_mp4_bytes(&non_faststart).unwrap();
    assert_eq!(info_nf.duration_ms, 12_345);
    assert_eq!(info_nf.width, 1600);
    assert_eq!(info_nf.height, 900);

    // Box with size == 0 (extends to EOF) and minimal trak without `hdlr`.
    let mut minimal_moov = make_mvhd_v0(1000, 7_500);
    minimal_moov.extend_from_slice(&make_box(b"trak", &make_tkhd_v0(1, 1280, 720)));
    let mut size_zero_mp4 = make_ftyp();
    size_zero_mp4.extend_from_slice(&make_box(b"moov", &minimal_moov));
    size_zero_mp4.extend_from_slice(&0u32.to_be_bytes());
    size_zero_mp4.extend_from_slice(b"mdat");
    size_zero_mp4.extend_from_slice(&[0xCC; 20]);
    let info_sz0 = parse_mp4_bytes(&size_zero_mp4).unwrap();
    assert_eq!(info_sz0.duration_ms, 7_500);
    assert_eq!(info_sz0.width, 1280);
    assert_eq!(info_sz0.height, 720);

    // Also verify reading from disk via `read_mp4_info`.
    let dir = tempfile::tempdir().unwrap();
    let file_path = dir.path().join("sample.mp4");
    fs::write(&file_path, &mp4_v0).unwrap();
    assert_eq!(read_mp4_info(&file_path).unwrap(), info_v0);

    // Exhaustive truncation check on v0 MP4:
    // Every prefix cutting inside ftyp, moov, or mdat must return Err and never panic.
    let mdat_len = 8 + 64;
    let moov_end = mp4_v0.len() - mdat_len;
    for cut in 0..moov_end {
        let res = parse_mp4_bytes(&mp4_v0[..cut]);
        assert!(
            res.is_err(),
            "truncated MP4 at byte {cut} (before moov end {moov_end}) must fail"
        );
    }
    for cut in (moov_end + 1)..mp4_v0.len() {
        let res = parse_mp4_bytes(&mp4_v0[..cut]);
        assert!(
            res.is_err(),
            "truncated MP4 at byte {cut} (inside mdat) must fail"
        );
    }

    // Exhaustive truncation check on v1 MP4.
    let v1_moov_end = mp4_v1.len() - (8 + 32);
    for cut in 0..v1_moov_end {
        assert!(
            parse_mp4_bytes(&mp4_v1[..cut]).is_err(),
            "truncated v1 MP4 at byte {cut} must fail"
        );
    }

    // Specific malformed box cases:
    assert!(matches!(parse_mp4_bytes(&[]), Err(Mp4Error::MissingMoov)));
    assert!(matches!(
        parse_mp4_bytes(&[0, 0, 0, 3, b'f', b't', b'y', b'p']),
        Err(Mp4Error::InvalidBoxSize { .. })
    ));

    // Audio-only MP4 has no video track.
    let mut audio_only_moov = make_mvhd_v0(1000, 5_000);
    audio_only_moov.extend_from_slice(&make_audio_trak(1));
    let mut audio_only = make_ftyp();
    audio_only.extend_from_slice(&make_box(b"moov", &audio_only_moov));
    assert!(matches!(
        parse_mp4_bytes(&audio_only),
        Err(Mp4Error::MissingVideoTrack)
    ));

    // Zero timescale in mvhd is rejected.
    let mut zero_ts_moov = make_mvhd_v0(0, 5_000);
    zero_ts_moov.extend_from_slice(&make_video_trak(1, 1920, 1080, false, None));
    let mut zero_ts = make_ftyp();
    zero_ts.extend_from_slice(&make_box(b"moov", &zero_ts_moov));
    assert!(matches!(
        parse_mp4_bytes(&zero_ts),
        Err(Mp4Error::InvalidData(_))
    ));
}

// ---------------------------------------------------------------------------
// Acceptance 4: enforce_cap protects favorites and removes oldest first
// ---------------------------------------------------------------------------

#[test]
fn enforce_cap_removes_oldest_non_favorites_and_never_touches_favorites() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("library.db");
    let clip_root = dir.path().join("clips");
    fs::create_dir_all(&clip_root).unwrap();

    let lib = Library::open(&db_path, &clip_root).unwrap();

    // Five clips of 10 MB each (total 50 MB), oldest to newest:
    // c1 (fav, t=100), c2 (non-fav, t=200), c3 (fav, t=300), c4 (non-fav, t=400), c5 (non-fav, t=500)
    let paths: Vec<PathBuf> = (1..=5)
        .map(|i| {
            let p = clip_root.join(format!("clip_{i}.mp4"));
            fs::write(&p, b"data").unwrap();
            p
        })
        .collect();

    for (idx, path) in paths.iter().enumerate() {
        let mut meta = sample_meta(
            path.clone(),
            "Valorant",
            ((idx + 1) * 100) as i64,
            10_000_000,
        );
        meta.favorite = idx == 0 || idx == 2; // c1 and c3 are favorites
        lib.add(&meta).unwrap();
    }
    assert_eq!(lib.total_bytes().unwrap(), 50_000_000);

    // Cap at 30 MB: must remove c2 (t=200) and c4 (t=400) in oldest-first order,
    // keeping favorites c1, c3 and newest non-favorite c5.
    let recycler = FakeRecycler::new();
    let removed = lib.enforce_cap(30_000_000, &recycler).unwrap();
    assert_eq!(removed, vec![paths[1].clone(), paths[3].clone()]);
    assert_eq!(
        recycler.recycled(),
        vec![paths[1].clone(), paths[3].clone()]
    );
    assert!(
        lib.total_bytes().unwrap() <= 30_000_000,
        "total bytes must be at or below cap"
    );
    assert_eq!(lib.total_bytes().unwrap(), 30_000_000);
    assert!(paths[0].exists() && paths[2].exists() && paths[4].exists());

    // Cap already satisfied -> no-op.
    let recycler_noop = FakeRecycler::new();
    let removed_noop = lib.enforce_cap(30_000_000, &recycler_noop).unwrap();
    assert!(removed_noop.is_empty());
    assert!(recycler_noop.recycled().is_empty());

    // Cap at 5 MB (below the 20 MB of favorites alone):
    // must remove c5 (the only remaining non-favorite) and STOP without touching c1 or c3.
    let recycler_strict = FakeRecycler::new();
    let removed_strict = lib.enforce_cap(5_000_000, &recycler_strict).unwrap();
    assert_eq!(removed_strict, vec![paths[4].clone()]);
    assert_eq!(recycler_strict.recycled(), vec![paths[4].clone()]);
    assert!(!recycler_strict.recycled().contains(&paths[0]));
    assert!(!recycler_strict.recycled().contains(&paths[2]));

    let remaining = lib.list(&ClipFilter::default()).unwrap();
    assert_eq!(remaining.len(), 2);
    assert!(
        remaining.iter().all(|c| c.favorite),
        "when over cap after enforce_cap, only favorites may remain"
    );
    assert!(paths[0].exists() && paths[2].exists());
}

// ---------------------------------------------------------------------------
// Acceptance 5: Concurrent writers across two Library instances for >= 1 s
// ---------------------------------------------------------------------------

#[test]
fn two_library_instances_write_concurrently_without_lock_errors() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("shared.db");
    let clip_root = dir.path().join("clips");

    let start_barrier = Arc::new(Barrier::new(2));
    let db_a = db_path.clone();
    let db_b = db_path.clone();
    let root_a = clip_root.clone();
    let root_b = clip_root.clone();
    let bar_a = Arc::clone(&start_barrier);
    let bar_b = Arc::clone(&start_barrier);

    let handle_a = thread::spawn(move || -> usize {
        // Both threads open simultaneously to exercise migration & WAL contention too.
        bar_a.wait();
        let lib = Library::open(&db_a, &root_a).expect("instance A open failed");
        let deadline = Instant::now() + Duration::from_millis(1_100);
        let mut count = 0usize;
        while Instant::now() < deadline {
            let path = root_a.join(format!("a_{count}.mp4"));
            let meta = sample_meta(path.clone(), "GameA", count as i64, 1_000);
            lib.add(&meta)
                .unwrap_or_else(|e| panic!("instance A add #{count} failed: {e}"));
            if count.is_multiple_of(5) {
                lib.set_favorite(&path, true)
                    .unwrap_or_else(|e| panic!("instance A set_favorite #{count} failed: {e}"));
            }
            if count.is_multiple_of(10) {
                let _ = lib
                    .total_bytes()
                    .unwrap_or_else(|e| panic!("instance A total_bytes #{count} failed: {e}"));
            }
            count += 1;
        }
        count
    });

    let handle_b = thread::spawn(move || -> usize {
        bar_b.wait();
        let lib = Library::open(&db_b, &root_b).expect("instance B open failed");
        let deadline = Instant::now() + Duration::from_millis(1_100);
        let mut count = 0usize;
        while Instant::now() < deadline {
            let path = root_b.join(format!("b_{count}.mp4"));
            let meta = sample_meta(path.clone(), "GameB", count as i64, 2_000);
            lib.add(&meta)
                .unwrap_or_else(|e| panic!("instance B add #{count} failed: {e}"));
            if count.is_multiple_of(5) {
                lib.set_title(&path, Some("Concurrent"))
                    .unwrap_or_else(|e| panic!("instance B set_title #{count} failed: {e}"));
            }
            if count.is_multiple_of(10) {
                let _ = lib
                    .list(&ClipFilter::default())
                    .unwrap_or_else(|e| panic!("instance B list #{count} failed: {e}"));
            }
            count += 1;
        }
        count
    });

    let count_a = handle_a.join().expect("writer thread A panicked");
    let count_b = handle_b.join().expect("writer thread B panicked");
    eprintln!(
        "concurrent writers completed: A={count_a}, B={count_b}, total={}",
        count_a + count_b
    );
    assert!(
        count_a > 10,
        "thread A should have completed many writes (got {count_a})"
    );
    assert!(
        count_b > 10,
        "thread B should have completed many writes (got {count_b})"
    );

    let verify = Library::open(&db_path, &clip_root).unwrap();
    let all = verify.list(&ClipFilter::default()).unwrap();
    assert_eq!(all.len(), count_a + count_b);
    assert_eq!(
        verify.total_bytes().unwrap(),
        (count_a as u64) * 1_000 + (count_b as u64) * 2_000
    );
}

// ---------------------------------------------------------------------------
// Acceptance 6: clip_path formatting, sanitization, reserved names, collisions
// ---------------------------------------------------------------------------

#[test]
fn clip_path_sanitizes_avoids_reserved_names_and_handles_collisions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let stamp = LocalStamp {
        year: 2026,
        month: 12,
        day: 4,
        hour: 21,
        minute: 30,
        second: 5,
    };

    // Standard layout: <root>\<Game>\<Game> 2026-12-04 21-30-05.mp4
    let p = clip_path(root, "Valorant", stamp);
    assert_eq!(
        p,
        root.join("Valorant")
            .join("Valorant 2026-12-04 21-30-05.mp4")
    );

    // Forbidden characters `<>:"/\|?*` and control characters removed, plus trailing dots/spaces.
    let dirty = "Bad<>:\"/\\|?*\x00\x1f\t\nGame...   ";
    assert_eq!(sanitize_name(dirty), "BadGame");
    let cleaned_path = clip_path(root, dirty, stamp);
    assert_eq!(
        cleaned_path,
        root.join("BadGame").join("BadGame 2026-12-04 21-30-05.mp4")
    );

    // All reserved Windows device names avoided (case-insensitive and with extensions).
    let reserved_names = [
        "CON", "con", "PRN", "AUX", "NUL", "COM1", "com5", "COM9", "LPT1", "lpt4", "LPT9",
        "CON.exe", "nul.mp4", "aux . ",
    ];
    for name in reserved_names {
        let safe = sanitize_name(name);
        assert!(
            safe.starts_with('_'),
            "reserved name {name:?} should be escaped, got {safe:?}"
        );
        let cp = clip_path(root, name, stamp);
        let dir_name = cp.parent().unwrap().file_name().unwrap().to_str().unwrap();
        assert!(dir_name.starts_with('_'));
    }

    // Non-reserved lookalikes remain untouched.
    assert_eq!(sanitize_name("COM0"), "COM0");
    assert_eq!(sanitize_name("COM10"), "COM10");
    assert_eq!(sanitize_name("LPT0"), "LPT0");
    assert_eq!(sanitize_name("Console"), "Console");

    // Empty after sanitization falls back to "Unknown".
    let fallback = clip_path(root, ":::...  ", stamp);
    assert_eq!(
        fallback,
        root.join("Unknown").join("Unknown 2026-12-04 21-30-05.mp4")
    );

    // Collisions produce ` (2)` and ` (3)`.
    let first = clip_path(root, "CS2", stamp);
    fs::create_dir_all(first.parent().unwrap()).unwrap();
    fs::write(&first, b"1").unwrap();

    let second = clip_path(root, "CS2", stamp);
    assert_eq!(
        second,
        root.join("CS2").join("CS2 2026-12-04 21-30-05 (2).mp4")
    );
    fs::write(&second, b"2").unwrap();

    let third = clip_path(root, "CS2", stamp);
    assert_eq!(
        third,
        root.join("CS2").join("CS2 2026-12-04 21-30-05 (3).mp4")
    );
}

// ---------------------------------------------------------------------------
// WP-A4 acceptance 6: the tracks file follows its clip
// ---------------------------------------------------------------------------

fn three_tracks() -> Vec<TrackInfo> {
    vec![
        TrackInfo::new(TrackId::Game, 2),
        TrackInfo::new(TrackId::Discord, 2),
        TrackInfo::new(TrackId::Mic, 1),
    ]
}

#[test]
fn scan_pairs_tracks_files_and_never_lists_them_as_clips() {
    let dir = tempfile::tempdir().unwrap();
    let clip_root = dir.path().join("clips");
    let game_dir = clip_root.join("Overwatch");
    fs::create_dir_all(&game_dir).unwrap();
    let lib = Library::open(&dir.path().join("library.db"), &clip_root).unwrap();

    let a = game_dir.join("Overwatch 1.mp4");
    let b = game_dir.join("Overwatch 2.mp4");
    fs::write(&a, build_sample_mp4_v0(1_000, 30_000, 1600, 900, Some(60))).unwrap();
    fs::write(&b, build_sample_mp4_v0(1_000, 30_000, 1600, 900, Some(60))).unwrap();
    let a_tracks = tracks_path(&a);
    fs::write(
        &a_tracks,
        build_tracks_file(&[("Game", 2), ("Discord", 2), ("Mic", 1)]),
    )
    .unwrap();
    // A tracks file without its clip, and one with an unknown track title.
    fs::write(
        game_dir.join("Orphan.tracks.m4a"),
        build_tracks_file(&[("Game", 2)]),
    )
    .unwrap();
    assert_eq!(read_track_list(&a_tracks).unwrap(), three_tracks());
    let odd = game_dir.join("odd.tracks.m4a");
    fs::write(&odd, build_tracks_file(&[("Crowd", 2), ("Mic", 1)])).unwrap();
    // WP-A6: a file with the Music track reads all four, in file order.
    let four = game_dir.join("four.tracks.m4a");
    fs::write(
        &four,
        build_tracks_file(&[("Game", 2), ("Discord", 2), ("Music", 2), ("Mic", 1)]),
    )
    .unwrap();
    assert_eq!(
        read_track_list(&four).unwrap(),
        TrackId::ALL
            .map(|id| TrackInfo::new(id, id.channels()))
            .to_vec()
    );
    fs::remove_file(&four).unwrap();
    assert_eq!(
        read_track_list(&odd).unwrap(),
        vec![TrackInfo::new(TrackId::Mic, 1)]
    );

    let report = lib.scan().unwrap();
    assert_eq!(report.added, vec![a.clone(), b.clone()]);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let listed = lib.list(&ClipFilter::default()).unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|c| c.path.extension().unwrap() == "mp4"));
    assert_eq!(lib.get(&a).unwrap().unwrap().tracks, three_tracks());
    assert!(lib.get(&b).unwrap().unwrap().tracks.is_empty());
    // The storage size counts the tracks file.
    assert_eq!(
        lib.total_bytes().unwrap(),
        file_len(&a) + file_len(&a_tracks) + file_len(&b)
    );

    // A tracks file that appears later (the recorder writes it after the clip).
    let b_tracks = tracks_path(&b);
    fs::write(&b_tracks, build_tracks_file(&[("Game", 2)])).unwrap();
    lib.scan().unwrap();
    assert_eq!(
        lib.get(&b).unwrap().unwrap().tracks,
        vec![TrackInfo::new(TrackId::Game, 2)]
    );
    // One that goes away.
    fs::remove_file(&b_tracks).unwrap();
    lib.scan().unwrap();
    assert!(lib.get(&b).unwrap().unwrap().tracks.is_empty());
    // A broken one: the clip stays, without tracks, and the scan names the file.
    fs::write(&b_tracks, b"not an mp4 file").unwrap();
    let report = lib.scan().unwrap();
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].path, b_tracks);
    let b_meta = lib.get(&b).unwrap().unwrap();
    assert!(b_meta.tracks.is_empty());
    assert_eq!(
        lib.total_bytes().unwrap(),
        file_len(&a) + file_len(&a_tracks) + file_len(&b) + file_len(&b_tracks)
    );
}

#[test]
fn delete_undo_rename_and_cap_move_the_tracks_file_with_its_clip() {
    let dir = tempfile::tempdir().unwrap();
    let clip_root = dir.path().join("clips");
    fs::create_dir_all(&clip_root).unwrap();
    let lib = Library::open(&dir.path().join("library.db"), &clip_root).unwrap();
    let tracks_bytes = build_tracks_file(&[("Game", 2), ("Discord", 2), ("Mic", 1)]);

    let a = clip_root.join("clip_a.mp4");
    fs::write(&a, b"aaaa").unwrap();
    // The recorder adds the clip first: no tracks until the tracks file is on the disk.
    let mut meta = sample_meta(a.clone(), "Valorant", 100, 4);
    meta.tracks = three_tracks();
    lib.add(&meta).unwrap();
    assert!(lib.get(&a).unwrap().unwrap().tracks.is_empty());
    fs::write(tracks_path(&a), &tracks_bytes).unwrap();
    lib.set_tracks(&a, &three_tracks()).unwrap();
    assert_eq!(lib.get(&a).unwrap().unwrap().tracks, three_tracks());
    assert_eq!(lib.total_bytes().unwrap(), 4 + tracks_bytes.len() as u64);
    assert!(matches!(
        lib.set_tracks(&clip_root.join("unknown.mp4"), &three_tracks()),
        Err(LibraryError::NotFound(_))
    ));

    // Rename: both files get the new name.
    let renamed = lib.rename_file(&a, "Clutch").unwrap();
    assert_eq!(renamed, clip_root.join("Clutch.mp4"));
    assert!(renamed.is_file() && tracks_path(&renamed).is_file());
    assert!(!a.exists() && !tracks_path(&a).exists());
    assert_eq!(lib.get(&renamed).unwrap().unwrap().tracks, three_tracks());

    // A rename onto a name whose tracks file exists changes nothing.
    fs::write(clip_root.join("Taken.tracks.m4a"), b"x").unwrap();
    let err = lib.rename_file(&renamed, "Taken").unwrap_err();
    assert!(
        matches!(&err, LibraryError::Io(e) if e.kind() == io::ErrorKind::AlreadyExists),
        "{err:?}"
    );
    assert!(renamed.is_file() && tracks_path(&renamed).is_file());
    assert!(!clip_root.join("Taken.mp4").exists());

    // Delete: the tracks file goes to the recycler too, never a permanent delete.
    let recycler = FakeRecycler::new();
    let deleted = lib.get(&renamed).unwrap().unwrap();
    lib.remove(&renamed, &recycler).unwrap();
    assert_eq!(
        recycler.recycled(),
        vec![tracks_path(&renamed), renamed.clone()]
    );
    assert!(!renamed.exists() && !tracks_path(&renamed).exists());
    assert_eq!(lib.total_bytes().unwrap(), 0);

    // Undo (the app restores both files, then adds the row again): the tracks come back.
    fs::write(&renamed, b"aaaa").unwrap();
    fs::write(tracks_path(&renamed), &tracks_bytes).unwrap();
    lib.add(&deleted).unwrap();
    assert_eq!(lib.get(&renamed).unwrap().unwrap(), deleted);
    assert_eq!(lib.total_bytes().unwrap(), 4 + tracks_bytes.len() as u64);

    // A failure on the tracks file leaves the clip and its row in place.
    let failing = FakeRecycler::failing_on(tracks_path(&renamed));
    assert!(lib.remove(&renamed, &failing).is_err());
    assert!(renamed.is_file() && lib.get(&renamed).unwrap().is_some());

    // The storage cap counts and moves both files of the oldest clip.
    let b = clip_root.join("clip_b.mp4");
    fs::write(&b, b"bbbbbbbb").unwrap();
    lib.add(&sample_meta(b.clone(), "Valorant", 200, 8))
        .unwrap();
    let total = 4 + tracks_bytes.len() as u64 + 8;
    assert_eq!(lib.total_bytes().unwrap(), total);
    // The clip alone (4 bytes) is not enough: the cap must count its tracks file.
    let recycler = FakeRecycler::new();
    let removed = lib.enforce_cap(total - 5, &recycler).unwrap();
    assert_eq!(removed, vec![renamed.clone()]);
    assert_eq!(
        recycler.recycled(),
        vec![tracks_path(&renamed), renamed.clone()]
    );
    assert_eq!(lib.total_bytes().unwrap(), 8);
    assert!(b.is_file());
}

// ---------------------------------------------------------------------------
// WP-L2: clip versions (Save, Original, Save as new)
// ---------------------------------------------------------------------------

/// A recycler that also notes, at each recycle, the bytes of `watch` on the disk.
struct WatchingRecycler {
    inner: FakeRecycler,
    watch: PathBuf,
    seen: RefCell<Vec<Option<Vec<u8>>>>,
}

impl Recycler for WatchingRecycler {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        self.seen.borrow_mut().push(fs::read(&self.watch).ok());
        self.inner.recycle(path)
    }
}

/// The render facts of a Save with `edits` on a clip of 30 s.
fn render(edits: &ClipEdits, limit_bytes: Option<u64>) -> Render {
    Render {
        duration_ms: edits.output_ms(),
        width: 1280,
        height: 720,
        fps: 60,
        limit_bytes,
        edits: edits.clone(),
        target: limit_bytes.map(|limit| format!("limit {limit}")),
    }
}

fn trimmed(end_ms: u32) -> ClipEdits {
    let mut edits = ClipEdits::new(30_000);
    edits.end_ms = end_ms;
    edits
}

#[test]
fn save_replace_original_and_save_as_new_keep_one_card_per_clip() {
    let dir = tempfile::tempdir().unwrap();
    let clip_root = dir.path().join("clips");
    let folder = clip_root.join("Valorant");
    fs::create_dir_all(&folder).unwrap();
    let lib = Library::open(&dir.path().join("library.db"), &clip_root).unwrap();
    let clip = folder.join("Valorant 2026-12-04 21-30-33.mp4");
    fs::write(
        &clip,
        build_sample_mp4_v0(1000, 30_000, 1600, 900, Some(60)),
    )
    .unwrap();
    let original_bytes = file_len(&clip);
    lib.add(&sample_meta(clip.clone(), "Valorant", 100, original_bytes))
        .unwrap();
    let edits = trimmed(20_000);
    lib.set_edits(&clip, Some(&edits)).unwrap();

    // Save: one card, with an edited version next to the original.
    let staged = staged_edited_path(&clip);
    fs::write(&staged, b"first render").unwrap();
    let first = render(&edits, Some(20_000_000));
    let recycler = FakeRecycler::new();
    let version = lib.save_edited(&clip, &staged, &first, &recycler).unwrap();
    assert_eq!(version.path, edited_path(&clip));
    assert_eq!(fs::read(&version.path).unwrap(), b"first render");
    assert!(!staged.exists());
    assert!(recycler.recycled().is_empty(), "no old version yet");
    let records = lib.records().unwrap();
    assert_eq!(records.len(), 1, "one card for the clip");
    assert_eq!(records[0].edited.as_ref(), Some(&version));
    assert_eq!(records[0].edits.as_ref(), Some(&edits));
    assert_eq!(
        file_len(&clip),
        original_bytes,
        "the original never changes"
    );
    assert_eq!(lib.total_bytes().unwrap(), original_bytes + 12);
    // A scan shows no edited version as a clip.
    let report = lib.scan().unwrap();
    assert!(report.added.is_empty(), "{:?}", report.added);
    assert_eq!(lib.list(&ClipFilter::default()).unwrap().len(), 1);

    // A second Save replaces it: the old file goes only when the new one is complete.
    let edits = trimmed(15_000);
    lib.set_edits(&clip, Some(&edits)).unwrap();
    fs::write(&staged, b"second render, longer").unwrap();
    let watching = WatchingRecycler {
        inner: FakeRecycler::new(),
        watch: staged.clone(),
        seen: RefCell::new(Vec::new()),
    };
    let second = render(&edits, Some(50_000_000));
    let version = lib.save_edited(&clip, &staged, &second, &watching).unwrap();
    assert_eq!(watching.inner.recycled(), vec![edited_path(&clip)]);
    assert_eq!(
        watching.seen.borrow().clone(),
        vec![Some(b"second render, longer".to_vec())],
        "the new render was complete when the old version went to the recycler"
    );
    assert_eq!(fs::read(&version.path).unwrap(), b"second render, longer");
    assert_eq!(
        lib.record(&clip).unwrap().unwrap().edited.unwrap().render,
        second
    );
    assert_eq!(lib.total_bytes().unwrap(), original_bytes + 21);

    // A Save whose old version cannot go to the recycler keeps the old version and deletes the
    // render.
    fs::write(&staged, b"third").unwrap();
    let failing = FakeRecycler::failing_on(edited_path(&clip));
    assert!(lib.save_edited(&clip, &staged, &first, &failing).is_err());
    assert!(!staged.exists());
    assert_eq!(
        fs::read(edited_path(&clip)).unwrap(),
        b"second render, longer"
    );
    assert_eq!(
        lib.record(&clip).unwrap().unwrap().edited.unwrap().render,
        second
    );

    // Original: the edited version goes to the recycler, the edits stay.
    let recycler = FakeRecycler::new();
    assert!(lib.remove_edited(&clip, &recycler).unwrap());
    assert_eq!(recycler.recycled(), vec![edited_path(&clip)]);
    assert!(!edited_path(&clip).exists() && clip.is_file());
    let record = lib.record(&clip).unwrap().unwrap();
    assert_eq!(record.edited, None);
    assert_eq!(record.edits, Some(edits));
    assert_eq!(lib.total_bytes().unwrap(), original_bytes);
    assert!(
        !lib.remove_edited(&clip, &recycler).unwrap(),
        "nothing left to remove"
    );

    // Save as new: a second card with its own original and no edited version.
    let new_clip = folder.join("Valorant 2026-12-04 21-30-33 (20 MB).mp4");
    fs::write(&new_clip, b"new clip").unwrap();
    lib.add(&sample_meta(new_clip.clone(), "Valorant", 200, 8))
        .unwrap();
    let records = lib.records().unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].meta.path, new_clip);
    assert!(records.iter().all(|r| r.edited.is_none()));

    // An unknown clip: no file moves.
    fs::write(&staged, b"render").unwrap();
    assert!(matches!(
        lib.save_edited(&folder.join("unknown.mp4"), &staged, &first, &recycler),
        Err(LibraryError::NotFound(_))
    ));
    assert!(matches!(
        lib.remove_edited(&folder.join("unknown.mp4"), &recycler),
        Err(LibraryError::NotFound(_))
    ));
}

#[test]
fn delete_rename_scan_and_cap_handle_the_edited_version() {
    let dir = tempfile::tempdir().unwrap();
    let clip_root = dir.path().join("clips");
    fs::create_dir_all(&clip_root).unwrap();
    let lib = Library::open(&dir.path().join("library.db"), &clip_root).unwrap();
    let save = |clip: &Path, body: &[u8]| {
        let staged = staged_edited_path(clip);
        fs::write(&staged, body).unwrap();
        let render = render(&trimmed(20_000), None);
        lib.save_edited(clip, &staged, &render, &FakeRecycler::new())
            .unwrap();
    };

    let a = clip_root.join("clip_a.mp4");
    fs::write(&a, b"aaaa").unwrap();
    lib.add(&sample_meta(a.clone(), "Valorant", 100, 4))
        .unwrap();
    save(&a, b"edit");

    // Rename: the edited version gets the new name too.
    let renamed = lib.rename_file(&a, "Clutch").unwrap();
    assert!(renamed.is_file() && edited_path(&renamed).is_file());
    assert!(!a.exists() && !edited_path(&a).exists());
    assert_eq!(
        lib.record(&renamed).unwrap().unwrap().edited.unwrap().path,
        edited_path(&renamed)
    );
    // A clip name cannot be the name of an edited version.
    assert!(matches!(
        lib.rename_file(&renamed, "Clutch.edit"),
        Err(LibraryError::InvalidName(_))
    ));
    // A rename onto a name whose edited version exists changes nothing.
    fs::write(clip_root.join("Taken.edit.mp4"), b"x").unwrap();
    let err = lib.rename_file(&renamed, "Taken").unwrap_err();
    assert!(
        matches!(&err, LibraryError::Io(e) if e.kind() == io::ErrorKind::AlreadyExists),
        "{err:?}"
    );
    assert!(renamed.is_file() && edited_path(&renamed).is_file());
    fs::remove_file(clip_root.join("Taken.edit.mp4")).unwrap();

    // Delete: the edited version goes to the recycler with its clip.
    let recycler = FakeRecycler::new();
    lib.remove(&renamed, &recycler).unwrap();
    assert_eq!(
        recycler.recycled(),
        vec![edited_path(&renamed), renamed.clone()]
    );
    assert_eq!(lib.total_bytes().unwrap(), 0);

    // Undo: the app restores both files, adds the row and records the render again.
    fs::write(&renamed, b"aaaa").unwrap();
    fs::write(edited_path(&renamed), b"edit").unwrap();
    lib.add(&sample_meta(renamed.clone(), "Valorant", 100, 4))
        .unwrap();
    lib.set_edited(&renamed, Some(&render(&trimmed(20_000), None)))
        .unwrap();
    assert_eq!(lib.total_bytes().unwrap(), 4 + 4);

    // A scan counts a changed edited version again and forgets one that went away.
    fs::write(edited_path(&renamed), b"edited again").unwrap();
    lib.scan().unwrap();
    assert_eq!(lib.total_bytes().unwrap(), 4 + 12);
    fs::remove_file(edited_path(&renamed)).unwrap();
    let report = lib.scan().unwrap();
    assert!(
        report.removed.is_empty(),
        "the clip stays: {:?}",
        report.removed
    );
    assert_eq!(lib.record(&renamed).unwrap().unwrap().edited, None);
    assert_eq!(lib.total_bytes().unwrap(), 4);
    // An edited version file without its clip in the index is never listed as a clip.
    fs::write(
        clip_root.join("Lost.edit.mp4"),
        build_sample_mp4_v0(1000, 10_000, 1280, 720, Some(60)),
    )
    .unwrap();
    let report = lib.scan().unwrap();
    assert!(
        report.added.is_empty() && report.failed.is_empty(),
        "{report:?}"
    );

    // The storage cap counts and moves both files of the oldest clip.
    save(&renamed, b"edited version");
    let b = clip_root.join("clip_b.mp4");
    fs::write(&b, b"bbbbbbbb").unwrap();
    lib.add(&sample_meta(b.clone(), "Valorant", 200, 8))
        .unwrap();
    let total = 4 + 14 + 8;
    assert_eq!(lib.total_bytes().unwrap(), total);
    // The clip alone (4 bytes) is not enough: the cap must count its edited version.
    let recycler = FakeRecycler::new();
    let removed = lib.enforce_cap(total - 5, &recycler).unwrap();
    assert_eq!(removed, vec![renamed.clone()]);
    assert_eq!(
        recycler.recycled(),
        vec![edited_path(&renamed), renamed.clone()]
    );
    assert_eq!(lib.total_bytes().unwrap(), 8);
    assert!(b.is_file());
}
