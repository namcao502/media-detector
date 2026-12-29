//! One download at a time per finished file, across the whole process.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

pub(super) type PathLock = OwnedMutexGuard<()>;

static LOCKS: LazyLock<Mutex<HashMap<String, Weak<AsyncMutex<()>>>>> =
    LazyLock::new(Mutex::default);

/// Waits until nobody else holds `path`, which is compared like Windows compares it.
pub(super) async fn acquire(path: &Path) -> PathLock {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let key = absolute.to_string_lossy().to_lowercase();
    lock_for(key).lock_owned().await
}

fn lock_for(key: String) -> Arc<AsyncMutex<()>> {
    let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(&key).and_then(Weak::upgrade) {
        return lock;
    }
    let lock = Arc::new(AsyncMutex::new(()));
    locks.insert(key, Arc::downgrade(&lock));
    lock
}
