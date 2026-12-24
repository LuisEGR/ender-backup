# Ender for desktop

A native window for the ender-backup server, in Rust with [GPUI](https://www.gpui.rs), and a
tray/menu-bar icon.

- The Go server (`../server`) is bundled next to the app and started with `serve -desktop`. It
  prints `ENDER_BACKUP_URL=…` and the app talks to its local API there, the one the server's own
  settings page uses. If a server is already running on the configured port (e.g. the one
  `scripts/service` installs), the app shows that one instead of starting a second.
- Closing the window keeps Ender in the tray so phones can keep backing up; **Quit Ender** in
  the tray menu stops the server. The server also exits if the app dies (it watches its stdin).
- A phone that asks to pair gets a small window of its own, also with the main one closed.
- Tray menu: Open Ender, Start at login (starts hidden, in the tray), Quit Ender.
- Texts are English in the code; `assets/es.json` translates them. The settings page
  (`../server/ui.html`), for servers without the app, has its own copy of the texts.

## Build

Needs Go and Rust 1.100 or newer (`rustup`), plus the MSVC build tools on Windows, Xcode on macOS, or on
Debian/Ubuntu `libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev`.

```sh
cargo run      # builds the server too
cargo test
```

Installers go to `dist/`, for the system they are built on:

```sh
cargo install cargo-packager --version 0.11.8 --locked
cargo build --release
cargo packager --release --formats nsis,wix      # Windows: setup .exe and .msi
cargo packager --release --formats app,dmg       # macOS (over SSH, set CI=true: it otherwise scripts Finder)
cargo packager --release --formats deb,appimage  # Linux; the .rpm: cargo generate-rpm -o dist/
```

Video compression uses the computer's own `ffmpeg` (found on PATH), as with the plain server.

## Signing

- **macOS:** signed with a Developer ID Application certificate and notarized, by
  `.github/workflows/build.yml`. By hand, add `signing-identity = "Developer ID Application: <name>
  (<team>)"` under `[package.metadata.packager.macos]` in `Cargo.toml` and package with
  `APPLE_KEYCHAIN_PROFILE=<profile>`, then `xcrun notarytool submit <dmg> --keychain-profile
  <profile> --wait` and `xcrun stapler staple <dmg>`.
- **Windows:** not signed yet, so SmartScreen shows "Windows protected your PC" (More info ›
  Run anyway).
