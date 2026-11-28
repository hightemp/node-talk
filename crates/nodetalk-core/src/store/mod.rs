//! SQLite storage (T-502): connection setup, migrations with backups and
//! a single-writer actor. Repositories (T-503) build on [`Store::call`].

mod migrations;
pub mod repo;
pub mod settings;

pub use migrations::{CURRENT_SCHEMA, migrate_to, user_version};

use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use tokio::sync::oneshot;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database schema {found} is newer than supported {supported}; update NodeTalk")]
    SchemaTooNew { found: u32, supported: u32 },
    #[error("storage thread is not running")]
    Closed,
    #[error("not found: {0}")]
    NotFound(String),
    #[error("file error: {0}")]
    Io(String),
}

/// What [`open_and_migrate`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationReport {
    pub from: u32,
    pub to: u32,
    /// Copy of the database taken before migrating an existing schema.
    pub backup: Option<PathBuf>,
}

fn backup_path(db: &Path, version: u32) -> PathBuf {
    let base = format!("{}.bak-{version}", db.display());
    let mut candidate = PathBuf::from(&base);
    let mut n = 1;
    while candidate.exists() {
        n += 1;
        candidate = PathBuf::from(format!("{base}.{n}"));
    }
    candidate
}

/// Opens (creating if needed) the database, refuses schemas newer than
/// this build, backs up an existing older schema with `VACUUM INTO`, sets
/// connection pragmas and migrates to [`CURRENT_SCHEMA`].
pub fn open_and_migrate(path: &Path) -> Result<(Connection, MigrationReport), StoreError> {
    let conn = Connection::open(path)?;
    let from = user_version(&conn)?;
    if from > CURRENT_SCHEMA {
        return Err(StoreError::SchemaTooNew {
            found: from,
            supported: CURRENT_SCHEMA,
        });
    }
    let backup = if (1..CURRENT_SCHEMA).contains(&from) {
        let dst = backup_path(path, from);
        conn.execute("VACUUM INTO ?1", [dst.to_string_lossy()])?;
        tracing::info!(backup = %dst.display(), from, "database backed up before migration");
        Some(dst)
    } else {
        None
    };
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    migrate_to(&conn, CURRENT_SCHEMA)?;
    Ok((
        conn,
        MigrationReport {
            from,
            to: CURRENT_SCHEMA,
            backup,
        },
    ))
}

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// Handle to the storage thread that owns the only connection. All
/// database work runs there in submission order, so writes never contend.
#[derive(Debug, Clone)]
pub struct Store {
    jobs: mpsc::Sender<Job>,
}

impl Store {
    /// Opens and migrates the database on a dedicated thread.
    pub async fn open(path: &Path) -> Result<Self, StoreError> {
        Ok(Self::open_with_report(path).await?.0)
    }

    pub async fn open_with_report(path: &Path) -> Result<(Self, MigrationReport), StoreError> {
        let (jobs, rx) = mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = oneshot::channel();
        let path = path.to_path_buf();
        std::thread::Builder::new()
            .name("nodetalk-store".into())
            .spawn(move || match open_and_migrate(&path) {
                Ok((mut conn, report)) => {
                    let _ = ready_tx.send(Ok(report));
                    while let Ok(job) = rx.recv() {
                        job(&mut conn);
                    }
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            })
            .expect("spawn storage thread");
        let report = ready_rx.await.map_err(|_| StoreError::Closed)??;
        Ok((Self { jobs }, report))
    }

    /// Runs `f` on the storage thread and returns its result.
    pub async fn call<T, F>(&self, f: F) -> Result<T, StoreError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, StoreError> + Send + 'static,
    {
        let (tx, rx) = oneshot::channel();
        self.jobs
            .send(Box::new(move |conn| {
                let _ = tx.send(f(conn));
            }))
            .map_err(|_| StoreError::Closed)?;
        rx.await.map_err(|_| StoreError::Closed)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_names_never_overwrite() {
        let dir = std::env::temp_dir().join(format!("nt-bak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("x.sqlite");
        let first = backup_path(&db, 1);
        assert_eq!(first, dir.join("x.sqlite.bak-1"));
        std::fs::write(&first, b"").unwrap();
        assert_eq!(backup_path(&db, 1), dir.join("x.sqlite.bak-1.2"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn open_reports_errors_from_the_storage_thread() {
        let dir = std::env::temp_dir().join(format!("nt-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("new.sqlite");
        Connection::open(&db)
            .unwrap()
            .pragma_update(None, "user_version", 7)
            .unwrap();
        assert!(matches!(
            Store::open(&db).await,
            Err(StoreError::SchemaTooNew { found: 7, .. })
        ));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
