use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::FileEntry;

const PREFIX_LEN: u64 = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentHash(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExactGroup {
    pub hash: ContentHash,
    pub size: u64,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HashError {
    Io { path: PathBuf, message: String },
}

pub fn group_exact(files: &[FileEntry]) -> Result<Vec<ExactGroup>, HashError> {
    let mut by_size: HashMap<u64, Vec<&FileEntry>> = HashMap::new();
    for file in files {
        by_size.entry(file.size).or_default().push(file);
    }

    let mut groups = Vec::new();
    for (size, entries) in by_size {
        if entries.len() < 2 {
            continue;
        }

        let mut by_prefix: HashMap<blake3::Hash, Vec<&FileEntry>> = HashMap::new();
        for entry in entries {
            let prefix = hash_prefix(&entry.path)?;
            by_prefix.entry(prefix).or_default().push(entry);
        }

        for (prefix, same_prefix) in by_prefix {
            if same_prefix.len() < 2 {
                continue;
            }
            let mut by_full: HashMap<blake3::Hash, Vec<&FileEntry>> = HashMap::new();
            for entry in same_prefix {
                let full = if entry.size <= PREFIX_LEN {
                    prefix
                } else {
                    hash_file(&entry.path)?
                };
                by_full.entry(full).or_default().push(entry);
            }
            for (full, same_full) in by_full {
                if same_full.len() < 2 {
                    continue;
                }
                let mut paths: Vec<PathBuf> =
                    same_full.iter().map(|entry| entry.path.clone()).collect();
                paths.sort();
                groups.push(ExactGroup {
                    hash: ContentHash(full.to_hex().to_string()),
                    size,
                    paths,
                });
            }
        }
    }

    groups.sort_by(|a, b| a.paths[0].cmp(&b.paths[0]));
    Ok(groups)
}

fn hash_prefix(path: &Path) -> Result<blake3::Hash, HashError> {
    let file = File::open(path).map_err(|err| io_error(path, err))?;
    hash_reader(path, file.take(PREFIX_LEN))
}

pub(crate) fn content_hash(path: &Path) -> Result<ContentHash, HashError> {
    hash_file(path).map(|hash| ContentHash(hash.to_hex().to_string()))
}

pub(crate) fn prefix_hash(path: &Path) -> Result<ContentHash, HashError> {
    hash_prefix(path).map(|hash| ContentHash(hash.to_hex().to_string()))
}

fn hash_file(path: &Path) -> Result<blake3::Hash, HashError> {
    let file = File::open(path).map_err(|err| io_error(path, err))?;
    hash_reader(path, file)
}

fn hash_reader(path: &Path, mut reader: impl Read) -> Result<blake3::Hash, HashError> {
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 8192];
    loop {
        let read = reader.read(&mut buf).map_err(|err| io_error(path, err))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hasher.finalize())
}

fn io_error(path: &Path, err: io::Error) -> HashError {
    HashError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    }
}
