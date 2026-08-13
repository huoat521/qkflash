# Functional Audit

本清单用于确认 QKFlash 中可见的操作控件均连接到真实业务状态或后端命令，不保留占位按钮。

## 主工作流

| 区域 | 操作 | 实际行为 |
|---|---|---|
| Target | Connect / Disconnect | 打开或关闭 WinUSB，断开前按设置释放 Flash |
| Target | Detect | 配置电压与 SPI，读取 JEDEC ID，检查 VIO 和稳定性 |
| Target | Continue | 仅在连接、检测和型号匹配后进入 Image & Layout |
| Image & Layout | Add / Remove image | 选择镜像并流式计算大小和 CRC32；更新布局校验 |
| Image & Layout | Add / Remove partition | 编辑 Flash 分区并检查范围、重叠和镜像归属 |
| Image & Layout | Save project | 生成并由 Rust 校验项目配方后写入磁盘 |
| Operation | Read / Program / Verify / Erase | 生成对应的 Rust 执行计划和阶段列表 |
| Operation | Browse output | 为 Read 选择实际输出文件，未选择时禁止执行 |
| Operation | Advanced | 修改自适应 SPI、频率、总线宽度、稳定读取次数和安全策略，并重建计划 |
| Operation | Start | 二次确认破坏性操作后执行真实流水线 |
| Operation | Stop | 设置共享取消标志；流式阶段在下一个传输块安全停止 |
| Result | Save report | 保存包含阶段、耗时、ID、电压、总线和坏块的 JSON 报告 |
| Result | Retry / New operation | 返回 Operation，保留或重置本次操作上下文 |

## 工具工作区

| 工作区 | 已连接功能 |
|---|---|
| Memory | 从 Flash 读取指定范围；从镜像读取指定范围；逐字节比较并高亮差异 |
| Chip database | 类型/厂商/型号/JEDEC 筛选，刷新数据库，选择可编程型号并回到 Target |
| Firmware | 选择应用镜像，确认后写入非活动槽 |
| Settings | 自动连接、破坏性确认、VIO 容差策略、安全释放和主题持久化 |

## 菜单与命令栏

- File：New/Open/Save/Save As/Open Image/Exit 均有业务处理。
- Device：Connect/Detect/Scan Bad Blocks/Release/Disconnect 均连接后端。
- Programmer：Read/Program/Verify/Erase/Stop 均切换或控制真实流水线。
- Settings/View/Help：分别打开设置、工作区/日志和帮助/关于窗口。
- 命令栏与菜单复用同一组状态和动作，不存在两套相互脱节的逻辑。

## 后端防护

- 执行前再次检查输入/输出文件、容量、地址范围、页对齐、块对齐和可编程能力。
- 预检读取实际 JEDEC ID 和 VIO；配置要求开启时，型号或电压不符会终止。
- NAND 在操作前扫描坏块，并按 Stop、Skip globally 或 Skip within partition 映射数据。
- 擦除范围按物理块边界扩展，扩展结果在计划和报告中可见。
- Program、Read 和 Verify 使用流式分块传输，不分配整片容量的内存。
- 每一阶段都发出进度和状态事件；成功、失败和取消都生成可追踪结果。

## 已知的固件协议边界

当前固件的坏块扫描和整段擦除是单条同步命令，因此 Stop 会在该命令返回后生效；Read、Program、Verify 和固件升级可在主机分块边界停止。若需要擦除/扫描过程中的即时停止，需要下一版设备协议加入可中断的分块扫描与分块擦除命令。
