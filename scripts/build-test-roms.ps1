<#
.SYNOPSIS
  Build Kiwi's own test ROMs (tests/roms, MIT) into tests/roms/bin with its MANIFEST. The Linux twin
  is scripts/build-test-roms.sh (CI runs it and checks that bin/ comes out byte for byte the same).

  The assembler is WLA-DX v10.7 (GPL-2.0, a build tool only: nothing of it is in the ROMs), its
  Windows release zip SHA-256 pinned in scripts/rom-toolchain-pin.txt and cached in
  $TestsDir/wla-dx.

  Each ROM is tests/roms/<name>/<name>.s, assembled with wla-huc6280 and linked with wlalink -r into
  tests/roms/bin/<name>.pce. MANIFEST holds the SHA-1 of every source, then of every ROM
  (kiwi-test/tests/own_roms.rs checks it: rebuild and commit bin/ after any change to tests/roms).

.PARAMETER TestsDir
  Defaults to $env:KIWI_TESTS_DIR, else <repo>/tools/tests.
#>
[CmdletBinding()]
param(
    [string]$TestsDir
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) '..')).Path
if (-not $TestsDir) {
    $TestsDir = if ($env:KIWI_TESTS_DIR) { $env:KIWI_TESTS_DIR } else { Join-Path $root 'tools\tests' }
}
if (-not [System.IO.Path]::IsPathRooted($TestsDir)) { $TestsDir = Join-Path $root $TestsDir }
New-Item -ItemType Directory -Force $TestsDir | Out-Null
$TestsDir = (Resolve-Path $TestsDir).Path

$pin = Get-Content (Join-Path $root 'scripts\rom-toolchain-pin.txt') | Where-Object { $_ -match '^wla_dx_v10\.7_Win64\.zip ' }
$zipName, $sha = $pin -split ' '
$wla = Join-Path $TestsDir 'wla-dx'
$exeDir = Join-Path $wla 'wla_dx_v10.7_Win64'
$pinFile = Join-Path $wla '.kiwi-pin'
if ((Test-Path $pinFile) -and ((Get-Content $pinFile -TotalCount 1).Trim() -eq $sha)) {
    Write-Host 'WLA-DX: cached'
} else {
    $zip = Join-Path ([System.IO.Path]::GetTempPath()) "kiwi-wla-$PID.zip"
    Invoke-WebRequest -Uri "https://github.com/vhelin/wla-dx/releases/download/v10.7/$zipName" -OutFile $zip -UseBasicParsing
    $got = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($got -ne $sha) { Remove-Item $zip; throw "WLA-DX: checksum mismatch ($got)" }
    if (Test-Path $wla) { Remove-Item -Recurse -Force $wla }
    Expand-Archive -Path $zip -DestinationPath $wla
    Remove-Item $zip
    Set-Content -Path $pinFile -Value $sha -NoNewline
    Write-Host 'WLA-DX: v10.7'
}
$asm = Join-Path $exeDir 'wla-huc6280.exe'
$link = Join-Path $exeDir 'wlalink.exe'

$roms = Join-Path $root 'tests\roms'
$bin = Join-Path $roms 'bin'
New-Item -ItemType Directory -Force $bin | Out-Null
foreach ($dir in Get-ChildItem $roms -Directory | Where-Object { $_.Name -notin @('bin', 'common') } | Sort-Object Name) {
    $name = $dir.Name
    $src = Join-Path $dir.FullName "$name.s"
    if (-not (Test-Path $src)) { continue }
    $build = Join-Path $dir.FullName 'build'
    New-Item -ItemType Directory -Force $build | Out-Null
    Push-Location $dir.FullName
    try {
        & $asm -q -o "build/$name.o" "$name.s"
        if ($LASTEXITCODE -ne 0) { throw "${name}: assembly failed" }
        Set-Content -Path (Join-Path $build 'linkfile') -Value "[objects]`nbuild/$name.o`n" -NoNewline
        & $link -r build/linkfile "../bin/$name.pce" | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "${name}: link failed" }
    } finally {
        Pop-Location
    }
    Write-Host "built $name.pce"
}

# MANIFEST: the SHA-1 of every source (paths relative to tests/roms, sorted), then of every ROM.
function Sha1Line([string]$rel) {
    $h = (Get-FileHash (Join-Path $roms $rel) -Algorithm SHA1).Hash.ToLowerInvariant()
    return "$h  $rel"
}
$all = Get-ChildItem $roms -Recurse -File | ForEach-Object { $_.FullName.Substring($roms.Length + 1).Replace('\', '/') }
[string[]]$src = $all | Where-Object { -not $_.StartsWith('bin/') -and -not ($_ -match '(^|/)build/') }
[string[]]$out = $all | Where-Object { $_.StartsWith('bin/') -and $_.EndsWith('.pce') }
[Array]::Sort($src, [StringComparer]::Ordinal)
[Array]::Sort($out, [StringComparer]::Ordinal)
$lines = @($src | ForEach-Object { Sha1Line $_ }) + @($out | ForEach-Object { Sha1Line $_ })
[System.IO.File]::WriteAllText((Join-Path $bin 'MANIFEST'), (($lines -join "`n") + "`n"))
Get-Content (Join-Path $bin 'MANIFEST')
