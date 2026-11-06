# 8bitMusic

Trình phát nhạc mã nguồn mở (**GPL-3.0-or-later**) chứng minh được tính **bit-perfect** bằng kiểm chứng băm (MD5), không chỉ tuyên bố.

## Mục đích & Kiến trúc

- **Bit-perfect có kiểm chứng:** Engine Rust giữ nguyên định dạng mẫu gốc từ bộ giải mã tới buffer driver mà không đi qua đường số thực (float) đối với nguồn lossless, kèm bộ đo băm (`HashTap`) đối chiếu trực tiếp với MD5 `STREAMINFO` của FLAC và đáp án PRNG độc lập.
  - *Lưu ý ranh giới kiểm chứng:* `HashTap` chứng minh tính toàn vẹn từng bit tới đúng ranh giới bộ đệm giao cho driver phần cứng (`IAudioRenderClient::GetBuffer`/`ReleaseBuffer` với WASAPI Exclusive hoặc buffer `IASIO` với ASIO), kèm việc cấm tuyệt đối shared mode và các cờ tự chuyển đổi mẫu (`AUTOCONVERTPCM`, `SRC_DEFAULT_QUALITY`).
- **Đầu ra phần cứng chuyên biệt (Windows):**
  - **WASAPI Exclusive** (event-driven, không âm thầm fallback sang shared mode, không bật cờ `AUTOCONVERTPCM`/`SRC_DEFAULT_QUALITY`, tự xử lý `AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED`).
  - **ASIO** (giao tiếp trực tiếp qua vtable COM `IASIO` tự viết, hỗ trợ PCM, DoP và DSD gốc qua `ASIOFuture`).
- **Giao diện & Thư viện:** Tauri 2 + Svelte 5 + SQLite FTS5, danh sách ảo hóa hỗ trợ ≥ 10.000 bài và playlist M3U8.
- **Giao diện cho người mới (v0.2):** lần đầu mở app, thiết lập 3 bước dẫn qua chọn DAC, chọn chế độ phát có gợi ý (ASIO khi DAC có driver riêng, ngược lại WASAPI Exclusive) và khóa volume Windows ở 100%; giải thích nằm sau nút ⓘ. Chi tiết bố cục và quy tắc câu chữ: [`docs/design-guidelines.md`](./docs/design-guidelines.md).

## Trạng thái dự án

- **Phase 1 (Workspace, toolchain và CI):** Khởi tạo Cargo workspace, khung Tauri 2 + Svelte 5, kiểm tra giấy phép (`cargo-deny`) và CI đa nền tảng.
- **Phase 2 & 2b (Decode pipeline, bit-depth lẻ & `MeasuredSpec`):** Hoàn thiện `bitmusic-engine-core` và `bitmusic-test-fixtures` với giải mã PCM lossless không qua float (8/12/16/20/24/32-bit, WAV/AIFF/FLAC/ALAC tới 768 kHz), `analyze_source` đo thông số thật của luồng, máy trạng thái RT (`Priming → Streaming → Draining`) không cấp phát bộ nhớ, và kiểm chứng 2 oracle MD5 độc lập.
- **Phase 3 (Backend WASAPI Exclusive & `hw-probe`):** Hoàn thiện `bitmusic-output-wasapi` và CLI `bitmusic-hw-probe` (`list`, `wasapi-formats`, `play`), vượt qua ma trận kiểm thử phần cứng bit-perfect 11 tổ hợp (gồm 16/44.1–32/768 kHz, दोनों container `3B/24` & `4B/32`, và bit-depth lẻ `20/96`, `8/44.1`) trên DAC mục tiêu **SHANLING ONIX Alpha XI1**.
- **Phase 4 (Transport & Gapless):** Hoàn thiện bộ điều khiển `Player` (`PlayQueue`, `TrackBoundaries`, `DecoderPrefetch`, `PlayerSnapshot`), xử lý lỗi/khôi phục RT (`DeviceInvalidated`, `DriverResetRequest`, `RtStalled`), phát gapless không đặt `eos` giữa các bài cùng định dạng (khớp MD5 toàn chuỗi trên cả `FileOutput` và WASAPI Exclusive 24/96 trên XI1 với `silence_inside_data = 0`), mở lại thiết bị sạch khi đổi định dạng (`FormatReopened`), và cắt mẫu gapless cho MP3 LAME + AAC M4A (`iTunSMPB`).
- **Phase 5 (Backend ASIO — PCM):** Hoàn thiện `bitmusic-output-asio` với FFI vtable COM `IASIO` tự viết (không dùng `asio-sys` hay ASIO SDK), quét registry `HKLM\SOFTWARE\ASIO` kèm lớp chặn COM hijack per-user (`HKCU`), luồng STA riêng có cửa sổ ẩn `HWND_MESSAGE` + vòng bơm `MsgWaitForMultipleObjects`, de-interleave không cấp phát trong callback RT với bộ đếm `IN_CALLBACK` chống UAF khi teardown, lệnh `bitmusic-hw-probe asio-info`, và vượt qua ma trận kiểm thử phần cứng bit-perfect 6 tần số PCM (16/44.1 → 32/768 kHz) cùng gapless 2 bài 24/96 trên driver `"ONIX_XI1 ASIO"`.
- **Phase 6 (DSD: DSF/DFF, DoP 1.1 và ASIO Native DSD):** Hoàn thiện bộ đọc DSF/DFF (tự từ chối DST nén với `OutputError::UnsupportedDst`), đóng gói/mở gói DoP 1.1 đối xứng (`0x05`/`0xFA`), giao thức chuyển chế độ Native DSD qua `ASIOFuture` (`sampleType = 33`), lệnh `bitmusic-hw-probe asio-dsd`, và kiểm chứng phần cứng bit-perfect cho DoP DSD64–DSD256 (WASAPI & ASIO) cùng Native DSD64–DSD512 trên `"ONIX_XI1 ASIO"`.
- **Phase 7 (Volume phần cứng & Trạng thái Bit-Perfect trung thực):** Hoàn thiện quy tắc `decide_volume_caps` (chỉ mở thanh trượt phần cứng khi có cờ `ENDPOINT_HARDWARE_SUPPORT_VOLUME` và dải `>= 20 dB`; tự động khóa ở 100% / 0 dB với `RangeTooSmall` trên SHANLING ONIX Alpha XI1 do dải `0,25 dB` và `AsioNoVolume` trên ASIO mà không gọi `SetMasterVolumeLevel`), truy vấn `IAudioEndpointVolume` trong `bitmusic-output-wasapi` & `bitmusic-hw-probe`, và bộ đánh giá `BitPerfectStatus` / `NotBitPerfectReason` trung thực từ dữ liệu định dạng và bộ đếm nguyên tử RT (`OutputShared` + `TapReport`).
- **Phase 8 (Thư viện nhạc & Playlist — `bitmusic-library`):** Hoàn thiện lưu trữ SQLite WAL kèm migration `PRAGMA user_version` tự sao lưu `VACUUM INTO` trước khi nâng cấp và chặn mở DB đời mới hơn, bộ đọc tag kết hợp thông số kỹ thuật luồng thật từ `analyze_source` với `lofty`/`id3`, trình quét thư mục đa luồng có cache `(mtime, size)` + `scan_journal` / `catch_unwind` cách ly file gây panic (`quarantined = 1`), tìm kiếm FTS5 khử độc cú pháp, quản lý playlist giữ nguyên item khi xóa thư mục và tự nối lại theo `path`, xuất M3U8 UTF-8 không BOM chống chèn dòng CR/LF, và vượt qua benchmark 10.000 track (`~2,3–2,9 giây` quét lần đầu, `~68–87 ms` quét lại).
- **Phase 9 (Tauri UI — `bitmusic-app`):** Hoàn thiện hệ thống thiết kế Dark Audiophile Studio (`docs/design-guidelines.md`), cầu nối IPC Tauri 2 (`EngineHandle` với `AppAudioOutput` động, `LibraryHandle`, `PlaybackTicker` 10 Hz qua `Channel<PlaybackTick>` + 7 sự kiện rời rạc), allowlist 33 command trong `build.rs` với hộp thoại chọn thư mục/lưu M3U8 mở từ phía Rust (`tauri-plugin-dialog`) và kiểm tra chặt `device_id`, giao diện Svelte 5 Runes + `@tanstack/virtual-core` (10.000+ track ảo hóa, hiển thị `MeasuredSpec` thực tế và cảnh báo lệch header, `BitPerfectBadge` tiếng Việt hỗ trợ bàn phím, trang Cài đặt hiển thị đường dẫn DLL ASIO + xác nhận DoP), ESLint cấm `{@html}`, và vượt qua kiểm thử phần cứng trên **SHANLING ONIX Alpha XI1** với mức CPU 60s `~0,37–0,45%` (`< 2%`).
- **Phase 10a (Bộ cài MSI & NSIS, Release Workflow & Tài liệu triển khai):** Hoàn thiện cấu hình đóng gói `tauri.conf.json` (`targets = ["msi", "nsis"]`, `embedBootstrapper`, NSIS `currentUser`, nguồn phiên bản duy nhất từ `[workspace.package] version`), bộ icon Dark Audiophile Studio, script kiểm tra thẻ phát hành `tools/verify-release-tag.ps1`, job `bundle` trên CI và workflow phát hành tự động `.github/workflows/release.yml` (không dùng cache, ghim full commit SHA, `cargo-deny`, sinh `SHA256SUMS.txt`, tạo draft GitHub Release và khung job `sign` cho SignPath Foundation), kèm hướng dẫn triển khai chi tiết trong [`docs/deployment-guide.md`](./docs/deployment-guide.md).

## Cài đặt (Installation)

8bitMusic cung cấp hai định dạng bộ cài đặt cho Windows 10 (1803+) / Windows 11 x64 trong mục **Releases**:

1. **Bộ cài NSIS (`8bitMusic_<version>_x64-setup.exe` — Khuyên dùng cho người dùng cá nhân):**
   - Cài đặt theo phạm vi tài khoản hiện tại (`installMode = "currentUser"` vào `%LOCALAPPDATA%\Programs\8bitMusic`), **không yêu cầu quyền Administrator**.
   - Tích hợp sẵn trình nạp WebView2 (`embedBootstrapper`) và trình gỡ cài đặt sạch (`uninstall.exe` hoặc qua *Windows Settings → Apps → Installed apps*).
2. **Bộ cài MSI (`8bitMusic_<version>_x64_en-US.msi` — Dùng cho quản trị hệ thống / triển khai chuẩn Windows Installer):**
   - Đóng gói bằng WiX Toolset v3, hỗ trợ cài đặt/gỡ cài đặt chuẩn qua `msiexec` hoặc *Installed apps*.
   - Định dạng composite hỗ trợ ký số sâu (deep-signing) cả tệp `.msi` lẫn tệp thực thi `bitmusic-app.exe` bên trong.

> **Lưu ý về Windows SmartScreen (Bản phát hành đầu tiên chưa ký số):**
> Theo điều khoản của SignPath Foundation, dự án mã nguồn mở phải phát hành công khai bản dựng đầu tiên ở định dạng cần ký trước khi nộp hồ sơ xét duyệt chứng chỉ. Do đó, ở bản phát hành đầu tiên chưa ký số (`v0.1.0`), Windows SmartScreen có thể hiển thị cảnh báo *"Windows protected your PC"*. Bạn có thể kiểm tra mã băm SHA-256 của bộ cài đối chiếu với tệp `SHA256SUMS.txt` đính kèm trên trang Release, sau đó chọn **More info → Run anyway** để tiến hành cài đặt. Xem thêm [`docs/deployment-guide.md`](./docs/deployment-guide.md).

## Yêu cầu môi trường build

- **Hệ điều hành:** Windows 10 (1803+) / Windows 11 x64 (Linux hỗ trợ build và kiểm thử crate lõi `bitmusic-engine-core`).
- **Rust:** `stable` ≥ 1.90 (ghim `1.99.1` trong `rust-toolchain.toml`), kèm `clippy` và `rustfmt`.
- **Toolchain C/C++:** Visual Studio Build Tools (MSVC linker) và Windows SDK.
- **Node.js:** ≥ 22.x (kèm `npm`).
- **WebView2 Runtime:** Đã có sẵn trên Windows 10/11 hiện đại.

## Lệnh Build, Test và Phát triển

```powershell
# Đảm bảo cargo nằm trong PATH trên PowerShell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

# 1. Cài đặt phụ thuộc và build frontend (bắt buộc trước khi chạy clippy/build cho toàn workspace)
cd app
npm ci
npm run build
cd ..

# 2. Kiểm tra định dạng, lint và chạy unit/integration test
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# 3. Kiểm tra phụ thuộc (giấy phép, crate bị cấm, nguồn) và luật kiến trúc
cargo deny check
cargo test -p bitmusic-arch-guard --locked

# 4. Công cụ dò phần cứng WASAPI Exclusive & ASIO (bitmusic-hw-probe)
cargo run -p bitmusic-hw-probe -- list
cargo run -p bitmusic-hw-probe -- wasapi-formats --device "{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}"
cargo run -p bitmusic-hw-probe -- asio-info --driver "ONIX_XI1 ASIO"
cargo run -p bitmusic-hw-probe -- asio-dsd --driver "ONIX_XI1 ASIO"
cargo run -p bitmusic-hw-probe -- play --device "{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}" --file <path-to-safe-file.flac-or-dsf> --container 24 --hash

# 5. Chạy kiểm thử phần cứng WASAPI Exclusive & ASIO (yêu cầu gắn DAC, luôn chạy đơn luồng)
$env:BITMUSIC_HW_DEVICE='{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}'
cargo test -p bitmusic-output-wasapi --features hw-tests -- --test-threads=1
cargo test -p bitmusic-output-asio --features hw-tests -- --test-threads=1

# 6. Chạy ứng dụng ở chế độ phát triển
cd app
npm run tauri dev
```

## Bảng hỗ trợ DSD trên SHANLING ONIX Alpha XI1

| Cấp DSD | Tần số 1-bit | WASAPI Exclusive DoP (`3B/24`) | ASIO DoP (`4B/32`) | ASIO Native DSD (`sampleType = 33`) |
| --- | --- | --- | --- | --- |
| **DSD64** (`1×`) | `2,8224 MHz` | Hỗ trợ (`176,4 kHz` PCM) | Hỗ trợ (`176,4 kHz` PCM) | Hỗ trợ (`ASIOSTDSDInt8MSB1`) |
| **DSD128** (`2×`) | `5,6448 MHz` | Hỗ trợ (`352,8 kHz` PCM) | Hỗ trợ (`352,8 kHz` PCM) | Hỗ trợ (`ASIOSTDSDInt8MSB1`) |
| **DSD256** (`4×`) | `11,2896 MHz` | Hỗ trợ (`705,6 kHz` PCM) | Hỗ trợ (`705,6 kHz` PCM) | Hỗ trợ (`ASIOSTDSDInt8MSB1`) |
| **DSD512** (`8×`) | `22,5792 MHz` | Từ chối (`DsdRateRequiresNativeAsio`) | Từ chối (`DsdRateRequiresNativeAsio`) | Hỗ trợ (`ASIOSTDSDInt8MSB1`) |
| **DSD1024** (`16×`) | `45,1584 MHz` | Từ chối (`DsdRateRequiresNativeAsio`) | Từ chối (`DsdRateRequiresNativeAsio`) | Từ chối (`FormatNotSupported`) |

> **Lưu ý DoP Opt-in & Ranh giới Kiểm chứng:**
> - Khung DoP (`0x05`/`0xFA`) chỉ được phát khi thiết bị đã bật cờ `dop_enabled_for_device` (bật sẵn cho SHANLING ONIX Alpha XI1).
> - Trên `ONIX_XI1 ASIO`, do `kAsioGetIoFormat` trả `ASE_NotPresent`, engine bắt buộc xác nhận `getChannelInfo().sample_type == 33` (`ASIOSTDSDInt8MSB1`) **sau** `createBuffers` trước khi xuất byte DSD gốc.
> - Kiểm chứng phần mềm (`HashTap`) xác nhận toàn vẹn bit-perfect (`md5_native` và `md5_device_raw`) tới sát ranh giới bộ đệm bộ nhớ của driver WASAPI/ASIO.

## Ghi chú an toàn khi chạy kiểm thử phần cứng (`hw-tests`)

> **CẢNH BÁO AN TOÀN THÍNH GIÁC:**
> Chạy `hw-tests` hoặc `bitmusic-hw-probe play` cần kết nối DAC phần cứng (ví dụ: SHANLING ONIX Alpha XI1) và **bắt buộc hạ volume DAC xuống mức an toàn (≤ 28)** hoặc rút tai nghe trước khi chạy.
> - Mọi tín hiệu kiểm thử phần cứng đều được sinh qua `hw_safe_signal()` với mức đỉnh ≤ -40 dBFS (có `assert!` ngay lúc sinh).
> - Lệnh `bitmusic-hw-probe play` giải mã và đo đỉnh mẫu thực tế trên toàn bộ tệp trước khi mở thiết bị, tự động từ chối mọi tệp có đỉnh > -40 dBFS trừ khi truyền cờ `--allow-loud`.
> - Thiết bị WASAPI Exclusive và ASIO không cho phép mở song song; luôn chạy `hw-tests` tuần tự với `-- --test-threads=1`.

## Chính sách Ký số (Code Signing Policy)

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

- **Vai trò & Phân quyền (Project Roles):**
  - **Authors:** Các thành viên đóng góp mã nguồn thông qua Pull Request trên repository [`Jura69/8bitMusic`](https://github.com/Jura69/8bitMusic).
  - **Reviewers:** Bảo trì viên dự án rà soát mã nguồn, kiểm tra kết quả CI (`cargo-deny`, `clippy`, `test`, `bundle`) và tính toàn vẹn chuỗi cung ứng trước khi hợp nhất vào nhánh `main`.
  - **Approvers:** Chủ sở hữu dự án (`@Jura69`) chịu trách nhiệm phát hành thẻ `v*` được bảo vệ và phê duyệt thủ công từng yêu cầu ký số trên môi trường `release` / SignPath.
- **Chuỗi cung ứng kiểm chứng được (Verifiable Build Pipeline):**
  - Mọi bộ cài phát hành đều được biên dịch tự động từ mã nguồn công khai trên GitHub-hosted runner thông qua workflow [`.github/workflows/release.yml`](.github/workflows/release.yml) không sử dụng cache, dùng cờ `--locked`, ghim đầy đủ commit SHA cho toàn bộ GitHub Actions và kiểm tra giấy phép/lỗ hổng qua `cargo-deny`.

## Chính sách Quyền riêng tư (Privacy Statement)

**8bitMusic** hoạt động **100% cục bộ (offline-first)** trên máy tính của người dùng:

- Chương trình **không** thu thập dữ liệu cá nhân, **không** gửi telemetry hay báo cáo lỗi tự động, **không** nhúng mã phân tích (analytics), và **không** thực hiện bất kỳ kết nối mạng nào.
- Chính sách bảo mật nội dung (`CSP: default-src 'self'`) của giao diện Tauri khóa hoàn toàn việc tải phông chữ, hình ảnh hoặc tập lệnh từ Internet.
- Mọi dữ liệu thư viện nhạc (cơ sở dữ liệu SQLite cục bộ) và danh sách phát (`.m3u8`) chỉ được lưu trữ trên ổ đĩa của người dùng và hoàn toàn do người dùng kiểm soát.

## Giấy phép

Dự án được phát hành theo giấy phép [GNU General Public License v3.0 or later (GPL-3.0-or-later)](./LICENSE). Xem thêm [THIRD-PARTY.md](./THIRD-PARTY.md) cho thông tin ghi công các thư viện bên thứ ba.
