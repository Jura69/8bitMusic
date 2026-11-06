# 8bitMusic — Design Guidelines (Dark Audiophile Studio)

Tài liệu này quy định hệ thống thiết kế giao diện cho **8bitMusic** (Phase 9 — Tauri 2 + Svelte 5 + Vite). Triết lý chủ đạo: **Dark Audiophile Reference Console** — lấy cảm hứng từ mặt máy DAC/Preamp phòng thu (Shanling ONIX, RME ADI-2, Nagra), ưu tiên độ chính xác thông số kỹ thuật (`MeasuredSpec`), mật độ thông tin cao cho thư viện 10.000+ bản nhạc, không hiệu ứng rườm rà làm tốn CPU (< 2% khi phát nhạc).

## 1. Bảng màu & Độ tương phản (WCAG AA Verified)

Toàn bộ giao diện cố định ở chế độ tối (**Dark Mode**) để giảm mỏi mắt trong phòng nghe thiếu sáng. Mọi cặp màu chữ/nền đều vượt chuẩn **WCAG 2.1 AA** (≥ 4.5:1 cho chữ thường, ≥ 3.0:1 cho thành phần UI).

| Token CSS | Mã Hex | Vai trò sử dụng | Tương phản trên nền |
|---|---|---|---|
| `--bg-chassis` | `#0B0D11` | Nền khung chính (Main Window Chassis) | — |
| `--bg-panel` | `#12161E` | Nền Sidebar, Header, NowPlayingBar | — |
| `--bg-surface` | `#181D27` | Nền thẻ Album, hàng bảng đang chọn, Popover | — |
| `--bg-elevated` | `#202734` | Nền input, hover hàng bảng, nút điều khiển | — |
| `--border-hairline` | `#262F3F` | Đường kẻ chia khung 1px (Cockpit Hairline) | — |
| `--text-primary` | `#EEF1F6` | Chữ chính (tiêu đề bài, tên album, thông số chính) | **16.8 : 1** (AAA) |
| `--text-secondary` | `#9CA8BC` | Chữ phụ (nghệ sĩ, tên thư mục, nhãn cột) | **7.9 : 1** (AAA) |
| `--text-muted` | `#7A869B` | Chữ chú thích, số thứ tự, đường dẫn DLL | **5.1 : 1** (AA) |
| `--accent-gold` | `#E09F5A` | Điểm nhấn thương hiệu (Tab đang mở, thanh seek) | **8.4 : 1** (AAA) |
| `--badge-bp-bg` | `#092E22` | Nền huy hiệu **Bit-perfect** (`ok = true`) | — |
| `--badge-bp-fg` | `#34D399` | Chữ & viền huy hiệu **Bit-perfect** (Emerald) | **8.9 : 1** (AAA) |
| `--badge-warn-bg` | `#332208` | Nền huy hiệu **Không bit-perfect** / Cảnh báo spec | — |
| `--badge-warn-fg` | `#FBBF24` | Chữ & viền cảnh báo vàng (Amber Signal) | **9.6 : 1** (AAA) |
| `--badge-err-bg` | `#361217` | Nền thông báo lỗi phần cứng / Exclusive bị chiếm | — |
| `--badge-err-fg` | `#F87171` | Chữ thông báo lỗi nghiêm trọng (Crimson) | **6.4 : 1** (AA) |

## 2. Hệ thống chữ (Offline-First Typography)

Do chính sách bảo mật CSP `default-src 'self'` cấm tải font từ mạng ngoài, ứng dụng sử dụng hệ font có sẵn trên Windows 10/11 với phân cấp rõ ràng:

- **UI & Danh mục (`--font-sans`):** `'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif` — hiển thị rõ dấu tiếng Việt ở kích thước nhỏ.
- **Tiêu đề khu vực (`--font-display`):** `'Bahnschrift', 'Segoe UI Variable Display', 'Segoe UI Semibold', sans-serif` — nét kỹ thuật gọn. Tiêu đề và nhãn viết hoa đầu câu, **không IN HOA cả câu** (vd. "Album", "Đường tín hiệu", không "ALBUM (840)").
- **Số liệu (`--font-mono`):** `'Cascadia Mono', 'Consolas', ui-monospace, monospace` chỉ dùng cho **số liệu và dữ liệu kỹ thuật**, bắt buộc bật `font-variant-numeric: tabular-nums`; nhãn, nút, huy hiệu dùng `--font-sans`. Ví dụ:
  - Chuỗi đường truyền tín hiệu (`FLAC 20/96 (thực tế 16-bit) → 24-bit packed 96 kHz, Exclusive`).
  - Thời gian phát (`02:45 / 06:18`), tần số lấy mẫu (`96.0 kHz`, `DSD128`), số thứ tự track, đường dẫn DLL ASIO.

## 3. Mật độ hiển thị & Bảng ảo hóa 10.000+ dòng

- **Chiều cao hàng cố định (`ROW_HEIGHT = 36px`):** Bảng `VirtualTrackTable` dùng `@tanstack/virtual-core` với chiều cao mỗi dòng đúng `36px`, `overscan = 12`, chỉ render ~25–35 phần tử DOM tại mọi thời điểm.
- **Không dùng thẻ bọc rườm rà:** Các hàng phân tách bằng đường kẻ mảnh `1px solid rgba(38, 47, 63, 0.55)`, giữ tốc độ cuộn 60 FPS ổn định.
- **Phân trang từ Rust (`PAGE_SIZE = 200`):** Khi cuộn tới vùng trang chưa tải, store tự gọi `library_tracks(filter, offset, limit)` nạp trang kế tiếp mà không khóa giao diện. During scan (`scan-progress`), danh sách chỉ làm mới một lần khi quét hoàn tất để tránh nhảy vị trí cuộn.

## 4. Quy chuẩn hiển thị Đường truyền Tín hiệu & Huy hiệu Bit-Perfect

### 4.1. Định dạng nguồn đo thực tế (`MeasuredSpec`) → Định dạng thiết bị
- Luôn hiển thị thông số đo từ luồng thật (`MeasuredSpec`), **không** tin mù quáng vào header:
  - Khi `effective_bits < bit_depth`: hiển thị `"<Codec> <bit_depth>/<rate_khz> (thực tế <effective_bits>-bit)"` (ví dụ: `"FLAC 24/96 (thực tế 16-bit)"`, `"FLAC 20/96 (thực tế 16-bit)"`).
  - Khi `effective_bits == bit_depth` hoặc nguồn chuẩn: hiển thị `"<Codec> <bit_depth>/<rate_khz>"` (ví dụ: `"FLAC 24/96"`, `"WAV 16/44.1"`).
  - Với nguồn DSD: hiển thị `"<Codec> DSD64"` / `"DSF DSD128"` / `"DFF DSD256"`.
  - Với nguồn Lossy: hiển thị `"<Codec> <rate_khz> kHz (Lossy)"` (ví dụ: `"MP3 44.1 kHz (Lossy)"`).
- **Thông số file không khớp (`spec_mismatch`):** Khi `spec_mismatch == true` hoặc danh sách cảnh báo khác rỗng (ví dụ `"File ghi 20-bit nhưng dữ liệu thật là 24-bit"`), hiển thị `Icon name="warning"` màu vàng (`--badge-warn-fg`) + câu "Thông số file không khớp" và một InfoTip chứa giải thích + từng cảnh báo.
- **Định dạng thiết bị đầu ra:**
  - WASAPI Exclusive PCM: `"<valid_bits>-bit packed <rate_khz> kHz, Exclusive"` (3B/24) hoặc `"<valid_bits>-in-<container_bits>-bit <rate_khz> kHz, Exclusive"`; Shared ghi `Shared`.
  - DoP: `"DSD<N> (DoP <rate_khz> kHz), <Backend>"`.
  - Native DSD: `"DSD<N> Native, ASIO"`.

### 4.2. Huy hiệu `BitPerfectBadge`
- **Nhãn:** `"● Bit-perfect"` (xanh, `--badge-bp-*`), `"▲ Không Bit-perfect"` (vàng, `--badge-warn-*`, kể cả khi đang Shared), `"Chưa phát"` (trung tính). Trạng thái luôn nhìn thấy; lý do nằm sau popover/InfoTip.
- **Popover:** tiêu đề `Bit-perfect` + ⓘ chuẩn (C1 trong bảng câu chữ) / `Không Bit-perfect vì:` / `Chưa phát bài nào`. Mỗi lý do lấy từ `reasonCopy(code, reasons_vi[i])` (`app/src/lib/api/copy/bit-perfect-copy-vi.ts`): câu ngắn trên màn hình + InfoTip "vì sao"; mã có số đếm (`UNDERRUN`, `SILENCE_INSIDE_DATA`, `WRITE_FAILURES`, `PADDING_VIOLATION`, `DOP_MARKER_VIOLATION`) giữ câu Rust có số. Dòng volume Windows (`Volume Windows: đã khóa 100%` / `Volume Windows: 48%, đang giảm tín hiệu` / `Volume Windows: chưa đọc được`) kèm nút `Khóa 100%…`. Volume phần mềm và DSP nằm trong "Chi tiết kỹ thuật".
- **Nội dung khóa volume Windows** là một component dùng chung `EndpointVolumeConsentBody.svelte` cho hộp thoại `EndpointVolumeLockDialog` và bước 3 thiết lập: 1 câu mức hiện tại + ⓘ, hai câu `AN TOÀN` luôn hiện (hạ volume DAC trước khi khóa; loa laptop chọn "Không khóa thiết bị này"), nút `Tôi đã hạ volume DAC — Khóa 100% cho <thiết bị>`, `Không khóa thiết bị này`, `Hỏi lại sau` (hộp thoại) / `Bỏ qua` (thiết lập). Enter không kích hoạt nút khóa. Banner khi Windows đổi volume: "Volume Windows vừa bị đổi, app đã đưa lại 100% — hãy chỉnh âm lượng trên DAC" + ⓘ.

### 4.3. Sơ đồ Đường truyền Tín hiệu (`SignalPathDiagram`)
- Hiển thị trực quan 5 mắt xích tuần tự trên màn **Đang phát (`NowPlayingView`)**:
  1. **File (`source`):** Thông số luồng đo thực tế (`MeasuredSpec` từ `source_label`, kèm cảnh báo lệch header nếu có).
  2. **Giải mã (`decoder`):** Bộ giải mã (`codec`, bảo toàn mẫu nguyên bản hoặc lượng tử hóa sang số nguyên với nguồn float/lossy).
  3. **Xử lý (`engine`):** Bất biến đường truyền (`Không xử lý • Không dùng volume phần mềm`, theo dõi bộ đệm RT).
  4. **Chế độ phát (`backend`):** `ASIO`, `Exclusive` hoặc `Shared`.
  5. **Thiết bị (`device`):** Định dạng phần cứng đã thương lượng với DAC (`device_label`).
- **Quy tắc ánh xạ trạng thái Xanh / Vàng từ `BitPerfectDto.reason_codes`:**
  - Khi `ok == true` (không có mã lỗi): cả 5 nút đều ở trạng thái **Xanh** (`--badge-bp-bg` / `--badge-bp-fg`).
  - Khi có mã lý do trong `BitPerfectDto.reason_codes`, hàm thuần ánh xạ đúng nút gây mất bit-perfect sang trạng thái **Vàng** (`--badge-warn-bg` / `--badge-warn-fg`), gắn nhãn `▲`, hiện câu ngắn của lý do ngay trên mắt xích và InfoTip "vì sao" (không dùng `title=`):
    - `LOSSY_SOURCE`, `FLOAT_SOURCE` → nút **Nguồn (`source`)**.
    - `PADDING_VIOLATION`, `DOP_MARKER_VIOLATION` → nút **Decoder (`decoder`)**.
    - `UNDERRUN`, `SILENCE_INSIDE_DATA` (hoặc vi phạm `software_volume_untouched` / `dsp_bypassed`) → nút **Engine (`engine`)**.
    - `NON_EXCLUSIVE_BACKEND`, `UNVERIFIED_ASIO_WRAPPER` → nút **Backend (`backend`)**.
    - `FORMAT_MISMATCH`, `WRITE_FAILURES`, `LOSSY_TRANSPORT` → nút **Thiết bị (`device`)**.
    - `NO_ACTIVE_SESSION` → toàn chuỗi ở trạng thái chờ kèm lý do `"Chưa phát bài nào"`.
- Tiêu đề panel "Đường tín hiệu" + ⓘ; dòng tóm tắt `Chưa phát` / `● Bit-perfect từ file tới DAC` / `▲ Có chỗ làm mất Bit-perfect`.

## 5. Hệ thống Cover Art, Gradient Màu Chủ Đạo & Ngân sách Motion

### 5.1. Quy chuẩn Cover Art (`CoverImage`)
- **Tỉ lệ & Chống nhảy bố cục (Zero CLS):** Mọi khung ảnh bìa bắt buộc có tỉ lệ vuông `1:1` (`object-fit: cover`) với `width` và `height` cố định theo pixel (hoặc prop `fluid`: `width: 100%` + `aspect-ratio: 1 / 1` theo khung chứa), `loading="lazy"`, `decoding="async"`, và `alt` tiếng Việt mô tả rõ đối tượng (`"Ảnh bìa album <tên>"`).
- **Ba cấp kích thước (`http://cover.localhost/<32-hex>/<xs|s|l>`, JPEG q85):**
  - **`xs` (cache 96×96 px):** Dùng cho cột thumbnail trong bảng bài hát (`28×28 px`, bo góc `3px` bên trong hàng cao `36px`) và thanh điều khiển dưới đáy `NowPlayingBar` (`48×48 px`, bo góc `4px`).
  - **`s` (cache 320×320 px):** Dùng cho thẻ album trong lưới `AlbumGrid` / `AlbumCard` (khung vuông cố định `164×164 px` bên trong thẻ lưới, bo góc `4px`). **Tuyệt đối không** nạp ảnh cỡ `l` trong lưới album.
  - **`l` (cache 800×800 px):** Dùng cho header trang chi tiết `AlbumDetailView` (`176×176 px`, bo góc `6px`) màn Đang phát chế độ Console (`NowPlayingView`, `fluid` trong khung `clamp(180px, 30vw, 440px)`, bo góc `8px`) và cover chính của chế độ Cover (`fluid` trong khung `min(52vh, 62vw, 640px)`, bo góc `10px`).
- **Placeholder:** Khi bài/album không có ảnh (`cover_id = null`) hoặc ảnh lỗi (`onerror`), hiển thị khung vuông cùng kích thước với nền `dominant_color` (nếu hợp lệ `#RRGGBB`) hoặc `--bg-surface` (`#181D27`), viền `1px solid var(--border-hairline)` và ký hiệu `♪` màu `--text-muted`.

### 5.2. Gradient tĩnh từ Màu Chủ Đạo (`dominant_color`)
- Giá trị `dominant_color` đã được tầng Rust chuẩn hóa độ tối để bảo đảm độ tương phản **≥ 4.5:1 (WCAG AA)** với `--text-primary` (`#EEF1F6`) và `--text-secondary` (`#9CA8BC`).
- Header của `AlbumDetailView` và nền `NowPlayingView` dùng `linear-gradient` CSS tĩnh pha từ `dominant_color` sang `--bg-panel` (`#12161E`) / `--bg-chassis` (`#0B0D11`).
- **Nghiêm cấm** `backdrop-filter`, và cấm `filter: blur()` trên ảnh bìa cỡ `l`, để tránh tiêu tốn GPU/CPU của WebView2. Ngoại lệ duy nhất là nền chế độ Cover (§5.4): ảnh cỡ `s` (320 px) phóng to với `filter: blur()` **tĩnh**, không animation.

### 5.3. Ngân sách Chuyển động & Hiệu năng (Motion & CPU Budget < 2%)
- **Không animation vô hạn khi đang phát:** Không dùng `@keyframes` quay đĩa, sóng nhạc, hay hiệu ứng nhấp nháy liên tục trong lúc phát nhạc.
- **Transition ngắn khi tương tác:** Chỉ dùng CSS transition ngắn (`120ms–150ms ease`) cho trạng thái hover/focus của nút phát phủ trên `AlbumCard`, nút điều khiển và viền tiêu điểm.
- **Tối ưu khi cửa sổ ẩn (`playerStore.isHidden`):** Khi cửa sổ thu nhỏ (sự kiện `window-minimized-changed` từ Rust, vì WebView2 trong wry không tự báo `document.hidden` khi thu nhỏ) hoặc `document.hidden`, giao diện ngừng cập nhật DOM thanh tiến độ seek và thời gian phát để giữ mức sử dụng CPU toàn ứng dụng `≤ 0,65%` khi thu nhỏ và `< 2%` khi mở màn `NowPlayingView`.

### 5.4. Chế độ Cover của màn Đang phát (`now-playing/NowPlayingCoverMode.svelte`)
- **Hai chế độ:** màn Đang phát có **Console** (bố cục studio, sơ đồ tín hiệu, volume, cảnh báo spec) và **Cover** (cover lớn, ẩn mọi thứ khác). Lựa chọn lưu ở `localStorage` key `bitmusic.nowPlayingMode` (`ui-prefs.svelte.ts`); giá trị lạ hoặc không đọc được thì về `console`.
- **Toàn cửa sổ:** khi `activeView === 'now_playing'` và chế độ là `cover`, `App.svelte` render khung Cover **thay cho** topbar, sidebar, nội dung và thanh đang phát (không chồng lớp, nên phần ẩn không nhận Tab). `AppBanners` (banner kết nối lại, nhắc thêm thư mục, banner lỗi) xếp phía trên khung Cover; `IncompatibilityDialog` nằm ngoài cả hai nhánh nên luôn nổi trên cùng.
- **Bố cục:** trên cùng có nút `← Quay lại (Esc)` và `Console (C)`; giữa là cover `l`, tên bài, nghệ sĩ, album • năm, thanh seek, `⏮ ⏯ ⏭`, huy hiệu Bit-Perfect thu nhỏ `0.9`. Không có sơ đồ tín hiệu, volume, cảnh báo spec.
- **Nền và tương phản:** ảnh `s` phủ toàn khung (`object-fit: cover`, `filter: blur(48px) saturate(1.15)` tĩnh), trên đó lớp màu chủ đạo `opacity: 0.5` và lớp tối cố định `rgba(11,13,17,0.45 → 0.78)` để chữ `--text-primary` (`#EEF1F6`) đủ đọc trên ảnh sáng. Không có cover hoặc ảnh lỗi: nền gradient màu chủ đạo như Console, cover hiện glyph `♪` trên màu chủ đạo.
- **Chuyển động:** chỉ fade-in một lần `180ms` khi vào; tắt hẳn dưới `@media (prefers-reduced-motion: reduce)`.
- **Tiêu điểm:** khi mở, focus về chính khung Cover (`tabindex="-1"`), không về nút, để `Space`, `←/→` và `C` hoạt động ngay.
- **Điểm vào:** nút `⛶ Cover` trên thanh đang phát (đặt chế độ Cover rồi mở màn Đang phát), nút `⛶ Cover (C)` trong Console, mục sidebar "Đang phát" (dùng chế độ đã nhớ), phím `C`.

## 6. Sơ đồ bố cục tổng thể (Application Wireframe)

```
┌ 8bitMusic   [ Tìm bài, album, nghệ sĩ… ]            ● ONIX XI1 · ASIO   ⚙ ┐
│ Thư viện        │                                                       │
│  ♪ Bài hát  840 │   (view: Bài hát / Album / Nghệ sĩ / trang nghệ sĩ /   │
│  ▣ Album     72 │    trang album / Playlist / Cài đặt / Đang phát)        │
│  ☺ Nghệ sĩ   31 │                                                       │
│ Playlist      + │                                                       │
│  ≡ Chill     ⋯  │                                                       │
├─────────────────┴───────────────────────────────────────────────────────┤
│ [bìa] Tên bài · Nghệ sĩ   ⏮ ▶ ⏭ ■  ──●──   [Đang phát] [▣]  ● Bit-perfect │
└─────────────────────────────────────────────────────────────────────────┘
```

- **Topbar** (`shell/AppTopbar.svelte`): tên app, `SearchBox`, huy hiệu thiết bị `● <tên ngắn> · ASIO|Exclusive|Shared` (`formatDeviceBadge`, màu cảnh báo khi Shared; bấm → Cài đặt tab Âm thanh), nút ⚙ (`aria-label="Cài đặt"`).
- **Sidebar** (`shell/AppSidebar.svelte`, `shell/SidebarPlaylistList.svelte`): nhóm Thư viện (3 mục + số đếm mờ) và Playlist (nút `+` tạo inline; `⋯` mở Đổi tên / Xuất M3U8 / Xóa, xóa luôn qua xác nhận inline). "Đang phát" không nằm trên sidebar mà mở từ thanh phát (nút "Đang phát", phím C cho ảnh bìa).
- **Cài đặt** (`settings/SettingsView.svelte`): tiêu đề "Cài đặt", nút "Chạy lại thiết lập", 2 tab `Âm thanh` / `Thư viện` (`role="tablist"`, ←/→). Tab Âm thanh: Thiết bị phát (mục đầu "Mặc định Windows"), Chế độ phát (3 thẻ `OutputModeCards`: "Driver riêng của DAC (ASIO)", "Windows – dành riêng (Exclusive)", "Windows – chia sẻ (Shared)", nhãn "Khuyên dùng" chỉ cho ASIO/Exclusive), Volume Windows, "Nâng cao" (cách gửi DSD, DoP), "Chi tiết kỹ thuật" (driver, tệp DLL, mã thiết bị). Tab Thư viện: thư mục nhạc, Quét lại, gỡ thư mục có xác nhận, "Tệp không đọc được (N)".
- **Thiết lập lần đầu** (`setup/SetupWizard.svelte`): màn toàn cửa sổ "Bước n/3" — (1) thiết bị, (2) chế độ (dùng chung `OutputModeCards`, áp dụng khi bấm "Tiếp tục"), (3) khóa volume Windows (dùng chung `EndpointVolumeConsentBody`), Hoàn tất (đề nghị "Thêm thư mục nhạc"). Mỗi bước có "Bỏ qua".
- **Thư viện:** tiêu đề view viết thường + số đếm mờ; lưới Album có chip lọc (Tất cả / Hi-Res / DSD / Lossy + ⓘ) và Sắp xếp (Tên / Nghệ sĩ / Năm / Mới thêm); lưới Nghệ sĩ thẻ tròn; trang nghệ sĩ (album + "Xuất hiện trong"); view trống dùng `library-views/LibraryEmptyState.svelte` (1 câu + "Thêm thư mục nhạc", hoặc "Bỏ lọc").

## 7. Phím tắt Toàn cục & Trợ năng

- `Space`: Phát / Tạm dừng (`Play` / `Pause` / `Resume`) khi tiêu điểm không nằm trong ô nhập liệu; khi tiêu điểm đang ở thẻ `AlbumCard`, nhấn `Space` sẽ phát ngay album đó.
- `Enter`: Khi tiêu điểm đang ở thẻ `AlbumCard`, nhấn `Enter` mở trang chi tiết album (`AlbumDetailView`).
- `ArrowLeft` / `ArrowRight`: Tua lùi / tua tới `5 giây` (`±5000 ms`), trừ khi tiêu điểm ở nút, thẻ chế độ (`role="radio"`) hoặc tab. Trong nhóm thẻ chế độ, mũi tên chỉ di chuyển lựa chọn tạm; Enter / Space / click mới áp dụng.
- `Ctrl+F`: Đưa tiêu điểm vào ô tìm kiếm toàn cục (`SearchBox`, debounce `150 ms`).
- `C` (không kèm Ctrl/Alt/Meta, tiêu điểm không ở ô nhập chữ; nút và thanh trượt không chặn): đang ở chế độ Cover thì về Console; mọi trường hợp khác thì bật chế độ Cover và mở màn Đang phát.
- `Escape`: Đóng popover huy hiệu Bit-Perfect, hộp thoại không tương thích (ưu tiên trước), hộp thoại xác nhận DoP, hoặc quay lại từ trang album (về view đã mở nó), trang nghệ sĩ (về lưới Nghệ sĩ) và `NowPlayingView`. Ở chế độ Cover, `Escape` đóng màn Đang phát và vẫn giữ lựa chọn Cover cho lần mở sau.
- Khi thiết lập lần đầu đang mở, mọi phím tắt toàn cục tắt; `Escape` trong thiết lập hỏi "Bỏ qua thiết lập?".

## 8. Câu chữ & InfoTip

- **Nguồn câu chữ:** catalog `app/src/lib/api/copy/*.ts` (dữ liệu thuần). Lý do bit-perfect tra theo mã (`reason-codes.json` là danh sách mã Rust; test Rust `tests_reason_code_fixture.rs` và vitest `copy-catalog.test.ts` đỏ khi lệch). Hộp thoại không tương thích tra theo `IncompatKind`; `reasons_vi` / `message_vi` của Rust là fallback. Bảng duyệt: `plans/reports/copy-deck-261106-1647-v0-2-newcomer-ux.md`.
- **Quy tắc viết:** mỗi thông báo trên màn hình 1 câu (≈ 12 chữ); "vì sao" vào InfoTip ⓘ, tối đa 3 câu, thuật ngữ trong ngoặc ở cuối; mã lỗi, HRESULT, đường dẫn, endpoint ID chỉ trong `TechDetails` ("Chi tiết kỹ thuật", thu gọn mặc định); giữ "Bit-perfect" (B hoa); không emoji; nút là động từ.
- **Câu `AN TOÀN`** (`safety-copy-vi.ts`) luôn hiện trên màn hình, không bao giờ vào ⓘ: hạ volume DAC trước khi khóa; loa laptop không khóa 100%; ASIO/Exclusive — volume Windows có thể không hạ được âm lượng nữa, kiểm tra âm lượng DAC trước khi phát; chỉ bật DoP khi DAC hỗ trợ DSD (nếu không sẽ có tiếng ồn tần số cao); khung DoP sai có thể gây tiếng ồn.
- **Lỗi từ Rust:** `câu chính` + `\u{1F}` + `chi tiết` (`with_error_detail` trong `wire/output_error_translation.rs`, phần nội suy đã bỏ xuống dòng). UI tách bằng `splitErrorDetail` (`app/src/lib/api/error-detail-split.ts`): từng thông báo nối ` • ` hiện câu chính, phần sau `\u{1F}` gộp vào "Chi tiết kỹ thuật". Hộp thoại lỗi khởi động thay `\u{1F}` bằng xuống dòng.
- **InfoTip** (`ui/InfoTip.svelte`, logic `api/info-tip-logic.ts`): hover hoặc focus thì hiện, click thì ghim, Esc / click ra ngoài / blur khi chưa ghim thì đóng; `role="tooltip"` + `aria-describedby`; bong bóng gắn vào `document.body` (`position: fixed`) để không bị cắt trong ô bảng, tự lật lên/xuống và dịch ngang khi chạm mép. Không dùng `title=` cho giải thích (chỉ giữ `title` cho tên bài/album bị cắt chữ).

## 9. Icon

- Một component `ui/Icon.svelte` (SVG `viewBox="0 0 24 24"`, `stroke="currentColor"`, `aria-hidden="true"`), path viết tay trong `app/src/lib/api/icon-paths.ts`. Tên: `info`, `settings`, `plug`, `lock`, `folder`, `warning`, `check`, `close`, `play`, `pause`, `prev`, `next`, `stop`, `cover`, `plus`, `more`, `refresh`, `music`, `album`, `artist`, `playlist`, `now-playing`, `chevron`.
- Nút chỉ có icon bắt buộc có `aria-label`; không dùng emoji hay ký tự ✕ ⏮ ▶ làm icon.
