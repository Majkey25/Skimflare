# Run next to a verified Skimflare.exe. The same script removes only this installation.
[CmdletBinding()]
param([switch]$Uninstall)
$ErrorActionPreference = 'Stop'
$base = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs'
$dest = Join-Path $base 'Skimflare'
$exe = Join-Path $dest 'Skimflare.exe'
$marker = Join-Path $dest 'install.sha256'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Skimflare.lnk'
$verb = 'Software\Classes\*\shell\Skimflare.Preview'
$root = [Microsoft.Win32.Registry]::CurrentUser
$command = '"' + $exe + '" "%1"'
$label = 'Preview with Skimflare'
$source = Join-Path $PSScriptRoot 'Skimflare.exe'
$ws = New-Object -ComObject WScript.Shell
function Assert-PlainPath([string]$Path) {
    $file = Get-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue
    if ($file -and ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Cannot modify a link at $Path"
    }
}
foreach ($item in @($base,$dest,$exe,$marker,$link)) { Assert-PlainPath $item }
$key = $root.OpenSubKey($verb)
$exists = $null -ne $key
if ($exists) {
    try {
        $child = $key.OpenSubKey('command')
        try {
            if (!$child -or $child.GetValue('') -ne $command -or $key.GetValue('') -ne $label -or
                $key.SubKeyCount -ne 1 -or $child.SubKeyCount -ne 0 -or $child.ValueCount -ne 1 -or
                $key.ValueCount -ne 3 -or $key.GetValue('Icon') -ne ('"' + $exe + '",0') -or
                $key.GetValue('MultiSelectModel') -ne 'Single') { throw 'Existing menu entry differs. No changes made.' }
        } finally { if ($child) { $child.Close() } }
    } finally { $key.Close() }
}
if (Test-Path -LiteralPath $link) {
    $shortcut = $ws.CreateShortcut($link)
    if ($shortcut.TargetPath -ne $exe -or $shortcut.Arguments) { throw 'The Start menu link belongs to another installation.' }
}
$owned = Test-Path -LiteralPath $marker -PathType Leaf
if ($owned) {
    $known = @([IO.File]::ReadAllLines($marker))
    $expected = if (Test-Path -LiteralPath $exe) { (Get-FileHash -LiteralPath $exe).Hash }
    if ($known.Count -lt 1 -or $known.Count -gt 2 -or ($known -notmatch '^[0-9A-F]{64}$') -or
        ($expected -and $known -notcontains $expected)) {
        throw 'Installation changed. The installer will not overwrite or delete it.'
    }
} elseif ((Test-Path -LiteralPath $dest) -or $exists -or (Test-Path -LiteralPath $link)) {
    throw 'The destination already exists without an installation receipt.'
}
if ($Uninstall) {
    if (!$owned) { Write-Output 'Not installed.'; return }
    if (Get-Process -Name Skimflare -ErrorAction SilentlyContinue | Where-Object Path -eq $exe) { throw 'Close Skimflare before uninstalling.' }
    if ($exists) {
        $root.DeleteSubKey($verb + '\command')
        $root.DeleteSubKey($verb)
    }
    foreach ($path in @($link,$exe,$marker)) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
    if (!(Get-ChildItem -LiteralPath $dest -Force)) { [IO.Directory]::Delete($dest,$false) }
    Write-Output 'Skimflare removed.'
    return
}
if (!(Test-Path -LiteralPath $source -PathType Leaf)) { throw 'Put setup.ps1 next to Skimflare.exe.' }
# Check before replacing a working installation. Uninstall never needs this runtime.
if (![Environment]::Is64BitOperatingSystem) { throw 'Skimflare requires x64 Windows.' }
$system = if ([Environment]::Is64BitProcess) { [Environment]::SystemDirectory } else { Join-Path $env:windir 'Sysnative' }
foreach ($dll in 'MSVCP140.dll','VCRUNTIME140.dll','VCRUNTIME140_1.dll') {
    $runtime = Get-Item -LiteralPath (Join-Path $system $dll) -ErrorAction SilentlyContinue
    if (!$runtime -or [version]::new($runtime.VersionInfo.FileMajorPart,$runtime.VersionInfo.FileMinorPart) -lt [version]'14.40') {
        throw "Missing or outdated $dll. Install the Microsoft Visual C++ x64 Redistributable from https://aka.ms/vc14/vc_redist.x64.exe and run setup again."
    }
}
$hash = (Get-FileHash -LiteralPath $source).Hash
# Assemble a clean install in a sibling folder. On an upgrade the receipt accepts
# both builds until the binary switches. All renames stay on the same volume.
if (!$owned -or $expected -ne $hash) {
    $stage = Join-Path $base ('Skimflare.stage.' + [guid]::NewGuid().ToString('N'))
    $next = Join-Path $stage 'Skimflare.exe'
    $receipt = Join-Path $stage 'install.sha256'
    [void][IO.Directory]::CreateDirectory($stage)
    try {
        [IO.File]::Copy($source,$next,$false)
        if ((Get-FileHash -LiteralPath $next).Hash -ne $hash) { throw 'Installation copy failed verification.' }
        [IO.File]::WriteAllText($receipt,$hash)
        if (!$owned) {
            [IO.Directory]::Move($stage,$dest)
        } else {
            if ($expected) {
                [IO.File]::WriteAllLines($receipt,[string[]]@($expected,$hash))
                [IO.File]::Replace($receipt,$marker,[System.Management.Automation.Language.NullString]::Value)
                [IO.File]::Replace($next,$exe,[System.Management.Automation.Language.NullString]::Value)
                [IO.File]::WriteAllText($receipt,$hash)
            } else {
                [IO.File]::Replace($receipt,$marker,[System.Management.Automation.Language.NullString]::Value)
                [IO.File]::Move($next,$exe)
                [IO.File]::WriteAllText($receipt,$hash)
            }
            [IO.File]::Replace($receipt,$marker,[System.Management.Automation.Language.NullString]::Value)
        }
    } finally {
        if (Test-Path -LiteralPath $stage) {
            Assert-PlainPath $stage
            foreach ($path in @($next,$receipt)) {
                Assert-PlainPath $path
                if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
            }
            [IO.Directory]::Delete($stage,$false)
        }
    }
}
if (!$exists) {
    $key = $root.CreateSubKey($verb)
    try {
        $key.SetValue('',$label)
        $key.SetValue('Icon','"' + $exe + '",0')
        $key.SetValue('MultiSelectModel','Single')
        $child = $key.CreateSubKey('command')
        try { $child.SetValue('',$command) } finally { $child.Close() }
    } finally { $key.Close() }
}
if (!(Test-Path -LiteralPath $link)) {
    $shortcut = $ws.CreateShortcut($link)
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $dest
    $shortcut.IconLocation = $exe + ',0'
    $shortcut.Description = 'Preview a file with Skimflare'
    $shortcut.Save()
}
Write-Output 'Skimflare installed for the current user.'
