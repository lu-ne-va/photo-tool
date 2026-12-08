use core::{app_support_dir, open_store, ContentHash};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDb {
    dir: PathBuf,
}

impl TempDb {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("photo-tool-store-{nanos}-{id}"));
        Self { dir }
    }

    fn path(&self) -> PathBuf {
        self.dir.join("nested").join("cache.sqlite")
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn hash_cache_hits_only_when_size_and_mtime_match() {
    let db = TempDb::new();
    let path = Path::new("/photos/a.jpg");
    let hash = ContentHash("abc123".into());
    let store = open_store(&db.path()).unwrap();
    store.save_hash(path, 10, 1000, &hash).unwrap();
    assert_eq!(store.cached_hash(path, 10, 1000), Some(hash.clone()));
    assert_eq!(store.cached_hash(path, 10, 1001), None);
    assert_eq!(store.cached_hash(path, 11, 1000), None);

    drop(store);
    let store = open_store(&db.path()).unwrap();
    assert_eq!(store.cached_hash(path, 10, 1000), Some(hash));
}

#[test]
fn remembers_the_last_root() {
    let db = TempDb::new();
    let store = open_store(&db.path()).unwrap();
    assert_eq!(store.last_root(), None);
    store.set_last_root(Path::new("/Volumes/Library")).unwrap();
    assert_eq!(
        store.last_root().unwrap(),
        PathBuf::from("/Volumes/Library")
    );

    drop(store);
    let store = open_store(&db.path()).unwrap();
    assert_eq!(
        store.last_root().unwrap(),
        PathBuf::from("/Volumes/Library")
    );
}

#[test]
fn app_support_dir_is_photo_tool_under_home_library() {
    let home = PathBuf::from(std::env::var("HOME").unwrap());
    assert_eq!(
        app_support_dir(),
        home.join("Library")
            .join("Application Support")
            .join("photo-tool")
    );
}
