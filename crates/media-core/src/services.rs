//! Turns a YouTube link into finished files, one at a time or a whole playlist at once.

pub mod detect;
pub mod download;
mod finish;
pub mod playlist_download;
pub mod playlist_orchestrator;

use std::path::PathBuf;

use tokio::sync::mpsc::UnboundedReceiver;

use crate::tools::resolver::{resolve_node_exe, ytdlp_exe_or_default};

pub use detect::{Detection, detect};
pub use download::{DownloadRequest, DownloadTarget, run_download, stem_for};
pub use playlist_download::{PlaylistDownloadRequest, run_playlist};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub ytdlp_exe: PathBuf,
    pub node_exe: Option<PathBuf>,
}

impl Tools {
    pub fn resolve() -> Self {
        Self {
            ytdlp_exe: ytdlp_exe_or_default(),
            node_exe: resolve_node_exe(),
        }
    }

    fn ytdlp_arg(&self) -> String {
        self.ytdlp_exe.to_string_lossy().into_owned()
    }

    fn node_arg(&self) -> Option<String> {
        let node = self.node_exe.as_deref()?;
        Some(node.to_string_lossy().into_owned())
    }
}

/// Runs `work`, handing over each item as it arrives and all of them before returning.
async fn pump<T, I>(
    work: impl Future<Output = T>,
    mut items: UnboundedReceiver<I>,
    mut on_item: impl FnMut(I),
) -> T {
    tokio::pin!(work);
    let result = loop {
        tokio::select! {
            biased;
            Some(item) = items.recv() => on_item(item),
            result = &mut work => break result,
        }
    };
    while let Ok(item) = items.try_recv() {
        on_item(item);
    }
    result
}
