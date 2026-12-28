//! Copying and moving between two folders of this device (T-1510): the
//! Files section's F5/F6 when both panes are local. Each item is a job
//! that runs off the async threads, reports progress as
//! [`CoreEvent::LocalJobUpdated`] and can be cancelled. Jobs live in
//! memory only.
//!
//! Nothing half-done ever carries the final name: a file is written to
//! `name.part`, a folder into a hidden `.nodetalk-…` folder next to the
//! target, and renamed when complete. A move on the same drive is a plain
//! rename; across drives the source is removed only after the copy.
//! Symbolic links are not followed (no loops, nothing outside).

use crate::core::{Core, CoreEvent};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum LocalJobState {
    Running,
    Done,
    Failed,
    Cancelled,
}

/// One copy or move of a file or folder on this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LocalJob {
    pub id: String,
    /// The item's name.
    pub name: String,
    pub from: String,
    /// The final path of the copy.
    pub to: String,
    /// A move: the source goes once the copy is complete.
    pub remove_source: bool,
    pub state: LocalJobState,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub files_done: u32,
    pub files_total: u32,
    pub error: Option<String>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

/// What to do when the target name is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clash {
    Fail,
    Replace,
    KeepBoth,
}

#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    #[error("{0}")]
    Invalid(String),
    #[error("{} does not exist", .0.display())]
    NotFound(PathBuf),
    #[error("{} already exists", .0.display())]
    Exists(PathBuf),
    #[error("no such job: {0}")]
    UnknownJob(String),
    #[error("{0}")]
    Io(String),
}

type Trash = Arc<dyn Fn(&Path) -> io::Result<()> + Send + Sync>;

struct Slot {
    job: LocalJob,
    cancel: Arc<AtomicBool>,
}

/// The running and finished jobs of this session.
#[derive(Clone)]
pub struct LocalJobs {
    core: Core,
    trash: Trash,
    /// Tests: a pause after each chunk so a job can be cancelled.
    pause: Option<Duration>,
    jobs: Arc<Mutex<HashMap<String, Slot>>>,
}

/// Jobs kept after they finished (the newest ones).
const KEEP_FINISHED: usize = 50;
const CHUNK: usize = 1024 * 1024;
const EVENT_EVERY: Duration = Duration::from_millis(100);

impl LocalJobs {
    pub fn new(core: Core, trash: Trash, pause: Option<Duration>) -> Self {
        Self {
            core,
            trash,
            pause,
            jobs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Newest first.
    pub fn list(&self) -> Vec<LocalJob> {
        let mut v: Vec<_> = self.lock().values().map(|s| s.job.clone()).collect();
        v.sort_by(|a, b| b.started_at.cmp(&a.started_at).then(b.id.cmp(&a.id)));
        v
    }

    pub fn cancel(&self, id: &str) -> Result<(), CopyError> {
        let jobs = self.lock();
        match jobs.get(id) {
            Some(s) if s.job.state == LocalJobState::Running => {
                s.cancel.store(true, Ordering::Relaxed);
                Ok(())
            }
            _ => Err(CopyError::UnknownJob(id.to_owned())),
        }
    }

    /// Checks the request and starts the job; the copy runs in the
    /// background.
    pub fn start(
        &self,
        from: &Path,
        to_dir: &Path,
        clash: Clash,
        remove_source: bool,
        now: i64,
    ) -> Result<LocalJob, CopyError> {
        if !from.is_absolute() || !to_dir.is_absolute() {
            return Err(CopyError::Invalid("paths must be absolute".into()));
        }
        let meta = from
            .symlink_metadata()
            .map_err(|_| CopyError::NotFound(from.to_path_buf()))?;
        if !to_dir.is_dir() {
            return Err(CopyError::NotFound(to_dir.to_path_buf()));
        }
        let name = from
            .file_name()
            .ok_or_else(|| CopyError::Invalid(format!("{} has no name", from.display())))?;
        let src = std::fs::canonicalize(from).map_err(|e| CopyError::Io(e.to_string()))?;
        let dir = std::fs::canonicalize(to_dir).map_err(|e| CopyError::Io(e.to_string()))?;
        if meta.is_dir() && dir.starts_with(&src) {
            return Err(CopyError::Invalid(format!(
                "{} cannot go into itself",
                from.display()
            )));
        }
        // Paths shown and used keep the caller's form; the canonical ones
        // (`/private/var`, `\\?\C:`) only decide the checks.
        let mut target = to_dir.join(name);
        let mut replace = false;
        if target.symlink_metadata().is_ok() {
            match clash {
                Clash::Fail => return Err(CopyError::Exists(target)),
                Clash::Replace => replace = true,
                Clash::KeepBoth => {
                    target = crate::transfers::unique_save_path(to_dir, &name.to_string_lossy());
                }
            }
        }
        if replace && dir.join(name) == src {
            return Err(CopyError::Exists(target));
        }
        let job = LocalJob {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string_lossy().into_owned(),
            from: from.to_string_lossy().into_owned(),
            to: target.to_string_lossy().into_owned(),
            remove_source,
            state: LocalJobState::Running,
            bytes_done: 0,
            bytes_total: 0,
            files_done: 0,
            files_total: 0,
            error: None,
            started_at: now,
            finished_at: None,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut jobs = self.lock();
            jobs.insert(
                job.id.clone(),
                Slot {
                    job: job.clone(),
                    cancel: cancel.clone(),
                },
            );
            prune(&mut jobs);
        }
        self.core
            .emit(CoreEvent::LocalJobUpdated { job: job.clone() });
        let this = self.clone();
        let (id, from, to) = (job.id.clone(), from.to_path_buf(), target);
        tokio::task::spawn_blocking(move || {
            let mut run = Run {
                jobs: &this,
                id: &id,
                cancel: &cancel,
                last_event: Instant::now(),
            };
            let result = run.go(&from, &to, replace, remove_source);
            let finished = chrono_now();
            this.update(&id, true, |j| {
                j.finished_at = Some(finished);
                match &result {
                    Ok(()) => j.state = LocalJobState::Done,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                        j.state = LocalJobState::Cancelled;
                    }
                    Err(e) => {
                        j.state = LocalJobState::Failed;
                        j.error = Some(e.to_string());
                    }
                }
            });
        });
        Ok(job)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Slot>> {
        self.jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Changes a job and emits it (`force`, or at most every 100 ms).
    fn update(&self, id: &str, force: bool, f: impl FnOnce(&mut LocalJob)) -> bool {
        let job = {
            let mut jobs = self.lock();
            let Some(s) = jobs.get_mut(id) else {
                return false;
            };
            f(&mut s.job);
            s.job.clone()
        };
        if force {
            self.core.emit(CoreEvent::LocalJobUpdated { job });
        }
        true
    }

    fn emit_now(&self, id: &str) {
        if let Some(job) = self.lock().get(id).map(|s| s.job.clone()) {
            self.core.emit(CoreEvent::LocalJobUpdated { job });
        }
    }
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Drops the oldest finished jobs beyond [`KEEP_FINISHED`].
fn prune(jobs: &mut HashMap<String, Slot>) {
    let mut finished: Vec<_> = jobs
        .values()
        .filter(|s| s.job.state != LocalJobState::Running)
        .map(|s| (s.job.started_at, s.job.id.clone()))
        .collect();
    if finished.len() <= KEEP_FINISHED {
        return;
    }
    finished.sort();
    for (_, id) in &finished[..finished.len() - KEEP_FINISHED] {
        jobs.remove(id);
    }
}

/// One job's work (blocking).
struct Run<'a> {
    jobs: &'a LocalJobs,
    id: &'a str,
    cancel: &'a AtomicBool,
    last_event: Instant,
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelled")
}

impl Run<'_> {
    fn go(&mut self, from: &Path, to: &Path, replace: bool, remove_source: bool) -> io::Result<()> {
        // A move on the same drive (and no clash to settle): a rename.
        if remove_source && !replace {
            match std::fs::rename(from, to) {
                Ok(()) => {
                    let (bytes, files) = measure(to);
                    self.jobs.update(self.id, false, |j| {
                        (j.bytes_total, j.bytes_done) = (bytes, bytes);
                        (j.files_total, j.files_done) = (files, files);
                    });
                    return Ok(());
                }
                Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {}
                Err(e) => return Err(e),
            }
        }
        let (bytes, files) = measure(from);
        self.jobs.update(self.id, true, |j| {
            j.bytes_total = bytes;
            j.files_total = files;
        });
        let parent = to
            .parent()
            .ok_or_else(|| io::Error::other("no parent folder"))?;
        let name = to
            .file_name()
            .map_or_else(|| "item".into(), |n| n.to_string_lossy().into_owned());
        let temp = if from.is_dir() {
            parent.join(format!(".nodetalk-{}-{name}", &self.id[..8]))
        } else {
            parent.join(format!("{name}.part"))
        };
        let copied = self.copy(from, &temp);
        if let Err(e) = copied {
            let _ = remove_any(&temp);
            return Err(e);
        }
        if self.cancel.load(Ordering::Relaxed) {
            let _ = remove_any(&temp);
            return Err(cancelled());
        }
        if replace
            && to.symlink_metadata().is_ok()
            && let Err(e) = (self.jobs.trash)(to)
        {
            let _ = remove_any(&temp);
            return Err(e);
        }
        std::fs::rename(&temp, to)?;
        if remove_source {
            remove_any(from)?;
        }
        Ok(())
    }

    fn copy(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        let meta = from.symlink_metadata()?;
        if meta.file_type().is_symlink() {
            return Ok(());
        }
        if meta.is_dir() {
            std::fs::create_dir(to)?;
            let mut entries: Vec<_> = std::fs::read_dir(from)?.filter_map(Result::ok).collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for e in entries {
                if self.cancel.load(Ordering::Relaxed) {
                    return Err(cancelled());
                }
                self.copy(&e.path(), &to.join(e.file_name()))?;
            }
            return Ok(());
        }
        let mut src = std::fs::File::open(from)?;
        let mut dst = std::fs::File::create(to)?;
        let mut buf = vec![0u8; CHUNK];
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(cancelled());
            }
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n])?;
            self.jobs
                .update(self.id, false, |j| j.bytes_done += n as u64);
            if self.last_event.elapsed() >= EVENT_EVERY {
                self.last_event = Instant::now();
                self.jobs.emit_now(self.id);
            }
            if let Some(p) = self.jobs.pause {
                std::thread::sleep(p);
            }
        }
        dst.sync_all()?;
        let _ = std::fs::set_permissions(to, meta.permissions());
        self.jobs.update(self.id, false, |j| j.files_done += 1);
        if let Some(p) = self.jobs.pause {
            std::thread::sleep(p);
        }
        Ok(())
    }
}

/// Bytes and files under `path` (symlinks not followed).
fn measure(path: &Path) -> (u64, u32) {
    let Ok(meta) = path.symlink_metadata() else {
        return (0, 0);
    };
    if meta.file_type().is_symlink() {
        return (0, 0);
    }
    if !meta.is_dir() {
        return (meta.len(), 1);
    }
    std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| measure(&e.path()))
        .fold((0, 0), |(b, f), (b2, f2)| (b + b2, f + f2))
}

fn remove_any(path: &Path) -> io::Result<()> {
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}
