"""Recreate the README graphic from the exported Windows measurements."""
import csv
from pathlib import Path
from statistics import median

docs = Path(__file__).resolve().parents[1] / "docs"
with (docs / "measurements.csv").open(encoding="utf-8-sig") as file:
    rows = [r for r in csv.DictReader(file) if int(r["round"]) > 0]
scale = min(200 / max(float(r['launchToCaptureMs']) for r in rows),
            55 / max(median(float(r['endToCaptureMs']) for r in rows if r['file'] == name)
                     for name in {r['file'] for r in rows}))
svg = ['''<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="318" viewBox="0 0 1000 318">
<title>Median preview capture time and peak working set on three log fixtures</title>
<rect width="1000" height="318" rx="14" fill="#101419"/>
<g fill="#e4ebf3" font-family="Segoe UI,Arial,sans-serif">
<text x="34" y="46" font-size="24" font-weight="600">How much does file size change the preview?</text>
<g fill="#9aabba" font-size="15"><text x="34" y="87">Test log</text>
<text x="256" y="87">Launch to capture</text>
<text x="595" y="87">End to capture</text>
<text x="796" y="87">Peak working set</text></g>''']
for i, (filename, label) in enumerate([("events-10.log", "10 MiB"), ("continuous.log", "128.2 MiB"), ("events-5120.log", "5 GiB · sparse")]):
    sample = [r for r in rows if r["file"] == filename]
    start, end, peak = [median(float(r[k]) for r in sample) for k in ("launchToCaptureMs","endToCaptureMs","peakWorkingSetBytes")]
    y = 131 + i*53
    svg.append(f'''<path d="M34 {y-26}H966" stroke="#28333e"/>
<text x="34" y="{y+5}" font-size="18">{label}</text>
<rect x="256" y="{y-7}" width="{start*scale:.1f}" height="12" rx="3" fill="#66e1cc"/>
<text x="480" y="{y+5}" font-size="17">{start:.1f} ms</text>
<rect x="595" y="{y-7}" width="{end*scale:.1f}" height="12" rx="3" fill="#f5c671"/>
<text x="661" y="{y+5}" font-size="17">{end:.1f} ms</text>
<text x="796" y="{y+5}" font-size="18">{peak / 1048576:.2f} MiB</text>''')
svg.append(f'''<text x="34" y="292" fill="#9aabba" font-size="15">Windows 11 x64   /   Medians of {len(sample)} warm launches per file   /   Times include window capture</text></g></svg>''')
(docs / "results.svg").write_text("\n".join(svg)+"\n", encoding="utf-8")
