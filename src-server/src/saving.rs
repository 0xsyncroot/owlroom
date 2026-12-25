//! Writes the config down while the server goes on. A disk can take many
//! seconds for one small file, when the machine is busy, the file is on a
//! network or a virus scanner looks at it first, and nobody who comes in may
//! wait for that.

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::{Mutex, watch};
use tokio::task::JoinHandle;

use crate::auth::ServerConfig;

pub(crate) struct Saving {
    asked: watch::Sender<u64>,
    done: watch::Receiver<u64>,
}

impl Saving {
    /// The task ends once this is dropped and everything asked for is written.
    pub(crate) fn start(config: Arc<Mutex<ServerConfig>>, path: PathBuf) -> (Self, JoinHandle<()>) {
        let (asked, mut asks) = watch::channel(0);
        let (written, done) = watch::channel(0);
        let task = tokio::spawn(async move {
            // One at a time, so an older state never lands on a newer one.
            // What is asked for meanwhile is one write, not one each.
            while asks.changed().await.is_ok() {
                let upto = *asks.borrow_and_update();
                let now = config.lock().await.clone();
                let path = path.clone();
                let saved =
                    tokio::task::spawn_blocking(move || now.save(&path).map_err(|e| e.to_string()));
                if let Err(e) = saved.await.unwrap_or_else(|e| Err(e.to_string())) {
                    tracing::warn!(target: "claudette::ws", error = %e, "the list of paired people was not saved");
                }
                let _ = written.send(upto);
            }
        });
        (Self { asked, done }, task)
    }

    /// Call after a change to the config.
    pub(crate) fn soon(&self) -> u64 {
        self.asked.send_modify(|asks| *asks += 1);
        *self.asked.borrow()
    }

    /// [`Self::soon`], and wait until it is on the disk.
    pub(crate) async fn done(&self) {
        let upto = self.soon();
        let _ = self.done.clone().wait_for(|done| *done >= upto).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(path: &std::path::Path) -> usize {
        ServerConfig::load_or_create(path).unwrap().sessions.len()
    }

    #[tokio::test]
    async fn everything_is_on_the_disk_once_it_ends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let config = Arc::new(Mutex::new(ServerConfig::load_or_create(&path).unwrap()));
        let (saving, task) = Saving::start(Arc::clone(&config), path.clone());
        for n in 0..20 {
            let mut config = config.lock().await;
            let token = config.auth.pairing_token.clone();
            config.pair(&token, &format!("Person {n}")).unwrap();
            saving.soon();
        }
        drop(saving);
        task.await.unwrap();
        assert_eq!(saved(&path), 20);
    }

    #[tokio::test]
    async fn waits_for_the_disk_when_asked_to() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("server.toml");
        let config = Arc::new(Mutex::new(ServerConfig::load_or_create(&path).unwrap()));
        let (saving, _task) = Saving::start(Arc::clone(&config), path.clone());
        let token = config.lock().await.auth.pairing_token.clone();
        let session = config.lock().await.pair(&token, "Person").unwrap();
        saving.done().await;
        assert_eq!(saved(&path), 1);
        config.lock().await.revoke_session(&session);
        saving.done().await;
        assert_eq!(saved(&path), 0);
    }
}
