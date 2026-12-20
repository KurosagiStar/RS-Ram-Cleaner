# RS Ram Cleaner

Lightweight (~194 KB) Windows RAM cleaner written in pure Rust (`windows-sys` + Win32/GDI+).

## Features
- Circular real-time RAM usage gauge (refreshes every 1s)
- `Clear | ▾` split button with radio selector:
  - **RAM** (`EmptyWorkingSets`)
  - **RAM + Cache** (`EmptyWorkingSets` + `FlushModifiedList` + `PurgeStandbyList`)
- Physical memory & page file monitoring
- Custom frameless dark titlebar with embedded icon and instant hover controls
- Runs as Administrator by default (`requireAdministrator` manifest)
- Auto-hiding status notification after cleaning
- No console window on launch (`windows_subsystem = "windows"`)

## Build
```powershell
cargo +1.100.0-x86_64-pc-windows-msvc build --release
```
Output: `target/release/rs-ram-cleaner.exe`
