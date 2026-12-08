use core::{color_percent, color_signature, open_store, Embedding, PhotoFeatures};
use image::{DynamicImage, Rgb, RgbImage};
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
        let dir = std::env::temp_dir().join(format!("photo-tool-embedding-{nanos}-{id}"));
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

fn mixed_color() -> core::ColorSignature {
    let mut img = RgbImage::new(2, 2);
    img.put_pixel(0, 0, Rgb([255, 0, 0]));
    img.put_pixel(1, 0, Rgb([255, 0, 0]));
    img.put_pixel(0, 1, Rgb([255, 0, 0]));
    img.put_pixel(1, 1, Rgb([0, 0, 255]));
    color_signature(&DynamicImage::ImageRgb8(img))
}

fn other_color() -> core::ColorSignature {
    let img = RgbImage::from_pixel(2, 2, Rgb([0, 255, 0]));
    color_signature(&DynamicImage::ImageRgb8(img))
}

fn synthetic(path: &Path) -> PhotoFeatures {
    PhotoFeatures {
        embedding: Embedding(vec![0.0, 1.0, -1.0, 0.5, 0.25]),
        orientations: vec![
            Embedding(vec![1.0, 0.0, 0.0, 0.0, 0.0]),
            Embedding(vec![0.0, 0.0, 1.0, 0.0, 0.0]),
        ],
        crops: vec![Embedding(vec![0.5, 0.5, 0.5, 0.5, 0.0])],
        color: mixed_color(),
        width: 640,
        height: 480,
        path: path.to_path_buf(),
    }
}

fn vectors(embeddings: &[Embedding]) -> Vec<Vec<f32>> {
    embeddings
        .iter()
        .map(|embedding| embedding.0.clone())
        .collect()
}

#[test]
fn row_from_before_orientations_were_cached_is_a_miss() {
    let db = TempDb::new();
    fs::create_dir_all(db.path().parent().unwrap()).unwrap();
    let output = std::process::Command::new("/usr/bin/sqlite3")
        .arg(db.path())
        .arg(
            "CREATE TABLE photo_embedding (
                path TEXT, size INTEGER, modified_ms INTEGER,
                embedding BLOB, color BLOB, width INTEGER, height INTEGER,
                PRIMARY KEY (path, size, modified_ms)
            );
            INSERT INTO photo_embedding VALUES
                ('/photos/old.jpg', 10, 1000, x'0000803f', x'00', 640, 480);",
        )
        .output()
        .expect("sqlite3");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let key = Path::new("/photos/old.jpg");
    let store = open_store(&db.path()).unwrap();
    assert!(store.cached_embedding(key, 10, 1000).is_none());
    store
        .save_embedding(key, 10, 1000, &synthetic(key))
        .unwrap();
    assert!(store.cached_embedding(key, 10, 1000).is_some());
}

#[test]
fn missing_embedding_returns_none() {
    let db = TempDb::new();
    let store = open_store(&db.path()).unwrap();
    assert!(store
        .cached_embedding(Path::new("/photos/missing.jpg"), 10, 1000)
        .is_none());
}

#[test]
fn embedding_cache_round_trips_features_and_uses_cache_key_path() {
    let db = TempDb::new();
    let key = Path::new("/photos/a.jpg");
    let saved = synthetic(Path::new(""));
    let store = open_store(&db.path()).unwrap();
    store.save_embedding(key, 10, 1000, &saved).unwrap();

    let loaded = store.cached_embedding(key, 10, 1000).expect("saved row");
    assert_eq!(loaded.path, key);
    assert_eq!(loaded.embedding.0, saved.embedding.0);
    assert_eq!(vectors(&loaded.orientations), vectors(&saved.orientations));
    assert_eq!(vectors(&loaded.crops), vectors(&saved.crops));
    assert_eq!(loaded.width, 640);
    assert_eq!(loaded.height, 480);
    assert_eq!(color_percent(&loaded.color, &saved.color), 100);
    assert!(color_percent(&loaded.color, &other_color()) < 100);

    assert!(store.cached_embedding(key, 10, 1001).is_none());
    assert!(store.cached_embedding(key, 11, 1000).is_none());
    assert!(store
        .cached_embedding(Path::new("/photos/b.jpg"), 10, 1000)
        .is_none());

    let replaced = PhotoFeatures {
        embedding: Embedding(vec![0.125, -0.25]),
        ..saved.clone()
    };
    store.save_embedding(key, 10, 1000, &replaced).unwrap();
    let loaded = store.cached_embedding(key, 10, 1000).expect("replaced row");
    assert_eq!(loaded.embedding.0, replaced.embedding.0);
    assert_eq!(loaded.path, key);

    drop(store);
    let store = open_store(&db.path()).unwrap();
    let loaded = store
        .cached_embedding(key, 10, 1000)
        .expect("row survives reopen");
    assert_eq!(loaded.path, key);
    assert_eq!(loaded.embedding.0, replaced.embedding.0);
    assert_eq!(loaded.width, replaced.width);
    assert_eq!(loaded.height, replaced.height);
    assert_eq!(color_percent(&loaded.color, &replaced.color), 100);
}
