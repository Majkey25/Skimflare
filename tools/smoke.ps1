param([string]$Exe="$PSScriptRoot\..\out\Skimflare.exe",[string]$Lab="$PSScriptRoot\..\lab")
$ErrorActionPreference='Stop'
. "$PSScriptRoot\window.ps1"
function Test-MissingFile {
    $absent = Join-Path (Resolve-Path $Lab).Path ([guid]::NewGuid().ToString('N')+'.txt')
    $p = Start-Process -FilePath $Exe -ArgumentList ('"'+$absent+'"') -PassThru -WindowStyle Hidden
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            $dialog = [PreviewTest]::FindClass($p.Id,'#32770')
            if ($p.HasExited -or $timer.ElapsedMilliseconds -gt 8000) {throw 'No startup error dialog'}
            Start-Sleep -Milliseconds 10
        } until ($dialog -ne [IntPtr]::Zero)
        Start-Sleep -Milliseconds 150
        if ($p.HasExited -or [PreviewTest]::FindClass($p.Id,'#32770') -ne $dialog) {throw 'Startup dialog closed itself'}
        [void][PreviewTest]::PostMessage($dialog,16,0,0)
        if (!$p.WaitForExit(2500)) {throw 'Startup dialog did not close'}
        Write-Host 'Missing file reported'
    } finally {
        if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() }
        $p.Dispose()
    }
}
function Save-Preview([IntPtr] $Window, [string] $File) {
    $rect=[PreviewTest+Box]::new()
    if(![PreviewTest]::GetClientRect($Window,[ref]$rect)){throw 'Size unavailable'}
    $bmp=[Drawing.Bitmap]::new($rect.w,$rect.h)
    $g=[Drawing.Graphics]::FromImage($bmp)
    $dc=$g.GetHdc()
    try {
        $ok = [PreviewTest]::PrintWindow($Window,$dc,3)
    } finally { $g.ReleaseHdc($dc);$g.Dispose() }
    try {
        if (!$ok) {throw 'PrintWindow failed'}
        if ($bmp.GetPixel(2,2).ToArgb() -eq $bmp.GetPixel(2,$bmp.Height-2).ToArgb()) {throw "Empty frame for $File"}
        if ($File -in @('last.png','find.png','continuous.png','warn.png','fold.png','bytes.png','goto.png',
                         'split.png','utf16.png','rotated.png','long.png','backward.png','replaced.png',
                         'offset.png','fallback.png','bom.png','utf16-after-hex.png')) {
            $found=$false
            for ($y=108; $y -lt $bmp.Height-45; $y++){
                if (($bmp.GetPixel(1,$y).ToArgb() -band 0xffffff) -eq 0x66e1cc){ $found=$true;break }
            }
            if (!$found) {throw "No highlighted result in $File"}
        }
        if ($File -in @('pdf.png','pdf2.png','image.png')) {
            $mid = $bmp.GetPixel([int]($bmp.Width/2),[int]($bmp.Height/2))
            if ($mid.G -lt 38 -or $mid.G -lt $mid.R+20) {throw "Synthetic media content missing in $File"}
        }
        $bmp.Save((Join-Path $Lab $File),[Drawing.Imaging.ImageFormat]::Png)
    } finally { $bmp.Dispose() }
}
function Send-PreviewKey([IntPtr] $Window,[int] $Code) {
    if(![PreviewTest]::PostMessage($Window,256,$Code,0)){throw 'Key delivery failed'}
    Start-Sleep -Milliseconds 150
}
function Test-Preview([string]$File, [scriptblock]$Test) {
    $path=(Resolve-Path -LiteralPath (Join-Path $Lab $File)).Path
    $p=Start-Process -FilePath $Exe -ArgumentList ('"'+$path+'"') -PassThru -WindowStyle Hidden
    try {
        $timer=[Diagnostics.Stopwatch]::StartNew()
        do {
            $window = [PreviewTest]::Find($p.Id)
            if($p.HasExited -or $timer.ElapsedMilliseconds -gt 10000){throw "No preview for $File"}
            Start-Sleep -Milliseconds 15
        }until($window -ne [IntPtr]::Zero)
        if(![PreviewTest]::SetWindowPos($window,0,-8000,-5000,1060,710,0x54)){throw 'Failed to place the test window'}
        Start-Sleep -Milliseconds 300
        Write-Host "Testing $File on $window"
        & $Test $window
    } finally {
        if (!$p.HasExited) {
            $handle=[PreviewTest]::Find($p.Id)
            if ($handle -ne [IntPtr]::Zero) { [void][PreviewTest]::PostMessage($handle,16,0,0) }
            if (!$p.WaitForExit(2500)) {$p.Kill(); $p.WaitForExit(); throw "Unresponsive preview for $File, handle $handle"}
        }
        $p.Dispose()
    }
}
function Set-PreviewQuery([IntPtr] $Window, [string] $Text) {
    $edit = [PreviewTest]::FindWindowEx($Window,0,'Edit',$null)
    if (!$edit -or ![PreviewTest]::SendMessage($edit,12,0,$Text)) {throw 'Cannot type into the Find field'}
    Send-PreviewKey $edit 13
    Start-Sleep -Milliseconds 250
}
function Switch-PreviewMode([IntPtr] $Window) {
    $rect=[PreviewTest+Box]::new()
    if(![PreviewTest]::GetClientRect($Window,[ref]$rect)){throw 'Size unavailable'}
    $scale = [PreviewTest]::GetDpiForWindow($Window)/96.0
    $xy=([int](90*$scale) -shl 16) + ($rect.w - [int](300*$scale))
    if(![PreviewTest]::PostMessage($Window,513,1,$xy)){throw 'Could not change search mode'}
    Start-Sleep -Milliseconds 100
}
$previous=[PreviewTest]::SetThreadDpiAwarenessContext(-4)
try {
    Test-MissingFile
    Test-Preview 'two-byte.log' {
        param($h)
        Send-PreviewKey $h 114
        1..3 | ForEach-Object { Switch-PreviewMode $h }
        Set-PreviewQuery $h '1'
        Save-Preview $h 'offset.png'
    }
    Test-Preview 'mislabeled.pdf' {
        param($h)
        Start-Sleep -Milliseconds 1000
        Save-Preview $h 'decode-failed.png'
        Send-PreviewKey $h 116
        Start-Sleep -Milliseconds 650
        Save-Preview $h 'fallback-refreshed.png'
        if ((Get-FileHash (Join-Path $Lab 'decode-failed.png')).Hash -eq
            (Get-FileHash (Join-Path $Lab 'fallback-refreshed.png')).Hash) {
            throw 'F5 retried the same failed PDF decoder instead of refreshing plain text'
        }
        Send-PreviewKey $h 69
        Start-Sleep -Milliseconds 300
        Save-Preview $h 'fallback.png'
    }
    Test-Preview 'events-5120.log' {
        param($h)
        Save-Preview $h 'start.png'
        Send-PreviewKey $h 35
        Save-Preview $h 'tail.png'
        Send-PreviewKey $h 69
        Start-Sleep -Milliseconds 350
        Save-Preview $h 'last.png'
        $edit=[PreviewTest]::FindWindowEx($h,0,'Edit',$null)
        if($edit -eq [IntPtr]::Zero){throw 'Find field missing'}
        [void][PreviewTest]::SendMessage($edit,12,0,'Storage quota exceeded')
        Send-PreviewKey $edit 13
        Start-Sleep -Milliseconds 250
        Save-Preview $h 'find.png'
        Send-PreviewKey $edit 27
        # A stale full-file result must not replace the next query's match.
        Send-PreviewKey $h 114
        [void][PreviewTest]::SendMessage($edit,12,0,'Not present in the generated file')
        [void][PreviewTest]::PostMessage($edit,256,13,0)
        Start-Sleep -Milliseconds 30
        Set-PreviewQuery $h 'ERROR'
        Save-Preview $h 'replaced.png'
        Send-PreviewKey $edit 27
        Send-PreviewKey $h 87
        Start-Sleep -Milliseconds 300
        Save-Preview $h 'warn.png'
        Switch-PreviewMode $h
        Set-PreviewQuery $h 'sToRaGe QuOtA'
        Save-Preview $h 'fold.png'
        Switch-PreviewMode $h
        Switch-PreviewMode $h
        Set-PreviewQuery $h '0x13FFFFF00'
        Save-Preview $h 'goto.png'
        Switch-PreviewMode $h
        Switch-PreviewMode $h
        Switch-PreviewMode $h
        Set-PreviewQuery $h '45 52 52 4f 52'
        Save-Preview $h 'bytes.png'
    }
    Test-Preview 'continuous.log' {
        param($h)
        Send-PreviewKey $h 69
        Start-Sleep -Milliseconds 400
        Save-Preview $h 'continuous.png'
    }
    Test-Preview 'field-notes.pdf' {
        param($h)
        Start-Sleep -Milliseconds 900
        Save-Preview $h 'pdf.png'
        Send-PreviewKey $h 39
        1..5 | ForEach-Object { [void][PreviewTest]::PostMessage($h,256,39,0) }
        Start-Sleep -Milliseconds 400
        Save-Preview $h 'pdf2.png'
    }
    if ((Get-FileHash (Join-Path $Lab 'pdf.png')).Hash -eq (Get-FileHash (Join-Path $Lab 'pdf2.png')).Hash) {throw 'Page did not change'}
    Test-Preview 'pdf.png' {
        param($h)
        Start-Sleep -Milliseconds 800
        Save-Preview $h 'image.png'
    }
    Test-Preview 'Zkouška 東京.log' {
        param($h)
        Save-Preview $h 'wide.png'
        Send-PreviewKey $h 114
        Set-PreviewQuery $h 'Čechy 🐈'
        Save-Preview $h 'utf16.png'
        1..2 | ForEach-Object { Switch-PreviewMode $h }
        Set-PreviewQuery $h 'ff fe'
        Save-Preview $h 'bom.png'
        1..2 | ForEach-Object { Switch-PreviewMode $h }
        Set-PreviewQuery $h 'Čechy 🐈'
        Save-Preview $h 'utf16-after-hex.png'
    }
    Test-Preview 'boundary.log' {
        param($h)
        Send-PreviewKey $h 114
        Set-PreviewQuery $h 'ERROR'
        Save-Preview $h 'split.png'
        Send-PreviewKey $h 27
        Send-PreviewKey $h 69
        Start-Sleep -Milliseconds 250
        Save-Preview $h 'backward.png'
    }
    Test-Preview 'single-line.log' {
        param($h)
        Send-PreviewKey $h 69
        Start-Sleep -Milliseconds 250
        Save-Preview $h 'long.png'
    }
    $rotating = Join-Path $Lab 'follow-test.log'
    $rotated = $rotating + '.old'
    if ((Test-Path $rotating) -or (Test-Path $rotated)) {throw 'Use a fresh test directory'}
    try {
        [IO.File]::WriteAllText($rotating, 'Before rotation')
        Test-Preview 'follow-test.log' {
            param($h)
            Send-PreviewKey $h 76
            [IO.File]::Move($rotating,$rotated)
            [IO.File]::WriteAllText($rotating,'ERROR new file!')
            Start-Sleep -Milliseconds 1450
            Send-PreviewKey $h 69
            Start-Sleep -Milliseconds 200
            Save-Preview $h 'rotated.png'
        }
    } finally {
        Remove-Item -LiteralPath $rotating,$rotated -ErrorAction SilentlyContinue
    }
    Test-Preview 'archive.bin' {param($h) Save-Preview $h 'hex.png'}
} finally { [void][PreviewTest]::SetThreadDpiAwarenessContext($previous) }
Get-ChildItem -LiteralPath $Lab -Filter '*.png'|Select-Object Name,Length
