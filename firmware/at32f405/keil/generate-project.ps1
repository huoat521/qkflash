param(
    [string]$BspRoot = '',
    [string]$Output = "$PSScriptRoot\qkflash_at32f405.uvprojx"
)

$ErrorActionPreference = 'Stop'
$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..\..'))
if (-not $BspRoot) { $BspRoot = Join-Path $repoRoot 'build\at32f405-bsp' }
$template = Join-Path $BspRoot 'project\at_start_f405\templates\mdk_v5\template.uvprojx'
if (-not (Test-Path -LiteralPath $template)) {
    throw "AT32 BSP template not found: $template. Run firmware\at32f405\build.ps1 once first."
}

[xml]$document = Get-Content -LiteralPath $template -Raw
$targetsNode = $document.Project.Targets
$prototype = $targetsNode.SelectSingleNode('Target').CloneNode($true)
$targetsNode.RemoveAll()

function Set-NodeText {
    param([xml.XmlNode]$Node, [string]$XPath, [string]$Value)
    $child = $Node.SelectSingleNode($XPath)
    if ($null -eq $child) { throw "Template node not found: $XPath" }
    $child.InnerText = $Value
}

function Add-FileBuildExclusion {
    param(
        [xml.XmlDocument]$Document,
        [xml.XmlNode]$Target,
        [xml.XmlNode]$File,
        [int]$FileType
    )
    $fileOption = $Document.CreateElement('FileOption')
    $common = $Target.SelectSingleNode('TargetOption/CommonProperty').CloneNode($true)
    Set-NodeText $common 'IncludeInBuild' '0'
    [void]$fileOption.AppendChild($common)

    $fileArmAds = $Document.CreateElement('FileArmAds')
    $toolOptions = if ($FileType -eq 2) {
        $Target.SelectSingleNode('TargetOption/TargetArmAds/Aads')
    } else {
        $Target.SelectSingleNode('TargetOption/TargetArmAds/Cads')
    }
    if ($null -eq $toolOptions) { throw "Tool options not found for file type $FileType" }
    [void]$fileArmAds.AppendChild($toolOptions.CloneNode($true))
    [void]$fileOption.AppendChild($fileArmAds)
    [void]$File.AppendChild($fileOption)
}

function Add-FileGroup {
    param(
        [xml.XmlDocument]$Document,
        [xml.XmlNode]$Target,
        [xml.XmlNode]$Groups,
        [string]$Name,
        [object[]]$Files,
        [bool]$IncludeInBuild
    )
    $group = $Document.CreateElement('Group')
    $groupName = $Document.CreateElement('GroupName')
    $groupName.InnerText = $Name
    [void]$group.AppendChild($groupName)
    $filesNode = $Document.CreateElement('Files')
    foreach ($item in $Files) {
        $file = $Document.CreateElement('File')
        foreach ($entry in @(
            @('FileName', [IO.Path]::GetFileName($item.Path)),
            @('FileType', [string]$item.Type),
            @('FilePath', [string]$item.Path))) {
            $element = $Document.CreateElement($entry[0])
            $element.InnerText = $entry[1]
            [void]$file.AppendChild($element)
        }
        if (-not $IncludeInBuild) {
            Add-FileBuildExclusion $Document $Target $file ([int]$item.Type)
        }
        [void]$filesNode.AppendChild($file)
    }
    [void]$group.AppendChild($filesNode)
    [void]$Groups.AppendChild($group)
}

function New-FileEntry([string]$Path, [int]$Type = 1) {
    [PSCustomObject]@{ Path = $Path; Type = $Type }
}

$bspPrefix = '..\..\..\build\at32f405-bsp'
$includePath = @(
    '..\include',
    '..\..\..\common',
    "$bspPrefix\libraries\drivers\inc",
    "$bspPrefix\libraries\cmsis\cm4\core_support",
    "$bspPrefix\libraries\cmsis\cm4\device_support",
    "$bspPrefix\middlewares\usb_drivers\inc",
    "$bspPrefix\middlewares\usbd_class\winusb"
) -join ';'

$platformFiles = @(
    (New-FileEntry '..\src\clock.c'),
    (New-FileEntry '..\src\board.c'),
    (New-FileEntry '..\src\boot_control.c'),
    (New-FileEntry '..\src\debug_uart.c'),
    (New-FileEntry '..\..\..\common\np_protocol_v3.c')
)
$driverFiles = @(
    'adc', 'crm', 'crc', 'dma', 'flash', 'gpio', 'misc', 'pwc', 'qspi', 'scfg', 'usart', 'usb', 'wdt'
) | ForEach-Object { New-FileEntry "$bspPrefix\libraries\drivers\src\at32f402_405_$_.c" }
$cmsisFiles = @(
    (New-FileEntry "$bspPrefix\libraries\cmsis\cm4\device_support\system_at32f402_405.c"),
    (New-FileEntry "$bspPrefix\libraries\cmsis\cm4\device_support\startup\mdk\startup_at32f402_405.s" 2)
)
$appFiles = @(
    (New-FileEntry '..\src\main.c'),
    (New-FileEntry '..\src\qspi_mem.c'),
    (New-FileEntry '..\src\flash_engine.c'),
    (New-FileEntry '..\src\firmware_update.c'),
    (New-FileEntry '..\src\protocol_engine.c'),
    (New-FileEntry '..\src\usb_device.c')
)
$usbFiles = @(
    'usb_core.c', 'usbd_core.c', 'usbd_int.c', 'usbd_sdr.c'
) | ForEach-Object { New-FileEntry "$bspPrefix\middlewares\usb_drivers\src\$_" }
$usbFiles += @(
    (New-FileEntry "$bspPrefix\middlewares\usbd_class\winusb\winusb_class.c"),
    (New-FileEntry "$bspPrefix\middlewares\usbd_class\winusb\winusb_desc.c")
)

$configurations = @(
    [PSCustomObject]@{
        Name = 'Bootloader'; OutputDir = '.\Objects\Bootloader\'; OutputName = 'qkflash_at32_bootloader'
        Define = 'AT32F405CCT7,USE_STDPERIPH_DRIVER,NP_AT32_BOOTLOADER'; Start = '0x08000000'; Size = '0x00005000'
        Scatter = '.\bootloader.sct'; Kind = 'Bootloader'
    },
    [PSCustomObject]@{
        Name = 'App_A'; OutputDir = '.\Objects\AppA\'; OutputName = 'qkflash_at32_app_a'
        Define = 'AT32F405CCT7,USE_STDPERIPH_DRIVER,NP_AT32_APP_A'; Start = '0x08005000'; Size = '0x0001D000'
        Scatter = '.\app_a.sct'; Kind = 'App'
    },
    [PSCustomObject]@{
        Name = 'App_B'; OutputDir = '.\Objects\AppB\'; OutputName = 'qkflash_at32_app_b'
        Define = 'AT32F405CCT7,USE_STDPERIPH_DRIVER,NP_AT32_APP_B'; Start = '0x08022000'; Size = '0x0001D000'
        Scatter = '.\app_b.sct'; Kind = 'App'
    },
    [PSCustomObject]@{
        Name = 'Factory'; OutputDir = '.\Objects\Factory\'; OutputName = 'qkflash_at32_factory'
        Define = 'AT32F405CCT7'; Start = '0x08000000'; Size = '0x00040000'
        Scatter = '.\factory.sct'; Kind = 'Factory'
    }
)

foreach ($configuration in $configurations) {
    $target = $prototype.CloneNode($true)
    Set-NodeText $target 'TargetName' $configuration.Name
    Set-NodeText $target 'pCCUsed' '5060750::V5.06 update 6 (build 750)::.\ARMCC'
    Set-NodeText $target 'uAC6' '0'
    Set-NodeText $target 'TargetOption/TargetCommonOption/Device' 'AT32F405CCT7'
    Set-NodeText $target 'TargetOption/TargetCommonOption/Vendor' 'ArteryTek'
    Set-NodeText $target 'TargetOption/TargetCommonOption/PackID' 'ArteryTek.AT32F402_405_DFP.2.1.5'
    Set-NodeText $target 'TargetOption/TargetCommonOption/Cpu' ("IRAM(0x20000000,0x19800) IROM({0},{1}) CPUTYPE(`"Cortex-M4`") FPU2 CLOCK(12000000) ELITTLE" -f $configuration.Start, $configuration.Size)
    Set-NodeText $target 'TargetOption/TargetCommonOption/RegisterFile' '$$Device:AT32F405CCT7$Device\Include\at32f405.h'
    Set-NodeText $target 'TargetOption/TargetCommonOption/SFDFile' '$$Device:AT32F405CCT7$SVD\AT32F405xx_v2.svd'
    Set-NodeText $target 'TargetOption/TargetCommonOption/RegisterFilePath' 'AT32F405CCT7$Device\Include\at32f405.h\'
    Set-NodeText $target 'TargetOption/TargetCommonOption/DBRegisterFilePath' 'AT32F405CCT7$Device\Include\at32f405.h\'
    Set-NodeText $target 'TargetOption/TargetCommonOption/TargetStatus/InvalidFlash' '0'
    Set-NodeText $target 'TargetOption/TargetCommonOption/OutputDirectory' $configuration.OutputDir
    Set-NodeText $target 'TargetOption/TargetCommonOption/OutputName' $configuration.OutputName
    Set-NodeText $target 'TargetOption/TargetCommonOption/CreateHexFile' '1'
    Set-NodeText $target 'TargetOption/TargetCommonOption/SelectedForBatchBuild' '0'
    Set-NodeText $target 'TargetOption/TargetArmAds/ArmAdsMisc/useUlib' '1'
    Set-NodeText $target 'TargetOption/TargetArmAds/ArmAdsMisc/OnChipMemories/IROM/StartAddress' $configuration.Start
    Set-NodeText $target 'TargetOption/TargetArmAds/ArmAdsMisc/OnChipMemories/IROM/Size' $configuration.Size
    Set-NodeText $target 'TargetOption/TargetArmAds/ArmAdsMisc/OnChipMemories/OCR_RVCT4/StartAddress' $configuration.Start
    Set-NodeText $target 'TargetOption/TargetArmAds/ArmAdsMisc/OnChipMemories/OCR_RVCT4/Size' $configuration.Size
    Set-NodeText $target 'TargetOption/TargetArmAds/Cads/uC99' '1'
    Set-NodeText $target 'TargetOption/TargetArmAds/Cads/uGnu' '1'
    Set-NodeText $target 'TargetOption/TargetArmAds/Cads/VariousControls/MiscControls' '--preinclude=stddef.h'
    Set-NodeText $target 'TargetOption/TargetArmAds/Cads/VariousControls/Define' $configuration.Define
    Set-NodeText $target 'TargetOption/TargetArmAds/Cads/VariousControls/IncludePath' $includePath
    Set-NodeText $target 'TargetOption/TargetArmAds/LDads/umfTarg' '0'
    Set-NodeText $target 'TargetOption/TargetArmAds/LDads/useFile' '1'
    Set-NodeText $target 'TargetOption/TargetArmAds/LDads/TextAddressRange' $configuration.Start
    Set-NodeText $target 'TargetOption/TargetArmAds/LDads/DataAddressRange' '0x20000000'
    Set-NodeText $target 'TargetOption/TargetArmAds/LDads/ScatterFile' $configuration.Scatter
    Set-NodeText $target 'TargetOption/TargetArmAds/LDads/Misc' ''

    # uVision treats the source tree as project-wide even though uvprojx stores
    # it once per target.  Every target therefore needs the exact same groups
    # and files; target-specific membership is expressed with IncludeInBuild=0.
    [void]$targetsNode.AppendChild($target)
    $groups = $target.SelectSingleNode('Groups')
    $groups.RemoveAll()

    Add-FileGroup $document $target $groups 'Bootloader' @((New-FileEntry '..\bootloader\main.c')) ($configuration.Kind -eq 'Bootloader')
    Add-FileGroup $document $target $groups 'Application' $appFiles ($configuration.Kind -eq 'App')
    Add-FileGroup $document $target $groups 'Platform' $platformFiles ($configuration.Kind -ne 'Factory')
    Add-FileGroup $document $target $groups 'AT32 drivers' $driverFiles ($configuration.Kind -ne 'Factory')
    Add-FileGroup $document $target $groups 'USB WinUSB' $usbFiles ($configuration.Kind -eq 'App')
    Add-FileGroup $document $target $groups 'CMSIS' $cmsisFiles ($configuration.Kind -ne 'Factory')
    Add-FileGroup $document $target $groups 'Factory image' @((New-FileEntry '.\factory_image.s' 2)) ($configuration.Kind -eq 'Factory')

    if ($configuration.Kind -eq 'Factory') {
        Set-NodeText $target 'TargetOption/TargetCommonOption/BeforeMake/RunUserProg1' '1'
        Set-NodeText $target 'TargetOption/TargetCommonOption/BeforeMake/UserProg1Name' 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\build-keil.ps1" -Action Build -DependenciesOnly'
        Set-NodeText $target 'TargetOption/TargetCommonOption/BeforeMake/nStopB1X' '0'
    }
}

$settings = [Xml.XmlWriterSettings]::new()
$settings.Indent = $true
$settings.IndentChars = '  '
$settings.Encoding = [Text.UTF8Encoding]::new($false)
$writer = [Xml.XmlWriter]::Create($Output, $settings)
try { $document.Save($writer) } finally { $writer.Dispose() }
Write-Host "Generated Keil project: $Output"
