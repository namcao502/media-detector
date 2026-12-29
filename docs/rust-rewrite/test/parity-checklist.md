# So bản Rust với bản C#

Một dòng cho mỗi nút, ô nhập, thông báo và trạng thái trong năm file XAML của `MediaDetector.App/Views/`.
Các mục đã đổi có chủ ý nằm ở bảng "Khác bản C#" trong `plan.md`, không lặp lại ở đây.

- `[x]` đã kiểm tra trên bản Rust. **test** = test tự động, **thật** = chạy app thật.
- `[ ]` chưa ai kiểm tra; phải làm trước Task 11.
- Cột đối chiếu là code và XAML của bản C#; chưa mở hai app cạnh nhau.

> Dấu "thật" được đánh khi giao diện còn là Slint. Sau khi đổi sang egui chỉ chạy thật lại các mục ghi ở `impl/impl-notes.md`, mục "Đổi giao diện từ Slint sang egui".

## MainWindow

- [x] Nút Fix metadata mở cửa sổ (test, thật)
- [x] Chọn System / Light / Dark, nhớ sau khi mở lại (test, thật)
- [ ] Chú thích khi rê chuột: Fix metadata, Settings, đường dẫn đang lưu
- [x] "Checking dependencies...", "Ready", "1 problem" (test, thật)
- [x] Nút Recheck, khóa khi đang kiểm tra (test)
- [x] Nút `...` mở chi tiết yt-dlp: phiên bản và đường dẫn (thật)
- [x] Thiếu yt-dlp: ô link và Detect bị khóa, có nút Install, log cài đặt hiện từng dòng (test)
- [ ] Install tải yt-dlp thật về `vendor/`
- [ ] Nút Get it và Open folder ở dòng yt-dlp
- [x] Cập nhật yt-dlp lỗi: "Update failed -- click Retry to try again" và nút Retry (test)
- [x] Thư mục lưu: hiện đường dẫn, Reset về mặc định, nhớ sau khi mở lại (test)
- [ ] Hộp thoại Browse
- [ ] Nút Open mở Explorer
- [x] Ô link: chữ gợi ý, viền xanh khi đang gõ, Enter để Detect (thật)
- [x] Link sai: "Enter a YouTube video or playlist link" (test)
- [x] Khung lỗi và nút Dismiss (test, thật)
- [x] "Clean names" dùng chung cho video và playlist, nhớ lựa chọn (test)
- [x] Thẻ tên video và kênh, ảnh thu nhỏ (test, thật)
- [x] Nút Paste dán link rồi tự đọc (test)
- [ ] Nút Paste với clipboard thật của Windows
- [ ] Gõ tiếng Việt bằng Unikey ở ô link, ô tên file, ô Title / Artist

## FileNameRow

- [x] Tên file xem trước, nút Edit (thật)
- [x] Enter hoặc Save để lưu, Escape hoặc Cancel để bỏ (thật)
- [x] Reset to automatic khi đã đặt tên riêng (thật)
- [ ] Chú thích tên trên YouTube khi rê chuột

## FormatTabsView

- [x] Video / Music, nút chọn chất lượng và một nút Download (test, thật)
- [x] "All N formats" mở và đóng danh sách đầy đủ (test, thật)
- [x] Mỗi dòng: chất lượng, đuôi file, codec, fps, dung lượng, nhãn iPhone (test, thật)
- [x] Download, đổi thành Cancel khi đang tải, Retry sau khi lỗi hoặc hủy (test, thật)
- [x] Bước đang làm, phần trăm, dung lượng, thời gian còn lại (test, thật)
- [x] "no update for Ns" (test)
- [x] "Saved to ..." và nút Open Folder hiện ra (test, thật)
- [ ] Bấm Open Folder mở Explorer
- [x] Dòng lỗi, dòng đã hủy (test, thật)

## PlaylistPanelView

- [x] Tên playlist, số bài (test, thật)
- [x] Video / Music, MP3 / M4A; số bài cùng lúc nằm ở Settings (test, thật)
- [ ] Tải playlist dạng video trong cửa sổ
- [x] Download all N tracks, Cancel, Download again, Start again (test, thật)
- [x] "N of M done", phần trăm chung, "N downloading . tốc độ" (test, thật)
- [x] Từng bài: biểu tượng, phần trăm, bước, "retry 2/5", "failed" (test, thật)
- [x] Tổng kết: "Downloaded N of M", " -- stopped", "(N failed)" (test, thật)
- [ ] Bấm Open Folder của playlist
- [ ] Chú thích tên gốc của bài khi rê chuột

## MetadataFixWindow

- [x] "No file chosen", ô Title / Artist và Save bị khóa khi chưa có file (test, thật)
- [x] Chọn file thì hiện title / artist đang có (test, thật)
- [x] Hộp thoại chọn file và chọn thư mục (thật)
- [x] Title trống thì không Save được (test)
- [x] "Saved." và "Could not write metadata for this file." (test, thật)
- [x] MP4 fragmented bị từ chối, file không đổi (test)
- [x] Sửa cả thư mục: hỏi trước, nêu số file và số ảnh sẽ xóa, Cancel không ghi gì (test, thật)
- [x] "Repairing N of M...", dòng tổng kết (test, thật)
- [x] "No taggable audio or video files in that folder." (test)
- [x] Nút Back và phím Escape quay về trang trước (test)

## Chỉ có ở bản Rust

- [x] About: phiên bản app, phiên bản yt-dlp, giấy phép LAME (test, thật)
- [ ] Nút LAME website

## Đóng gói

- [x] `scripts/publish.ps1` ra đúng `MediaDetector.exe` và `vendor/yt-dlp.exe`; `-NoVendor` bỏ `yt-dlp.exe` (thật)
- [x] Chạy ở thư mục không có `Cargo.lock` phía trên: `data/` nằm cạnh exe (test, thật)
- [x] Thư mục không ghi được: dùng `%LOCALAPPDATA%` (test; không chạy thật vì sẽ ghi vào thư mục cài đặt thật của user)
- [x] Exe không cần `VCRUNTIME140.dll` hay .NET (thật: đọc danh sách DLL trong exe)
- [ ] Mở và tải một video trên máy khác hoặc Windows Sandbox
- [x] Tắt app đột ngột giữa lúc tải: không còn `yt-dlp.exe`, không có `.mp4` dở mang tên thật (thật)
- [x] Vẽ bằng GPU (mặc định) (thật)

## Cài bằng lệnh PowerShell

- [x] `irm <link>/install.ps1 | iex` từ máy chủ web cục bộ: cài mới, có mục trong Start menu và Settings > Apps (thật)
- [x] Cài đè để nâng cấp: giữ `data/` và `yt-dlp.exe` đang có (thật)
- [x] File tải về bị hỏng, hoặc app đang mở: báo lỗi, bản đang cài không đổi (thật)
- [x] Không tải được yt-dlp: vẫn cài app, nhắc dùng nút Install (thật)
- [x] Gỡ: xóa app, cài đặt, yt-dlp, shortcut; giữ file lạ trong thư mục (thật)
- [ ] Cài từ GitHub Releases thật (chưa có bản phát hành)
- [ ] Windows SmartScreen / Defender với exe không ký số
