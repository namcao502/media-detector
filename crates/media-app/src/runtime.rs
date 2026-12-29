//! Work runs on tokio; what it leads to is posted back and applied on the UI thread.

use std::cell::RefCell;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_util::sync::CancellationToken;

// Only blocking work is waited for. A tag is rewritten in place, so cutting that short
// would ruin the user's file; the window is already gone by then.
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(10);

/// A change of the state `S`, to be made by the thread that owns it.
pub type Update<S> = Box<dyn FnOnce(&mut S) + Send>;

type Wake = Box<dyn Fn() + Send + Sync>;

pub struct Runtime<S> {
    tokio: RefCell<Option<tokio::runtime::Runtime>>,
    handle: tokio::runtime::Handle,
    cancel: CancellationToken,
    poster: Poster<S>,
    updates: Receiver<Update<S>>,
}

struct Poster<S> {
    sender: Sender<Update<S>>,
    wake: Arc<OnceLock<Wake>>,
}

impl<S> Clone for Poster<S> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
            wake: self.wake.clone(),
        }
    }
}

impl<S> Poster<S> {
    fn post(&self, update: impl FnOnce(&mut S) + Send + 'static) {
        // Nobody listens any more once the window is closed.
        if self.sender.send(Box::new(update)).is_ok()
            && let Some(wake) = self.wake.get()
        {
            wake();
        }
    }
}

impl<S: 'static> Runtime<S> {
    pub fn new() -> io::Result<Self> {
        let tokio = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        let (sender, updates) = channel();
        Ok(Self {
            handle: tokio.handle().clone(),
            tokio: RefCell::new(Some(tokio)),
            cancel: CancellationToken::new(),
            poster: Poster {
                sender,
                wake: Arc::default(),
            },
            updates,
        })
    }

    /// `wake` is called, from any thread, whenever an update is waiting.
    pub fn wake_with(&self, wake: impl Fn() + Send + Sync + 'static) {
        // Only the first one counts; there is one window.
        let _ = self.poster.wake.set(Box::new(wake));
    }

    /// Everything posted since the last call, oldest first.
    pub fn updates(&self) -> Vec<Update<S>> {
        self.updates.try_iter().collect()
    }

    /// Cancelled when the app shuts down.
    pub fn cancel_token(&self) -> CancellationToken {
        self.cancel.child_token()
    }

    /// `None` means the work panicked.
    pub fn run<R: Send + 'static>(
        &self,
        work: impl Future<Output = R> + Send + 'static,
        on_done: impl FnOnce(&mut S, Option<R>) + Send + 'static,
    ) {
        let poster = self.poster.clone();
        let work = self.handle.spawn(work);
        self.handle.spawn(async move {
            let result = work.await.ok();
            poster.post(move |state| on_done(state, result));
        });
    }

    /// Like `run`, for work that blocks its thread.
    pub fn run_blocking<R: Send + 'static>(
        &self,
        work: impl FnOnce() -> R + Send + 'static,
        on_done: impl FnOnce(&mut S, Option<R>) + Send + 'static,
    ) {
        let work = async move { tokio::task::spawn_blocking(work).await.ok() };
        self.run(work, |state, result| on_done(state, result.flatten()));
    }

    /// `on_items` gets everything queued up at once, always before `on_done`.
    pub fn stream<T, R, F>(
        &self,
        work: impl FnOnce(UnboundedSender<T>) -> F,
        on_items: impl Fn(&mut S, Vec<T>) + Send + Sync + 'static,
        on_done: impl FnOnce(&mut S, Option<R>) + Send + 'static,
    ) where
        T: Send + 'static,
        R: Send + 'static,
        F: Future<Output = R> + Send + 'static,
    {
        let (sender, mut items) = unbounded_channel();
        let poster = self.poster.clone();
        let work = self.handle.spawn(work(sender));
        self.handle.spawn(async move {
            let on_items = Arc::new(on_items);
            let mut batch = Vec::new();
            while items.recv_many(&mut batch, usize::MAX).await != 0 {
                let (batch, on_items) = (std::mem::take(&mut batch), on_items.clone());
                poster.post(move |state| on_items(state, batch));
            }
            let result = work.await.ok();
            poster.post(move |state| on_done(state, result));
        });
    }

    /// Dropping the tasks kills their child processes; a stuck one cannot hang the exit.
    pub fn shutdown(&self) {
        self.cancel.cancel();
        if let Some(tokio) = self.tokio.borrow_mut().take() {
            tokio.shutdown_timeout(SHUTDOWN_LIMIT);
        }
    }
}

#[cfg(test)]
mod tests;
