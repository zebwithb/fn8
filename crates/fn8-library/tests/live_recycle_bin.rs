//! Live Windows Recycle Bin round-trip test for [`TrashRecycler`].
//!
//! Creates one temporary file `%TEMP%\fn8-test-<random>.mp4`, sends it to the real Recycle Bin
//! through [`TrashRecycler`], verifies it appears once in `trash::os_limited::list`, purges
//! exclusively that item, and verifies it is gone.
//!
//! Run with: `cargo test -p fn8-library --test live_recycle_bin -- --ignored`

#![cfg(windows)]
#![forbid(unsafe_code)]

use std::{
    collections::hash_map::RandomState,
    ffi::OsStr,
    fs,
    hash::BuildHasher,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use fn8_library::{Recycler, TrashRecycler};

struct FileCleanupGuard(PathBuf);

impl Drop for FileCleanupGuard {
    fn drop(&mut self) {
        if self.0.exists() {
            let _ = fs::remove_file(&self.0);
        }
    }
}

/// Normalizes a Windows directory path string for case-insensitive comparison without touching
/// the filesystem. Strips a verbatim `\\?\` prefix and trailing path separators.
fn normalize_dir_for_compare(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(local) = raw.strip_prefix(r"\\?\") {
        local.to_owned()
    } else {
        raw.into_owned()
    };
    let trimmed = if stripped.len() > 3 {
        stripped.trim_end_matches(['\\', '/'])
    } else {
        stripped.as_str()
    };
    trimmed.to_lowercase()
}

fn unique_test_file_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let random = RandomState::new().hash_one((std::process::id(), nanos));
    format!("fn8-test-{}-{random:016x}.mp4", std::process::id())
}

fn find_matching_items(
    file_name: &OsStr,
    expected_parent_norm: &str,
) -> Result<Vec<trash::TrashItem>, trash::Error> {
    let items = trash::os_limited::list()?;
    Ok(items
        .into_iter()
        .filter(|item| {
            // Only inspect name and original_parent; never touch other items.
            item.name.eq_ignore_ascii_case(file_name)
                && normalize_dir_for_compare(&item.original_parent) == expected_parent_norm
        })
        .collect())
}

#[test]
#[ignore = "live Windows Recycle Bin round-trip"]
fn live_trash_recycler_round_trip() {
    let temp_dir = std::env::temp_dir();
    let canonical_temp = fs::canonicalize(&temp_dir).expect("canonicalize %TEMP%");
    let expected_parent_norm = normalize_dir_for_compare(&canonical_temp);

    let file_name = unique_test_file_name();
    let file_path = temp_dir.join(&file_name);
    let _disk_guard = FileCleanupGuard(file_path.clone());

    fs::write(&file_path, b"fn8-recycle-bin-check").expect("write test file in %TEMP%");
    assert!(file_path.exists(), "test file must exist before recycle");

    TrashRecycler
        .recycle(&file_path)
        .expect("TrashRecycler::recycle must succeed");
    assert!(
        !file_path.exists(),
        "recycled path must be gone from %TEMP%: {}",
        file_path.display()
    );

    let matches = find_matching_items(OsStr::new(&file_name), &expected_parent_norm)
        .expect("list Recycle Bin items");
    assert_eq!(
        matches.len(),
        1,
        "expected exactly 1 Recycle Bin item for {file_name} in {expected_parent_norm}, found {}",
        matches.len()
    );

    trash::os_limited::purge_all(matches).expect("purge exact test item from Recycle Bin");

    let remaining = find_matching_items(OsStr::new(&file_name), &expected_parent_norm)
        .expect("re-list Recycle Bin items after purge");
    assert!(
        remaining.is_empty(),
        "test item {file_name} must be gone from the Recycle Bin after purge"
    );
}
