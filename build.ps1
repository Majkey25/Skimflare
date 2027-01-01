# Run in a Windows x64 Visual Studio developer shell with Blood and LLVM on PATH.
[CmdletBinding()]
param([switch]$Verify, [switch]$Package)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $env:BLOOD_CPU = 'generic'
    if ((blood --version) -notmatch '^blood 0\.0\.30 ') { throw 'Use Blood 0.0.30' }
    foreach ($tool in 'cl.exe','lib.exe','lld-link.exe') { Get-Command $tool | Out-Null }
    New-Item out,vendor/lib -ItemType Directory -Force | Out-Null

    # Keep one authoritative command vocabulary on both sides of the ABI.
    $commands = foreach ($line in Get-Content engine/controls.blood) {
        if ($line -match '^const CMD_(\w+): i32 = (\d+)$') { "    $($Matches[1]) = $($Matches[2])," }
    }
    @('enum class Command {') + $commands + @('};') | Set-Content out/commands.h -Encoding ascii
    cl.exe /nologo /c /std:c++20 /utf-8 /EHsc /O2 /MD /W4 /WX /MP2 /D_DISABLE_CONSTEXPR_MUTEX_CONSTRUCTOR /DNOMINMAX /DUNICODE /D_UNICODE /Iout /Foout\ native/window.cpp native/io.cpp native/media.cpp native/paint.cpp
    if ($LASTEXITCODE) { throw 'Windows adapter failed' }
    lib.exe /nologo /out:vendor/lib/SkimNative.lib out/window.obj out/io.obj out/media.obj out/paint.obj
    if ($LASTEXITCODE) { throw 'Windows library failed' }
    if ($Verify) {
        blood check
        if ($LASTEXITCODE) { throw 'Blood check failed' }
        blood lint
        if ($LASTEXITCODE) { throw 'Blood lint failed' }
        blood test --engine vm
        if ($LASTEXITCODE) { throw 'Blood tests failed' }
    }
    blood build --release -o out/Skimflare.exe
    if ($LASTEXITCODE) { throw 'Blood build failed' }
    if ($Package) {
        $items = 'out/Skimflare.exe','setup.ps1','LICENSE','QUICKSTART.txt','THIRD-PARTY.txt'
        Compress-Archive -LiteralPath $items -DestinationPath out/Skimflare-windows-x64.zip -Force
        Get-FileHash out/Skimflare.exe,out/Skimflare-windows-x64.zip | ForEach-Object {
            $_.Hash.ToLowerInvariant() + '  ' + (Split-Path -Leaf $_.Path)
        } | Set-Content out/SHA256SUMS.txt -Encoding ascii
    }
} finally { Pop-Location }
