# AT32F405CCT7 SPI programmer implementation

This branch is a complete AT32F405CCT7 variant of the USB HS SPI programmer.
The editable hardware is in `hardware/easyeda/flash_programmer.eprj2`; the PCB scope is
placement on the existing 48 mm x 41 mm outline, so the visible ratsnest is
intentional and copper routing is not part of this delivery.

## Hardware

- U1: AT32F405CCT7, LQFP48, 216 MHz Cortex-M4F, 256 KiB Flash and 102 KiB SRAM.
- USB HS: the internal high-speed PHY uses the dedicated D-/D+ pins, PB13 VBUS
  sensing and a 12 kOhm 1% REXT resistor. USBLC6-2SC6 provides connector ESD
  protection.
- QSPI1: PB6 CS, PB4 CLK, PB5 IO0, PB7 IO1, PA15 IO2 and PB3 IO3. The data
  path supports 1-1-1, 1-1-2, 1-2-2, 1-1-4 and 1-4-4 operations at up to
  72 MHz.
- TXB0108 level shifts the target interface. AP2112K-3.3 powers the
  controller-side logic. A TLV75801PDBVR powered from USB VBUS generates and
  enables the target rail; its 249 kOhm / 110 kOhm divider produces about
  1.80 V by default, while PA12 turns on a 2N7002 and parallels 90.9 kOhm with
  the lower divider resistor to produce about 3.30 V. A 100 kOhm PA12 pulldown
  makes an unprogrammed or resetting MCU default to the safer 1.8 V.
- PC13 controls translator OE, PF7 target power, PA12 target voltage and PA0
  measures target voltage. PA1 drives the active-low error LED and PA2 drives
  the active-low activity LED. Voltage changes are interlocked: OE and power
  are forced low, the feedback divider is changed, target power is restored,
  eight ADC samples are checked against a +/-200 mV window, and only then is
  OE released. The current schematic does not connect `TARGET_RESET_MCU` to an
  MCU pin, so the protocol compatibility reset hook is intentionally a no-op.
  PA13/PA14 are SWD. A 12 MHz HSE feeds the 216 MHz system clock and 48 MHz USB
  clock.
- RN1 is an EXB2HV220JV 3.8 mm x 1.6 mm SMD network containing eight isolated
  22 ohm resistors.
  Seven channels damp CS, CLK, IO0..IO3 and target reset; the eighth channel
  is intentionally unused. The debug UART keeps its two discrete 22 ohm
  resistors.
- USART1 is available as a 3.3 V TTL debug port at 115200 8-N-1. J3 pins 1..4
  are GND, 3V3, TX (PA9) and RX (PA10); TX/RX use 22 ohm series resistors.

## Firmware layout and recovery

| Region | Address | Size |
|---|---:|---:|
| Resident A/B bootloader | 0x08000000 | 20 KiB |
| Application A | 0x08005000 | 116 KiB |
| Application B | 0x08022000 | 116 KiB |
| Metadata copy 0 | 0x0803F000 | 2 KiB |
| Metadata copy 1 | 0x0803F800 | 2 KiB |

The factory image is exactly 256 KiB and contains both independently linked
applications. An update only erases the inactive slot. The boot metadata uses
two alternating flash sectors with sequence numbers and CRC32, so loss of
power during metadata replacement leaves the preceding copy valid. After the
new vector table and image are checked, it is marked pending and trial-booted
under the watchdog. The application confirms only after QSPI and USB
initialization; a reset before confirmation clears the pending image and rolls
back to the previous active slot.

## Which image to use for an update

The A/B split is a run-time safety mechanism, not just a factory-image build
detail. App A is linked at `0x08005000` and App B at `0x08022000`; the vector
table and absolute code references therefore differ. The public WinUSB update
entry point uses one factory image: QKFlash reads the active slot, extracts
the other application region, and streams it automatically. Raw App A/App B
images remain an internal developer interface only.

Examples:

```powershell
# The factory image is inspected and the inactive App image is extracted.
qkflash firmware-update --input qkflash_at32_factory.bin
```

The bootloader itself is not replaced by this operation. Use the factory image
with SWD/CMSIS-DAP for blank devices or recovery; routine updates leave the
resident bootloader and the active application untouched until the new slot
passes CRC/vector validation and a trial boot confirms it.

The applications identify as `6.4.1-at32-a` and `6.4.1-at32-b`; both use
protocol v3 over the official AT32 WinUSB class. Firmware transfer stays in
the running application and uses the same WinUSB interface: `FW_BEGIN`
validates that the requested slot is inactive, `FW_DATA` progressively erases
and writes it, and `FW_COMMIT` verifies its vector table and CRC32 before
atomically marking it pending. Only then does the application reset. This
keeps application-side updates while adding trial
boot and rollback. The resident bootloader does not enumerate USB and only
selects a valid A/B image; if both images are invalid, BOOT0 and the AT32 ROM
ISP provide board recovery.

## DMA and buffering

QSPI1 is connected to DMA2 Channel 1 through DMAMUX request QSPI1. Aligned
transfers of at least 32 bytes use 32-bit DMA; small or unaligned commands use
the byte FIFO. DMA2 Channel 1, its DMAMUX route and the QSPI FIFO thresholds are
configured once; each transfer only rearms its direction, address and count.
For the normal active-high single Busy bit, QSPI hardware repeats the profile's
status command until the bit clears. Profiles with another Busy polarity or a
multi-bit match retain software polling. Timeouts stop the DMA channel and QSPI
request. Two 32 KiB, 32-byte-aligned application buffers alternate between USB
protocol framing and QSPI access, so a transmitted buffer is never reused
before the USB completion interrupt. Internal-flash update data is consumed
directly from the inactive 32 KiB protocol buffer, with 2 KiB sectors erased on
demand before each write.

## Build

The build helper downloads the official AT32F402/F405 BSP 2.1.6 when it is not
already in `build/`, builds both images with Arm GNU Toolchain, and generates
the combined factory image:

```powershell
.\firmware\at32f405\build.ps1
```

Outputs under `build/at32f405/` are:

- `qkflash_at32_bootloader.bin` and `.hex`
- `qkflash_at32_app_a.bin` and `.hex`
- `qkflash_at32_app_b.bin` and `.hex`
- `qkflash_at32_factory.bin` (256 KiB, bootloader plus both applications)

Before assembling a board, finish PCB routing and run EasyEDA DRC. Initial
bring-up should verify 3.3 V, PA12-low 1.8 V, PA12-high 3.3 V, 12 MHz HSE, USB HS
enumeration, REXT voltage, QSPI clock/CS and all four IO lines before enabling
target power with a flash installed. In the desktop settings, automatic mode
uses `voltage_mv` from the selected SPI profile; if that field is absent, the
application refuses to power the socket until 1.8 V or 3.3 V is explicitly
forced.
