# RustFetch

> **A lightweight desktop download manager built in Rust + Tauri v2 with a companion Firefox HLS extension — 5.6 MB standalone binary, ~30 MB idle RAM, 8 parallel range streams, and zero-loss `.part` resume.**

[![CI](https://github.com/eddyvn98/rustfetch/actions/workflows/ci.yml/badge.svg)](https://github.com/eddyvn98/rustfetch/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-Edition%202024-orange?logo=rust)
![Tauri](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)
![Platform](https://img.shields.io/badge/Platform-Windows%2010%2B-0078D6?logo=windows&logoColor=white)
[![License: MIT](https://img.shields.io/badge/License-MIT-10B981)](LICENSE)

Demo Video (54s walkthrough — Extension → IPC → 8-chunk engine → Recovery): **[Watch on YouTube Shorts](https://youtube.com/shorts/u46MHXwBcuQ)** · Portfolio: **[thanhtu.vivutrade.io.vn](https://thanhtu.vivutrade.io.vn/)**

---

## Screenshot

<p align="center">
  <img src="https://thanhtu.vivutrade.io.vn/img/rustfetch-real.jpg" width="760" alt="RustFetch desktop download manager UI" />
</p>

---

## Why I Built This (and Trade-Offs)

Most modern desktop download managers bundle an entire Chromium browser just to show a task list — quietly burning **~300 MB of idle RAM**. **RustFetch** uses the OS native WebView via **Tauri v2** and moves all networking, chunking, rate limiting, and local IPC into native async Rust.

| Decision | Chosen Approach | Trade-Off Accepted |
|---|---|---|
| Desktop shell | **Tauri v2** (OS WebView + Rust backend) | Smaller binary (~5.6 MB release `.exe`) & ~30 MB idle RAM vs. slight WebView rendering differences across OS versions |
| Concurrency engine | **Tokio + `reqwest`** 8-stream HTTP byte-range worker | Requires servers supporting `Accept-Ranges: bytes`; falls back for non-range streams |
| Rate limiting | **Token-bucket limiter** (`src-tauri/src/speed_limiter.rs`) | Clean global bandwidth cap (`Unlimited`, `500 KB/s`, `1 / 2 / 5 MB/s`) with minor per-chunk scheduling jitter |
| Browser bridge | Local `tiny_http` IPC server on **`127.0.0.1:8765`** | Zero external broker or native-messaging registry setup; needs token/origin hardening (see Limitations) |
| Persistence | Local JSON state + `.part` chunk offset verification | Zero database dependency; single-user desktop scope |

---

## Architecture

```mermaid
flowchart LR
    EXT["Browser Extension (MV3)\nbrowser-extension/content.js"] -->|"POST /add_download\n(url, quality, referer, cookies)"| IPC["tiny_http IPC Server\n127.0.0.1:8765 (ipc.rs)"]
    IPC -->|"Tauri emit:\nnew-incoming-download"| UI["Desktop UI (WebView)\nsrc/index.html + main.js"]
    UI -->|"Tauri IPC commands"| CORE["Tokio Async Engine\nrange_engine.rs (8 streams)"]
    CORE --> LIM["Token-Bucket Limiter\nspeed_limiter.rs"]
    LIM --> DISK["Persistent .part Storage\nstorage.rs"]
    CORE -->|"task-completed / progress"| UI
```

### Project Layout
```text
rustfetch/
├── browser-extension/          # Manifest V3 Firefox floating video bar & HLS quality picker
│   ├── manifest.json
│   ├── content.js
│   └── floating_bar.css
├── src/                        # Lightweight vanilla JS/HTML/CSS UI (zero bundler bloat)
│   ├── index.html
│   ├── main.js
│   └── styles.css
├── src-tauri/                  # Native Rust backend (Tauri v2, edition 2024)
│   ├── Cargo.toml              # LTO + opt-level 3 + strip release profile
│   └── src/
│       ├── ipc.rs              # Local HTTP bridge (/add_download, /bring_to_front)
│       ├── range_engine.rs     # 8-concurrent byte-range download & resume engine
│       ├── speed_limiter.rs    # Token-bucket rate limiter
│       ├── storage.rs          # Persistent task metadata & OS download routing
│       ├── models.rs           # Shared task & event structs
│       ├── lib.rs              # Tauri command & event wiring
│       └── main.rs             # Binary entry point
└── .github/workflows/ci.yml    # Automated cargo check
```

---

## Key Engineering Highlights
- **Multi-part range downloads & crash-safe resume:** Persistent `.part` files retain verified byte offsets so dropped connections resume from the exact saved byte.
- **Browser extension HLS detection:** Floating overlay parses `.m3u8` variants (`1080p`, `720p`, `480p`, `Audio M4A`) and forwards `Cookie` + `Referer` headers to reduce CDN `403` errors.
- **Real-time speed waveform UI:** Live bitrate graph rendered cleanly without heavy frontend frameworks.
- **Tiny release footprint:** `[profile.release]` enables `lto = true`, `codegen-units = 1`, `opt-level = 3`, `panic = "abort"`, and `strip = true` (~5.6 MB standalone executable).
- **Smart auto-categorization:** Routes finished downloads into `Video`, `Music`, `Documents`, `Programs`, and `Compressed` subfolders.

---

## Known Limitations & Security Roadmap
- **Local IPC CORS (`ipc.rs`):** `127.0.0.1:8765` currently responds with `Access-Control-Allow-Origin: *` for local dev simplicity. **Next hardening step:** add a per-install bearer token and restrict allowed origins before wider distribution.
- **Extension packaging:** Currently targets **Firefox (Manifest V3)** unpacked loading; Chrome Web Store packaging is on the roadmap.
- **Automated test coverage:** Core logic compiles under strict Rust checks (`cargo check`); unit tests for `speed_limiter.rs` and byte-range boundary math are planned next.

---

## Quickstart (Build from Source)

Requirements: **Rust (`rustup`)**, **Node.js 20+**, and **Tauri v2 system prerequisites**.

```bash
npm install
cargo check --manifest-path src-tauri/Cargo.toml
npm run tauri build
```

Release binary outputs to `src-tauri/target/release/rustfetch.exe`.

### Load the Firefox Extension
1. Open `about:debugging#/runtime/this-firefox` in Firefox.
2. Click **Load Temporary Add-on...** and select `browser-extension/manifest.json`.
3. Launch **RustFetch** so the local IPC listener binds on `127.0.0.1:8765`.
4. Play any compatible video stream; the floating download bar appears at the top-right corner.

---

## Related Repositories
- [**hyperos-plus**](https://github.com/eddyvn98/hyperos-plus) — Privacy-first Kotlin Compose Dynamic Island (`0` Internet / `0` Accessibility, CI green).
- [**mcp-local-first-ai-assistant**](https://github.com/eddyvn98/mcp-local-first-ai-assistant) — Local-first TypeScript MCP memory server (`Qdrant` + local JSON, CI green).
- [**mimi-architecture**](https://github.com/eddyvn98/mimi-architecture) — Architecture & payment-safety spec for Mimi (no-root Android AI agent).

## License
Released under the [MIT License](LICENSE). Built by [Tu Thanh (`eddyvn98`)](https://github.com/eddyvn98).
