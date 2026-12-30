# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

A native **Windows desktop app** in Rust (egui) that detects and downloads video/audio from YouTube and YouTube Music using `yt-dlp.exe`. Paste a link, pick a quality, download.

It was a Next.js web app, then a WPF app on .NET 10. Both are gone; the last commit with the C# code is `c14e3a1`. `docs/rust-rewrite/` holds the plan, the notes per task (Vietnamese) and the parity checklist; its table "Khác bản C# có chủ ý" in `plan/plan.md` says where the two differ on purpose.

**Windows only**, 64-bit, on purpose.

## Commands

```bash
cargo run -p media-app                                   # run the app
cargo test --workspace                                   # 345 tests, under a minute once built
cargo test -p media-core --test services                 # one group: process, media, golden, metadata, services
cargo test -p media-app --test main_window paste         # one test by name
cargo test -p media-app --test pictures -- --ignored     # pictures of every page into target/ui/egui/
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
cargo run -p media-core --example smoke -- detect <url>  # the services from a terminal, against real YouTube
powershell -File scripts/publish.ps1                     # release build into publish/
```

**Starting the app has side effects**: it runs `yt-dlp -U` on the copy it finds and may write settings. From anywhere inside the repo, `publish/` included, it uses the repo's `data/`. To try something on a clean slate, copy the exe out of the repo first.

A running app locks its exe, so a build of the same profile fails while it is open.

## Layout

| Path | Holds |
|---|---|
| `crates/media-core` | All logic. **No UI dependency**, everything is testable without a window |
| `crates/media-app` | The window: lib `media_app` plus the thin bin `MediaDetector` |
| `scripts/` | `publish` (folder), `pack` (release files, uploads nothing), `install`, `uninstall` |
| `vendor/`, `data/` | Tools and settings of an app run from the repo; gitignored |

`.cargo/config.toml` turns on `+crt-static`: without it the exe needs `VCRUNTIME140.dll`, which a clean PC does not have. Changing that flag rebuilds everything.

## The one external program

`yt-dlp.exe`, looked up in the app's own `vendor/` folder only (`tools/resolver.rs`), never on PATH. A green status has to mean "this copy of the app carries what it needs"; a PATH lookup made it mean "this machine happens to have it".

- **A candidate must be a real executable**, not just a file name: `is_executable` checks the `MZ` signature and a 1 KB floor. A half download or renamed text file would otherwise win. `--version` then answers whether it is the right program.
- `ytdlp_exe_or_default` falls back to an absolute path. A bare name would go through PATH at spawn time.
- The Install button downloads the release exe through a `.part` file, so an interrupted download never leaves a truncated exe.
- `yt-dlp -U` runs at every start. It leaves `yt-dlp.exe.old`, because its own delayed cleanup command dies with our job object; `remove_previous_exe` deletes it at the next check.
- **Node is optional.** If `vendor/node.exe` exists it is passed along as a fallback for YouTube's JavaScript challenges; there is no row or button for it.
- **ffmpeg is not used.** Never add a yt-dlp flag that needs it (`+` in a selector, `-x`, `--embed-*`, `--convert-thumbnails`).

### Homes for `data/` and `vendor/`

`storage/app_paths.rs` picks one home, once, so the two can never disagree: the repo root when a `Cargo.lock` is found above the exe, else beside the exe, else `%LOCALAPPDATA%\MediaDetector` when the exe's folder is not writable. Writability is probed by writing a file, because UAC virtualization makes the permission bits unreliable.

A `settings.json` in the old `%LOCALAPPDATA%\MediaDetector` is still read when the new home has none; saves always go to the new home. It is parsed key by key, so one bad value does not lose the others. Only `main.rs` turns on the log file, so tests never write to `data/logs`.

Downloads go to the user's Documents folder, never inside the app. `output_paths::resolve` accepts an override only when it is a non-empty absolute path; that is the validation boundary.

## yt-dlp command line (`ytdlp/args.rs`, `format_args.rs`)

- `youtube_access` is prepended to **every** call. YouTube gates format URLs behind challenges, and yt-dlp's default client answers 403 on every video (yt-dlp#17456); `web_embedded` needs no PO token. Clients that need one (`mweb`, `ios`, `tv_simply`, `web`) are not an option, yt-dlp skips their formats.
- **HTTP 403 is random**, for roughly a quarter to a third of the calls, and usually gone on the next try. That is why single videos retry on 403 up to 5 times (`services/download.rs`). Other errors are reported at once.
- **`--encoding utf-8` is load-bearing.** The frozen exe ignores `PYTHONIOENCODING` and `PYTHONUTF8`; without the flag every non-ASCII path comes back mangled and names a file that does not exist.
- The url comes last, after `--`, so it can never be read as a flag.
- `-o` gets a literal path. `%` and `$` are escaped with `literal()`, since yt-dlp expands both.
- `--print after_move:@PATH ...` is how the finished file is known. Do not parse "Destination:" or "already downloaded" lines; the C# app did and lost tags. `--print` implies quiet and simulate, hence `--no-quiet --no-simulate`.
- `--fixup never`, because the fixups need ffmpeg.
- **The selectors ask for `[protocol=https]` MP4/M4A streams.** A comma, not `+`, makes yt-dlp deliver two separate files. `[audio_channels<=2]` matters: the 5.1 track is three times the bytes. H.264 comes first up to 1080p, because many players cannot open AV1.
- Only the original sound track is offered (`language_preference`); "best" can otherwise be a dub.

## Architecture

### Processes (`process/`)

- `process::run` is for one-shot commands, `run_track` for a long run whose lines are wanted live. Both go through `spawn::supervise`; every spawn must.
- Each child gets its own **job object** (`process-wrap`). That is why cancel works: killing only the direct child would orphan its descendants.
- stdout and stderr are read together, or a full pipe deadlocks the child. A run is over when both streams end, not when the process exits: the last lines, `@PATH` among them, can arrive after the exit. A leaked grandchild that keeps the pipes open is killed after 2 seconds.
- Lines travel as raw bytes, because tokio's `lines()` fails on the first invalid UTF-8 byte.
- **Hang watchdog**: 5 minutes without a line kills the tree. It limits silence, not total time. A hang is never retried in the same phase, or one wedged track would cost the timeout ten times.
- `open_in_explorer` does not go through `process`: the job would kill the Explorer window.

### From streams to a finished file (`services/download.rs`, `finish.rs`)

`download_file` is shared by single videos and playlists. Temporary files are named `<final name>.download.*`, and those of yt-dlp also carry the video id, since two videos can have the same title. Tagging happens on the `.part` file and the rename comes last, so **a file with the final name is always complete**. Things to keep:

- A failed attempt keeps yt-dlp's stream files, so the next one resumes. Streams the app cannot use are deleted, or every later attempt would fail the same way.
- An existing target file counts as done; that is how a playlist resumes. For a single video its height is read from the MP4 itself, and another resolution is saved as `<name> (1440p).mp4`.
- One lock per target path (`path_lock.rs`), held by the blocking thread itself, because that thread outlives a dropped future.
- A failed tag write may have cut the file short, so the file is made again and stays untagged.

### Media work, all in-process (`media/`)

- `remux.rs` turns YouTube's fragmented MP4 streams into one progressive MP4 without re-encoding: the samples are copied by offset. The edit list (`elst`) must be carried over or sound and picture drift apart; `shown_duration` rounds up, since a shorter edit drops the last frame. AV1 samples lose their temporal delimiter OBU.
- Input is untrusted: `mp4_boxes.rs` bounds-checks everything, and box sizes, sample counts and image sizes are capped.
- `mp3.rs` decodes AAC with symphonia and encodes 192 kbps with LAME. The LAME info frame is written into the empty first frame; without it players show a wrong length.
- Dev builds compile dependencies with `opt-level = 3`, otherwise decoding is unusably slow.

### Tags (`metadata/`)

- `lofty` **corrupts fragmented MP4**, so `write_tags` refuses those before opening the file for writing.
- `lofty` reads MP4 cover art as picture type `Other`; replacing a cover has to remove that one too.
- ID3v2.3, because older players and Windows skip 2.4. Every tag kind in the file is updated, or an old ID3v1 title shows up again.
- The kind of file is told by content, since downloads are tagged while still named `.part`.
- `backfill.rs` (Fix metadata, a whole folder) recomputes from each file's own tag, not its name: the file name substitutions are not reversible. `correction_for` returns `None` when nothing needs writing, so a second run changes nothing. Not recursive on purpose. A leftover image is only deleted after it was embedded.

### Playlists (`services/playlist_orchestrator.rs`)

Two phases of up to 5 attempts per track: failures are queued so the batch goes on, then swept once more. Workers pull from a **shared cursor**, so one slow track delays only itself. `run_batch` always ends with `BatchDone`, also after a cancel, and a closed receiver stops the workers.

The concurrency setting is snapped to the nearest choice offered (1, 2, 5, 10, 15), not clamped, so an old value never leaves the picker empty.

### Names (`naming.rs`, `naming/show.rs`)

Pure functions, held in place by golden files from the C# version.

- `services::stem_for` makes the file name; previews must call it too, or the two drift apart.
- Typed names are untrusted input pasted into a path. `sanitize_user_stem` maps both separators to full-width lookalikes, which leaves a single path component: `../../etc/passwd` becomes a plain file name. Tests cover the traversal attempts.
- `windows_safe` shortens long names and avoids device names such as `NUL`.
- `parse_show_title` handles Vietnamese variety shows. The genre words are the **diacritic** forms on purpose, an ASCII lookalike must not match; brand names only match as a whole pipe segment, because "Thúy Nga" is also a performer.
- `clean_title`: the `ft|feat` rule needs its leading `\s+` ("Daft Punk"), and the quality rule needs a digit or unit so bare years survive ("Blade Runner 2049").

### Log (`log.rs`)

A ring buffer plus a file per run in `data/logs`, the last 10 kept. UTF-8 with a BOM, or Notepad and PowerShell 5.1 garble Vietnamese titles. Progress lines are left out. Every file error switches the file off quietly: logging must never be why something fails.

## The window (`crates/media-app`)

- `App` owns all state, on the UI thread. `Runtime` runs work on tokio and posts closures back, applied in `App::logic`. Nothing else may touch the state.
- Each Detect gets a new id; late results of an earlier one are dropped by it.
- yt-dlp, the network and the clipboard are reached through the `Backend` functions, which tests replace. Fix metadata works on real files, in tests too. Opening Explorer or a web page has no fake, so no test may press those buttons.
- Pages are functions in `ui/`, one file each. Colours come from `theme::palette(ui)`, never from literals, so both themes work. Fonts are read from Windows (`Segoe UI`, `Segoe MDL2 Assets`); none are bundled.
- Closing waits up to 10 seconds for blocking work: a tag is written in place, and cutting that short would ruin the user's file.
- egui has no context menu for text boxes and loses the selection on a right click; `text_box.rs` adds both back.
- `right_cell` and fixed widths keep status columns aligned across rows. Long lists scroll inside their card, the page itself does not grow.

## Testing

- `media-core` tests use `fake-ytdlp` and `fake-child`, small programs built with the tests. `media-app` tests drive the real pages through `egui_kittest` without a window; use `Window` and its helpers in `tests/support`.
- `click` uses the simulated mouse, so a covered or clipped button fails the test.
- **A concurrency test must be able to fail**: `runs_that_many_tracks_at_once` blocks every track until the full number is in flight, so a sequential engine can never pass it.
- The files in `tests/golden/` are fixed. The exporter went with the C# code, so change one only when the behaviour is meant to change. `names.local*.json` holds private titles and stays out of git.
- For a check in a real window, run the app on a desktop of its own (`CreateDesktopW`, `lpDesktop`), so it cannot take the user's keyboard.
