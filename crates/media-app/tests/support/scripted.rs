//! Downloads that send only what a test tells them to, and results for them to start from.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use media_app::BoxFuture;
use media_core::model::{AudioFormat, PlaylistInfo, PlaylistTrack, VideoFormat};
use media_core::services::Detection;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use super::{Window, video};

/// One call of a download. Dropping it ends the work.
pub struct Run<R, L> {
    pub request: R,
    pub lines: UnboundedSender<L>,
    pub cancel: CancellationToken,
    _end: oneshot::Sender<()>,
}

impl<R, L> Run<R, L> {
    #[track_caller]
    pub fn send(&self, line: L) {
        assert!(self.lines.send(line).is_ok(), "nobody listens");
    }
}

pub struct Script<R, L>(Arc<Mutex<VecDeque<Run<R, L>>>>);

impl<R, L> Script<R, L> {
    #[track_caller]
    pub fn next(&self, window: &mut Window) -> Run<R, L> {
        window.wait_until("a download starts", |_| self.waiting() > 0);
        let run = self.0.lock().expect("runs").pop_front();
        run.expect("a download")
    }

    pub fn waiting(&self) -> usize {
        self.0.lock().expect("runs").len()
    }
}

type Fake<R, L> =
    Box<dyn Fn(R, UnboundedSender<L>, CancellationToken) -> BoxFuture<()> + Send + Sync>;

pub fn scripted<R: Send + 'static, L: Send + 'static>() -> (Fake<R, L>, Script<R, L>) {
    let runs = Arc::new(Mutex::new(VecDeque::new()));
    let script = Script(runs.clone());
    let fake: Fake<R, L> = Box::new(move |request, lines, cancel| {
        let (end, ended) = oneshot::channel();
        runs.lock().expect("runs").push_back(Run {
            request,
            lines,
            cancel,
            _end: end,
        });
        Box::pin(async move {
            // Dropping the sender is the signal.
            let _ = ended.await;
        })
    });
    (fake, script)
}

/// A video with 1080p twice, 720p and one sound track.
pub fn full_video(title: &str) -> Detection {
    let format = |id: &str, height: u32, codec: &str| VideoFormat {
        format_id: id.to_owned(),
        ext: "mp4".to_owned(),
        width: height * 16 / 9,
        height,
        fps: Some(30.0),
        vcodec: codec.to_owned(),
        filesize: Some(1_000_000),
    };
    let mut found = video(title);
    if let Some(media) = found.media.as_mut() {
        media.video_formats = vec![
            format("137", 1080, "avc1"),
            format("136", 720, "avc1"),
            format("399", 1080, "av01"),
        ];
        media.audio_formats = vec![AudioFormat {
            format_id: "140".to_owned(),
            ext: "m4a".to_owned(),
            abr: Some(129.0),
            acodec: "mp4a".to_owned(),
            filesize: Some(500_000),
            channels: Some(2),
        }];
    }
    found
}

pub fn playlist(title: &str, songs: &[&str]) -> Detection {
    let tracks = songs
        .iter()
        .enumerate()
        .map(|(position, song)| PlaylistTrack {
            index: position + 1,
            title: (*song).to_owned(),
            author: Some("Singer".to_owned()),
        });
    Detection {
        playlist: Some(PlaylistInfo {
            title: title.to_owned(),
            count: songs.len(),
            tracks: tracks.collect(),
        }),
        ..Detection::default()
    }
}
