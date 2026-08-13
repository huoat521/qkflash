param([string]$BspRoot = '')

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $BspRoot) { $BspRoot = Join-Path $repoRoot 'build\at32f405-bsp' }
$BspRoot = [IO.Path]::GetFullPath($BspRoot)
$overrideRoot = Join-Path $PSScriptRoot 'bsp-overrides'

if (-not (Test-Path -LiteralPath $overrideRoot)) { return }
if (-not (Test-Path -LiteralPath $BspRoot)) {
    throw "AT32 BSP root not found: $BspRoot"
}

foreach ($source in Get-ChildItem -LiteralPath $overrideRoot -File -Recurse) {
    $relative = $source.FullName.Substring($overrideRoot.Length).TrimStart('\', '/')
    $target = Join-Path $BspRoot $relative
    $targetDirectory = Split-Path -Parent $target
    New-Item -ItemType Directory -Force -Path $targetDirectory | Out-Null
    Copy-Item -LiteralPath $source.FullName -Destination $target -Force
    Write-Host "BSP override: $relative"
}
