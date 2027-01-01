# How much memory does a 5 GiB log need?

On one Windows 11 x64 desktop, Skimflare 2.0 used a median peak working set of **16.02 MiB** while opening a sparse 5 GiB log and jumping to its end. Opening a smaller continuous log took about as much memory. The two versions were close in launch time and memory use. Version 2.0 adds three Find modes and reduces executable size.

![Skimflare 2.0 times to capture the first and final rows and peak working set](results.svg)

## Paired measurements

Each cell gives the median of 12 measured launches per file and version. The first launch of each pair of inputs is a warm-up (round 0). The script rotates the file order and alternates which executable runs first. These [1.0 results](baseline.csv) and [2.0 results](measurements.csv) include every run, even the outliers.

| File | Version | Launch to capture | End to capture | Peak working set | Private bytes after End |
| --- | --- | ---: | ---: | ---: | ---: |
| 10 MiB | 1.0 | 97.36 ms | 15.48 ms | 15.80 MiB | 3.21 MiB |
| 10 MiB | 2.0 | 96.70 ms | 14.77 ms | 16.02 MiB | 3.60 MiB |
| 128.2 MiB continuous | 1.0 | 94.31 ms | 14.19 ms | 15.80 MiB | 3.20 MiB |
| 128.2 MiB continuous | 2.0 | 99.45 ms | 16.86 ms | 16.02 MiB | 3.59 MiB |
| 5 GiB sparse | 1.0 | 99.84 ms | 18.55 ms | 15.82 MiB | 3.20 MiB |
| 5 GiB sparse | 2.0 | 97.19 ms | 16.60 ms | 16.02 MiB | 3.61 MiB |

The 2.0 executable is **268,288 bytes**, down from 325,120 bytes in 1.0. That is a 17.5% reduction in EXE size. The installed Visual C++ runtime is outside this count. In the 5 GiB test, 2.0 used about 0.20 MiB more resident memory and 0.41 MiB more private memory. Launch times ranged from 91 to 110 ms for 1.0 and 88 to 110 ms for 2.0. The overlapping ranges and other activity on this desktop make these numbers unsuitable for a general speed claim.

## What the test measures

- **Launch** starts just before process creation. It ends after a successful off-screen client capture at the initial position. The test uses a 1,060 by 710 window at 100% scaling. This includes positioning the window and calling PrintWindow. It excludes the Explorer context menu.
- **End** starts before posting the End key. It ends when the captured progress strip reaches the far end. The script checks the final red ERROR row in that frame. A missing row fails the run.
- **Peak working set** includes shared resident pages through the End capture. Private bytes are a separate sample just after the jump.
- **Inputs** come from [fixtures.py](../tools/fixtures.py). The small and sparse files have identical text near the ends and zero-filled middles. The continuous file contains 134,439,360 bytes of generated records. The test reads a small window at each end. Full-file searches and PDF or image decoding have different costs.
- **Machine and build** used a Ryzen 5 3600, Windows 11 x64, Blood 0.0.30 with the generic CPU setting, Clang 19 and MSVC 14.51. The comparison used the released 1.0 EXE and the 2.0 release candidate built from [afa7c26](https://github.com/Majkey25/Skimflare/commit/afa7c26e6e3cc55f14a18e99855accba6439d5b4). The SHA-256 digest of the 2.0 binary was `59d4c901c34b5259b59543504e3121157bdbe2a60cd885cf63667428c4846f33`.

## Reproduce

Follow the [build instructions](development.md). Download the [1.0 executable](https://github.com/Majkey25/Skimflare/releases/download/v1.0.0/Skimflare.exe) to a separate directory and verify its release checksum. Use the same files for both versions.

```powershell
python -I -S -B tools/fixtures.py lab
pwsh -NoProfile -File tools/measure.ps1 -Rounds 12 -Baseline C:\path\to\v1\Skimflare.exe
```

The script saves both CSVs in the lab directory. To regenerate the graphic in your checkout, copy the new 2.0 data to `docs/measurements.csv` and run `python -I -S -B tools/chart.py`. Both timing bars use the same scale.
