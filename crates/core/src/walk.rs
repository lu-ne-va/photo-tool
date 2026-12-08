use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub size: u64,
    pub modified_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WalkError {
    NotADirectory(PathBuf),
    Io { path: PathBuf, message: String },
}

pub struct ListedFiles {
    pub files: Vec<FileEntry>,
    pub skipped: u64,
}

pub fn list_files(root: &Path) -> Result<Vec<FileEntry>, WalkError> {
    Ok(list_files_with_skips(root)?.files)
}

pub(crate) fn list_files_with_skips(root: &Path) -> Result<ListedFiles, WalkError> {
    list_files_with_skips_progress(root, &mut |_| {})
}

pub(crate) fn list_files_with_skips_progress(
    root: &Path,
    on_file: &mut dyn FnMut(u64),
) -> Result<ListedFiles, WalkError> {
    let meta = match fs::symlink_metadata(root) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(WalkError::NotADirectory(root.to_path_buf()));
        }
        Err(err) => return Err(io_error(root, err)),
    };
    if !meta.file_type().is_dir() {
        return Err(WalkError::NotADirectory(root.to_path_buf()));
    }

    let root = absolute_root(root)?;
    let mut files = Vec::new();
    let mut skipped = 0;
    walk_dir(&root, &mut files, &mut skipped, on_file);
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ListedFiles { files, skipped })
}

fn absolute_root(root: &Path) -> Result<PathBuf, WalkError> {
    if root.is_absolute() {
        return Ok(root.to_path_buf());
    }
    let cwd = std::env::current_dir().map_err(|err| io_error(root, err))?;
    Ok(cwd.join(root))
}

fn walk_dir(
    dir: &Path,
    files: &mut Vec<FileEntry>,
    skipped: &mut u64,
    on_file: &mut dyn FnMut(u64),
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => {
            *skipped += 1;
            return;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                *skipped += 1;
                continue;
            }
        };
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => {
                *skipped += 1;
                continue;
            }
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            walk_dir(&path, files, skipped, on_file);
            continue;
        }
        if !file_type.is_file() || is_apple_clutter(&path) {
            continue;
        }
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(_) => {
                *skipped += 1;
                continue;
            }
        };
        if !meta.file_type().is_file() {
            continue;
        }
        match entry_from_metadata(&path, &meta) {
            Ok(file) => {
                files.push(file);
                on_file(files.len() as u64);
            }
            Err(_) => *skipped += 1,
        }
    }
}

fn entry_from_metadata(path: &Path, meta: &fs::Metadata) -> Result<FileEntry, WalkError> {
    let modified = meta.modified().map_err(|err| io_error(path, err))?;
    let modified_ms = modified
        .duration_since(UNIX_EPOCH)
        .map_err(|err| WalkError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?
        .as_millis();
    let modified_ms = i64::try_from(modified_ms).map_err(|_| WalkError::Io {
        path: path.to_path_buf(),
        message: "modification time is out of range".to_string(),
    })?;
    Ok(FileEntry {
        path: path.to_path_buf(),
        size: meta.len(),
        modified_ms,
    })
}

fn is_apple_clutter(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    let bytes = name.as_encoded_bytes();
    bytes == b".DS_Store" || bytes.starts_with(b"._")
}

fn io_error(path: &Path, err: io::Error) -> WalkError {
    WalkError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    }
}
