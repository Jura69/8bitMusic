# Kiến trúc Hệ thống (System Architecture)

Tài liệu này mô tả cấu trúc Cargo workspace, đồ thị phụ thuộc giữa các crate, luồng dữ liệu âm thanh từ tệp nguồn tới bộ đệm phần cứng, hợp đồng `bitmusic-engine-core` đã chốt ở Phase 2, mô hình COM/luồng RT của `bitmusic-output-wasapi` (Phase 3), kiến trúc điều khiển vận chuyển và phát nối liền không khe hở (`Player` & Gapless, Phase 4), và các ranh giới bất biến của **8bitMusic**.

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
| `bitmusic-engine-core` | `lib` | Mọi OS (Windows, Linux, macOS) | Kiểu định dạng (`SourceFormat`, `DeviceFormat`), thương lượng định dạng (`negotiate`), đóng gói mẫu (`sample_packing`), giải mã & đo thông số luồng thật (`PcmDecoder`, `source_spec`, DSF/DFF), máy trạng thái vòng đọc RT (`rt_ring_reader`), kiểm chứng băm (`HashTap`), trait `AudioOutput`, `OutputShared`, `FileOutput`/`NullOutput`, `PipelineSession`. |
| `bitmusic-output-wasapi` | `lib` | `cfg(windows)` | Triển khai `AudioOutput` qua Windows WASAPI Exclusive event-driven (crate `wasapi` 0.26 + `windows` 0.62). |
| `bitmusic-output-asio` | `lib` | `cfg(windows)` | Triển khai `AudioOutput` qua vtable COM `IASIO` tự viết (PCM `Int32LSB`, DoP và Native DSD `DSDInt8MSB1` qua `ASIOFuture`). |
| `bitmusic-library` | `lib` | Mọi OS | Quét thư mục (`walkdir`), đọc thẻ siêu dữ liệu (`lofty` + parser DSF/DFF + `id3`), lưu trữ SQLite + tìm kiếm FTS5 (`rusqlite`), quản lý và xuất nhập playlist M3U8. |
| `bitmusic-test-fixtures` | `lib` | Mọi OS | Bộ sinh PRNG xác định (`SplitMix64`), ghi WAV/AIFF, gọi `flac` CLI chính thức, cache fixture nguyên tử, bộ tạo tín hiệu an toàn phần cứng `hw_safe_signal()` (đỉnh ≤ -40 dBFS). |
| `bitmusic-hw-probe` | `bin` | Mọi OS (backend thực tế theo OS) | Công cụ CLI dò khả năng phần cứng (`list`, `wasapi-formats`, `play`), đo thông số thật (`analyze_source`) và bảo vệ thính giác (`loudness_guard` chặn đỉnh > -40 dBFS). |
| `bitmusic-arch-guard` | `lib` (test-only) | Mọi OS | Luật kiến trúc tất định: zone, tầng crate, token cấm, an toàn thính giác, đăng ký command, cấu hình lint, cấm comment trong mã nguồn (`no_comments`, `docs/code-standards.md` §1.1) (`architecture.toml`). |
| `bitmusic-app` | `bin` | Desktop (Tauri 2) | Quản lý trạng thái ứng dụng, cầu nối IPC (`Channel` cho tiến độ 10 Hz, `Command`/`Event` cho điều khiển) và giao diện Svelte 5. |


### Tầng crate và zone (luật cứng, kiểm bởi arch-guard)

Nguồn chân lý máy đọc: [`crates/arch-guard/architecture.toml`](../crates/arch-guard/architecture.toml), kiểm bằng `cargo test -p bitmusic-arch-guard --locked` (CI Windows + Linux). Crate chỉ phụ thuộc tầng thấp hơn; crate `dev` chỉ là dev-dependency; `engine-core` chỉ dùng `md-5`, `rtrb`, `symphonia`.

```text
L2   bitmusic-app, bitmusic-hw-probe              composition root, forbid(unsafe)
L1   bitmusic-output-wasapi, bitmusic-output-asio adapter Windows, unsafe có // SAFETY:
L1   bitmusic-library (+ bitmusic-spectral)       portable, forbid(unsafe)
L0   bitmusic-engine-core                         portable, forbid(unsafe)
dev  bitmusic-test-fixtures, bitmusic-arch-guard  chỉ dev-dependency
```

Trong mỗi crate, **thư mục = zone**; một file chỉ được dùng zone có rank thấp hơn hoặc chính zone của nó (`module_layering`). Crate root chỉ là facade giữ đường module công khai cũ (`pub use <zone>::<module>`), code nội bộ phải dùng đường zone.

| Crate | Zone (rank tăng dần) | Luật riêng |
|---|---|---|
| `engine-core` | `contract` < `codec` < `lossy` < `rt` < `decode` (+`decode/dsd`) < `session` < `playback` | `contract` protected; `codec`/`rt`/`decode`/`session` cấm float (`float_arithmetic` + `lossless_no_float`); `rt` deny alloc/lock/I-O/panic/index; chỉ `decode/symphonia_buffer_pack.rs` gọi `lossy`; `decode` bọc mỗi packet trong `catch_unwind` |
| `output-wasapi` | `rt` < `control` < `shared` | `rt` = vòng render; shared mode chỉ trong `shared/shared_output.rs`, `shared/shared_render_loop.rs` |
| `output-asio` | `ffi` < `rt` < `control` < `testing` | `rt` = callback + slot RT (static chỉ thấy trong `rt/`); `testing` (fake driver) sau feature `fake-driver` |
| `library` | `store` < {`cover`, `query`} < `scan` < `playlist` | DDL/migration chỉ trong `store` |
| `app/src-tauri` | `settings` < `wire` < {`bridge`, `protocol`} < `commands` | chỉ `bridge` import `bitmusic_output_*`; mỗi command có đủ 5 nơi đăng ký |
| `app/src` (frontend) | `lib/api` → `lib/stores` → `lib/components` | ESLint: chỉ `lib/api` gọi Tauri; không import ngược chiều |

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

### 3.1. Kiểu định dạng và Thương lượng (`contract/format.rs`, `contract/negotiate.rs`)

- `SourceKind`: `Pcm { bits }` (`bits` = độ rộng mẫu thật do decoder phát ra, hợp lệ `1..=32`), `Float { bits }`, `Lossy`, `Dsd { dsd_rate_hz }`.
- `SourceFormat::lossless()` chỉ trả `true` cho `Pcm` và `Dsd`.
- `NegotiateError`: `DsdRateRequiresNativeAsio`, `DopNotEnabledForDevice`, `UnsupportedChannelCount`, `UnsupportedBitDepth { bits: u8 }` (khi `bits == 0 || bits > 32`, được kiểm tra trước kênh).
- Thứ tự ứng viên `negotiate(&SourceFormat, &NegotiateCtx) -> Result<Vec<Candidate>, NegotiateError>`:
  - **PCM `1..=16` bit (gồm 8-bit, 12-bit, 16-bit):** `[2B/16, 4B/32, 4B/24]` (căn trái trong container, các bit thấp đệm `0`), `bit_perfect_possible = true`.
  - **PCM `17..=24` bit (gồm 20-bit, 24-bit):** `[3B/24, 4B/32, 4B/24]` (căn trái trong container, các bit thấp đệm `0`), `bit_perfect_possible = true`. Ứng viên `4B/24` (`container_bytes = 4, valid_bits = 24`, `24-in-32` căn trái với byte thấp `= 0x00`) luôn đứng cuối danh sách để các DAC chấp nhận `3B/24` hoặc `4B/32` (như SHANLING ONIX Alpha XI1) giữ nguyên lựa chọn như v0.1, đồng thời hỗ trợ các chip HDA onboard (Realtek) chỉ nhận `24-in-32`.
  - **PCM `25..=32` bit:** `[4B/32]`, `bit_perfect_possible = true` (không bao giờ hạ xuống `4B/24`).
  - **Float / Lossy:** lượng tử hóa clamp (không dither) sang `4B/32`, sau đó `3B/24`; luôn đặt `bit_perfect_possible = false`.
  - **DSD:** ưu tiên `NativeDsd` (`1B/8` ở `dsd_rate_hz`, chỉ khi `backend == Asio` và `dsd_mode == Native`), sau đó DoP `[3B/24, 4B/32, 4B/24]` ở `dsd_rate_hz / 16` khi `dop_enabled_for_device == true`. Nếu `dsd_rate_hz / 16 > 768_000` (DSD512+) mà không có ứng viên Native DSD → trả `Err(NegotiateError::DsdRateRequiresNativeAsio)`.
- WAV 8-bit là unsigned (`0..=255`, điểm giữa `128`): được chuyển sang có dấu chuẩn (`u8 - 128 -> i8`) rồi căn trái trong `i32` (`<< 24`); AIFF 8-bit là signed `i8` căn trái (`<< 24`).
- `ring_frame_bytes(&DeviceFormat)` là nguồn duy nhất quy định kích thước frame trong ring:
  - `Encoding::Pcm`: `container_bytes * channels`
  - `Encoding::Dop`: `2 * channels` (luồng RT tự đóng gói marker `0x05`/`0xFA` và byte đệm `0x00` cho `4B/32`)
  - `Encoding::NativeDsd`: `1 * channels`

### 3.2. Trait `AudioOutput`, `OpenOptions`, `TapReport` và `OutputShared` (`contract/output.rs`, `contract/output_shared.rs`)

- `AudioOutput::lossy_transport()` và `AudioOutput::device_is_wrapper()` (mặc định `false`): `WasapiExclusiveOutput` trả `lossy_transport = true` khi endpoint là Bluetooth; `AsioOutput` trả `device_is_wrapper = true` cho driver wrapper (cache bằng `OnceLock`); `AppAudioOutput` ủy quyền xuống backend đang chọn. Hai cờ được đọc **một lần** khi mở phiên (`start_track_in_new_session` → `TrackBoundaries::set_device_flags`, `playback/track_boundaries_device_flags.rs`) và đi vào `BitPerfectInput { lossy_transport, unverified_asio_wrapper }`; `evaluate_bit_perfect_status` là nơi duy nhất thêm `LossyTransport` / `UnverifiedAsioWrapper`, nên snapshot, event `BitPerfectChanged`, chuyển bài gapless và EOF đều nhất quán. `NegotiateCtx.device_is_wrapper` lấy từ `device_is_wrapper()`. Mock `ExclusiveEndpoint` chỉ biên dịch khi bật feature `mock-endpoint` (dev-dependency của chính crate, không bao giờ bật trong app hay probe).
- Mỗi lần gọi `AudioOutput::open` bắt buộc cấp phát một `rtrb::RingBuffer<u8>` mới ở luồng non-RT (dung lượng ≈ 1 giây, làm tròn xuống bội số `ring_frame_bytes`). Nếu `open` thất bại (ví dụ lỗi thiết bị hoặc không mở được file dump ở `FileOutput`), trả lại `Consumer<u8>` qua `OpenFailure`.
- `OpenOptions { pub hash_tap: bool, pub native_bits: Option<u8> }`: truyền tường minh bit-depth gốc của nguồn PCM (`1..=32`) vào `HashTap` khi mở phiên (không dùng biến toàn cục); nếu `None` thì mặc định dùng `DeviceFormat::valid_bits`.
- `HashTap` (`rt/hash_tap.rs`):
  - `md5_native`: băm theo đúng quy ước `STREAMINFO` của FLAC — mỗi mẫu có dấu, căn phải bằng dịch phải số học `container_bits - bits`, trích `ceil(bits / 8)` byte little-endian interleaved (xử lý theo lô trên mảng tĩnh stack, không cấp phát heap).
  - `padding_violations`: đếm mọi mẫu có bất kỳ bit đệm thấp nào (`container_bits - bits` bit thấp) khác `0`, áp dụng cho cả container `2B/16`, `3B/24` và `4B/32` khi `bits` không chia hết cho 8 (như `12-in-16`, `8-in-16`, `20-in-24`, `20-in-32`).
  - `md5_device_raw`: MD5 đúng byte **dữ liệu** đã ghi vào driver (gồm marker DoP và byte đệm), không gồm im lặng do engine chèn. Chỉ commit period vào `HashTap` sau khi ghi ra driver/file thành công; nếu ghi lỗi thì tăng `OutputShared::write_failures` và bỏ qua commit period đó.
- `OutputShared` chỉ chứa đúng 15 trường nguyên tử:
  `session_generation`, `frames_played`, `data_frames`, `priming_frames`, `underruns`, `underrun_last_stream_frame`, `padding_violations`, `marker_violations`, `write_failures`, `flush_epoch_req`, `flush_epoch_ack`, `eos`, `drained`, `dsd_pause_silence`, và `error_code` (`DeviceInvalidated = 1 << 0`, `DriverResetRequest = 1 << 1`, `DriverOverload = 1 << 2`, `RtStalled = 1 << 3`, `EventsNotFiring = 1 << 4`).
- `OutputError` phân biệt rõ các lỗi mở/vận hành phần cứng độc quyền: `DeviceInUse`, `ExclusiveDisabled` (`AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED`), `ServiceUnavailable` (`AUDCLNT_E_SERVICE_NOT_RUNNING`), `DriverRejected { hresult: i32 }`, `EventsNotFiring`, `DeviceInvalidated`, `FormatNotSupported(DeviceFormat)`, `VolumeLocked`, `DriverResetRequest`, `DriverResetLoop`, `DriverOverload`, `RtStalled`, `AsioFloatOnly` (driver ASIO chỉ có `Float32LSB`/`Float64LSB`), `NegotiationFailed(NegotiateError)` (lỗi `negotiate` giữ kiểu, ví dụ `DsdRequiresExclusive`, để app phân nhóm qua `map_incompat`), `DecodeError`, `DecodePanic`, `IoError`, `InvalidState`, `Unsupported`, `BackendError`. Test của app bật `fake-driver` (ASIO) và `mock-endpoint` (WASAPI) chỉ qua `[dev-dependencies]`; bản build thật không chứa mock.

### 3.3. Đo Thông số Kỹ thuật từ Luồng Thật (`decode/source_spec.rs`, `decode/source_spec_accumulator.rs`, `decode/source_codec_kind.rs`, `decode/pcm_decoder.rs`)

- Không bao giờ dùng giá trị mặc định đoán mò (`unwrap_or(16)` / `unwrap_or(32)`) khi phân loại codec: nếu `AudioCodecParameters` thiếu thông số thì đọc từ buffer giải mã đầu tiên; vẫn thiếu thì trả `Err(OutputError::DecodeError)`.
- `SourceCodecKind`: `Flac`, `Alac`, `Pcm` (PCM số nguyên), `IeeeFloat`, `Mp3` (gồm MP1/MP2), `Aac`, `Vorbis`, `Dsd`, `Other` (codec khác; `classify_codec` vẫn quyết định có giải mã được hay không) (`decode/source_codec_kind.rs`, độc lập nền tảng).
- `MeasuredSpec { format: SourceFormat, codec: SourceCodecKind, effective_bits: Option<u8>, total_frames: u64, mismatches: Vec<SpecMismatch> }`:
  - `analyze_source(path: &Path) -> Result<MeasuredSpec, OutputError>`: giải mã toàn bộ luồng (không phát, không qua float cho nguồn lossless) để đo `total_frames` thật, `codec: SourceCodecKind` thật từ `CodecType`, `effective_bits` (`Some(1..=32)` cho PCM khác im lặng, `None` nếu toàn im lặng hoặc nguồn Float/Lossy/DSD), và ghi nhận mọi sai lệch `SpecMismatch { field: SpecField, declared: u64, measured: u64 }` (`SampleRate`, `Channels`, `BitsPerSample`, `TotalFrames`). Với container CAF nén ALAC (nơi `desc.bits_per_channel == 0`), bit-depth thật được đọc từ magic cookie `kuki` của ALAC và bỏ qua `bits_per_sample == 0` khi đối chiếu `SpecMismatch`.
  - `PcmDecoder::measured(&self) -> MeasuredSpec`: đo tăng dần trong lúc phát và hoàn chỉnh khi giải mã tới EOF.
  - Với codec PCM số nguyên word cố định (WAV/AIFF/CAF PCM, mọi `CODEC_ID_PCM_*`), `SourceKind::Pcm.bits` dùng để phát và băm **luôn** bằng độ rộng word (`codec_word_bits`), không phụ thuộc `wValidBitsPerSample`/`COMM.sampleSize` khai báo hay nội dung packet; FLAC/ALAC (kể cả trong `.m4a` và `.caf`) giữ `bps` mã hóa của luồng. Trường "valid bits" khai báo chỉ dùng để đối chiếu: khi `effective_bits` đo trên toàn bộ tệp lớn hơn số khai báo thì ghi nhận `SpecMismatch { field: SpecField::BitsPerSample, declared, measured: effective }`.
- **Bảng Định dạng & Codec Hỗ trợ (`SUPPORTED_EXTENSIONS`):**

| Đuôi tệp | Container / Demuxer | Codec hỗ trợ (`SourceCodecKind`) | Nhãn `TrackRow.codec` | Đường dữ liệu & Huy hiệu |
|---|---|---|---|---|
| `.flac` | FLAC / Ogg | `Flac` | `"FLAC"` | Nguyên gốc (lossless integer), bit-perfect |
| `.m4a`, `.alac` | ISO/MP4 (`isomp4`) | `Alac`, `Aac` | `"ALAC"` / `"AAC"` | ALAC: lossless integer bit-perfect; AAC: lượng tử hóa `i32` (`LossySource`) |
| `.wav` | RIFF WAVE (`wav`) | `Pcm`, `IeeeFloat` | `"WAV"` | PCM integer: lossless bit-perfect; IEEE float: lượng tử hóa `i32` (`FloatSource`) |
| `.aif`, `.aiff` | AIFF (`aiff`) | `Pcm`, `IeeeFloat` | `"AIFF"` | PCM integer: lossless bit-perfect; IEEE float: lượng tử hóa `i32` (`FloatSource`) |
| `.mp3` | MPEG Audio (`mp3`) | `Mp3` | `"MP3"` | Lượng tử hóa `i32`, `NotBitPerfectReason::LossySource` |
| `.aac` | ADTS / ISO/MP4 | `Aac` | `"AAC"` | Lượng tử hóa `i32`, `NotBitPerfectReason::LossySource` |
| `.ogg`, `.oga` | Ogg (`ogg`) | `Vorbis` (hoặc `Flac` trong Ogg) | `"OGG Vorbis"` (hoặc `"FLAC"`) | Vorbis: lượng tử hóa `i32`, `NotBitPerfectReason::LossySource`; codec lạ (Opus...) trả `DecodeError` rõ ràng |
| `.caf` | Apple Core Audio Format (`caf`) | `Alac`, `Pcm`, `IeeeFloat` | `"CAF ALAC"` / `"CAF PCM"` (codec khác trong CAF, ví dụ AAC, mang nhãn của codec) | ALAC & PCM integer: lossless integer bit-perfect; float: lượng tử hóa `i32` (`FloatSource`) |
| `.dsf`, `.dff` | Sony DSF / Philips DSDIFF | `Dsd` | `"DSF"` / `"DFF"` | DSD nguyên bản (`NativeDsd` ASIO hoặc DoP khi opt-in), bit-perfect |

### 3.4. Máy trạng thái Luồng Thời gian thực (`rt/rt_ring_reader.rs`)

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

### 3.5. Giao thức Seek / Flush / Drain (`session/pipeline_session.rs`, `rt/rt_ring_reader.rs`)

1. Luồng điều khiển đặt cờ dừng và yêu cầu luồng decode tạm dừng tại ranh giới packet gần nhất (không đẩy frame dở dang vào ring) rồi chờ xác nhận từ luồng decode.
2. Luồng điều khiển xóa `eos`/`drained` và tăng `flush_epoch_req = e`.
3. Luồng RT (kể cả khi backend đang ở trạng thái `stop`, thức dậy định kỳ) phát hiện `flush_epoch_req != last_flush_epoch`, xả toàn bộ byte còn trong ring, gọi `tap.reset()` để mở phân đoạn băm mới, đưa máy trạng thái về `Priming`, và ghi `flush_epoch_ack = e` trong `≤ 100 ms`.
4. Nếu quá `500 ms` không nhận được `flush_epoch_ack == e`, luồng điều khiển bật cờ `OutputErrorFlags::RtStalled` trong `error_code` và trả `Err(OutputError::RtStalled)`. Khi nhận được ack, luồng decode thực hiện seek chính xác tới mẫu (`required_ts - actual_ts` frame đầu của packet sau seek bị bỏ qua) rồi tiếp tục đẩy dữ liệu mới vào ring.

### 3.6. Hai Oracle MD5 Độc lập (`test-fixtures`, `rt/hash_tap.rs`)

Để chứng minh đường dữ liệu lossless là bit-perfect mà không rơi vào lỗi tự kiểm chứng chéo giữa packer và tap:
1. **Oracle 1 (PRNG trực tiếp):** `compute_native_pcm_md5` băm trực tiếp mảng mẫu số nguyên sinh từ `SplitMix64` theo độ sâu bit gốc (16/24/32-bit little-endian), hoàn toàn độc lập với `sample_packing` và `HashTap`.
2. **Oracle 2 (libFLAC chính thức):** Tệp WAV được mã hóa bằng nhị phân `flac` 1.5.0 chính thức (`--lax --verify -8`); chữ ký MD5 16 byte trong khối `STREAMINFO` do libFLAC ghi được đọc trực tiếp từ header tệp `.flac` và kiểm tra chéo với `AudioDecoderOptions::verify = true` của Symphonia.
3. **Golden Byte Vectors:** Các bài test đơn vị trong `codec/sample_packing.rs` đối chiếu trực tiếp đầu ra của packer với các mảng byte viết tay cho từng container (`2B/16`, `3B/24`, `4B/32`).

---

## 4. Backend WASAPI Exclusive & Mô hình COM / Luồng RT (`bitmusic-output-wasapi`, Phase 3)

### 4.1. Tính chất `!Send` của `IAudioClient` và Thiết kế Sở hữu trên Luồng RT

Trong crate `wasapi` 0.26.0 (dựa trên `windows` 0.62.2), `wasapi::IAudioClient`, `wasapi::AudioClient`, `wasapi::AudioRenderClient` và `wasapi::Handle` đều bọc con trỏ COM `windows_core::IUnknown(NonNull<c_void>)` hoặc `HANDLE` nguyên thủy nên **`!Send` và `!Sync`**. Do đó:

- **Kiểm tra COM Apartment ở luồng gọi (`ensure_mta`):** Trước khi mở phiên, `ensure_mta()` gọi `wasapi::initialize_mta()` (`CoInitializeEx(None, COINIT_MULTITHREADED)`). Nếu luồng gọi đang ở STA (ví dụ luồng UI Tauri hoặc test STA) làm COM trả `RPC_E_CHANGED_MODE` (`0x80010106`), `open()` lập tức trả `Err(OpenFailure { error: OutputError::InvalidState("WrongComApartment"), consumer })`, bảo toàn nguyên vẹn `rtrb::Consumer<u8>`. Nếu trả `S_FALSE` (đã ở MTA trước đó), gọi `wasapi::deinitialize()` để cân bằng bộ đếm tham chiếu.
- **Khởi tạo trực tiếp trên luồng RT (`bitmusic-wasapi-rt`):** `WasapiExclusiveOutput::open()` sinh luồng `bitmusic-wasapi-rt` ngay lúc `open()` và dùng kênh đồng bộ 1-shot `mpsc::sync_channel(1)` để bắt tay trước khi vòng lặp RT bắt đầu:
  1. Luồng `bitmusic-wasapi-rt` gọi `ensure_mta()`, mở `IMMDevice` (`open_render_device`), truy vấn `IAudioEndpointVolume` (`query_endpoint_volume`, khóa cứng volume ở 100% / 0 dB với `VolumeLockReason::RangeTooNarrow` khi dải dB `< 20 dB`, như `0,25 dB` trên ONIX XI1).
  2. Kiểm tra định dạng qua `probe_endpoint_exclusive_format` (`control/exclusive_format.rs`): gọi `IAudioClient::IsFormatSupported` trực tiếp và giữ nguyên `HRESULT` gốc (`DeviceInvalidated`, `ServiceUnavailable`, `ExclusiveDisabled`, `DeviceInUse`), chỉ thử quirk `to_waveformatex` (cho 16-bit ≤ 2 kênh, không bao giờ áp cho `24-in-32`) và `make_channelmasks` khi lỗi là `AUDCLNT_E_UNSUPPORTED_FORMAT` / `E_INVALIDARG`. Khởi tạo qua `open_exclusive_with_retry` (`control/exclusive_open_retry.rs`): thử lại 1 lần với frame căn chỉnh 128 byte khi gặp `AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED`, thử lại 1 lần với `default_period` khi gặp `AUDCLNT_E_INVALID_DEVICE_PERIOD` / `AUDCLNT_E_BUFFER_SIZE_ERROR` / `AUDCLNT_E_BUFDURATION_PERIOD_NOT_EQUAL`, và thử lại tối đa 3 lần với backoff `1 ms -> 10 ms -> 100 ms` khi gặp `AUDCLNT_E_DEVICE_IN_USE` trước khi trả `OutputError::DeviceInUse`.
  3. Lấy `IAudioClock` một lần lúc khởi tạo (`client.get_audioclock()`, giữ trong `RtSession::clock`), cấp phát trước `scratch: Vec<u8>` đúng bằng `period_frames * device_frame_bytes` và khởi tạo `HashTap::with_native_bits(format, native_bits)` **trước** khi gửi `Ok(vol_caps)` qua `open_tx` về luồng điều khiển. Nếu bất kỳ bước nào lỗi, trả `Err(OpenFailure { error, consumer })` về `open()`.
- **Vòng lặp RT không cấp phát & Watchdog sự kiện (`rt/render_loop.rs`, `rt/events_watchdog.rs`):** Sau khi bắt tay `open()`, luồng `bitmusic-wasapi-rt` đăng ký MMCSS `"Pro Audio"` (`AvSetMmThreadCharacteristicsW`), giữ trạng thái `Priming` tới khi ring có tối thiểu 1 period dữ liệu, chỉ commit period vào `HashTap` sau khi `write_to_device` trả `Ok(())`, và thức dậy định kỳ ngay cả khi `stop()` để xử lý `flush_epoch_req` trong `≤ 100 ms`. Sau `start_stream()`, `EventsWatchdog` đặt cửa sổ ân hạn 2 giây (`FIRST_EVENT_GRACE_MS = 2000`) cho sự kiện buffer đầu tiên: nếu quá 2 giây chưa có event mà vị trí `IAudioClock::GetPosition` đã tăng thì đặt `OutputErrorFlags::EventsNotFiring` (trên `Player::poll_rt_errors` chuyển thẳng sang `PlayerState::Error` với `OutputError::EventsNotFiring` mà không gọi `recover_session`); nếu clock đứng yên thì đặt `OutputErrorFlags::RtStalled`. Sau khi đã nhận được event đầu tiên, giữ nguyên ngưỡng stall `3` lần timeout liên tiếp.
- **Phát hiện Endpoint Bluetooth (`control/endpoint_transport_kind.rs`) & Seam Kiểm thử (`control/exclusive_endpoint_seam.rs`, `control/mock_exclusive_endpoint.rs`):** Đọc `PKEY_Device_EnumeratorName` (`{a45c254e-df1c-4efd-8020-67d146a850e0}, pid 24`) và `PKEY_Device_InstanceId` trên luồng điều khiển (không bao giờ gọi trong RT) để nhận diện enumerator `"BTHENUM"` / `"BTHLEDevice"`, phân loại `EndpointTransportKind::BluetoothLossy` và gắn `NotBitPerfectReason::LossyTransport` (`"LOSSY_TRANSPORT"`) ngay cả khi Exclusive mở thành công (không chặn phát nhạc; **chưa kiểm thực tế trên tai nghe Bluetooth**, đã kiểm qua mock trong `compat_mock_cases.rs`).
- **WASAPI Shared Tường minh theo Thiết bị (`shared/shared_output.rs`, `shared/shared_render_loop.rs`, v0.2 Phase 7):**
  - Được bảo vệ bởi rule `shared_mode_confined` của `bitmusic-arch-guard`: các token shared (`EventsShared`, `autoconvert`, `AUTOCONVERTPCM`, `SRC_DEFAULT_QUALITY`, ...) chỉ được phép xuất hiện trong đúng 2 file `crates/output-wasapi/src/shared/{shared_output.rs,shared_render_loop.rs}`.
  - Khi người dùng chủ động bật Shared cho một thiết bị cụ thể (`AppSettings.shared_devices`), `WasapiSharedOutput` mở luồng `StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 }` với mẫu PCM số nguyên gốc (`S16`, `S24 (3,24)/(4,24)`, `S32`) đúng tần số/số kênh của tệp nguồn (engine tuyệt đối không sinh `f32`; mọi chuyển đổi do Windows audio engine đảm nhiệm). Huy hiệu luôn báo `NotBitPerfectReason::NonExclusiveBackend` (`"WASAPI Shared — Không bit-perfect"`).
  - **Chặn DSD hai lớp:** (1) `negotiate` trả `NegotiateError::DsdRequiresExclusive` trước khi mở thiết bị khi `ctx.backend == BackendKind::WasapiShared` (bỏ qua `is_known_dop_device`); (2) `WasapiSharedOutput::supports` và `open` từ chối mọi `Encoding != Encoding::Pcm`.
  - Đăng ký `AudioSessionControl::register_session_notification` để phát hiện mất thiết bị/ngắt phiên (`SessionDisconnected`) và đặt cờ `OutputErrorFlags::DeviceInvalidated`.
- **Theo dõi Hot-plug Thiết bị (`control/device_watch.rs`, `playback/player_recovery.rs`, v0.2 Phase 7):**
  - Luồng nền `bitmusic-device-watch` (COM MTA) khởi tạo, giữ và hủy `wasapi::DeviceEventRegistration` (`IMMNotificationClient`) ngay trên chính luồng đó; các callback chỉ gọi `SyncSender::try_send` không chặn.
  - Khi thiết bị đang phát bị rút/vô hiệu hóa, `Player::notify_device_removed` đi qua vòng lặp điều khiển `PlayerCore::handle_device_invalidated_once`: dừng phiên phát và xóa nguyên tử `OutputShared::error_code` cùng lúc để dù sự kiện hot-plug hay lỗi RT `DeviceInvalidated` đến trước thì toàn hệ thống cũng chỉ phát **đúng một** sự kiện `OutputError::DeviceInvalidated`. Khi thiết bị vừa mất được cắm lại, UI hiển thị gợi ý `"Phát tiếp trên <tên thiết bị>"` mà không tự động phát lại; sự kiện `DefaultDeviceChanged` chỉ cập nhật nhãn mà không tự chuyển thiết bị đang phát.

---

## 5. Điều khiển Vận chuyển (Transport), Prefetch và Phát Nối liền (Gapless — Phase 4)

### 5.1. Kiến trúc `Player` (`playback/player.rs`, `playback/player_control.rs`, `playback/player_session.rs`, `playback/player_actions.rs`, `playback/player_worker.rs`)

- **Vòng lặp điều khiển (`bitmusic-player-ctrl`):** Chạy độc lập với luồng RT và luồng decode (`bitmusic-player-decode`), chờ thông điệp qua `recv_timeout(20 ms)` để vừa phản hồi tức thì các lệnh `PlayerCommand` (`Load`, `Play`, `Pause`, `Resume`, `Stop`, `Seek`, `Next`, `Previous`, `SetOutput`, `SetHardwareVolume`) vừa thăm dò (poll) trạng thái `OutputShared`:
  - `DeviceInvalidated`: đóng phiên hiện tại, giữ nguyên `PlayQueue`, chuyển sang `PlayerState::Error` và phát `PlayerEvent::OutputError { kind: OutputError::DeviceInvalidated }`.
  - `DriverResetRequest`: tự động đóng phiên cũ, mở lại phiên mới ở cùng định dạng, seek chính xác tới vị trí frame đang phát (`boundaries.current_track_frame(&shared)`) và tiếp tục phát. Bộ giới hạn cửa sổ trượt `DriverResetLimiter` (`playback/driver_reset_limiter.rs`, có đồng hồ tiêm được để kiểm thử tất định) cho phép tối đa `3` lần recover trong cửa sổ `10 giây`; từ lần thứ `4` (`> 3` reset trong `10 s`) thì đóng phiên và chuyển sang `PlayerState::Error` với `OutputError::DriverResetLoop`.
  - `RtStalled`: đóng và mở lại như `DriverResetRequest`; nếu xảy ra **3 lần liên tiếp** thì dừng hẳn và phát `PlayerEvent::OutputError { kind: OutputError::RtStalled }`.
- **Pause / Resume theo mã hóa:**
  - `Encoding::Pcm`: gọi `output.stop()` / `output.start()`, bảo toàn dữ liệu đang nằm trong ring.
  - `Encoding::Dop` / `Encoding::NativeDsd`: **không** gọi `output.stop()` để tránh tiếng nổ "pop" khi DAC rớt khóa DSD; đặt `OutputShared::dsd_pause_silence = true` khi Pause (luồng RT phát im lặng DSD `0x69` / DoP `0x69` kèm marker luân phiên và không rút ring) và `false` khi Resume.

### 5.2. Hàng đợi, Mở trước Decoder và Ranh giới Track (`playback/play_queue.rs`, `playback/decoder_prefetch.rs`, `playback/track_boundaries.rs`)

- **`PlayQueue`:** Quản lý danh sách `TrackRef { id: TrackId, path: PathBuf }`; các thao tác `Next` / `Previous` ở đầu/cuối hàng đợi hoặc hàng đợi rỗng luôn an toàn, không bao giờ panic.
- **`DecoderPrefetch`:** Khi luồng decode báo thời lượng còn lại của track đang phát `<= 5 giây` (`PREFETCH_THRESHOLD`), `DecoderPrefetch` mở trước `PcmDecoder` của track kế tiếp trên luồng nền `bitmusic-prefetch` (hỗ trợ `DecoderOpenHook` để kiểm thử độ trễ mở file).
- **`TrackBoundaries` và Quy kết Underrun:**
  - Ghi mốc `TrackBoundary { track_id, queue_index, stream_frame_start, track_frame_offset, duration_frames, source_format, device_format, bit_perfect_possible, underruns }` trên luồng điều khiển (non-RT).
  - Tính `position_ms` và `duration_ms` từ `OutputShared::data_frames` quy chiếu về `stream_frame_start` của từng track.
  - Khi `OutputShared::underruns` tăng, đối chiếu `OutputShared::underrun_last_stream_frame` với danh sách `stream_frame_start` để quy kết chính xác lỗi underrun cho đúng track chứa frame đó và hạ trạng thái `BitPerfectStatus` của riêng track đó xuống `NotBitPerfect(NonBitPerfectReason::UnderrunOccurred { count })` (các track trước đó không bị ảnh hưởng).

### 5.3. Gapless cùng định dạng vs Đổi định dạng giữa 2 Track

- **Cùng `DeviceFormat` và cùng `native_bits` (Gapless thật):** Khi luồng decode chạm EOF của track hiện tại, `Player` lấy `PcmDecoder` đã prefetch của track kế tiếp, ghi mốc `stream_frame_start` nối tiếp vào `TrackBoundaries`, phát `TrackChanged` + `BitPerfectChanged`, và gửi `WorkerCmd::ContinueGapless` để luồng decode ghi nối trực tiếp vào **cùng ring buffer** đang mở. **Tuyệt đối không đặt `OutputShared::eos`** ở ranh giới gapless (`reopen_count == 0`, `silence_inside_data == 0`).
- **Khác `DeviceFormat` (Format Reopen):** Khi track kế tiếp thương lượng ra `DeviceFormat` khác, `Player` đặt `eos = true`, chờ `drained == true` (timeout `max(2 * ring_duration, 2s)` để không cắt đuôi track trước), đóng phiên cũ (thu `SessionReport`), tăng `reopen_count`, tạo ring mới, mở và khởi động phiên mới, đo thời gian đóng–mở thực tế và phát `PlayerEvent::FormatReopened { gap_ms, format }`.

### 5.4. Cắt mẫu Gapless cho MP3 LAME và AAC M4A (`codec/aac_gapless_trim.rs`, `decode/flac_stream_source.rs`, `decode/pcm_decoder.rs`)

- **MP3 LAME:** Symphonia (`MpaReader` + `MpaDecoder` với `AudioDecoderOptions::gapless = true`) tự động đọc `enc_delay` và `enc_padding` từ header Xing/LAME và cắt chính xác mẫu đầu/cuối.
- **AAC trong MP4/M4A (`iTunSMPB`):** Symphonia `IsoMp4Reader` không tự cắt priming/padding từ atom `iTunSMPB`. Module `codec/aac_gapless_trim.rs` tự duyệt cây atom MP4 (`moov -> udta -> meta -> ilst -> ----` có `mean = "com.apple.iTunes"` và `name = "iTunSMPB"`) một cách phòng thủ (kiểm tra biên từng box, bỏ qua tuple 32-bit đầu, đọc hex `encoder_delay`, `padding_frames`, `original_sample_count`). `PcmDecoder` bỏ qua đúng `encoder_delay` frame đầu (và cộng bù khi `seek_to_frame`) và dừng xuất đúng tại `original_sample_count` frame. Nếu tệp không có `iTunSMPB` hoặc chuỗi hex hỏng, bộ đọc trả `None` an toàn mà không cắt và không panic.

---

## 6. Backend ASIO (PCM) & Mô hình Luồng STA + Callback Thời gian thực (`bitmusic-output-asio`, Phase 5)

### 6.1. Kết quả Thực nghiệm Spike (`examples/asio_stream_spike.rs`) trên `ONIX_XI1 ASIO`

Trước khi cài đặt `bitmusic-output-asio`, spike thực nghiệm (`cargo run -p bitmusic-output-asio --example asio_stream_spike`) đã chạy trực tiếp trên phần cứng mục tiêu **SHANLING ONIX Alpha XI1** (`ONIX_XI1 ASIO`, CLSID `{76A83A33-C1E5-4105-959F-793B5B5D16D1}`, DLL `c:\windows\system32\ctasio64.dll`, version `2`) và xác nhận:

- **Cửa sổ `sysRef` cho `IASIO::init`:** Cửa sổ ẩn message-only (`CreateWindowExW` với lớp `"STATIC"` và parent `HWND_MESSAGE`) hoạt động ngay từ lần gọi đầu tiên (`IASIO::init` trả `ASIO_TRUE = 1`).
- **Mô hình luồng Callback vs Luồng STA:** Luồng STA khởi tạo driver (`sta_tid = 25328`) và luồng gọi `bufferSwitch` / `bufferSwitchTimeInfo` (`cb_tid = 26112`) là **hai luồng hệ điều hành hoàn toàn tách biệt** (`same_thread = false`). Driver `ctasio64.dll` tự sinh luồng worker thời gian thực riêng để bắn callback.
- **Thông số Buffer và Tần suất Callback:** `getBufferSize` báo `min = 96`, `max = 65536`, `preferred = 1024`, `granularity = 16`, kiểu mẫu kênh ra `sampleType = 18` (`ASIOSTInt32LSB`). Ở `48000 Hz` với `preferred = 1024` frame (`21,333 ms`/callback), trong `2,5 giây` phát im lặng nhận được chính xác **117 lần callback** (`2500 / 21,333 = 117,18`).

### 6.2. Chống COM Hijack Per-User (HKCU) và Guard Toàn Tiến trình

- **Liệt kê & Chặn HKCU (`control/driver_registry.rs`):** Chỉ liệt kê các driver đăng ký hợp lệ tại `HKLM\SOFTWARE\ASIO\<tên>\CLSID` kèm đường dẫn DLL tại `HKLM\SOFTWARE\Classes\CLSID\{clsid}\InprocServer32`. Trước khi gọi `CoCreateInstance` (với `IID == CLSID`), `verify_clsid_not_overridden` kiểm tra sự tồn tại của `HKCU\Software\Classes\CLSID\{clsid}`; nếu khóa HKCU tồn tại thì lập tức từ chối nạp với lỗi có kiểu `AsioSpecificError::DriverRegistrationOverridden`.
- **Singleton Guard (`ASIO_INSTANCE_BUSY`):** Giao thức ASIO dùng các hàm callback C tĩnh không mang con trỏ ngữ cảnh (`user_data`), nên `AsioInstanceGuard` khóa `ASIO_INSTANCE_BUSY: AtomicBool` cho toàn tiến trình. Mọi nỗ lực mở phiên `AsioOutput` thứ hai khi phiên thứ nhất chưa đóng đều bị từ chối ngay với `AsioSpecificError::AsioBusy` và bảo toàn nguyên vẹn `rtrb::Consumer<u8>` trong `OpenFailure`.

### 6.3. Vòng Bơm Thông điệp STA, Tách/Ghép Kênh và Teardown Chống UAF

- **Luồng STA (`control/driver_thread.rs`):** Mọi lời gọi điều khiển COM `IASIO` (`init`, `setSampleRate`, `getSampleRate`, `createBuffers`, `start`, `stop`, `disposeBuffers`, `Release`) đều thực thi trên duy nhất một luồng `bitmusic-asio-sta` (`CoInitializeEx(COINIT_APARTMENTTHREADED)`). Luồng này chạy vòng lặp `MsgWaitForMultipleObjects` + `PeekMessageW`/`DispatchMessageW`, thức dậy tức thì khi nhận thông điệp `WM_NULL` hoặc mỗi `10 ms` để xử lý `check_flush_stopped()` trong `≤ 100 ms` ngay cả khi callback đang dừng.
- **Tách kênh, Sample Type Căn phải & Kiểm chứng Băm (`ffi/sample_type_mapping.rs`, `rt/right_aligned_int32_packing.rs`, `rt/rt_callbacks.rs`):**
  - Chấp nhận `ASIOSTInt16LSB (16)` (`2B/16`), `ASIOSTInt24LSB (17)` (`3B/24`), `ASIOSTInt32LSB (18)` (`4B/32`), và các kiểu container 32-bit căn phải `ASIOSTInt32LSB16/18/20/24 (24..=27)` (`4B/16`, `4B/18`, `4B/20`, `4B/24`). Vì `negotiate` chỉ đề xuất `(2,16)`, `(3,24)`, `(4,32)`, `(4,24)`, trên thực tế chỉ type `27` (`4B/24`, nguồn ≤ 24-bit) phát được; driver chỉ có type `24..=26` nhận `FormatNotSupported` (chưa kiểm thực tế, không có thiết bị). Với `24..=27`, `rt/right_aligned_int32_packing.rs` dịch phải số học có dấu (`sample_left >> (32 - valid_bits)`) khi ghi vào bộ đệm ASIO và khôi phục kèm kiểm tra bit dấu khi đọc ngược về `verify_scratch` để `HashTap` đối chiếu đúng `md5_native` ở bit-depth gốc. Nếu nguồn có bit-depth lớn hơn số bit hợp lệ của sample type (ví dụ nguồn 24-bit vào `ASIOSTInt32LSB16`) hoặc driver chỉ hỗ trợ `ASIOSTFloat32LSB/Float64LSB (19/20)` thì từ chối ngay bằng `OutputError::FormatNotSupported` (tuyệt đối không cắt bit hoặc chuyển sang `f32`).
  - Chọn kích thước bộ đệm theo `preferred` từ `IASIO::getBufferSize` (sau `init` và `setSampleRate`, trước `createBuffers`) và tôn trọng `granularity` (`-1` = lũy thừa của 2, `> 0` = bội bước từ `min`). Trong `rt_asio_message`, `kAsioLatenciesChanged` được tách khỏi `DriverResetRequest` (đổi độ trễ không kích hoạt mở lại phiên); `kAsioOverload` giữ nguyên hành vi v0.1 (`DriverOverload` + tăng `underruns`).
  - **Phát hiện Driver Wrapper & Bảo vệ Thính giác DSD (`control/asio_wrapper_detection.rs`):** Đối chiếu tên driver theo bảng dữ liệu `KNOWN_ASIO_WRAPPER_PATTERNS` (`ASIO4ALL*`, `FlexASIO`, `ASIO2WASAPI`, `ASIO2KS`, `KoordASIO`, `Generic Low Latency ASIO Driver`, `Realtek ASIO`; danh sách có thể chưa bao phủ mọi wrapper lạ nên DoP vẫn luôn yêu cầu opt-in theo thiết bị). Khi phát PCM qua wrapper, phiên vẫn chạy nhưng gắn `NotBitPerfectReason::UnverifiedAsioWrapper` (`"UNVERIFIED_ASIO_WRAPPER"`). Với mọi nguồn DSD (DoP lẫn Native DSD), `negotiate` trả `NegotiateError::DsdRequiresExclusive` trước khi mở thiết bị, `AsioOutput::supports`/`open` chặn lớp thứ hai, và `output_set_dop_enabled(true)` cùng UI `settings/AudioAdvancedSection.svelte` khóa bật DoP trên thiết bị wrapper.
  - Trong `rt_buffer_switch`, sau khi `RtRingReader::pull_period` điền dữ liệu interleaved vào `interleaved_scratch` (cấp phát sẵn lúc `open`), `transfer_period_with_asio_buffers` tách kênh Left/Right ghi vào `buffers[0][index]` và `buffers[1][index]` rồi đọc ngược trực tiếp từ chính 2 con trỏ bộ đệm driver vào `verify_scratch` trước khi gọi `reader.commit_period` để `HashTap` băm đúng những byte đã nằm trong bộ đệm ASIO của driver.
- **Rào chắn Teardown Chống Use-After-Free (`reclaim_rt_context`):**
  1. Gọi `IASIO::stop()` trên luồng STA.
  2. Hoán đổi nguyên tử `ACTIVE_STATE.swap(null, AcqRel)` và `ACTIVE_SHARED.swap(null, AcqRel)`.
  3. Chờ `IN_CALLBACK.load(Acquire) == 0` (spin 64 vòng rồi `yield_now` tối đa `1 giây`). Nếu driver treo trong callback quá `1 giây`, cố ý rò `Box<AsioRtContext>` và trả lỗi thay vì giải phóng bộ nhớ đang bị luồng RT truy cập.
  4. Gọi `IASIO::disposeBuffers()`, thu hồi `TapReport` từ `Box<AsioRtContext>`, gọi `IASIO::Release()` và nhả `ASIO_INSTANCE_BUSY`.

---

## 7. Giải mã DSD (DSF/DFF), Đóng gói DoP 1.1 và Native DSD qua ASIO (Phase 6)

### 7.1. Parser Phòng thủ DSF / DFF và Chuẩn hóa MSB-First (`decode/dsd/dsf_parser.rs`, `decode/dsd/dff_parser.rs`, `decode/dsd/dsd_decoder.rs`)

- **DSF (Sony v1.01, `decode/dsd/dsf_parser.rs`):** Kiểm tra chặt chẽ kích thước chunk `'DSD '` (`28` byte), `'fmt '` (`52` byte, `format_version == 1`, `format_id == 0`, `block_size_per_channel == 4096`), và `'data'` bằng `checked_add`/`checked_mul` so với độ dài tệp thật. Khi `bits_per_sample == 1` (LSB-first), đảo bit từng byte (`u8::reverse_bits`) về chuẩn nội bộ **MSB-first** (`bits_per_sample == 8` giữ nguyên). Nhóm block `channel_num × 4096` byte được giải đan xen sang DSD byte-frame chuẩn (`1 byte/kênh`, `[L0, R0, L1, R1, ...]`) và cắt chính xác phần đệm ở block cuối theo `sample_count / 8` byte mỗi kênh.
- **DFF / DSDIFF 1.5 (`decode/dsd/dff_parser.rs`):** Duyệt container `'FRM8'` (`'DSD '`), đọc các subchunk trong `'PROP'` (`'SND '`): `'FS  '`, `'CHNL'`, `'CMPR'`. Nếu `'CMPR'` là `'DST '` (Direct Stream Transfer nén), trả lỗi định kiểu rõ ràng `OutputError::UnsupportedDst` thay vì báo lỗi I/O mơ hồ. Ghi nhận vị trí metadata (`'ID3 '`, `'DIIN'`/`'DITI'`/`'DIAR'`) trong `DsdSourceInfo` để phục vụ bộ quét thư viện.

### 7.2. Nguồn Chân lý Duy nhất cho DoP 1.1 (`codec/dop_packing.rs`, `codec/dop_frame_packing.rs`, `rt/rt_silence.rs`, `rt/hash_tap.rs`)

- **Đối xứng Pack / Unpack (`codec/dop_frame_packing.rs`):**
  - Mỗi khung DoP ở tần số PCM `dsd_rate_hz / 16` mang 16 bit DSD (2 byte) trên mỗi kênh: byte DSD cũ hơn (`t0 = b_older`) nằm ở bits `15..8` (`mid`), byte DSD mới hơn (`t1 = b_newer`) nằm ở bits `7..0` (`lsb`), và byte cao nhất (`msb`, bits `23..16`) mang marker `0x05` / `0xFA` luân phiên mỗi khung (đồng nhất trên mọi kênh trong cùng một khung). Với container `4B/32`, byte thấp nhất (`bits 7..0` của từ 32-bit LE) luôn bằng `0x00`.
  - Trong SPSC ring buffer ở chế độ `Encoding::Dop` (`ring_frame_bytes = 2 * channels`), mỗi kênh ghi `[b_older, b_newer]` (stereo: `[L0, L1, R0, R1]`). Khi `HashTap` (`rt/hash_tap.rs`) bóc tách khung DoP (`3B/24` hoặc `4B/32`), `unpack_dop_frame_to_dsd` kiểm tra marker `0x05`/`0xFA` và byte đệm `0x00`, đồng thời khôi phục đúng thứ tự DSD byte-frame interleaved theo thời gian (`[L0, R0, L1, R1]`, tức toàn bộ kênh ở `t0` trước rồi toàn bộ kênh ở `t1` sau). Nhờ đó, `md5_native` thu được qua DoP `3B/24`, DoP `4B/32`, và Native DSD **khớp tuyệt đối cùng một mã MD5** của luồng DSD gốc.
- **DoP Opt-in theo Thiết bị (`contract/negotiate.rs`, `playback/player_session.rs`):** Engine từ chối phát DoP với `NegotiateError::DopNotEnabledForDevice` trừ khi thiết bị đã bật opt-in (`is_known_dop_device` bật sẵn cho SHANLING ONIX Alpha XI1 trên cả WASAPI Exclusive và ASIO, hoặc bật qua `PlayerCommand::SetDopEnabled`). Với DSD512+ (`dsd_rate_hz / 16 > 768_000`), nếu không có ứng viên ASIO Native DSD thì trả `NegotiateError::DsdRateRequiresNativeAsio`.

### 7.3. Giao thức Native DSD trên `ONIX_XI1 ASIO` và Ranh giới Kiểm chứng

- **Trình tự bắt buộc trên `ONIX_XI1 ASIO` (`control/driver_thread.rs`, `control/asio_probe.rs`):**
  1. Gọi `IASIO::future(kAsioCanDoIoFormat = 0x23112004, &mut ASIOIoFormat { format_type: 1 })` → trả `ASE_SUCCESS (0x3f4847a0)`.
  2. Gọi `IASIO::future(kAsioSetIoFormat = 0x23111961, &mut ASIOIoFormat { format_type: 1 })` **trước** `createBuffers` → trả `ASE_SUCCESS`.
  3. Vì `kAsioGetIoFormat (0x23111983)` trên `ONIX_XI1 ASIO` trả `ASE_NotPresent (-1000)`, sau khi gọi `setSampleRate(dsd_rate_hz)` và `createBuffers`, engine **bắt buộc** gọi `getChannelInfo` trên mọi kênh đầu ra và kiểm tra `sample_type == 33` (`ASIOSTDSDInt8MSB1`). Nếu `sample_type != 33`, engine hủy bộ đệm ngay lập tức và trả `AsioSpecificError::DsdModeNotActive` để tuyệt đối không gửi byte DSD vào kênh PCM.
  4. Ở chế độ Native DSD (`sample_type == 33`), `getBufferSize` của `ONIX_XI1 ASIO` trả kích thước tính bằng **mẫu 1-bit DSD** (`preferred = 32768` bit = `4096` byte mỗi kênh cho mỗi nửa bộ đệm). `sample_type_mapping::asio_buffer_byte_len` quy đổi `preferred / 8` byte và kiểm tra chia hết cho 8.
- **Ranh giới Kiểm chứng Phần mềm:** `HashTap` đọc ngược từ chính các bộ đệm bộ nhớ đã trao cho driver WASAPI/ASIO sau mỗi chu kỳ thành công, chứng minh tính toàn vẹn bit-perfect (`md5_native`, `md5_device_raw`, `marker_violations == 0`, `padding_violations == 0`) tới sát ranh giới bộ nhớ của driver trong không gian người dùng. Việc xác nhận tín hiệu vật lý sau tầng xử lý nội bộ của driver/firmware USB đòi hỏi thiết bị phân tích giao thức phần cứng bên ngoài (USB/I²S logic analyzer).

---

## 8. Điều khiển Volume Phần cứng và Huy hiệu `BitPerfectStatus` Trung thực (Phase 7)

### 8.1. Quy tắc `VolumeCaps` và `IAudioEndpointVolume` (`contract/volume_caps_rules.rs`, `control/endpoint_hardware_volume.rs`)

- **Không có volume phần mềm:** `8bitMusic` tuyệt đối không nhân mẫu với hệ số khuếch đại hay dither trong không gian phần mềm (`software_volume_untouched == true`, `dsp_bypassed == true` theo bất biến kiến trúc).
- **Hàm thuần `decide_volume_caps(support_flags, min_db, max_db, step_db) -> VolumeCaps`:**
  - Kẹp trần `max_db = max_db.min(0.0)` trước khi kiểm tra dải và kẹp mức âm lượng để tuyệt đối không cho phép đặt độ lợi dương (`> 0.0 dB`) trên các chip onboard báo `max_db > 0`. Khi mở hoặc đổi thiết bị, `WasapiExclusiveOutput` chỉ đọc `query_endpoint_volume_caps` chứ không bao giờ tự gọi `SetMasterVolumeLevel`.
  - Chỉ mở khóa thanh trượt `VolumeCaps::Hardware { min_db, max_db, step_db }` khi `(support_flags & ENDPOINT_HARDWARE_SUPPORT_VOLUME) != 0` (`0x1`), các giá trị dB hữu hạn, `step_db > 0.0`, và **dải điều chỉnh `(max_db - min_db) >= 20.0` dB** (`MIN_HARDWARE_VOLUME_SPAN_DB`).
  - Nếu thiếu cờ phần cứng hoặc bước nhảy không hợp lệ → `VolumeCaps::Locked { reason: VolumeLockReason::NoHardwareVolume }`.
  - Nếu có cờ phần cứng nhưng `max_db - min_db < 20.0` dB → `VolumeCaps::Locked { reason: VolumeLockReason::RangeTooSmall { min_db, max_db, span_db } }`. **SHANLING ONIX Alpha XI1** rơi vào nhánh này vì driver báo sai tỉ lệ ×256 (`-0.248…0 dB` thực là `-63.5…0 dB`, bước `0.5 dB`); `Locked` ở đây chỉ có nghĩa app không mở thanh volume, còn việc giữ endpoint ở 100% do guard ở §8.3 đảm nhận.
  - Với backend ASIO (`AsioOutput`) → luôn trả `VolumeCaps::Locked { reason: VolumeLockReason::AsioNoVolume }`.
- **Thực thi trên WASAPI Exclusive (`control/endpoint_hardware_volume.rs`):**
  - Đọc `IAudioEndpointVolume::QueryHardwareSupport` và `GetVolumeRange` từ `IMMDevice::Activate`.
  - Khi `VolumeCaps::Locked`: **tuyệt đối không gọi `SetMasterVolumeLevel`** (không tự ý ghi đè mức volume phần cứng đang đặt trên DAC), và `set_hardware_volume` trả `Err(OutputError::VolumeLocked)`.
  - Khi `VolumeCaps::Hardware`: kẹp (`clamp_hardware_volume`) giá trị dB trong `[min_db, max_db]` và gọi `IAudioEndpointVolume::SetMasterVolumeLevel(clamped_db, std::ptr::null())`.

### 8.3. Khóa volume Windows (endpoint) ở unity

- **Vấn đề:** volume Windows của thiết bị (`IAudioEndpointVolume`) giảm tín hiệu sau app, kể cả trên ASIO/Exclusive (đo trên XI1 ngày 2026-11-06: Windows 50% ≈ -31,6 dB, số trên DAC không đổi). App không đi vòng được tầng này, chỉ giữ nó ở unity và báo trung thực.
- **`output-wasapi` (`control/endpoint_volume_integrity.rs`):** `read_endpoint_volume_state(id) -> EndpointVolumeState { master_scalar, channel_scalars, muted }`, `is_unity()` (master + mọi kênh ≥ 0.9999, không mute; dùng scalar vì dải dB của driver có thể sai tỉ lệ), `pin_endpoint_to_unity(id)` (chỉ ghi phần lệch, event-context `BITMUSIC_VOLUME_EVENT_CONTEXT`). `hw-probe endpoint-volume` in trạng thái + dải thô/×256.
- **`engine-core` (`decode/endpoint_volume_integrity.rs`):** `EndpointVolumeIntegrity { NotMonitored, NotApplicable, Untouched, Unverified, Altered }`, nhận qua `PlayerCommand::SetEndpointVolumeIntegrity`. `Altered` dính vào bài đang phát (`TrackLedger.endpoint_altered`) tới hết bài; `Unverified` là trạng thái sống. Mặc định `NotMonitored` (không lý do) để engine dùng độc lập (test, `hw-probe`); app luôn đẩy trạng thái thật.
- **App (`bridge/endpoint_volume_guard*.rs`):** luồng `bitmusic-endpoint-guard` poll 100 ms ngoài RT. Xác định endpoint: WASAPI Exclusive → chính id; ASIO → ghép tay trong settings (`endpoint_volume.links`) hoặc khớp tên duy nhất (`ONIX_XI1 ASIO` ↔ `Speakers (ONIX XI1)`), không khớp → `Unverified`; Shared/Null → `NotApplicable`. Máy trạng thái `guard_step` theo `endpoint_volume.locks`:
  - chưa hỏi + unity → tự ghi `locked` (không có cú nhảy âm lượng);
  - chưa hỏi + lệch → **không ghi**, `Altered`, `consent_required` → dialog xác nhận (hạ DAC trước, cảnh báo app khác, loa không núm volume nên chọn "Không khóa");
  - `locked` + lệch → `pin_endpoint_to_unity`, `Altered` cho bài đang phát, sự kiện `endpoint-volume-reverted`;
  - `unlocked` → chỉ đọc, `Altered` khi lệch.
- **Commands:** `endpoint_volume_status`, `endpoint_volume_set_lock`, `endpoint_volume_link`, `endpoint_volume_choices`; sự kiện `endpoint-volume-changed`, `endpoint-volume-reverted`. `player_set_volume` bị từ chối khi endpoint `locked`.
- **An toàn thính giác:** test `[HW]` có preflight `assert_xi1_endpoint_unity_for_hw()`; mốc DAC 15 đo ở Windows 100%.

### 8.2. Đánh giá `BitPerfectStatus` và `NotBitPerfectReason` (`decode/bit_perfect_status.rs`, `playback/track_boundaries.rs`)

- **Cấu trúc `BitPerfectStatus { ok: bool, reasons: Vec<NotBitPerfectReason>, software_volume_untouched: bool, dsp_bypassed: bool }`:**
  - Được tính toán hoàn toàn trên luồng điều khiển non-RT (`evaluate_bit_perfect_status`) từ dữ liệu thật của phiên phát (`BackendKind`, `SourceFormat`, `DeviceFormat`, `track_underruns` quy kết theo `TrackBoundaries`, và các bộ đếm nguyên tử từ `OutputShared` / `TapReport`).
  - Danh sách mã lý do ổn định (`NotBitPerfectReason` / `.code()`):
    - `NoActiveSession` (`"NO_ACTIVE_SESSION"`): chưa mở phiên phát.
    - `NonExclusiveBackend` (`"NON_EXCLUSIVE_BACKEND"`): đang chạy trên `BackendKind::File` hoặc `BackendKind::Null`.
    - `LossyTransport` (`"LOSSY_TRANSPORT"`): endpoint đầu ra truyền qua giao thức nén mất dữ liệu (Bluetooth `BTHENUM` / `BTHLEDevice`, chưa kiểm thực tế trên phần cứng Bluetooth).
    - `UnverifiedAsioWrapper` (`"UNVERIFIED_ASIO_WRAPPER"`): driver cầu nối ASIO trung gian (`ASIO4ALL*`, `FlexASIO`, ...) không đảm bảo đường truyền độc quyền bit-perfect.
    - `LossySource` (`"LOSSY_SOURCE"`): nguồn nén suy hao (MP3/AAC).
    - `FloatSource` (`"FLOAT_SOURCE"`): nguồn PCM số thực (`f32`/`f64`).
    - `FormatMismatch` (`"FORMAT_MISMATCH"`): `DeviceFormat` không bảo toàn bit của `SourceFormat`.
    - `Underrun { count }` (`"UNDERRUN"`): số lần hụt bộ đệm của track hiện tại `> 0` (`priming_frames` ở trạng thái `Priming` không bao giờ tính là underrun).
    - `SilenceInsideData { frames }` (`"SILENCE_INSIDE_DATA"`): chèn im lặng giữa chừng vùng dữ liệu (`> 0`).
    - `WriteFailures { count }` (`"WRITE_FAILURES"`): lỗi ghi xuống bộ đệm driver (`> 0`).
    - `PaddingViolation { count }` (`"PADDING_VIOLATION"`): các bit đệm thấp trong container mở rộng khác `0` (`> 0`).
    - `DopMarkerViolation { count }` (`"DOP_MARKER_VIOLATION"`): byte marker DoP khác `0x05`/`0xFA` hoặc không luân phiên (`> 0`).
    - `EndpointVolumeAltered` (`"ENDPOINT_VOLUME_ALTERED"`): volume Windows khác unity vào bất kỳ lúc nào trong bài (§8.3).
    - `EndpointVolumeUnverified` (`"ENDPOINT_VOLUME_UNVERIFIED"`): không xác minh được volume Windows (driver ASIO chưa ghép endpoint, lỗi COM).
  - Chỉ khi `reasons.is_empty()` thì `ok == true`. Sự kiện `PlayerEvent::BitPerfectChanged` và `PlayerEvent::VolumeCapsChanged` được khử trùng lặp trên `PlayerCore`, chỉ phát khi giá trị thực sự thay đổi.

---

## 9. Thư viện Nhạc, Tìm kiếm FTS5 và Playlist (`bitmusic-library`, Phase 8)

### 9.1. SQLite WAL, Migration có Sao lưu Tự động và Chống Hạ cấp (`store/schema_migrations.rs`)

- **Kết nối và Pragmas:** Trước khi bật `PRAGMA journal_mode = WAL`, `open_and_migrate` đọc `PRAGMA user_version` ở chế độ chỉ đọc để nếu tệp DB được tạo bởi phiên bản ứng dụng mới hơn (`db_version > LATEST_VERSION`), hàm trả về `Err(LibraryError::DatabaseFromNewerVersion { db_version, supported_version })` ngay lập tức mà **không sửa đổi bất kỳ byte nào** trên đĩa. Khi phiên bản hợp lệ, kết nối bật `journal_mode = WAL`, `busy_timeout = 5000`, `synchronous = NORMAL`, `foreign_keys = ON`.
- **Sao lưu trước khi nâng cấp Schema:** Khi `0 < user_version < target_version` và tệp DB đã có bảng người dùng, `migrate_with_list` thực thi `VACUUM INTO '<db_path>.bak-v{old_version}'` trước khi mở transaction chạy tuần tự các bước trong `MIGRATIONS` và cập nhật `PRAGMA user_version`.
- **Schema v1:** Gồm `library_folders`, `tracks` (lưu cả `bit_depth`, `effective_bits`, `spec_mismatch`, `dsd_rate`, `lossless`, `missing`, `quarantined`), bảng ảo `tracks_fts` (`fts5` external-content đồng bộ tự động qua 3 trigger `AFTER INSERT/DELETE/UPDATE`), `playlists`, `playlist_items` (`track_id REFERENCES tracks(id) ON DELETE SET NULL` kèm cột `path` lưu bản sao đường dẫn và index `(playlist_id, position)` không đặt `UNIQUE` để tái sắp xếp không bao giờ đụng độ), và `scan_journal(path PRIMARY KEY, started_at)`.
- **Schema v2 (`store/schema_v2_covers_queue.rs`, v0.2 Phase 1):** Nâng cấp một bước (`user_version` 1 → 2, tự động tạo bản sao lưu `<db_path>.bak-v1`):
  - Bảng `covers(id TEXT PRIMARY KEY, dominant_color TEXT NOT NULL, source_width INTEGER NOT NULL, source_height INTEGER NOT NULL, created_at INTEGER NOT NULL)` lưu siêu dữ liệu ảnh bìa định danh theo mã băm MD5 32 ký tự hex thường của bytes ảnh gốc.
  - Bảng `tracks` bổ sung `cover_id TEXT REFERENCES covers(id) ON DELETE SET NULL`, `cover_scanned INTEGER NOT NULL DEFAULT 0`, `external INTEGER NOT NULL DEFAULT 0` kèm chỉ mục `idx_tracks_cover`.
  - Tạo lại trigger `tracks_au AFTER UPDATE OF title, artist, album, album_artist, genre ON tracks` để các thao tác cập nhật cột kỹ thuật (`cover_id`, `cover_scanned`, `missing`, `external`) không kích hoạt ghi thừa vào chỉ mục FTS5.
  - Bảng `queue_items(position INTEGER PRIMARY KEY, track_id INTEGER REFERENCES tracks(id) ON DELETE SET NULL, path TEXT NOT NULL)` và `playback_state(id INTEGER PRIMARY KEY CHECK (id = 1), current_index INTEGER, position_ms INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL)` phục vụ khôi phục hàng đợi (Phase 8).
  - *Quy ước hậu RC:* Sau bản Release Candidate đầu tiên của v0.2, mọi thay đổi lược đồ phát sinh bắt buộc tách thành `SCHEMA_V3`, tuyệt đối không sửa đổi `SCHEMA_V2`.

### 9.2. Đọc Tag, Đo Thông số Luồng Thật và Cơ chế Cách ly File Độc (`scan/tag_reader.rs`, `scan/folder_scanner.rs`)

- **Tách biệt Tag văn bản và Thông số kỹ thuật:** Mọi thông số kỹ thuật của luồng âm thanh (`sample_rate`, `bit_depth`, `effective_bits`, `spec_mismatch`, `channels`, `duration_ms`, `dsd_rate`, `lossless`, `codec`) **bắt buộc** lấy từ `bitmusic_engine_core::analyze_source(path)` (`MeasuredSpec.codec: SourceCodecKind`). `lofty` (gọi với `ParseOptions::new().read_properties(false)`) đọc tag văn bản và ảnh nhúng của FLAC/ALAC/WAV/AIFF/MP3/AAC và OGG Vorbis (`.ogg`/`.oga`, gồm Vorbis comments và `METADATA_BLOCK_PICTURE`); với `.caf` (`CAF ALAC`, `CAF PCM`), do `lofty` 0.25.5 chưa có `FileType` cho CAF nên `tag_reader` bỏ qua probe `lofty` và dùng tên tệp làm `title` mặc định; với DSF/DFF, `tag_reader` dùng `parse_dsf_header` / `parse_dff_header` của `engine-core` kết hợp crate `id3` (`Tag::read_from2`) và fallback sang chunk `DIIN` (`DITI`/`DIAR`). Tệp `.ogg` chứa codec không hỗ trợ (ví dụ Opus) trả `Err(OutputError::DecodeError)` từ `analyze_source`, được ghi log bỏ qua và xóa khỏi `scan_journal` nên **không** bị đánh dấu `quarantined`.
- **Quét song song, Cache `(mtime, size)` và `scan_journal`:**
  - `folder_scanner` đối chiếu `(mtime, size)` với các dòng `missing = 0 AND quarantined = 0` để bỏ qua hoàn toàn các tệp không thay đổi (`tags_read_count == 0` khi quét lại).
  - Trước khi phân tích tệp mới/thay đổi, nếu `path` đã tồn tại trong `scan_journal` (tức lần quét trước tiến trình bị sập ngay tại tệp này), tệp được đánh dấu `quarantined = 1` và loại khỏi kết quả duyệt/tìm kiếm. Lời gọi `read_track_metadata` chạy song song qua `std::thread::scope` (`min(4, available_parallelism)`) và được bọc trong `std::panic::catch_unwind`; dữ liệu được ghi vào SQLite trên kết nối WAL riêng theo lô tối đa `500` dòng mỗi transaction để không chặn các kết nối đọc của UI.
  - Các tệp biến mất trên đĩa được đánh dấu `missing = 1` (không xóa dòng). Khi xóa rồi thêm lại thư mục, scanner tự động nối lại `playlist_items.track_id` từ cột `playlist_items.path`.

### 9.3. Khử độc Truy vấn FTS5, Playlist và Xuất M3U8 (`query/fts_search.rs`, `playlist/playlists.rs`, `playlist/m3u8_export.rs`)

- **FTS5 Sanitizer (`sanitize_fts5_query`):** Tách từ theo khoảng trắng, lọc bỏ ký tự điều khiển, nhân đôi mọi dấu ngoặc kép `"` bên trong từ (`"` → `""`), và bọc mỗi token thành `"..."*` nối bằng khoảng trắng (AND ngầm định), biến mọi toán tử đặc biệt của FTS5 (`" * - NEAR( OR AND NOT ^ :`) thành chuỗi tìm kiếm tiền tố an toàn.
- **Xuất M3U8 (`export_playlist_m3u8`):** Chỉ chấp nhận đuôi `.m3u8`, ghi UTF-8 **không BOM** mở đầu bằng `#EXTM3U\n`, lọc bỏ ký tự điều khiển và `\r`/`\n` khỏi siêu dữ liệu `#EXTINF` để chống chèn dòng giả mạo, chuẩn hóa dấu phân cách đường dẫn sang `\`, dùng đường dẫn tương đối khi cùng ổ đĩa (hoặc cùng gốc) và đường dẫn tuyệt đối khi khác ổ đĩa Windows.

### 9.4. Cover Art Pipeline (`cover/cover_picture_select.rs`, `cover/cover_source_resolver.rs`, `cover/cover_image_processing.rs`, `cover/cover_cache_store.rs`, `scan/cover_backfill.rs`)

- **Nguồn ảnh và Thứ tự ưu tiên:**
  1. **Ảnh nhúng trong thẻ:** Duyệt toàn bộ `TaggedFile::tags()` của `lofty` (FLAC/MP3/M4A/ALAC/WAV/AIFF/AAC) hoặc `id3::Tag::pictures()` tại `metadata_pointer` / chunk `ID3 ` (DSF/DFF). Ưu tiên `CoverFront` > `Other` (do `lofty` gán mọi ảnh MP4 `covr` thành `PictureType::Other`) > ảnh hợp lệ đầu tiên.
  2. **Ảnh rời cùng thư mục (Sidecar fallback):** Khi tệp nhạc không có ảnh nhúng hợp lệ, trình phân giải tra cứu tệp `(cover|folder|front).(jpg|jpeg|png)` (không phân biệt hoa thường, có `FolderSidecarMemo` lưu cache theo thư mục trong suốt lượt quét).
- **Hàng rào An toàn & Chặn Bộ nhớ:**
  - Từ chối ngay lập tức mọi blob ảnh `> 16 MiB` (`MAX_COVER_BYTES`) **trước** khi băm MD5 hoặc giải mã; nhận diện định dạng bằng magic bytes thực tế (`FF D8 FF` cho JPEG, `89 50 4E 47 0D 0A 1A 0A` cho PNG), không tin trường MIME khai báo trong tag.
  - Giải mã bằng `image` (`default-features = false, features = ["jpeg", "png"]`) với `image::Limits` (`max_image_width = 6000`, `max_image_height = 6000`, `max_alloc = 128 MiB`), bọc trong `std::panic::catch_unwind` và giới hạn tối đa **2 luồng giải mã đồng thời** qua semaphore. Ảnh hỏng hoặc vượt ngưỡng chỉ làm track có `cover_id = None`, **không** đánh dấu `quarantined`.
  - Worker trong `parse_chunk_parallel` tự băm → khử trùng lặp qua `CoverInFlight` (`id -> OnceLock<Option<CoverRecord>>` sống toàn vòng đời tiến trình, xóa entry lỗi để cho phép thử lại) → giải mã & ghi 3 file JPEG chất lượng 85 (`xs = 96px`, `s = 320px`, `l = 800px`, giữ tỉ lệ, không phóng to ảnh nhỏ) qua file tạm tên duy nhất `<id>-<size>.<pid>-<tid>-<nonce>.tmp` (`create_new` + `rename`), rồi giải phóng ngay bytes ảnh trong worker và chỉ trả `CoverRecord` nhỏ (~100 byte) về luồng gom.
- **Màu nền chủ đạo (`extract_dominant_color`):** Thu ảnh về `16×16`, gom vào các bucket RGB 4-bit/kênh có trọng số theo độ bão hòa, lấy trung bình có trọng số của bucket lớn nhất và làm tối dần tới khi đạt tỷ lệ tương phản WCAG 2.x `>= 4,5:1` so với chữ sáng `#EEF1F6`; ảnh xám trả về màu chuẩn `#181D27`.
- **Quét bù (`scan/cover_backfill.rs`) & Tự phục hồi Cache:** Với các track nâng cấp từ v0.1 (`cover_scanned = 0 AND quarantined = 0 AND missing = 0`, file không đổi) hoặc track có `cover_id` bị thiếu bất kỳ file nào trong bộ 3 file (`-xs.jpg`, `-s.jpg`, `-l.jpg`), trình quét ghi `scan_journal` theo nhóm nhỏ `COVER_JOURNAL_CHUNK = 16` bài, chạy worker song song chỉ đọc tag/ảnh (không gọi `analyze_source`), commit kết quả của từng nhóm và đặt `cover_scanned = 1`. Panic khi đọc ảnh (đã `catch_unwind`) chỉ bỏ cover của bài đó (`cover_id = NULL`, `cover_scanned = 1`), không để lại dòng journal.
  - `store_cover` trả `CoverStoreOutcome::{Stored, Unusable, CacheUnavailable}`. `Unusable` (không có ảnh hoặc ảnh không giải mã được) đánh dấu `cover_scanned = 1` như cũ. `CacheUnavailable` (không tạo được thư mục `covers` hoặc không ghi được file, ví dụ đầy ổ) để nguyên `cover_scanned = 0` (cả ở quét bù lẫn khi parse bài mới), nên lần khởi động sau tự thử lại thay vì mất cover vĩnh viễn.
  - Dòng journal còn sót của một bài **không đổi** `(mtime, size)` nghĩa là lượt chỉ-đọc-cover bị ngắt (đóng app, mất điện, crash cứng): "Quét lại" và quét bù khởi động chỉ bỏ cover của bài đó rồi xóa dòng journal, **không** cách ly cả bài. Chỉ file mới hoặc đã đổi mà còn dòng journal mới bị cách ly như trước. Nhóm 16 bài giới hạn số bài mất cover khi bị ngắt.
- **Quét bù lúc khởi động (`scan/startup_cover_backfill.rs`, `app/src-tauri/src/bridge/startup_cover_backfill_worker.rs`):** Quét bù ở trên chỉ chạy trong `scan_folder`, nên thư viện nâng từ v0.1 không có cover tới khi user bấm "Quét lại". `backfill_pending_covers(db_path, ctx, max_items, on_progress)` tự chọn track `missing = 0 AND quarantined = 0`, path không nằm trong `scan_journal`, và (`cover_scanned = 0` hoặc `cover_id` thiếu file cache; mỗi `cover_id` chỉ kiểm một lần), rồi tái dùng `run_cover_backfill_batches`. Trả `StartupBackfillReport { processed, updated_with_cover, skipped_absent, remaining }`. Worker app tách hai bước: `select_pending_cover_backfill` chọn danh sách **một lần** mỗi lượt (một lần stat cho mỗi file chờ), rồi `backfill_pending_slice` xử lý từng lát `BATCH_SIZE`, nên mỗi bài chỉ được xử lý một lần mỗi lượt và không còn chi phí stat lặp lại theo số lô.
  - Track có file **không tồn tại** trên đĩa (USB/ổ mạng chưa cắm) bị bỏ qua và **không** đổi `cover_scanned`, để lần khởi động sau còn thử lại thay vì đánh dấu "không có ảnh" vĩnh viễn.
  - Đầu mỗi lượt, dòng `scan_journal` còn sót của bài không đổi được xử lý như trên (bỏ cover, không thử lại), để một file làm crash cứng không gây vòng crash mỗi lần mở app. Dòng journal của file đã đổi được để lại cho "Quét lại".
  - Luồng nền `bitmusic-cover-backfill` được spawn trong `setup` **sau** `init_open_and_smtc_workers`; mỗi lô (`BATCH_SIZE = 500`) giữ `lock_app_scan()` rồi nhả và nghỉ 10 ms, vì `Mutex` không chia lượt công bằng: nếu lấy lại khóa ngay, Open with / kéo-thả / "Quét lại" có thể phải chờ gần hết lượt quét bù. Lượt kết thúc khi đã đi hết danh sách đã chọn. Lỗi DB chỉ ghi `stderr`, không panic, không dialog.
  - Tiến độ phát qua `scan-progress` với tổng là số track đang chờ của cả lượt. Khi lượt có xử lý ít nhất một track, worker phát `library-covers-updated` với `{ "updated": <số track có cover> }`; không có gì để làm thì không phát gì, nên lần khởi động thứ hai im lặng.
  - Frontend đăng ký `library-covers-updated` ngay đầu `playerStore.init`, **trước** khi kéo hàng đợi/thư viện lần đầu, để lượt quét bù kết thúc trước khi webview kịp lắng nghe vẫn được phản ánh. Khi nhận sự kiện: `playerStore.refreshSnapshot()` (snapshot đọc track tươi từ DB nên thanh đang phát và màn Đang phát có cover mới) và `libraryStore.refreshAfterCoverBackfill()` (làm mới catalog, xóa tiến độ nếu không có quét do user khởi động, và tải lại album đang mở ở chi tiết album, kể cả khi màn Đang phát được mở từ đó). Thumbnail SMTC chỉ cập nhật ở lần đổi bài kế tiếp.
- **Track `external` & Chính sách Dọn dẹp (Hoãn sang v0.3):**
  - Các truy vấn duyệt và đếm thư viện (`list_tracks`, `list_tracks_by_album`, `list_tracks_by_artist`, `list_albums`, `list_artists`, `count_tracks`, `fts_search::search_tracks`) lọc `external = 0`; riêng `get_track_by_id` và `get_track_by_path` giữ nguyên không lọc `external` để phục vụ phát nhạc và hiển thị metadata khi mở tệp ngoài thư viện. Khi thư mục chứa track `external = 1` được thêm và quét, nhánh `to_rest` và `upsert_analyzed_track` tự động đặt lại `external = 0, folder_id = <folder_id>`.
  - Trong phạm vi v0.2, ứng dụng **không** tự động xóa các tệp ảnh cache mồ côi trong `<app_data_dir>/covers` và **không** tự động dọn các dòng `tracks` có `external = 1`; cơ chế thu gom rác (garbage collection) cho cache ảnh mồ côi và track `external` được hoãn sang **v0.3**.

### 9.5. Kết quả Benchmark 10.000 Track & Peak RSS (`tests/scan_10k_benchmark.rs`)

Kết quả đo thực tế ở chế độ `--release` (`cargo test -p bitmusic-library --release --test scan_10k_benchmark -- --ignored --nocapture`):

| Phép đo | Kết quả v0.1 (không cover) | Kết quả v0.2 (có cover, Schema V2) | Ngưỡng mục tiêu |
|---|---:|---:|---:|
| Quét lần đầu 10.000 track (`initial_scan_ms`) | `2.304–2.925 ms` | `10.147 ms` | `< 120.000 ms` |
| Quét bù cover 10.000 track v0.1 (`backfill_scan_ms`, `analyze_count = 0`) | — | `4.093 ms` | `< 120.000 ms` |
| Quét lại 10.000 track không đổi (`rescan_unchanged_ms`, `tags_read_count = 0`) | `68–87 ms` | `50 ms` | `<= 174 ms` (`2× v0.1`) |
| Truy vấn phân trang 200 dòng tại `offset = 5000` (`page_200_offset_5000_us`) | `16,42–21,88 ms` | `23,26 ms` | `< 50 ms` |
| Truy vấn danh sách Album kèm cover (`albums_query_us`) | `8,30–11,07 ms` | `39,76 ms` | `< 50 ms` |
| Truy vấn danh sách Artist (`artists_query_us`) | `1,91–2,41 ms` | `11,20 ms` | `< 50 ms` |
| Tìm kiếm FTS5 trả 200 kết quả kèm cover (`fts_200_us`) | `15,94–19,60 ms` | `18,55 ms` | `< 50 ms` |
| Peak RSS khi quét 500 track × ảnh PNG `15 MiB` (`peak_rss_mib`) | — | `137 MiB` | `< 600 MiB` |

---

## 10. Giao diện Tauri 2 + Svelte 5 và Cầu nối IPC (`bitmusic-app`, Phase 9)

### 10.1. Kiến trúc Cầu nối `EngineHandle`, `AppAudioOutput` và `PlaybackTicker`

- **Một nguồn sự thật cho Chế độ Đầu ra (`bridge/effective_output.rs`, v0.2 Phase 7):** Hàm duy nhất `resolve_effective_output(settings, resolved_device_id) -> EffectiveOutput { backend, device_id, dop_enabled }` tính toán `BackendKind` hiệu lực (`WasapiExclusive`, `WasapiShared`, `Asio`, `Null`) cho **cả** `OutputTargetConfig` (thiết bị thực mở trong `AppAudioOutput`) **và** `PlayerOptions` / `PlayerCommand::SetOutput` (`NegotiateCtx`). Khi `settings.device_id == None`, `resolved_device_id` được phân giải một lần lúc khởi tạo/chọn đầu ra và giữ cố định trong phiên chạy (không tự đổi khi Windows đổi Default Device).
- **`AppAudioOutput` (`bridge/dynamic_output.rs`):** Thực thi `AudioOutput` bằng cách ủy quyền động tới `WasapiExclusiveOutput`, `WasapiSharedOutput`, `Box<AsioOutput>` hoặc `NullOutput` dựa trên `OutputTargetConfig` (`matches()` so khớp cả `backend` hiệu lực lẫn `device_id`). Nhờ đó, một thực thể `Player` duy nhất (cùng `Arc<OutputShared>` duy nhất) tồn tại xuyên suốt vòng đời ứng dụng. Luồng điều khiển `bitmusic-player-ctrl` khởi tạo COM MTA qua `thread_init_hook = ensure_mta()`.
- **Ánh xạ Lỗi Không Tương thích & Hành động Khôi phục (`wire/incompat_payload.rs`, `bridge/compat_actions.rs`, `commands/compat_commands.rs`):** Hàm duy nhất `map_incompat(&OutputError, device_id) -> Option<IncompatPayload>` được dùng ở cả đường trả lỗi đồng bộ (`EngineHandle::record_command_result` khi bấm Play/Load/Next) lẫn đường bất đồng bộ (`PlaybackTicker::emit_player_events`). Command `output_apply_compat_action(action, device_id)` kiểm tra chặt `action` enum (`use_shared`, `use_exclusive`, `retry`, `skip_track`, `choose_device`, `open_sound_settings`) và đối chiếu `device_id` với danh sách thiết bị đã liệt kê; mọi thao tác đổi chế độ/thiết bị đều dừng phát mà không tự phát lại và không can thiệp volume Windows; `open_sound_settings` chỉ gọi cố định `control.exe mmsys.cpl`.
- **`PlaybackTicker` (`bridge/playback_ticker.rs`):** Chạy trên luồng nền riêng `"bitmusic-ui-ticker"` ở tần số `10 Hz` (`100 ms`), hoàn toàn tách biệt khỏi luồng audio RT. Ở mỗi nhịp, luồng thăm dò `poll_device_watch()`, đọc `Player::snapshot()` để đẩy `PlaybackTick` qua `tauri::ipc::Channel<PlaybackTick>` đồng thời rút `Player::drain_events()` để phát các sự kiện rời rạc (`track-changed`, `player-state`, `output-error`, `output-incompat`, `devices-changed`, `device-reconnected`, `bitperfect-changed`, `volume-caps-changed`, `format-reopened`, cộng `scan-progress` từ trình quét và `library-covers-updated` từ luồng quét bù khởi động, `window-minimized-changed` từ `commands/window_visibility.rs`).
- **Cửa sổ thu nhỏ:** wry 0.57 không gọi `ICoreWebView2Controller::SetIsVisible(false)` khi cửa sổ thu nhỏ (chỉ bỏ qua `SIZE_MINIMIZED` trong `WM_SIZE`), nên `document.hidden` không bao giờ thành `true`. `handle_window_event` kiểm `Window::is_minimized()` ở mỗi `Resized`/`Focused` và phát `window-minimized-changed { minimized }` khi trạng thái đổi; `playerStore.isHidden = documentHidden || windowMinimized`, nên nhánh ngừng cập nhật DOM thanh seek thật sự bật khi thu nhỏ.
- **`LibraryHandle` (`bridge/library_handle.rs`):** Giữ đường dẫn SQLite DB và kết nối đọc phục vụ các truy vấn phân trang/FTS5 bất đồng bộ (`spawn_blocking`), trong khi quá trình quét thư mục mở kết nối ghi WAL độc lập.

### 10.2. Hàng rào Bảo mật Tauri & WebView

- **Allowlist Command Tường minh (`app/src-tauri/build.rs`):** Toàn bộ 36 command được khai báo tường minh qua `tauri_build::AppManifest::new().commands(ALLOWED_COMMANDS)`. `capabilities/default.json` chỉ giữ quyền tối thiểu `"core:default"`.
- **Không nhận đường dẫn tùy ý từ JS:** `library_add_folder` và `playlist_export_m3u8` mở hộp thoại hệ điều hành trực tiếp từ phía Rust (`tauri-plugin-dialog`), tự động ép đuôi `.m3u8`. Khi người dùng kéo-thả thư mục từ Explorer vào cửa sổ, Rust sinh thẻ xác nhận ngẫu nhiên dùng một lần có TTL `60 s` (`DroppedFolderTokenStore`) và frontend chỉ gọi `library_add_dropped_folder(token: u64)` (kiểm toán tĩnh trong `tests_windows_integration.rs` đảm bảo không `#[tauri::command]` nào nhận `Path`/`PathBuf` hay chuỗi đường dẫn từ webview). `output_select` đối chiếu `device_id` với danh sách `enumerated_devices` vừa liệt kê của `backend` trước khi cho phép mở thiết bị.
- **Chống XSS & CSP chặt:** `tauri.conf.json` áp dụng CSP `"default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: http://cover.localhost"`, tắt `withGlobalTauri`. Frontend Svelte 5 được kiểm tra bởi ESLint với quy tắc `'svelte/no-at-html-tags': 'error'` cấm tuyệt đối `{@html}`.
- **Giao thức Custom URI Scheme `"cover"` (`protocol/cover_protocol.rs`, v0.2 Phase 2):**
  - Đăng ký qua `Builder::register_asynchronous_uri_scheme_protocol("cover", handle_cover_uri_scheme)` (trên Windows/WebView2 ánh xạ tới `http://cover.localhost/<32-hex>/<xs|s|l>`). Không bật `protocol-asset` và không thêm capability.
  - Chỉ chấp nhận phương thức `GET`, không có query string, kiểm tra chặt đường dẫn `/<32 hex thường>/<xs|s|l>` rồi tra cứu qua `bitmusic_library::cover_file_path` với `covers_dir` lấy từ `CoverContext` state (được resolve duy nhất một lần ở `main.rs`).
  - Việc đọc tệp ảnh JPEG được thực thi trên `tauri::async_runtime::spawn_blocking`; phản hồi `200 OK` gắn `Content-Type: image/jpeg`, `Cache-Control: public, max-age=31536000, immutable` và `X-Content-Type-Options: nosniff`. Mọi yêu cầu sai phương thức/đường dẫn/id/size hoặc thiếu tệp trên đĩa đều trả về `404 Not Found` với thân rỗng (không lộ đường dẫn hệ thống tệp).
- **Xử lý Lỗi Khởi động / Migration DB (`main.rs`, `bridge/library_handle.rs`):** Nếu `LibraryHandle::open` thất bại (ví dụ gặp DB có `PRAGMA user_version` cao hơn phiên bản hỗ trợ `DatabaseFromNewerVersion`), ứng dụng ẩn cửa sổ chính, hiển thị hộp thoại lỗi native tiếng Việt qua `tauri-plugin-dialog` (*"Thư viện được tạo bởi bản mới hơn; xem hướng dẫn khôi phục..."*) rồi thoát sạch với mã thoát `1` thay vì panic im lặng dưới `windows_subsystem = "windows"`.

### 10.3. Hiệu năng Giao diện & Ngân sách CPU trên SHANLING ONIX Alpha XI1

- **Bảng ảo hóa 10.000+ dòng (`VirtualTrackTable.svelte`):** Sử dụng `@tanstack/virtual-core` với chiều cao hàng cố định `36px` (`overscan = 12`) và nạp phân trang `200` dòng/lần từ Rust.
- **Đo CPU thực tế khi phát nhạc 60 giây trên XI1:** `0,369% – 0,450%` trên 16 luồng logic (ngưỡng mục tiêu `< 2,0%`). Khi cửa sổ ẩn (`visibilitychange`), tần suất cập nhật tiến độ trên UI giảm xuống `4 Hz`.

### 10.4. Tích hợp Hệ điều hành Windows (`SMTC`, Single Instance, `Open with`, Drag-Drop & Nhớ Hàng đợi, v0.2 Phase 8)

- **Single-Consumer Event Fan-out (`bridge/engine_event_fanout.rs`):** Chỉ duy nhất `PlaybackTicker` gọi `EngineHandle::drain_player_events()` (rút `Player::drain_events()`) và phát đồng thời cho webview lẫn các kênh `mpsc` nội bộ (`EngineEventFanout`) tới luồng SMTC và bộ lưu trạng thái hàng đợi.
- **Windows SMTC (`bridge/smtc_bridge.rs`, `souvlaki` 0.9.3):** Luồng riêng `"bitmusic-smtc"` khởi tạo `MediaControls` với Win32 `HWND` của cửa sổ `"main"` sau khi cửa sổ được tạo. URL ảnh bìa gửi cho WinRT `StorageFile::GetFileFromPathAsync` trong `souvlaki` 0.9.3 được chuẩn hóa dạng `file://C:\...\<cover_id>-l.jpg` (bỏ tiền tố `\\?\`). Các sự kiện nút cứng media (`Play`, `Pause`, `Toggle`, `Stop`, `Next`, `Previous`, `Seek`, `SetPosition`) chỉ gửi lệnh qua `EngineHandle`, tuyệt đối không chạm luồng RT; cập nhật tiến độ timeline được điều tiết mỗi `5 s`. Nếu khởi tạo SMTC thất bại trên môi trường headless/Server SKU, ứng dụng ghi cảnh báo và tiếp tục chạy bình thường.
- **Single Instance (`tauri-plugin-single-instance` 2.5) & Mở Tệp Ngoài Thư viện (`bridge/open_requests.rs`, `bridge/external_track_import.rs`, `scan/external_track_db.rs`):** Plugin `single-instance` được đăng ký đầu tiên trên `tauri::Builder`; tiến trình thứ hai chuyển `argv` + `cwd` về tiến trình chính và đưa cửa sổ lên tiền cảnh. Callback event loop chỉ thực hiện kiểm tra nhẹ (`validate_open_paths`, giới hạn `<= 500` mục, kiểm tra `SUPPORTED_EXTENSIONS`, `canonicalize`) rồi `try_send` sang worker nền `"bitmusic-open-paths"`. Worker giữ `APP_SCAN_MUTEX`, kiểm tra bảng `tracks` không lọc `quarantined` (`lookup_track_path_status`) để bỏ qua tệp cách ly mà không gây lỗi `UNIQUE`, và nhập tệp mới với `external = 1, folder_id = NULL` dưới `catch_unwind`. Khi thư mục chứa tệp đó được quét vào thư viện sau này, bản ghi được nâng cấp thành `external = 0, folder_id = Some(folder_id)` giữ nguyên `id`.
- **Nhớ & Khôi phục Hàng đợi ở Trạng thái `Stopped` (`playback/player_cue.rs`, `playlist/queue_store.rs`, `bridge/queue_persistence.rs`):** App giữ bản sao hàng đợi `AppQueueState` (`track_id`, `path`) và ghi nguyên tử (`queue_items` + `playback_state`) trong một transaction khi đổi bài, tạm dừng/dừng, định kỳ mỗi `10 s` khi đang phát và khi nhận `RunEvent::ExitRequested`. Khi khởi động không có `argv`, `restore_queue_on_startup` lọc bỏ các tệp đã mất trên đĩa và gọi `Player::load_at(queue, start_index, position_ms)` (`PlayerCommand::Load { start_position_ms }`): engine đặt trạng thái `Stopped` tại đúng offset và hiển thị `"Đã dừng tại m:ss"` mà **không** gọi `AudioOutput::open()`. Khi người dùng nhấn Play từ `Stopped`, `start_cued_or_fresh_session` mở thiết bị và seek chính xác tới frame tương ứng (`ms_to_decoder_seek_frame`) ngay trong phiên phát mới. Khi khởi động có `argv` hợp lệ, `argv` thắng khôi phục hàng đợi.

---

### 10.5. Giao diện cho người mới (v0.2): chọn chế độ, thiết lập lần đầu, thư viện

- **Danh sách thiết bị và ghép ASIO (`wire/dto_snapshot.rs`, `bridge/output_device_enumeration.rs`, `bridge/asio_endpoint_match.rs`):** `OutputDeviceDto.endpoint_id` (serde default) — WASAPI = chính id; ASIO = `asio_endpoint_for(name, settings, endpoints)` (ghép tay trong `endpoint_volume.links` thắng, rồi khớp tên duy nhất) trên danh sách endpoint **cache của guard** (chỉ lấy khi có driver ASIO, không ghi `enumerated_devices`); Null = `None`. `resolve_guard_device` dùng chung hàm này. `list_devices` chỉ cập nhật `default_device_id`/`default_device_label` khi backend là WASAPI.
- **Store `output-choice.svelte.ts`:** `loadAll()` lấy endpoint từ `endpointVolumeStore.loadChoices()` và driver từ một lần `apiOutputDevices('asio')`. `recommendMode` = `asio` khi endpoint có **đúng một** driver không phải wrapper ghép với nó, ngược lại `exclusive`; Shared không bao giờ được gợi ý. `applyMode(endpointId | null, mode, driver?)` chỉ chạy từ hành động kích hoạt của user (click/Enter/Space trên thẻ, hoặc "Tiếp tục" ở thiết lập), single-flight, trả `{ ok, error }`: trùng cấu hình (`isNoopChoice`) → không gọi lệnh; ASIO → `selectOutput('asio', driver)`; Exclusive/Shared → `selectOutput('wasapi_exclusive', endpointId)` **trước**, rồi `setSharedForDevice(target, mode === 'shared')` với `target = endpointId ?? compatStore.effectiveDeviceId` ("Mặc định Windows" áp cho endpoint mặc định lúc áp dụng, `device_id` giữ `null`); cuối cùng đối chiếu `apiOutputSettings`. Ghép driver ↔ thiết bị chỉ qua nút "Ghép" (`settings/AsioEndpointPairPicker.svelte`), chọn driver trong thẻ ASIO không ghi link.
- **Thiết lập lần đầu (`stores/setup-wizard.svelte.ts`, `components/setup/*`):** tự mở chỉ khi chưa có cờ `bitmusic.setupCompleted` (localStorage, đọc/ghi trong try/catch) **và** `apiOutputSettings` còn mặc định (`backend` WASAPI, `device_id = null`, `shared_devices` rỗng); user nâng cấp từ 0.1 không tự mở, có nút "Chạy lại thiết lập" trong Cài đặt. Trong lúc wizard mở hoặc đang quyết định mở (`decisionPending`), `App.svelte` không render `IncompatibilityDialog`, `EndpointVolumeLockDialog`, `AddFolderPrompt` và chặn mọi phím tắt. Bước 3 gọi lại `endpoint_volume_status` tới khi `status.endpoint_id` khớp endpoint mong đợi (ASIO → endpoint ghép của driver; WASAPI → id chọn hoặc endpoint mặc định đã phân giải); khác thiết bị → nút khóa vô hiệu. "Bỏ qua" bước 3 gọi `dismissConsent()` để hộp thoại cũ không bật lại ngay.
- **Thư viện (`crates/library/src/query/library_album_queries.rs`, `library_artist_queries.rs`):** `AlbumSummary` thêm `latest_track_id` (`MAX(id)`, "Mới thêm"), `has_dsd`, `all_lossy`, `hi_res` (lossless, không DSD, `COALESCE(effective_bits, bit_depth) >= 24` hoặc `sample_rate > 48000`) tính trong cùng `GROUP BY`. `list_artists` nhóm theo **`album_artist`** (`album_count = COUNT(DISTINCT album)`, cover bài đầu tiên có ảnh). Trang nghệ sĩ = album lọc từ `libraryStore.albums` theo `album_artist` + mục "Xuất hiện trong" (bài tải bằng `TrackFilterDto { artist }`, giữ bài có `album_artist` khác). Sắp xếp/lọc album là hàm thuần `api/album-sort-filter.ts`, lựa chọn lưu ở `ui-prefs`. Trang album nhớ view đã mở nó (`albumReturnView`), tách khỏi `previousView` của màn Đang phát.
- **Câu chữ:** catalog `app/src/lib/api/copy/*.ts` tra theo mã; lỗi Rust theo quy ước `câu chính\u{1F}chi tiết` (xem `docs/design-guidelines.md` §8).

## 11. Ranh giới Độc lập Nền tảng của `bitmusic-engine-core` và `bitmusic-library`

- `bitmusic-engine-core` và `bitmusic-library` không phụ thuộc vào `windows`, `wasapi` hay bất kỳ API hệ điều hành đặc thù nào.
- Mọi khác biệt phần cứng được trừu tượng hóa phía sau trait `AudioOutput` và bộ thương lượng định dạng `negotiate()`.
- Job CI `core-portability` biên dịch và chạy toàn bộ bài kiểm thử của `bitmusic-engine-core`, `bitmusic-library` và `bitmusic-test-fixtures` trên `ubuntu-latest` ở mỗi lần đẩy mã để ngăn chặn rò rỉ kiểu Windows vào lõi engine.
