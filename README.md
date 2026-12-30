# Media Detector

A native Windows desktop app for downloading video and audio from YouTube and
YouTube Music.

Paste a link, pick a quality, download.

- Single videos: MP4 at any resolution YouTube offers, MP3 at 192 kbps, or M4A
  with the original sound.
- Playlists: one choice for the whole list, several tracks at once, with retries
  per track.
- Files are named `<title> - <artist>`, and the name can be edited before the
  download.
- Title, artist and cover art are embedded in every file. Files you already have
  can be corrected with **Settings > Fix metadata**.

Written in Rust with [egui](https://github.com/emilk/egui). One exe of about
21 MB, plus `yt-dlp.exe`. No .NET, Python, Node.js or ffmpeg is needed.

64-bit Windows 10 or 11 only.

---

## Installing

There is no published release yet; for now, build it from source (below).

Once there is one, this installs or updates the app for the current user, without
administrator rights:

```powershell
irm https://github.com/namcao502/media-detector/releases/latest/download/install.ps1 | iex
```

It goes to `%LOCALAPPDATA%\Programs\MediaDetector`, gets a Start menu entry, and is
removed from Windows Settings > Apps. Removing it also removes its settings, but
never the music and videos you downloaded.

The exe is not signed, so Windows SmartScreen may show "Windows protected your PC"
on the first start. **More info** > **Run anyway**.

---

## Building

Needs [Rust](https://rustup.rs) 1.95 or newer and the Visual Studio C++ build tools.

```powershell
cargo run -p media-app          # run it
.\scripts\publish.ps1           # release build into publish\
.\scripts\pack.ps1              # the files a GitHub release needs, uploads nothing
```

The first release build takes several minutes, later ones about one.

`publish\` holds `MediaDetector.exe` and, when `vendor\yt-dlp.exe` exists, a copy of
that. Copy the folder anywhere writable and run the exe; it needs nothing else.

---

## yt-dlp

`yt-dlp.exe` does the talking to YouTube and is the only other program the app needs.
When it is missing, the first page offers an **Install** button that downloads it from
the yt-dlp project. The app lets it update itself on every start, because YouTube
changes often and an old copy stops working.

The app only looks in its own `vendor` folder. A yt-dlp installed elsewhere on the PC
is ignored, so a copied folder behaves the same on every machine.

YouTube refuses some downloads at random with HTTP 403. The app tries again by itself,
which is what "try 2 of 5" and "retry 1/5" mean.

---

## Where things go

- Downloads: `Documents\MediaDetector`, changeable in the app.
- Settings and logs: a `data` folder next to the exe, or
  `%LOCALAPPDATA%\MediaDetector\data` when the app's folder cannot be written.
- Run from inside this repo, the app uses the repo's own `data` folder.

Logs hold what yt-dlp printed, which is where the cause of a failed download usually
is. The last 10 runs are kept.

---

## Tests

```powershell
cargo test --workspace
```

No test touches the network, runs the real yt-dlp or opens a window.

---

## Licenses

MP3 files are made with [LAME](https://lame.sourceforge.io/), which is licensed under
the LGPL.

---

## History

This was a Next.js web app, then a WPF app on .NET 10, and is now written in Rust. The
last commit with the C# code is `c14e3a1`. `CLAUDE.md` documents the architecture and
the constraints that are not obvious from the code.
