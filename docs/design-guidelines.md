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
- **Tiêu đề khu vực (`--font-display`):** `'Bahnschrift', 'Segoe UI Variable Display', 'Segoe UI Semibold', sans-serif` — nét kỹ thuật gọn, chữ hoa có `letter-spacing: 0.06em`.
- **Thông số kỹ thuật & Thời gian (`--font-mono`):** `'Cascadia Mono', 'Consolas', ui-monospace, monospace` bắt buộc bật `font-variant-numeric: tabular-nums` cho:
  - Chuỗi đường truyền tín hiệu (`FLAC 20/96 (thực tế 16-bit) → 24-bit packed 96 kHz, WASAPI Exclusive`).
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
- **Cảnh báo sai lệch Header (`spec_mismatch`):** Khi `spec_mismatch == true` hoặc danh sách cảnh báo khác rỗng (ví dụ `"Header khai báo 20-bit, dữ liệu dùng 24-bit"`), hiển thị biểu tượng cảnh báo `⚠` màu vàng (`--badge-warn-fg`) ngay cạnh định dạng nguồn kèm tooltip/popover giải thích chi tiết.
- **Định dạng thiết bị đầu ra:**
  - WASAPI Exclusive PCM: `"<valid_bits>-bit packed <rate_khz> kHz, WASAPI Exclusive"` (3B/24) hoặc `"<valid_bits>-bit in <container_bits>-bit <rate_khz> kHz, WASAPI Exclusive"`.
  - DoP: `"DSD<N> (DoP <rate_khz> kHz), <Backend>"`.
  - Native DSD: `"DSD<N> Native, ASIO"`.

### 4.2. Huy hiệu `BitPerfectBadge`
- **Trạng thái Xanh (`ok == true`):** Nhãn `"● Bit-perfect"`, nền `--badge-bp-bg`, chữ `--badge-bp-fg`.
- **Trạng thái Vàng (`ok == false`):** Nhãn `"▲ Không bit-perfect"`, nền `--badge-warn-bg`, chữ `--badge-warn-fg`.
- **Tương tác bàn phím & Popover:** Huy hiệu là một `<button>` chuẩn (`tabindex="0"`, `aria-expanded`, đóng bằng `Escape`). Khi mở popover, hiển thị danh sách lý do bằng tiếng Việt rõ ràng (`"Nguồn lossy"`, `"Nguồn PCM số thực (float)"`, `"Xảy ra hụt bộ đệm (underrun)"`, `"Chưa có phiên phát đang hoạt động"`, v.v.) và trạng thái bất biến cấu trúc (`Volume phần mềm: nguyên vẹn 100%`, `DSP/Resampler: đã bỏ qua`), cộng dòng volume Windows (`Volume Windows: khóa 100%` / `Volume Windows: 48% — đang can thiệp` / `Volume Windows: chưa xác minh`) kèm nút `Khóa 100%…` khi chưa khóa. Mã `ENDPOINT_VOLUME_ALTERED` / `ENDPOINT_VOLUME_UNVERIFIED` thuộc nút **Thiết bị (`device`)** của sơ đồ tín hiệu; chi tiết nút này nối thêm nhãn volume Windows.
- **Dialog khóa volume Windows:** modal (Escape = "Để sau", Enter không kích hoạt nút khóa). Nội dung: mức hiện tại đang giảm tín hiệu sau app; khóa 100% sẽ to hơn đáng kể → hạ DAC trước; app khác cũng ở 100% (Volume Mixer); loa không có núm volume chọn "Không khóa". Nút: `Tôi đã hạ volume DAC — Khóa 100%`, `Không khóa thiết bị này`, `Để sau` (hỏi lại lần mở app sau). Khi Windows đổi volume trên thiết bị đã khóa, banner trạng thái: "Windows vừa đổi volume … — đã khóa lại 100%. Hãy chỉnh âm lượng trên DAC". Cài đặt có mục **Volume Windows (đường tín hiệu)**: trạng thái, khóa/bỏ khóa, ghép driver ASIO với thiết bị Windows khi chưa xác minh.

### 4.3. Sơ đồ Đường truyền Tín hiệu (`SignalPathDiagram`)
- Hiển thị trực quan 5 mắt xích tuần tự trên màn **Đang phát (`NowPlayingView`)**:
  1. **Nguồn (`source`):** Thông số luồng đo thực tế (`MeasuredSpec` từ `source_label`, kèm cảnh báo lệch header nếu có).
  2. **Decoder (`decoder`):** Bộ giải mã (`codec`, bảo toàn mẫu nguyên bản hoặc lượng tử hóa sang số nguyên với nguồn float/lossy).
  3. **Engine (`engine`):** Bất biến đường truyền (`Không DSP • Volume 100%`, theo dõi bộ đệm RT).
  4. **Backend (`backend`):** Chế độ giao tiếp âm thanh (`WASAPI Exclusive`, `ASIO`, hoặc `Shared`).
  5. **Thiết bị (`device`):** Định dạng phần cứng đã thương lượng với DAC (`device_label`).
- **Quy tắc ánh xạ trạng thái Xanh / Vàng từ `BitPerfectDto.reason_codes`:**
  - Khi `ok == true` (không có mã lỗi): cả 5 nút đều ở trạng thái **Xanh** (`--badge-bp-bg` / `--badge-bp-fg`).
  - Khi có mã lý do trong `BitPerfectDto.reason_codes`, hàm thuần ánh xạ đúng nút gây mất bit-perfect sang trạng thái **Vàng** (`--badge-warn-bg` / `--badge-warn-fg`), gắn nhãn đánh dấu `▲` và hiển thị tooltip/chú thích lý do tiếng Việt từ `BitPerfectDto.reasons_vi`:
    - `LOSSY_SOURCE`, `FLOAT_SOURCE` → nút **Nguồn (`source`)**.
    - `PADDING_VIOLATION`, `DOP_MARKER_VIOLATION` → nút **Decoder (`decoder`)**.
    - `UNDERRUN`, `SILENCE_INSIDE_DATA` (hoặc vi phạm `software_volume_untouched` / `dsp_bypassed`) → nút **Engine (`engine`)**.
    - `NON_EXCLUSIVE_BACKEND`, `UNVERIFIED_ASIO_WRAPPER` → nút **Backend (`backend`)**.
    - `FORMAT_MISMATCH`, `WRITE_FAILURES`, `LOSSY_TRANSPORT` → nút **Thiết bị (`device`)**.
    - `NO_ACTIVE_SESSION` → toàn chuỗi ở trạng thái chờ/cảnh báo vàng kèm lý do `"Chưa có phiên phát đang hoạt động"`.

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
+--------------------------------------------------------------------------------------------------+
| 8bitMusic [STUDIO REFERENCE]         [ Tìm kiếm bài hát, album, nghệ sĩ... (Ctrl+F) ]  [Banner] |
+--------------------+-----------------------------------------------------------------------------+
| ĐIỀU HƯỚNG         | KHU VỰC NỘI DUNG CHÍNH (TRACKS / ALBUM GRID / ALBUM DETAIL / NOW PLAYING)   |
|                    |                                                                             |
| [•] Bài hát (Tracks)|  #   BÌA  TIÊU ĐỀ            NGHỆ SĨ          ALBUM       ĐỊNH DẠNG   T.G  |
| [ ] Album (Grid)   | --------------------------------------------------------------------------- |
| [ ] Nghệ sĩ        |  01  [▪]  Một Cõi Đi Về      Trịnh Công Sơn   Giao Thời   FLAC 24/96  04:12 |
| [ ] Playlist       |  02  [▪]  Hạ Trắng [⚠]       Trịnh Công Sơn   Giao Thời   FLAC 20/96* 05:03 |
| [ ] Đang phát      |  03  [▪]  Nocturne Op.9 No.2 Chopin           DSD Direct  DSF DSD128  04:31 |
| [ ] Cài đặt & DAC  |  ... (Bảng ảo hóa @tanstack/virtual-core chiều cao cố định 36px/hàng) ...   |
+--------------------+-----------------------------------------------------------------------------+
| [▪] [Đang phát: Hạ Trắng — Trịnh Công Sơn]  [FLAC 20/96 (thực tế 16-bit) ⚠ → 24-bit 96k WASAPI] |
|     [|<<] [ > / || ] [>>|] [■]   01:24 [==========●-------------------] 05:03   [● Bit-perfect]  |
|                                            [Volume Windows khóa 100% — chỉnh âm lượng trên DAC]  |
+--------------------------------------------------------------------------------------------------+
```

## 7. Phím tắt Toàn cục & Trợ năng

- `Space`: Phát / Tạm dừng (`Play` / `Pause` / `Resume`) khi tiêu điểm không nằm trong ô nhập liệu; khi tiêu điểm đang ở thẻ `AlbumCard`, nhấn `Space` sẽ phát ngay album đó.
- `Enter`: Khi tiêu điểm đang ở thẻ `AlbumCard`, nhấn `Enter` mở trang chi tiết album (`AlbumDetailView`).
- `ArrowLeft` / `ArrowRight`: Tua lùi / tua tới `5 giây` (`±5000 ms`).
- `Ctrl+F`: Đưa tiêu điểm vào ô tìm kiếm toàn cục (`SearchBox`, debounce `150 ms`).
- `C` (không kèm Ctrl/Alt/Meta, tiêu điểm không ở ô nhập chữ; nút và thanh trượt không chặn): đang ở chế độ Cover thì về Console; mọi trường hợp khác thì bật chế độ Cover và mở màn Đang phát.
- `Escape`: Đóng popover huy hiệu Bit-Perfect, hộp thoại không tương thích (ưu tiên trước), hộp thoại xác nhận DoP, hoặc quay lại từ trang `AlbumDetailView` / `NowPlayingView`. Ở chế độ Cover, `Escape` đóng màn Đang phát và vẫn giữ lựa chọn Cover cho lần mở sau.
