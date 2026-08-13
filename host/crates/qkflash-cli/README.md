# QKFlash CLI

`qkflash` is the command-line frontend for the Rust `qkflash-core` library.
It supports SPI NOR and SPI NAND over the same WinUSB protocol as the Tauri
desktop client.

Typical full programming flow:

```powershell
qkflash program --chip W25N01GV --input image.bin --max-frequency 72MHz
```

NAND internal ECC is enabled by default. Disable it only when the image/OOB
workflow requires raw controller-managed data:

```powershell
qkflash program --chip W25N01GV --input image.bin --ecc off
```

Long operations can be cancelled with `Ctrl+C`; the CLI exits with code 130
and reports a machine-readable `cancelled` error when `--json` is used.

The command performs target configuration, NAND bad-block scanning, erase,
blank check, programming and verification. After an erase, complete all-`FF`
pages are skipped by default when the connected firmware advertises that
capability. Pass `--no-skip-blank-pages` only when every erased page must still
receive a program command.

Use `qkflash <command> --help` for operation-specific options. Add
`--json` for machine-readable final results; progress remains on stderr.

Useful diagnostics:

```powershell
qkflash probe
qkflash detect --voltage 3.3 --kind nand
qkflash read-id --chip W25N01GV --max-frequency 72MHz --no-adaptive
qkflash scan-bad-blocks --chip W25N01GV
qkflash diagnose --chip W25N01GV --length 1MiB --reads 5
qkflash usb-benchmark --direction both --total 64MiB
```

With `--json`, failures use a stable envelope containing `status`, `code`,
`message`, `cancelled`, and `details` fields.

Build and test:

```powershell
cargo test --manifest-path .\Cargo.toml
cargo clippy --manifest-path .\Cargo.toml --all-targets --no-deps -- -D warnings
cargo build --release --manifest-path .\Cargo.toml
```

The release executable is written to `target\release\qkflash.exe`.
