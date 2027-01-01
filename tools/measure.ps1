# Run in a new PowerShell 7 process on an interactive Windows desktop.
param([string]$Exe="$PSScriptRoot\..\out\Skimflare.exe",
      [string]$Baseline,
      [string]$Lab="$PSScriptRoot\..\lab",
      [ValidateRange(1,100)][int]$Rounds=10)
. "$PSScriptRoot\window.ps1"

function Measure-Preview([string]$File, [int]$Round, [string]$Binary) {
    $path = (Resolve-Path -LiteralPath (Join-Path $Lab $File)).Path
    $info = [Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Binary).Path)
    $info.UseShellExecute = $false
    $info.WindowStyle = 'Hidden'
    $info.ArgumentList.Add($path)
    $bmp = [Drawing.Bitmap]::new(1060,710)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $p = [Diagnostics.Process]::Start($info)
    try {
        do {
            $handle = [PreviewTest]::Find($p.Id)
            if ($watch.ElapsedMilliseconds -gt 10000 -or $p.HasExited) {throw 'No application window'}
            if ($handle -eq [IntPtr]::Zero) {[Threading.Thread]::Sleep(1)}
        } until ($handle -ne [IntPtr]::Zero)
        if (![PreviewTest]::SetWindowPos($handle,0,-8000,-5000,1060,710,0x54)) {throw 'Window position failed'}
        $box = [PreviewTest+Box]::new()
        if (![PreviewTest]::GetClientRect($handle,[ref]$box)) {throw 'Size unavailable'}
        $dpi = [PreviewTest]::GetDpiForWindow($handle)/96.0
        $x = [int]($box.w-36*$dpi)
        $y = [int]($box.h - 46*$dpi)
        foreach ($stage in 0,1) {
            if ($stage) {
                $tail = [Diagnostics.Stopwatch]::StartNew()
                if (![PreviewTest]::PostMessage($handle,256,35,0)) {throw 'End key failed'}
            }
            do {
                $dc = $g.GetHdc()
                try { $ok = [PreviewTest]::PrintWindow($handle,$dc,3) }
                finally { $g.ReleaseHdc($dc) }
                if (!$ok -or $watch.ElapsedMilliseconds -gt 15000) {throw 'Render failed'}
                $pixel = $bmp.GetPixel($x,$y).ToArgb() -band 0xffffff
            } until ($pixel -eq @(0x2a343f,0x66e1cc)[$stage])
            if (!$stage) { $startMs=$watch.Elapsed.TotalMilliseconds } else { $endMs=$tail.Elapsed.TotalMilliseconds }
        }
        # Verify the final error row, independently from the progress bar.
        # All three fixtures end with the same record. Its color encodes its level.
        $line=[math]::Floor(23*$dpi+0.5)
        $top=[math]::Floor(64*$dpi+0.5)
        $rows=[math]::Floor(($box.h-$top-[math]::Floor(67*$dpi+0.5))/$line)
        $lastY=$top+[math]::Floor(6*$dpi+0.5)+($rows-1)*$line
        $red=0
        for ($v=$lastY; $v -lt $lastY+$line; $v++) {
            for ($u=[int](128*$dpi);$u -lt [int](245*$dpi);$u++) {
                $c=$bmp.GetPixel($u,$v)
                if($c.R -gt 155 -and $c.R -gt ($c.G+35) -and $c.R -gt ($c.B+35)) {$red++}
            }
        }
        if ($red -lt 12) { throw 'Final ERROR row was not displayed' }
        $p.Refresh()
        [pscustomobject]@{
            round=$Round
            file=$File
            bytes=(Get-Item -LiteralPath $path).Length
            launchToCaptureMs=[math]::Round($startMs,2)
            endToCaptureMs=[math]::Round($endMs,2)
            peakWorkingSetBytes=$p.PeakWorkingSet64
            privateBytes=$p.PrivateMemorySize64
            cpuMs=[math]::Round($p.TotalProcessorTime.TotalMilliseconds,2)
        }
    } finally {
        if (!$p.HasExited) {
            $h = [PreviewTest]::Find($p.Id)
            if ($h -ne [IntPtr]::Zero) { [void][PreviewTest]::PostMessage($h,16,0,0) }
            if (!$p.WaitForExit(3000)) { $p.Kill(); $p.WaitForExit(); throw 'Unresponsive preview' }
        }
        $p.Dispose()
        $g.Dispose()
        $bmp.Dispose()
    }
}
$previous=[PreviewTest]::SetThreadDpiAwarenessContext(-4)
try {
    $names=@('events-10.log','continuous.log','events-5120.log')
    $results = [Collections.Generic.List[object]]::new()
    $before = [Collections.Generic.List[object]]::new()
    foreach ($round in 0..$Rounds) {
        foreach ($i in 0..2) {
            $name = $names[(($round + $i)%3)]
            if ($Baseline -and $round % 2 -eq 0) { $before.Add((Measure-Preview $name $round $Baseline)) }
            $results.Add((Measure-Preview $name $round $Exe))
            if ($Baseline -and $round % 2 -eq 1) { $before.Add((Measure-Preview $name $round $Baseline)) }
        }
    }
    $results | Export-Csv (Join-Path $Lab 'measurements.csv')
    if ($Baseline) { $before | Export-Csv (Join-Path $Lab 'baseline.csv') }
    $results | Where-Object round -gt 0 | Group-Object file | ForEach-Object {
        foreach ($metric in 'launchToCaptureMs','endToCaptureMs','peakWorkingSetBytes','privateBytes') {
            $values = @($_.Group.$metric | Sort-Object)
            $mid = [int][Math]::Floor($values.Count/2)
            $median = ($values[$mid] + $values[$values.Count-1-$mid])/2.0
            [pscustomobject]@{File=$_.Name;Metric=$metric;Median=$median;Min=$values[0];Max=$values[-1]}
        }
    } | Format-Table -AutoSize
} finally { [void][PreviewTest]::SetThreadDpiAwarenessContext($previous) }
