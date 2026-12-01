# 8bitMusic

[English](./README.md) · **Tiếng Việt**

Trình phát nhạc mã nguồn mở cho Windows **chứng minh được** mình bit-perfect thay vì chỉ tuyên bố. Âm thanh lossless đi từ tệp nhạc tới bộ đệm driver của DAC mà không bị thay đổi, và trình phát kiểm tra điều đó bằng mã băm MD5.

[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](./LICENSE)
![Platform: Windows 10/11 x64](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-informational.svg)

## Vì sao có 8bitMusic

Phần lớn trình phát "bit-perfect" yêu cầu bạn tin vào một tùy chọn. 8bitMusic được xây dựng để tuyên bố đó kiểm chứng được:

- **Không dùng số thực trên đường lossless.** PCM, FLAC, ALAC, WAV, AIFF và DSD không bao giờ bị đổi sang `f32`/`f64`. Mẫu âm thanh giữ nguyên định dạng số nguyên gốc từ bộ giải mã tới driver.
- **Đầu ra được kiểm chứng bằng mã băm.** Một bộ đo băm so sánh dữ liệu ghi vào bộ đệm driver với MD5 trong `STREAMINFO` của FLAC và một đáp án độc lập, tới tận ranh giới bộ đệm WASAPI / ASIO.
- **Huy hiệu trung thực.** Trình phát chỉ hiện `● Bit-perfect` khi toàn bộ chuỗi phát cho phép. Nguồn lossy hoặc số thực, chế độ Shared, hay volume Windows bị hạ đều hiện `▲ Không Bit-perfect`, lý do chỉ cách một cú bấm.
- **Không âm thầm chuyển chế độ.** Chế độ phát chỉ đổi khi chính bạn đổi.

## Tính năng

- **Ba chế độ phát, chọn riêng cho từng thiết bị**
  - **ASIO**: đi thẳng vào driver riêng của DAC qua giao tiếp `IASIO` tối giản tự viết, hỗ trợ PCM, DoP và DSD gốc (native DSD).
  - **WASAPI Exclusive**: hướng sự kiện, không đổi tần số lấy mẫu, không tự chuyển đổi định dạng.
  - **WASAPI Shared**: cho thiết bị không nhận chế độ độc quyền. Chế độ này được ghi rõ là không bit-perfect.
- **Định dạng:** FLAC, ALAC, WAV, AIFF, CAF, MP3, AAC/M4A, Ogg và DSD (DSF/DFF), PCM tới 32-bit / 768 kHz và DSD64–DSD512 (DSD gốc qua ASIO; DoP tới DSD256).
- **Phát nối liền (gapless)**, kể cả cắt độ trễ bộ mã hóa cho MP3 LAME và AAC iTunes.
- **Bảo vệ volume Windows.** Volume Windows giảm tín hiệu *sau* trình phát, kể cả khi dùng ASIO. 8bitMusic phát hiện điều này và, khi bạn đồng ý, khóa thiết bị ở 100% để bạn chỉnh âm lượng trên DAC.
- **Thư viện nhạc:** quét thư mục nhanh (10.000 bài trong khoảng 3 giây), tìm kiếm toàn văn, xem theo album và nghệ sĩ, ảnh bìa, playlist M3U8.
- **Thiết lập lần đầu** gồm ba bước: chọn DAC, chọn chế độ phát, đặt volume Windows.
- **Riêng tư từ thiết kế:** hoàn toàn offline, không telemetry, không analytics, không kết nối mạng.

> **Lưu ý:** giao diện hiện chỉ có **tiếng Việt**.

## Yêu cầu hệ thống

- Windows 10 (1803 trở lên) hoặc Windows 11, 64-bit.
- WebView2 Runtime (đã có sẵn trên Windows hiện nay; bộ cài tự tải nếu thiếu).
- Nên dùng DAC USB. Chế độ ASIO cần driver ASIO của hãng DAC.

Việc phát triển và kiểm thử phần cứng được thực hiện trên **SHANLING ONIX Alpha XI1**. DAC khác vẫn dùng được qua WASAPI hoặc ASIO, nhưng chưa được kiểm thử kỹ bằng.

## Cài đặt

Tải bộ cài mới nhất tại trang [**Releases**](https://github.com/Jura69/8bitMusic/releases). Có hai định dạng:

| Bộ cài | Phù hợp với | Ghi chú |
| --- | --- | --- |
| `8bitMusic_<version>_x64-setup.exe` (NSIS) | **Đa số người dùng** | Cài cho tài khoản hiện tại vào `%LOCALAPPDATA%\Programs\8bitMusic`. Không cần quyền Administrator. |
| `8bitMusic_<version>_x64_en-US.msi` (MSI) | Quản trị viên, triển khai tập trung | Gói Windows Installer chuẩn, dùng được với `msiexec`. |

Gỡ cài đặt tại **Settings → Apps → Installed apps**.

### Kiểm tra tệp tải về

Mỗi bản phát hành có kèm `SHA256SUMS.txt`. Đối chiếu với mã băm của tệp bạn đã tải:

```powershell
Get-FileHash .\8bitMusic_<version>_x64-setup.exe -Algorithm SHA256
```

### Windows SmartScreen

Các bản phát hành hiện chưa được ký số (đang làm thủ tục ký số qua SignPath Foundation), nên Windows có thể hiện *"Windows protected your PC"*. Sau khi đã kiểm tra mã băm, chọn **More info → Run anyway**.

## Bắt đầu sử dụng

1. Cắm DAC rồi mở 8bitMusic. Phần thiết lập sẽ dẫn bạn qua:
   1. **Thiết bị:** chọn DAC của bạn.
   2. **Chế độ phát:** gợi ý ASIO khi DAC có driver riêng, ngược lại là WASAPI Exclusive.
   3. **Volume Windows:** hạ âm lượng **trên DAC** trước, rồi để app khóa volume Windows ở 100% cho thiết bị đó. Với loa laptop, chọn không khóa.
2. Thêm thư mục nhạc. Thư viện sẽ quét thư mục; khi thêm tệp mới, bấm **Quét lại** trong **Cài đặt**.
3. Phát một bài và xem huy hiệu. Các nút ⓘ giải thích từng tùy chọn bằng lời dễ hiểu.

Bạn có thể chạy lại phần thiết lập bất cứ lúc nào bằng nút **Chạy lại thiết lập** trong **Cài đặt**.

## Build từ mã nguồn

### Chuẩn bị

- Windows 10/11 x64. Trên Linux chỉ build và kiểm thử crate lõi độc lập nền tảng (`bitmusic-engine-core`).
- Rust (phiên bản ghim trong `rust-toolchain.toml` được `rustup` tự cài), kèm `clippy` và `rustfmt`.
- Visual Studio Build Tools (MSVC) và Windows SDK.
- Node.js 22 trở lên, kèm `npm`.

### Lệnh

```powershell
# Build frontend trước; app Tauri nhúng app/dist
cd app
npm ci
npm run build
cd ..

# Định dạng, lint, test, kiểm tra luật kiến trúc và phụ thuộc
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check

# Chạy app ở chế độ phát triển
cd app
npm run tauri dev

# Đóng gói bộ cài MSI và NSIS vào target\release\bundle\
npx tauri build --bundles msi,nsis -- --locked
```

### Kiểm thử phần cứng

Các test phát ra DAC thật nằm sau feature `hw-tests` và phải chạy tuần tự:

```powershell
cargo test --workspace --features hw-tests -- --test-threads=1
```

> **An toàn thính giác:** hạ volume DAC hoặc rút tai nghe trước khi chạy test phần cứng hay `bitmusic-hw-probe play`. Tín hiệu test có đỉnh không quá −40 dBFS, và `hw-probe play` từ chối tệp to hơn trừ khi bạn truyền `--allow-loud`.

## Cấu trúc dự án

| Đường dẫn | Nội dung |
| --- | --- |
| `crates/engine-core` | Giải mã độc lập nền tảng, thương lượng định dạng, ring buffer thời gian thực, kiểm chứng băm |
| `crates/output-wasapi` | Đầu ra WASAPI Exclusive và Shared |
| `crates/output-asio` | Đầu ra ASIO (PCM, DoP, DSD gốc) |
| `crates/library` | Quét thư viện, tag, tìm kiếm SQLite + FTS5, playlist, ảnh bìa |
| `crates/hw-probe` | Công cụ dòng lệnh dò thiết bị và phát thử |
| `crates/arch-guard` | Luật kiến trúc và chính sách tự động |
| `app/` | Ứng dụng desktop (Tauri 2 + Svelte 5) |

Tài liệu thêm: [kiến trúc hệ thống](./docs/system-architecture.md), [chuẩn mã nguồn](./docs/code-standards.md), [hướng dẫn thiết kế](./docs/design-guidelines.md), [hướng dẫn build và phát hành](./docs/deployment-guide.md).

## Chính sách ký số (Code signing policy)

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

- **Tác giả (Authors):** người đóng góp gửi thay đổi qua pull request tới [`Jura69/8bitMusic`](https://github.com/Jura69/8bitMusic).
- **Người rà soát (Reviewers):** bảo trì viên rà soát mã và kết quả CI (`cargo-deny`, `clippy`, test, bundle) trước khi hợp nhất vào `main`.
- **Người phê duyệt (Approvers):** chủ dự án ([`Jura69`](https://github.com/Jura69)) tạo thẻ phát hành `v*` được bảo vệ và phê duyệt thủ công từng yêu cầu ký số.
- **Build kiểm chứng được:** mọi bộ cài được build từ mã nguồn công khai trên GitHub-hosted runner bởi [`.github/workflows/release.yml`](./.github/workflows/release.yml), không dùng cache, có `--locked`, ghim mọi GitHub Action theo full commit SHA, và kiểm tra giấy phép/lỗ hổng bằng `cargo-deny`.

## Quyền riêng tư

8bitMusic chạy hoàn toàn trên máy của bạn:

- **Không** thu thập dữ liệu cá nhân, **không** gửi telemetry hay báo cáo lỗi, **không** nhúng analytics, **không** tạo bất kỳ kết nối mạng nào.
- Chính sách bảo mật nội dung (`default-src 'self'`) của app chặn tải phông chữ, hình ảnh hay script từ Internet.
- Cơ sở dữ liệu thư viện và playlist chỉ nằm trên ổ đĩa của bạn.

## Giấy phép

8bitMusic là phần mềm tự do phát hành theo [GNU General Public License v3.0 or later](./LICENSE). Ghi công thư viện bên thứ ba nằm trong [THIRD-PARTY.md](./THIRD-PARTY.md).

ASIO là thương hiệu của Steinberg Media Technologies GmbH. 8bitMusic không liên kết với và không được Steinberg bảo trợ.
