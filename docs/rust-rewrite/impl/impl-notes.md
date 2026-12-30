# Implementation notes: rust-rewrite

## Task 1: Workspace, golden data, logic thuần
- **Lệch:** không có.
- **Quyết định:** `naming` tách thêm `naming/show.rs` (tên chương trình, dàn diễn viên) để mỗi file dưới 300 dòng.
- **Quyết định:** `get_kind` đọc query giống .NET: key không phân biệt hoa thường, key lặp nối bằng `,`, key không có `=` coi như không có giá trị.
- **Quyết định:** regex có `$` được viết thêm `\n?` vì `$` của .NET khớp trước ký tự xuống dòng cuối, của Rust thì không.
- **Đánh đổi:** URL không nằm trong golden; crate `url` và `System.Uri` có thể khác nhau ở link sai định dạng, chỉ có test port che phần này.
- **Kiểm tra:** 57 unit test và 3 golden test pass (golden gồm 220 title thật lấy từ kết quả tìm kiếm, file chỉ ở máy), 292/292 test C# pass, fmt và clippy sạch.

## Task 2: Lớp yt-dlp thuần
- **Lệch:** `parse_playlist_entries` trả `PlaylistDump { title, entries }` thay cho tuple của C#. `[]` hoặc `null` là lỗi JSON, không phải playlist rỗng.
- **Quyết định:** URL luôn đứng cuối, sau `--`. `DownloadPhase` so sánh được theo thứ tự khai báo; translator dựa vào đó để không lùi phase.
- **Quyết định:** dữ liệu test trong `tests/golden/ytdlp/` là output thật của yt-dlp 2026.12.12, đã thay đường dẫn máy.
- **Đánh đổi:** video không có luồng m4a https sẽ báo lỗi, không tự chuyển sang webm / opus.
- **Task sau cần nhớ:** file đã tải sẵn in `@PROG NA ...` nên phần trăm là 0, lấy `@PATH` làm dấu hiệu xong. Test C# không port: các test về ffmpeg, embed, convert, `ParseDestination`, `ParseThumbnailPath`, và `Best` audio (đã bỏ có chủ ý).
- **Kiểm tra:** 96 unit test và 4 golden test pass, 292/292 test C# pass. Chạy thật bằng lệnh do Rust tạo, không Node, không ffmpeg: detect 2 video, 1 playlist, tải m4a, 720p, một format chọn tay, và một video không tồn tại (báo đúng lỗi).

## Task 3: Tiến trình
- **Lệch:** `run_track` bỏ tham số `label` vì chưa có gì dùng; nơi nhận dòng tự thêm nhãn khi ghi log (Task 7).
- **Quyết định:** nếu tiến trình cháu còn giữ pipe 2 giây sau khi yt-dlp thoát thì kill cả job, đọc nốt phần đã có và giữ nguyên mã thoát thật.
- **Quyết định:** bên nhận đóng channel thì vẫn chờ cả cây tiến trình chết rồi mới trả về, để xóa file `.part` ngay sau đó không bị báo file đang dùng.
- **Đánh đổi:** hủy đúng lúc yt-dlp vừa xong thì vẫn tính là hủy.
- **Task sau cần nhớ:** treo không kèm dòng lỗi nào, tầng trên phải tự báo. Với `yt-dlp -U`: chưa kiểm tra việc job kill mất lệnh dọn `yt-dlp.exe.old` chạy sau khi thoát, thử khi làm phần cập nhật.
- **Test C# không port:** 4 test về `PYTHONIOENCODING`, 3 test API của `JobObject` (process-wrap lo), `ZeroIdleTimeoutDisablesTheWatchdog` (`None` thay cho 0).
- **Kiểm tra:** 23/23 test pass; reviewer độc lập duyệt, đã sửa 4 điểm MINOR.

## Task 5: Ghép MP4, chuyển MP3, ảnh bìa
- **Lệch:** tách thêm `mp4_boxes.rs`, `mp4_fragments.rs`, `remux.rs` để không file nào quá 230 dòng.
- **Quyết định:** đầu vào phải đúng thứ tự hình rồi tiếng. Giới hạn chống file độc hại: 8 triệu sample mỗi track, tổng sample không vượt kích thước file, ảnh tối đa 8192 px mỗi cạnh.
- **Quyết định:** ghi thẻ `Info` của LAME vào khung đầu MP3. Bản thử để khung đó trống, thừa khoảng 26 ms im lặng.
- **Task sau cần nhớ:** chưa thử `encode_mp3` với AAC bị phá; Task 7 phải bắt panic từ `spawn_blocking`.
- **Kiểm tra:** 14 test media và 3 unit test pass. Chạy thật chung với Task 3, không Node, không ffmpeg: 3 video và 1 m4a tải cùng lúc rồi ghép, mọi gói dữ liệu giống `ffmpeg -c copy`, giải mã không lỗi, MP3 đúng thời lượng; hủy giữa chừng không sót tiến trình nào. Ghép video 10 phút 720p mất 0,1 giây, chuyển MP3 mất 13 giây khi chạy song song (bản debug).

## Task 4: Lưu trữ, log, công cụ
- **Lệch:** bảng dependency chỉ có một dòng, `rows::build` nhận thẳng `YtdlpState`. Log giữ đúng 10 file kể cả file mới (bản C# giữ 11).
- **Quyết định:** đọc `settings.json` theo từng key, một giá trị sai không làm mất các giá trị khác.
- **Quyết định:** bật `system-proxy` cho `reqwest` vì `HttpClient` của C# dùng proxy của Windows.
- **Quyết định:** `yt-dlp -U` để lại `yt-dlp.exe.old`, vì lệnh xóa chạy trễ của nó bị job kill theo. App tự xóa file này ở lần kiểm tra kế tiếp.
- **Test C# không port:** 7 test ffmpeg, 3 test tìm cặp ffmpeg + ffprobe, 4 test Node / LTS. Các test "ba dòng" gộp vào test một dòng; ba test thư mục tool gộp thành một.
- **Chưa kiểm tra:** tải thật qua HTTPS, `yt-dlp -U` thật, mở thư mục bằng Explorer.
- **Kiểm tra:** 45 unit test mới pass.

## Task 6: Tag và sửa hàng loạt
- **Lệch:** ghi ID3v2.3 như bản C#; mặc định của `lofty` là 2.4, nhiều trình phát cũ không đọc.
- **Quyết định:** title và artist ghi vào mọi loại tag có sẵn trong file, để ID3v1 cũ không hiện tên cũ. Loại file nhận theo nội dung vì lúc ghi tag file còn mang đuôi `.part`.
- **Quyết định:** ảnh `.jpg` không phải JPEG / PNG thật thì bỏ qua và giữ lại, bản C# sẽ cố nhúng.
- **Đánh đổi:** `lofty` ghi thẳng vào file, mất điện giữa chừng có thể hỏng file. Đường tải không dính vì ghi vào file tạm; chỉ ảnh hưởng nút sửa tag.
- **Kiểm tra:** 23 test pass. Windows đọc đúng title, artist tiếng Việt của mp3, m4a, mp4 vừa ghi.

## Task 7: Services và playlist
- **Lệch:** thêm `finish.rs` và `download/path_lock.rs`; `run_download`, `run_playlist` nhận thêm `Tools` để test trỏ vào yt-dlp giả.
- **Lệch:** `TrackOutcome::Failed` mang `can_retry` thay cho `is_hung`, để id video sai cũng không phải chờ thử lại.
- **Quyết định:** hủy lúc đang lấy danh sách bài thì kết thúc bằng `BatchDone` rỗng có cờ hủy (bản C# báo lỗi).
- **Quyết định:** ghi tag lỗi thì ghép lại file và để không tag, vì `lofty` có thể đã cắt cụt file. MP3 phải chuyển lại từ đầu.
- **Quyết định:** file đích bất ngờ xuất hiện trong lúc tải thì giữ file đó, bỏ bản vừa tải.
- **Quyết định:** file luồng bị cụt tính là `Unsupported` nên bị xóa, lần thử sau tải lại từ đầu.
- **Đánh đổi:** đóng receiver của lượt tải đơn thì vẫn tải tiếp; chỉ playlist dừng.
- **Task sau cần nhớ:** ô xem trước tên file phải gọi `services::stem_for`. Chưa có test cho dòng báo treo 5 phút và cho panic trong `spawn_blocking`, và cho việc giữ khóa khi future bị bỏ giữa lúc ghép.
- **Test C# không port:** `BuildArgs_IncludesFormatProgressTemplateAndNoPlaylist`, `BuildArgs_UsesLiteralOutputPathWithOnlyExtTemplated` (đã có ở `ytdlp::args`), `BuildArgs_OmitsMetadataWithoutFfmpeg`, `StemFor_MatchesWhatBuildArgsUses`.
- **Ép 1 worker:** `runs_that_many_tracks_at_once` fail (0 bài xong, cần 6), đúng như mong muốn.
- **Review độc lập:** 1 CRITICAL (trộn phần tải dở của hai video trùng tên), 2 IMPORTANT (tag lỗi để lại file cụt, `$` trong tên), 7 MINOR. Đã sửa hết lỗi code; phần test còn thiếu ghi ở trên. Test của lỗi CRITICAL fail khi bỏ id khỏi tên file tạm.
- **Kiểm tra:** 268/268 test Rust pass. Chạy thật, `vendor/` chỉ có `yt-dlp.exe` 2026.08.19: mp4 720p và 1080p có tiếng, m4a, playlist 11 bài ra mp3 (79 giây) và m4a (23 giây); mỗi file đúng một ảnh, title và artist đúng, không sót file tạm. Chạy lại playlist mất 3 giây, không tải gì, file không đổi. Kill app giữa chừng: yt-dlp chết theo, chạy lại thì xong.
- **403:** khoảng 1/4 lượt gọi yt-dlp bị YouTube từ chối, thử lại thì qua. Thêm Node không giúp vì bộ giải mã của bản 2026.08.19 lỗi với trình phát hiện tại (`Error running node process`). Chưa đo lại với bản yt-dlp mới.

## Task 8: Khung cửa sổ
- **Lệch:** kết quả về UI qua channel `tokio::sync` đọc trong `slint::spawn_local`, không dùng `upgrade_in_event_loop`, để callback giữ được `Rc`. Đã sửa plan.
- **Lệch:** thêm `backend.rs` (các hàm chạm ra ngoài, test thay bằng hàm giả), `settings_store.rs`, `ui/icon.slint`, `ui/textbox.slint`.
- **Quyết định:** nút Detect đã chạy thật và hiện thẻ tên video / tên playlist; Task 9 thay thẻ playlist và thêm ô "Clean names". Chưa có nút Fix metadata và About (Task 10).
- **Quyết định:** hiện lỗi mở thư mục, mở link (bản C# có lưu lỗi nhưng không hiện). Nút Open tạo thư mục trước nếu chưa có.
- **Task sau cần nhớ:** nền tảng Slint chỉ khởi tạo được một lần mỗi tiến trình test, nên mỗi file test chỉ có một `#[test]` chạy lần lượt các kịch bản. Test UI cần bản debug.
- **Kiểm tra:** 7 test app (một test gồm 7 kịch bản cửa sổ), lint sạch. Mở app thật trong thư mục tạm, vẽ bằng CPU (`SLINT_BACKEND=winit-software`) vì máy đang khóa màn hình: sáng, tối, 600x700, toàn màn hình; dò video + playlist, playlist không tồn tại, Enter, Tab, phím cách, link dài, chuỗi phím tiếng Việt có xóa lùi; đóng app lúc đang dò mất 84 ms và không sót `yt-dlp.exe`. `yt-dlp -U` thật chạy được (2026.08.19 lên 2026.12.12).
- **Chưa kiểm tra:** bộ vẽ GPU mặc định nhìn bằng mắt, tooltip, hộp thoại Browse, nút Open / Get it, gõ bằng Unikey thật, nút Install tải thật.

## Task 9: Tải video và playlist trên UI
- **Lệch:** thêm `results.rs` (kết quả của một lần Detect), `ui/file_name.slint`, `segmented.slint`, `track_row.slint`, `progress.slint`; `playlist_panel.rs` tách thêm `track.rs`, `view.rs`.
- **Lệch:** không dùng ComboBox; định dạng và số bài song song đều là nút chọn liền nhau.
- **Lệch (core):** `AudioFormat` có thêm `channels` để cộng đúng dung lượng tiếng stereo; `parse_media_info` chỉ giữ tiếng gốc (xem bảng "Khác bản C#"); lỗi giống nhau của hai luồng chỉ báo một lần.
- **Quyết định:** Detect mới trong lúc đang tải thì lượt tải cũ vẫn chạy ngầm như bản C#, không còn nút Cancel cho nó; nó không ghi vào kết quả mới.
- **Quyết định:** hủy playlist thì bài dở về trạng thái chờ (bản C# để nguyên biểu tượng đang tải).
- **Quyết định:** thanh cuộn nằm ở lề phải, ngoài nội dung (`Theme.scrollbar-lane`).
- **Kiểm tra:** 293/293 test pass, lint sạch. Chạy thật trong thư mục tạm: mp4 240p và 2160p (383 MB), mp3; hủy 2160p ở 8,7% rồi không còn `yt-dlp.exe`, file dở giữ lại; hủy playlist 11 bài giữa chừng (8 tiến trình tắt hết), chạy lại đủ 11/11; sửa tên bằng Enter và Escape; 600x700, sáng và tối.
- **403:** với yt-dlp 2026.12.12, 7/19 lượt tải bị từ chối. Playlist tự thử lại nên vẫn xong; video lẻ thì báo lỗi ngay như bản C#, có lần phải bấm 4 lần. Đã sửa, xem mục dưới.
- **Trùng tên:** tải 2160p xong rồi bấm 1440p thì báo "Saved" ngay mà không tải, vì hai bản cùng tên file (bản C# cũng vậy). Đã sửa, xem mục dưới.
- **Chưa kiểm tra:** tooltip, nút Open Folder, bộ vẽ GPU, gõ bằng Unikey thật, playlist video trong cửa sổ.

## Sửa sau Task 9: 403 và trùng tên file
- **Quyết định:** chỉ thử lại khi gặp `HTTP Error 403`; lỗi khác báo ngay. Dòng đang tải ghi "try 2 of 5"; Cancel trong lúc chờ có tác dụng ngay.
- **Quyết định:** so độ phân giải bằng cách đọc chiều cao trong chính file MP4 đã có (`media::video_height`), nên nhận ra cả file do bản C# tải. Không đọc được thì coi là file đã có, như cũ.
- **Đánh đổi:** bản tải đầu giữ tên gọn, chỉ bản sau mới thêm `(1440p)`. Bỏ phương án luôn ghi độ phân giải vì đổi tên mọi file.
- **Đánh đổi:** bấm hai độ phân giải cùng lúc thì lượt sau chờ lượt trước xong rồi mới tải.
- **Còn lại:** cùng độ phân giải khác codec, hai mức bitrate M4A, và playlist đổi chất lượng vẫn coi file cũ là đã xong.
- **Còn lại:** lỗi "Sign in to confirm you're not a bot" cũng hay tự hết (gặp 1 lần khi chạy thật, lượt sau qua) nhưng video lẻ chưa tự thử lại.
- **Kiểm tra:** 299/299 test pass, lint sạch. Tải thật bằng dòng lệnh: 144p, lặp lại 144p (không tải lại), 360p (gặp 403, lượt 2 qua, ra file `(360p)`). Chưa nhìn dòng "try 2 of 5" trong cửa sổ thật.

## Task 10: Cửa sổ phụ, đóng gói, checklist
- **Lệch:** bước xác nhận sửa thư mục nằm trong cửa sổ, không dùng hộp thoại Windows, để test bấm được và theo đúng theme.
- **Lệch:** thêm `dialogs.rs` (mỗi cửa sổ phụ chỉ có một bản, theo theme, đóng cùng cửa sổ chính) và `about_window.rs`.
- **Lệch:** exe cần `VCRUNTIME140.dll`, nên bật `+crt-static` trong `.cargo/config.toml` cho mọi bản build. Đổi cờ này làm build lại từ đầu một lần (khoảng 9 phút cho bản release; lần sau khoảng 75 giây).
- **Quyết định:** bấm Fix metadata khi cửa sổ đang mở, hoặc đang sửa dở, thì đưa đúng cửa sổ đó lên trước; còn lại mở mới và trống.
- **Quyết định:** lúc tắt app chờ tối đa 10 giây (trước là 2) cho việc ghi tag đang dở, vì tag ghi thẳng vào file của user.
- **Quyết định:** bộ lọc chọn file bỏ `.webm`, `lofty` không ghi được.
- **Task sau cần nhớ:** `publish/` nằm trong repo thì app chạy từ đó vẫn dùng `data/` và `vendor/` của repo (vì thấy `Cargo.lock`); muốn thử như máy khác phải chép ra ngoài.
- **Còn lại trước Task 11:** các dòng `[ ]` trong `test/parity-checklist.md`, và `impl/test-map.md` chưa có.
- **Kiểm tra:** 302/302 test pass, lint sạch. Bản đóng gói 26,7 MB cộng `yt-dlp.exe`: sửa một mp3 và một thư mục qua hộp thoại Windows thật (Windows đọc đúng title / artist tiếng Việt), tắt đột ngột giữa lúc tải 2160p thì không còn `yt-dlp.exe`.

## Cài bằng lệnh PowerShell (ngoài plan)
- **Quyết định:** cài vào `%LOCALAPPDATA%\Programs\MediaDetector`, không cần quyền admin. `data/` và `vendor/` nằm trong đó, nên gỡ app là mất cài đặt; nhạc và video đã tải không bị xóa.
- **Quyết định:** gói phát hành không kèm `yt-dlp.exe`; script tải bản mới nhất từ GitHub của yt-dlp và so SHA-256. App cũng so SHA-256 với `SHA256SUMS` trong cùng bản phát hành: bắt được file hỏng, không chống được việc tài khoản GitHub bị chiếm.
- **Quyết định:** `scripts/pack.ps1` chỉ tạo file trong `target/release-assets`, không đưa gì lên mạng.
- **Còn lại:** tăng `version` trong hai `Cargo.toml` mỗi lần phát hành; exe chưa ký số.
- **Bài học khi chụp cửa sổ thử:** cửa sổ phải nằm trong màn hình (dưới cùng cũng được), để ngoài màn hình thì không được vẽ lại.

## Giao diện hướng A (ngoài plan)
- **Quyết định:** mỗi độ phân giải một nút chọn, ưu tiên H.264; mặc định là H.264 cao nhất (thường 1080p). Dưới 360p chỉ có trong danh sách đầy đủ. Nhạc mặc định là MP3, cả ở playlist (trước là M4A).
- **Quyết định:** nút lớn và danh sách đầy đủ dùng chung một trạng thái tải, nên tải ở chỗ này thì chỗ kia cũng hiện.
- **Quyết định:** một nút dùng cho cả Paste và Detect: ô trống hoặc link đã đọc rồi thì là Paste (dán xong tự đọc), có link mới thì là Detect.
- **Quyết định:** thiếu yt-dlp thì thẻ báo lỗi và nút Install vẫn hiện ở trang chính; bình thường thì chỉ có trong Settings.
- **Lệch:** ảnh thu nhỏ do app tự tải (`media_core::thumbnail`, chỉ https, tối đa 8 MB, 10 giây); không tải được thì để ô trống, không báo lỗi.
- **Bài học:** `max-height` của `Text` không có tác dụng trong layout có `alignment`; phải bọc bằng `Rectangle` có `height`.
- **Kiểm tra:** 313/313 test pass, lint sạch. Chạy thật: 720p, 1080p, MP3, hủy 4K, playlist M4A rồi hủy, thiếu yt-dlp, sáng và tối, cỡ cửa sổ nhỏ nhất.
- **Chưa kiểm tra:** nút Paste với clipboard thật của Windows (test dùng clipboard giả).

## Đổi giao diện từ Slint sang egui (ngoài plan)
- **Lý do:** bản miễn phí của Slint bắt hiện logo trong About; user chọn egui. `media-core` giữ nguyên.
- **Lệch:** Fix metadata và About là trang trong cửa sổ chính (nút Back, phím Escape), không còn cửa sổ riêng.
- **Quyết định:** trạng thái nằm trong `App` trên luồng UI. Việc nặng gửi về một hàm sửa trạng thái; mỗi lần Detect có `id` riêng nên kết quả đến muộn của lần trước bị bỏ.
- **Quyết định:** font lấy từ `%SystemRoot%\Fonts` (Segoe UI); chữ Nhật, Hàn lấy font có sẵn của Windows. Không kèm font trong exe.
- **Đánh đổi:** egui không có sẵn menu chuột phải cho ô chữ, và chuột phải làm mất vùng đang chọn; `text_box.rs` tự làm phần này.
- **Test:** `egui_kittest` bấm bằng chuột ảo, không mở cửa sổ. Mỗi kịch bản một `#[test]`, thay cho một test dài như khi dùng Slint. Ảnh mọi trang: `cargo test -p media-app --test pictures -- --ignored`, ra `target/ui/egui/`.
- **Bài học:** `kittest` tự đặt theme sáng sau khi app mở, nên test theme phải bấm trong Settings; font hệ thống phải tự thêm vào test.
- **Quyết định:** kiểm tra yt-dlp xong thì con trỏ nằm sẵn trong ô link, để mở app là Ctrl+V, Enter được ngay. Phím Tab đi theo thứ tự vẽ nên nút bên phải được chọn trước ô bên trái.
- **Kiểm tra:** 343/343 test pass, lint sạch. Bản release 21,1 MB (Slint 27,3 MB), vẽ bằng GPU, chạy thật: gõ link 5/5 lần đúng, dò, tải 360p (26.578.287 byte), Settings, About, thiếu yt-dlp, theme tối, đóng app.
- **Bài học khi thử cửa sổ:** gửi phím bằng `PostMessage` phải tạm dừng tiến trình rồi gửi trọn cụm, gửi rời thì rơi ký tự; bấm nút qua UI Automation không lấy bàn phím của user.
- **Chạy thật thêm:** playlist 11 bài sang MP3 đủ 11/11 trong khoảng 80 giây, 3 bài bị 403 (4 lần) rồi tự thử lại được; MP3 lẻ; Fix metadata một file (tên và tag tiếng Việt) và cả thư mục, qua hộp thoại thật của Windows. Tag và ảnh bìa đọc lại bằng mutagen đều đúng.
- **Bài học khi thử cửa sổ:** chạy app và script trên một desktop riêng (`CreateDesktopW`, `lpDesktop`) thì cửa sổ thử không thể lấy bàn phím của user; UI Automation và `PrintWindow` vẫn dùng được ở đó.

## Task 11: Chuyển hẳn sang Rust
- **Lệch:** xóa bản C# khi checklist còn 6 mục trống, theo yêu cầu của user: Unikey thật, bấm hai link web, máy khác, SmartScreen, bản phát hành thật. Các mục này không cần bản C# để kiểm tra.
- **Lệch:** không làm `impl/test-map.md`; test C# không port đã ghi ở từng task phía trên.
- **Quyết định:** golden JSON giữ nguyên làm test hồi quy; code xuất golden mất theo bản C#, lấy lại từ commit `c14e3a1` nếu cần.
- **Chạy thật:** cài yt-dlp bằng nút Install, Browse sang thư mục có dấu, playlist 720p tải 3 bài rồi Cancel (tag, ảnh bìa, H.264 đúng, không sót tiến trình), đọc clipboard, mở Explorer.
- **Bài học:** clipboard thuộc về window station, nên thử trong một station riêng thì không đụng clipboard của user; nhưng ở đó cửa sổ không được vẽ.

## Phát hành v0.1.0
- **Quyết định:** `publish.ps1` đổi đường dẫn nguồn của thư viện (`--remap-path-prefix`), vì thông báo panic trong exe chứa thư mục home của người build, tức là tên user Windows.
- **Đánh đổi:** build phát hành dùng cờ khác `cargo build --release` thường, nên build xen kẽ hai kiểu thì thư viện phải biên dịch lại (khoảng 4,5 phút).
- **Chạy thật:** cài bằng lệnh trong README, mở, gỡ sạch cả thư mục, khóa registry và shortcut. Tag nằm ở `6e0ea2c`; sửa đổi `publish.ps1` đến sau tag đó.
