# 8bitMusic — Hướng dẫn Đóng gói, Kiểm chứng & Phát hành (Deployment Guide)

Tài liệu này mô tả quy trình đóng gói bộ cài Windows (**MSI** và **NSIS**), kiểm chứng cài đặt/gỡ cài đặt sạch, xác thực metadata nhị phân PE, phát hành tự động theo thẻ `v*`, và lộ trình tích hợp ký số **SignPath Foundation**.

## 1. Cấu hình Đóng gói & Bất biến Phiên bản

- **Tệp cấu hình:** `app/src-tauri/tauri.conf.json`.
- **Nguồn phiên bản duy nhất (Single Source of Truth):** Trường `"version"` **không** được khai báo trong `tauri.conf.json`. Tauri CLI tự đọc phiên bản từ `[workspace.package] version` trong `Cargo.toml` gốc (`0.1.0`). Script `tools/verify-release-tag.ps1` tự động chặn CI/Release nếu thẻ Git `vX.Y.Z` lệch với `Cargo.toml` hoặc nếu `tauri.conf.json` xuất hiện trường `"version"`.
- **Định dạng bộ cài (`bundle.targets = ["msi", "nsis"]`):**
  - **NSIS (`8bitMusic_<version>_x64-setup.exe`):** Chế độ `installMode = "currentUser"`, cài vào `%LOCALAPPDATA%\Programs\8bitMusic`, không yêu cầu quyền Administrator, đi kèm `uninstall.exe`.
  - **MSI (`8bitMusic_<version>_x64_en-US.msi`):** Đóng gói bằng WiX Toolset v3 (`3.14.1`), định dạng composite hỗ trợ ký số sâu (deep-signing) cả gói `.msi` lẫn `bitmusic-app.exe` bên trong.
  - **WebView2 Runtime:** Cấu hình `webviewInstallMode = { "type": "embedBootstrapper" }` (~1,8 MB) đảm bảo tự cài đặt WebView2 kể cả khi máy đích gặp sự cố tải bootstrapper rời.
- **Liên kết Định dạng Tệp (`bundle.fileAssociations`, v0.2 Phase 8):**
  - Khai báo `name = "8bitMusic.Audio"`, `description = "8bitMusic audio file"`, `role = "Viewer"`, và mảng `ext` đồng bộ tuyệt đối với `bitmusic_library::SUPPORTED_EXTENSIONS` (`flac`, `m4a`, `alac`, `wav`, `aif`, `aiff`, `mp3`, `aac`, `ogg`, `oga`, `caf`, `dsf`, `dff`; được kiểm tra tự động trong `tests_windows_integration.rs`).
  - **Cơ chế đăng ký NSIS & Windows `UserChoice`:** Bộ cài NSIS (`installMode = "currentUser"`) ghi ProgID và liên kết đuôi tệp vào `HKCU\Software\Classes\.<ext>`. Trên Windows 10/11, các đuôi chuyên dụng chưa có ứng dụng mặc định tranh chấp (`.dsf`, `.dff`, `.caf`, `.oga`) sẽ tự động nhận **8bitMusic** khi nhấp đúp trong File Explorer; với các đuôi phổ biến đã có khóa bảo vệ `UserChoice` của người dùng (`.flac`, `.mp3`, `.wav`, `.m4a`, `.ogg`, ...), Windows giữ nguyên ứng dụng mặc định hiện tại của người dùng và thêm **8bitMusic** vào menu chuột phải **Open with** (*Mở bằng*) cho tới khi người dùng chủ động chọn *Always use this app* hoặc đặt trong *Settings → Apps → Default apps*.
- **Thương hiệu & Giấy phép:** `productName = "8bitMusic"` (tuyệt đối không chứa chuỗi `"ASIO"` theo điều khoản Steinberg), bản quyền `GPL-3.0-or-later`.

## 2. Đóng gói Bộ cài Cục bộ (Local Packaging)

```powershell
# 1. Nạp Cargo vào PATH và kiểm tra hợp đồng phiên bản
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
powershell -ExecutionPolicy Bypass -File tools/verify-release-tag.ps1 -Tag "v0.1.0"

# 2. Cài đặt phụ thuộc frontend và đóng gói MSI + NSIS với Cargo.lock cố định
cd app
npm.cmd ci
npx.cmd tauri build --bundles msi,nsis -- --locked
cd ..
```

Đầu ra sau khi hoàn tất nằm tại:
- Binary thực thi: `target\release\bitmusic-app.exe`
- Bộ cài MSI: `target\release\bundle\msi\8bitMusic_0.1.0_x64_en-US.msi`
- Bộ cài NSIS: `target\release\bundle\nsis\8bitMusic_0.1.0_x64-setup.exe`

## 3. Quy trình Kiểm tra Metadata PE, Cài đặt Sạch & Windows Sandbox

### 3.1. Kiểm tra PE VersionInfo và Mã băm SHA-256
```powershell
(Get-Item "target\release\bitmusic-app.exe").VersionInfo |
  Format-List ProductName, ProductVersion, FileDescription, FileVersion, CompanyName, LegalCopyright
```
- Yêu cầu bắt buộc: `ProductName` phải đúng bằng `"8bitMusic"`, `ProductVersion` khớp `"0.1.0"`, `CompanyName` là `"8bitMusic Contributors"`.

### 3.2. Kiểm tra Cài đặt / Gỡ cài đặt Tĩnh (NSIS Silent & MSI Admin Extract)
```powershell
# Cài đặt tĩnh NSIS vào thư mục cô lập, chạy thử binary rồi gỡ sạch
$dir = Join-Path $env:TEMP "8bitMusic-NSIS-Verify"
Start-Process "target\release\bundle\nsis\8bitMusic_0.1.0_x64-setup.exe" -ArgumentList "/S", "/D=$dir" -Wait
Start-Process (Join-Path $dir "uninstall.exe") -ArgumentList "/S" -Wait

# Giải nén kiểm tra gói MSI bằng msiexec /a
$msiDir = Join-Path $env:TEMP "8bitMusic-MSI-Verify"
Start-Process "msiexec.exe" -ArgumentList "/a", "`"$PWD\target\release\bundle\msi\8bitMusic_0.1.0_x64_en-US.msi`"", "/qn", "TARGETDIR=`"$msiDir`"" -Wait
```

### 3.3. Quy trình Kiểm thử trên Windows Sandbox (Win11 Pro)
Khi tính năng `Containers-DisposableClientVM` (`WindowsSandbox.exe`) được bật trên máy Windows 11 Pro (`Enable-WindowsOptionalFeature -Online -FeatureName "Containers-DisposableClientVM" -All`):
1. Ánh xạ thư mục chứa bộ cài `.msi` / `-setup.exe` và một thư mục nhạc mẫu vào Sandbox ở chế độ chỉ đọc (`ReadOnly`).
2. Cài đặt gói MSI (hoặc NSIS), mở **8bitMusic**, quét thư mục nhạc mẫu → xác nhận danh sách bài hát và `MeasuredSpec` hiển thị đúng.
3. Nhấn phát nhạc trong Sandbox (môi trường ảo không chuyển tiếp USB DAC Exclusive) → xác nhận ứng dụng báo lỗi rõ ràng không có thiết bị phát độc quyền mà không âm thầm rơi về WASAPI Shared mode.
4. Gỡ cài đặt qua *Windows Settings → Apps → Installed apps* → xác nhận thư mục chương trình được dọn sạch hoàn toàn.

## 4. Kết quả Kiểm chứng Thực tế (Phase 10a Baseline — `v0.1.0`)

| Hạng mục kiểm chứng | Kết quả đo thực tế trên máy phát triển (Windows 11 Pro x64) |
|---|---|
| **`bitmusic-app.exe` (Release)** | `16.275.456 bytes` (`15,52 MiB`) — SHA-256: `b0e9d282bc108b73d6beaf4cfbe28abdbdb93a81e6ac04836bfaa4f252c310fd` |
| **Bộ cài MSI (`en-US.msi`)** | `7.602.176 bytes` (`7,25 MiB`) — SHA-256: `b340f819a1a8c06d46daab240f7b399218b1d3f18076fdc373aa52d97aef5186` |
| **Bộ cài NSIS (`-setup.exe`)** | `5.710.283 bytes` (`5,45 MiB`) — SHA-256: `1f5d1265834d8f9903a8d051f891d40f05013b422697ca33c1d21a5f179ceb34` |
| **PE `VersionInfo`** | `ProductName = "8bitMusic"`, `ProductVersion = "0.1.0"`, `CompanyName = "8bitMusic Contributors"`, không chứa `"ASIO"` |
| **Kiểm tra lệch Tag (`verify-release-tag.ps1`)** | `-Tag "v0.1.0"` & `-Tag "v0.1.0-rc.1"` → Exit `0`; `-Tag "v0.1.1"` & `-Tag "0.1.0"` → Báo lỗi rõ và Exit `1` |
| **Cài đặt & Gỡ cài đặt NSIS (`/S`)** | Exit `0`, sinh `bitmusic-app.exe` + `uninstall.exe`; khởi chạy thử thành công (`PID 31152`); `uninstall.exe /S` xóa sạch 100% file và thư mục cài đặt |
| **Giải nén gói MSI (`msiexec /a /qn`)** | Exit `0`, trích xuất `PFiles\8bitMusic\bitmusic-app.exe` (`16.275.456 bytes`, `ProductName = "8bitMusic"`, `ProductVersion = "0.1.0"`) |
| **Windows Sandbox (`WindowsSandbox.exe`)** | Máy hiện tại chạy Windows 11 Pro nhưng chưa bật optional feature `WindowsSandbox.exe` (`False`); đã xác minh đầy đủ qua cài đặt/gỡ cài đặt cô lập và giải nén hành chính MSI |
| **Phát nhạc Release trên SHANLING ONIX Alpha XI1** | `cargo test -p bitmusic-app --release --features hw-tests -- --test-threads=1` **PASS** (4/4 test): phát gapless 2 bài FLAC 24/96 qua WASAPI Exclusive với huy hiệu xanh `"Bit-perfect"` (`reopen_count = 0`; ghi chú 2026-11-06: `RANGE_TOO_SMALL` chỉ phản ánh dải endpoint bị driver báo sai ×256, không chứng minh volume Windows ở 100% — từ v0.2.0 bit-perfect còn đòi endpoint unity, có preflight `[HW]`), phát Native DSD128 qua `"ONIX_XI1 ASIO"`, CPU 60s chỉ **`0,107%`** (< ngưỡng `2,0%`) |

## 5. Cài bản ứng viên v0.2 trên máy đang dùng v0.1

Trước khi cài bản ứng viên (`v0.2.0`) lên máy đang sử dụng `v0.1.0`, thực hiện đầy đủ các bước bảo vệ dữ liệu và kiểm tra môi trường dưới đây:

### 5.1. Sao lưu nguyên thư mục dữ liệu ứng dụng (`%LOCALAPPDATA%\io.github.jura69.bitmusic`)
Đóng hoàn toàn **8bitMusic** (kiểm tra không còn tiến trình `bitmusic-app`), sau đó sao lưu nguyên thư mục dữ liệu ứng dụng (bao gồm `library.sqlite3`, `library.sqlite3-wal`, `library.sqlite3-shm`, `settings.json`, và thư mục `covers\`) sang vị trí an toàn:

```powershell
# Đảm bảo ứng dụng đã đóng trước khi sao lưu
if (Get-Process -Name "bitmusic-app" -ErrorAction SilentlyContinue) {
    throw "Hay dong 8bitMusic truoc khi sao luu du lieu."
}

$srcDir = Join-Path $env:LOCALAPPDATA "io.github.jura69.bitmusic"
$stamp  = Get-Date -Format "yyyyMMdd-HHmmss"
$bakDir = Join-Path $env:USERPROFILE "8bitMusic-backup-v0.1-$stamp"

if (Test-Path -LiteralPath $srcDir) {
    Copy-Item -LiteralPath $srcDir -Destination $bakDir -Recurse -Force
    Write-Host "Da sao luu nguyen thu muc du lieu sang: $bakDir"
    Get-ChildItem -LiteralPath $bakDir -Force
} else {
    Write-Warning "Khong tim thay thu muc du lieu tai $srcDir"
}
```

### 5.2. Kiểm tra bản v0.1 đã cài bằng MSI hay NSIS
Tra cứu khóa Registry `Uninstall` (cả phạm vi máy `HKLM` và tài khoản `HKCU`) để xác định định dạng bộ cài hiện có (lệnh chỉ tra cứu, **không** tự động gỡ cài đặt):

```powershell
$uninstallPaths = @(
    "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*",
    "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*",
    "HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*"
)
Get-ItemProperty $uninstallPaths -ErrorAction SilentlyContinue |
    Where-Object { $_.DisplayName -like "*8bitMusic*" } |
    Select-Object DisplayName, DisplayVersion, Publisher, InstallLocation, UninstallString, WindowsInstaller |
    Format-List
```

- Nếu `WindowsInstaller` là `1` (hoặc `UninstallString` gọi `MsiExec.exe`): bản `v0.1` được cài bằng **MSI**. **Bắt buộc gỡ bản MSI trước** (qua *Windows Settings → Apps → Installed apps* hoặc `msiexec /x`) rồi mới cài bản ứng viên NSIS (`8bitMusic_0.2.0_x64-setup.exe`), tránh tồn tại song song hai bản cài (`Program Files` và `%LOCALAPPDATA%\Programs\8bitMusic`) cùng truy cập chung thư mục dữ liệu `%LOCALAPPDATA%\io.github.jura69.bitmusic`.
- Nếu `WindowsInstaller` trống/`0` và `UninstallString` trỏ tới `%LOCALAPPDATA%\Programs\8bitMusic\uninstall.exe`: bản `v0.1` được cài bằng **NSIS**, có thể chạy trực tiếp bộ cài NSIS `v0.2.0` để nâng cấp đè tại chỗ.

### 5.3. Quy tắc bất biến lược đồ CSDL sau bản ứng viên đầu tiên
- Khi mở lần đầu trên dữ liệu `v0.1` (`PRAGMA user_version = 1`), ứng dụng tự động tạo bản sao `library.sqlite3.bak-v1` bằng `VACUUM INTO` trước khi nâng cấp một chiều lên lược đồ V2 (`PRAGMA user_version = 2`).
- **Quy tắc bắt buộc:** Sau khi bản ứng viên đầu tiên của `v0.2.0` đã được cài trên máy người dùng, `SCHEMA_V2` được khóa cứng. Mọi thay đổi lược đồ phát sinh sau thời điểm này bắt buộc phải viết thành bước migration mới lên **V3** (`PRAGMA user_version = 3`), tuyệt đối **không** sửa đổi `SCHEMA_V2` tại chỗ.

### 5.4. Quy trình Rollback về v0.1
Bản `v0.1.0` chặn mở cơ sở dữ liệu có `user_version > 1`. Nếu cần quay lại `v0.1.0`:
1. **Đóng hoàn toàn ứng dụng** `8bitMusic` (`bitmusic-app.exe`).
2. **Khôi phục dữ liệu v0.1** theo một trong hai cách:
   - **Cách 1 (Khuyên dùng — khôi phục toàn bộ thư mục đã sao lưu ở Mục 5.1):**
     ```powershell
     # Điền đúng đường dẫn bản sao lưu đã in ra ở Mục 5.1 (cửa sổ PowerShell mới không còn biến $bakDir).
     $bakDir  = "<đường dẫn bản sao lưu, ví dụ C:\Users\<tên>\8bitMusic-backup-v0.1-20261106-090000>"
     $dataDir = Join-Path $env:LOCALAPPDATA "io.github.jura69.bitmusic"
     if (-not (Test-Path -LiteralPath (Join-Path $bakDir "library.sqlite3"))) { throw "Sai duong dan ban sao luu: $bakDir" }
     Remove-Item -LiteralPath $dataDir -Recurse -Force
     Copy-Item -LiteralPath $bakDir -Destination $dataDir -Recurse -Force
     ```
   - **Cách 2 (Khôi phục riêng CSDL từ tệp `.bak-v1` do migration tự sinh):**
     ```powershell
     $dataDir = Join-Path $env:LOCALAPPDATA "io.github.jura69.bitmusic"
     $bak     = Join-Path $dataDir "library.sqlite3.bak-v1"
     if (-not (Test-Path -LiteralPath $bak)) { throw "Khong co library.sqlite3.bak-v1" }
     # Xóa DB v2 KÈM -wal/-shm của nó: để lại -wal/-shm cũ sẽ áp nhật ký v2 lên DB v1 và làm hỏng dữ liệu.
     foreach ($n in "library.sqlite3", "library.sqlite3-wal", "library.sqlite3-shm") {
         Remove-Item -LiteralPath (Join-Path $dataDir $n) -Force -ErrorAction SilentlyContinue
     }
     Copy-Item -LiteralPath $bak -Destination (Join-Path $dataDir "library.sqlite3") -Force
     ```
     Thư mục `covers\` của v0.2 có thể để nguyên (v0.1 không đọc nó).
3. **Cài đặt lại bản `v0.1.0`** (gỡ bản `v0.2.0` qua *Installed apps* rồi chạy bộ cài `8bitMusic_0.1.0_x64-setup.exe` hoặc `.msi`).

### 5.5. Lưu ý về Liên kết Định dạng Tệp (`fileAssociations`) và `UserChoice`
Đối chiếu chi tiết tại **Mục 1** (*Liên kết Định dạng Tệp (`bundle.fileAssociations`, v0.2 Phase 8)*): bộ cài NSIS đăng ký ProgID `8bitMusic.Audio` cho 13 phần mở rộng âm thanh dưới `HKCU\Software\Classes`, tôn trọng khóa bảo vệ `UserChoice` hiện hành của Windows 10/11 và hiển thị **8bitMusic** trong menu **Open with** (*Mở bằng*).

## 6. Quy trình Phát hành theo Tag `v*` & Lộ trình Ký số (Phase 10b)

### 6.1. Phát hành Tự động (`.github/workflows/release.yml`)
1. Đảm bảo mọi kiểm tra trên nhánh `main` (`check`, `bundle`, `core-portability`, `deny`) đều xanh.
2. Tạo và đẩy thẻ phiên bản khớp `Cargo.toml` (ví dụ `v0.1.0-rc.1` hoặc `v0.1.0`):
   ```powershell
   git tag -a v0.1.0 -m "Release 8bitMusic v0.1.0"
   git push origin v0.1.0
   ```
3. Workflow `Release` tự động thực thi:
   - Job `deny` (`ubuntu-latest`): kiểm tra `advisories`, `bans`, `licenses`, `sources` bằng `cargo-deny`.
   - Job `release` (`windows-latest`): biên dịch sạch **không dùng cache**, chạy `tools/verify-release-tag.ps1`, `npm ci --ignore-scripts`, `npx tauri build --bundles msi,nsis -- --locked`, xác thực PE metadata, tạo `SHA256SUMS.txt`, tải lên workflow artifact và khởi tạo **Draft GitHub Release**.

### 6.2. Kích hoạt Ký số SignPath Foundation (Phase 10b — Không chặn)
1. **Bước 1:** Chuyển repository sang `Public` và xuất bản (Publish) bản phát hành đầu tiên `v0.1.0` chưa ký số từ Draft Release (sau khi chủ sở hữu xác nhận).
2. **Bước 2:** Nộp đơn đăng ký dự án mã nguồn mở tại [signpath.org/apply](https://signpath.org/apply.html) (dự án đã đáp ứng đủ điều kiện: giấy phép `GPL-3.0-or-later`, không dual-licensing thương mại, build tái lập trên GitHub-hosted runner, có mục *Code Signing Policy* và *Privacy Statement* trên `README.md`).
3. **Bước 3:** Khi được duyệt, tạo GitHub Environment tên `release` (bật *Required reviewers*), cấu hình secret `SIGNPATH_API_TOKEN` cùng các biến `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`, `SIGNPATH_SIGNING_POLICY_SLUG`, rồi gỡ `if: false` ở job `sign` trong `.github/workflows/release.yml` để ký sâu (deep-sign) gói MSI.
