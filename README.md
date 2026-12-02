# MC Server Manager

Cross-platform Minecraft server manager built with **Tauri 2 + React/TypeScript**.

Create Vanilla or Paper instances, download/install `server.jar`, start/stop the Java process, view a live console, and edit `server.properties`.

## Features (MVP)

- Create server instances (name, type, version, folder, RAM)
- Import an existing server folder (detect jar / EULA, then manage it)
- Download & install **Vanilla**, **Paper**, **Fabric**, **Quilt**, **Forge**, or **NeoForge**
- Accept Minecraft EULA and write `eula.txt`
- Start / stop with live console I/O
- Edit `server.properties`
- Manage **mods** (Fabric/Quilt/Forge/NeoForge) or **plugins** (Paper): add, enable/disable, delete
- Advanced launch settings with recommended JVM presets (Aikar's, G1GC Modded, etc.)
- Multi-language UI: 繁體中文 / English
- Detect system Java and link to Adoptium if missing

## Prerequisites (developers)

### All platforms

- [Node.js](https://nodejs.org/) 18+
- [Rust](https://rustup.rs/) (stable)

### Windows

- [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) (Desktop development with C++)
- WebView2 (usually preinstalled on Windows 10/11)

### macOS

- Xcode Command Line Tools: `xcode-select --install`

### End users

- No extra runtime for the app itself (WebView2 on some older Windows installs)
- A **Java JDK/JRE** is required to run Minecraft servers (the app detects Java and can open Adoptium)

## Develop

```bash
npm install
npm run tauri dev
```

## Build executables

Tauri builds **native binaries for the current OS**.

### Windows (produces `.exe` installer)

```bash
npm run tauri build
```

Artifacts (typical locations):

- `src-tauri/target/release/mc-server-manager.exe`
- `src-tauri/target/release/bundle/nsis/MC Server Manager_0.1.0_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/MC Server Manager_0.1.0_x64_en-US.msi`

### macOS (produces `.app` / `.dmg`)

**Must build on a Mac** (Tauri cannot cross-compile macOS apps from Windows/Linux).

```bash
# once
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
npm install

# develop / build
npm run tauri dev
npm run tauri build
```

Artifacts:

- `src-tauri/target/release/bundle/macos/MC Server Manager.app`
- `src-tauri/target/release/bundle/dmg/*.dmg`

Optional architecture targets (Apple Silicon / Intel):

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri build -- --target aarch64-apple-darwin
npm run tauri build -- --target x86_64-apple-darwin
```

Or push to GitHub and run **Build macOS** (`.github/workflows/build-macos.yml`) — download the DMG from workflow Artifacts.

Notes on macOS:

- Forge/NeoForge use `run.sh` + `unix_args.txt` (Windows uses `run.bat` + `win_args.txt`); `run.sh` is marked executable after install
- Java is detected via `PATH`, `/usr/libexec/java_home`, and `JavaVirtualMachines`
- Remote web UI needs local network access (`Entitlements.plist` + `Info.plist`)
- Minimum macOS: **11.0**
- First open of an unsigned `.app` may need System Settings → Privacy & Security → Allow
- Java is still required to run Minecraft servers (Adoptium / Temurin)

See also `release/macos/README.txt`.

## Data location

Instance metadata is stored under the OS app data directory:

- Windows: `%APPDATA%\mc-server-manager\instances.json`
- macOS: `~/Library/Application Support/mc-server-manager/instances.json`

Choose a shared **servers install folder** with **Browse…**. Each instance is created as a subfolder named after the server, for example:

```text
D:\mc-servers\
  Survival\
  Creative\
```
