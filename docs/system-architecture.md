# Kiến trúc Hệ thống (System Architecture)

Tài liệu này mô tả cấu trúc Cargo workspace, đồ thị phụ thuộc giữa các crate, luồng dữ liệu âm thanh từ tệp nguồn tới bộ đệm phần cứng, và các ranh giới bất biến của **8bitMusic**.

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
| `bitmusic-engine-core` | `lib` | Mọi OS (Windows, Linux, macOS) | Kiểu định dạng (`SourceFormat`, `DeviceFormat`), thương lượng định dạng (`negotiate`), đóng gói mẫu (`sample_packing`), giải mã (`PcmDecoder`, DSF/DFF), máy trạng thái vòng đọc RT (`rt_ring_reader`), kiểm chứng băm (`HashTap`), trait `AudioOutput`, `OutputShared`, `FileOutput`/`NullOutput`. |
| `bitmusic-output-wasapi` | `lib` | `cfg(windows)` | Triển khai `AudioOutput` qua Windows WASAPI Exclusive event-driven (crate `wasapi` + `windows`). |
| `bitmusic-output-asio` | `lib` | `cfg(windows)` | Triển khai `AudioOutput` qua vtable COM `IASIO` tự viết (PCM `Int32LSB`, DoP và Native DSD `DSDInt8MSB1` qua `ASIOFuture`). |
| `bitmusic-library` | `lib` | Mọi OS | Quét thư mục (`walkdir`), đọc thẻ siêu dữ liệu (`lofty` + parser DSF/DFF + `id3`), lưu trữ SQLite + tìm kiếm FTS5 (`rusqlite`), quản lý và xuất nhập playlist M3U8. |
| `bitmusic-test-fixtures` | `lib` | Mọi OS | Bộ sinh PRNG xác định (`splitmix64`), ghi WAV/AIFF, gọi `flac` CLI, bộ tạo tín hiệu an toàn phần cứng `hw_safe_signal()` (đỉnh ≤ -40 dBFS). |
| `bitmusic-hw-probe` | `bin` | Mọi OS (backend thực tế theo OS) | Công cụ CLI dò khả năng phần cứng (tần số lấy mẫu, độ sâu bit, dải volume) và phát thử an toàn. |
| `bitmusic-app` | `bin` | Desktop (Tauri 2) | Quản lý trạng thái ứng dụng, cầu nối IPC (`Channel` cho tiến độ 10 Hz, `Command`/`Event` cho điều khiển) và giao diện Svelte 5. |

---

## 2. Luồng Dữ liệu Âm thanh (Decode → Ring → RT → Driver)

```text
[Tệp nhạc]
   │
   ▼
[Bộ giải mã: PcmDecoder / DsdDecoder]  (Luồng Decode - non-RT)
   │  - Đọc gói mẫu nguyên gốc (không qua float cho nguồn lossless)
   │  - Đóng gói sang khung ring (sample_packing)
   ▼
[rtrb::Producer<u8>] ══════ Hàng đợi vòng SPSC (tạo mới mỗi phiên open) ══════► [rtrb::Consumer<u8>]
                                                                                      │
                                                                                      ▼
                                                                    [rt_ring_reader] (Luồng RT)
                                                                      │  - Máy trạng thái: Priming → Streaming → Draining
                                                                      │  - Đóng marker DoP (nếu ở chế độ DoP)
                                                                      │  - Chèn im lặng đúng mã hóa khi thiếu dữ liệu/drain
                                                                      ▼
                                                                    [Buffer của Driver (WASAPI / ASIO / FileOutput)]
                                                                      │  (sau khi ghi thành công)
                                                                      ▼
                                                                    [HashTap] (md5_native, md5_device_raw, silence_inside_data)
```

---

## 3. Quy tắc Thời gian thực (Real-Time Rules) và Đồng bộ hóa

1. **Không cấp phát, không khóa trên luồng RT:**
   - Luồng RT tuyệt đối không gọi `malloc`/`free`, không dùng `Mutex`/`RwLock`, không gọi hệ thống tệp hay IPC.
   - Mọi bộ đệm trung gian (scratch buffer) và hàng đợi vòng `rtrb::RingBuffer<u8>` được cấp phát sẵn một lần trên luồng điều khiển khi `open()`.
2. **Chia sẻ trạng thái qua biến nguyên tử (`OutputShared`):**
   - `OutputShared` chỉ chứa các trường `AtomicU64`/`AtomicU32`/`AtomicBool` (số frame đã phát, số lần underrun, cờ `eos`, `drained`, bộ đếm `flush_epoch_req`/`flush_epoch_ack`, mã lỗi bitflags).
3. **Kiểm chứng Băm (`HashTap`):**
   - `HashTap` chỉ được sở hữu bởi luồng RT trong suốt phiên phát và chỉ được thu hoạch kết quả (`TapReport`) trong `close()` sau khi luồng RT đã dừng hoàn toàn.
   - Lưu đồng thời `md5_native` (khôi phục về độ sâu bit gốc để đối chiếu trực tiếp với MD5 `STREAMINFO` của FLAC) và `md5_device_raw` (byte thực tế gửi xuống driver, kèm kiểm tra byte đệm bằng 0 và tính luân phiên của marker DoP).

---

## 4. Ranh giới Độc lập Nền tảng của `bitmusic-engine-core`

- `bitmusic-engine-core` không phụ thuộc vào `windows`, `wasapi` hay bất kỳ API hệ điều hành đặc thù nào.
- Mọi khác biệt phần cứng được trừu tượng hóa phía sau trait `AudioOutput` và bộ thương lượng định dạng `negotiate()`.
- Job CI `core-portability` biên dịch và chạy toàn bộ bài kiểm thử của `bitmusic-engine-core` và `bitmusic-test-fixtures` trên `ubuntu-latest` ở mỗi lần đẩy mã để ngăn chặn rò rỉ kiểu Windows vào lõi engine.
