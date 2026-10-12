<#
.SYNOPSIS
  Fetch the public test data into tools/tests (gitignored). Same pins as scripts/fetch-tests.sh
  (which CI runs).

  - SingleStepTests/65x02 (MIT) at scripts/sst-pin.txt: only rockwell65c02/v1 (about 1 GB), a
    sparse checkout into $KIWI_TESTS_DIR/65x02.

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

$sst = (Get-Content (Join-Path $root 'scripts\sst-pin.txt') -TotalCount 1).Trim()
$dest = Join-Path $TestsDir '65x02'
$head = if (Test-Path (Join-Path $dest '.git')) { (git -C $dest rev-parse -q --verify HEAD 2>$null) } else { '' }
if ($head -eq $sst) {
    Write-Host '65x02 SST: cached'
} else {
    if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
    git init -q $dest
    git -C $dest remote add origin https://github.com/SingleStepTests/65x02.git
    git -C $dest sparse-checkout set rockwell65c02/v1
    git -C $dest fetch -q --depth 1 --filter=blob:none origin $sst
    if ($LASTEXITCODE -ne 0) { throw '65x02 SST: fetch failed' }
    git -C $dest checkout -q FETCH_HEAD
    Write-Host "65x02 SST: $sst"
}

Write-Host ""
Write-Host "done. set:  `$env:KIWI_TESTS_DIR = `"$TestsDir`""
