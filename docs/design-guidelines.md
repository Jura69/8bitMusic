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
- **Tương tác bàn phím & Popover:** Huy hiệu là một `<button>` chuẩn (`tabindex="0"`, `aria-expanded`, đóng bằng `Escape`). Khi mở popover, hiển thị danh sách lý do bằng tiếng Việt rõ ràng (`"Nguồn lossy"`, `"Nguồn PCM số thực (float)"`, `"Xảy ra hụt bộ đệm (underrun)"`, `"Chưa có phiên phát đang hoạt động"`, v.v.) và trạng thái bất biến cấu trúc (`Volume phần mềm: nguyên vẹn 100%`, `DSP/Resampler: đã bỏ qua`).

## 5. Sơ đồ bố cục tổng thể (Application Wireframe)

```
+--------------------------------------------------------------------------------------------------+
| 8bitMusic [STUDIO REFERENCE]         [ Tìm kiếm bài hát, album, nghệ sĩ... (Ctrl+F) ]  [Banner] |
+--------------------+-----------------------------------------------------------------------------+
| ĐIỀU HƯỚNG         | KHU VỰC NỘI DUNG CHÍNH (CHUYỂN ĐỔI THEO VIEW)                               |
|                    |                                                                             |
| [•] Bài hát (Tracks)|  #   TIÊU ĐỀ              NGHỆ SĨ          ALBUM       ĐỊNH DẠNG    THỜI G.|
| [ ] Album (Grid)   | --------------------------------------------------------------------------- |
| [ ] Nghệ sĩ        |  01  Một Cõi Đi Về        Trịnh Công Sơn   Giao Thời   FLAC 24/96    04:12 |
| [ ] Playlist       |  02  Hạ Trắng [⚠]         Trịnh Công Sơn   Giao Thời   FLAC 20/96*   05:03 |
| [ ] Cài đặt & DAC  |  03  Nocturne Op.9 No.2   Chopin           DSD Direct  DSF DSD128    04:31 |
|                    |  ... (Bảng ảo hóa @tanstack/virtual-core chiều cao cố định 36px/hàng) ...   |
+--------------------+-----------------------------------------------------------------------------+
| [Đang phát: Hạ Trắng — Trịnh Công Sơn]     [FLAC 20/96 (thực tế 16-bit) ⚠ → 24-bit 96 kHz WASAPI]|
| [|<<] [ > / || ] [>>|] [■]   01:24 [==========●-------------------] 05:03   [● Bit-perfect]      |
|                                            [Volume: khóa 100% — chỉnh trên DAC/amp]              |
+--------------------------------------------------------------------------------------------------+
```

## 6. Phím tắt Toàn cục & Trợ năng

- `Space`: Phát / Tạm dừng (`Play` / `Pause` / `Resume`) khi tiêu điểm không nằm trong ô nhập liệu.
- `ArrowLeft` / `ArrowRight`: Tua lùi / tua tới `5 giây` (`±5000 ms`).
- `Ctrl+F`: Đưa tiêu điểm vào ô tìm kiếm toàn cục (`SearchBox`, debounce `150 ms`).
- `Escape`: Đóng popover huy hiệu Bit-Perfect hoặc hộp thoại xác nhận DoP.
