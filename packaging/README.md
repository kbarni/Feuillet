# Packages and releases

`.github/workflows/release.yml` builds:

| Package | Built from | Runs on |
|---|---|---|
| `feuillet_amd64.deb` | `[package.metadata.deb]` in `crates/gui/Cargo.toml` | Ubuntu 24.04+, Debian 13+ (x86-64) |
| `Feuillet-x86_64.AppImage` | `appimage/build.sh`; one file to make executable and run, nothing to install | Linux with glibc 2.39+ (Ubuntu 24.04+, Debian 13+, Fedora 40+; x86-64) |
| `Feuillet-x86_64.flatpak` | `flatpak/` | Any x86-64 Linux with Flatpak (the runtime comes from Flathub) |
| `Feuillet-x86_64-setup.exe` | `windows/feuillet.iss` (Inno Setup) | 64-bit Windows 10 and 11 |
| `Feuillet-universal.dmg` | `macos/` | macOS 11+, Apple silicon and Intel |

Each one has the three programs: the desktop app, `feuillet-tui` (in the terminal) and `feuillet-cli` (for scripts,
and the MCP server for AI agents). To start the last two:

| Package | `feuillet-tui` and `feuillet-cli` |
|---|---|
| Debian | by their names |
| AppImage | `./Feuillet-x86_64.AppImage --tui` or `--cli`, or links to it with their names |
| Flatpak | `flatpak run --command=feuillet-tui io.github.kbarni.Feuillet` (or `feuillet-cli`) |
| Windows | *Feuillet (terminal)* in the Start menu; both are in `%LOCALAPPDATA%\Programs\Feuillet` |
| macOS | in `/Applications/Feuillet.app/Contents/MacOS/` |

An AI agent starts the MCP server with that command followed by `mcp --library FOLDER`.

## Making a release

1. Set `version` in the root `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, commit, and push.
2. Tag that commit and push the tag: `git tag v0.1.0 && git push origin v0.1.0`. The tag must match the version.
3. The workflow runs the tests, builds the packages and makes a **draft** release with them and `SHA256SUMS`.
   Try the packages, edit the notes, then publish the draft on GitHub.

The packages in a release have no version in their names, so the website's links
(`releases/latest/download/NAME`) always lead to the newest. Don't rename them.

To build the packages without a release, run the workflow by hand from the Actions tab; they are the run's
artifacts. A pull request that changes `packaging/` or the workflow builds them too.

## Not signed yet

The packages carry no paid certificate, so the systems warn on first start:

- **Windows:** SmartScreen says the publisher is unknown: *More info*, then *Run anyway*.
- **macOS:** Gatekeeper blocks the app: *System Settings → Privacy & Security → Open Anyway*.
