# Skimflare

[![Windows build](https://github.com/Majkey25/Skimflare/actions/workflows/windows.yml/badge.svg)](https://github.com/Majkey25/Skimflare/actions/workflows/windows.yml)
[![Latest release](https://img.shields.io/github/v/release/Majkey25/Skimflare?color=067669)](https://github.com/Majkey25/Skimflare/releases/latest)
[![Windows x64](https://img.shields.io/badge/Windows-x64-2563eb)](https://github.com/Majkey25/Skimflare/releases/latest)
[![MIT license](https://img.shields.io/badge/license-MIT-475569)](LICENSE)

**Find the last error in a multi-gigabyte log straight from File Explorer.** Select a file, choose **Preview with Skimflare**, then press **E**. The preview reads backward until it finds `ERROR` and shows the surrounding records.

[Download for Windows x64](https://github.com/Majkey25/Skimflare/releases/latest/download/Skimflare-windows-x64.zip) · [Portable executable](https://github.com/Majkey25/Skimflare/releases/latest/download/Skimflare.exe) · [How we measured it](docs/performance.md)

![Skimflare highlights the last ERROR and its neighboring records at the end of a synthetic 5 GiB log.](docs/last.png)

## Install

1. Download the ZIP and extract it to a new folder. The release includes SHA-256 checksums. The executable and script are unsigned.
2. Open PowerShell in that folder. Review the script and run `./setup.ps1`. The script adds a Start menu shortcut and a file menu command for the current user.
3. Right-click a file. On Windows 11 choose **Show more options → Preview with Skimflare**. You can also use **Shift + F10** to open the classic menu.

For portable use, run `Skimflare.exe`, drop a file on the window, or run `./Skimflare.exe "C:\Logs\service.log"`. Portable use skips setup. No service starts at login. Closing the window ends the process. Your double-click defaults stay in place.

To update, close the preview and run setup from the new extracted folder. To remove an installed copy, close it and run `./setup.ps1 -Uninstall`. Setup stores its receipt and the binary in `%LOCALAPPDATA%\Programs\Skimflare`.

## Use the preview

| Action | Key or control |
| --- | --- |
| Find the last uppercase `ERROR` | E |
| Find exact text, including case | Ctrl + F, then Enter |
| Next or previous match | Enter or Shift + Enter while Find is open |
| Follow a growing log | L or Follow |
| Start or tail | Home or End |
| Jump to a byte position or page | Click the progress bar |
| Scroll or change PDF pages | Wheel, arrows, Page Up or Page Down |
| Switch between text and hex | H |
| Adjust text size | Ctrl + plus, minus or 0 |
| Choose another file | Ctrl + O or drop a file |
| Close Find, then the window | Esc |

The left column shows byte offsets in hexadecimal. Search wraps. Esc cancels an active search. Follow checks file size, modification time and identity every 700 ms, including when a log rotates. Reopen a file to refresh same-size edits.

![Text preview with colored severity levels, byte offsets and the navigation bar](docs/start.png)

## What it opens

- Logs, source code, JSON, CSV and plain text use a window of bytes around the current position. Text wraps, including a single line that spans the file. UTF-8 and BOM-marked UTF-16 are supported. Invalid text can show replacement characters. CSV and JSON stay in source form.
- Binary files open in hex view when the first 8 KiB contain NULs or enough control bytes. Press H to override detection. Find accepts literal text. Hex byte patterns are unsupported.
- PDF pages and image previews use Windows decoders. Image formats include PNG, JPEG, BMP and the first frame of GIF and TIFF. HEIC and WebP depend on installed codecs. Images above 120 megapixels are rejected. Transparent pixels appear over white.

![The second page of the two-page synthetic PDF rendered by Windows](docs/pdf2.png)

### Limits

This is a read-only viewer for local files. It has no editing, Office rendering, password prompt, video player, global Space shortcut or browser engine. A search for missing text can read the entire file. A cloud placeholder can trigger a download through its storage provider. Slow storage can delay navigation. Skimflare never runs scripts embedded in text. Use normal caution with untrusted documents. The Windows decoders run in the preview process.

## Why this design

[PowerToys Peek](https://learn.microsoft.com/en-us/windows/powertoys/peek) and [QuickLook](https://github.com/QL-Win/QuickLook) inspired the workflow. A [Peek report about large source files](https://github.com/microsoft/PowerToys/issues/53244) motivated the design. Skimflare is an independent Rust implementation. It uses Win32 to draw the visible text and scans in 256 KiB blocks. It does not include PowerToys or QuickLook code.

![Measured launch and navigation times and peak working set for three synthetic logs](docs/results.svg)

The chart covers text preview on one Windows PC. The 5 GiB fixture is sparse. Images and PDF have different memory costs. See the [raw measurements](docs/measurements.csv), [test conditions](docs/performance.md) and [implementation notes](docs/development.md).

## Build

Use stable Rust for x86-64 Windows MSVC, the Visual Studio C++ build tools and the Windows SDK.

```powershell
cargo fmt --check
cargo test --release --locked
cargo build --release --locked
```

[MIT license](LICENSE). Contributions should include a small synthetic example and the expected result.
