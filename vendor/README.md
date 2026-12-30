# vendor/

Where the app keeps `yt-dlp.exe`, the one program it runs. Everything in here except
this file is gitignored; do not add an exception, git never forgets a blob.

- Run from inside the repo, the app reads and writes this folder.
- `scripts/publish.ps1` copies `yt-dlp.exe` from here next to the published app, unless
  it is called with `-NoVendor`.

You usually do not need to put anything here yourself: the app's **Install** button
downloads yt-dlp from <https://github.com/yt-dlp/yt-dlp/releases/latest>, and it updates
itself on every start.

`node.exe` is optional. When it is here it is handed to yt-dlp, which can use it to solve
YouTube's JavaScript challenges. Try it if downloads keep failing with HTTP 403 even with
the newest yt-dlp.

ffmpeg and ffprobe are no longer used.
