# Tiêu chuẩn Mã nguồn (Code Standards)

Tài liệu này quy định các tiêu chuẩn lập trình, an toàn bộ nhớ, xử lý lỗi và quy trình kiểm tra bắt buộc đối với toàn bộ mã nguồn trong repository **8bitMusic**.

---

## 1. Giấy phép và Định danh Tệp

- **SPDX Header bắt buộc:** Mọi tệp nguồn Rust (`.rs`) phải có dòng đầu tiên là:
  ```rust
  // SPDX-License-Identifier: GPL-3.0-or-later
  ```
- **Quy ước đặt tên:**
  - Tên crate trong workspace dùng tiền tố `bitmusic-` và `kebab-case` (ví dụ: `bitmusic-engine-core`).
  - Tên tệp và module Rust dùng `snake_case` mô tả rõ chức năng (ví dụ: `rt_ring_reader.rs`, `sample_packing.rs`).
- **Giới hạn kích thước tệp:** Mỗi tệp mã nguồn không vượt quá **200 dòng**. Khi tệp vượt ngưỡng này, phải tách thành các module con theo ranh giới trách nhiệm rõ ràng.

---

## 2. Lints và Quy tắc `unsafe`

Workspace bật các lint nghiêm ngặt trong `[workspace.lints]` tại `Cargo.toml` gốc:

- `unsafe_op_in_unsafe_fn = "deny"`: Bên trong một `unsafe fn`, các thao tác không an toàn vẫn phải được đặt trong khối `unsafe { ... }` tường minh có phạm vi nhỏ nhất có thể.
- `clippy::all = "deny"` (với `-D warnings` trên CI).
- `clippy::undocumented_unsafe_blocks = "deny"`: **Mọi** khối `unsafe` và `unsafe impl` bắt buộc có chú thích `// SAFETY:` ngay phía trên, giải thích rõ các điều kiện bất biến về con trỏ, thời gian sống (lifetime), căn chỉnh bộ nhớ (alignment), và đồng bộ hóa luồng (thread/COM apartment).

Ví dụ hợp lệ:

```rust
// SAFETY: `ptr` được cấp phát bởi `GetBuffer` cho đúng `frames` khung mẫu
// và còn hiệu lực cho tới lệnh gọi `ReleaseBuffer` ngay bên dưới trên cùng luồng RT.
unsafe {
    std::ptr::copy_nonoverlapping(src.as_ptr(), ptr, byte_len);
}
```

---

## 3. Quy tắc cho Luồng Thời gian thực (Real-Time Audio Thread)

Trong các hàm chạy trên luồng callback/render âm thanh (`rt_ring_reader`, callback WASAPI event, callback ASIO `bufferSwitch`):

1. **Không Panic:** Tuyệt đối không dùng `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, hoặc phép chia/chỉ mục mảng có khả năng panic. Mọi nhánh bất thường phải xử lý bằng giá trị trả về, ghi cờ vào `OutputShared::error_code` và phát im lặng an toàn.
2. **Không Cấp phát Động:** Không tạo `Vec`, `Box`, `String`, `Arc`, không gọi `format!`/`println!`/`eprintln!`.
3. **Không Khóa (Lock-Free):** Không dùng `Mutex`, `RwLock`, `Condvar`, hay kênh chặn (`mpsc`). Chỉ dùng hàng đợi vòng `rtrb` và các phép toán nguyên tử (`std::sync::atomic`).
4. **Không Gọi Hệ thống Chặn:** Không đọc/ghi tệp, không cấp phát đối tượng COM mới, không gọi IPC Tauri trong callback.

---

## 4. Xử lý Lỗi và Kiểm thử

- **Xử lý lỗi:** Các hàm ở tầng giải mã, thư viện và điều khiển thiết bị phải trả về `Result<T, E>` với kiểu lỗi có cấu trúc rõ ràng; không nuốt lỗi. Với bộ giải mã gọi thư viện bên thứ ba trên tệp không tin cậy, bọc `std::panic::catch_unwind` theo từng packet để tránh làm sập ứng dụng.
- **Kiểm thử phần cứng (`hw-tests`):**
  - Mọi bài test chạm DAC thật phải nằm sau feature `hw-tests`.
  - Mọi tín hiệu phát ra phần cứng bắt buộc đi qua `hw_safe_signal()` (đỉnh ≤ -40 dBFS).
  - Luôn thực thi tuần tự với `-- --test-threads=1`.

---

## 5. Quy tắc Git và Commit

- Định dạng thông điệp commit theo chuẩn **Conventional Commits** (`feat(engine-core): ...`, `fix(output-wasapi): ...`, `test(output-asio): ...`). Không đưa tham chiếu AI vào commit message.
- Trước mỗi commit phải đảm bảo xanh toàn bộ cổng kiểm tra:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo test --workspace --locked`
  - `cargo deny check`
  - `cargo test -p bitmusic-arch-guard --locked` (luật kiến trúc; nằm sẵn trong `cargo test --workspace`)
