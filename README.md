# 8bitMusic

Trình phát nhạc mã nguồn mở (**GPL-3.0-or-later**) chứng minh được tính **bit-perfect** bằng kiểm chứng băm (MD5), không chỉ tuyên bố.

## Mục đích & Kiến trúc

- **Bit-perfect có kiểm chứng:** Engine Rust giữ nguyên định dạng mẫu gốc từ bộ giải mã tới buffer driver mà không đi qua đường số thực (float) đối với nguồn lossless, kèm bộ đo băm (`HashTap`) đối chiếu trực tiếp với MD5 `STREAMINFO` của FLAC và đáp án PRNG độc lập.
- **Đầu ra phần cứng chuyên biệt (Windows):**
  - **WASAPI Exclusive** (event-driven, không âm thầm fallback sang shared mode, không bật cờ `AUTOCONVERTPCM`/`SRC_DEFAULT_QUALITY`).
  - **ASIO** (giao tiếp trực tiếp qua vtable COM `IASIO` tự viết, hỗ trợ PCM, DoP và DSD gốc qua `ASIOFuture`).
- **Giao diện & Thư viện:** Tauri 2 + Svelte 5 + SQLite FTS5, danh sách ảo hóa hỗ trợ ≥ 10.000 bài và playlist M3U8.

## Trạng thái dự án

- **Phase 1 (Workspace, toolchain và CI):** Khởi tạo Cargo workspace, khung Tauri 2 + Svelte 5, kiểm tra giấy phép (`cargo-deny`) và CI đa nền tảng.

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

# 3. Kiểm tra giấy phép phụ thuộc
cargo deny check licenses

# 4. Chạy ứng dụng ở chế độ phát triển
cd app
npm run tauri dev
```

## Ghi chú an toàn khi chạy kiểm thử phần cứng (`hw-tests`)

> **CẢNH BÁO AN TOÀN THÍNH GIÁC:**
> Chạy `hw-tests` cần kết nối DAC phần cứng (ví dụ: SHANLING ONIX Alpha XI1) và **bắt buộc hạ volume DAC xuống mức an toàn (≤ 28)** hoặc rút tai nghe trước khi chạy.
> - Mọi tín hiệu kiểm thử phần cứng đều được sinh qua `hw_safe_signal()` với mức đỉnh ≤ -40 dBFS.
> - Thiết bị WASAPI Exclusive và ASIO không cho phép mở song song; luôn chạy `hw-tests` tuần tự với `-- --test-threads=1`.

## Giấy phép

Dự án được phát hành theo giấy phép [GNU General Public License v3.0 or later (GPL-3.0-or-later)](./LICENSE). Xem thêm [THIRD-PARTY.md](./THIRD-PARTY.md) cho thông tin ghi công các thư viện bên thứ ba.
