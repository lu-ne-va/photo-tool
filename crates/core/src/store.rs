use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

use crate::scan::Progress;
use crate::similar::{ColorSignature, Embedding, PhotoFeatures};
use crate::{ContentHash, Group, Member, MemberKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    Io { path: PathBuf, message: String },
    Sqlite(String),
}

pub struct Store {
    conn: Connection,
    path: PathBuf,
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
    let _ = conn.pragma_update(None, "journal_mode", "WAL");
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS file_hash (
            path TEXT,
            size INTEGER,
            modified_ms INTEGER,
            blake3 TEXT,
            PRIMARY KEY (path, size, modified_ms)
        );
        CREATE TABLE IF NOT EXISTS photo_embedding (
            path TEXT,
            size INTEGER,
            modified_ms INTEGER,
            embedding BLOB,
            orientations BLOB,
            crops BLOB,
            color BLOB,
            width INTEGER,
            height INTEGER,
            PRIMARY KEY (path, size, modified_ms)
        );
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT
        );
        CREATE TABLE IF NOT EXISTS scope (
            id INTEGER PRIMARY KEY,
            root TEXT NOT NULL UNIQUE,
            stopped INTEGER NOT NULL DEFAULT 0,
            files_seen INTEGER NOT NULL DEFAULT 0,
            files_hashed INTEGER NOT NULL DEFAULT 0,
            photos_compared INTEGER NOT NULL DEFAULT 0,
            photos_matched INTEGER NOT NULL DEFAULT 0,
            skipped INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS duplicate_group (
            id INTEGER PRIMARY KEY,
            scope_id INTEGER NOT NULL,
            largest_path TEXT NOT NULL,
            reclaimable_bytes INTEGER NOT NULL,
            position INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS group_member (
            id INTEGER PRIMARY KEY,
            group_id INTEGER NOT NULL,
            path TEXT NOT NULL,
            size INTEGER NOT NULL,
            percent INTEGER NOT NULL,
            kind TEXT NOT NULL,
            position INTEGER NOT NULL,
            checked INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS folder (
            id INTEGER PRIMARY KEY,
            scope_id INTEGER NOT NULL,
            parent_id INTEGER,
            rel_path TEXT NOT NULL,
            name TEXT NOT NULL,
            resolved INTEGER NOT NULL DEFAULT 0,
            UNIQUE (scope_id, rel_path)
        );",
    )
    .map_err(sqlite_error)?;
    ensure_column(
        &conn,
        "group_member",
        "checked",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(&conn, "photo_embedding", "orientations", "BLOB")?;
    ensure_column(&conn, "photo_embedding", "crops", "BLOB")?;
    ensure_column(
        &conn,
        "scope",
        "photos_matched",
        "INTEGER NOT NULL DEFAULT 0",
    )?;

    Ok(Store {
        conn,
        path: path.to_path_buf(),
    })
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

    pub fn cached_embedding(
        &self,
        path: &Path,
        size: u64,
        modified_ms: i64,
    ) -> Option<PhotoFeatures> {
        let size = i64::try_from(size).ok()?;
        type Row = (Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>, Vec<u8>, i64, i64);
        let (embedding, orientations, crops, color, width, height): Row = self
            .conn
            .query_row(
                "SELECT embedding, orientations, crops, color, width, height
                 FROM photo_embedding
                 WHERE path = ?1 AND size = ?2 AND modified_ms = ?3",
                params![path_text(path), size, modified_ms],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .optional()
            .ok()
            .flatten()?;
        Some(PhotoFeatures {
            embedding: embedding_from_bytes(&embedding)?,
            orientations: embeddings_from_bytes(&orientations?)?,
            crops: embeddings_from_bytes(&crops?)?,
            color: ColorSignature::from_bytes(&color)?,
            width: u32::try_from(width).ok()?,
            height: u32::try_from(height).ok()?,
            path: path.to_path_buf(),
        })
    }

    pub fn save_embedding(
        &self,
        path: &Path,
        size: u64,
        modified_ms: i64,
        features: &PhotoFeatures,
    ) -> Result<(), StoreError> {
        let size = i64::try_from(size).map_err(|_| {
            StoreError::Sqlite("file size does not fit in a sqlite integer".to_string())
        })?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO photo_embedding
                    (path, size, modified_ms, embedding, orientations, crops,
                     color, width, height)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    path_text(path),
                    size,
                    modified_ms,
                    embedding_bytes(&features.embedding),
                    embeddings_bytes(&features.orientations)?,
                    embeddings_bytes(&features.crops)?,
                    features.color.to_bytes(),
                    i64::from(features.width),
                    i64::from(features.height),
                ],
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

    pub fn scope_id(&self, root: &Path) -> Result<i64, StoreError> {
        let root = canonical_root(root)?;
        if let Some(id) = self.lookup_scope(&root)? {
            return Ok(id);
        }
        self.conn
            .execute(
                "INSERT INTO scope (root) VALUES (?1)",
                params![path_text(&root)],
            )
            .map_err(sqlite_error)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn groups(&self, scope_id: i64) -> Result<Vec<Group>, StoreError> {
        let mut group_stmt = self
            .conn
            .prepare(
                "SELECT id, largest_path, reclaimable_bytes
                 FROM duplicate_group
                 WHERE scope_id = ?1
                 ORDER BY position ASC",
            )
            .map_err(sqlite_error)?;
        let group_rows = group_stmt
            .query_map(params![scope_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(sqlite_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(sqlite_error)?;

        let mut groups = Vec::with_capacity(group_rows.len());
        for (group_id, largest_path, reclaimable_bytes) in group_rows {
            let mut member_stmt = self
                .conn
                .prepare(
                    "SELECT path, size, percent, kind
                     FROM group_member
                     WHERE group_id = ?1
                     ORDER BY position ASC",
                )
                .map_err(sqlite_error)?;
            let members = member_stmt
                .query_map(params![group_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                })
                .map_err(sqlite_error)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(sqlite_error)?;
            let mut decoded = Vec::with_capacity(members.len());
            for (path, size, percent, kind) in members {
                decoded.push(Member {
                    path: PathBuf::from(path),
                    size: u64_from_sql(size)?,
                    percent: u8::try_from(percent).map_err(|_| {
                        StoreError::Sqlite("member percent is out of range".to_string())
                    })?,
                    kind: member_kind(&kind)?,
                });
            }
            groups.push(Group {
                largest_path: PathBuf::from(largest_path),
                members: decoded,
                reclaimable_bytes: u64_from_sql(reclaimable_bytes)?,
            });
        }
        Ok(groups)
    }

    pub fn progress(&self, scope_id: i64) -> Result<Progress, StoreError> {
        let row = self
            .conn
            .query_row(
                "SELECT files_seen, files_hashed, photos_compared, photos_matched, skipped
                 FROM scope WHERE id = ?1",
                params![scope_id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(sqlite_error)?;
        let Some((files_seen, files_hashed, photos_compared, photos_matched, skipped)) = row else {
            return Err(StoreError::Sqlite(format!("unknown scope {scope_id}")));
        };
        Ok(Progress {
            files_seen: u64_from_sql(files_seen)?,
            files_hashed: u64_from_sql(files_hashed)?,
            photos_compared: u64_from_sql(photos_compared)?,
            photos_matched: u64_from_sql(photos_matched)?,
            skipped: u64_from_sql(skipped)?,
        })
    }

    pub(crate) fn database_path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn set_resolved(&self, folder_id: i64, resolved: bool) -> Result<(), StoreError> {
        let updated = self
            .conn
            .execute(
                "UPDATE folder SET resolved = ?1 WHERE id = ?2",
                params![i64::from(resolved), folder_id],
            )
            .map_err(sqlite_error)?;
        if updated == 0 {
            return Err(StoreError::Sqlite(format!("unknown folder {folder_id}")));
        }
        Ok(())
    }

    pub fn set_checked(&self, member_id: i64, checked: bool) -> Result<(), StoreError> {
        let updated = self
            .conn
            .execute(
                "UPDATE group_member SET checked = ?1 WHERE id = ?2",
                params![i64::from(checked), member_id],
            )
            .map_err(sqlite_error)?;
        if updated == 0 {
            return Err(StoreError::Sqlite(format!("unknown member {member_id}")));
        }
        Ok(())
    }

    /// Stores this scan's groups for the canonical root.
    /// A finished scan replaces that scope's groups. A stopped scan stores the
    /// partial groups assembled from the files hashed so far.
    /// Resolved flags from the previous scan are cleared.
    pub(crate) fn write_scan(
        &self,
        root: &Path,
        groups: &[Group],
        progress: Progress,
        stopped: bool,
    ) -> Result<(i64, Vec<(i64, PathBuf)>), StoreError> {
        let scope_id = self.scope_id(root)?;
        self.conn
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(sqlite_error)?;
        let written = self.replace_scope_groups(scope_id, groups, progress, stopped);
        match written {
            Ok(members) => {
                self.conn.execute_batch("COMMIT").map_err(sqlite_error)?;
                Ok((scope_id, members))
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(err)
            }
        }
    }

    fn lookup_scope(&self, root: &Path) -> Result<Option<i64>, StoreError> {
        self.conn
            .query_row(
                "SELECT id FROM scope WHERE root = ?1",
                params![path_text(root)],
                |row| row.get(0),
            )
            .optional()
            .map_err(sqlite_error)
    }

    fn replace_scope_groups(
        &self,
        scope_id: i64,
        groups: &[Group],
        progress: Progress,
        stopped: bool,
    ) -> Result<Vec<(i64, PathBuf)>, StoreError> {
        self.conn
            .execute(
                "DELETE FROM group_member
                 WHERE group_id IN (SELECT id FROM duplicate_group WHERE scope_id = ?1)",
                params![scope_id],
            )
            .map_err(sqlite_error)?;
        self.conn
            .execute(
                "DELETE FROM duplicate_group WHERE scope_id = ?1",
                params![scope_id],
            )
            .map_err(sqlite_error)?;
        self.conn
            .execute(
                "UPDATE folder SET resolved = 0 WHERE scope_id = ?1",
                params![scope_id],
            )
            .map_err(sqlite_error)?;
        self.conn
            .execute(
                "UPDATE scope
                 SET stopped = ?1, files_seen = ?2, files_hashed = ?3,
                     photos_compared = ?4, photos_matched = ?5, skipped = ?6
                 WHERE id = ?7",
                params![
                    i64::from(stopped),
                    sql_u64(progress.files_seen)?,
                    sql_u64(progress.files_hashed)?,
                    sql_u64(progress.photos_compared)?,
                    sql_u64(progress.photos_matched)?,
                    sql_u64(progress.skipped)?,
                    scope_id,
                ],
            )
            .map_err(sqlite_error)?;

        let mut members = Vec::new();
        for (position, group) in groups.iter().enumerate() {
            self.conn
                .execute(
                    "INSERT INTO duplicate_group
                        (scope_id, largest_path, reclaimable_bytes, position)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        scope_id,
                        path_text(&group.largest_path),
                        sql_u64(group.reclaimable_bytes)?,
                        i64::try_from(position).map_err(|_| {
                            StoreError::Sqlite("group position is out of range".to_string())
                        })?,
                    ],
                )
                .map_err(sqlite_error)?;
            let group_id = self.conn.last_insert_rowid();
            for (member_position, member) in group.members.iter().enumerate() {
                self.conn
                    .execute(
                        "INSERT INTO group_member
                            (group_id, path, size, percent, kind, position)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            group_id,
                            path_text(&member.path),
                            sql_u64(member.size)?,
                            i64::from(member.percent),
                            kind_text(member.kind),
                            i64::try_from(member_position).map_err(|_| {
                                StoreError::Sqlite("member position is out of range".to_string())
                            })?,
                        ],
                    )
                    .map_err(sqlite_error)?;
                members.push((self.conn.last_insert_rowid(), member.path.clone()));
            }
        }
        Ok(members)
    }
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn embedding_bytes(embedding: &Embedding) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(embedding.0.len() * 4);
    for value in &embedding.0 {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn embedding_from_bytes(bytes: &[u8]) -> Option<Embedding> {
    if bytes.len() % 4 != 0 {
        return None;
    }
    let mut values = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        values.push(f32::from_le_bytes(chunk.try_into().ok()?));
    }
    Some(Embedding(values))
}

/// Little-endian vector count and per-vector length, then the vectors back to back.
fn embeddings_bytes(embeddings: &[Embedding]) -> Result<Vec<u8>, StoreError> {
    let length = embeddings.first().map_or(0, |embedding| embedding.0.len());
    if embeddings
        .iter()
        .any(|embedding| embedding.0.len() != length)
    {
        return Err(StoreError::Sqlite(
            "vectors in one blob must share a length".to_string(),
        ));
    }
    let too_many = || StoreError::Sqlite("too many embedding values".to_string());
    let count = u32::try_from(embeddings.len()).map_err(|_| too_many())?;
    let length_u32 = u32::try_from(length).map_err(|_| too_many())?;
    let mut bytes = Vec::with_capacity(8 + embeddings.len() * length * 4);
    bytes.extend_from_slice(&count.to_le_bytes());
    bytes.extend_from_slice(&length_u32.to_le_bytes());
    for embedding in embeddings {
        bytes.extend_from_slice(&embedding_bytes(embedding));
    }
    Ok(bytes)
}

fn embeddings_from_bytes(bytes: &[u8]) -> Option<Vec<Embedding>> {
    let count = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let length = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
    let rest = bytes.get(8..)?;
    if rest.len() != count.checked_mul(length)?.checked_mul(4)? {
        return None;
    }
    if length == 0 {
        return Some(vec![Embedding(Vec::new()); count]);
    }
    rest.chunks_exact(length * 4)
        .map(embedding_from_bytes)
        .collect()
}

fn canonical_root(root: &Path) -> Result<PathBuf, StoreError> {
    fs::canonicalize(root).map_err(|err| StoreError::Io {
        path: root.to_path_buf(),
        message: err.to_string(),
    })
}

fn sql_u64(value: u64) -> Result<i64, StoreError> {
    i64::try_from(value)
        .map_err(|_| StoreError::Sqlite("value does not fit in a sqlite integer".to_string()))
}

fn u64_from_sql(value: i64) -> Result<u64, StoreError> {
    u64::try_from(value).map_err(|_| StoreError::Sqlite("stored integer is negative".to_string()))
}

fn kind_text(kind: MemberKind) -> &'static str {
    match kind {
        MemberKind::Exact => "exact",
        MemberKind::Similar => "similar",
        MemberKind::Name => "name",
    }
}

fn member_kind(kind: &str) -> Result<MemberKind, StoreError> {
    match kind {
        "exact" => Ok(MemberKind::Exact),
        "similar" => Ok(MemberKind::Similar),
        "name" => Ok(MemberKind::Name),
        _ => Err(StoreError::Sqlite(format!("unknown member kind {kind}"))),
    }
}

fn sqlite_error(err: rusqlite::Error) -> StoreError {
    StoreError::Sqlite(err.to_string())
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    declaration: &str,
) -> Result<(), StoreError> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(sqlite_error)?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(sqlite_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(sqlite_error)?;
    if names.iter().any(|name| name == column) {
        return Ok(());
    }
    conn.execute(
        &format!("ALTER TABLE {table} ADD COLUMN {column} {declaration}"),
        [],
    )
    .map_err(sqlite_error)?;
    Ok(())
}
