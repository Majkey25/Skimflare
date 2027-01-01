param([string]$Exe="$PSScriptRoot\..\target\release\skimflare.exe",[string]$Lab="$PSScriptRoot\..\lab")
$ErrorActionPreference='Stop'
. "$PSScriptRoot\window.ps1"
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
        if ($File -in @('last.png','find.png','continuous.png')) {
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
$previous=[PreviewTest]::SetThreadDpiAwarenessContext(-4)
try {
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
        Start-Sleep -Milliseconds 400
        Save-Preview $h 'pdf2.png'
    }
    if ((Get-FileHash (Join-Path $Lab 'pdf.png')).Hash -eq (Get-FileHash (Join-Path $Lab 'pdf2.png')).Hash) {throw 'Page did not change'}
    Test-Preview 'pdf.png' {
        param($h)
        Start-Sleep -Milliseconds 800
        Save-Preview $h 'image.png'
    }
    Test-Preview 'Zkouška 東京.log' {param($h) Save-Preview $h 'wide.png'}
    Test-Preview 'archive.bin' {param($h) Save-Preview $h 'hex.png'}
} finally { [void][PreviewTest]::SetThreadDpiAwarenessContext($previous) }
Get-ChildItem -LiteralPath $Lab -Filter '*.png'|Select-Object Name,Length
