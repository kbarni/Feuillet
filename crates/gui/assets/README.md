# App icon and desktop entry

- `icon-256.png` is built into the binary as the window icon. `icon-512.png`, `icon-128.png` and
  `icon-64.png` are the same picture for desktop integration and packages.
- `feuillet.ico` is the same picture for Windows (16 to 256 px), used by the installer and its shortcuts.
- `feuillet.desktop` describes the app to Linux desktops. Its name matches the window's app id (`feuillet`),
  which is how Wayland desktops show the icon. To install them for your user:

  ```sh
  install -Dm644 crates/gui/assets/feuillet.desktop ~/.local/share/applications/feuillet.desktop
  install -Dm644 crates/gui/assets/icon-512.png ~/.local/share/icons/hicolor/512x512/apps/feuillet.png
  install -Dm644 crates/gui/assets/icon-256.png ~/.local/share/icons/hicolor/256x256/apps/feuillet.png
  ```

  The `Exec` line expects `feuillet` on your `PATH` (for example `cargo install --path crates/gui`).
