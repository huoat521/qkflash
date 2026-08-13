# QKFlash

**English** | [中文](README_zh.md)

<p align="center">
  <img src="img/qkflash.png" alt="QKFlash" width="280" />
</p>

<p align="center">
  <img src="img/main_board.png" alt="QKFlash programmer board" width="520" />
</p>

QKFlash is an open-source Windows programmer for **SPI NOR** and **SPI NAND** flash.

The desktop app is built with Tauri 2, Vue 3, Rust and WinUSB. The AT32F405CCT7 firmware provides target power control, QSPI access and A/B application updates. Development drew on ideas and prior art from the [NANDO](https://github.com/bbogush/nand_programmer) (NAND Open programmer) project.

## Features

- WinUSB device discovery, connect, status and safe release
- SPI NOR / SPI NAND chip database, JEDEC ID match and model filter
- 1.8 V / 3.3 V target power, measured VIO check, adaptive SPI width and clock
- Read, Program, Verify, Erase, Blank Check, Stop and NAND bad-block scan
- Streaming file I/O for large images
- NAND stop / skip-bad-block strategies and partition-aware programming
- Hex view / byte compare, project recipes, dual-image firmware update
- CLI (`qkflash`) and GUI (`qkflash-studio`) share the same Rust core

## Performance

Numbers below are for the AT32F405CCT7 programmer. Flash throughput depends on the chip, bus width and negotiated clock; USB figures are raw transport ceilings from `usb-benchmark`, not end-to-end program speed.

| Path | Limit | Notes |
|------|------:|-------|
| QSPI clock | **72 MHz** | Board/firmware max (`NP_BOARD_MAX_QSPI_KHZ`); host may request up to this, then adaptive tuning can lower it. |
| USB | **USB 2.0 High Speed** (480 Mbps PHY) | WinUSB bulk over the internal HS PHY. Measured pipe ceiling ≈ **41.6 MiB/s IN** / **39.8 MiB/s OUT** (no verify). HS bulk theoretical max ≈ 50.8 MiB/s. |
| Flash program | ≈ **13.5 MiB/s** | Typical sustained write on W25N01GV (QSPI + NAND page cycle bound). Real read/program is limited by the flash side, not by USB. |

## Repository layout

```text
common/                 Host↔MCU shared protocol and flash profile headers
firmware/at32f405/      AT32F405CCT7 firmware (CMake + Keil)
hardware/easyeda/       EasyEDA Pro schematic/PCB source (.eprj2)
host/                   Desktop GUI + CLI
  crates/qkflash-core/  Device protocol, WinUSB, chip DB, workflows
  crates/qkflash-cli/   Command-line client
  src/                  Vue 3 UI
  src-tauri/            Tauri command layer / Windows packaging
docs/                   AT32, CLI and project-recipe docs
```

Editable hardware source: `hardware/easyeda/flash_programmer.eprj2`

## Build host software

```powershell
cd host
npm install
npm run tauri dev
```

Tests and release packages:

```powershell
cargo test --manifest-path crates\qkflash-core\Cargo.toml
cargo run --manifest-path crates\qkflash-cli\Cargo.toml -- --help
npm run build
npm run tauri build
```

GUI installers land under `host/src-tauri/target/release/bundle`.

## Build firmware

Requires `cmake`, `mingw32-make` and an `arm-none-eabi` toolchain. The build script downloads the Artery AT32F402/F405 BSP when needed.

```powershell
.\firmware\at32f405\build.ps1
```

Outputs under `build/at32f405/`:

- `qkflash_at32_bootloader.bin`
- `qkflash_at32_app_a.bin`
- `qkflash_at32_app_b.bin`
- `qkflash_at32_factory.bin`

For a normal programmer firmware upgrade, use the factory image only. The client detects the active A/B slot and writes the other application automatically:

```powershell
qkflash firmware-update --input .\build\at32f405\qkflash_at32_factory.bin
```

Keil MDK project: `firmware/at32f405/keil/`

## Documentation

| Doc | Description |
|-----|-------------|
| [docs/CLI.md](docs/CLI.md) | CLI reference |
| [docs/PROJECT_RECIPES.md](docs/PROJECT_RECIPES.md) | Project recipe format |
| [docs/AT32F405_IMPLEMENTATION.md](docs/AT32F405_IMPLEMENTATION.md) | Firmware notes |
| [docs/AT32F405_USB_THROUGHPUT.md](docs/AT32F405_USB_THROUGHPUT.md) | USB throughput notes |
| [host/README.md](host/README.md) | Desktop app details |

## Safety

Program, Erase and firmware update are destructive. Confirm chip model, address range and length before running them. On new hardware, start with Detect and small read-only tests to verify JEDEC ID, VIO, WP#/HOLD# and SPI stability.

## Acknowledgments

QKFlash was developed with reference to **NANDO** (NAND Open programmer) by [bbogush](https://github.com/bbogush/nand_programmer): an open-source STM32-based NAND / SPI flash programmer (GPLv3). QKFlash is a separate project with a new host stack, AT32F405 hardware and SPI NOR/NAND-focused workflow; we thank the NANDO authors and contributors for their prior work.

## License

Copyright (C) 2026 QKFlash authors.

This project is licensed under the [GNU General Public License v3.0](LICENSE).

Third-party MCU BSP and middleware components retain their own license notices.
