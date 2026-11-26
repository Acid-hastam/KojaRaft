# KojaRaft?! (کجا رفت؟!)

<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" height="96" alt="KojaRaft Logo" />
</p>

<p align="center">
  <strong>Ultra-minimal, high-performance real-time desktop network bandwidth and data consumption monitor for Windows 10/11 (x64).</strong><br>
  Built with Rust + Tauri v2, React 19, and Tailwind CSS.
</p>

<p align="center">
  <a href="https://github.com/Acid-hastam/KojaRaft/releases"><img src="https://img.shields.io/badge/Release-v1.1.0-0088cc?style=flat-square&logo=windows" alt="Release v1.1.0" /></a>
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

## 🛰️ v1.1.0 MikroTik RouterOS & Gateway Split-Tunneling Engine

Version 1.1.0 introduces native deep integration with **MikroTik RouterOS (v7 REST API)**, bridging local desktop telemetry with edge router observability:
- **Dual SpeedTicker (Host vs. Router WAN):** Real-time side-by-side telemetry pill displaying local host bandwidth alongside total MikroTik WAN interface throughput (`/rest/interface/monitor-traffic`). Instantly detect when background LAN devices saturate the gateway.
- **Firewall Address List Correlation (`MT_VPN` & `MT_DIR`):** Correlates active socket destination endpoints against MikroTik firewall address lists (e.g., `vpn_traffic`, `iran_ips`, `bypass_list`) to accurately classify gateway-level routing decisions directly on process rows with neon cyan `[MT-VPN]` and subtle `[MT-DIR]` badges.
- **1-Click Dynamic IP Routing:** Add any socket destination IP directly to MikroTik address lists (such as `Bypass-VPN` or `Tunnel-VPN`) straight from the socket drawer in the UI.
- **Asynchronous Non-Blocking Engine:** Background cached polling ensures that even if the router is temporarily unreachable, KojaRaft's 1000ms telemetry loop continues ticking with zero UI stutter.
- **`Behbahans_Night` Design Language:** Custom obsidian glass settings modal (`#090A0E`, `#111319`, `#38bdf8`) with real-time ping test, WAN interface picker, and status beacon in the titlebar.

---

## 📦 Download & Run

Download the latest portable release:

👉 **[Download KojaRaft v1.1.0 (Windows x64)](release/KojaRaft-v1.1.0-windows-x64.zip)**

*No installation required. Extract and launch `KojaRaft.exe`.*

---

## 🛠️ Architecture

```
KojaRaft/
├── src-tauri/
│   ├── src/
│   │   ├── mikrotik_client.rs   # Async MikroTik RouterOS v7 REST API client & cache
│   │   ├── network_monitor.rs   # Windows IP Helper, GetBestInterface, EStats, WireSock & MikroTik routing
│   │   ├── process_info.rs      # Process metadata, WorkingSet memory, Win32 icon extraction to PNG
│   │   ├── commands.rs          # Tauri IPC handlers (MikroTik configs, window controls, elevation)
│   │   ├── lib.rs               # 1000ms background telemetry thread & System Tray integration
│   │   └── main.rs              # Application entrypoint
│   ├── icons/                   # Custom obsidian cyan pulse radar icons (ICO, PNG, ICNS)
│   └── tauri.conf.json          # Frameless, compact window (380x540px)
├── src/
│   ├── components/
│   │   ├── TitleBar.tsx         # Memoized 144Hz drag titlebar with MikroTik status beacon
│   │   ├── SpeedTicker.tsx      # Dual host vs. router WAN speed ticker
│   │   ├── ProcessRow.tsx       # Live speeds, [MT-VPN] / [MT-DIR] route pills, 1-click router add
│   │   ├── MikroTikModal.tsx    # Behbahans_Night floating glass RouterOS configuration modal
│   │   └── RadarIdle.tsx        # Minimal animated radar ping when network is idle
│   ├── types.ts                 # TypeScript data definitions & MikroTik interfaces
│   ├── utils/format.ts          # Monospace speed & byte formatters
│   ├── App.tsx                  # Core state, sorting, filters, and modal management
│   └── App.css                  # Behbahans_Night obsidian theme & custom scrollbars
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
