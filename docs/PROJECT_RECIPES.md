# QKFlash project recipes

QKFlash project files are UTF-8 JSON documents with the suffix
`.qkflash.json`. The GUI opens, saves and executes them from the
**Project** menu. The same parser and execution engine is used by
`qkflash project-validate` and `qkflash project-run`.

Paths in `inputs` are resolved relative to the project file.  A project is
validated before target power is enabled: the chip must exist and be
programmable, input ranges must be valid, partitions must not overlap, and all
policy values must be within their supported ranges.

## Complete SPI NAND example

```json
{
  "schema": 1,
  "chip": {
    "model": "W25N01GV",
    "type": "spi-nand",
    "voltage": "3.3",
    "require_id_match": true
  },
  "bus": {
    "adaptive": true,
    "max_frequency_khz": 50000,
    "min_frequency_khz": 1000,
    "preferred_width": 4,
    "spi_mode": 0,
    "stability_reads": 3
  },
  "inputs": [
    {
      "file": "boot.bin",
      "file_offset": 0,
      "flash_offset": 0,
      "length": 0,
      "fill": 255
    },
    {
      "file": "rootfs.bin",
      "file_offset": 0,
      "flash_offset": 8388608,
      "length": 0,
      "fill": 255
    }
  ],
  "actions": [
    "preflight",
    "erase-if-required",
    "blank-check",
    "program",
    "verify"
  ],
  "nand": {
    "data_layout": "main",
    "bad_block_policy": "partition-skip",
    "internal_ecc": true,
    "skip_blank_pages": true,
    "compare_oob": false,
    "verify_frame_bytes": 512,
    "max_bit_errors": 0,
    "boot_good_range": {
      "start_block": 0,
      "last_block": 3
    },
    "partitions": [
      {
        "name": "boot",
        "start_block": 0,
        "last_block": 63,
        "used_blocks": 60,
        "image_offset": 0
      },
      {
        "name": "rootfs",
        "start_block": 64,
        "last_block": 1023,
        "used_blocks": 900,
        "image_offset": 8388608
      }
    ]
  }
}
```

`length: 0` means use the rest of the input file.  The first input's `fill`
value initializes the composed image (`255`/`FF` is recommended).  Later
inputs overwrite earlier inputs when their image ranges overlap.

## Action semantics

- `preflight`: read the ID after voltage selection and adaptive SPI tuning;
  fail before any destructive operation when the ID does not match.
- `erase-chip`: erase the entire chip once before programming images (Studio
  default). When present with `blank-check`, the blank-check also runs once
  for the whole chip.
- `erase`: always erase all blocks that cover the selected image segments.
- `erase-if-required`: read first and skip erase when the segment is already
  blank.
- `blank-check`: require erased data before programming. With `erase-chip` this
  checks the whole chip once; otherwise it checks each image range.
- `program`: program the composed image.  SPI NAND can skip all-`FF` pages.
- `verify`: read back and compare using the configured NAND tolerance.

Configuration and optional `preflight` always happen first. With `erase-chip`,
the chip is erased (and blank-checked) once, then every image is programmed,
then every image is verified. Per-segment erase/blank-check still run before
programming when `erase-chip` is not used.

## NAND policy

`data_layout` is `main` or `main+oob`. In raw `main+oob` mode, QKFlash forces
the bad-block marker byte in every page to `FF` before programming.  If
internal ECC is enabled, `compare_oob` must be false because the chip may
replace ECC-owned OOB bytes.

`bad_block_policy` supports:

- `stop`: scan first and reject an image range containing a bad block.
- `skip`: preserve the existing logical stream behavior and advance to the
  next good block.
- `partition-skip`: scan once, select exactly `used_blocks` good blocks inside
  every partition, then program explicit physical blocks.  Data can never
  spill into the next partition.

Instead of inline `partitions`, `nand.partition_file` may reference a CSV or
SP32-compatible binary partition table.  CSV rows contain
`start_block,last_block,used_blocks[,name]`.  The binary form contains four
little-endian DWORDs per entry: start block, last block, used blocks and one
reserved DWORD.  Imported partitions consume the composed image sequentially.

`boot_good_range` is checked after the scan.  Any bad block in that inclusive
range stops the project.

Verification counts differing bits in each `verify_frame_bytes` frame.
`max_bit_errors: 0` is exact comparison.  A non-zero value is intended for raw
NAND work with on-chip ECC disabled; it should not be used to hide ordinary
programming failures.

## Adaptive SPI

The initial frequency is the lower of the chip profile limit and
`max_frequency_khz`. QKFlash configures the preferred read/program bus width,
then reads the ID and a 64-byte data sample repeatedly.  An unstable result
halves the clock until `min_frequency_khz`; it then falls back to single-I/O
and repeats.  A stable but different JEDEC ID is treated as a wrong chip, not
as a signal-integrity failure, so it does not waste time retrying every speed.

The selected frequency, read width, program width, mode and attempt count are
written to the project report.  Project execution requires WinUSB protocol v3
when adaptive tuning, explicit NAND ECC control or partition mapping is used.

## CLI

```text
qkflash project-validate --project product.qkflash.json
qkflash project-run --project product.qkflash.json
qkflash project-run --project product.qkflash.json --report result.json
```

The default report path is `<project path>.report.json`.
