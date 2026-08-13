param(
    [string]$BootHex = "$PSScriptRoot\Objects\Bootloader\qkflash_at32_bootloader.hex",
    [string]$AppAHex = "$PSScriptRoot\Objects\AppA\qkflash_at32_app_a.hex",
    [string]$AppBHex = "$PSScriptRoot\Objects\AppB\qkflash_at32_app_b.hex",
    [string]$OutputBin = "$PSScriptRoot\Objects\Factory\qkflash_at32_factory.bin"
)

$ErrorActionPreference = 'Stop'
$FlashBase = 0x08000000L
$FlashSize = 0x00040000
$image = [byte[]]::new($FlashSize)
for ($index = 0; $index -lt $image.Length; ++$index) { $image[$index] = 0xff }

function Import-IntelHex {
    param(
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)][long]$Minimum,
        [Parameter(Mandatory)][long]$Maximum
    )

    if (-not (Test-Path -LiteralPath $Path)) {
        throw "Missing Keil output: $Path. Build Bootloader, App A and App B first."
    }

    [long]$addressBase = 0
    [long]$lowest = [long]::MaxValue
    [long]$highest = 0

    foreach ($rawLine in [IO.File]::ReadLines($Path)) {
        $line = $rawLine.Trim()
        if ($line.Length -eq 0) { continue }
        if ($line[0] -ne ':') { throw "Invalid Intel HEX record in ${Path}: $line" }

        $count = [Convert]::ToInt32($line.Substring(1, 2), 16)
        $address = [Convert]::ToInt32($line.Substring(3, 4), 16)
        $type = [Convert]::ToInt32($line.Substring(7, 2), 16)
        $expectedLength = 11 + ($count * 2)
        if ($line.Length -ne $expectedLength) {
            throw "Invalid Intel HEX record length in ${Path}: $line"
        }

        $sum = 0
        for ($index = 1; $index -lt $line.Length; $index += 2) {
            $sum += [Convert]::ToInt32($line.Substring($index, 2), 16)
        }
        if (($sum -band 0xff) -ne 0) {
            throw "Intel HEX checksum failure in ${Path}: $line"
        }

        switch ($type) {
            0 {
                [long]$absolute = $addressBase + $address
                if ($absolute -lt $Minimum -or ($absolute + $count) -gt $Maximum) {
                    throw ('HEX data outside target partition: {0} at 0x{1:X8}' -f $Path, $absolute)
                }
                for ($offset = 0; $offset -lt $count; ++$offset) {
                    $value = [Convert]::ToByte($line.Substring(9 + ($offset * 2), 2), 16)
                    $image[[int]($absolute - $FlashBase + $offset)] = $value
                }
                if ($absolute -lt $lowest) { $lowest = $absolute }
                if (($absolute + $count) -gt $highest) { $highest = $absolute + $count }
            }
            1 { break }
            2 {
                $segment = [Convert]::ToInt32($line.Substring(9, 4), 16)
                $addressBase = [long]$segment -shl 4
            }
            4 {
                $upper = [Convert]::ToInt32($line.Substring(9, 4), 16)
                $addressBase = [long]$upper -shl 16
            }
            { $_ -in 3, 5 } { }
            default { throw "Unsupported Intel HEX record type $type in $Path" }
        }
    }

    if ($lowest -eq [long]::MaxValue) { throw "No data records found in $Path" }
    Write-Host ('Merged {0}: 0x{1:X8}-0x{2:X8}' -f (Split-Path $Path -Leaf), $lowest, ($highest - 1))
}

Import-IntelHex -Path $BootHex -Minimum 0x08000000L -Maximum 0x08005000L
Import-IntelHex -Path $AppAHex -Minimum 0x08005000L -Maximum 0x08022000L
Import-IntelHex -Path $AppBHex -Minimum 0x08022000L -Maximum 0x0803F000L

$outputDirectory = Split-Path -Parent $OutputBin
[IO.Directory]::CreateDirectory($outputDirectory) | Out-Null
[IO.File]::WriteAllBytes($OutputBin, $image)
$hash = (Get-FileHash -LiteralPath $OutputBin -Algorithm SHA256).Hash
Write-Host "Factory image: $OutputBin"
Write-Host "Size: $($image.Length) bytes"
Write-Host "SHA256: $hash"
