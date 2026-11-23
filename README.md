# KojaRaft?! (کجا رفت؟!)

<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" height="96" alt="KojaRaft Logo" />
</p>

<p align="center">
  <strong>Ultra-minimal, high-performance real-time desktop network bandwidth and data consumption monitor for Windows 10/11 (x64).</strong><br>
  Built with Rust + Tauri v2, React 19, and Tailwind CSS.
</p>

<p align="center">
  <a href="https://github.com/Acid-hastam/KojaRaft/releases"><img src="https://img.shields.io/badge/Release-v1.0.0-0088cc?style=flat-square&logo=windows" alt="Release v1.0.0" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows_10_|_11_(x64)-111319?style=flat-square&logo=windows" alt="Platform" />
  <img src="https://img.shields.io/badge/Backend-Rust_2024_+_Tauri_v2-black?style=flat-square&logo=rust" alt="Rust Tauri" />
  <img src="https://img.shields.io/badge/CPU_Usage-%3C_0.5%25-00e5ff?style=flat-square" alt="Low CPU" />
  <img src="https://img.shields.io/badge/License-MIT-gray?style=flat-square" alt="License" />
</p>

---

## 📸 Preview

<p align="center">
  <img src="docs/preview-main.svg" width="400" alt="KojaRaft Main Interface" />
  &nbsp;&nbsp;&nbsp;&nbsp;
  <img src="docs/preview-drawer.svg" width="400" alt="KojaRaft Endpoint Drawer" />
</p>

---

## 🛰️ Why KojaRaft?!

When running system VPNs (WireSock, Clash, Sing-box, v2ray, WireGuard, WARP, Hiddify) or local proxies on Windows:
- **The Problem:** Traditional packet sniffers attribute 100% of network traffic to the VPN executable itself, completely blinding users from knowing which apps (Chrome, Steam, Telegram, Spotify, background updates) are actually consuming bandwidth.
- **The Solution:** **KojaRaft?!** operates at the **Socket & Process (PID) level** via the Windows IP Helper API (`iphlpapi.dll`) and kernel TCP statistics (`GetPerTcpConnectionEStats`). It monitors every established connection, extracts executable icons directly from process memory, and attributes exact real-time download/upload bytes to the originating process.

---

## ✨ Key Features

- **⚡ Live Download & Upload Speeds Per App:** Real-time download (`↓ MB/s`) and upload (`↑ KB/s`) rates for every active process, updating smoothly at 1-second intervals.
- **🎯 Intelligent VPN & Split-Tunnel Classifier:**
  - **WireSock Native Integration:** Parses active WireSock configs and profiles (`DisallowedApps`, `AllowedApps`). Bypassed applications (like Steam, Deadlock, TeamSpeak) are accurately marked as direct (`[DIR]`), while tunneled apps (Telegram, Discord, Spotify) show as `[VPN]`.
  - **Local Proxies & TUN Adapters:** Detects loopback proxies (`127.0.0.1:10808`, `127.0.0.1:7890`), Fake-IP ranges (`198.18.0.0/15`), and virtual VPN subnets (`100.64.0.0/10`, `172.19.0.0/16`).
- **📊 Interactive Telemetry Sorting:**
  - Click **`Speed / Data`** to toggle between **Total Session Data (`DATA ↓`)** (spot top bandwidth hogs with zero list jumping) and **Realtime Speed (`SPEED ↓`)**.
  - Click **`Application`** to sort alphabetically.
- **📋 1-Click IP Address Copying:** Click any remote IP in the expanded socket drawer to copy it directly to your clipboard with an instant visual `✓ Copied!` confirmation.
- **🔄 GitHub Update Checker:** Automatic silent check on launch + 1-click manual check from the footer or system tray, presenting sleek update notification banners with direct release download links.
- **🛡️ Clean Wildcard Filtering:** Automatically strips listening and unrouted `0.0.0.0:0` wildcard sockets, leaving only real, active external communication endpoints.
- **🌌 Obsidian Desktop Aesthetic:** Inspired by minimalist tools like *foshorde* with deep space obsidian surfaces (`#08090C`, `#111319`), hairline cyan accents, frameless 144Hz zero-lag drag region, and zero annoying browser right-click menus.
- **🪶 Ultra-Lightweight Footprint:** Single portable executable under 5 MB, idle memory < 35 MB, and CPU usage strictly below 0.5%.

---

## 📦 Download & Run

Download the latest portable release:

👉 **[Download KojaRaft v1.0.0 (Windows x64)](release/KojaRaft-v1.0.0-windows-x64.zip)**

*No installation required. Extract and launch `KojaRaft.exe`.*

---

## 🛠️ Architecture

```
KojaRaft/
├── src-tauri/
│   ├── src/
│   │   ├── network_monitor.rs   # Windows IP Helper, GetBestInterface, EStats, WireSock split-tunnel
│   │   ├── process_info.rs      # Process metadata, WorkingSet memory, Win32 icon extraction to PNG
│   │   ├── commands.rs          # Tauri IPC handlers (window management, elevation, stats reset)
│   │   ├── lib.rs               # 1000ms background telemetry thread & System Tray integration
│   │   └── main.rs              # Application entrypoint
│   ├── icons/                   # Custom obsidian cyan pulse radar icons (ICO, PNG, ICNS)
│   └── tauri.conf.json          # Frameless, compact window (380x540px)
├── src/
│   ├── components/
│   │   ├── TitleBar.tsx         # Memoized 144Hz drag titlebar with native window controls
│   │   ├── SpeedTicker.tsx      # Global network speed ticker & total session counter
│   │   ├── ProcessRow.tsx       # Live download/upload speed, route pills, click-to-copy drawer
│   │   └── RadarIdle.tsx        # Minimal animated radar ping when network is idle
│   ├── types.ts                 # TypeScript data definitions
│   ├── utils/format.ts          # Monospace speed & byte formatters
│   ├── App.tsx                  # Core state, sorting, filters, and contextmenu lock
│   └── App.css                  # Obsidian color theme & custom scrollbars
```

---

## 🔨 Building from Source

### Prerequisites
- [Rust](https://rustup.rs/) (1.80+ with MSVC toolchain)
- [Node.js](https://nodejs.org/) (v18+)
- Windows 10 / 11 (x64)

### Development
```bash
# Install dependencies
npm install

# Start development mode
npm run tauri dev
```

### Production Build
```bash
# Build standalone release binary
npx tauri build --no-bundle
```
The optimized executable will be generated at `src-tauri/target/release/kojaraft.exe`.

---

## 📄 License

Distributed under the [MIT License](LICENSE).
