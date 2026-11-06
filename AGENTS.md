# AGENTS.md — Ngữ cảnh và Bất biến cho Worker AGY (8bitMusic)

Tài liệu này là nguồn ngữ cảnh bắt buộc phải đọc đầu tiên cho mọi worker AGY làm việc trong repository `8bitMusic`.

## 1. Thiết lập Shell & Lệnh Build / Test / Lint

Đầu **mỗi** phiên PowerShell, bắt buộc nạp PATH cho Cargo:

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
```

Các lệnh kiểm tra chuẩn (phải chạy `npm run build` trong `app/` trước khi chạy `clippy`/`build` toàn workspace vì `tauri::generate_context!` cần `app/dist`):

```powershell
# Build frontend
cd app && npm.cmd ci && npm.cmd run build && cd ..

# Format, Lint, Test (gồm luật kiến trúc arch-guard), phụ thuộc
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test -p bitmusic-arch-guard --locked   # chạy riêng luật kiến trúc (local = CI Windows + Linux)
cargo deny check                              # licenses + bans (asio-sys, cpal) + sources

# Test phần cứng (chỉ chạy khi task có nhãn [HW], luôn đơn luồng)
cargo test --workspace --features hw-tests -- --test-threads=1

# Gate phạm vi worker (PM chạy, luôn lấy script từ base ref, không lấy từ cây đang kiểm)
git show "${Base}:tools/check-worker-scope.ps1" > $env:TEMP\scope.ps1
pwsh -File $env:TEMP\scope.ps1 -Phase <phase.md> -Base <ref> -Baseline <untracked-snapshot.txt>
```

Luật máy đọc (zone, rank, token, hàm RT, ngoại lệ) nằm ở `crates/arch-guard/architecture.toml`; mỗi vi phạm in `[arch-guard:<rule>] <file>:<line>: … Sửa: … Luật: …`.

## 2. Bất biến xuyên suốt (Non-Negotiable Constraints)

- **Giấy phép & Thương hiệu:** Toàn bộ workspace dùng `GPL-3.0-or-later`. Mọi file `.rs` phải mở đầu bằng `// SPDX-License-Identifier: GPL-3.0-or-later`. Tên sản phẩm (`8bitMusic`) tuyệt đối **không** chứa chữ `"ASIO"` (điều khoản thương hiệu Steinberg).
- **Chế độ độc quyền (Exclusive) & Shared tường minh:** Không viết code kernel; không bao giờ âm thầm fallback sang WASAPI shared mode. Cấm `AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM`/`AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY` trong **exclusive**. Chỉ backend `WasapiShared`, khi user chủ động chọn cho thiết bị đó, mới bật hai cờ này; đường shared nằm ngoài bit-perfect path, mọi chuyển đổi do Windows audio engine thực hiện, engine không tạo f32. Đổi backend/chế độ chỉ xảy ra sau hành động của user, được lưu theo thiết bị và luôn hiển thị trên huy hiệu. DSD/DoP không bao giờ đi tới shared hoặc driver ASIO wrapper.
- **Đường dữ liệu Bit-Perfect:** Nguồn lossless (PCM/FLAC/ALAC/WAV/AIFF/DSD) **không bao giờ** đi qua biến đổi số thực (`f32`/`f64`). Ngoại lệ duy nhất là nguồn vốn đã là float hoặc lossy (MP3/AAC/WAV float): lượng tử hóa sang số nguyên (`i32` ưu tiên, rơi về `i24`) và huy hiệu **không bao giờ** báo bit-perfect.
- **Quy tắc luồng thời gian thực (RT):** Luồng callback/render RT không cấp phát bộ nhớ (`Vec`, `Box`, `String`, `format!`), không khóa (`Mutex`, `RwLock`), không gọi I/O hay IPC, không `unwrap`/`expect`/`panic`. Giao tiếp với luồng điều khiển chỉ đi qua `rtrb` (SPSC wait-free) và các biến nguyên tử trong `OutputShared`.
- **Ranh giới đa nền tảng:** `bitmusic-engine-core` hoàn toàn độc lập nền tảng, không chứa bất kỳ kiểu hay phụ thuộc riêng nào của Windows (được bảo vệ bởi job CI `core-portability` trên Ubuntu).
- **FFI & Unsafe:** Không dùng crate `asio-sys`; tự viết FFI tối thiểu qua vtable COM `IASIO`. Mọi khối `unsafe` bắt buộc có chú thích `// SAFETY:` giải thích điều kiện bất biến; bật `unsafe_op_in_unsafe_fn = "deny"`.
- **Volume Windows (endpoint) không được can thiệp:** Volume Windows của thiết bị giảm tín hiệu *sau* app, kể cả trên ASIO/Exclusive (driver hoặc tầng USB của DAC áp dụng). Tín hiệu chỉ được coi là nguyên vẹn khi endpoint ở unity (master + mọi kênh 100%, không mute); ngược lại bài đó mang lý do `ENDPOINT_VOLUME_ALTERED` (dính cả bài), không đọc được thì `ENDPOINT_VOLUME_UNVERIFIED`. App chỉ nâng endpoint lên 100% khi thiết bị đã được user xác nhận khóa (hoặc endpoint vốn đã 100%); không bao giờ tự nâng khi chưa xác nhận. Không làm volume phần mềm.
- **DoP Opt-in:** Chỉ gửi khung DoP tới thiết bị đã được bật cờ opt-in DoP theo thiết bị (`dop_enabled_for_device`).
- **Không comment trong mã nguồn:** Không viết comment (kể cả `///`, `//!`, `/* */`, `#[doc]`, `<!-- -->`, `/* */` trong CSS/`<style>`) trong `.rs`, `app/src/**/*.{ts,js,svelte,css}`. Ngoại lệ duy nhất: SPDX ở dòng 1, khối `// SAFETY:` ngay trên câu lệnh chứa `unsafe`, khối `/// # Safety` ngay trên `pub unsafe fn` không thu hẹp được. Lý do/bối cảnh ghi vào `plans/journals/` hoặc phase của plan. TOML/YAML/PS1/JSON/Markdown và file cấu hình ở gốc `app/` nằm ngoài phạm vi. Chi tiết: `docs/code-standards.md` §1.1.

## 3. Đặc tính phần cứng mục tiêu (SHANLING ONIX Alpha XI1)

- **Định danh thiết bị:**
  - WASAPI Endpoint ID: `{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}`
  - ASIO Driver Name: `"ONIX_XI1 ASIO"` (phiên bản driver đã kiểm: `6.0.1.4031`; nếu đổi bản driver phải chạy lại các script trong `tools/probes/`).
- **Quirk WASAPI Exclusive:** XI1 từ chối 24-in-32 (`container=32, valid=24`); nguồn 24-bit trên XI1 đóng gói 3 byte (`3B/24`) hoặc 32-in-32 đệm 0 ở byte thấp (`4B/32`, `valid=32`). App vẫn thử `(4,24)` (căn trái, byte thấp = 0) ở **cuối** danh sách candidate, chỉ cho nguồn ≤ 24-bit và DoP, để dùng với thiết bị khác chỉ nhận 24-in-32; nguồn 25–32 bit không bao giờ dùng `(4,24)`. XI1 vẫn chọn `(3,24)` (hồi quy bắt buộc).
- **Quirk ASIO & Native DSD:**
  - Hỗ trợ PCM 44.1–768 kHz (`ASIOSTInt32LSB = 18`) và Native DSD64–DSD512 với kiểu mẫu `33` (`ASIOSTDSDInt8MSB1`); DSD1024 bị từ chối.
  - `IASIO::future`: `kAsioCanDoIoFormat = 0x23112004` trả `ASE_SUCCESS` (`0x3f4847a0`), nhưng `kAsioGetIoFormat = 0x23111983` trả `ASE_NotPresent`.
  - Quy trình chuyển DSD bắt buộc: gọi `CanDo` (`0x23112004`) → gọi `Set` (`kAsioSetIoFormat = 0x23111961`) **trước** `createBuffers` → bắt buộc kiểm tra `sampleType == 33` từ `getChannelInfo` **sau** `createBuffers` trước khi phát byte DSD.
- **Quirk Volume phần cứng:** Driver CTUAC2 (Comtrue) báo dải endpoint sai tỉ lệ ×256: `-0,248…0 dB`, bước `0,00195 dB` thực chất là `-63,5…0 dB`, bước `0,5 dB` (đơn vị 1/256 dB của UAC2). Volume Windows **giảm tín hiệu thật** trước volume panel của DAC (số trên màn hình XI1 không đổi), kể cả khi phát ASIO. App khóa endpoint XI1 ở **100% (0 dB)** và không mở thanh volume trong app; âm lượng chỉ chỉnh trên DAC (chế độ volume của DAC, không phải chế độ nút điều khiển volume máy tính). PC không điều khiển được volume panel của XI1 (HID chỉ có input, driver không có API công khai) — xem `plans/reports/researcher-261106-1422-xi1-panel-volume-control.md`.

## 4. An toàn thính giác (Hearing Safety)

- User cố định mức âm lượng trên DAC ở **15**, đo ở **volume Windows 100%** (2026-11-06; mốc cũ "28" đo ở Windows 50% ≈ -31,6 dB, không còn hiệu lực); worker được phép chạy tự động các bài test phần cứng mà không chặn hỏi mỗi phase.
  - Mọi test `[HW]` mở đầu bằng preflight `assert_xi1_endpoint_unity_for_hw()`: volume Windows XI1 phải đang 100% và không mute, sai thì test dừng. Worker **không** tự đổi volume Windows để qua preflight; báo user.
- **Lớp bảo vệ tự động bắt buộc:**
  - Mọi fixture phát ra phần cứng thật phải được tạo từ `hw_safe_signal()` với biên độ đỉnh **≤ -40 dBFS** (có `assert!` ngay lúc sinh).
  - Lệnh `hw-probe play` phải từ chối mọi tệp có đỉnh > -40 dBFS trừ khi có cờ xác nhận trực tiếp từ người dùng.
  - Chỉ **một** tiến trình/worker được mở XI1 tại một thời điểm; luôn truyền `--test-threads=1` khi chạy `hw-tests`.

## 5. Quy tắc điều phối Worker Orca

- **Git:** Worker **không** chạy `git commit` hay `git push` trên nhánh `main` (PM sẽ audit rồi mới commit/push). Ngoại lệ duy nhất: task chạy trên worktree con riêng (như Phase 8) được commit trên nhánh của worktree đó.
- **Phạm vi file (Ownership):** Chỉ tạo/sửa các file liệt kê trong block `` ```inventory `` của phase hiện tại (mỗi dòng một đường đầy đủ từ root, glob `*`/`**`). PM chạy gate `tools/check-worker-scope.ps1` (bản lấy từ base ref) trước mỗi commit; đỏ khi chạm protected path (`tools/policy/protected-paths.txt`), file ngoài inventory, xóa/rename guard.
- **Protected path & trailer:** Commit chạm protected path phải có trailer `Policy-Change: tighten: <lý do>` hoặc `Policy-Change: loosen: <lý do>; approved-by: user YYYY-MM-DD` (CI job `policy`). Chỉ PM thêm trailer; worker không bao giờ thêm. Nới luật luôn cần user duyệt. Cần chạm file ngoài phạm vi hoặc cần thay đổi chữ ký hợp đồng đã chốt ở Phase 2 (`AudioOutput`, `OutputShared`, `TapReport`/`SessionReport`, máy trạng thái RT) thì phải hỏi PM qua `orca orchestration ask` và chờ `reply` chấp thuận.
- **Tổ chức mã nguồn & Báo cáo:** Mỗi file `.rs` không vượt quá 200 dòng (nếu lớn hơn phải tách module) và thuộc đúng một zone (thư mục zone quyết định luật áp lên file). Ghi báo cáo thực thi/kiểm chứng đầy đủ bằng chứng (lệnh + tóm tắt output thật) vào `plans/reports/`.

## 6. Luật ↔ Enforcer ↔ Lệnh

"Cứng" = vi phạm làm đỏ lệnh ở cột thứ ba (local và CI giống nhau). "Mềm — PM audit" = chưa có enforcer tất định.

| Luật | Enforcer | Lệnh | Mức |
|---|---|---|---|
| §2 SPDX dòng 1, GPL-3.0-or-later | arch-guard `spdx_header`; cargo-deny licenses | `cargo test -p bitmusic-arch-guard`; `cargo deny check` | Cứng |
| §2 Tên sản phẩm không chứa "ASIO" | arch-guard `product_name`; CI bundle kiểm `ProductName` | `cargo test -p bitmusic-arch-guard` | Cứng |
| §2 Không shared mode ngầm; `AUTOCONVERTPCM`/`SRC_DEFAULT_QUALITY` chỉ trong backend shared tường minh | arch-guard `shared_mode_confined` (token chỉ trong 2 file `output-wasapi/src/shared/`) | `cargo test -p bitmusic-arch-guard` | Cứng (token); hành vi "không fallback âm thầm": mềm — PM audit |
| §2 Lossless không qua `f32`/`f64` | clippy `float_arithmetic` ở `codec/ decode/ session/ rt/`; arch-guard `lossless_no_float` (token, literal, alias; chỉ `decode/symphonia_buffer_pack.rs` gọi `lossy/`); test hash `bit_perfect_matrix`, `odd_bit_depth_matrix` | `cargo clippy …`; `cargo test --workspace` | Cứng |
| §2 Nguồn float/lossy lượng tử sang nguyên, huy hiệu không báo bit-perfect | test `lossy_and_float_paths`, `bit_perfect_status_paths` | `cargo test --workspace` | Cứng |
| §2 RT: không cấp phát, khóa, I/O, `unwrap`/`expect`/`panic`, index | khối `cfg_attr(not(test), deny(...))` ở mỗi `rt/mod.rs` + disallowed_* trong `clippy.toml`; `[[rt_function]]` ngoài `rt/`; arch-guard `zone_lint_attributes`, `rt_functions_marked`; allocator đếm `rt_no_alloc*.rs` | `cargo clippy …`; `cargo test --workspace` | Cứng |
| §2 RT: tràn số không panic | `overflow-checks = true` ở release (tràn vẫn panic) | — | Mềm — PM audit |
| §2 Giao tiếp RT chỉ qua `rtrb` + atomics | disallowed-types `Mutex`, `RwLock`, `Condvar`, `mpsc::*` trong `rt/` | `cargo clippy …` | Cứng |
| §2 `engine-core` không phụ thuộc Windows | arch-guard `crate_layering` (dep ⊆ `md-5`, `rtrb`, `symphonia`, mọi target); CI `core-portability` (Linux) | `cargo test -p bitmusic-arch-guard`; CI | Cứng |
| §2 Không `asio-sys` (và `cpal`) | cargo-deny `[bans]` | `cargo deny check` | Cứng |
| §2 Mọi `unsafe` có `// SAFETY:`; `unsafe_op_in_unsafe_fn` | clippy `undocumented_unsafe_blocks`; lint rustc của workspace; arch-guard `forbid_unsafe` (crate không phải adapter có `#![forbid(unsafe_code)]`) | `cargo clippy …`; `cargo test -p bitmusic-arch-guard` | Cứng |
| §2 DoP chỉ gửi tới thiết bị opt-in | — | — | Mềm — PM audit |
| §2 DSD không tới shared / ASIO wrapper | `negotiate` → `DsdRequiresExclusive` (test `negotiate_tests`); lớp hai `WasapiSharedOutput`/`AsioOutput` `supports`/`open` (test `shared_and_hotplug_mock`, `asio_compat_cases`) | `cargo test --workspace` | Cứng |
| §2 Backend hiệu lực chỉ từ `resolve_effective_output`; không tự đổi chế độ | — | — | Mềm — PM audit (grep) |
| §3 DSD chỉ phát sau khi `sampleType == 33` | test fake driver; `[HW]` `hw_asio_native_dsd64_to_dsd512_*` | `cargo test -p bitmusic-output-asio --features hw-tests -- --test-threads=1` | Mềm — PM audit (chỉ cứng khi chạy `[HW]`) |
| §2 Volume Windows không can thiệp: lý do `ENDPOINT_VOLUME_*` dính cả bài; không nâng khi chưa xác nhận | test `endpoint_volume_integrity_paths`, `tests_endpoint_volume_guard*` | `cargo test --workspace` | Cứng (logic); trên phần cứng: Mềm — PM audit (chỉ cứng khi chạy `[HW]` `hw_endpoint_volume_integrity`) |
| §4 Test `[HW]` chỉ chạy khi volume Windows XI1 ở 100% | preflight `assert_xi1_endpoint_unity_for_hw` (`output-wasapi`; bản riêng ở `output-asio/tests/common`) | lệnh `[HW]` | Cứng khi chạy `[HW]` |
| §3 Volume XI1 khóa 100% (0 dB) | `[HW]` `xi1_rejects_24_in_32_and_float32_and_locks_narrow_hw_volume` | `cargo test -p bitmusic-output-wasapi --features hw-tests -- --test-threads=1` | Mềm — PM audit (chỉ cứng khi chạy `[HW]`) |
| §4 Fixture phát ra phần cứng ≤ -40 dBFS | assert trong `hw_safe_signal`/`hw_safe_dsd_stream`; arch-guard `hearing_threshold_pinned` (đo độc lập) và `hearing_safety` (allowlist import mặc định cấm, gồm module gate bằng cfg `hw-tests`) | `cargo test --workspace` | Cứng |
| §4 `hw-probe play` từ chối tệp > -40 dBFS | `crates/hw-probe/src/loudness_guard.rs` + test | `cargo test --workspace` | Cứng |
| §4 Một tiến trình mở XI1 | `--test-threads=1` trong lệnh `[HW]` | lệnh `[HW]` | Mềm — PM audit (ngoài lệnh test) |
| §5 Phạm vi file theo inventory, không chạm protected | `tools/check-worker-scope.ps1` (bản từ base); CI `policy` (trailer cho protected) | gate PM; CI | Cứng |
| §5 Trailer `Policy-Change` trung thực | CI chỉ kiểm có trailer đúng dạng | — | Mềm — PM audit |
| §5 Worker không commit/push `main`; chặn force-push | ruleset GitHub chờ repo public | — | Mềm — PM audit |
| §5 `.rs` ≤ 200 dòng, thuộc đúng một zone, không đi ngược rank | arch-guard `file_length`, `zone_membership`, `module_layering` (cấm `super::super`, cấm đường qua facade cũ), `crate_layering`, `no_path_or_include` | `cargo test -p bitmusic-arch-guard` | Cứng |
| Ranh giới app / library / frontend | arch-guard `app_output_import_confined` (chỉ `bridge/`), `ddl_confined` (chỉ `store/`), `decode_catch_unwind`, `tauri_command_registration` (5 nơi); ESLint `no-restricted-imports`/`no-restricted-syntax` (api → stores → components), kiểm lại bằng `lint_config_intact` | `cargo test -p bitmusic-arch-guard`; `npm run lint` | Cứng |
| §2 Không comment trong mã nguồn (ngoại lệ SPDX dòng 1, `// SAFETY:`, `/// # Safety` trên `pub unsafe fn`) | arch-guard `no_comments` (`.rs`, `.css`, `<style>` của `.svelte`); ESLint `local/no-comments` (JS/TS, `<!-- -->`), ghim bởi `lint_config_intact` | `cargo test -p bitmusic-arch-guard`; `npm run lint` | Cứng |
| Không nới lint lặng lẽ | clippy `allow_attributes`, `allow_attributes_without_reason`, `unfulfilled_lint_expectations`; arch-guard `no_allow_attributes`, `lint_config_intact`, `exception_still_needed` | `cargo clippy …`; `cargo test -p bitmusic-arch-guard` | Cứng |
