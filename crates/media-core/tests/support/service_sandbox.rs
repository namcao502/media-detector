//! One test's folders, its fake yt-dlp and what that fake was asked to do.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use media_core::model::{DownloadLine, NameSource, PlaylistLine, PlaylistTarget};
use media_core::services::{
    DownloadRequest, DownloadTarget, PlaylistDownloadRequest, Tools, run_download, run_playlist,
};
use tempfile::{TempDir, tempdir};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

// Far below the 30 s a slow fake lingers, so waiting for one fails the test.
pub const LIMIT: Duration = Duration::from_secs(15);

pub fn watch_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

pub struct Sandbox {
    root: TempDir,
}

impl Sandbox {
    pub fn new() -> Self {
        let root = tempdir().unwrap();
        fs::create_dir(root.path().join("out")).unwrap();
        Self { root }
    }

    pub fn out(&self) -> PathBuf {
        self.root.path().join("out")
    }

    pub fn tools(&self) -> Tools {
        Tools {
            ytdlp_exe: PathBuf::from(env!("CARGO_BIN_EXE_fake-ytdlp")),
            node_exe: Some(self.root.path().join("node.exe")),
        }
    }

    pub fn answer(&self, id: &str, json: &str) {
        fs::write(self.root.path().join(format!("{id}.json")), json).unwrap();
    }

    /// `<kind> <id> <pid>` for every start of the fake.
    pub fn spawns(&self) -> Vec<String> {
        let log = fs::read_to_string(self.root.path().join("spawns.log")).unwrap_or_default();
        log.lines().map(str::to_owned).collect()
    }

    pub fn pids(&self) -> Vec<u32> {
        let pid = |line: &String| line.rsplit(' ').next().unwrap().parse().unwrap();
        self.spawns().iter().map(pid).collect()
    }

    pub fn request(&self, id: &str, target: DownloadTarget) -> DownloadRequest {
        DownloadRequest {
            url: watch_url(id),
            target,
            source: NameSource {
                title: "Song".to_owned(),
                artist: Some("Artist".to_owned()),
                ..NameSource::default()
            },
            output_dir: Some(self.out().to_string_lossy().into_owned()),
            clean_names: true,
            custom_name: None,
        }
    }

    pub fn start(
        &self,
        request: DownloadRequest,
        cancel: &CancellationToken,
    ) -> UnboundedReceiver<DownloadLine> {
        let (output, lines) = unbounded_channel();
        tokio::spawn(run_download(self.tools(), request, output, cancel.clone()));
        lines
    }

    pub async fn download(&self, request: DownloadRequest) -> Vec<DownloadLine> {
        collect(self.start(request, &CancellationToken::new())).await
    }

    /// Writes the playlist and returns the request for all of it.
    pub fn playlist(&self, id: &str, tracks: &[(&str, &str)]) -> PlaylistDownloadRequest {
        let entries: Vec<_> = tracks
            .iter()
            .map(|(id, title)| serde_json::json!({"id": id, "title": title, "uploader": "Band"}))
            .collect();
        let json = serde_json::json!({"title": "My: List", "entries": entries});
        self.answer(id, &json.to_string());
        PlaylistDownloadRequest {
            url: format!("https://www.youtube.com/playlist?list={id}"),
            target: PlaylistTarget::Audio(media_core::model::AudioTarget::M4a),
            output_dir: Some(self.out().to_string_lossy().into_owned()),
            clean_names: true,
            concurrency: 3,
        }
    }

    pub fn start_playlist(
        &self,
        request: PlaylistDownloadRequest,
        cancel: &CancellationToken,
    ) -> UnboundedReceiver<PlaylistLine> {
        let (output, lines) = unbounded_channel();
        tokio::spawn(run_playlist(self.tools(), request, output, cancel.clone()));
        lines
    }

    pub async fn download_playlist(&self, request: PlaylistDownloadRequest) -> Vec<PlaylistLine> {
        collect(self.start_playlist(request, &CancellationToken::new())).await
    }
}

/// Every line until the service drops its sender.
pub async fn collect<T>(mut lines: UnboundedReceiver<T>) -> Vec<T> {
    let mut collected = Vec::new();
    while let Some(line) = timeout(LIMIT, lines.recv()).await.expect("ends in time") {
        collected.push(line);
    }
    collected
}

pub async fn wait_for<T>(lines: &mut UnboundedReceiver<T>, matches: impl Fn(&T) -> bool) {
    loop {
        let line = timeout(LIMIT, lines.recv()).await.expect("a line in time");
        if matches(&line.expect("the wanted line comes before the end")) {
            return;
        }
    }
}

/// Sorted file names, folders included.
pub fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}
