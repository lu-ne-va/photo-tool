use core::{list_files, WalkError};
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempTree {
    base: PathBuf,
    root: PathBuf,
}

impl TempTree {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("photo-tool-walk-{nanos}"));
        let root = base.join("root");
        fs::create_dir_all(root.join("2019")).unwrap();
        fs::create_dir_all(root.join("backup")).unwrap();
        fs::create_dir_all(root.join("clips")).unwrap();
        fs::write(root.join("2019/photo.jpg"), b"jpeg-2019").unwrap();
        fs::write(root.join("backup/photo.jpg"), b"jpeg-backup-bytes").unwrap();
        fs::write(root.join("clips/movie.mp4"), b"mp4").unwrap();
        fs::write(root.join(".DS_Store"), b"store").unwrap();
        fs::write(root.join("clips/.DS_Store"), b"nested-store").unwrap();
        fs::write(root.join("._junk"), b"junk").unwrap();
        fs::write(root.join("2019/._sidecar"), b"side").unwrap();
        let outside = base.join("outside.jpg");
        fs::write(&outside, b"outside-bytes").unwrap();
        symlink(&outside, root.join("link")).unwrap();
        let elsewhere = base.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(elsewhere.join("outside.jpg"), b"from-linked-dir").unwrap();
        symlink(&elsewhere, root.join("linked-dir")).unwrap();
        Self { base, root }
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

#[test]
fn lists_nested_regular_files_and_skips_shortcuts_and_apple_clutter() {
    // root/2019/photo.jpg, root/backup/photo.jpg, root/clips/movie.mp4
    // root/.DS_Store, root/._junk, root/link -> /tmp outside file
    let tree = TempTree::new();
    let root = &tree.root;
    let files = list_files(root).unwrap();
    let names: Vec<_> = files
        .iter()
        .map(|f| f.path.file_name().unwrap().to_owned())
        .collect();
    assert!(names.contains(&OsString::from("photo.jpg")));
    assert!(names.contains(&OsString::from("movie.mp4")));
    assert!(!names
        .iter()
        .any(|n| n == ".DS_Store" || n.to_string_lossy().starts_with("._")));
    assert!(!files.iter().any(|f| f.path.ends_with("outside.jpg")));
    assert!(!names.iter().any(|n| n == "link"));
    assert_eq!(files.len(), 3);
    assert!(files.iter().all(|f| f.path.is_absolute()));
    let paths: Vec<_> = files.iter().map(|f| f.path.clone()).collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted);
    assert!(files
        .iter()
        .any(|f| { f.path.ends_with("2019/photo.jpg") && f.size == b"jpeg-2019".len() as u64 }));
    assert!(files.iter().any(|f| {
        f.path.ends_with("backup/photo.jpg") && f.size == b"jpeg-backup-bytes".len() as u64
    }));
    assert!(files
        .iter()
        .any(|f| f.path.ends_with("clips/movie.mp4") && f.size == b"mp4".len() as u64));
    for file in &files {
        let meta = fs::metadata(&file.path).unwrap();
        let modified_ms = meta
            .modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        assert_eq!(file.size, meta.len());
        assert_eq!(file.modified_ms, modified_ms);
    }
}

#[test]
fn missing_root_is_not_a_directory() {
    let err = list_files(Path::new("/no/such/photo-tool-root")).unwrap_err();
    assert!(matches!(err, WalkError::NotADirectory(_)));
}
