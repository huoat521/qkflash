# QKFlash

[English](README.md) | **中文**

<p align="center">
  <img src="img/qkflash.png" alt="QKFlash" width="280" />
</p>

<p align="center">
  <img src="img/main_board.png" alt="QKFlash 编程器主板" width="520" />
</p>

QKFlash 是面向 **SPI NOR** 与 **SPI NAND** 的开源 Windows 编程器。

桌面端使用 Tauri 2、Vue 3、Rust 与 WinUSB；AT32F405CCT7 固件负责目标供电控制、QSPI 访问以及 A/B 应用区固件升级。开发过程参考了 [NANDO](https://github.com/bbogush/nand_programmer)（NAND Open programmer）项目。

## 功能

- WinUSB 设备发现、连接、状态读取与安全释放
- SPI NOR / SPI NAND 芯片库、JEDEC ID 匹配与型号筛选
- 1.8 V / 3.3 V 目标供电、实测 VIO 校验、自适应 SPI 线宽与时钟
- 读、烧写、校验、擦除、空白检查、停止与 NAND 坏块扫描
- 大容量镜像流式读写
- NAND 停写 / 跳坏块策略与分区感知烧写
- 十六进制查看 / 逐字节比较、项目配方、双镜像固件升级
- CLI（`qkflash`）与 GUI（`qkflash-studio`）共用同一套 Rust 核心

## 性能指标

下列数据针对 AT32F405CCT7 编程器。Flash 吞吐取决于芯片型号、线宽与协商时钟；USB 数据来自 `usb-benchmark` 的裸传输上限，不是端到端烧写速度。

| 通路 | 上限 | 说明 |
|------|-----:|------|
| QSPI 时钟 | **72 MHz** | 硬件与固件上限（`NP_BOARD_MAX_QSPI_KHZ`）；上位机可请求至此，自适应探测仍可能降频。 |
| USB | **USB 2.0 High Speed**（480 Mbps PHY） | 内置高速 PHY 上的 WinUSB 批量传输。实测管道上限约 **41.6 MiB/s IN** / **39.8 MiB/s OUT**（无校验）。HS 批量理论上限约 50.8 MiB/s。 |
| Flash 写入 | ≈ **13.5 MiB/s** | W25N01GV 上典型持续写入（受 QSPI 与 NAND 页周期限制）。实际读写受 Flash/QSPI 限制，而非 USB。 |

## 仓库结构

```text
common/                 上位机与 MCU 共用协议、Flash profile 头文件
firmware/at32f405/      AT32F405CCT7 固件（CMake + Keil）
hardware/easyeda/       立创 EDA（EasyEDA Pro）原理图 / PCB 源工程（.eprj2）
host/                   桌面 GUI + CLI 上位机
  crates/qkflash-core/  设备协议、WinUSB、芯片库、编程流水线
  crates/qkflash-cli/   命令行客户端
  src/                  Vue 3 界面
  src-tauri/            Tauri 命令层 / Windows 打包
docs/                   AT32、CLI、项目配方文档
```

可编辑硬件源工程：`hardware/easyeda/flash_programmer.eprj2`

## 构建上位机

```powershell
cd host
npm install
npm run tauri dev
```

测试与发布包：

```powershell
cargo test --manifest-path crates\qkflash-core\Cargo.toml
cargo run --manifest-path crates\qkflash-cli\Cargo.toml -- --help
npm run build
npm run tauri build
```

GUI 安装包输出在 `host/src-tauri/target/release/bundle`。

## 构建固件

需要 `cmake`、`mingw32-make` 与 `arm-none-eabi` 工具链。构建脚本会在需要时下载雅特力 AT32F402/F405 BSP。

```powershell
.\firmware\at32f405\build.ps1
```

产物位于 `build/at32f405/`：

- `qkflash_at32_bootloader.bin`
- `qkflash_at32_app_a.bin`
- `qkflash_at32_app_b.bin`
- `qkflash_at32_factory.bin`

日常固件升级只需使用 factory 镜像。客户端会读取当前 A/B 槽位并自动写入另一侧应用：

```powershell
qkflash firmware-update --input .\build\at32f405\qkflash_at32_factory.bin
```

Keil MDK 工程：`firmware/at32f405/keil/`

## 文档

| 文档 | 说明 |
|------|------|
| [docs/CLI.md](docs/CLI.md) | 命令行说明 |
| [docs/PROJECT_RECIPES.md](docs/PROJECT_RECIPES.md) | 项目配方 |
| [docs/AT32F405_IMPLEMENTATION.md](docs/AT32F405_IMPLEMENTATION.md) | 固件实现说明 |
| [docs/AT32F405_USB_THROUGHPUT.md](docs/AT32F405_USB_THROUGHPUT.md) | USB 吞吐说明 |
| [host/README.md](host/README.md) | 桌面端说明 |

## 安全提示

烧写、擦除与固件升级属于破坏性操作。执行前请确认芯片型号、地址范围与长度。新硬件请先做 Detect 与小范围只读测试，确认 JEDEC ID、VIO、WP#/HOLD# 与 SPI 稳定性后再擦写。

## 致谢

QKFlash 的开发参考了 [bbogush](https://github.com/bbogush/nand_programmer) 的 **NANDO**（NAND Open programmer）开源项目（基于 STM32 的 NAND / SPI Flash 编程器，GPLv3）。QKFlash 是独立项目，采用全新上位机、AT32F405 硬件，并聚焦 SPI NOR/NAND 工作流；在此感谢 NANDO 作者与贡献者的先行工作。

## 许可

Copyright (C) 2026 QKFlash authors.

本项目采用 [GNU General Public License v3.0](LICENSE) 许可。

第三方 MCU BSP 与中间件组件保留其各自的许可声明。
