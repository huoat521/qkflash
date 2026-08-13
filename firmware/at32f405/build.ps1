param([string]$Configuration='Release',[string]$BspRoot='',[string]$BuildDir='')
$ErrorActionPreference='Stop'
$RepoRoot=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$BuildRoot=if($BuildDir){$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($BuildDir)}else{Join-Path $RepoRoot 'build\at32f405'}
if(-not $BspRoot){$BspRoot=Join-Path $RepoRoot 'build\at32f405-bsp'}
$Header=Join-Path $BspRoot 'libraries\cmsis\cm4\device_support\at32f402_405.h'
if(-not(Test-Path $Header)){
  $Zip=Join-Path $RepoRoot 'build\AT32F402_405_Firmware_Library_V2.1.6.zip'
  if(-not(Test-Path $Zip)){Invoke-WebRequest -UseBasicParsing 'https://www.arterychip.com/file/download/2197' -OutFile $Zip}
  New-Item -ItemType Directory -Force $BspRoot|Out-Null
  tar -xf $Zip -C $BspRoot
  if($LASTEXITCODE){throw "AT32 BSP extraction failed ($LASTEXITCODE)"}
}
& (Join-Path $PSScriptRoot 'sync-bsp-overrides.ps1') -BspRoot $BspRoot
if($LASTEXITCODE){throw "AT32 BSP override sync failed ($LASTEXITCODE)"}
$Cmake=(Get-Command cmake).Source; $Make=(Get-Command mingw32-make).Source
& $Cmake -S $PSScriptRoot -B $BuildRoot -G 'MinGW Makefiles' "-DCMAKE_MAKE_PROGRAM=$Make" "-DCMAKE_TOOLCHAIN_FILE=$PSScriptRoot\cmake\arm-none-eabi.cmake" "-DCMAKE_BUILD_TYPE=$Configuration" "-DAT32_BSP_ROOT=$BspRoot"
if($LASTEXITCODE){throw "CMake configure failed ($LASTEXITCODE)"}
& $Cmake --build $BuildRoot --parallel
if($LASTEXITCODE){throw "Firmware build failed ($LASTEXITCODE)"}
$factory=New-Object byte[] (256*1024)
for($i=0;$i -lt $factory.Length;$i++){$factory[$i]=0xff}
foreach($item in @(@('qkflash_at32_bootloader.bin',0),@('qkflash_at32_app_a.bin',0x5000),@('qkflash_at32_app_b.bin',0x22000))){$bytes=[IO.File]::ReadAllBytes((Join-Path $BuildRoot $item[0]));[Array]::Copy($bytes,0,$factory,$item[1],$bytes.Length)}
[IO.File]::WriteAllBytes((Join-Path $BuildRoot 'qkflash_at32_factory.bin'),$factory)
