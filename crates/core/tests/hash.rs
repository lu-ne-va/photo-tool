use core::{group_exact, FileEntry, HashError};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempTree {
    base: PathBuf,
}

impl TempTree {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("photo-tool-hash-{nanos}-{id}"));
        fs::create_dir_all(&base).unwrap();
        Self { base }
    }

    fn write(&self, rel: &str, bytes: &[u8]) -> FileEntry {
        let path = self.base.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        FileEntry {
            path,
            size: bytes.len() as u64,
            modified_ms: 0,
        }
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn full_hash_hex(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

#[test]
fn identical_bytes_group_and_same_size_different_bytes_do_not() {
    // pair of identical jpeg bytes in different folders
    // pair of identical mp4 bytes
    // pair of identical non-image bytes named note.txt
    // two files of equal length and different bytes (same first 4096, different tail)
    let tree = TempTree::new();
    let jpeg = b"\xFF\xD8\xFF\xE0identical-jpeg".to_vec();
    let mut mp4 = vec![0x6D; 4096];
    mp4.extend(b"identical-mp4-tail");
    let note = b"identical note".to_vec();
    let mut different_a = vec![0xAB; 4096];
    different_a.resize(4096 + 64, 1);
    let mut different_b = vec![0xAB; 4096];
    different_b.resize(4096 + 64, 2);

    let files = vec![
        tree.write("folders/beta/photo.jpg", &jpeg),
        tree.write("folders/alpha/photo.jpg", &jpeg),
        tree.write("clips/z/movie.mp4", &mp4),
        tree.write("clips/a/movie.mp4", &mp4),
        tree.write("z-notes/note.txt", &note),
        tree.write("a-notes/note.txt", &note),
        tree.write("different-a.bin", &different_a),
        tree.write("different-b.bin", &different_b),
    ];

    let groups = group_exact(&files).unwrap();
    assert_eq!(groups.len(), 3);
    assert!(groups.iter().all(|g| g.paths.len() == 2));
    assert!(!groups
        .iter()
        .any(|g| g.paths.iter().any(|p| p.ends_with("different-a.bin"))));
    assert!(!groups
        .iter()
        .any(|g| g.paths.iter().any(|p| p.ends_with("different-b.bin"))));

    assert!(groups[0].paths[0].ends_with("a-notes/note.txt"));
    assert!(groups[0].paths[1].ends_with("z-notes/note.txt"));
    assert_eq!(groups[0].hash.0, full_hash_hex(&note));
    assert_eq!(groups[0].size, note.len() as u64);
    assert!(groups[0]
        .hash
        .0
        .chars()
        .all(|c| matches!(c, '0'..='9' | 'a'..='f')));

    assert!(groups[1].paths[0].ends_with("clips/a/movie.mp4"));
    assert!(groups[1].paths[1].ends_with("clips/z/movie.mp4"));
    assert_eq!(groups[1].hash.0, full_hash_hex(&mp4));
    assert_eq!(groups[1].size, mp4.len() as u64);

    assert!(groups[2].paths[0].ends_with("folders/alpha/photo.jpg"));
    assert!(groups[2].paths[1].ends_with("folders/beta/photo.jpg"));
    assert_eq!(groups[2].hash.0, full_hash_hex(&jpeg));
    assert_eq!(groups[2].size, jpeg.len() as u64);
}

#[test]
fn unique_size_is_not_hashed_into_a_group() {
    let files_with_one_singleton = vec![FileEntry {
        path: PathBuf::from("/no/such/photo-tool-unique-size.bin"),
        size: 12,
        modified_ms: 0,
    }];
    let groups = group_exact(&files_with_one_singleton).unwrap();
    assert!(groups.is_empty());
}

#[test]
fn unreadable_duplicate_size_returns_io_error() {
    let tree = TempTree::new();
    let present = tree.write("present.bin", b"1234");
    let missing = FileEntry {
        path: PathBuf::from("/no/such/photo-tool-hash-missing.bin"),
        size: present.size,
        modified_ms: 0,
    };
    let err = group_exact(&[present, missing]).unwrap_err();
    match err {
        HashError::Io { path, message } => {
            assert_eq!(path, PathBuf::from("/no/such/photo-tool-hash-missing.bin"));
            assert!(!message.is_empty());
        }
    }
}
