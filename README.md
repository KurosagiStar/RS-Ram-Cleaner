<div align="center">

<img src="assets/icon.png" width="84" alt="RS Ram Cleaner icon" />

# RS Ram Cleaner

Ultra-lightweight (**~194 KB**) Windows RAM cleaner built in pure Rust with Win32 & GDI+.

[![Release](https://img.shields.io/github/v/release/KurosagiStar/RS-Ram-Cleaner?color=f05a28&style=flat-square)](https://github.com/KurosagiStar/RS-Ram-Cleaner/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Windows-1d1e22?style=flat-square&logo=windows)](https://github.com/KurosagiStar/RS-Ram-Cleaner)
[![Size](https://img.shields.io/badge/size-~194%20KB-f05a28?style=flat-square)](https://github.com/KurosagiStar/RS-Ram-Cleaner/releases/latest)
[![Rust](https://img.shields.io/badge/built%20with-Rust-2b2c30?style=flat-square&logo=rust)](https://www.rust-lang.org)

<br />

<img src="assets/preview.png" width="270" alt="RS Ram Cleaner UI preview" />

</div>

---

## Features

- **Real-time monitoring** — Smooth anti-aliased circular gauge refreshing every second (`GlobalMemoryStatusEx`).
- **Two cleaning modes** via the `Clear | ▾` split button:
  - **RAM** — Calls `EmptyWorkingSets` to trim inactive process working sets.
  - **RAM + Cache** — Calls `EmptyWorkingSets`, `FlushModifiedList`, and `PurgeStandbyList`.
- **Safe by design** — Never terminates processes or touches kernel non-paged pools.
- **Physical memory & Page file** cards with live usage readout.
- **Auto-hiding status feedback** — Shows freed MB after each clean and clears automatically after 4 seconds.
- **Native frameless dark UI** — Custom draggable titlebar with instant hover controls and embedded icon.
- **Admin elevation included** — Built-in `requireAdministrator` manifest for `SeProfileSingleProcessPrivilege`.
- **Zero bloat** — No console window, no runtime dependencies, single **~194 KB** `.exe`.

## Download

Grab the latest binary from [Releases](https://github.com/KurosagiStar/RS-Ram-Cleaner/releases/latest).

## Build from source

Requires Rust (MSVC toolchain on Windows):

```powershell
git clone https://github.com/KurosagiStar/RS-Ram-Cleaner.git
cd RS-Ram-Cleaner
cargo build --release
```

Output: `target/release/rs-ram-cleaner.exe`

> [!NOTE]
> Windows manages Standby RAM automatically to speed up app launches. Forcing a full cache purge frees RAM immediately, though recently closed apps may reload briefly from disk/SSD.

## License

MIT
