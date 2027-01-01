# Build and test Skimflare

Blood 0.0.30 compiles the program entry point and links one Windows x64 executable. The Windows adapter uses the C++ standard library and Microsoft SDK headers. Running the program requires the Microsoft Visual C++ x64 Redistributable version 14.40 or later. Building it requires the x64 Visual Studio C++ tools, a recent Windows SDK with C++/WinRT, PowerShell 7, LLVM and Blood. The [Windows workflow](../.github/workflows/windows.yml) pins the compiler archive and checks its SHA-256 digest.

## Reproduce the build

In an x64 Visual Studio Developer PowerShell, put the Blood and LLVM bin directories on PATH. Use a fresh checkout. The build sets `BLOOD_CPU=generic` so it does not optimize the binary for the build machine alone.

```powershell
$env:BLOOD_CC = (Get-Command clang.exe).Source
Get-Command cl.exe, lib.exe, lld-link.exe
blood --version
./build.ps1 -Verify -Package
blood test --engine native --release
Get-Content out/SHA256SUMS.txt
```

[build.ps1](../build.ps1) generates the Win32 command enum from the Blood constants, compiles the native adapter into a local library and runs Blood check, lint, VM tests and the release build. Blood embeds the icon and Windows version information from [package.blood](../package.blood). The output directory contains the executable, the ZIP with the optional installer and the checksums. No Rust toolchain is required.

## Where the work happens

- [app.blood](../engine/app.blood) starts the application. An explicit foreign service exposes two operations, running the Windows host and filling a bounded read buffer. A viewport requests only enough bytes for the visible rows and one extra row. A search reads up to 256 KiB plus the query overlap. Each block owns matches that start inside it. A wrapped search covers both halves of the file.
- [view.blood](../engine/view.blood) detects a BOM and binary content, decodes UTF-8 and UTF-16 in either byte order and produces hex or wrapped text rows. It walks backward over short windows to position the tail. Byte positions are 64-bit. A long line never needs to fit in memory. Width is an estimate for complex scripts.
- [search.blood](../engine/search.blood) converts a query into up to 2,048 bytes. Forward exact byte searches use the Blood standard library. The other paths filter candidate starts with SIMD, verify the full match and fall back to a linear search when candidate checking gets expensive. UTF-16 text matches must start on even offsets. Raw hex accepts odd offsets too. Case folding covers ASCII only.
- [controls.blood](../engine/controls.blood) handles keyboard shortcuts, trackpad steps, button hit tests, click positions and decimal or hexadecimal offsets. Go to byte switches to hex so a byte inside a character or BOM remains visible.
- [window.cpp](../native/window.cpp) owns the Windows message loop, editor, file handles and current view. [io.cpp](../native/io.cpp) uses positioned reads and a single worker. Replacing a request invalidates its result. Cancellation asks Windows to stop pending worker reads and media operations. A driver or codec may take time to finish. Follow checks file identity, length and modification time every 700 ms. A writer can delay timestamp updates.
- [media.cpp](../native/media.cpp) uses the system PDF and image decoders. PDF pages target 1,800 pixels on their longest edge. Image output is limited to 2,048 pixels on that edge. Codec memory usage may exceed the size of the output. Blood composites the result on white once. [paint.cpp](../native/paint.cpp) draws the finished view with GDI. A failed initial decode falls back to the file's raw contents.

## Test the app on Windows

Run these commands on an interactive desktop in a new local NTFS test directory. Python creates synthetic files. The sparse fixture uses `fsutil`. Keep personal data out of the lab directory.

```powershell
python -I -S -B tools/fixtures.py lab
pwsh -NoProfile -File tools/smoke.ps1
pwsh -NoProfile -File tools/measure.ps1 -Rounds 12
```

The smoke tests open off-screen windows and inspect captured pixels. They cover the missing-file dialog, log rotation, a query replacement, split matches, UTF-16, a one-line file, an offset inside a UTF-8 character, a mislabeled PDF, PNG and two PDF pages. Inspect the captures for text and layout. The tests do not automate the native picker or exercise every installed codec. For a paired measurement add `-Baseline C:\path\to\v1\Skimflare.exe` to the last command. See the [measurements](performance.md).

The optional installer checks the x64 runtime files before replacing an installation. It only registers a Start shortcut and the per-user `Skimflare.Preview` shell verb. A receipt records the installed executable hash. Close the preview before an update or uninstall. Double-click associations remain unchanged.

## Source references

[PowerToys Peek](https://github.com/microsoft/PowerToys/blob/41277b82e55647de815e2ec307b0d9f8ee25aba1/src/modules/peek/Peek.FilePreviewer/Previewers/WebBrowserPreviewer/WebBrowserPreviewer.cs) inspired the preview workflow. Skimflare implements it independently. The [1.0.0 sources](https://github.com/Majkey25/Skimflare/tree/v1.0.0) preserve the earlier Rust implementation.
