//! Everything the window calls that touches the world, so tests can replace it.

use std::pin::Pin;

use media_core::model::{DownloadLine, PlaylistLine};
use media_core::services::{
    self, Detection, DownloadRequest, PlaylistDownloadRequest, Tools, run_download, run_playlist,
};
use media_core::thumbnail::{self, Thumbnail};
use media_core::tools::installer::{install_ytdlp, update_ytdlp};
use media_core::tools::probe::{YtdlpState, probe_status};
use media_core::tools::rows::RowAction;
use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

pub type Probe = Box<dyn Fn(CancellationToken) -> BoxFuture<YtdlpState> + Send + Sync>;
/// Installs or updates, reporting in lines; `false` means it did not work.
pub type Act = Box<
    dyn Fn(RowAction, UnboundedSender<String>, CancellationToken) -> BoxFuture<bool> + Send + Sync,
>;
pub type Detect = Box<dyn Fn(String, CancellationToken) -> BoxFuture<Detection> + Send + Sync>;

/// The picture at a link, or `None` when there is none to show.
pub type FetchThumbnail = Box<dyn Fn(String) -> BoxFuture<Option<Thumbnail>> + Send + Sync>;

/// Ends once the download has sent its last line.
pub type Download = Box<
    dyn Fn(DownloadRequest, UnboundedSender<DownloadLine>, CancellationToken) -> BoxFuture<()>
        + Send
        + Sync,
>;
pub type DownloadPlaylist = Box<
    dyn Fn(
            PlaylistDownloadRequest,
            UnboundedSender<PlaylistLine>,
            CancellationToken,
        ) -> BoxFuture<()>
        + Send
        + Sync,
>;

/// What was copied last, if it was text.
pub type ReadClipboard = Box<dyn Fn() -> Option<String>>;

pub struct Backend {
    pub probe: Probe,
    pub act: Act,
    pub detect: Detect,
    pub thumbnail: FetchThumbnail,
    pub download: Download,
    pub playlist: DownloadPlaylist,
    pub clipboard: ReadClipboard,
}

impl Backend {
    pub fn live() -> Self {
        Self {
            probe: Box::new(|cancel| Box::pin(probe_status(cancel))),
            act: Box::new(|action, lines, cancel| {
                Box::pin(async move {
                    match action {
                        RowAction::InstallYtdlp => install_ytdlp(&lines, &cancel).await,
                        RowAction::RetryYtdlpUpdate => update_ytdlp(&lines, &cancel).await,
                        RowAction::None => false,
                    }
                })
            }),
            detect: Box::new(|url, cancel| {
                // Resolved now: an install may have just put the tools there.
                Box::pin(async move { services::detect(&Tools::resolve(), &url, &cancel).await })
            }),
            thumbnail: Box::new(|url| Box::pin(async move { thumbnail::fetch(&url).await })),
            download: Box::new(|request, lines, cancel| {
                Box::pin(async move {
                    run_download(Tools::resolve(), request, lines, cancel).await;
                })
            }),
            playlist: Box::new(|request, lines, cancel| {
                Box::pin(async move {
                    run_playlist(Tools::resolve(), request, lines, cancel).await;
                })
            }),
            clipboard: Box::new(|| arboard::Clipboard::new().ok()?.get_text().ok()),
        }
    }
}
