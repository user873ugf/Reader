# MyApp app icon (placeholder)

<img src="myapp-small.svg" alt="MyApp app icon: a generic page on a blue tile" width="128">

**PLACEHOLDER.** These icons are generic stand-ins (a white page on a blue rounded tile) until the new
project has its own artwork. They contain no artwork from any earlier project.

**Tile:** `viewBox="0 0 512 512"`, a rounded square with `rx=112`. Windows and Linux icons use the
full-bleed tile. macOS icons put it on Apple's grid (an 824 px body centred on a transparent 1024 px
canvas). The nightly variants use a darker blue tile.

Licence: [LICENSE.txt](LICENSE.txt) (`MIT OR Apache-2.0`, like the repo).

## Files

| File | What it is |
|---|---|
| `myapp.svg` | the master vector |
| `myapp-small.svg` | a copy of the master for places such as this README |
| `myapp-1024.png` | 1024 px on Apple's grid; also the runtime Dock icon on macOS |
| `myapp.icns` | macOS icon |
| `myapp.ico` | Windows icon (16–256 px), embedded in `myapp.exe` by `apps/myapp/build.rs` |
| `myapp-nightly-1024.png`, `myapp-nightly.png`, `myapp-nightly.ico`, `myapp-nightly.icns` | nightly-channel variants |
| `myapp-document.svg` | Windows PDF file icon master: a page outline with a coloured band |
| `myapp-document.ico` | Windows PDF file icon (16–256 px), embedded as resource 2 in `myapp.exe` |
| `hicolor/<n>x<n>/apps/com.example.myapp.png` | Linux hicolor theme, 16–512 px; the 256 px one is the runtime icon on Windows and Linux |
| `hicolor/scalable/apps/com.example.myapp.svg` | Linux scalable icon (copy of the master) |

Where it shows: `apps/myapp/src/main.rs` sets the window icon (Dock, taskbar, Alt-Tab, launcher) and the
Wayland app id `com.example.myapp`; `packaging/linux/com.example.myapp.desktop` names the
hicolor icon. Windows PDF files use resource 2 (`"myapp.exe",-2`) when MyApp is chosen as the default
reader; the app keeps resource 1. The document icon is covered by [LICENSE-document.txt](LICENSE-document.txt).

## Regenerate

When the real artwork exists, replace `myapp.svg` and `myapp-document.svg` and run:

```sh
packaging/icons.sh        # needs resvg and python3; iconutil (macOS) for the .icns
cargo xtask assets        # then update the sha256 values in ATTRIBUTION.toml and run with --write
```
