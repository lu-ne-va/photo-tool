use core::move_to_trash;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempPair {
    dir: PathBuf,
    checked: PathBuf,
    unchecked: PathBuf,
}

impl TempPair {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("photo-tool-trash-{nanos}-{id}"));
        fs::create_dir_all(&dir).unwrap();
        let checked = dir.join("checked.jpg");
        let unchecked = dir.join("unchecked.jpg");
        fs::write(&checked, b"checked-copy").unwrap();
        fs::write(&unchecked, b"leave-this").unwrap();
        Self {
            dir,
            checked,
            unchecked,
        }
    }
}

impl Drop for TempPair {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn moves_only_the_named_file_to_the_trash() {
    let pair = TempPair::new();
    let checked = pair.checked.clone();
    let unchecked = pair.unchecked.clone();

    let outcomes = move_to_trash(&[checked.clone()]);
    assert_eq!(outcomes.len(), 1);
    assert!(outcomes[0].trashed);
    assert!(!checked.exists());
    assert!(unchecked.exists());
}

#[test]
fn records_one_failure_and_still_trashes_the_other_path() {
    let pair = TempPair::new();
    let missing = pair.dir.join("missing.jpg");
    let checked = pair.checked.clone();
    let unchecked = pair.unchecked.clone();

    let outcomes = move_to_trash(&[missing.clone(), checked.clone()]);
    assert_eq!(outcomes.len(), 2);
    assert_eq!(outcomes[0].path, missing);
    assert!(!outcomes[0].trashed);
    assert!(outcomes[0].message.is_some());
    assert!(!missing.exists());
    assert_eq!(outcomes[1].path, checked);
    assert!(outcomes[1].trashed);
    assert!(outcomes[1].message.is_none());
    assert!(!checked.exists());
    assert!(unchecked.exists());
}
