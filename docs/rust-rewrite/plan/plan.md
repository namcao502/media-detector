# Rust Rewrite Implementation Plan

> **For agentic workers:** Use impl-write to execute this plan task-by-task.

**Ticket:** side project, manual git (code thẳng trên `master`, không tạo branch, chỉ commit khi user yêu cầu)

**Frontend repo:** none -- UI nằm trong cùng repo (`crates/media-app`)

**Goal:** Viết lại toàn bộ app bằng Rust, chỉ còn **một** exe phụ thuộc là `yt-dlp.exe` (lấy link và tải). Bỏ Node, ffmpeg, ffprobe: ghép MP4, chuyển MP3, xử lý ảnh bìa đều làm trong app. App chỉ cần ra MP4, M4A và MP3. App C# chạy song song tới khi bản Rust đạt đủ checklist, rồi mới xóa.

**Expected outcome (acceptance criteria):**
- [ ] `cargo test --workspace` pass; mỗi test C# hiện có (291 Core + 3 App) có một test Rust tương ứng hoặc một dòng lý do bỏ trong `docs/rust-rewrite/impl/test-map.md`
- [ ] Bộ golden xuất từ code C# (tên file, title/artist, cờ chống 403, số hiển thị) khớp 100% với bản Rust
- [ ] Với `vendor/` chỉ có `yt-dlp.exe`, tải thật ra đúng tag + đúng một ảnh bìa + không còn file tạm: một video 720p có cả hình lẫn tiếng, một m4a, một playlist MP3
- [ ] File MP4 ghép ra có mọi gói hình và tiếng (thời gian, keyframe, md5) giống hệt bản `ffmpeg -c copy` ghép từ cùng nguồn
- [ ] Chạy lại cùng playlist lần hai: không tải lại bài đã có, title/artist vẫn là bản đã làm sạch, không có ảnh sót (bản C# đang sai chỗ này)
- [ ] Bấm Cancel, và tắt app bằng Task Manager giữa lúc tải: không còn `yt-dlp.exe` nào sống, không có file `.mp4` / `.mp3` dở mang tên thật
- [ ] Sửa tag một file MP4 fragmented có sẵn trên máy: app từ chối, nội dung file không đổi một byte
- [ ] Bản Rust đọc được `data/settings.json` và `vendor/` hiện tại mà không cần sửa gì
- [ ] Thư mục publish chỉ gồm `MediaDetector.exe` và `vendor/yt-dlp.exe`, chạy được trên máy không có .NET
- [ ] Tiếng Việt hiển thị đúng và gõ được (Unikey) ở ô link, ô tên file, ô Title/Artist
- [ ] Sau Task 11: repo không còn `.cs`, `.csproj`, `.sln`, `.xaml`

**Architecture:** Cargo workspace hai crate: `media-core` (toàn bộ logic, không biết gì về UI) và `media-app` (egui). Core chạy trên tokio, đẩy tiến độ qua channel; `media-app` áp sự kiện vào trạng thái ở đầu mỗi lượt vẽ. Đổi UI toolkit về sau chỉ đụng `media-app`.

**Assumptions:**
- **egui** cho UI (user đổi từ Slint, 2026-12-29): thuần Rust, tự vẽ mọi thứ, giấy phép MIT / Apache nên About không cần logo của ai. Loại Tauri vì giao diện vẫn phải là HTML/TS nên không còn "toàn bộ Rust".
- Chỉ Windows x64, như hiện tại. Phần phụ thuộc OS gom về vài chỗ (`process/spawn.rs`, `tools/resolver.rs`, `tools/installer.rs`) để làm Ubuntu sau bằng plan riêng. Hai plan `docs/ubuntu-support*` viết cho C# nên hết hiệu lực; không xóa.
- Đã đo ngày 2026-12-29: `--encoding utf-8` một mình là đủ, `yt-dlp.exe` bỏ qua `PYTHONIOENCODING`. Bản Rust không set biến này.
- Đã đo: `--no-quiet --no-simulate --print "after_move:@PATH %(filepath)s"` trả đúng file cuối cho m4a chạy lại, mp3 tải mới, mp3 chạy lại, tên có dấu và `%`; dòng `@PROG` vẫn ra bình thường.
- Đã đo: `process-wrap` với `JobObject` + `KillOnDrop` kill cả tiến trình cháu, kể cả khi tiến trình cha bị kill đột ngột.
- Đã đo: `lofty` ghi title/artist/ảnh bìa vào m4a, mp3, mp4, flac không đổi dữ liệu audio và giữ nguyên chapter; nhưng **làm hỏng MP4/M4A fragmented** (có box `moof`), đúng dạng YouTube trả về. Vì vậy mọi file tải về đều qua bộ ghép ở Task 5 trước khi ghi tag.
- Đã đo (code thử ở `docs/rust-rewrite/spike/`): bộ ghép Rust cho kết quả giống hệt `ffmpeg -c copy` ở 4 cặp hình + tiếng, H.264 và AV1, tới 1080p60 dài 10 phút (292 MB trong 0,2 giây); H.264 mở và tua được bằng trình phát của Windows. MP3 192 kbps bằng LAME nhanh ngang ffmpeg.
- Đã đo với `yt-dlp` 2026.08.19: không có Node vẫn tải trọn 6 file audio và 6 luồng hình; danh sách format có và không có Node giống nhau (44/44 trên một video). Bản 2026.12.12 cũng tải trọn 5/5 video.
- YouTube chỉ có H.264 tới 1080p; 1440p và 4K chỉ có AV1 hoặc VP9. File AV1 (kể cả do ffmpeg ghép) không mở được bằng trình phát Windows cũ trên máy đo.
- LAME viết bằng C, biên dịch thẳng vào exe, giấy phép LGPL: ghi trong About. `shine-rs` thuần Rust nhưng chưa đo nên không chọn.
- Hai bài trùng cả title lẫn kênh trong một playlist vẫn dùng chung một tên file, như bản C# (`PlaylistDownloadService.cs:86-95`); Task 7 chỉ bảo đảm chúng không ghi đè nhau.
- `lofty` không ghi được Matroska, nên `.mka` bị bỏ khỏi danh sách sửa hàng loạt. App không tự tạo ra file `.mka` nào.

**Tech Stack:** Rust 2024 (`rust-version = "1.95"`), eframe / egui 0.38 (vẽ bằng wgpu, DirectX 12), tokio 1, tokio-util 0.7, process-wrap 11.1 (`tokio1`), lofty 0.26, symphonia 0.6 (chỉ `aac`, `isomp4`), mp3lame-encoder 0.3, image 0.25 (chỉ `webp`, `jpeg`, `png`), reqwest 0.13 (`native-tls`, `stream`, tắt default), regex, serde/serde_json, rfd 0.18, open 5, dirs 7, chrono, thiserror 2, tempfile (dev), egui_kittest 0.38 (dev)

---

## Khác bản C# có chủ ý

Ngoài bảng này, mọi khác biệt về hành vi đều là lỗi của bản Rust.

| Bản C# | Bản Rust | Vì sao |
|---|---|---|
| Dò đường dẫn file từ log (`OutputParser.cs:93-107`) | Đọc dòng `@PATH` | Log "has already been downloaded" không khớp regex nào, nên chạy lại playlist bị mất tag đã sửa |
| `DownloadService` và `PlaylistDownloadService` mỗi bên tự ghi tag, xóa `.jpg` | Chung một hàm `finish_download` | Lỗi trên nằm ở một bên, bên kia thì không |
| Một kiểu `DownloadLine` chung, gặp sai loại thì throw | Hai enum riêng cho tải đơn và playlist | Trình biên dịch chặn luôn trường hợp sai |
| Test ghi vào `data/logs` thật | Chỉ `media-app` bật ghi log ra file | Log chỉ giữ 10 bản nên test đang đẩy mất log thật |
| Repo root nhận diện bằng `*.sln` | Nhận diện bằng `Cargo.lock` | `.sln` sẽ bị xóa |
| Danh sách hiển thị đếm cả mục `null`, danh sách tải thì không (`JsonParser.cs:82-109`) | Cả hai cùng bỏ mục không có `id` | Một video đã xóa trong playlist làm trạng thái hiện lệch dòng |
| Test cần Python và Node | Dùng tiến trình giả viết bằng Rust | Bớt phụ thuộc khi chạy test |
| Cần 4 exe trong `vendor/`; thiếu ffmpeg thì khóa MP3 và video | Chỉ cần `yt-dlp.exe`; không còn trạng thái "thiếu ffmpeg" | Yêu cầu của user: bớt exe, chỉ cần MP3 và MP4 |
| Thiếu Node thì khóa nút Detect | Không có dòng Node, không có nút cài. Nếu user tự chép `vendor/node.exe` thì vẫn truyền cho yt-dlp | Đường lùi khi YouTube siết chặn, tốn một hàm nhỏ |
| Tải một video lẻ chỉ truyền id của luồng hình (`DownloadService.cs:50`), ra file **không có tiếng** | Luôn tải kèm luồng tiếng rồi ghép | Lỗi thật của bản C# |
| Preset 720p / 1080p lấy AV1 nếu có | Ưu tiên H.264 tới 1080p, trên 1080p mới lấy AV1 | AV1 không mở được trên nhiều máy và iPhone cũ |
| Danh sách format có webm, opus, HLS; playlist có lựa chọn "Best" (opus) | Chỉ hiện MP4 và M4A tải trực tiếp, thêm một dòng MP3 | App chỉ ghép được MP4; user chỉ cần MP3, MP4 |
| ffmpeg ghi thêm chapter, ngày đăng, mô tả | Chỉ ghi title, artist, ảnh bìa | Không còn `--embed-metadata`; thêm chapter là việc riêng nếu cần |
| Video có lồng tiếng: hiện mọi thứ tiếng, không ghi tên tiếng; "Best" có thể trỏ vào bản lồng | Chỉ hiện tiếng gốc (`language_preference` cao nhất) | Đo trên `8GIbOJtUw8w`: "Best" là bản tiếng Ba Lan |
| Link vừa có video vừa có playlist: hiện cả hai cùng lúc | Hai tab "This video" và "Playlist (N tracks)" | Cả hai không vừa cửa sổ |
| Nút Download dùng link đang nằm trong ô | Dùng link lúc Detect | Sửa ô link sau khi Detect sẽ tải video khác dưới tên cũ |
| Fix metadata chặn cửa sổ chính khi đang mở | Fix metadata và About là trang trong cửa sổ chính, có nút Back | Một cửa sổ, không cần đồng bộ theme và vị trí |
| Fix metadata đọc tag lỗi thì để trống, không báo | Báo "Could not read the metadata of this file." | User không biết file hỏng |
| Video lẻ gặp 403 thì báo lỗi ngay | Tự thử lại tối đa 5 lượt | Đo được 7/19 lượt bị từ chối, thử lại thì qua |
| Tải độ phân giải thứ hai của cùng video thì báo xong mà không tải | Lưu thành file riêng `<tên> (1440p).mp4` | Hai bản trùng tên file |
| yt-dlp tự nhận ra file đã có | App tự kiểm tra file đích trước khi gọi yt-dlp | File tải về mang tên tạm nên yt-dlp không nhận ra được nữa |
| Cửa sổ xếp mọi thẻ cạnh nhau, mỗi định dạng một nút Download | Một thẻ, một nút Download; đủ định dạng nằm trong "All N formats"; phần ít dùng nằm ở trang Settings | User chọn hướng A |
| Tên video và tên file là hai dòng; có nhãn Best và "Show original name" | Một dòng là tên file sẽ lưu, kèm bút chì; tên trên YouTube hiện khi rê chuột | Tên bị lặp hai lần |
| Nút sáng / tối đổi qua lại | Chọn System / Light / Dark | Trước đây không quay lại System được |
| Dòng tải ghi tốc độ, ETA, frag | "77.0 MB of 124 MB, 9 seconds left" | Theo hướng A |

## File structure

```
Cargo.toml, Cargo.lock
crates/media-core/src/
  lib.rs  model.rs  youtube_url.rs  naming.rs  display.rs  formats.rs  log.rs
  ytdlp/     args.rs  format_args.rs  json.rs  output.rs  translator.rs
  process/   spawn.rs  exec.rs  track_runner.rs
  storage/   app_paths.rs  settings.rs  output_paths.rs
  tools/     resolver.rs  probe.rs  rows.rs  installer.rs
  media/     mp4_read.rs  mp4_write.rs  mp3.rs  cover.rs
  metadata/  tagger.rs  backfill.rs
  services/  detect.rs  download.rs  playlist_download.rs  playlist_orchestrator.rs
crates/media-core/tests/      golden.rs  process.rs  media.rs  metadata.rs  golden/*.json  support/fake_child.rs
crates/media-core/examples/   smoke.rs
crates/media-app/
  build.rs  assets/app.ico
  src/  main.rs  app.rs  runtime.rs  backend.rs  status.rs  video.rs  playlist.rs  metadata_fix.rs  settings_store.rs
  src/state/  format_row.rs  playlist_panel.rs  file_name.rs
  src/ui/     theme.rs  widgets.rs  text_box.rs và mỗi trang hoặc thẻ một file
scripts/publish.ps1
```

Tên module và kiểu giữ theo C# (`TrackRunner`, `NameSource`, `DependencyRow`...) để đối chiếu và để các ghi chú trong CLAUDE.md còn dùng được.

---

### Task 1: Workspace, golden data, logic thuần

**Files:**
- Create: `Cargo.toml`, `crates/media-core/Cargo.toml`, `crates/media-core/src/lib.rs`
- Create: `crates/media-core/src/naming.rs`, `youtube_url.rs`, `display.rs`, `formats.rs`, và phần `NameSource` / `VideoFormat` / `AudioFormat` của `model.rs`
- Create: `MediaDetector.Core.Tests/Golden/GoldenExportTests.cs` -- xuất golden từ code C#, chỉ ghi khi có biến môi trường `GOLDEN_OUT`
- Create: `crates/media-core/tests/golden/names.input.json`, `names.json`, `args.json`, `display.json`
- Modify: `.gitignore` -- thêm `/target/` và `names.local*.json`
- Test: `crates/media-core/tests/golden.rs`, unit test trong từng module

**Shape:**
```rust
pub struct NameParts { pub title: String, pub artist: String }

pub fn parse_show_title(raw_title: &str) -> Option<ShowParts>;
pub fn split_name(source: &NameSource) -> NameParts;
pub fn download_stem(source: &NameSource) -> String;
pub fn raw_stem(source: &NameSource) -> String;
pub fn sanitize_user_stem(input: Option<&str>) -> Option<String>;
pub fn output_template_for(literal_path_without_ext: &str) -> String;
pub fn metadata_override_for(source: &NameSource, clean_names: bool, custom_title: Option<&str>) -> Option<NameParts>;
```

**Logic** -- chỗ Rust khác .NET, port từng dòng sẽ sai:
- Crate `regex` không có lookahead. Chỗ duy nhất dùng là `(?=\S)` khi bỏ từ thể loại đầu tên (`FileNaming.cs:120`): bắt nhóm ký tự kế tiếp rồi ghép lại.
- `string.Length` đếm UTF-16, `str::len` đếm byte. Giới hạn 120 của `LooksLikeCast` và phép so độ dài trong `CastFromRemainder` dùng `encode_utf16().count()`, nếu không tên có dấu bị loại nhầm.
- `OrderByDescending(...).First()` lấy phần tử **đầu tiên** khi bằng nhau; `max_by_key` của Rust lấy phần tử **cuối**. Áp dụng cho `CastFromRemainder` và cả hai hàm trong `Recommend.cs`.
- `FormatBytes` làm tròn ra xa số 0 (`f64::round` trên giá trị đã nhân 10); `format!("{:.1}")` cho 1.25 -> "1.2" là sai. Ngược lại `FormatDuration` làm tròn .5 về số chẵn: `round_ties_even`.
- `SanitizeFilename` chỉ bỏ U+0000..U+001F và U+007F, giữ nhóm C1. `char::is_control` bỏ cả C1 nên không dùng được.

**Golden:** `names.input.json` gồm mọi title trong `FileNamingTests.cs` và `MetadataBackfillTests.cs`, cộng thêm: tên rỗng, chỉ khoảng trắng, NBSP, emoji, hơn 120 ký tự có dấu, `%`, `../`, tên toàn dấu chấm. Mỗi title xuất đủ kết quả của các hàm ở Shape với clean bật và tắt. `args.json` xuất mọi tổ hợp của `FormatArgs.ForPlaylist`, `Metadata`, `YouTubeAccess`, `ProgressTemplate`, `SanitizeFolderName` để Task 2 dùng.

**Tests:**
- Port toàn bộ `FileNamingTests`, `YouTubeUrlTests`, `DisplayFormatTests`, `FormatSelectionTests`
- `golden_names_match_csharp`, `golden_display_matches_csharp`
- Chạy tay một lần với `names.local.json` (dump `--flat-playlist` của một playlist thật trên 100 bài, không commit): lệch 0 dòng

### Task 2: Lớp yt-dlp thuần

**Files:**
- Create: `crates/media-core/src/ytdlp/args.rs`, `format_args.rs`, `json.rs`, `output.rs`, `translator.rs`; hoàn thiện `model.rs`
- Modify: `MediaDetector.Core.Tests/Golden/GoldenExportTests.cs`, `crates/media-core/tests/golden/args.json` -- bỏ `for_playlist` và `metadata`
- Test: unit test trong từng module, `golden.rs` thêm phần args

**Shape:**
```rust
pub enum StageEvent { Progress(Progress), Phase(DownloadPhase) }

pub enum DownloadLine { Stage(StageEvent), Done { saved_path: PathBuf }, Error(String), Cancelled }

pub enum PlaylistLine {
    Item { index: usize, total: usize },
    Track { index: usize, event: StageEvent },
    TrackDone { index: usize, saved_path: PathBuf },
    TrackRetry { index: usize, attempt: u32, phase: u32 },
    TrackSkipped { index: usize },
    TrackError { index: usize, title: String },
    BatchDone(BatchSummary),
    Error(String),
}

impl DownloadTranslator {
    pub fn accept(&mut self, line: &str) -> Vec<StageEvent>;
    pub fn finish(self) -> TranslatedOutput; // downloaded_paths, error_message
}
```

**Logic:**
- Mọi lệnh gọi yt-dlp mở đầu bằng `--encoding utf-8`, rồi các cờ của `YtdlpArgs.YouTubeAccess`, đúng thứ tự như C#. Thiếu `player_client=web_embedded` thì dính 403 khi không có Node (đã gặp khi đo). Lệnh **tải** thêm bộ cờ `@PATH` ở Assumptions; lệnh **detect** thì không, vì sẽ lẫn vào JSON.
- `--print` mặc định bật im lặng và chế độ mô phỏng: thiếu `--no-quiet` thì mất log lỗi và phase, thiếu `--no-simulate` thì có thể không tải gì.
- Log thật (`tests/golden/ytdlp/*.log`) quay lại `[info]` giữa hai luồng: phase từ yt-dlp chỉ có Extracting rồi Downloading, không bao giờ lùi.
- `translator.rs` không ghi log; phần ghi log từng dòng kèm nhãn `track N:` nằm ở Task 7.
- Mỗi luồng tải xong cho một dòng `@PATH`; `downloaded_paths` giữ **tất cả**, theo thứ tự. Bỏ `ParseDestination`, `ParseThumbnailPath` và các phase của ffmpeg; phase "Merging" / "Converting" do app tự phát.
- Selector dùng dấu phẩy để tải hai luồng thành hai file riêng; dùng `+` thì yt-dlp đòi ffmpeg:
  - Tiếng: `ba[ext=m4a][audio_channels<=2][protocol=https]/ba[ext=m4a][protocol=https]`
  - Hình 720 / 1080: `bv[height<=N][vcodec^=avc1][protocol=https]/bv[height<=N][ext=mp4][protocol=https]`
  - Hình Best: `bv[height>1080][ext=mp4][protocol=https]/bv[vcodec^=avc1][protocol=https]/bv[ext=mp4][protocol=https]`
  - Video lẻ: `<format_id>,<tiếng>`
- Tên file tạm: `-o "<stem>.f%(format_id)s.%(ext)s"`, ảnh: `-o "thumbnail:<stem>.%(ext)s"` kèm `--write-thumbnail`. Luôn có `--fixup never`. Không truyền `--embed-*`, `--convert-thumbnails`, `-x`, `--merge-output-format`, `--ffmpeg-location`: cờ nào cũng cần ffmpeg.
- JSON detect: danh sách hình chỉ lấy `ext=mp4`, `protocol=https`; danh sách tiếng chỉ lấy `ext=m4a`, `protocol=https`.
- JSON: format có một trong hai chiều vẫn tính là audio (`OR`, không phải `AND`, `JsonParser.cs:49-55`). Sort phải ổn định. `entries` có phần tử `null`. Số có thể là số thực (`filesize`, `fps`).
- `ParsePlaylistInfo` đánh số theo vị trí gốc còn `ParsePlaylistEntries` bỏ phần tử null rồi mới đánh số, nên một mục null làm trạng thái bài hiển thị lệch dòng. Bản Rust bỏ mục null hoặc không có `id` ở **cả hai**, dùng chung một hàm. Test `ParsePlaylistInfo_FallsBackToPlaceholderTitles` đang dùng mục `{}` nên khi port phải thêm `id`.

**Tests:**
- Port `FormatArgsTests`, `OutputParserTests` (trừ `ParseDestination_*`), `TranslatorAndArgsTests`, và phần JSON
- `golden_access_and_progress_args_match_csharp` -- chỉ `youtube_access`, `progress_template`, `sanitize_folder_name`; phần `for_playlist` và `metadata` trong `args.json` khác có chủ ý, bỏ khỏi exporter và file golden
- `download_args_never_need_ffmpeg` -- không selector nào có `+`, không có cờ nào trong danh sách cấm ở trên
- `finish_collects_every_path_line`, `finish_reads_path_when_file_was_already_downloaded`
- `detect_args_never_contain_print`
- `playlist_info_and_entries_number_tracks_identically_when_an_entry_is_null`

**Đã kiểm tra (2026-12-29):** `yt-dlp` 2026.12.12, không thấy Node, ffmpeg, ffprobe trong máy: tải trọn 5/5 video 720p kèm tiếng, dung lượng khớp. yt-dlp vẫn in cảnh báo giải mã `n` / signature thất bại, nên đây là tình trạng hôm nay chứ không phải cam kết lâu dài.

### Task 3: Tiến trình

**Files:**
- Create: `crates/media-core/src/process/spawn.rs` -- nơi duy nhất tạo `Command`; `exec.rs`; `track_runner.rs`
- Create: `crates/media-core/tests/support/fake_child.rs` -- khai báo `[[bin]] fake-child`, các chế độ: in UTF-8, in byte hỏng, spam stderr, ngủ, sinh tiến trình cháu, thoát mã N, in lại argv
- Test: `crates/media-core/tests/process.rs`

**Shape:**
```rust
pub struct ExecResult { pub stdout: String, pub stderr: String, pub exit_code: i32 }
pub struct TrackExit { pub exit_code: i32, pub is_hung: bool }

pub async fn run(args: &[String], cancel: &CancellationToken) -> ExecResult;
pub async fn run_track(
    args: &[String],
    idle_timeout: Option<Duration>,
    lines: &UnboundedSender<String>,
    cancel: &CancellationToken,
) -> TrackExit;
```

**Logic:**
- `spawn.rs` luôn bọc đủ `KillOnDrop`, `CreationFlags(0x0800_0000)` (CREATE_NO_WINDOW) và `JobObject`, stdin là null. Gọi `creation_flags()` thẳng trên `Command` thì `JobObject` không thấy và ghi đè.
- Đọc dòng bằng `read_until(b'\n')` + `from_utf8_lossy`, cắt `\r`, bỏ dòng trống. `lines()` của tokio trả lỗi ở byte không hợp lệ đầu tiên và mất phần còn lại.
- Hai task đọc stdout và stderr cùng đẩy vào một channel, vòng chính chỉ kết thúc khi **cả hai** đã EOF, rồi mới `wait()`. Kết thúc theo tiến trình thoát sẽ mất đúng dòng `@PATH`.
- Hạn 5 phút tính theo **im lặng**, mỗi dòng đặt lại. Hết hạn: kill cả job, `is_hung = true`. Hủy và treo đều trả `exit_code` khác 0.
- `run_track` với `idle_timeout: None` thay cho `LineStream` (dùng cho `yt-dlp -U`).
- Thiếu exe là kết quả lỗi, không panic.
- Vẫn cần kill cả cây dù đã bỏ ffmpeg: `yt-dlp.exe` đóng gói bằng PyInstaller nên tự sinh một tiến trình con.

**Tests:**
- Port `ProcessLayerTests` sang `fake-child`, bỏ các test chỉ kiểm tra `PYTHONIOENCODING`
- `cancel_kills_grandchild`, `host_killed_abruptly_kills_grandchild` -- kiểm tra PID cháu đã chết
- `invalid_utf8_does_not_drop_following_lines`
- Test hết hạn im lặng dùng timeout ngắn thật; không dùng `tokio::time::pause` vì đồng hồ giả tự nhảy khi đang chờ I/O thật

### Task 4: Lưu trữ, log, công cụ

**Files:**
- Create: `crates/media-core/src/storage/*.rs`, `log.rs`, `tools/*.rs`
- Test: unit test trong từng module, dùng `tempfile`

**Logic:**
- `settings.json` giữ nguyên định dạng: key PascalCase, theme là `System` / `Light` / `Dark`. Bỏ BOM trước khi parse, vì `serde_json` báo lỗi với BOM và người dùng sẽ mất settings sau khi sửa bằng Notepad. File hỏng -> mặc định, không chặn app mở.
- Thứ tự tìm nhà cho `data/` và `vendor/`: thư mục có `Cargo.lock` phía trên exe -> cạnh exe (thử ghi thật) -> `%LOCALAPPDATA%\MediaDetector`. Tính một lần, dùng chung cho cả hai.
- Tool chỉ tìm trong `vendor/`, không bao giờ qua PATH. Exe hợp lệ khi có chữ ký `MZ` và từ 1 KB. Chỉ dò `yt-dlp.exe` và, nếu có, `node.exe`.
- Bảng dependency chỉ còn một dòng yt-dlp, bắt buộc. `node.exe` không bao giờ bị báo thiếu.
- Installer: chỉ tải `yt-dlp.exe`, theo luồng, báo mỗi 4 MB, ghi vào `.part` rồi rename. Bỏ phần Node, ffmpeg và giải nén zip.
- `log.rs`: ring buffer 2000 dòng, file UTF-8 **có BOM**, giữ 10 file, lỗi ghi thì tắt file sink. File chỉ mở khi gọi `log::init_file()`.

**Tests:**
- Port `ToolResolverTests` và các phần tương ứng của `ServiceTests` (settings, output path, dependency rows, installer, status)
- `load_accepts_settings_written_by_csharp` với một file mẫu thật, `load_accepts_utf8_bom`
- `interrupted_download_leaves_no_exe`
- `missing_node_and_ffmpeg_are_not_problems`
- `log_does_not_touch_disk_before_init`

### Task 5: Ghép MP4, chuyển MP3, ảnh bìa

Code thử đã chạy đúng ở `docs/rust-rewrite/spike/mp4-mux.rs` và `tag-and-mp3.rs`: dùng làm tham chiếu về logic, không chép nguyên (thiếu test, tên biến tắt, còn `unwrap`).

**Files:**
- Create: `crates/media-core/src/media/mp4_read.rs` -- đọc MP4 fragmented thành danh sách sample; `mp4_write.rs` -- ghi MP4 thường; `mp3.rs`; `cover.rs`
- Test: `crates/media-core/tests/media.rs`, file mẫu dưới 50 KB mỗi file trong `tests/golden/media/`: H.264 có B-frame, AV1, AAC stereo, AAC mono (tự tạo, không lấy từ YouTube), kèm danh sách gói do `ffprobe` xuất từ bản `ffmpeg -c copy`

**Shape:**
```rust
pub fn remux(inputs: &[&Path], output: &Path, cancel: &CancellationToken) -> Result<(), MediaError>;
pub fn encode_mp3(audio_path: &Path, output: &Path, cancel: &CancellationToken) -> Result<(), MediaError>;
pub fn cover_jpeg(image_path: &Path) -> Result<Vec<u8>, MediaError>;
```

**Logic:**
- `remux` nhận một file (m4a) hoặc hai file (hình + tiếng). Mỗi file phải có đúng một track và có `moof`; sai thì trả lỗi rõ ràng.
- Chép nguyên `stsd`, `hdlr`, `vmhd` / `smhd`, `dinf` từ nguồn nên không cần hiểu codec. Dựng lại `stts`, `ctts` (version 1, số có dấu), `stss`, `stsc`, `stsz`, `co64`, `elst`.
- `moov` đứng trước `mdat`. Luôn dùng `co64` và `mdat` 64-bit: file 4K vượt 4 GB, và kích thước `moov` không phụ thuộc offset nên chỉ cần dựng hai lần.
- Độ dài trong `elst` = điểm kết thúc hiển thị muộn nhất (`dts + cto + duration`) trừ `media_time`, **làm tròn lên**. Tính theo tổng duration hoặc làm tròn xuống thì trình phát bỏ khung hình cuối (đã gặp khi đo).
- Giữ `media_time` của `elst` nguồn, nếu không hình lệch tiếng vài khung ở file có B-frame.
- AV1: cắt 2 byte `12 00` ở đầu mỗi sample.
- Xen kẽ hình và tiếng theo đoạn nửa giây. Đọc thẳng từ file nguồn theo offset, không nạp cả file vào RAM.
- File tải về là dữ liệu không tin cậy: mọi kích thước box, số sample, offset đều kiểm tra trước khi cấp phát hay đọc. File cụt trả lỗi, không panic.
- `encode_mp3`: 192 kbps, giữ mono hoặc stereo theo nguồn. Kiểm tra `cancel` theo từng gói. Chạy trong `spawn_blocking`, số việc mã hóa cùng lúc không quá số nhân CPU (15 bài song song sẽ làm treo máy).
- `cover_jpeg`: đọc webp / jpg / png, ghi JPEG chất lượng 90.

**Tests:**
- `remux_matches_ffmpeg_packets` cho H.264 và AV1: thời gian, cỡ, keyframe, md5 từng gói
- `last_frame_is_inside_the_edit_list`, `offsets_above_4_gib_are_written` (test hàm dựng bảng, không tạo file 4 GB)
- `truncated_input_is_an_error`, `progressive_input_is_an_error`, `cancelled_remux_returns_cancelled`
- `mp3_keeps_duration_and_channel_count`, `webp_cover_becomes_jpeg`

### Task 6: Tag và sửa hàng loạt

**Files:**
- Create: `crates/media-core/src/metadata/tagger.rs`, `backfill.rs`
- Test: `crates/media-core/tests/metadata.rs`, file mẫu nhỏ tự tạo trong `tests/golden/media/` (m4a, mp3, mp4 có chapter, m4a fragmented; mỗi file dưới 50 KB)

**Shape:**
```rust
pub fn try_write_tags(media_path: &Path, title_artist: Option<&NameParts>, cover_image_path: Option<&Path>) -> bool;
pub fn read_tags(media_path: &Path) -> Option<NameParts>;
```

**Logic:**
- Ghi `artist` từ `effective_author`. File tải về không còn tag nào có sẵn, nên khi tắt Clean names người gọi phải truyền title gốc và `artist` / `uploader` / `channel`, không truyền `None`.
- **Trước khi ghi `.mp4` / `.m4a` / `.m4v` / `.mov`:** duyệt các box cấp ngoài cùng, gặp `moof` thì ghi log cảnh báo và trả `false`, không mở file để ghi. Nhớ xử lý box size 1 (64-bit) và 0 (tới hết file).
- `title_artist = None` là chế độ giữ tên gốc: vẫn ghi ảnh bìa, không đụng title/artist. Không có gì để ghi thì trả `false`.
- Trước khi thêm ảnh bìa: với MP4 / M4A xóa **hết** ảnh cũ, với định dạng khác chỉ xóa `CoverFront`. `lofty` đọc ảnh trong MP4 ra loại `Other`, nên `remove_picture_type(CoverFront)` không xóa được gì và chạy lại sẽ có hai ảnh (đã gặp khi đo).
- Bắt mọi lỗi và log; lỗi tag không được biến một lần tải thành công thành thất bại. Người gọi chạy trong `spawn_blocking`.
- Backfill: không đệ quy, tính lại từ tag hiện tại của file, tag và ảnh bìa là hai việc độc lập, chỉ xóa `.jpg` sau khi ghi **thành công**.

**Tests:**
- Port `MetadataTaggerTests`, `MetadataBackfillTests` (bỏ `.mka`)
- `fragmented_mp4_is_refused_and_left_byte_identical`
- `tagging_keeps_audio_bytes_and_chapters` -- so md5 luồng audio bằng `media::mp4_read` trước và sau khi ghi
- `rewriting_cover_leaves_exactly_one_picture`

### Task 7: Services và playlist

**Files:**
- Create: `crates/media-core/src/services/detect.rs`, `download.rs`, `playlist_download.rs`, `playlist_orchestrator.rs`
- Create: `crates/media-core/tests/support/fake_ytdlp.rs` -- `[[bin]] fake-ytdlp`, nhận đúng argv của app, chép file mẫu ra đĩa và in `@PROG` / `@PATH`; `tests/services.rs` chạy cả luồng qua nó
- Create: `crates/media-core/examples/smoke.rs` -- `detect <url>`, `video <url> <format-id>`, `audio <url> <m4a|mp3>`, `playlist <url> <m4a|mp3|720>`, tham số cuối là thư mục đích
- Test: unit test trong từng module

**Shape:**
```rust
pub async fn run_download(request: DownloadRequest, output: UnboundedSender<DownloadLine>, cancel: CancellationToken);
pub async fn run_playlist(request: PlaylistDownloadRequest, output: UnboundedSender<PlaylistLine>, cancel: CancellationToken);

pub trait TrackDownloader: Send + Sync + 'static {
    fn download(
        &self,
        track: TrackJob,
        events: UnboundedSender<StageEvent>,
        cancel: CancellationToken,
    ) -> impl Future<Output = TrackOutcome> + Send;
}
```

**Logic:**
- `run_track` không nhận nhãn: nơi nhận dòng tự thêm `track N:` khi ghi log.
- Treo (`is_hung`) không kèm dòng lỗi nào: tầng này phải tự báo "yt-dlp im lặng quá 5 phút".
- File đã tải sẵn báo 0%: thấy `@PATH` là xong, không chờ 100%.
- `remux` / `encode_mp3` / `cover_jpeg` chạy trong `spawn_blocking`; `JoinError` do panic thành lỗi của bài đó.
- File đích đã có thì báo xong luôn, không gọi yt-dlp, không ghi lại tag.
- Mọi file tạm mang tiền tố `<tên file đích>.download.` (vd `Bài A.mp4.download.<id video>.f136.mp4`), nên dọn dẹp không bao giờ đụng file của user trùng tên. Id video phải có trong tên: hai video khác nhau có thể ra cùng tên file, thiếu id thì video sau dùng nhầm phần tải dở của video trước.
- `finish_download` dùng chung cho cả hai đường, đúng thứ tự: ghép hoặc chuyển ra `<tên file đích>.download.part` -> ghi tag + ảnh bìa vào file đó -> rename thành tên thật -> xóa mọi file có tiền tố tạm. Rename là bước cuối nên file mang tên thật luôn là file hoàn chỉnh; đó là điều kiện để dòng trên đúng.
- Lỗi hoặc bị hủy: xóa `.part` của app và ảnh, giữ file luồng để lần sau tải tiếp. Riêng khi ghép báo `Unsupported` thì xóa cả file luồng: giữ file hỏng thì lần nào thử lại cũng lỗi y hệt.
- Hai lượt tải ra cùng một đường dẫn đích (bài trùng trong playlist, bấm hai chất lượng cùng lúc) phải chờ nhau; lượt sau thấy file đã có thì xong luôn, trừ khi video lẻ khác độ phân giải: lúc đó lưu thành `<tên> (1440p).mp4`.
- Mã 0 mà số `@PATH` không đủ (hình cần 2, tiếng cần 1) thì báo lỗi, không đoán đường dẫn.
- Video lẻ gặp `HTTP Error 403` thì tự thử lại, tối đa 5 lượt, cách nhau 1 giây. Hết lượt thì báo lỗi kèm gợi ý: cập nhật yt-dlp, nếu vẫn lỗi thì chép `node.exe` vào `vendor/`.
- Ghép đuôi bằng `format!("{stem}.jpg")` khi chỉ có stem. `Path::with_extension` cắt nhầm tên có dấu chấm ("Vol. 2"); chỉ dùng nó trên đường dẫn đã có đuôi thật.
- `%` và `$` trong đường dẫn `-o` viết thành `%(_|%)s` và `%(_|$)s`: yt-dlp tự thay `$TEMP` bằng biến môi trường.
- Tên file và tên thư mục playlist đi qua `windows_safe`: tối đa 180 đơn vị UTF-16, tránh tên thiết bị như `NUL`.
- Tên người dùng gõ luôn qua `sanitize_user_stem` trước khi ghép vào đường dẫn.
- Retry: pha 1 tối đa 5 lần mỗi bài, bài lỗi để lại; pha 2 thêm tối đa 5 lần, theo thứ tự playlist. Bài bị treo không thử lại trong pha đó. Nghỉ 1 giây giữa các lần và hủy được ngay trong lúc nghỉ.
- Worker lấy việc từ con trỏ chung. Số worker kẹp trong 1..15.
- `BatchDone` là dòng cuối cùng trong mọi trường hợp, kể cả khi hủy, hủy trước khi bắt đầu, hoặc một worker panic (bài đó tính là lỗi).
- Người nhận đóng channel (`output.closed()`) thì hủy toàn bộ worker.
- URL chỉ có playlist mà detect lỗi thì trả lỗi đó; URL có cả video thì lỗi playlist không chặn phần video. Quy tắc này nằm trong `detect.rs`, không nằm ở UI.

**Tests:**
- Port `PlaylistOrchestratorTests`, phần còn lại của `ServiceTests`, và 3 test `MainViewModelTests`
- `runs_that_many_tracks_at_once` phải fail khi ép số worker về 1; ghi kết quả thử vào `impl-notes.md`
- `cancelled_before_start_still_emits_batch_done`, `panicking_worker_still_emits_batch_done`
- `existing_file_is_skipped_without_spawning_ytdlp`, `failed_remux_leaves_no_file_with_the_final_name`, `video_request_without_audio_stream_is_an_error`

**Chạy thật bằng `smoke`**, `vendor/` chỉ có `yt-dlp.exe`: một video 720p (nghe được tiếng), một m4a, một playlist MP3 ngắn; chạy lại playlist lần hai. Kiểm tra title, artist, số ảnh, và không còn file tạm.

### Task 8: Khung cửa sổ

**Files:**
- Create: `crates/media-app/Cargo.toml`, `build.rs`, `assets/app.ico` (chép từ `MediaDetector.App/Assets/app.ico`)
- Create: `src/main.rs`, `app.rs`, `runtime.rs`, `status.rs`
- Create: `src/ui/theme.rs`, `widgets.rs`, `text_box.rs`, `main_page.rs`, `settings_page.rs`, `status_card.rs`
- Test: `crates/media-app/tests/main_window.rs`

**Logic:**
- `main.rs`: đọc settings -> đặt theme -> bật log file -> dựng runtime tokio đa luồng -> hiện cửa sổ -> mới dò dependency. Thêm `#![windows_subsystem = "windows"]` cho bản release.
- `App` giữ toàn bộ trạng thái trên luồng UI. Việc nặng chạy trên runtime tokio, gửi về một hàm sửa trạng thái qua channel rồi gọi `request_repaint`; `App::logic` áp hết các hàm đang chờ trước khi vẽ. Không khóa, không chia sẻ trạng thái giữa hai luồng.
- Màu và bán kính lấy đúng từ `Light.xaml` / `Dark.xaml`. Theme System để egui tự theo Windows.
- Cửa sổ 640x660, tối thiểu 560x560; chỉ danh sách co giãn và tự cuộn.
- Ô link và nút Detect khóa khi thiếu yt-dlp. Card dependency tự mở khi có vấn đề, thu một dòng khi ổn.
- Hộp thoại chọn thư mục dùng `rfd` có `set_parent`.

**Tests:**
- `detect_is_disabled_until_dependencies_are_ready`, `playlist_only_failure_shows_the_error_banner`, `theme_toggle_persists`
- Xem bằng mắt ở 600x700 và toàn màn hình, sáng và tối; gõ tiếng Việt bằng Unikey vào ô link

### Task 9: Tải video và playlist trên UI

**Files:**
- Create: `crates/media-app/src/state/format_row.rs`, `playlist_panel.rs`, `file_name.rs` -- trạng thái thuần, không import egui
- Create: `src/video.rs`, `src/playlist.rs`, `src/ui/video_card.rs`, `format_list.rs`, `playlist_card.rs`
- Test: unit test trong `state/`, `crates/media-app/tests/downloads.rs`

**Logic:**
- Mọi quy tắc hiển thị nằm trong `state/` dưới dạng `apply(line)`, file `src/ui/*.rs` chỉ vẽ. Nguồn đối chiếu: `FormatViewModels.cs`, `PlaylistViewModels.cs`, `SmallViewModels.cs`.
- Bấm Download thì đọc `clean_names`, tên gõ tay và thư mục đích **tại lúc bấm**, không giữ bản chụp lúc detect.
- Bài đã xong không được cộng hai lần vào phần trăm tổng. Quá 5 giây không có dòng mới thì hiện "no update for Ns".
- Số bài song song: 1, 2, 5, 10, 15; giá trị lưu khác thì lấy số gần nhất, bằng nhau lấy số nhỏ. Playlist có M4A, MP3, 720p, 1080p, Best; không mục nào bị khóa.
- Detect thật trả về cả `140-drc` / `139-drc` (bản nén dải âm) và `139` (HE-AAC 48 kbps). Chỉ hiện bản không `-drc`; dòng MP3 luôn dùng selector tiếng chung, không dùng `139` vì `symphonia` không giải mã được HE-AAC đầy đủ.
- Trang video lẻ có thêm một dòng MP3 192 kbps cạnh các dòng M4A. Dòng hình ghi rõ là đã kèm tiếng; dung lượng hiển thị cộng cả hai luồng.
- Hiện "Merging" / "Converting to MP3" trong lúc xử lý; phần trăm tính riêng cho từng luồng như bản C#.
- Danh sách bài tối đa khoảng 15 dòng; cột trạng thái rộng cố định 132px.

**Tests:**
- `finished_track_is_not_counted_twice`, `retry_note_clears_when_the_track_finishes`, `cancelled_row_offers_retry`, `saved_concurrency_snaps_to_nearest_choice`
- `picking_video_requests_video` -- chọn tab Video phải tạo request video (lỗi từng xảy ra ở bản WPF)
- Chạy thật: tải một video và một playlist trên 10 bài, bấm Cancel giữa chừng

### Task 10: Fix metadata, About, đóng gói, checklist

**Files:**
- Create: `crates/media-app/src/metadata_fix.rs`, `src/ui/metadata_page.rs`, `about_page.rs`, `tests/dialogs.rs`
- Create: `scripts/publish.ps1`, `.cargo/config.toml` (`+crt-static`), `docs/rust-rewrite/test/parity-checklist.md`

**Logic:**
- Fix metadata: sửa một file, hoặc cả thư mục có bước xác nhận ngay trong trang, nêu số file và số ảnh sẽ bị xóa. Nội dung chữ giữ như `MetadataFixViewModel.cs`.
- Trang About (mở từ Settings) có phiên bản app, phiên bản yt-dlp, và giấy phép LAME (LGPL).
- `publish.ps1`: build release, chép `MediaDetector.exe` và `vendor/yt-dlp.exe` (nếu có) vào `publish/`; tham số `-NoVendor` để bỏ tool. Không chép `fake-child.exe`.
- Checklist trừ các mục đã đổi ở bảng "Khác bản C#": một dòng cho mỗi nút, ô nhập, thông báo lỗi và trạng thái trong năm file XAML của `MediaDetector.App/Views/`; chạy bản C# và bản Rust cạnh nhau rồi đánh dấu.

**Tests:**
- Chạy `publish/` ở một thư mục không có `Cargo.lock` phía trên: `data/` nằm cạnh exe; chạy từ thư mục không ghi được: `data/` nằm ở `%LOCALAPPDATA%`
- Trên máy hoặc Windows Sandbox không có .NET: app mở được và tải được một video. Nếu báo thiếu `VCRUNTIME140.dll` thì bật `+crt-static`
- Kill app bằng Task Manager giữa lúc tải: không còn `yt-dlp.exe`

### Task 11: Chuyển hẳn sang Rust

**Chỉ làm khi `parity-checklist.md` đã đánh dấu hết và user đồng ý xóa bản C#.**

**Files:**
- Delete: `MediaDetector.App/`, `MediaDetector.Core/`, `MediaDetector.Core.Tests/`, `MediaDetector.App.Tests/`, `MediaDetector.sln`, `Directory.Build.props`
- Modify: `CLAUDE.md`, `README.md`, `vendor/README.md`, `.gitignore`

**Logic:**
- Trước khi xóa: `git status` sạch, để bản C# còn nguyên trong lịch sử git.
- Golden JSON ở lại làm test hồi quy; code xuất golden bị xóa cùng bản C#.
- CLAUDE.md: giữ các bài học vẫn đúng (403, `-f` selector, đặt tên, retry), bỏ phần chỉ thuộc WPF, thêm bẫy mới: MP4 fragmented, `elst`, ảnh bìa MP4 đọc ra loại `Other`, `@PATH`.

- `vendor/`: xóa `node.exe`, `ffmpeg.exe`, `ffprobe.exe` trên máy chỉ khi user đồng ý; chúng không nằm trong git.

**Tests:**
- Clone repo sang thư mục mới: `cargo test --workspace` pass, `scripts/publish.ps1` ra bản chạy được
- `git ls-files` không còn `.cs`, `.csproj`, `.sln`, `.xaml`
