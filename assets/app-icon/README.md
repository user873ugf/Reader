# MyApp app icon

<img src="myapp-small.svg" alt="MyApp app icon: a white ring between two quarter arcs, on black" width="128">

The program's logo: a white ring between two quarter arcs, on a black ground. The project's owner supplied it as a
1024 px picture; `myapp.svg` draws the same shapes as vectors. `docs/brand/logo.svg` is the same drawing for the About
window.

**Ground:** `viewBox="0 0 512 512"`, a full-bleed black square. Windows and Linux icons use it as it is. macOS icons put
it on Apple's grid (an 824 px body with round corners, centred on a transparent 1024 px canvas). The nightly variants
have a grey ground.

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
| `myapp-document.svg` | Windows PDF file icon master: a page outline that carries the logo |
| `myapp-document.ico` | Windows PDF file icon (16–256 px), embedded as resource 2 in `myapp.exe` |
| `hicolor/<n>x<n>/apps/com.example.myapp.png` | Linux hicolor theme, 16–512 px; the 256 px one is the runtime icon on Windows and Linux |
| `hicolor/scalable/apps/com.example.myapp.svg` | Linux scalable icon (copy of the master) |

Where it shows: `apps/myapp/src/main.rs` sets the window icon (Dock, taskbar, Alt-Tab, launcher) and the
Wayland app id `com.example.myapp`; `packaging/linux/com.example.myapp.desktop` names the
hicolor icon. Windows PDF files use resource 2 (`"myapp.exe",-2`) when MyApp is chosen as the default
reader; the app keeps resource 1. The document icon is covered by [LICENSE-document.txt](LICENSE-document.txt).

## Regenerate

After a change to `myapp.svg` or `myapp-document.svg`, run:

```sh
packaging/icons.sh        # needs resvg and python3
cargo xtask assets        # then update the sha256 values in ATTRIBUTION.toml and run with --write
```
