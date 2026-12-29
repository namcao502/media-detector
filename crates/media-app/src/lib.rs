//! The egui window over `media-core`.

mod app;
mod backend;
mod metadata_fix;
mod playlist;
mod runtime;
mod settings_store;
mod state;
mod status;
mod ui;
mod video;

pub use app::App;
pub use backend::{
    Act, Backend, BoxFuture, Detect, Download, DownloadPlaylist, FetchThumbnail, Probe,
    ReadClipboard,
};
pub use runtime::Runtime;
pub use settings_store::SettingsStore;
