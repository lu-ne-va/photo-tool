use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::params;

use crate::store::Store;

#[derive(Debug)]
pub enum RenameError {
    Rejected(String),
    Missing,
    Failed { path: PathBuf, message: String },
}

pub fn rename_member(store: &Store, member_id: i64, raw_name: &str) -> Result<String, RenameError> {
    let (path, scope_root) = member_path(store, member_id)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| failed(&path, "file name is not valid text"))?;
    let extension = extension_of(file_name);
    let stem = checked_stem(raw_name)?;
    let new_file = match &extension {
        Some(extension) => format!("{stem}.{extension}"),
        None => stem,
    };
    if new_file.as_bytes().len() > 255 {
        return Err(RenameError::Rejected("That name is too long".to_string()));
    }
    let dest = path.with_file_name(&new_file);
    if dest != path {
        if dest.exists() && !same_file(&path, &dest) {
            return Err(RenameError::Rejected(
                "A file with that name is already in this folder".to_string(),
            ));
        }
        fs::rename(&path, &dest).map_err(|err| failed(&path, err.to_string()))?;
        if let Err(err) = store_new_path(store, member_id, &path, &dest) {
            let _ = fs::rename(&dest, &path);
            return Err(err);
        }
    }
    Ok(relative_to(&scope_root, &dest))
}

pub fn checked_stem(raw: &str) -> Result<String, RenameError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(RenameError::Rejected("Enter a file name".to_string()));
    }
    if name == "." || name == ".." {
        return Err(RenameError::Rejected("That name cannot be used".to_string()));
    }
    if name.contains(['/', ':', '\0']) || name.chars().any(|ch| ch.is_control()) {
        return Err(RenameError::Rejected(
            "That name contains a character the file system rejects".to_string(),
        ));
    }
    Ok(name.to_string())
}

fn extension_of(file_name: &str) -> Option<String> {
    let (stem, extension) = file_name.rsplit_once('.')?;
    if stem.is_empty() || extension.is_empty() {
        return None;
    }
    Some(extension.to_string())
}

fn member_path(store: &Store, member_id: i64) -> Result<(PathBuf, PathBuf), RenameError> {
    let row = store
        .connection()
        .query_row(
            "SELECT m.path, s.root
             FROM group_member m
             JOIN duplicate_group g ON g.id = m.group_id
             JOIN scope s ON s.id = g.scope_id
             WHERE m.id = ?1",
            [member_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .map_err(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => RenameError::Missing,
            other => RenameError::Failed {
                path: PathBuf::new(),
                message: other.to_string(),
            },
        })?;
    Ok((PathBuf::from(row.0), PathBuf::from(row.1)))
}

fn store_new_path(
    store: &Store,
    member_id: i64,
    old: &Path,
    new: &Path,
) -> Result<(), RenameError> {
    let old_text = old.to_string_lossy();
    let new_text = new.to_string_lossy();
    let conn = store.connection();
    conn.execute(
        "UPDATE group_member SET path = ?1 WHERE id = ?2",
        params![new_text.as_ref(), member_id],
    )
    .map_err(|err| failed(new, err.to_string()))?;
    conn.execute(
        "UPDATE duplicate_group SET largest_path = ?1 WHERE largest_path = ?2",
        params![new_text.as_ref(), old_text.as_ref()],
    )
    .map_err(|err| failed(new, err.to_string()))?;
    conn.execute(
        "UPDATE file_hash SET path = ?1 WHERE path = ?2",
        params![new_text.as_ref(), old_text.as_ref()],
    )
    .map_err(|err| failed(new, err.to_string()))?;
    Ok(())
}

fn same_file(left: &Path, right: &Path) -> bool {
    let Ok(left) = left.metadata() else {
        return false;
    };
    let Ok(right) = right.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        return left.dev() == right.dev() && left.ino() == right.ino();
    }
    #[cfg(not(unix))]
    {
        let _ = (left, right);
        false
    }
}

fn relative_to(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn failed(path: &Path, message: impl Into<String>) -> RenameError {
    RenameError::Failed {
        path: path.to_path_buf(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::checked_stem;

    #[test]
    fn trim_keeps_a_plain_name() {
        assert_eq!(checked_stem("  photo  ").unwrap(), "photo");
    }

    #[test]
    fn empty_slash_and_dot_are_refused() {
        assert!(checked_stem("   ").is_err());
        assert!(checked_stem("photo/2").is_err());
        assert!(checked_stem("photo:2").is_err());
        assert!(checked_stem(".").is_err());
        assert!(checked_stem("..").is_err());
    }
}
