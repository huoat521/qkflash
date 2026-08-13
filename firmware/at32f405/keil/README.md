# AT32F405 Keil MDK project

This directory adds a Keil MDK5 build alongside the existing CMake/GCC build.
Both build systems compile the same source files and use the same target identity
macros from `boot_control.h`.

## Requirements

- Keil MDK 5.26 or newer with ARM Compiler 5.06.
- `ArteryTek.AT32F402_405_DFP` 2.1.5.
- The AT32F402/405 BSP extracted at `build/at32f405-bsp`. Running
  `firmware/at32f405/build.ps1` once downloads it when necessary.

The build scripts apply the tracked files under
`firmware/at32f405/bsp-overrides` to the downloaded BSP before compiling. This
keeps the WinUSB stream queue and HS FIFO tuning reproducible without checking
the complete vendor BSP into the repository.

Open `qkflash_at32f405.uvprojx` in uVision. It contains four targets:

- `Bootloader` at `0x08000000`, size 20 KiB.
- `App_A` at `0x08005000`, size 116 KiB.
- `App_B` at `0x08022000`, size 116 KiB.
- `Factory`, a 256 KiB image containing all three preceding targets.

## Build

For a complete factory image, run:

```powershell
powershell -ExecutionPolicy Bypass -File .\firmware\at32f405\keil\build-keil.ps1 -Action Rebuild
```

The script builds the first three targets, validates and merges their Intel HEX
files, then builds the Factory AXF/HEX. Outputs are placed below
`firmware/at32f405/keil/Objects`.

In the GUI, select and build `Factory`. Its pre-build command builds
Bootloader, App A, and App B when needed, validates and merges their HEX files,
then assembles the complete image. The component targets can still be selected
and built individually while developing or debugging one image.

## Download with CMSIS-DAP

Select `Factory`, then configure `Options for Target`:

1. Debug: `CMSIS-DAP Debugger`, Port `SW`, clock 1-2 MHz.
2. Utilities: use the same CMSIS-DAP target driver.
3. Flash Download: select `AT32F405_256.FLM` at `0x08000000`, size `0x40000`.
4. Enable full-chip erase, Program, Verify, and Reset and Run.

Use `Flash -> Download` to program the complete Bootloader + A/B image. The
command-line equivalent is intentionally explicit because it changes hardware:

```powershell
powershell -ExecutionPolicy Bypass -File .\firmware\at32f405\keil\build-keil.ps1 -Download
```

Do not download only App A or App B to a blank chip; a blank chip also needs the
Bootloader. The existing CMake workflow remains:

```powershell
powershell -ExecutionPolicy Bypass -File .\firmware\at32f405\build.ps1
```

`generate-project.ps1` recreates the `.uvprojx` from the official AT32 template
when the source list or pack version changes.
