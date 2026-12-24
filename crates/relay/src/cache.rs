use rusqlite::{Connection, ErrorCode, OptionalExtension, params};
use std::fmt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

const DAMAGED_EXTENSION: &str = "damaged";
const CREATE_TABLE: &str = "CREATE TABLE IF NOT EXISTS cache (
    key TEXT PRIMARY KEY,
    body TEXT NOT NULL,
    expires_at INTEGER NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS cache_by_expiry ON cache (expires_at);";

pub struct Cache {
    connection: Mutex<Connection>,
}

impl Cache {
    pub fn open(path: &Path) -> Result<Self, CacheError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }

        match Self::open_file(path) {
            Err(error) if error.is_damage() => {
                move_aside(path)?;
                Self::open_file(path)
            }
            outcome => outcome,
        }
    }

    fn open_file(path: &Path) -> Result<Self, CacheError> {
        let connection = Connection::open(path)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        Self::from_connection(connection)
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn open_in_memory() -> Result<Self, CacheError> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(connection: Connection) -> Result<Self, CacheError> {
        connection.execute_batch(CREATE_TABLE)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    pub fn get(&self, key: &str, now: i64) -> Result<Option<String>, CacheError> {
        let connection = self.connection();
        connection
            .query_row(
                "SELECT body FROM cache WHERE key = ?1 AND expires_at > ?2",
                params![key, now],
                |row| row.get(0),
            )
            .optional()
            .map_err(CacheError::from)
    }

    pub fn put(
        &self,
        key: &str,
        body: &str,
        expires_at: i64,
        now: i64,
        max_entries: usize,
    ) -> Result<(), CacheError> {
        let connection = self.connection();
        connection.execute(
            "INSERT INTO cache (key, body, expires_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET body = excluded.body, expires_at = excluded.expires_at",
            params![key, body, expires_at],
        )?;
        prune(&connection, now, max_entries).map_err(CacheError::from)
    }

    pub fn prune(&self, now: i64, max_entries: usize) -> Result<(), CacheError> {
        let connection = self.connection();
        prune(&connection, now, max_entries).map_err(CacheError::from)
    }

    #[cfg(test)]
    pub(crate) fn drop_table_for_test(&self) {
        self.connection().execute_batch("DROP TABLE cache").unwrap();
    }

    pub fn count(&self) -> Result<usize, CacheError> {
        let connection = self.connection();
        let count: i64 =
            connection.query_row("SELECT COUNT(*) FROM cache", [], |row| row.get(0))?;
        Ok(count as usize)
    }
}

fn move_aside(path: &Path) -> std::io::Result<()> {
    for suffix in ["-wal", "-shm"] {
        let mut side = path.as_os_str().to_owned();
        side.push(suffix);
        match std::fs::remove_file(&side) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }

    std::fs::rename(path, path.with_extension(DAMAGED_EXTENSION))
}

fn prune(connection: &Connection, now: i64, max_entries: usize) -> rusqlite::Result<()> {
    connection.execute("DELETE FROM cache WHERE expires_at <= ?1", [now])?;

    if max_entries == 0 {
        return Ok(());
    }

    let count: i64 = connection.query_row("SELECT COUNT(*) FROM cache", [], |row| row.get(0))?;
    let excess = count - max_entries as i64;
    if excess > 0 {
        connection.execute(
            "DELETE FROM cache WHERE key IN (
                SELECT key FROM cache ORDER BY expires_at, rowid LIMIT ?1
            )",
            [excess],
        )?;
    }

    Ok(())
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug)]
pub enum CacheError {
    Io(std::io::Error),
    Sqlite(rusqlite::Error),
}

impl CacheError {
    fn is_damage(&self) -> bool {
        matches!(
            self,
            Self::Sqlite(error) if matches!(
                error.sqlite_error_code(),
                Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
            )
        )
    }
}

impl fmt::Display for CacheError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "cache i/o error: {error}"),
            Self::Sqlite(error) => write!(formatter, "cache database error: {error}"),
        }
    }
}

impl std::error::Error for CacheError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Sqlite(error) => Some(error),
        }
    }
}

impl From<std::io::Error> for CacheError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<rusqlite::Error> for CacheError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

#[cfg(test)]
mod tests {
    use super::{Cache, now};
    use tempfile::TempDir;

    #[test]
    fn a_missing_key_has_no_value() {
        let cache = Cache::open_in_memory().unwrap();

        assert_eq!(cache.get("missing", 100).unwrap(), None);
    }

    #[test]
    fn a_fresh_value_round_trips() {
        let cache = Cache::open_in_memory().unwrap();
        cache.put("key", "body", 200, 100, 100).unwrap();

        assert_eq!(cache.get("key", 100).unwrap(), Some("body".to_owned()));
    }

    #[test]
    fn an_expired_value_is_not_returned() {
        let cache = Cache::open_in_memory().unwrap();
        cache.put("key", "body", 100, 50, 100).unwrap();

        assert_eq!(cache.get("key", 100).unwrap(), None);
    }

    #[test]
    fn putting_the_same_key_replaces_the_body() {
        let cache = Cache::open_in_memory().unwrap();
        cache.put("key", "first", 200, 100, 100).unwrap();
        cache.put("key", "second", 300, 100, 100).unwrap();

        assert_eq!(cache.get("key", 100).unwrap(), Some("second".to_owned()));
        assert_eq!(cache.count().unwrap(), 1);
    }

    #[test]
    fn the_cache_evicts_the_value_that_expires_first() {
        let cache = Cache::open_in_memory().unwrap();
        cache.put("first", "one", 110, 100, 2).unwrap();
        cache.put("second", "two", 120, 100, 2).unwrap();
        cache.put("third", "three", 130, 100, 2).unwrap();

        assert_eq!(cache.count().unwrap(), 2);
        assert_eq!(cache.get("first", 100).unwrap(), None);
        assert_eq!(cache.get("second", 100).unwrap(), Some("two".to_owned()));
        assert_eq!(cache.get("third", 100).unwrap(), Some("three".to_owned()));
    }

    #[test]
    fn pruning_removes_expired_values() {
        let cache = Cache::open_in_memory().unwrap();
        cache.put("expired", "old", 100, 50, 100).unwrap();
        cache.put("fresh", "new", 300, 100, 100).unwrap();

        cache.prune(100, 100).unwrap();

        assert_eq!(cache.count().unwrap(), 1);
        assert_eq!(cache.get("expired", 100).unwrap(), None);
    }

    #[test]
    fn the_cache_survives_reopening() {
        let temporary = TempDir::new().unwrap();
        let path = temporary.path().join("relay-cache.db");

        {
            let cache = Cache::open(&path).unwrap();
            cache.put("key", "body", 200, 100, 100).unwrap();
        }

        let cache = Cache::open(&path).unwrap();
        assert_eq!(cache.get("key", 100).unwrap(), Some("body".to_owned()));
    }

    #[test]
    fn a_damaged_cache_is_moved_aside_and_started_again() {
        let temporary = TempDir::new().unwrap();
        let path = temporary.path().join("relay-cache.db");
        std::fs::write(&path, b"this is not a database, only text").unwrap();

        let cache = Cache::open(&path).unwrap();
        cache.put("key", "body", 200, 100, 100).unwrap();

        assert_eq!(cache.get("key", 100).unwrap(), Some("body".to_owned()));
        assert!(temporary.path().join("relay-cache.damaged").is_file());
    }

    #[test]
    fn a_panic_while_the_cache_is_held_does_not_disable_it() {
        let cache = std::sync::Arc::new(Cache::open_in_memory().unwrap());
        let held = cache.clone();
        let panicked = std::thread::spawn(move || {
            let _connection = held.connection();
            panic!("boom");
        })
        .join();
        assert!(panicked.is_err());

        cache.put("key", "body", 200, 100, 100).unwrap();

        assert_eq!(cache.get("key", 100).unwrap(), Some("body".to_owned()));
    }

    #[test]
    fn the_current_time_is_after_the_epoch() {
        assert!(now() > 0);
    }
}
