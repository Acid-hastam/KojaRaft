# KojaRaft?! (کجا رفت؟!)

<p align="center">
  <img src="src-tauri/icons/128x128.png" width="84" height="84" alt="KojaRaft Logo" />
</p>

<p align="center">
  <strong>Minimal real-time per-app network monitor & VPN route inspector for Windows.</strong><br>
  Built with Rust, Tauri v2, React 19, and Tailwind CSS — styled with <a href="https://github.com/Acid-hastam/Behbahans_night">Behbahans Night</a>.
</p>

<p align="center">
  <a href="https://github.com/Acid-hastam/KojaRaft/releases/latest"><img src="https://img.shields.io/badge/Release-v1.2.0-38BDF8?style=flat-square&logo=windows" alt="Release v1.2.0" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows_10_|_11_(x64)-0B0E14?style=flat-square&logo=windows" alt="Windows x64" />
  <img src="https://img.shields.io/badge/Backend-Rust_+_Tauri_v2-121622?style=flat-square&logo=rust" alt="Rust Tauri" />
  <img src="https://img.shields.io/badge/License-MIT-1E2538?style=flat-square" alt="License" />
</p>

---

## Preview

<table>
  <tr>
    <td align="center"><img src="docs/preview-dark.png" width="380" alt="Behbahans Night Dark Theme" /><br><sub>Dark — Behbahans Night</sub></td>
    <td align="center"><img src="docs/preview-light.png" width="380" alt="Light Theme" /><br><sub>Light — Sky Slate</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/preview-mikrotik-dark.png" width="380" alt="MikroTik Settings Dark" /><br><sub>MikroTik RouterOS (Dark)</sub></td>
    <td align="center"><img src="docs/preview-mikrotik-light.png" width="380" alt="MikroTik Settings Light" /><br><sub>MikroTik RouterOS (Light)</sub></td>
  </tr>
</table>

---

## Highlights

- **Per-App Speed & Usage:** Socket-level tracking via Windows `iphlpapi` & Kernel TCP `EStats` (IPv4/IPv6 TCP + UDP + active window detection).
- **Accurate Route Detection:** Distinguishes `VPN`, `Direct`, `Hybrid`, `MT-VPN`, and `MT-Direct` across WireSock, TUN/WireGuard/OpenVPN/WARP, and local/system proxies.
- **System Separation & Hover Stability:** Separates Windows background/driver services from user apps and locks row order while hovering.
- **MikroTik RouterOS v7 REST:** Live WAN throughput (`Host` vs `Router`), address-list correlation, 1-click IP sync, and auto-cleanup on app exit.
- **Built-in IP & DNS Inspector:** Integrated `ip-api.com` & EDNS resolver check matching the active theme.
- **Themes & Portable Build:** `Dark` (Behbahans Night), `Light`, and `Auto` theme switcher in a single portable Windows executable.

---

## Download

👉 **[Download KojaRaft v1.2.0 (Windows x64)](https://github.com/Acid-hastam/KojaRaft/releases/latest)** · [Direct Zip](release/KojaRaft-v1.2.0-windows-x64.zip)

*Extract and run `KojaRaft.exe` — run as Administrator for exact per-socket Kernel EStats.*

---

## Build from Source

```bash
npm install
npm run tauri dev                  # Development
npx tauri build --no-bundle        # Release binary -> src-tauri/target/release/kojaraft.exe
```

## License

[MIT](LICENSE)
