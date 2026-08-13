# QKFlash CLI 命令参考

本文假设 `qkflash` 已经加入系统 `PATH`，因此所有示例都直接使用
`qkflash` 命令。QKFlash CLI 支持 SPI NOR 和 SPI NAND。

示例芯片使用 `W25N01GV`；使用其他芯片时替换 `--chip` 的型号即可。



## 芯片与设备检测

```powershell
# 查看数据库中的芯片
qkflash list-chips

# 查看指定芯片参数
qkflash chip-info --chip W25N01GV

# 连接烧录器并查看固件能力
qkflash probe
qkflash -v probe

# 在明确指定的电压下探测 JEDEC ID；不会自动尝试另一个电压
qkflash detect --voltage 1.8
qkflash detect --voltage 3.3 --kind nand
qkflash --json detect --voltage 3.3

# 配置目标芯片并读取 JEDEC ID
qkflash read-id --chip W25N01GV
```

`detect` 只使用低频、单线、只读的标准 JEDEC RDID 命令。`--voltage` 是必填项，
因为错误的 VIO 可能损坏目标 Flash；探测失败时 CLI 不会自动切换到另一档电压。
CLI 会在同一电压下依次兼容标准、带一字节地址和带 dummy cycle 的 RDID 形式；
探测成功后会以匹配型号的 Profile 做一次稳定性确认。

指定 SPI 位宽和最高频率：

```powershell
# QSPI 四线，允许最高 72 MHz，默认仍会进行自适应降频
qkflash read-id --chip W25N01GV --bus-width 4 --max-frequency 72MHz

# SPI 单线
qkflash read-id --chip W25N01GV --bus-width 1 --max-frequency 72MHz

# 禁用自适应频率
qkflash read-id --chip W25N01GV --no-adaptive
```

## 读取 Flash

不指定范围时读取芯片的完整容量：

```powershell
qkflash read --chip W25N01GV --output dump.bin --force
```

读取指定地址范围：

```powershell
qkflash read `
  --chip W25N01GV `
  --output dump_part.bin `
  --offset 0x00000000 `
  --length 16MiB `
  --force
```

读取 SPI NAND 的原始数据（包含 OOB）：

```powershell
qkflash read `
  --chip W25N01GV `
  --output dump_raw.bin `
  --raw `
  --force
```

## 擦除 Flash

整片范围擦除并执行空白检查：

```powershell
qkflash erase --chip W25N01GV
```

擦除指定范围：

```powershell
qkflash erase `
  --chip W25N01GV `
  --offset 0x00000000 `
  --length 16MiB
```

跳过擦除后的空白检查：

```powershell
qkflash erase `
  --chip W25N01GV `
  --length 16MiB `
  --no-blank-check
```

当前 `erase` 根据芯片 Profile 使用块擦除或扇区擦除操作，尚没有单独的
`chip-erase` 子命令。

## 烧录 Flash

标准烧录流程：

```powershell
qkflash program --chip W25N01GV --input image.bin
```

默认流程为：擦除、空白检查、写入、校验；SPI NAND 默认跳过全 `FF` 页。
`program` 也可以写成别名 `write`。

烧录指定范围：

```powershell
qkflash program `
  --chip W25N01GV `
  --input image.bin `
  --offset 0x00000000 `
  --input-offset 0 `
  --length 8MiB
```

SPI 单线烧录：

```powershell
qkflash program `
  --chip W25N01GV `
  --input image.bin `
  --bus-width 1 `
  --max-frequency 72MHz
```

不擦除，直接写入：

```powershell
qkflash program `
  --chip W25N01GV `
  --input image.bin `
  --no-erase `
  --no-skip-blank-pages
```

不执行空白检查或校验：

```powershell
qkflash program --chip W25N01GV --input image.bin --no-blank-check
qkflash program --chip W25N01GV --input image.bin --no-verify
```

SPI NAND 原始数据烧录（包含 OOB）：

```powershell
qkflash program `
  --chip W25N01GV `
  --input image_raw.bin `
  --raw `
  --bad-block-policy physical
```

## 校验与空白检查

按照镜像长度校验：

```powershell
qkflash verify --chip W25N01GV --input image.bin
```

校验指定范围：

```powershell
qkflash verify `
  --chip W25N01GV `
  --input image.bin `
  --offset 0x00000000 `
  --length 8MiB
```

检查整片是否为空：

```powershell
qkflash blank-check --chip W25N01GV
```

检查指定范围：

```powershell
qkflash blank-check `
  --chip W25N01GV `
  --offset 0x00000000 `
  --length 16MiB
```

## SPI NAND 坏块

扫描坏块：

```powershell
qkflash scan-bad-blocks --chip W25N01GV
```

使用逻辑地址跳过坏块进行烧录或校验：

```powershell
qkflash program `
  --chip W25N01GV `
  --input image.bin `
  --bad-block-policy skip-globally

qkflash verify `
  --chip W25N01GV `
  --input image.bin `
  --bad-block-policy skip-globally
```

坏块策略：

- `stop`：默认策略，范围内发现坏块立即停止
- `skip-globally`：跳过坏块并将镜像映射到后续好块
- `physical`：使用物理地址，不进行坏块重映射，适合原始数据操作

## 诊断与测速

USB 双向测速（默认不校验图案；加 `--verify` 才校验）：

```powershell
qkflash usb-benchmark --direction both --total 64MiB
qkflash usb-benchmark --direction both --total 64MiB --verify
```

只测试 USB IN 或 OUT：

```powershell
qkflash usb-benchmark --direction in --total 64MiB
qkflash usb-benchmark --direction out --total 64MiB
```

重复读取并检查数据稳定性：

```powershell
qkflash diagnose `
  --chip W25N01GV `
  --length 16MiB `
  --reads 5
```

## 固件升级

使用 Factory 镜像升级烧录器。CLI 会自动选择当前未运行的 A/B 槽位，
不需要手动指定 A 或 B：

```powershell
qkflash firmware-update `
  --input .\qkflash_at32_factory.bin
```

升级后查看版本和活动槽位：

```powershell
qkflash probe
```

### ECC and cancellation

NAND internal ECC is enabled by default for all target-configuring commands.
Use `--ecc off` to explicitly disable it, for example:

```powershell
qkflash program --chip W25N01GV --input image.bin --ecc off
```

Press `Ctrl+C` during a long operation to request cancellation. Operations are
bounded into cancellable transfer/erase chunks. With `--json`, failures use a
structured envelope with `status`, `code`, `message`, `cancelled`, and
`details` fields.

不要直接把单独的 `App_A` 或 `App_B` 镜像作为普通升级镜像；正常升级应使用
Factory 镜像。

## 项目配方

验证项目配方：

```powershell
qkflash project-validate --project product.qkflash.json
```

执行项目配方中的全部动作：

```powershell
qkflash project-run --project product.qkflash.json
```

## 通用选项

```powershell
# 输出机器可读 JSON
qkflash --json probe
qkflash --json read-id --chip W25N01GV

# 输出连接和调试过程
qkflash -v read-id --chip W25N01GV

# 查看全部命令
qkflash --help
qkflash <command> --help
```

范围参数支持十进制、十六进制和常用单位，例如：
`0x20000`、`128KiB`、`16MiB`、`1GiB`。
