# QKFlash

QKFlash 是一个独立的 Windows SPI Flash 编程器客户端，仅支持 SPI NOR 与 SPI NAND。桌面外壳使用 Tauri 2，界面使用 Vue 3 + TypeScript，设备协议、WinUSB 传输、芯片数据库和编程流水线由 Rust 实现。

## 完整操作流程

1. **Target**：连接 WinUSB 编程器，选择 SPI NOR/NAND 型号，执行 JEDEC ID、电压和自适应 SPI 检测。
2. **Image & Layout**：添加一个或多个镜像，配置文件偏移、Flash 地址、长度和分区，实时检查越界与重叠。
3. **Operation**：选择 Read、Program、Verify 或 Erase，生成可审查的执行计划，再开始操作。
4. **Result**：查看每一阶段的状态、耗时、速度、坏块和总线证据，并保存 JSON 报告。

Program 流水线按配置执行：预检 → NAND 坏块扫描 → 擦除 → 空白检查 → 流式烧写 → 流式校验 → 安全释放。后端在真正执行前会重新校验芯片、镜像范围、电压、JEDEC ID、分区和坏块策略，不能绕过 UI 直接发送不安全操作。

## 功能

- WinUSB 设备发现、连接、状态读取和安全释放
- SPI NOR / SPI NAND 芯片数据库、JEDEC ID 匹配与型号筛选
- 目标电压选择、实测 VIO 校验、自适应 SPI 宽度与时钟协商
- Read、Program、Verify、Erase、Blank Check、Stop 和 NAND 坏块扫描
- 流式文件读写，避免将大容量 Flash 镜像整体载入内存
- NAND Stop、全局跳坏块和分区内跳坏块策略
- 内存/镜像十六进制查看和逐字节比较
- 项目配方加载、保存和 Rust 后端校验
- 双镜像固件升级入口
- Windows 浅色、深色及跟随系统主题

## 目录

```text
crates/qkflash-core/  Rust 芯片库、协议、WinUSB 传输和编程逻辑
resources/             SPI NOR / SPI NAND 芯片数据库
src/                   Vue 桌面界面
src-tauri/             Tauri 命令层与 Windows 打包配置
FUNCTIONAL_AUDIT.md    控件、流水线与安全检查清单
design-qa.md           视觉和交互验收记录
```

## 开发与构建

```powershell
npm install
npm run tauri dev
```

运行测试并生成 Windows 安装包：

```powershell
cargo test --manifest-path crates\qkflash-core\Cargo.toml
cargo test --manifest-path src-tauri\Cargo.toml
npm run build
npm run tauri build
```

构建产物位于 `src-tauri/target/release`，NSIS 和 MSI 安装包位于 `src-tauri/target/release/bundle`。

## 安全说明

Program、Erase 和固件升级属于破坏性操作。界面会在发送命令前显示目标型号、地址范围和长度并要求确认。首次连接新硬件时，应先执行 Detect 和小范围只读测试，确认 JEDEC ID、VIO、WP#/HOLD# 与 SPI 稳定性后再擦写。
