# Ghi công và Giấy phép Bên thứ ba (Third-Party Notices)

Dự án **8bitMusic** được phát hành theo giấy phép **GPL-3.0-or-later**. Tài liệu này ghi nhận bản quyền, giấy phép của các thành phần mã nguồn mở và đặc tả giao thức được sử dụng trong dự án.

---

## 1. Giao diện ASIO (Steinberg Media Technologies GmbH)

Crate `bitmusic-output-asio` (`crates/output-asio/src/ffi_iasio_vtable.rs`) sử dụng các khai báo hằng số, mã lỗi (`ASE_*`), bộ chọn `asioMessage` (`kAsioSelectorSupported`, `kAsioEngineVersion`, `kAsioResetRequest`, `kAsioBufferSizeChange`, `kAsioResyncRequest`, `kAsioLatenciesChanged`, `kAsioSupportsTimeInfo`, `kAsioOverload`), bộ chọn `ASIOFuture` (`kAsioSetIoFormat`, `kAsioGetIoFormat`, `kAsioCanDoIoFormat`), kiểu mẫu (`ASIOST*`) và bố cục cấu trúc C/COM 64-bit (`IAsioVtable` 24-slot = 192 byte, `AsioBufferInfo`, `AsioCallbacks`, `AsioChannelInfo`, `AsioTime`, `AsioIoFormat`) tự viết lại bằng ngôn ngữ Rust dựa trên tài liệu đặc tả `common/asio.h` và `common/iasiodrv.h` từ **Steinberg ASIO SDK 2.3.4** (phát hành ngày 2025-10-15 theo mô hình giấy phép kép bao gồm **GNU General Public License Version 3**).

- Kho mã nguồn này không chứa các tệp mã nguồn C/C++ của Steinberg ASIO SDK và không phụ thuộc vào crate `asio-sys`, trình biên dịch C++ hay LLVM/bindgen khi biên dịch.
- **Thông báo thương hiệu (Trademark Notice):**
  *ASIO is a trademark and software of Steinberg Media Technologies GmbH.*
  Tên sản phẩm (**8bitMusic**) không chứa thương hiệu "ASIO" theo đúng điều khoản sử dụng thương hiệu của Steinberg.

---

## 2. Các thư viện Rust (Cargo Crates)

| Crate | Giấy phép | Mục đích sử dụng |
|---|---|---|
| `symphonia` | `MPL-2.0` | Giải mã định dạng âm thanh (FLAC, ALAC, WAV, AIFF, MP3, AAC) và kiểm tra MD5 `STREAMINFO` (tương thích GPL-3.0 theo MPL-2.0 §3.3) |
| `wasapi` | `MIT` | Giao tiếp âm thanh Windows WASAPI Exclusive event-driven |
| `windows` | `MIT OR Apache-2.0` | Khai báo FFI hệ điều hành Windows (COM, Audio, Threading, Registry) |
| `rtrb` | `MIT OR Apache-2.0` | Hàng đợi vòng SPSC không khóa (wait-free ring buffer) cho luồng thời gian thực |
| `md-5` | `MIT OR Apache-2.0` | Băm MD5 kiểm chứng tính toàn vẹn luồng mẫu âm thanh |
| `lofty` | `MIT OR Apache-2.0` | Đọc siêu dữ liệu (tags) cho các định dạng nhạc PCM/lossy |
| `id3` | `MIT` | Đọc thẻ ID3v2 nhúng trong các tệp DSD (DSF/DFF) |
| `rusqlite` / `libsqlite3-sys` | `MIT` (SQLite: Public Domain) | Cơ sở dữ liệu thư viện nhạc cục bộ và tìm kiếm toàn văn FTS5 |
| `walkdir` | `Unlicense OR MIT` | Duyệt cây thư mục quét thư viện nhạc |
| `tauri` / `tauri-build` | `Apache-2.0 OR MIT` | Khung ứng dụng desktop và cầu nối IPC |

---

## 3. Các thư viện Frontend (npm Packages)

| Package | Giấy phép | Mục đích sử dụng |
|---|---|---|
| `svelte` | `MIT` | Khung giao diện người dùng phản ứng (Svelte 5) |
| `@tauri-apps/api`, `@tauri-apps/cli` | `Apache-2.0 OR MIT` | Giao tiếp IPC và công cụ đóng gói Tauri v2 |
| `vite`, `@sveltejs/vite-plugin-svelte` | `MIT` | Công cụ đóng gói frontend |
