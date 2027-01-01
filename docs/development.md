# Implementation and tests

Skimflare uses Rust and Win32. The file menu passes one quoted path to the executable. It runs under your Windows account. The process opens a regular file for reading. The native Open dialog, the file menu and drag and drop all lead to the same viewer.

## Data path

1. [The reader](../src/view.rs) samples the first 8 KiB for a byte order mark and binary detection. The cursor is a 64-bit byte offset. Positioned reads cap viewport input at 256 KiB. Line wrapping also works on files without line breaks.
2. [The viewer](../src/main.rs) reads the visible rows and one row beyond them. End reads a bounded suffix. A click on the track requests an approximate byte position. Wide glyphs reserve two cells. Text rendering uses system font fallback. Byte offsets are more reliable than visual columns for complex scripts.
3. Search uses the forward or reverse matcher from `memchr`. Blocks overlap by the query length minus one byte. Each block owns matches that start in it. The UTF-16 matcher accepts aligned offsets only. A replacement search cancels the last one between blocks. Find accepts up to 512 UTF-16 code units.
4. [The renderer](../src/paint.rs) draws into a compatible bitmap and copies it to the window. [Media previews](../src/media.rs) use Windows.Data.Pdf and BitmapDecoder. The worker serializes requests. A pending decoder may need to finish before the next request can start. The longest side of the decoded output is capped at 2,048 pixels. Decoder memory can exceed the output size.
5. Follow checks the open file against the file at the original path. It reads a fresh tail when identity, modification time or size changes. A writer can delay a timestamp update. Close and reopen the preview to force a refresh.

## Verify on Windows

Use PowerShell 7 and an interactive desktop for window tests. Use Python 3 and a fresh local NTFS test directory. The fixture script sets the sparse attribute with `fsutil`. The two big test files are synthetic. Do not point the generator at a folder with personal documents.

```powershell
cargo fmt --check
cargo test --release --locked
cargo build --release --locked
python -I -S -B tools/fixtures.py lab
pwsh -NoProfile -File tools/smoke.ps1
pwsh -NoProfile -File tools/measure.ps1 -Rounds 12
```

The smoke script opens only generated files in off-screen windows. It checks highlight and image pixels, compares PDF pages and saves client-area captures under `lab`. Inspect the text, positions and page captions. It does not automate the Windows file picker. CI builds the executable, runs the Rust tests and parses the PowerShell scripts. Run the interactive tests locally.

The release ZIP contains the x64 executable, [setup script](../setup.ps1), license and a quick start. Check the SHA-256 digest of the installed binary against the release. Test a new installation, an update, the `Skimflare.Preview` shell verb on a Unicode path, and removal. The per-user menu registration is under `HKCU\Software\Classes\*\shell\Skimflare.Preview`. Installation does not change file associations. The receipt contains file hashes, not user data.

## Source references

This project implements the Windows preview workflow independently. The [Peek viewer at the inspected revision](https://github.com/microsoft/PowerToys/blob/41277b82e55647de815e2ec307b0d9f8ee25aba1/src/modules/peek/Peek.FilePreviewer/Previewers/WebBrowserPreviewer/WebBrowserPreviewer.cs) sends supported source files through [Monaco](https://github.com/microsoft/PowerToys/blob/41277b82e55647de815e2ec307b0d9f8ee25aba1/src/Monaco/index.html). Skimflare draws text directly. There is no syntax parser or active HTML renderer.
