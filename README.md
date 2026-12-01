# 8bitMusic

**English** · [Tiếng Việt](./README.vi.md)

An open-source music player for Windows that **proves** it is bit-perfect instead of just claiming it. Lossless audio leaves your files and reaches your DAC's driver buffer unchanged, and the player checks that with MD5 hashes.

[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](./LICENSE)
![Platform: Windows 10/11 x64](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-informational.svg)

## Why 8bitMusic

Most "bit-perfect" players ask you to trust a setting. 8bitMusic is built so that the claim can be checked:

- **No floating point on the lossless path.** PCM, FLAC, ALAC, WAV, AIFF and DSD are never converted to `f32`/`f64`. Samples keep their original integer format from the decoder to the driver.
- **Hash-verified output.** A hash tap compares what is written into the driver buffer against the FLAC `STREAMINFO` MD5 and an independent reference, up to the WASAPI / ASIO buffer boundary.
- **An honest badge.** The player shows `● Bit-perfect` only when the whole chain allows it. Lossy or float sources, shared mode, or a lowered Windows volume all show `▲ Không Bit-perfect` (not bit-perfect), with the reason one click away.
- **No silent fallbacks.** The output mode changes only when you change it.

## Features

- **Three output modes, chosen per device**
  - **ASIO**: direct to your DAC's own driver through a minimal hand-written `IASIO` interface, with PCM, DoP and native DSD.
  - **WASAPI Exclusive**: event-driven, no sample-rate conversion, no automatic format conversion.
  - **WASAPI Shared**: for devices that refuse exclusive access. It is clearly marked as not bit-perfect.
- **Formats:** FLAC, ALAC, WAV, AIFF, CAF, MP3, AAC/M4A, Ogg, and DSD (DSF/DFF), up to 32-bit / 768 kHz PCM and DSD64–DSD512 (native DSD over ASIO; DoP up to DSD256).
- **Gapless playback**, including encoder delay trimming for LAME MP3 and iTunes AAC.
- **Windows volume guard.** Windows volume reduces the signal after the player, even on ASIO. 8bitMusic detects it, and with your consent locks the device at 100% so you set loudness on the DAC instead.
- **Music library:** fast folder scanning (10,000 tracks in about 3 seconds), full-text search, album and artist views, cover art, and M3U8 playlists.
- **First-run setup** in three steps: choose your DAC, choose an output mode, and set the Windows volume.
- **Private by design:** fully offline, no telemetry, no analytics, no network connections.

> **Note:** the user interface is currently in **Vietnamese** only.

## Requirements

- Windows 10 (1803 or later) or Windows 11, 64-bit.
- WebView2 Runtime (already present on current Windows; the installer fetches it if missing).
- A USB DAC is recommended. ASIO mode needs the DAC maker's ASIO driver.

Development and hardware testing were done on a **SHANLING ONIX Alpha XI1**. Other DACs should work through WASAPI or ASIO, but they have not been tested as thoroughly yet.

## Installation

Download the latest installer from the [**Releases**](https://github.com/Jura69/8bitMusic/releases) page. Two formats are available:

| Installer | Best for | Notes |
| --- | --- | --- |
| `8bitMusic_<version>_x64-setup.exe` (NSIS) | **Most users** | Installs for the current user into `%LOCALAPPDATA%\Programs\8bitMusic`. No administrator rights needed. |
| `8bitMusic_<version>_x64_en-US.msi` (MSI) | IT admins, managed deployment | Standard Windows Installer package; works with `msiexec`. |

Uninstall from **Settings → Apps → Installed apps**.

### Verify the download

Every release includes `SHA256SUMS.txt`. Compare it with the hash of the file you downloaded:

```powershell
Get-FileHash .\8bitMusic_<version>_x64-setup.exe -Algorithm SHA256
```

### Windows SmartScreen

Releases are not code-signed yet (signing through SignPath Foundation is in progress), so Windows may show *"Windows protected your PC"*. After checking the hash, choose **More info → Run anyway**.

## Getting started

1. Plug in your DAC and open 8bitMusic. The setup guides you through:
   1. **Device:** pick your DAC.
   2. **Output mode:** ASIO is suggested when the DAC has its own driver, otherwise WASAPI Exclusive.
   3. **Windows volume:** turn the volume **on your DAC** down first, then let the app lock Windows volume at 100% for that device. For laptop speakers, choose not to lock.
2. Add a music folder. The library scans it; after adding new files, use **Quét lại** (Rescan) in **Cài đặt** (Settings).
3. Play a track and check the badge. The ⓘ buttons explain each setting in plain words.

You can run the setup again at any time with **Chạy lại thiết lập** (Run setup again) in **Cài đặt** (Settings).

## Build from source

### Prerequisites

- Windows 10/11 x64. On Linux, only the platform-independent core crate (`bitmusic-engine-core`) is built and tested.
- Rust (the version pinned in `rust-toolchain.toml` is installed automatically by `rustup`), with `clippy` and `rustfmt`.
- Visual Studio Build Tools (MSVC) and the Windows SDK.
- Node.js 22 or later, with `npm`.

### Commands

```powershell
# Build the frontend first; the Tauri app embeds app/dist
cd app
npm ci
npm run build
cd ..

# Format, lint, test, and check architecture rules and dependencies
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check

# Run the app in development mode
cd app
npm run tauri dev

# Build the MSI and NSIS installers into target\release\bundle\
npx tauri build --bundles msi,nsis -- --locked
```

### Hardware tests

Tests that play to a real DAC are behind the `hw-tests` feature and must run one at a time:

```powershell
cargo test --workspace --features hw-tests -- --test-threads=1
```

> **Hearing safety:** turn the DAC volume down or unplug your headphones before running hardware tests or `bitmusic-hw-probe play`. Test signals peak at or below −40 dBFS, and `hw-probe play` refuses louder files unless you pass `--allow-loud`.

## Project layout

| Path | Contents |
| --- | --- |
| `crates/engine-core` | Platform-independent decoding, format negotiation, real-time ring buffer, hash verification |
| `crates/output-wasapi` | WASAPI Exclusive and Shared output |
| `crates/output-asio` | ASIO output (PCM, DoP, native DSD) |
| `crates/library` | Library scanning, tags, SQLite + FTS5 search, playlists, cover art |
| `crates/hw-probe` | Command-line tool for probing devices and test playback |
| `crates/arch-guard` | Automated architecture and policy rules |
| `app/` | Desktop app (Tauri 2 + Svelte 5) |

Further reading (Vietnamese): [system architecture](./docs/system-architecture.md), [code standards](./docs/code-standards.md), [design guidelines](./docs/design-guidelines.md), [build and release guide](./docs/deployment-guide.md).

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

- **Authors:** contributors who submit changes through pull requests to [`Jura69/8bitMusic`](https://github.com/Jura69/8bitMusic).
- **Reviewers:** project maintainers review the code and the CI results (`cargo-deny`, `clippy`, tests, bundle) before merging into `main`.
- **Approvers:** the project owner ([`Jura69`](https://github.com/Jura69)) creates the protected `v*` release tags and approves every signing request manually.
- **Verifiable builds:** every installer is built from the public source on a GitHub-hosted runner by [`.github/workflows/release.yml`](./.github/workflows/release.yml), without caches, with `--locked`, with every GitHub Action pinned to a full commit SHA, and with license and advisory checks by `cargo-deny`.

## Privacy

8bitMusic runs entirely on your computer:

- It does **not** collect personal data, send telemetry or crash reports, include analytics, or make any network connections.
- The app's content security policy (`default-src 'self'`) blocks loading fonts, images or scripts from the internet.
- Your library database and playlists are stored only on your own disk.

## License

8bitMusic is free software released under the [GNU General Public License v3.0 or later](./LICENSE). Third-party attributions are listed in [THIRD-PARTY.md](./THIRD-PARTY.md).

ASIO is a trademark of Steinberg Media Technologies GmbH. 8bitMusic is not affiliated with or endorsed by Steinberg.
