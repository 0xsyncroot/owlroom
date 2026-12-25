//! A few connections that stay open for the next one who asks.
//!
//! Commands open the database, use it and let go of it. When nobody else has
//! it open at that moment, SQLite copies the write-ahead log into the
//! database and deletes it, and the next command makes a new one. On Windows
//! a virus scanner looks at each of these files first, so while thirty
//! sessions worked, everything waited for that, up to a minute long. With one
//! connection that stays, the log stays too.

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::Connection;

use super::Database;

/// Opened ahead of need. With that many, whoever finds none waits for one to
/// come back, because in a busy moment a new one can take many seconds.
const READY: usize = 12;
/// Then a new one is opened all the same: who has one may ask for a second.
const PATIENCE: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 1000 });
const MOST_IDLE: usize = 16;
/// What each may remember of the database, in KiB. SQLite's own 2 MB would
/// add up, and the system has the file in memory anyway.
const CACHE_KIB: i64 = 512;

static KEPT: Mutex<Vec<Arc<Kept>>> = Mutex::new(Vec::new());

struct Kept {
    path: PathBuf,
    conns: Mutex<Conns>,
    changed: Condvar,
}

#[derive(Default)]
struct Conns {
    idle: Vec<Connection>,
    /// Those that somebody works with.
    out: usize,
}

impl Kept {
    /// One that is free. `None` when a new one is better.
    fn take(&self) -> Option<Connection> {
        let none_is_free = |conns: &mut Conns| conns.idle.is_empty() && conns.out >= READY;
        let mut conns = lock(&self.conns);
        if none_is_free(&mut conns) {
            drop(conns);
            conns = let_others_go_on(|| {
                (self.changed)
                    .wait_timeout_while(lock(&self.conns), PATIENCE, none_is_free)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            });
        }
        let conn = conns.idle.pop()?;
        conns.out += 1;
        Some(conn)
    }
}

/// Do what may take long. Whoever has a connection may be waiting for this
/// very thread before they can give it back, so on a thread of the async
/// runtime another one takes over the tasks meanwhile.
pub(super) fn let_others_go_on<T>(work: impl FnOnce() -> T) -> T {
    use tokio::runtime::{Handle, RuntimeFlavor};
    match Handle::try_current() {
        Ok(runtime) if runtime.runtime_flavor() == RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(work)
        }
        _ => work(),
    }
}

fn kept(path: &Path) -> Option<Arc<Kept>> {
    lock(&KEPT).iter().find(|kept| kept.path == path).cloned()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// While this lives, connections to its database are used again.
#[must_use]
pub struct KeptOpen(Arc<Kept>);

impl Drop for KeptOpen {
    fn drop(&mut self) {
        lock(&KEPT).retain(|kept| !Arc::ptr_eq(kept, &self.0));
        lock(&self.0.conns).idle.clear();
    }
}

/// The connection of a [`Database`], which goes back when it is let go.
pub(super) struct Conn {
    /// `None` only while it is dropped.
    conn: Option<Connection>,
    home: Option<Arc<Kept>>,
}

impl Conn {
    /// Open to nobody else, and closed after use.
    pub(super) fn own(conn: Connection) -> Self {
        Self {
            conn: Some(conn),
            home: None,
        }
    }

    /// A new connection to the database at `path`.
    pub(super) fn new(conn: Connection, path: &Path) -> Self {
        let home = kept(path);
        if let Some(home) = &home {
            lock(&home.conns).out += 1;
            let _ = conn.pragma_update(None, "cache_size", -CACHE_KIB);
        }
        Self {
            conn: Some(conn),
            home,
        }
    }

    /// One that somebody let go of.
    pub(super) fn again(path: &Path) -> Option<Self> {
        let home = kept(path)?;
        let conn = home.take()?;
        Some(Self {
            conn: Some(conn),
            home: Some(home),
        })
    }
}

impl Deref for Conn {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn.as_ref().expect("there until it is dropped")
    }
}

impl DerefMut for Conn {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn.as_mut().expect("there until it is dropped")
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        let (Some(conn), Some(home)) = (self.conn.take(), self.home.take()) else {
            return;
        };
        // Whoever comes next must not get into somebody's open transaction.
        let is_clean = conn.is_autocommit();
        // Under the lock of the list, so none comes back after `KeptOpen` is
        // gone. One that doesn't stay closes after both locks are free.
        let kept = lock(&KEPT);
        let stays = is_clean && kept.iter().any(|kept| Arc::ptr_eq(kept, &home));
        let mut conns = lock(&home.conns);
        conns.out -= 1;
        let spare = if stays && conns.idle.len() < MOST_IDLE {
            conns.idle.push(conn);
            None
        } else {
            Some(conn)
        };
        drop(conns);
        drop(kept);
        home.changed.notify_one();
        drop(spare);
    }
}

impl Database {
    /// Keep the database at `path` open from now on, for a program that works
    /// with it all the time.
    pub fn keep_open(path: &Path) -> Result<KeptOpen, rusqlite::Error> {
        let kept = Arc::new(Kept {
            path: path.to_path_buf(),
            conns: Mutex::default(),
            changed: Condvar::new(),
        });
        lock(&KEPT).push(Arc::clone(&kept));
        let open = KeptOpen(kept);
        // Let go at once: that is the first one that stays.
        Self::open(path)?;
        Ok(open)
    }

    /// Open the connections that a busy moment needs. It may take a while.
    pub fn open_ahead(path: &Path) {
        let ready: Vec<_> = (0..READY).map_while(|_| Self::open(path).ok()).collect();
        drop(ready);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle(open: &KeptOpen) -> usize {
        lock(&open.0.conns).idle.len()
    }

    #[test]
    fn a_connection_is_used_again_and_the_log_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("claudette.db");
        let log = dir.path().join("claudette.db-wal");
        let open = Database::keep_open(&path).unwrap();
        assert_eq!(idle(&open), 1);
        for n in 0..3 {
            let db = Database::open(&path).unwrap();
            assert_eq!(idle(&open), 0);
            db.set_app_setting("n", &n.to_string()).unwrap();
            drop(db);
            assert_eq!(idle(&open), 1);
            assert!(log.exists());
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(db.get_app_setting("n").unwrap().as_deref(), Some("2"));
        let on: i64 = db
            .conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        assert_eq!(on, 1);
    }

    #[test]
    fn only_a_few_stay_and_none_after_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("claudette.db");
        let open = Database::keep_open(&path).unwrap();
        Database::open_ahead(&path);
        assert_eq!(idle(&open), READY);
        let many: Vec<_> = (0..MOST_IDLE + 3)
            .map(|_| Database::open(&path).unwrap())
            .collect();
        drop(many);
        assert_eq!(idle(&open), MOST_IDLE);

        let late = Database::open(&path).unwrap();
        let kept = Arc::clone(&open.0);
        drop(open);
        drop(late);
        assert_eq!(lock(&kept.conns).idle.len(), 0);
        assert!(!dir.path().join("claudette.db-wal").exists());
    }

    #[test]
    fn a_crowd_takes_turns_and_nobody_waits_for_ever() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("claudette.db");
        let open = Database::keep_open(&path).unwrap();
        Database::open_ahead(&path);
        std::thread::scope(|scope| {
            for n in 0..40 {
                let path = &path;
                scope.spawn(move || {
                    let db = Database::open(path).unwrap();
                    db.set_app_setting(&format!("n{n}"), "x").unwrap();
                });
            }
        });
        assert_eq!(lock(&open.0.conns).out, 0);
        assert!(idle(&open) >= READY);

        // Everyone who has one asks for a second.
        let all: Vec<_> = (0..READY).map(|_| Database::open(&path).unwrap()).collect();
        let second = Database::open(&path).unwrap();
        assert_eq!(second.get_app_setting("n39").unwrap().as_deref(), Some("x"));
        drop(all);
    }

    /// Thirty people joined at once: each request had a connection and waited
    /// for its next step, and the threads for these steps all stood in here.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn who_finds_none_does_not_hold_up_those_who_have_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("claudette.db");
        let open = Database::keep_open(&path).unwrap();
        Database::open_ahead(&path);
        let go = Arc::new(tokio::sync::Semaphore::new(0));
        let have = (0..READY).map(|_| {
            let (db, go) = (Database::open(&path).unwrap(), Arc::clone(&go));
            tokio::spawn(async move {
                let _step = go.acquire().await.unwrap();
                tokio::task::yield_now().await;
                drop(db);
            })
        });
        let have: Vec<_> = have.collect();
        let want = (0..6).map(|_| {
            let (path, go) = (path.clone(), Arc::clone(&go));
            tokio::spawn(async move {
                go.add_permits(READY);
                Database::open(&path).unwrap();
            })
        });
        for task in want.collect::<Vec<_>>().into_iter().chain(have) {
            task.await.unwrap();
        }
        assert_eq!(idle(&open), READY, "a new one had to be opened");
    }

    #[test]
    fn an_open_transaction_is_never_handed_on() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("claudette.db");
        let open = Database::keep_open(&path).unwrap();
        let db = Database::open(&path).unwrap();
        db.execute_batch(
            "BEGIN IMMEDIATE; INSERT INTO app_settings (key, value) VALUES ('a', 'b');",
        )
        .unwrap();
        drop(db);
        assert_eq!(idle(&open), 0);
        let next = Database::open(&path).unwrap();
        assert_eq!(next.get_app_setting("a").unwrap(), None);
    }

    #[test]
    fn other_databases_are_closed_as_ever() {
        let dir = tempfile::tempdir().unwrap();
        let open = Database::keep_open(&dir.path().join("one.db")).unwrap();
        let other = dir.path().join("other.db");
        Database::open(&other)
            .unwrap()
            .set_app_setting("a", "b")
            .unwrap();
        assert!(!dir.path().join("other.db-wal").exists());
        assert_eq!(idle(&open), 1);
    }
}
