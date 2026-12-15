# NetPilot · Windows 网络管理控制台

<p>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.81%2B-000000?logo=rust&logoColor=white">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?logo=windows&logoColor=white">
  <img alt="Material Design 3" src="https://img.shields.io/badge/UI-Material%20Design%203-0B57D0">
  <img alt="License" src="https://img.shields.io/badge/License-MIT-green">
</p>

NetPilot 是一款用 **Rust** 编写的原生 Windows 网络管理工具，界面严格遵循 **Material Design 3（MD3）** 设计规范。它把 Windows 的 IP Helper / Winsock API 封装为可读的领域模型，在一个 6.8 MB 左右的单文件可执行程序中提供：

- **总览**：实时上下行速率、流量曲线、活动连接 / 开放端口 / 接口在线数 / 默认网关、接口与活跃连接速览；
- **连接与端口**：TCP / UDP（IPv4 + IPv6）活动连接与监听端口、状态筛选、关键字搜索、PID → 进程名解析、自动刷新；
- **流量监控**：逐接口实时采样，双面积速率曲线、峰值 / 均值、链路速率、累计流量与可点击的接口明细；
- **网络接口**：适配器 IP / IPv6 / 网关 / DNS / MAC / MTU / 链路速率，管理员权限检测、UAC 提权重启、二次确认后启用或禁用接口；
- **IPv4 配置**：独立的 IPv4 静态配置管理页 —— 读取当前 IP / 掩码 / 网关 / DNS 与获取方式（DHCP / 静态），填写草稿并逐字段校验，创建 / 修改 / 删除本机配置档案（`ipv4_profiles.toml`），经确认后应用静态配置或恢复 DHCP（`netsh ... store=persistent`，由 Windows 持久化）；
- **DNS 与路由**：A / AAAA / CNAME / MX / NS / TXT 六类记录解析、自定义 DNS 服务器、刷新 Windows DNS 缓存、IPv4 / IPv6 路由表的筛选、搜索与默认路由高亮；
- **连通性诊断**：原生 ICMP Ping（统计、柱状图、逐条明细）与 Traceroute（逐跳地址、三次探测 RTT、最佳延迟对比条），支持运行中随时停止；
- **设置**：浅色 / 深色主题、采样间隔、图表窗口、自动刷新策略、诊断默认值、自定义 DNS、本地配置 / 日志目录、权限状态与恢复默认设置。

> 界面预览（全部截图均由本项目 release 版本实际运行后截取，见 [`docs/screenshots`](docs/screenshots)）：

| 总览（浅色） | 总览（深色） |
| --- | --- |
| ![总览浅色](docs/screenshots/dashboard-light.png) | ![总览深色](docs/screenshots/dashboard-dark.png) |
| **连接与端口** | **流量监控** |
| ![连接](docs/screenshots/connections.png) | ![流量](docs/screenshots/traffic.png) |
| **网络接口** | **IPv4 配置（新建 + 已保存档案）** |
| ![接口](docs/screenshots/interfaces.png) | ![IPv4 配置](docs/screenshots/ipv4-config.png) |
| **IPv4 载入档案（修改场景）** | **IPv4 非法输入逐字段提示** |
| ![IPv4 载入档案](docs/screenshots/ipv4-loaded.png) | ![IPv4 校验错误](docs/screenshots/ipv4-invalid.png) |
| **IPv4 应用确认对话框** | **DNS 与路由** |
| ![IPv4 应用确认](docs/screenshots/ipv4-apply.png) | ![DNS 与路由](docs/screenshots/dns-routes.png) |
| **Ping 延迟测试** | **Traceroute 路由追踪** |
| ![Ping](docs/screenshots/ping.png) | ![Traceroute](docs/screenshots/traceroute.png) |
| **设置** | **接口操作确认对话框** |
| ![设置](docs/screenshots/settings.png) | ![禁用接口确认](docs/screenshots/confirm-disable.png) |

---

## 1. 快速开始

### 环境要求

- Windows 10 / 11（x64）
- Rust 1.81 或更新版本（MSVC 工具链：`stable-x86_64-pc-windows-msvc`）
- Visual Studio Build Tools（“使用 C++ 的桌面开发”）提供的链接器
- 不需要 Node.js、WebView2、.NET 运行时或任何额外 DLL

### 编译与运行

```powershell
# 调试运行
cargo run

# 发布构建（LTO + strip，产物约 6.8 MB）
cargo build --release
.\target\release\netpilot.exe

# 运行测试
cargo test
```

首次构建会从 crates.io 拉取依赖并编译 eframe / windows / hickory-resolver 等，耗时约 1–3 分钟；之后为增量编译。

### 命令行直达（全部可选）

除了直接双击运行，`netpilot.exe` 支持以下参数，便于固定到任务栏快捷方式或脚本调用：

| 参数 | 说明 |
| --- | --- |
| `--page <name>` | 启动后直接打开页面：`dashboard`、`connections`、`traffic`、`interfaces`、`ipv4`（别名 `ip` / `ipconfig`）、`dns`、`diagnostics`、`settings` |
| `--theme <light\|dark>` | 本次启动临时指定主题（不改写已保存的偏好） |
| `--ping <host>` | 打开诊断页并立即开始 Ping（会写入 `last_ping_host` 等配置） |
| `--trace <host>` | 打开诊断页并立即开始 Traceroute |
| `--lookup <domain>` | 打开 DNS 与路由页并立即解析域名 |
| `--help` | 在日志中打印用法说明 |

示例：

```powershell
.\target\release\netpilot.exe --page dns --lookup www.example.com --theme dark
.\target\release\netpilot.exe --page diagnostics --ping 1.1.1.1
.\target\release\netpilot.exe --page ipv4
```

> 以管理员身份运行时才能启用 / 禁用接口或应用 / 还原 IPv4 静态配置。普通权限启动后，顶部栏会显示“标准权限 · 提权”，点击后通过 UAC 重新启动；设置页、接口页与 IPv4 配置页也提供同样的入口。标准权限下仍可完整使用读取、编辑、校验以及配置档案的创建 / 修改 / 删除功能。程序本身使用 `asInvoker`，不会每次启动都弹 UAC。

---

## 2. 整体架构设计

### 2.1 分层与依赖方向

```text
┌──────────────────────────────────────────────────────────────────────┐
│                            表现层 ui/                                │
│  pages/*（7 个页面）   shell（导航栏/顶栏/Toast/确认框）               │
│  components（MD3 组件）  charts（自绘面积图/柱状图）  theme / icons    │
└───────────────────────────────┬──────────────────────────────────────┘
                                │ 读取模型、调用 App 方法
┌───────────────────────────────▼──────────────────────────────────────┐
│                       应用状态机 app.rs                              │
│  NetPilotApp：页面状态、自动刷新调度、异步事件轮询、延迟保存、          │
│  CLI 解析、权限/确认流程、Toast 队列                                  │
└───────┬───────────────────────┬───────────────────────┬──────────────┘
        │                       │                       │
┌───────▼────────┐     ┌────────▼─────────┐     ┌───────▼──────────────┐
│  服务层 services│     │  基础设施         │     │  领域层 domain       │
│  monitor        │     │  config / logging │     │  models / format     │
│  diagnostics    │     │  error            │     │  （纯数据 + 纯函数）   │
│  dns_lookup     │     └──────────────────┘     └──────────────────────┘
└───────┬────────┘
        │ 只调用平台层
┌───────▼──────────────────────────────────────────────────────────────┐
│                          平台层 platform/                            │
│  connections  interfaces  traffic  routes  diagnostics  dns  system  │
│  admin  util —— 封装 Windows API / 系统命令，输出领域模型              │
└──────────────────────────────────────────────────────────────────────┘
```

依赖只能自上而下：`ui → app → services → platform`，`domain` 被各层共享且不依赖任何其他层；`platform` 不感知 GUI，`services` 不感知具体页面，`ui` 不直接调用任何 Windows API。这样替换界面（例如未来做 CLI/TUI）只需要重写 `ui` 与 `app` 的展示部分。

### 2.2 项目目录与模块职责

```text
netpilot/
├── Cargo.toml / Cargo.lock
├── README.md
├── LICENSE
├── assets/
│   └── fonts/
│       ├── MaterialSymbolsRounded.ttf        # 子集化后的图标字体：77 个图标，205 KB
│       └── MaterialSymbolsRounded.codepoints # 图标名称 → 码点对照（设计参考）
├── docs/
│   └── screenshots/                          # 实机截图
├── src/
│   ├── main.rs                 # 二进制入口（windows 子系统，不弹控制台）
│   ├── lib.rs                  # 模块导出、run()：日志/配置/窗口选项/图标/eframe 启动
│   ├── error.rs                # AppError（thiserror）+ win_error + Result 别名
│   ├── config.rs               # AppConfig、ThemeMode、AppPaths；TOML 读写、范围约束、单测
│   ├── logging.rs              # tracing 初始化：按天滚动文件日志、14 份保留、EnvFilter
│   ├── profile_store.rs        # IPv4 配置档案持久化：加载校验、损坏备份、写盘失败回滚、单测
│   ├── app.rs                  # 应用状态机（核心编排，见 2.3）
│   ├── domain/
│   │   ├── models.rs           # 领域模型：连接/接口/路由/流量/诊断/DNS 报告，状态枚举映射
│   │   ├── ipv4.rs             # IPv4 配置模型、掩码/地址解析、字段级校验规则、档案读写校验、单测
│   │   └── format.rs           # 速率/字节/链路速率/耗时格式化；主机名与 URL 规范化、校验
│   ├── platform/
│   │   ├── admin.rs            # OpenProcessToken + TokenElevation；ShellExecuteW("runas")
│   │   ├── connections.rs      # GetExtendedTcpTable / GetExtendedUdpTable（v4/v6）+ 进程名映射
│   │   ├── interfaces.rs       # GetAdaptersAddresses：地址、网关、DNS、MAC、MTU、状态合并
│   │   ├── ipv4.rs             # IPv4 读取（GetAdaptersInfo + GetAdaptersAddresses）与 netsh 应用/还原
│   │   ├── traffic.rs          # GetIfTable2：原始计数器、过滤 NDIS Filter、硬件标志、映射辅助
│   │   ├── routes.rs           # GetIpForwardTable2（AF_UNSPEC）+ 接口索引 → 友好名称
│   │   ├── diagnostics.rs      # IcmpCreateFile / IcmpSendEcho；TTL 分类；IPv4 解析；RAII 句柄
│   │   ├── dns.rs              # ipconfig /flushdns（隐藏窗口执行、GBK 解码）
│   │   ├── system.rs           # netsh 启用/禁用接口、隐藏窗口命令、资源管理器打开目录
│   │   └── util.rs             # 宽字符转换、控制台输出解码、SOCKADDR / SOCKADDR_INET → IP
│   ├── services/
│   │   ├── monitor.rs          # TrafficStore + 后台采样线程 + 原子热参数 + 优雅停止
│   │   ├── diagnostics.rs      # spawn_ping / spawn_trace 线程、DiagEvent、协作式取消
│   │   ├── ipv4_apply.rs       # IPv4 写操作工作线程（应用静态配置 / 恢复 DHCP）与完成事件
│   │   └── dns_lookup.rs       # Hickory 解析器封装：六类记录、自定义 DNS、独立 Tokio 运行时
│   └── ui/
│       ├── theme.rs            # MD3 明/暗色 Token、字体安装（系统字体 + 内置图标）、全局样式、应用图标
│       ├── icons.rs            # 77 个 Material Symbols 常量
│       ├── components.rs       # 卡片、按钮、胶囊、Chip、分段按钮、开关、输入框、步进器、表格辅助等
│       ├── charts.rs           # 流量双面积图、Ping 延迟柱状图、进度条、坐标轴取整算法
│       ├── shell.rs            # 导航栏、顶部应用栏、Snackbar、确认对话框（含遮罩）
│       └── pages/
│           ├── dashboard.rs    # 总览
│           ├── connections.rs  # 连接与端口
│           ├── traffic.rs      # 流量监控
│           ├── interfaces.rs   # 网络接口
│           ├── ipv4_config.rs  # IPv4 配置：当前配置 / 草稿表单 / 档案列表 / 启用禁用提示
│           ├── dns_routes.rs   # DNS 与路由
│           ├── diagnostics.rs  # Ping / Traceroute
│           └── settings.rs     # 设置
└── tests/
    └── platform_smoke.rs       # 直接调用 Windows API 的集成冒烟测试
```

### 2.3 运行时模型与线程

| 线程 | 职责 | 与 UI 的通信 |
| --- | --- | --- |
| UI 线程（winit/eframe） | 事件循环、布局与绘制、短耗时同步采集（连接 / 接口 / 路由，按 2–60 s 调度）、处理通道事件 | 直接读写 `NetPilotApp` |
| `netpilot-traffic` | 按间隔调用 `GetIfTable2`，与上次计数求差得到速率，维护聚合与逐接口滚动历史 | `Arc<Mutex<TrafficStore>>`，每次更新后 `ctx.request_repaint()` |
| `netpilot-ping` / `netpilot-traceroute` | 一次诊断任务一个线程，逐条发送 `DiagEvent` | `mpsc::channel` + 事件后主动请求重绘 |
| `netpilot-dns` | 一次查询一个线程，内部创建 current-thread Tokio 运行时并查询 6 种记录 | `mpsc::channel`，完成后请求重绘 |
| `netpilot-ipv4-apply` / `netpilot-ipv4-reset` | 执行 `netsh` 写入静态 IPv4 配置或恢复 DHCP；每个任务一个线程 | `mpsc::channel` 回传 `Ipv4JobDone`，完成后请求重绘；UI 期间显示进度并禁用相关按钮 |

设计要点：

- **采样线程不阻塞 UI**：流量线程通过原子变量 `AtomicU64`（采样间隔）与 `AtomicUsize`（图表窗口）热更新；分片休眠（≤ 25 ms）保证“停止/调参”即时生效；`Drop` 时置停止位并 `join`。
- **协作式取消**：每次 Ping / Traceroute 任务持有独立 `Arc<AtomicBool>`。点击“停止测试”只置位，工作线程在每次探测前与间隔休眠中检查，随后仍会发送 `Done` 事件与已收集的统计，UI 总能回到可用状态。
- **通道轮询**：`poll_background()` 每帧开头非阻塞地排空 DNS / 诊断通道；线程在发送事件后已调用 `ctx.request_repaint()`，因此即使 UI 处于空闲也能立刻响应。
- **面板锁容错**：`TrafficStore` 的互斥锁即使发生中毒（poison）也通过 `into_inner()` 恢复使用；诊断线程若未发送结束事件即退出（例如 panic），`poll_diagnostics()` 会检测到通道断开并复位状态、弹出错误 Toast，避免按钮永久卡在“运行中”。
- **IPv4 写任务**：`netsh` 调用耗时约数百毫秒到数秒，放入独立工作线程执行；无论成功或部分失败，完成事件都会触发 `refresh_interfaces → refresh_ipv4 → refresh_routes`，保证界面回到真实状态；`netsh` 带 `store=persistent`，写入 Windows 注册表。

### 2.4 功能模块的数据来源与关键实现

#### 连接与端口（`platform/connections.rs`）

- `GetExtendedTcpTable(TCP_TABLE_OWNER_PID_ALL)` 与 `GetExtendedUdpTable(UDP_TABLE_OWNER_PID)` 分别对 `AF_INET`、`AF_INET6` 调用，采用“先取所需大小、遇 `ERROR_INSUFFICIENT_BUFFER` 扩容重试”的两次调用模式；缓冲区用 `Vec<u64>` 保证 8 字节对齐。
- TCP 状态码严格按 `MIB_TCP_STATE` 枚举映射（1=CLOSED、2=LISTEN、5=ESTABLISHED、11=TIME_WAIT …）；UDP 统一为“无连接”。
- 端口字段低 16 位为网络字节序，统一 `u16::from_be`；IPv4 地址用 `to_ne_bytes()` 还原点分字节，IPv6 拼接 `scope_id`（如 `fe80::…%17`）。
- 同一快照内对 PID 去重后调用 `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW`，取可执行文件名；PID 0/4 与无权限访问的进程分别显示 `System Idle Process`、`System`、`系统进程` 等可读占位符。
- 结果按“已建立 → 监听 → 半连接 → UDP → 其他”排序，界面再做状态筛选与全文匹配（进程、地址、端口、PID、协议、状态）。

#### 网络接口与启用/禁用（`platform/interfaces.rs`、`platform/system.rs`、`platform/admin.rs`）

- `GetAdaptersAddresses(AF_UNSPEC, INCLUDE_PREFIX | INCLUDE_GATEWAYS | SKIP_ANYCAST | SKIP_MULTICAST)` 遍历单播地址、网关、DNS 服务器链表；`SOCKADDR_IN` / `SOCKADDR_IN6` 统一转换为 IP 文本，前缀长度来自 `OnLinkPrefixLength`。
- 为区分“未连接”和“已禁用”，额外读取 `GetIfTable2` 的 `AdminStatus`，合并为 `Up / Disconnected / Disabled` 三态。
- 权限检测：`OpenProcessToken` + `GetTokenInformation(TokenElevation)`；提权：`ShellExecuteW("runas", current_exe)`。
- 启用 / 禁用：`netsh interface set interface <名称> admin=enable|disable`，参数以数组形式传给 `Command`（不经过 shell，接口名含中文、空格均安全）；标准输出 / 错误使用 `encoding_rs` 按 UTF-8 → GBK 回退解码。
- **二次确认**：点击卡片按钮后先弹出 MD3 确认对话框，说明影响范围并提示远程桌面断开风险；确认后才调用。非管理员时按钮保持可见但禁用（锁定图标 + 悬停提示），并在页面顶部与顶栏给出提权入口。

#### 实时流量（`platform/traffic.rs`、`services/monitor.rs`）

- 仅读取 `GetIfTable2` 的 64 位计数器 `InOctets` / `OutOctets`，速率 = 字节差 × 8 / 实际时间差（`Instant` 秒数，下限 0.05 s 防止除零）。
- **过滤伪接口**：`InterfaceAndOperStatusFlags` 的 `FilterInterface`（0x02，NDIS 轻量级过滤驱动，如 WFP / QoS Scheduler）一律排除；非物理硬件且累计流量为 0 的空闲虚拟接口同样不进入列表。
- **避免重复计数**：Windows 上 VPN / 代理的隧道适配器（如 FlClash、WireGuard）会再次统计已经过物理网卡的外层流量。因此当存在已启用的物理网卡（`HardwareInterface` 0x01）时，“全部接口”聚合序列只累加物理网卡，否则退化为全部已启用接口；界面明确标注“物理网卡聚合 / 全部接口聚合”。逐接口序列仍完整保留每个隧道和虚拟适配器，可单独选择查看。
- 图表容量与采样间隔均可热更新；`TrafficStore::apply` 对聚合与每个接口分别维护固定长度 `VecDeque<RatePoint>`，首帧先建立基线（速率为 0），后续样本才产生真实差值。

#### 路由表（`platform/routes.rs`）

- `GetIpForwardTable2(AF_UNSPEC)` 同时取得 IPv4 / IPv6 路由；`DestinationPrefix` 转为 CIDR，下一跳为 `0.0.0.0` 或 `::` 时识别为“在链路上”。
- 路由行只有 `InterfaceIndex`，通过 `GetIfTable2` 的 `Alias` 映射为友好名称（如 WLAN、VMware Network Adapter VMnet8）；映射缺失时回退为“接口 N”。
- 排序规则：IPv4 在 IPv6 前 → 前缀长度升序（默认路由最前）→ 跃点数升序 → 目标地址字典序。界面中默认路由以主色加粗高亮。

#### 域名解析与 DNS 缓存（`services/dns_lookup.rs`、`platform/dns.rs`）

- 使用纯 Rust 的 `hickory-resolver`，一次查询依次解析 `A / AAAA / CNAME / MX / NS / TXT`；`NoRecordsFound` 视为正常缺省（很多域名没有 MX/TXT），只有真实错误才汇总展示；记录按类型顺序与字典序排序并去重。
- 自定义 DNS 服务器（设置页填写 IPv4/IPv6）会构造独立的 `ResolverConfig` 指向 `<ip>:53`；留空时使用系统配置。每次查询在独立线程中新建 current-thread Tokio 运行时与解析器，结果不会受进程内缓存影响。
- 输入支持直接粘贴 URL：`normalize_host` 会去掉协议、路径、查询串、认证信息、端口与末尾的点，再校验字符合法性。
- `DnsFlushResolverCache` 未在 `windows` crate 中导出，因此刷新缓存通过隐藏窗口调用系统 `ipconfig /flushdns` 实现，保证与 Windows DNS Client 服务行为一致。

#### 连通性诊断（`platform/diagnostics.rs`、`services/diagnostics.rs`）

- **Ping**：`IcmpCreateFile` + `IcmpSendEcho` 发送 32 字节负载的 ICMP Echo；`IP_OPTION_INFORMATION` 携带 TTL，回复缓冲区按 8 字节对齐，使用 `ptr::read_unaligned` 读取 `ICMP_ECHO_REPLY`。成功、超时、不可达、其他错误统一归类为 `EchoKind`。
- **Traceroute**：从 TTL=1 递增，每跳最多 3 次探测；`EchoKind::TimeExceeded` 取中间路由器地址，`EchoKind::Reply` 表示到达目标。兼容两种 Windows 行为：返回非零且 `Status = IP_TTL_EXPIRED_TRANSIT`，或返回 0 且 `GetLastError = 11011` 同时缓冲区已写入响应（若缓冲区没有有效源地址则按超时处理，避免误报）。
- 句柄由 `IcmpHandle` 的 `Drop` 保证关闭；Ping 每次探测间隔约 250 ms，Traceroute 每跳三次探测间隔 60 ms，均可被取消信号中断。
- 域名解析只接受 IPv4（ICMP Echo 的地址参数是 32 位）；纯 IPv6 目标会得到明确错误提示，而不是无声失败。

### 2.5 错误处理策略

| 场景 | 处理方式 |
| --- | --- |
| Win32 API 返回错误码 | 平台层统一 `win_error(api, code)`，附带 API 名、错误码与系统错误文本（`std::io::Error::from_raw_os_error`） |
| 外部命令失败 | `AppError::Command` 携带退出码与解码后的 stdout / stderr |
| 权限不足 | 调用前先检测 `is_elevated`，直接返回 `AppError::Permission`；UI 层在点击前就禁用按钮并提示 |
| 同步采集失败（连接 / 接口 / IPv4 配置 / 路由） | 保留上一次成功数据不清空，页面顶部显示错误横幅与“重试”按钮；手动刷新失败额外弹 Toast 并写 `warn!` 日志 |
| 异步任务失败（Ping / Traceroute / DNS） | 发送 `*Failed` 事件或带 `error` 的 `DnsReport`，复位运行状态并在页面内 / Toast 中展示；不会卡死界面 |
| IPv4 表单非法输入 | 领域层一次收集全部字段错误；输入框红色描边 + 下方逐字段原因 + 表单错误计数，保留原始输入不丢失；不触发任何系统 / 磁盘写入 |
| IPv4 应用 / 恢复失败 | 权限、运行中任务、接口已禁用等前置检查失败时直接 Toast；`netsh` 非零退出附带解码后的输出；IP 成功而 DNS 失败时明确提示部分失败，并刷新界面展示真实状态 |
| 配置文件损坏 | 主配置 `config.toml` 记录 `warn!` 并回退 `AppConfig::default()`；IPv4 档案 `ipv4_profiles.toml` 损坏时先备份为 `ipv4_profiles.corrupt-*.toml`，再以空列表继续，非法 / 重复条目逐条跳过并显示告警 |
| 保存失败 | 主配置保存失败弹 Toast 并在下一次修改 / 退出时重试；档案写盘失败自动回滚内存改动并弹错误 Toast |
| 锁中毒 / 工作线程异常退出 | `into_inner()` 恢复访问；诊断 / DNS / IPv4 写任务通道断开时复位 UI 状态并给出错误 Toast |

### 2.6 配置持久化

- **位置**：`%APPDATA%\NetPilot\config.toml`
- **格式**：TOML（可读、可手改）；`#[serde(default)]` 让旧版本或缺失字段自动套用默认值。
- **字段**：

```toml
theme = "light"                 # light | dark
last_page = "dashboard"         # 上次停留页面，启动时恢复
traffic_interval_ms = 1000      # 500 ~ 5000
chart_points = 60               # 20 ~ 360
auto_refresh = true
refresh_interval_secs = 3       # 2 ~ 60
ping_count = 4                  # 1 ~ 50（界面步进范围 1 ~ 20）
ping_timeout_ms = 1000          # 200 ~ 10000（界面步进范围 200 ~ 5000）
trace_max_hops = 30             # 3 ~ 30
dns_server = ""                 # 空 = 系统 DNS；否则为 IP 字面量
last_domain = "www.example.com"
last_ping_host = "1.1.1.1"
last_trace_host = "1.1.1.1"
```

- **保存时机**：任何配置修改都会标记脏状态，650 ms 防抖后写入（经 `toml::to_string_pretty` → `fs::write`）；`on_exit` 与 `Drop` 再做兜底保存。窗口关闭、切换页面、修改设置、开始诊断等都会触发保存。
- **校验与回退**：读取与写入前调用 `sanitize()` 约束数值范围；`dns_server` 必须是合法 IP，非法草稿不会写入磁盘（但不会粗暴清空用户正在编辑的输入框，编辑体验不受影响）。
- **目录发现**：`AppPaths::discover()` 通过 `directories::BaseDirs` 推导 `%APPDATA%\NetPilot` 与 `%LOCALAPPDATA%\NetPilot\logs`。
- **IPv4 配置档案（独立文件）**：`%APPDATA%\NetPilot\ipv4_profiles.toml` 保存多套静态 IPv4 配置模板，与 `config.toml` 分离，便于单独备份 / 迁移；详见 2.9。
- **系统 IPv4 配置**：由 Windows 自身持久化 —— `netsh ... store=persistent` 写入 TCP/IP 配置，重启后依然生效。

### 2.7 日志记录

- **位置**：`%LOCALAPPDATA%\NetPilot\logs\netpilot.YYYY-MM-DD.log`
- **滚动**：`tracing-appender` 按天滚动，最多保留 14 份；`WorkerGuard` 由 `NetPilotApp` 持有到退出，确保退出前的缓冲日志落盘。
- **默认级别**：`info,netpilot=info`，依赖库只保留 `warn`。记录内容包括：启动（版本、配置与日志路径）、权限检测结果、流量线程启停、Ping / Traceroute / DNS 的开始与结果、刷新失败、接口修改、配置保存与正常退出；IPv4 配置相关还会记录档案加载 / 跳过非法条目的告警、草稿校验失败字段、档案创建 / 更新 / 删除、用户确认后的应用 / 恢复任务及 `netsh` 结果（不记录任何敏感信息）。
- **排查**：设置环境变量 `RUST_LOG=netpilot=debug` 可打开连接 / 接口 / 路由每次快照的调试日志（包含条数统计），无需重新编译。

### 2.8 Material Design 3 界面实现

- **色彩令牌（Color Roles）**：`ui/theme.rs` 中定义了完整的明 / 暗两套语义色：`primary`、`on_primary`、`primary_container`、`on_primary_container`、`secondary*`、`tertiary*`、`error*`、`success*`（扩展）、`warning*`（扩展）、`surface` 及五级 `surface_container_*`、`on_surface`、`on_surface_variant`、`outline`、`outline_variant`、`inverse_surface` 等。组件只引用语义 Token，切换主题时整棵界面自动换肤。
- **字体**：拉丁字符使用 Segoe UI / Segoe UI Bold，中文从系统字体目录按 `msyh.ttc → simhei.ttf → simsun.ttc` 顺序加载（不把十几 MB 的中文字体打进二进制）。图标字体取自 Material Symbols Rounded 可变字体，**裁剪为只含实际使用的 77 个图标**（15 MB → 205 KB），既减小体积又加快启动；所有图标以私有使用区码点直接绘制，不依赖连字（ligature）特性。
- **像素级自绘组件**：为了还原 MD3 的圆角、色调与状态层，按钮、胶囊、筛选 Chip、分段按钮、Switch、输入框、步进器、表格单元格、进度条与全部图表均由 `egui::Painter` 手绘：
  - 按钮：Filled / Tonal / Outlined / Text / Danger / DangerTonal / Surface，胶囊圆角 20，悬停 / 按下分别叠加 8% / 12% 状态层；禁用态比规范略提高对比度，保证“需要管理员权限”的锁定按钮仍然可辨；
  - 输入框：填充式容器 + 左侧图标 + 聚焦主色描边，强制从左到右布局，放在右对齐工具栏中也不会反转；提供 `text_field_ex(..., error)` 错误态（错误色描边 + 下方红色图标与说明，自动换行），供 IPv4 表单逐字段提示非法输入；
  - 筛选 Chip：选中显示对勾并切换 `secondary_container`，右侧可带计数；
  - 导航栏（Navigation Rail）：96 px 宽，52 px 品牌标识，选中项由 `primary_container` 胶囊指示；顶部应用栏承载页面标题、副标题、刷新策略、权限胶囊与主题切换；
  - 反馈：反色 Snackbar（5 秒后淡出）、错误 / 提示 / 警告消息横幅、统一二次确认对话框（`ConfirmAction` 驱动：接口启停、应用静态 IPv4、恢复 DHCP、删除档案共用同一套 `scrim` 遮罩 + 28 px 圆角卡片 + 阴影 + 键值明细 + 警示块）。
- **布局**：中等宽度下自动切换为双栏或堆叠（总览卡片 4→2 列、接口卡片 2→1 列、设置 2→1 列、诊断图表 / 明细 2→1 列）；最小窗口 1180×760，默认 1440×920，1440×920 下主要页面无需滚动即可完整展示。
- **自绘图表**：`charts.rs` 使用 `PathShape` 填充 + 折线绘制下载 / 上传双面积图，曲线从右侧“现在”向左生长；Y 轴按 1 / 1.5 / 2 / 2.5 / 3 / 4 / 5 / 6 / 8 / 10 × 10ⁿ 取整并留 12% 余量；Ping 延迟使用圆角柱状图并在超时时于基线标记红点；所有颜色来自当前调色板，深色模式下自动换用高亮色。
- **应用图标**：不依赖外部 `.ico`，启动时以 2× 超采样程序化生成 64×64 品牌蓝网络节点图标，并设置为窗口图标。


### 2.9 IPv4 配置管理：支持项、操作方式、校验与持久化

该功能由独立页面 **IPv4 配置** 承载（导航栏“IPv4”，或从“网络接口”页工具栏的“IPv4 配置”按钮进入）。代码按职责拆分为四层，便于后续独立演进或扩展 IPv6：

| 层 | 文件 | 职责 |
| --- | --- | --- |
| 领域层 | `src/domain/ipv4.rs` | 配置项模型、草稿 / 档案结构、掩码与地址纯函数解析、字段级校验规则（`validate_ipv4_fields`、`validate_profile_name`、`validate_profile`） |
| 平台层 | `src/platform/ipv4.rs` | 读取当前配置（`snapshot`）、写系统配置（`apply_static`、`reset_to_dhcp`）；只输出领域模型 / 统一错误 |
| 持久化层 | `src/profile_store.rs` | 配置档案 TOML 读写、加载时逐条校验与损坏备份、写盘失败回滚、重复 / 非法条目跳过 |
| 服务层 | `src/services/ipv4_apply.rs` | 把耗时的 `netsh` 写操作放到工作线程，经通道回传完成事件，避免阻塞 UI |
| 应用层 | `src/app.rs`（`Ipv4State`、`ConfirmAction`） | 草稿与错误状态、编辑来源追踪、档案 CRUD、权限 / 确认流程、统一刷新调度 |
| 界面层 | `src/ui/pages/ipv4_config.rs` | 接口选择、当前配置卡片、表单与逐字段错误提示、档案列表（载入 / 删除）、确认对话框文案 |

#### 2.9.1 支持的配置项

| 配置项 | 表单字段 | 是否必填 | 规则摘要 |
| --- | --- | --- | --- |
| IP 地址 | `ip` | 必填 | 合法点分十进制 IPv4；拒绝 `0.0.0.0/8`、`127.0.0.0/8`、`169.254.0.0/16`、`224.0.0.0/4`、`240.0.0.0/4`、`255.255.255.255`；结合掩码后不能是网络地址或广播地址 |
| 子网掩码 | `subnet_mask` | 必填 | 连续掩码，前缀 `/1`–`/30`；接受 `255.255.255.0`、`/24`、`24` 三种写法，保存时统一规范化为点分十进制；界面实时显示前缀与可用主机数 |
| 默认网关 | `gateway` | 可选 | 留空表示不配置；填写时必须是合法单播主机地址、与 IP 同子网、不能等于 IP、网络地址或广播地址 |
| DNS 服务器 | `dns_servers` | 可选（0–2 个） | 主 DNS、备用 DNS；各为合法 IPv4 单播地址（允许 `127.0.0.1` 本地解析器），拒绝 `0.0.0.0/8`、`224/4`、`240/4`、`255.255.255.255`；填备用前必须已填主 DNS，主备不能相同；全部留空表示应用时设为自动获取 |
| 档案名称 | `name` | 保存档案时必填 | 去除首尾空白后 1–32 个字符，不含控制字符与 `/ \ : * ? " < > |`；同一文件内唯一 |
| 目标接口 / 建议接口 | `interface` | 应用时必选 | 应用时取页面当前选中的接口；档案中保存该名称作为建议绑定，载入时若接口仍存在则自动选中 |

> 当前条目的获取方式（`DHCP 自动获取` / `静态配置` / `未检测到 IPv4`）通过 `GetAdaptersInfo.DhcpEnabled` 读取；本页负责创建 / 修改静态配置或删除静态配置恢复 DHCP，不改变 IPv6 配置。

#### 2.9.2 读取、创建、修改、删除的操作方式

| 操作 | 页面入口 | 实际行为 | 需要管理员 | 写入位置 / 持久化 |
| --- | --- | --- | --- | --- |
| **读取** 当前配置 | 进入页面自动读取；右上角刷新按钮；随接口自动刷新同步更新 | `GetAdaptersAddresses`（接口名、DNS、状态）+ `GetAdaptersInfo`（IPv4、掩码、网关、`DhcpEnabled`）组合为 `Ipv4InterfaceConfig` | 否 | 只读，不写磁盘 |
| **读取 → 生成草稿** | 左栏“从当前配置生成草稿” | 把当前 IP / 掩码 / 网关 / IPv4 DNS 填入表单，自动生成唯一的“接口名-静态”档案名；`editing_profile` 清空，作为新建起点 | 否 | 仅内存草稿 |
| **读取** 档案 | 页面加载时读取 `ipv4_profiles.toml`；列表“载入” | 把档案字段填入表单并标记 `editing_profile = 档案名`；若记录了建议接口且存在则切换选中 | 否 | 只读 |
| **创建** 配置档案 | 填表 → “保存为档案” | 校验网络参数 + 档案名称 → 查重 → 写入 `ipv4_profiles.toml`（`upsert` 新建） | 否 | `%APPDATA%\NetPilot\ipv4_profiles.toml` |
| **修改** 配置档案 | 列表“载入” → 修改字段 → “保存修改”；改名后按钮变为“另存为新档案” | 同名且来自该档案 → 更新原条目；改名且不重复 → 追加新条目；名称与已有档案冲突 → 字段报错并拒绝 | 否 | 同上（写盘失败回滚内存改动） |
| **删除** 配置档案 | 档案行右侧删除图标 → 确认对话框“确认删除” | 只从 `ipv4_profiles.toml` 删除该模板；若正在编辑该档案则退出编辑态（草稿保留） | 否 | 同上；不影响系统生效配置 |
| **创建 / 修改** 系统配置（应用静态） | 填表 → “应用静态配置” → 确认对话框“确认应用” | 工作线程执行 `netsh interface ipv4 set address <接口> source=static address=<IP> mask=<掩码> [gateway=<网关> gwmetric=1] store=persistent`，再写 DNS：`set dnsservers ... source=static address=<主DNS> register=primary`，有备用时 `add dnsservers ... address=<备用> index=2`；DNS 留空则 `set dnsservers ... source=dhcp` | 是 | Windows TCP/IP 配置（`store=persistent`，重启后保留） |
| **删除** 系统静态配置（恢复 DHCP） | 左栏“恢复 DHCP” → 确认对话框“确认恢复” | `netsh interface ipv4 set address <接口> source=dhcp store=persistent` + `set dnsservers <接口> source=dhcp store=persistent` | 是 | 同上；仅当读取到接口当前为“静态配置”时按钮可用 |

表单底部的 **“校验配置”** 是可单独触发的纯校验动作：只校验网络参数并规范化输入，不写系统、不写档案，成功时以 Toast 展示摘要，失败时在对应字段下方展示错误。

#### 2.9.3 参数校验与非法输入处理（三层防线）

1. **界面层（即时、逐字段）**：`text_field_ex` 在错误字段上绘制错误色描边，并在下方换行展示红色警告图标 + 具体原因；表单顶部/底部显示错误总数；输入框保留用户原始字符串（不静默改写、不丢弃），仅在全部通过后规范化为标准点分十进制；前缀合法时实时显示“前缀 /21 · 可用主机地址 2046 个”；网络参数全部合法时显示“参数校验通过，可应用：…”预览条。
2. **领域层（一次收集全部错误）**：`validate_ipv4_fields` 分别校验 IP、掩码、网关、主 / 备 DNS，一次返回所有 `FieldError`，避免“修一个冒一个”；`validate_profile` 在档案加载与保存时复用同一套规则并补查档案名称。校验与错误文案有 12 个单元测试覆盖：
   - IP 网络地址 / 广播地址（如 `192.168.1.0/24`、`192.168.1.255/24`，`/30` 的 `.3`）、非法格式（`999.1.1.1`、`192.168.1`、前导零）、特殊地址（`0.0.0.0`、`127.0.0.1`、`224.0.0.1`、`240.0.0.1`、`169.254.x.x`）；
   - 掩码非连续（`255.0.255.0`）、`/0`、`/31`、`/32`、空值；
   - 网关不在同子网、等于 IP、为网络地址 / 广播地址、格式非法；
   - 只有备用 DNS 没有主 DNS、主备相同、非法 DNS、`0.0.0.0` / 组播 / 广播作为 DNS；允许 `127.0.0.1`；
   - 档案名称空白、超长（>32 字符）、含 `/` 或换行；档案 DNS 超过 2 个。
3. **存储 / 平台层（兜底与失败恢复）**：
   - `ProfileStore::upsert` 在写盘前再次调用 `validate_profile` 并规范化，任何调用方都无法写入非法档案；写盘失败自动回滚内存列表；
   - 加载档案时遇到损坏 TOML：先备份为 `ipv4_profiles.corrupt-<时间戳>.toml`，再以空列表启动；非法或重名条目被跳过并在页面顶部以告警框列出原因（不阻塞应用启动）；
   - 应用配置 / 恢复 DHCP 前校验管理员权限与接口状态：非管理员时按钮禁用（锁图标 + 悬停说明），`App` 方法内再次校验权限与运行中任务，`platform/ipv4.rs` 再校验一次；目标接口已禁用时禁止应用；
   - `netsh` 非零退出：解码 GBK / UTF-8 输出并拼入错误；若 IP 步骤成功而 DNS 步骤失败，返回“IP 地址 / 默认网关已生效，但 DNS 配置失败：…”的明确部分失败信息，并立即刷新页面展示真实状态；
   - 写任务期间按钮禁用并显示进度横幅 / 行内 Spinner，工作线程异常退出时复位任务状态并提示重试。

#### 2.9.4 配置档案文件格式示例

```toml
version = 1

[[profiles]]
name = "办公室静态"
interface = "WLAN"          # 建议绑定接口；为空或接口不存在时仍可载入并手动选择接口
ip = "192.168.8.50"
subnet_mask = "255.255.248.0"
gateway = "192.168.8.1"
dns_servers = ["223.5.5.5", "119.29.29.29"]
```

- `version` 用于未来格式迁移（当前为 1；更高版本仅告警并尽力读取）。
- 档案是“模板”，与系统当前配置解耦：保存 / 修改 / 删除档案不会改动网络；应用 / 恢复 DHCP 才会改动系统，且不会自动改写档案。
- 应用静态配置后，草稿自动规范化为标准点分十进制，`editing_profile` 保持不变（可继续“保存修改”把同一套参数写入档案）。

#### 2.9.5 后续扩展建议

- **新增配置项**（如 WINS、IPv4 跃点数、DNS 后缀）：在 `Ipv4Draft` / `Ipv4Profile` / `ValidatedIpv4Config` 增加字段（`#[serde(default)]` 保持旧档案兼容），在 `validate_ipv4_fields` 加校验，在 `platform/ipv4.rs` 的 `netsh` 命令拼装处增加参数，最后在 `ipv4_config.rs` 加输入框即可，其余流程（校验展示、档案 CRUD、确认框、刷新）无需改动。
- **IPv6 静态配置**：复制 `domain/ipv4.rs` 的“草稿 + 校验 + 档案”模式为 `ipv6.rs`，在 `profile_store` 中升级 `version` 增加 `ipv6_profiles`，平台层新增 `platform/ipv6.rs`（`netsh interface ipv6`），确认对话框复用 `ConfirmAction` 增加分支。
- **导入 / 导出档案**：`ProfileStore::save` 已是独立 TOML 文件，可直接扩展文件选择对话框导入合并（注意按 `validate_profile` 逐条校验并处理重名）。

---

## 3. 依赖项选型理由

| 依赖 | 版本 | 选型理由 |
| --- | --- | --- |
| `eframe` / `egui` | 0.31.1 | 纯 Rust 即时模式 GUI，`glow`（OpenGL）后端在 Windows 上零额外运行库、单进程即可渲染；关闭默认特性后不引入 Wayland/X11/wgpu/accesskit，显著缩短编译时间与体积。自绘能力成熟，适合精确实现 MD3 设计令牌与图表。`egui` 作为直接依赖是为了在多个模块中引用其类型，Cargo 会与 `eframe` 统一为同一版本。 |
| `windows` | 0.58.0 | 微软官方 Rust 绑定，按需启用 8 个 Win32 feature（Foundation、IpHelper、Ndis、WinSock、Threading、Shell、WindowsAndMessaging、Security 等），类型安全地访问 IP Helper / Winsock / Shell / 令牌 API；直接调用系统 API 比解析本地化的 `netstat` / `tracert` 文本更可靠、更快速。 |
| `serde` + `toml` | 1.0 / 0.8 | TOML 对人类友好，适合作为用户可手改的配置文件；`serde` 派生减少样板代码，`#[serde(default)]` 支持配置向前/向后兼容。 |
| `thiserror` | 2.0 | 为库式分层提供零成本的枚举错误与 `Display` 文本；业务层用统一的 `AppError`，避免在每个函数里手写字符串错误。 |
| `tracing` + `tracing-subscriber` + `tracing-appender` | 0.1 / 0.3 / 0.2 | 结构化字段日志（`domain=... error=...`）便于检索；`EnvFilter` 支持 `RUST_LOG` 运行时覆盖；`tracing-appender` 提供按天滚动、保留 14 份与异步非阻塞写入。 |
| `chrono` | 0.4 | 轻量获取本地时间用于日志、UI 的“更新于 HH:MM:SS”与配置保存时间；仅启用 `clock` 与 `std` 特性。 |
| `directories` | 6.0 | 跨 Windows 版本可靠地取得 `%APPDATA%` 与 `%LOCALAPPDATA%`，避免硬编码路径或自行解析环境变量。 |
| `hickory-resolver` | 0.24.4 | 纯 Rust DNS 客户端，支持按记录类型查询（A/AAAA/CNAME/MX/NS/TXT）、自定义 nameserver 与系统配置读取；`default-features = false` 只启用 `tokio-runtime` + `system-config`，不引入 DoH/DoT/Rustls 体积。相比调用 `nslookup` 并解析本地化文本，它提供结构化结果与可控超时。 |
| `tokio` | 1.x | 仅作为 Hickory 的异步运行时依赖；每次 DNS 查询创建 current-thread 运行时，不占用 UI 线程，也不追求多线程调度。 |
| `encoding_rs` | 0.8 | 中文版 Windows 的 `ipconfig` / `netsh` 控制台输出是 OEM 代码页（GBK）；先尝试 UTF-8，失败时按 GBK 解码，让错误提示可读。 |
| `windows` 自带 / 系统 API | — | `icmp*`、`GetIfTable2`、`GetExtended*Table`、`GetAdaptersInfo`、`GetAdaptersAddresses`、`GetIpForwardTable2` 全部链接系统 `iphlpapi.dll` / `ws2_32.dll`，不引入额外运行时。 |

---

## 4. 目录之外的工程细节

### 4.1 测试

```powershell
cargo test
# 可选：验证依赖外网的 DNS 查询（需要网络）
cargo test --test platform_smoke dns_lookup -- --ignored --nocapture
```

当前测试结果（本机 Windows 11 x64，Rust 1.99）：

- 单元测试：**32 通过**，0 失败，1 忽略（外网 TTL 实验）
  - 原有：协议状态码映射、Ping 统计汇总、路由默认判定、主机名规范化校验、速率 / 字节 / 链路速率格式化、TCP 状态码、图表坐标轴取整、配置范围约束与 TOML 往返 / 缺失字段 / 非法 TOML 回退、流量历史窗口与聚合、CLI 参数解析（含 `--page ipv4`）、宽字符与 GBK 解码；
  - **IPv4 校验（12 项）**：合法配置规范化、掩码三种写法与非法掩码（非连续 / `/0` / `/31` / `/32`）、IP 非法格式与特殊地址、网络地址 / 广播地址（含 `/30`）、网关可选但必须同子网且不能等于 IP / 网络地址 / 广播地址、DNS 主备规则（仅备用、重复、非法、特殊地址、允许 `127.0.0.1`）、多错误一次返回、档案名称规则、档案规范化与最多 2 个 DNS、草稿回写；
  - **IPv4 档案存储（5 项）**：缺失文件空启动、创建 / 更新 / 删除与重启后持久化往返、损坏 TOML 自动备份并跳过、非法 / 重复档案逐条跳过并产生告警、写盘失败回滚内存状态；
- 集成冒烟测试 `tests/platform_smoke.rs`：**9 通过**，0 失败，2 忽略（外网 DNS）
  - 真实调用 `GetExtendedTcpTable/UdpTable`、`GetAdaptersAddresses`、`GetIpForwardTable2`、`GetIfTable2`、`IcmpSendEcho(127.0.0.1)` 与 `ipconfig /flushdns`，验证数据链路可用；
  - **IPv4 读取**：真实读取 7 个接口的当前 IPv4 配置 —— WLAN 为 DHCP `192.168.8.8/21`、网关 `192.168.8.1`、DNS `223.6.6.6 / 119.29.29.29`；FlClash 被正确识别为静态配置 `198.18.0.1/30`；未连接适配器的 APIPA 地址、各接口掩码与前缀长度均解析正确；
  - **IPv4 写权限**：标准权限会话下调用 `apply_static` / `reset_to_dhcp` 会在执行 `netsh` 之前被 `AppError::Permission` 拦截（不会修改系统配置）；
- 另通过 `--ignored` 手工验证了外网 DNS 解析（系统 DNS 与自定义 `1.1.1.1`）和本机 DNS 缓存刷新输出；IPv4 页面的校验错误、载入档案、确认对话框与应用确认流程均在实机界面中逐一验证（见 `docs/screenshots`）。

### 4.2 安全与边界

- **最小权限**：程序以 `asInvoker` 运行；读取连接、接口、IPv4 配置、路由、流量、Ping / Traceroute、DNS 解析以及 IPv4 配置档案的创建 / 修改 / 删除都不需要管理员权限。只有“启用/禁用接口”“应用静态 IPv4 配置”“恢复 DHCP”会修改系统网络设置，均需管理员权限且必须经过二次确认（非管理员时按钮锁定并在方法内再次校验，不会静默失败）。
- **持久化边界**：不直接写注册表；系统 IPv4 静态配置通过 Windows 自带的 `netsh interface ipv4 ... store=persistent` 写入，由系统负责持久化与回滚语义；本机只写 `%APPDATA%\NetPilot` 下的 `config.toml` 与 `ipv4_profiles.toml`。不驻留服务或驱动。
- **不经过 shell**：`netsh`、`ipconfig`、`explorer` 都通过 `std::process::Command` 参数数组调用并带 `CREATE_NO_WINDOW`，不存在命令拼接注入面；接口名来自系统 API 返回值，且经参数数组传递。
- **数据不出本机**：没有遥测、崩溃上报或云端请求；主动网络流量仅包括用户发起的 DNS 查询、ICMP Echo，以及接口启停 / IPv4 配置所需的系统命令。
- **已知限制**：
  - ICMP Echo 仅支持 IPv4 目标；IPv4 配置管理仅覆盖 IPv4 单播地址、掩码、默认网关与最多 2 个 DNS 服务器，不管理 IPv6、WINS、DNS 后缀、跃点数或路由指标（静态应用时网关跃点固定为 1）；
  - 应用静态配置要求接口未被禁用；对未连接网线的 DHCP 接口写入静态配置后，需要链路恢复并重新读取才能看到最新状态；
  - 某些网络会过滤 ICMP 或对 TTL 超时报文限速，Traceroute 中显示“无响应”的中间跳不必然代表路径中断；
  - 自定义 DNS 固定使用 53 端口（UDP/TCP），不含 DoH/DoT；
  - 本次开发环境为标准用户权限：接口启停、IPv4 应用静态配置、恢复 DHCP 的实际 `netsh` 成功执行路径需要管理员身份在真实环境中验证；普通权限下的锁定按钮、提示、确认对话框、权限拦截分支，以及 IPv4 的读取、草稿生成、逐字段校验、档案 CRUD 均已验证。为避免中断测试环境网络，未在测试机上以管理员身份实际改写接口配置；
  - 仅面向 Windows 10 / 11 x64。

### 4.3 常见问题

**Q：点击“禁用接口”没有反应？**
A：标准权限下按钮被锁定并显示锁图标，悬停会提示需要管理员权限。点击顶部栏“标准权限 · 提权”，在 UAC 弹窗中确认后，新实例具备权限即可操作。

**Q：为什么总览的流量聚合与某个 VPN 接口的速率之和不相等？**
A：这是有意的设计。存在已启用物理网卡时聚合只统计物理网卡，避免 VPN 隧道把同一份流量重复计算；选择具体接口（如 FlClash）即可查看隧道的独立速率。

**Q：自定义 DNS 填错后为什么重启变回系统 DNS？**
A：非法 IP 草稿不会被写入配置；将其改为合法地址（如 `1.1.1.1`）后即会持久化并生效。

**Q：IPv4 配置页的“保存为档案”和“应用静态配置”有什么区别？**
A：“保存为档案”只把当前表单校验后保存为本机模板（`ipv4_profiles.toml`），不修改系统网络，也不需要管理员权限；“应用静态配置”会把校验通过的 IP、掩码、网关与 DNS 写入 Windows（`netsh ... store=persistent`），需要管理员权限并二次确认。档案是模板，生效配置是系统状态，两者互不自动覆盖。

**Q：删除档案或点“恢复 DHCP”会怎样？**
A：删除档案只移除本机保存的模板，不影响当前接口的 IP / DNS；左栏“恢复 DHCP”才会删除接口上的静态 IPv4 地址、默认网关与静态 DNS，并恢复自动获取（需管理员权限与确认）。当前为 DHCP 的接口不能执行“恢复 DHCP”，按钮会保持锁定并给出说明。

**Q：为什么填了 192.168.1.0 或 192.168.1.255 会报错？**
A：以 `/24` 为例，这两个地址分别是子网 `192.168.1.0/24` 的网络地址和广播地址，不能分配给主机；默认网关还必须与 IP 处于同一子网且不能等于 IP、网络地址或广播地址。表单会在对应字段下方直接说明原因。

**Q：配置、档案或日志在哪里？**
A：主配置在 `%APPDATA%\NetPilot\config.toml`，IPv4 配置档案在 `%APPDATA%\NetPilot\ipv4_profiles.toml`，日志在 `%LOCALAPPDATA%\NetPilot\logs\netpilot.YYYY-MM-DD.log`。IPv4 页档案卡片与设置页均可直接打开配置目录。

---

## 5. 许可与致谢

- 项目代码采用 MIT License（见 [LICENSE](LICENSE)）。
- 内置 Material Symbols Rounded 字体（子集）来自 Google Material Design Icons，遵循 Apache License 2.0。
- 感谢 egui / eframe、windows-rs、Hickory DNS、tracing 等开源项目。
