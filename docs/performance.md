# Text preview on Windows 11

The question was whether jumping to the end of a much larger file would increase the preview process's memory use. Across these fixtures the median peak working set stayed between 15.77 and 15.79 MiB. This run does not establish a speed advantage over another viewer.

![Launch, End and peak working set by fixture](results.svg)

## What ran

The published x64 executable ran on Windows 11 Pro build 26300, AMD Ryzen 5 3600, 12 logical processors and 32 GiB of RAM. The toolchain was Rust 1.100.1, MSVC target, release profile. The desktop was busy with other work. Processor load was 97% before the run and 100% afterward. We did not stop other applications or flush the filesystem cache.

[Raw CSV](measurements.csv) includes one warm-up per fixture in round zero. The chart and table exclude that round. Each of the remaining 12 rounds rotates the order of the three files. Each sample starts a new process. All 36 measured launches produced captures that passed the checks.

| Synthetic input | Launch to capture, ms | End to capture, ms | Peak working set, MiB |
| --- | ---: | ---: | ---: |
| 10 MiB | 166.5 [131.0, 344.7] | 20.9 [19.4, 22.2] | 15.79 [15.73, 15.80] |
| 134,439,360 bytes of continuous text | 217.7 [155.6, 309.7] | 21.2 [20.0, 27.2] | 15.78 [15.75, 15.85] |
| 5 GiB, sparse | 177.3 [138.2, 250.1] | 20.9 [18.9, 173.0] | 15.77 [15.76, 15.85] |

Each entry gives the median and the observed minimum and maximum. The outlier on the 5 GiB End operation is included. Timing is sensitive to competing work, process startup, Windows scheduling and screen capture. There is no isolated faster-or-slower verdict.

## Interpretation

- **Launch** starts just before process creation. It ends after a successful off-screen client capture with the track at its initial position. The test uses a 1,060 by 710 window at 100% scaling. This includes positioning the window and calling PrintWindow. It does not time the Explorer menu or the first frame displayed by the monitor.
- **End** starts before posting the End key. It ends after the progress strip reaches the far end. The script also checks for the red final ERROR row in the same capture. It fails on a missing frame or timeout.
- **Peak working set** comes from Windows for the preview process through the End capture. It includes shared resident pages. The separate private-bytes column is a sample after the jump. CPU time includes the test's redraw requests.
- **Input** comes from [the generator](../tools/fixtures.py). The small and sparse files have identical text near the ends and zero-filled middles. The large sparse interval occupies very little disk space. The continuous file contains repeated generated records. The test reads a small window at each end. It measures random access. It does not measure a full disk scan, unsuccessful search or PDF and image decoding.

## Reproduce

Follow the [build and test instructions](development.md). Keep your own data under `lab`. To regenerate this graphic, copy the new CSV to `docs/measurements.csv` in your own checkout and run `python -I -S -B tools/chart.py`. The two timing bars use the same scale.
