# 8bitMusic desktop app

**English** · [Tiếng Việt](#tiếng-việt)

This folder holds the 8bitMusic desktop app: a [Tauri 2](https://tauri.app/) shell (`src-tauri/`, crate `bitmusic-app`) and a [Svelte 5](https://svelte.dev/) + TypeScript interface built with Vite (`src/`). For what the player does and how to install it, see the [project README](../README.md).

## Layout

| Path | Contents |
| --- | --- |
| `src/lib/api` | Typed wrappers around Tauri commands, shared types, UI copy and pure logic |
| `src/lib/stores` | Application state (Svelte 5 runes) |
| `src/lib/components` | Svelte components |
| `src/lib/__tests__` | Vitest tests |
| `src-tauri/src` | Rust side: IPC commands, bridge to the audio engine and library, settings |
| `src-tauri/tauri.conf.json` | Window, security policy, bundle and installer settings |

Imports flow one way, `api → stores → components`; ESLint enforces it.

## Scripts

Run from this folder, with Node.js 22 or later:

| Command | What it does |
| --- | --- |
| `npm ci` | Install dependencies from the lock file |
| `npm run tauri dev` | Run the app with hot reload (starts Vite on port 5173) |
| `npm run build` | Build the interface into `dist/`; needed before workspace `cargo clippy` or `cargo build` |
| `npm run check` | Type-check Svelte and TypeScript |
| `npm run lint` | ESLint with zero warnings allowed |
| `npm test` | Run the Vitest tests |
| `npx tauri build --bundles msi,nsis -- --locked` | Build the Windows installers |

The Rust toolchain, Windows build requirements and full check list are in the [project README](../README.md#build-from-source).

---

## Tiếng Việt

Thư mục này chứa ứng dụng desktop 8bitMusic: phần vỏ [Tauri 2](https://tauri.app/) (`src-tauri/`, crate `bitmusic-app`) và giao diện [Svelte 5](https://svelte.dev/) + TypeScript build bằng Vite (`src/`). Trình phát làm gì và cài đặt ra sao: xem [README của dự án](../README.vi.md).

### Cấu trúc

| Đường dẫn | Nội dung |
| --- | --- |
| `src/lib/api` | Hàm gọi command Tauri có kiểu, kiểu dùng chung, câu chữ giao diện và logic thuần |
| `src/lib/stores` | Trạng thái ứng dụng (Svelte 5 runes) |
| `src/lib/components` | Component Svelte |
| `src/lib/__tests__` | Test Vitest |
| `src-tauri/src` | Phía Rust: command IPC, cầu nối tới engine âm thanh và thư viện, cài đặt |
| `src-tauri/tauri.conf.json` | Cấu hình cửa sổ, chính sách bảo mật, đóng gói và bộ cài |

Import chỉ đi một chiều `api → stores → components`; ESLint bắt buộc điều này.

### Lệnh

Chạy trong thư mục này, cần Node.js 22 trở lên:

| Lệnh | Tác dụng |
| --- | --- |
| `npm ci` | Cài phụ thuộc theo lock file |
| `npm run tauri dev` | Chạy app có hot reload (mở Vite ở cổng 5173) |
| `npm run build` | Build giao diện vào `dist/`; cần chạy trước `cargo clippy` hoặc `cargo build` toàn workspace |
| `npm run check` | Kiểm tra kiểu Svelte và TypeScript |
| `npm run lint` | ESLint, không cho phép cảnh báo nào |
| `npm test` | Chạy test Vitest |
| `npx tauri build --bundles msi,nsis -- --locked` | Đóng gói bộ cài Windows |

Toolchain Rust, yêu cầu build trên Windows và danh sách lệnh kiểm tra đầy đủ nằm trong [README của dự án](../README.vi.md#build-từ-mã-nguồn).
