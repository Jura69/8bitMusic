# Kiến trúc Hệ thống (System Architecture)

Tài liệu này mô tả cấu trúc Cargo workspace, đồ thị phụ thuộc giữa các crate, luồng dữ liệu âm thanh từ tệp nguồn tới bộ đệm phần cứng, hợp đồng `bitmusic-engine-core` đã chốt ở Phase 2, và các ranh giới bất biến của **8bitMusic**.

---

## 1. Cấu trúc Workspace và Đồ thị Phụ thuộc

Workspace gồm 6 crate thư viện/nhị phân trong `crates/` và ứng dụng desktop Tauri trong `app/src-tauri`:

```text
bitmusic-app (app/src-tauri) ──► bitmusic-engine-core
                             ──► bitmusic-output-wasapi  (cfg(windows))
                             ──► bitmusic-output-asio    (cfg(windows))
                             ──► bitmusic-library

bitmusic-output-wasapi ────────► bitmusic-engine-core
bitmusic-output-asio ──────────► bitmusic-engine-core
bitmusic-library ──────────────► bitmusic-engine-core    (dùng chung parser header DSF/DFF)
bitmusic-hw-probe ─────────────► bitmusic-engine-core, bitmusic-output-wasapi,
                                 bitmusic-output-asio, bitmusic-test-fixtures
bitmusic-engine-core ──────────► (dev-dependency) bitmusic-test-fixtures
```

### Trách nhiệm từng Crate

| Crate | Loại | Nền tảng | Trách nhiệm chính |
|---|---|---|---|
| `bitmusic-engine-core` | `lib` | Mọi OS (Windows, Linux, macOS) | Kiểu định dạng (`SourceFormat`, `DeviceFormat`), thương lượng định dạng (`negotiate`), đóng gói mẫu (`sample_packing`), giải mã (`PcmDecoder`, DSF/DFF), máy trạng thái vòng đọc RT (`rt_ring_reader`), kiểm chứng băm (`HashTap`), trait `AudioOutput`, `OutputShared`, `FileOutput`/`NullOutput`, `PipelineSession`. |
| `bitmusic-output-wasapi` | `lib` | `cfg(windows)` | Triển khai `AudioOutput` qua Windows WASAPI Exclusive event-driven (crate `wasapi` + `windows`). |
| `bitmusic-output-asio` | `lib` | `cfg(windows)` | Triển khai `AudioOutput` qua vtable COM `IASIO` tự viết (PCM `Int32LSB`, DoP và Native DSD `DSDInt8MSB1` qua `ASIOFuture`). |
| `bitmusic-library` | `lib` | Mọi OS | Quét thư mục (`walkdir`), đọc thẻ siêu dữ liệu (`lofty` + parser DSF/DFF + `id3`), lưu trữ SQLite + tìm kiếm FTS5 (`rusqlite`), quản lý và xuất nhập playlist M3U8. |
| `bitmusic-test-fixtures` | `lib` | Mọi OS | Bộ sinh PRNG xác định (`SplitMix64`), ghi WAV/AIFF, gọi `flac` CLI chính thức, cache fixture nguyên tử, bộ tạo tín hiệu an toàn phần cứng `hw_safe_signal()` (đỉnh ≤ -40 dBFS). |
| `bitmusic-hw-probe` | `bin` | Mọi OS (backend thực tế theo OS) | Công cụ CLI dò khả năng phần cứng (tần số lấy mẫu, độ sâu bit, dải volume) và phát thử an toàn. |
| `bitmusic-app` | `bin` | Desktop (Tauri 2) | Quản lý trạng thái ứng dụng, cầu nối IPC (`Channel` cho tiến độ 10 Hz, `Command`/`Event` cho điều khiển) và giao diện Svelte 5. |

---

## 2. Luồng Dữ liệu Âm thanh (Decode → Ring → RT → Driver)

```text
[Tệp nhạc]
   │
   ▼
[Bộ giải mã: PcmDecoder / DsdDecoder]  (Luồng Decode - non-RT, bọc catch_unwind từng packet)
   │  - Đọc gói mẫu nguyên gốc (không qua float cho nguồn lossless)
   │  - Đóng gói sang khung ring (sample_packing)
   ▼
[rtrb::Producer<u8>] ══════ Hàng đợi vòng SPSC (tạo mới mỗi phiên open) ══════► [rtrb::Consumer<u8>]
                                                                                      │
                                                                                      ▼
                                                                    [rt_ring_reader] (Luồng RT)
                                                                      │  - Máy trạng thái: Priming → Streaming → Draining
                                                                      │  - Đóng marker DoP 0x05/0xFA (nếu ở chế độ DoP)
                                                                      │  - Chèn im lặng đúng mã hóa khi thiếu dữ liệu/drain
                                                                      ▼
                                                                    [Buffer của Driver (WASAPI / ASIO / FileOutput)]
                                                                      │  (chỉ commit sau khi ghi thành công)
                                                                      ▼
                                                                    [HashTap] (md5_native, md5_device_raw, silence_inside_data)
```

---

## 3. Hợp đồng `bitmusic-engine-core` (Chốt tại Phase 2)

### 3.1. Kiểu định dạng và Thương lượng (`format.rs`, `negotiate.rs`)

- `SourceKind`: `Pcm { bits }`, `Float { bits }`, `Lossy`, `Dsd { dsd_rate_hz }`.
- `SourceFormat::lossless()` chỉ trả `true` cho `Pcm` và `Dsd`.
- Thứ tự ứng viên `negotiate(&SourceFormat, &NegotiateCtx) -> Result<Vec<Candidate>, NegotiateError>`:
  - **PCM 16-bit:** `2B/16`, sau đó `4B/32` (căn trái, 2 byte thấp bằng `0x00`), `bit_perfect_possible = true`.
  - **PCM 24-bit:** `3B/24`, sau đó `4B/32` (căn trái, 1 byte thấp bằng `0x00`), `bit_perfect_possible = true`. **Tuyệt đối không bao giờ** sinh định dạng `container_bytes = 4, valid_bits = 24` (`24-in-32`).
  - **PCM 32-bit:** `4B/32`, `bit_perfect_possible = true`.
  - **Float / Lossy:** lượng tử hóa clamp (không dither) sang `4B/32`, sau đó `3B/24`; luôn đặt `bit_perfect_possible = false`.
  - **DSD:** ưu tiên `NativeDsd` (`1B/8` ở `dsd_rate_hz`, chỉ khi `backend == Asio` và `dsd_mode == Native`), sau đó DoP `3B/24` và `4B/32` ở `dsd_rate_hz / 16` khi `dop_enabled_for_device == true`. Nếu `dsd_rate_hz / 16 > 768_000` (DSD512+) mà không có ứng viên Native DSD → trả `Err(NegotiateError::DsdRateRequiresNativeAsio)`.
- `ring_frame_bytes(&DeviceFormat)` là nguồn duy nhất quy định kích thước frame trong ring:
  - `Encoding::Pcm`: `container_bytes * channels`
  - `Encoding::Dop`: `2 * channels` (luồng RT tự đóng gói marker `0x05`/`0xFA` và byte đệm `0x00` cho `4B/32`)
  - `Encoding::NativeDsd`: `1 * channels`

### 3.2. Trait `AudioOutput`, `OpenOptions`, `TapReport` và `OutputShared` (`output.rs`, `output_shared.rs`)

- Mỗi lần gọi `AudioOutput::open` bắt buộc cấp phát một `rtrb::RingBuffer<u8>` mới ở luồng non-RT (dung lượng ≈ 1 giây, làm tròn xuống bội số `ring_frame_bytes`). Nếu `open` thất bại (ví dụ lỗi thiết bị hoặc không mở được file dump ở `FileOutput`), trả lại `Consumer<u8>` qua `OpenFailure`.
- `OpenOptions { pub hash_tap: bool, pub native_bits: Option<u8> }`: truyền tường minh bit-depth gốc của nguồn PCM (`Some(16 | 24 | 32)`) vào `HashTap` khi mở phiên (không dùng biến toàn cục) để đưa container `4B/32` về đúng độ sâu gốc; nếu `None` thì mặc định dùng `DeviceFormat::valid_bits`.
- `TapReport::md5_device_raw`: MD5 đúng byte **dữ liệu** đã ghi vào driver (gồm marker DoP và byte đệm), không gồm im lặng do engine chèn. Chỉ commit period vào `HashTap` sau khi ghi ra driver/file thành công; nếu ghi lỗi thì tăng `OutputShared::write_failures` và bỏ qua commit period đó.
- `OutputShared` chỉ chứa đúng 15 trường nguyên tử:
  `session_generation`, `frames_played`, `data_frames`, `priming_frames`, `underruns`, `underrun_last_stream_frame`, `padding_violations`, `marker_violations`, `write_failures`, `flush_epoch_req`, `flush_epoch_ack`, `eos`, `drained`, `dsd_pause_silence`, và `error_code` (`DeviceInvalidated`, `DriverResetRequest`, `DriverOverload`, `RtStalled`).

### 3.3. Máy trạng thái Luồng Thời gian thực (`rt_ring_reader.rs`)

Luồng RT vận hành máy trạng thái 3 pha không cấp phát bộ nhớ, không khóa:

1. **`Priming`** (ngay sau `open` hoặc sau `flush`, trước frame dữ liệu đầu tiên):
   - Khi ring chưa đủ dữ liệu và `eos == false`: xuất im lặng theo mã hóa, cộng `priming_frames`, **không** tăng `underruns` và **không** tính `silence_inside_data`.
   - Khi có frame dữ liệu đầu tiên: chuyển sang `Streaming`.
2. **`Streaming`**:
   - Đọc nguyên frame từ ring (hỗ trợ cả trường hợp gói bị tách làm 2 lát cắt khi quay vòng ring).
   - Nếu thiếu frame khi `eos == false`: bù phần thiếu bằng im lặng đúng mã hóa, tăng `underruns += 1`, ghi `underrun_last_stream_frame`, và đánh dấu `silence_inside_data` trong `HashTap`.
   - Khi `eos == true` và ring cạn: chuyển sang `Draining`.
3. **`Draining`**:
   - Ghi đủ `N` chu kỳ (period) im lặng để xả sạch bộ đệm phần cứng (`N = 2`), sau đó đặt `drained = true`.
- **Giá trị byte im lặng theo mã hóa:**
  - `Encoding::Pcm`: `0x00`
  - `Encoding::Dop`: payload DSD `0x69` mỗi byte kèm marker luân phiên `0x05` / `0xFA` theo từng frame
  - `Encoding::NativeDsd`: `0x69`

### 3.4. Giao thức Seek / Flush / Drain (`pipeline_session.rs`, `rt_ring_reader.rs`)

1. Luồng điều khiển đặt cờ dừng và yêu cầu luồng decode tạm dừng tại ranh giới packet gần nhất (không đẩy frame dở dang vào ring) rồi chờ xác nhận từ luồng decode.
2. Luồng điều khiển xóa `eos`/`drained` và tăng `flush_epoch_req = e`.
3. Luồng RT (kể cả khi backend đang ở trạng thái `stop`, thức dậy định kỳ) phát hiện `flush_epoch_req != last_flush_epoch`, xả toàn bộ byte còn trong ring, gọi `tap.reset()` để mở phân đoạn băm mới, đưa máy trạng thái về `Priming`, và ghi `flush_epoch_ack = e` trong `≤ 100 ms`.
4. Nếu quá `500 ms` không nhận được `flush_epoch_ack == e`, luồng điều khiển bật cờ `OutputErrorFlags::RtStalled` trong `error_code` và trả `Err(OutputError::RtStalled)`. Khi nhận được ack, luồng decode thực hiện seek chính xác tới mẫu (`required_ts - actual_ts` frame đầu của packet sau seek bị bỏ qua) rồi tiếp tục đẩy dữ liệu mới vào ring.

### 3.5. Hai Oracle MD5 Độc lập (`test-fixtures`, `hash_tap.rs`)

Để chứng minh đường dữ liệu lossless là bit-perfect mà không rơi vào lỗi tự kiểm chứng chéo giữa packer và tap:
1. **Oracle 1 (PRNG trực tiếp):** `compute_native_pcm_md5` băm trực tiếp mảng mẫu số nguyên sinh từ `SplitMix64` theo độ sâu bit gốc (16/24/32-bit little-endian), hoàn toàn độc lập với `sample_packing` và `HashTap`.
2. **Oracle 2 (libFLAC chính thức):** Tệp WAV được mã hóa bằng nhị phân `flac` 1.5.0 chính thức (`--lax --verify -8`); chữ ký MD5 16 byte trong khối `STREAMINFO` do libFLAC ghi được đọc trực tiếp từ header tệp `.flac` và kiểm tra chéo với `AudioDecoderOptions::verify = true` của Symphonia.
3. **Golden Byte Vectors:** Các bài test đơn vị trong `sample_packing.rs` đối chiếu trực tiếp đầu ra của packer với các mảng byte viết tay cho từng container (`2B/16`, `3B/24`, `4B/32`).

---

## 4. Ranh giới Độc lập Nền tảng của `bitmusic-engine-core`

- `bitmusic-engine-core` không phụ thuộc vào `windows`, `wasapi` hay bất kỳ API hệ điều hành đặc thù nào.
- Mọi khác biệt phần cứng được trừu tượng hóa phía sau trait `AudioOutput` và bộ thương lượng định dạng `negotiate()`.
- Job CI `core-portability` biên dịch và chạy toàn bộ bài kiểm thử của `bitmusic-engine-core` và `bitmusic-test-fixtures` trên `ubuntu-latest` ở mỗi lần đẩy mã để ngăn chặn rò rỉ kiểu Windows vào lõi engine.
