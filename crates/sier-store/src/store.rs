//! `.sier` の中身（SQLite）。

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use sier_ooxml::Package;

use crate::{Error, Result};

/// ファイルの種類の目印（`SIER` の ASCII）。SQLite の application_id に入れる。
const APPLICATION_ID: i32 = 0x5349_4552;
/// このアプリが読み書きできるスキーマの版。
const SCHEMA_VERSION: i32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    pub id: i64,
    pub parent: Option<i64>,
    pub author: String,
    /// 例: `2026-09-12T14:03:21Z`
    pub created_at: String,
    pub message: String,
    pub part_count: i64,
    /// パーツの合計サイズ（バイト）
    pub size: i64,
}

/// 保存の結果。内容が前回と同じなら、新しいリビジョンは作らない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Commit {
    Created(Revision),
    Unchanged(Revision),
}

impl Commit {
    pub fn revision(&self) -> &Revision {
        match self {
            Commit::Created(r) | Commit::Unchanged(r) => r,
        }
    }

    pub fn is_new(&self) -> bool {
        matches!(self, Commit::Created(_))
    }
}

/// 監査用の記録（自動マージ・取り込み・書き出しなど、計画書 §4.3）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: i64,
    pub revision: Option<i64>,
    pub kind: String,
    pub detail: String,
    pub created_at: String,
}

#[derive(Debug)]
pub struct Store {
    connection: Connection,
    path: PathBuf,
}

impl Store {
    /// 既にあれば開き、無ければ作る。
    pub fn open_or_create(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if path.exists() {
            Self::open(path)
        } else {
            Self::create(path)
        }
    }

    pub fn create(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let connection = Connection::open(&path)?;
        configure(&connection)?;
        connection.execute_batch(&format!(
            "PRAGMA application_id = {APPLICATION_ID};
             PRAGMA user_version = {SCHEMA_VERSION};
             {SCHEMA}"
        ))?;
        Ok(Self { connection, path })
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let connection = Connection::open(&path)?;
        configure(&connection)?;

        let application_id: i32 =
            connection.query_row("PRAGMA application_id", [], |row| row.get(0))?;
        if application_id != APPLICATION_ID {
            return Err(Error::NotSierFile(path.display().to_string()));
        }
        let version: i32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(Error::UnsupportedSchema {
                found: version,
                supported: SCHEMA_VERSION,
            });
        }
        // 古い .sier に後から足したテーブルを補う（すべて IF NOT EXISTS）
        connection.execute_batch(SCHEMA)?;
        Ok(Self { connection, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 保存＝リビジョンの追加。内容が前回と同じなら追加しない。
    pub fn commit(&mut self, package: &Package, author: &str, message: &str) -> Result<Commit> {
        let head = self.head()?;
        let mut parts = Vec::new();
        for name in package.part_names() {
            let data = package.read_part(name)?;
            parts.push((name.to_owned(), hash(&data), data));
        }

        if let Some(head) = &head
            && self.parts_of(head.id)?
                == parts
                    .iter()
                    .map(|(n, h, _)| (n.clone(), h.clone()))
                    .collect::<Vec<_>>()
        {
            return Ok(Commit::Unchanged(head.clone()));
        }

        let created_at = now();
        let size: i64 = parts.iter().map(|(_, _, d)| d.len() as i64).sum();
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "INSERT INTO revisions (parent_id, author, created_at, message, part_count, size)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                head.as_ref().map(|r| r.id),
                author,
                created_at,
                message,
                parts.len() as i64,
                size
            ],
        )?;
        let id = transaction.last_insert_rowid();

        {
            let mut insert_blob = transaction
                .prepare("INSERT OR IGNORE INTO blobs (hash, size, data) VALUES (?1, ?2, ?3)")?;
            let mut insert_part = transaction.prepare(
                "INSERT INTO revision_parts (revision_id, ordinal, name, blob_hash)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (ordinal, (name, hash, data)) in parts.iter().enumerate() {
                insert_blob.execute(params![hash, data.len() as i64, data])?;
                insert_part.execute(params![id, ordinal as i64, name, hash])?;
            }
        }
        transaction.commit()?;

        Ok(Commit::Created(self.revision(id)?))
    }

    /// 新しい順のリビジョン一覧。
    pub fn log(&self) -> Result<Vec<Revision>> {
        let mut statement = self
            .connection
            .prepare(&format!("{SELECT_REVISION} ORDER BY id DESC"))?;
        let rows = statement.query_map([], read_revision)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn head(&self) -> Result<Option<Revision>> {
        let mut statement = self
            .connection
            .prepare(&format!("{SELECT_REVISION} ORDER BY id DESC LIMIT 1"))?;
        Ok(statement.query_row([], read_revision).optional()?)
    }

    pub fn revision(&self, id: i64) -> Result<Revision> {
        let mut statement = self
            .connection
            .prepare(&format!("{SELECT_REVISION} WHERE id = ?1"))?;
        statement
            .query_row([id], read_revision)
            .optional()?
            .ok_or(Error::RevisionNotFound(id))
    }

    /// そのリビジョンのブックを取り出す。
    pub fn package(&self, revision: i64) -> Result<Package> {
        let mut statement = self.connection.prepare(
            "SELECT p.name, b.data FROM revision_parts p
             JOIN blobs b ON b.hash = p.blob_hash
             WHERE p.revision_id = ?1 ORDER BY p.ordinal",
        )?;
        let parts: Vec<(String, Vec<u8>)> = statement
            .query_map([revision], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        if parts.is_empty() {
            return Err(Error::RevisionNotFound(revision));
        }
        Ok(Package::from_parts(parts)?)
    }

    /// 客提出用の xlsx（履歴なしの現時点スナップショット、計画書 §6.2）。
    pub fn export_xlsx(&self, revision: i64) -> Result<Vec<u8>> {
        Ok(self.package(revision)?.to_bytes()?)
    }

    pub fn record_event(&self, revision: Option<i64>, kind: &str, detail: &str) -> Result<()> {
        self.connection.execute(
            "INSERT INTO events (revision_id, kind, detail, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![revision, kind, detail, now()],
        )?;
        Ok(())
    }

    pub fn events(&self) -> Result<Vec<Event>> {
        let mut statement = self.connection.prepare(
            "SELECT id, revision_id, kind, detail, created_at FROM events ORDER BY id DESC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Event {
                id: row.get(0)?,
                revision: row.get(1)?,
                kind: row.get(2)?,
                detail: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// その版の中身を表す指紋。別のファイルの版と「同じ内容か」を比べるのに使う。
    pub fn fingerprint(&self, revision: i64) -> Result<String> {
        let mut statement = self.connection.prepare(
            "SELECT name, blob_hash FROM revision_parts WHERE revision_id = ?1 ORDER BY ordinal",
        )?;
        let mut hasher = Sha256::new();
        let rows = statement.query_map([revision], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut found = false;
        for row in rows {
            let (name, hash) = row?;
            hasher.update(name.as_bytes());
            hasher.update(b"\0");
            hasher.update(hash.as_bytes());
            hasher.update(b"\n");
            found = true;
        }
        if !found {
            return Err(Error::RevisionNotFound(revision));
        }
        Ok(hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect())
    }

    /// その指紋の版を自分が持っているか。自分の履歴にあるか、取り込み済みなら `true`。
    pub fn has_fingerprint(&self, fingerprint: &str) -> Result<bool> {
        let merged: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM merged WHERE fingerprint = ?1",
            [fingerprint],
            |row| row.get(0),
        )?;
        if merged > 0 {
            return Ok(true);
        }
        for revision in self.log()? {
            if self.fingerprint(revision.id)? == fingerprint {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 相手の版を取り込んだことを覚えておく（次に比べたときに「持っている」と分かるように）。
    pub fn record_merged(&self, fingerprint: &str, revision: i64) -> Result<()> {
        self.connection.execute(
            "INSERT OR REPLACE INTO merged (fingerprint, revision_id, created_at) VALUES (?1, ?2, ?3)",
            params![fingerprint, revision, now()],
        )?;
        Ok(())
    }

    /// 貯めているパーツの数（同じ内容は 1 つに共有される）。
    pub fn blob_count(&self) -> Result<i64> {
        Ok(self
            .connection
            .query_row("SELECT COUNT(*) FROM blobs", [], |row| row.get(0))?)
    }

    fn parts_of(&self, revision: i64) -> Result<Vec<(String, String)>> {
        let mut statement = self.connection.prepare(
            "SELECT name, blob_hash FROM revision_parts WHERE revision_id = ?1 ORDER BY ordinal",
        )?;
        let rows = statement.query_map([revision], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn configure(connection: &Connection) -> Result<()> {
    // 同期フォルダに置くので、別ファイル（-wal）を作る WAL は使わない
    connection.execute_batch(
        "PRAGMA journal_mode = DELETE;
         PRAGMA synchronous = FULL;
         PRAGMA foreign_keys = ON;",
    )?;
    Ok(())
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS blobs (
    hash TEXT PRIMARY KEY,
    size INTEGER NOT NULL,
    data BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS revisions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    parent_id INTEGER REFERENCES revisions(id),
    author TEXT NOT NULL,
    created_at TEXT NOT NULL,
    message TEXT NOT NULL DEFAULT '',
    part_count INTEGER NOT NULL,
    size INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS revision_parts (
    revision_id INTEGER NOT NULL REFERENCES revisions(id),
    ordinal INTEGER NOT NULL,
    name TEXT NOT NULL,
    blob_hash TEXT NOT NULL REFERENCES blobs(hash),
    PRIMARY KEY (revision_id, ordinal)
);
CREATE TABLE IF NOT EXISTS merged (
    fingerprint TEXT PRIMARY KEY,
    revision_id INTEGER NOT NULL REFERENCES revisions(id),
    created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    revision_id INTEGER REFERENCES revisions(id),
    kind TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
";

const SELECT_REVISION: &str =
    "SELECT id, parent_id, author, created_at, message, part_count, size FROM revisions";

fn read_revision(row: &rusqlite::Row) -> rusqlite::Result<Revision> {
    Ok(Revision {
        id: row.get(0)?,
        parent: row.get(1)?,
        author: row.get(2)?,
        created_at: row.get(3)?,
        message: row.get(4)?,
        part_count: row.get(5)?,
        size: row.get(6)?,
    })
}

fn hash(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// ログイン名（記録する「誰が」の既定値）。
pub fn default_author() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "unknown".to_owned())
}

/// 現在時刻を `2026-09-12T14:03:21Z` の形にする。
fn now() -> String {
    format_time(std::time::SystemTime::now())
}

/// 時刻を `2026-09-12T03:28:19Z` の形にする（UTC）。
pub fn format_time(time: std::time::SystemTime) -> String {
    let seconds = time
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let (y, m, d) = civil_date(days);
    let (h, mi, s) = (rest / 3600, rest / 60 % 60, rest % 60);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// 1970-01-01 からの日数を年月日にする。
fn civil_date(days_from_1970: i64) -> (i64, i64, i64) {
    let z = days_from_1970 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_look_like_rfc3339() {
        assert_eq!(civil_date(0), (1970, 1, 1));
        assert_eq!(civil_date(20_708), (2026, 9, 12));
        let text = now();
        assert_eq!(text.len(), 20, "{text}");
        assert!(text.starts_with("20") && text.ends_with('Z'), "{text}");
    }
}
