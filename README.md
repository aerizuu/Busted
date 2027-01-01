# Busted

<img src="launcher/public/brand/logo.png" alt="Busted Logo" width="140" />

**Busted** (`v0.0.3`) is a custom desktop launcher and Windows compatibility runtime for launching and configuring the title on PC, built with Rust and Tauri.

> [!NOTE]
> No game files or copyrighted assets are included in this repository. You need your own copy of the title to run it.

## Highlights (`v0.0.3`)

- **Obsidian Theme & Busted Branding:** Black-to-gray (`obsidian`) gradient UI across the launcher, boot splash, icons, and in-game overlays (**F9** / **F10**).
- **16 Launcher Languages (including Bahasa Indonesia):** Built-in localization across **Play**, **Settings**, **Saves**, **Mods**, and **System**.
- **Discord Rich Presence:** Connects to the local Discord client automatically, displaying the Busted logo, `"In Busted Launcher"` while idle, and `"Playing GTA VI With Busted"` with a live session runtime timer while playing.
- **Automated System & Runtime Setup:** Verifies PC health checks (Windows pagefile, NVIDIA shader cache profile, DXR, shader pack audit, VRAM preset recommendations) and downloads/verifies third-party runtimes (`D3D12 Agility SDK`, `SDL3`, `DLSS`, `FSR`, `XeSS`, `Streamline`, `MFG-Unlocker`) beside `busted.exe` via SHA-256 checksums.
- **Portable Mode:** Place an empty `busted-portable.txt` file beside `busted-launcher.exe` before first launch to keep launcher settings next to the executable instead of `%APPDATA%`.

## Requirements

- **OS:** Windows 10 or Windows 11 (64-bit) with an AVX2-capable CPU. *(Experimental Linux support via Proton / Wine is documented in [linux/README.md](linux/README.md).)*
- **GPU:** DirectX 12 graphics card with at least 8 GB VRAM (NVIDIA RTX or AMD Radeon RX 6000+).
- **Title Files:** Your own installation of the Xbox Series title.

## Run in Development

Prerequisites:

- Rust toolchain via `rustup` (matching [rust-toolchain.toml](rust-toolchain.toml))
- Visual Studio Build Tools (C++ x64 workload + Windows SDK)
- Node.js (v24+) and WebView2 Runtime
- DirectX Shader Compiler (`DXC`) if compiling full release packages/shaders

Start the launcher UI + Tauri backend in development mode:

```powershell
cd launcher
npm install --no-package-lock
npx tauri dev
```

Frontend checks and Rust tests:

```powershell
cd launcher
npm run build
npm test

cd src-tauri
cargo test --locked
```

## Runtimes & Packaging Scripts

Runtime DLLs (`D3D12/`, `dlss/`, `fsr/`, `streamline/`, `SDL3.dll`) and compiled executables are excluded from Git. You can either let the launcher download them automatically via **System** / `autoRuntimes`, or fetch them manually:

```powershell
.\scripts\get-runtimes.ps1 -Destination "<folder-containing-busted.exe>"
```

Full release packaging (builds `busted.exe`, `busted-launcher.exe`, shaders, and archives into `dist/`):

```powershell
.\scripts\build-release.ps1
```

Additional technical documentation lives locally in [CHANGELOG.md](CHANGELOG.md), [docs/busted-guide.md](docs/busted-guide.md), [linux/README.md](linux/README.md), and [native/README.md](native/README.md).

## License & Credits

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE) for full license terms.

Built upon upstream open-source work by `skuza`, `ClemEsBot1`, `CoinTosser` (native renderer base, see [native/NOTICE.md](native/NOTICE.md)), and all community contributors listed in [CHANGELOG.md](CHANGELOG.md).
