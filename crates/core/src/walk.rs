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

pub fn list_files(root: &Path) -> Result<Vec<FileEntry>, WalkError> {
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
    walk_dir(&root, &mut files)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn absolute_root(root: &Path) -> Result<PathBuf, WalkError> {
    if root.is_absolute() {
        return Ok(root.to_path_buf());
    }
    let cwd = std::env::current_dir().map_err(|err| io_error(root, err))?;
    Ok(cwd.join(root))
}

fn walk_dir(dir: &Path, files: &mut Vec<FileEntry>) -> Result<(), WalkError> {
    let entries = fs::read_dir(dir).map_err(|err| io_error(dir, err))?;
    for entry in entries {
        let entry = entry.map_err(|err| io_error(dir, err))?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|err| io_error(&path, err))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            walk_dir(&path, files)?;
            continue;
        }
        if !file_type.is_file() || is_apple_clutter(&path) {
            continue;
        }
        let meta = fs::symlink_metadata(&path).map_err(|err| io_error(&path, err))?;
        if !meta.file_type().is_file() {
            continue;
        }
        files.push(entry_from_metadata(&path, &meta)?);
    }
    Ok(())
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
