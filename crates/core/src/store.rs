use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

use crate::ContentHash;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    Io { path: PathBuf, message: String },
    Sqlite(String),
}

pub struct Store {
    conn: Connection,
}

pub fn app_support_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"));
    home.join("Library/Application Support/photo-tool")
}

pub fn open_store(path: &Path) -> Result<Store, StoreError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|err| StoreError::Io {
                path: parent.to_path_buf(),
                message: err.to_string(),
            })?;
        }
    }

    let conn = Connection::open(path).map_err(sqlite_error)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS file_hash (
            path TEXT,
            size INTEGER,
            modified_ms INTEGER,
            blake3 TEXT,
            PRIMARY KEY (path, size, modified_ms)
        );
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT
        );",
    )
    .map_err(sqlite_error)?;

    Ok(Store { conn })
}

impl Store {
    pub fn cached_hash(&self, path: &Path, size: u64, modified_ms: i64) -> Option<ContentHash> {
        let Ok(size) = i64::try_from(size) else {
            return None;
        };
        self.conn
            .query_row(
                "SELECT blake3 FROM file_hash
                 WHERE path = ?1 AND size = ?2 AND modified_ms = ?3",
                params![path_text(path), size, modified_ms],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()
            .map(ContentHash)
    }

    pub fn save_hash(
        &self,
        path: &Path,
        size: u64,
        modified_ms: i64,
        hash: &ContentHash,
    ) -> Result<(), StoreError> {
        let size = i64::try_from(size).map_err(|_| {
            StoreError::Sqlite("file size does not fit in a sqlite integer".to_string())
        })?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO file_hash (path, size, modified_ms, blake3)
                 VALUES (?1, ?2, ?3, ?4)",
                params![path_text(path), size, modified_ms, &hash.0],
            )
            .map_err(sqlite_error)?;
        Ok(())
    }

    pub fn set_last_root(&self, root: &Path) -> Result<(), StoreError> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES ('last_root', ?1)",
                params![path_text(root)],
            )
            .map_err(sqlite_error)?;
        Ok(())
    }

    pub fn last_root(&self) -> Option<PathBuf> {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'last_root'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .ok()
            .flatten()
            .map(PathBuf::from)
    }
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn sqlite_error(err: rusqlite::Error) -> StoreError {
    StoreError::Sqlite(err.to_string())
}
