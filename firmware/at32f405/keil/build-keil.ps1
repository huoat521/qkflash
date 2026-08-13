param(
    [ValidateSet('Build', 'Rebuild')]
    [string]$Action = 'Build',
    [string]$KeilRoot = 'D:\WorkProgram\Keil_v526',
    [switch]$DependenciesOnly,
    [switch]$Download
)

$ErrorActionPreference = 'Stop'
$project = Join-Path $PSScriptRoot 'qkflash_at32f405.uvprojx'
$uvision = Join-Path $KeilRoot 'UV4\uVision.com'
$uv4 = Join-Path $KeilRoot 'UV4\UV4.exe'
$flag = if ($Action -eq 'Rebuild') { '-r' } else { '-b' }
$targets = @(
    'Bootloader',
    'App_A',
    'App_B'
)

foreach ($required in @($project, $uvision, $uv4)) {
    if (-not (Test-Path -LiteralPath $required)) { throw "Required file not found: $required" }
}

$bspRoot = Join-Path $PSScriptRoot '..\..\..\build\at32f405-bsp'
& (Join-Path $PSScriptRoot '..\sync-bsp-overrides.ps1') -BspRoot $bspRoot

function New-SingleTargetProject {
    param([string]$Target)
    [xml]$xml = Get-Content -LiteralPath $project -Raw
    $selected = $xml.Project.Targets.SelectSingleNode("Target[TargetName='$Target']")
    if ($null -eq $selected) { throw "Keil target not found: $Target" }
    foreach ($node in @($xml.Project.Targets.SelectNodes('Target'))) {
        if ($node.TargetName -ne $Target) { [void]$xml.Project.Targets.RemoveChild($node) }
    }
    $temporary = Join-Path $PSScriptRoot ("qkflash_{0}.build.uvprojx" -f $Target)
    $settings = [Xml.XmlWriterSettings]::new()
    $settings.Indent = $true
    $settings.Encoding = [Text.UTF8Encoding]::new($false)
    $writer = [Xml.XmlWriter]::Create($temporary, $settings)
    try { $xml.Save($writer) } finally { $writer.Dispose() }
    return $temporary
}

function Invoke-KeilTarget {
    param([string]$Target, [string]$BuildFlag)
    $log = Join-Path $PSScriptRoot ("build-{0}.log" -f $Target)
    $singleTargetProject = New-SingleTargetProject -Target $Target
    if (Test-Path -LiteralPath $log) { Remove-Item -LiteralPath $log -Force }
    Write-Host "==== $BuildFlag $Target ===="
    try {
        & $uvision $BuildFlag $singleTargetProject ("-t{0}" -f $Target) -j0 -o $log
        $code = $LASTEXITCODE
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log }
        if ($code -gt 1) { throw "Keil target $Target failed with exit code $code" }
    }
    finally {
        if (Test-Path -LiteralPath $singleTargetProject) {
            Remove-Item -LiteralPath $singleTargetProject -Force
        }
    }
}

foreach ($target in $targets) { Invoke-KeilTarget -Target $target -BuildFlag $flag }
& (Join-Path $PSScriptRoot 'merge-keil-images.ps1')

if ($DependenciesOnly) {
    Write-Host 'Keil Factory dependencies are ready.'
    return
}

Invoke-KeilTarget -Target 'Factory' -BuildFlag $flag

$factoryAxf = Join-Path $PSScriptRoot 'Objects\Factory\qkflash_at32_factory.axf'
$factoryHex = Join-Path $PSScriptRoot 'Objects\Factory\qkflash_at32_factory.hex'
$factoryBin = Join-Path $PSScriptRoot 'Objects\Factory\qkflash_at32_factory.bin'
foreach ($artifact in @($factoryAxf, $factoryHex, $factoryBin)) {
    if (-not (Test-Path -LiteralPath $artifact)) { throw "Expected Keil artifact missing: $artifact" }
}
Write-Host 'Keil factory artifacts are ready:'
Get-Item $factoryAxf, $factoryHex, $factoryBin | Select-Object FullName, Length, LastWriteTime | Format-Table -AutoSize

if ($Download) {
    Write-Host '==== Download Factory ===='
    $downloadProject = New-SingleTargetProject -Target 'Factory'
    try {
        & $uvision -f $downloadProject '-tFactory' -j0
        if ($LASTEXITCODE -gt 1) { throw "Keil download failed with exit code $LASTEXITCODE" }
    }
    finally {
        if (Test-Path -LiteralPath $downloadProject) { Remove-Item -LiteralPath $downloadProject -Force }
    }
}
