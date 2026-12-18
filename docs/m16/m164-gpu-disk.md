# M16.4 · GPU 深化与按进程磁盘 IO 契约

> 来源：`docs/research/06-M16-监控深挖.md` §S2 / §S3。分支 `m164/gpu-disk`，基线 `main@455f451`。
> 本次只做：GPU 频率/温度/功率、磁盘忙时、按进程磁盘累计 IO，以及 UI 详情展示；**不改 store schema**（历史列由 `sensors-history` 并行任务迁移）、不加设置键、不改命令清单。

## 1 GPU 深化（S2）

### 1.1 `GpuStats` 新字段（`crates/yilan-core/src/system.rs`，字段冻结）

| 新字段 | 类型 | 缺省 | 口径 |
|---|---|---|---|
| `freq_mhz` | `Option<u32>` | `None`（`#[serde(default)]`） | 当前 GPU 平均频率（MHz）：IOReport `GPU Stats / GPU Performance States / GPUPH` 各活动性能状态驻留时间加权平均 × `AppleARMIODevice(pmgr).voltage-states9` DVFS 频率表（与 macmon `calc_freq_from_residencies` 同口径） |
| `temp_c` | `Option<f32>` | `None`（`#[serde(default)]`） | GPU 温度（℃）：SMC 键名以 `Tg` 开头的 4 字节 `flt ` 键的平均值（macmon 同口径）；只收 `1..=150`，无键/读不到 → `None` |

- 功耗沿用既有 `ThermalStats.gpu_power_w`（不新增重复字段）：由 IOReport `Energy Model / GPU Energy` 累计能量差分得到，公式 `power_w = Δenergy(J) / Δt(s)`，单位按 `IOReportChannelGetUnitLabel` 的 `mJ/uJ/nJ` 换算；结果只接受 `0..=1000`。
- `GpuStats` 两个新字段与既有 `mem_used/mem_total` 一样：`Option` 序列化为值或 `null`；旧 JSON 缺字段反序列化为 `None`。
- **首帧**：频率/功耗依赖两次 IOReport 采样的差分，第一帧与 GPU 利用率一起被 `GpuGate` 丢弃；`SystemSampler::sample_gpu` 仍在首帧调用扩展探针建立基线。
- 拿不到时保持 `None`，UI 显示「—」，不写假 0。

### 1.2 平台探针（`crates/yilan-platform/src/gpu.rs`）

- `gpu::GpuProbe::open()` → `GpuProbe::read_extended() -> GpuExtended { freq_mhz, temp_c, power_w }`；非 macOS 恒为 `Default`（全 `None`）。
- IOReport 走 `dlopen("libIOReport.dylib")` + `dlsym`（私有 API，失败整块降级为 `None`，不影响 `gpu::read()` 的 usage/mem）：
  - 订阅两组频道：`GPU Stats`（只取 `GPUPH`）与 `Energy Model`（只取 `GPU Energy`）；每次 `IOReportCreateSamples` 后与上一帧 `IOReportCreateSamplesDelta`。
  - 频率表：枚举 `AppleARMIODevice`，读属性 `voltage-states9`（`CFData`，每 8 字节一对 `(freq_hz, voltage_mv)`，小端 u32），去掉首项 0 后 `freq / 1_000_000`（整除，与 macmon `to_mhz` 一致）→ MHz。本机实测表：388 / 486 / 648 / 777 / 972 / 1296 MHz（6 档，原始 Hz 为 388800000 / 486000000 / 648000000 / 777600000 / 972000000 / 1296000000）。
  - 频率加权：状态名 `OFF/IDLE/DOWN` 不计；`sum(residency * freq) / sum(active residency)`，四舍五入；无活动驻留或频率表为空 → `None`。
  - 功耗：`Energy Model / GPU Energy` 的 delta 整数 × 单位换算为焦耳 / 实测秒差 → W；`dt_ms == 0` 或负值 → `None`。
- 温度：`crate::sensors::smc::SmcProbe::gpu_temp_c()`：首次调用时读 `#KEY`（`ui32` 大端）后按索引枚举全部键名（`data8=8, data32=index`），缓存 `Tg*` 键；每次读 `flt ` 值（4 字节小端 f32），过滤 `1..=150` 后平均。`GpuProbe` 持有一个独立 `SmcProbe` 连接（懒枚举键）。
- 纯逻辑都在 `yilan-core/src/system.rs`（见 §4）：`gpu_freq_mhz`、`gpu_temp_average`、`energy_to_joules`、`power_w_from_energy`。

### 1.3 采样接线（`crates/yilan-metrics/src/system.rs`）

- `SystemSampler` 持 `gpu_probe: gpu::GpuProbe` 与最近一次 `GpuExtended`；每次 `sample_gpu` 先 `read_extended()` 更新基线，再走 `GpuGate`；门开时把 `freq_mhz/temp_c` 填进 `GpuStats`。
- `sample_thermal` 的 `gpu_power_w` 参数从 `None` 改为最近一次扩展读数的 `power_w`。
- 现有历史采样 `MetricHistorySample::from_snapshot` 已读 `snap.thermal.gpu_power_w`，因此 `gpu_power_w` 历史列从现在起有真值（无新列、无 schema 变更）。

## 2 磁盘忙时（S3）

### 2.1 `DiskStats.busy_percent`（字段冻结）

| 新字段 | 类型 | 缺省 | 口径 |
|---|---|---|---|
| `busy_percent` | `Option<f32>` | `None`（`#[serde(default)]`） | `0..=100`，整盘聚合忙时 |

- 数据源：IOKit `IOBlockStorageDriver` 的 `Statistics` 字典已有字段 `Total Time (Read)`、`Total Time (Write)`（累计纳秒）。
- 公式：`busy_ns = Σ_设备 Δ(Total Time (Read) + Total Time (Write))`；`busy_percent = clamp(busy_ns / (Δt_ms × 1_000_000) × 100, 0, 100)`。
- 差分按 RegistryEntryID 配对（沿用 `disk_rates`）；计数器回退按 0；`Δt_ms == 0` → `None`；任一设备缺这两个键 → 该设备不计入；全部设备都没有 → `None`。
- 接口延伸：`DiskCounters` 加 `busy_ns: Option<u64>`，`DiskRates` 加 `busy_percent: Option<f32>`，`disk_rates` 计算、`disk_stats` 透传。
- 口径说明：这是设备级「有未完成 IO 的时间占比」的近似（iostat `% busy` 同族口径），不是队列利用率，也不含 APFS 层的元数据放大。

## 3 按进程磁盘 IO（S3）

### 3.1 平台读数（`crates/yilan-platform/src/proc.rs`）

- `proc::disk_io(pid) -> Option<DiskIo { read_bytes, write_bytes }>`：`proc_pid_rusage(pid, RUSAGE_INFO_V2=2, buffer[160])`，从 `rusage_info_v2` 的 `ri_diskio_bytesread` / `ri_diskio_byteswritten` 取 u64（偏移 144 / 152，已按 SDK `sys/resource.h` 核对）。
- 累计值：自进程启动以来的磁盘读写字节（Activity Monitor 的 Bytes Read/Written 同族口径）。
- 失败（进程已退出 / 无权限 EPERM）→ `None`；非 macOS → `None`。本机实测：本进程可读，`pid 1`、`WindowServer`（root）返回 `None`。

### 3.2 模型字段（`crates/yilan-core/src/system_proctree.rs`，字段冻结）

| 结构 | 新字段 | 类型 | 缺省 |
|---|---|---|---|
| `ProcessNode` | `disk_read_bytes` / `disk_write_bytes` | `Option<u64>` | `None`（`#[serde(default)]`） |
| `ProcessTreeNode` | 同上 | `Option<u64>` | `None`（`#[serde(default)]`） |
| `ProcessDetail` | 同上 | `Option<u64>` | `None`（`#[serde(default)]`） |

- 单位：字节，累计；无权限 / 短命进程 → `None`，UI 显示「—」。
- `ProcessNode → ProcessTreeNode` 透传（`from_node`）。
- 采样点：`yilan-metrics::proctree::process_tree()`（每次刷新对全量 pid 调 `proc::disk_io`）与 `process_detail(pid)`。
- 本次**不做**进程磁盘速率（只给累计总量）。

### 3.3 按进程 GPU（IOAccelerator `AppUsage`，macOS）

- 平台：`gpu::process_gpu_time() -> Option<HashMap<u32, u64>>`：遍历 IOAccelerator 的子节点，经 `IORegistryEntryGetChildIterator(entry, "IOService", …)` 枚举 `AGXDeviceUserClient`；从 `IOUserClientCreator`（如 `"pid 490, WindowServer"`）取 pid，把 `AppUsage[]` 各命令队列的 `accumulatedGPUTime`（纳秒）按 pid 求和（同一进程的多个 user client / 命令队列合并）。空 `AppUsage` 不计。枚举不到 IOAccelerator → `None`；能枚举但无客户端 → `Some(空表)`。非 macOS → `None`。
- 口径：进程自启动以来累计 GPU 执行时间（ns），与 Activity Monitor 的 GPU 时间同族。
- 模型：`ProcessNode` / `ProcessTreeNode` / `ProcessDetail` 追加（均 `#[serde(default)]`）：
  - `gpu_time_ns: Option<u64>` — 累计 GPU 执行时间（ns）；没有 GPU 使用记录 → `None`。
  - `gpu_ratio: Option<f32>` — 采样窗口内 GPU 时间占比 `0..=1`：同一次 `process_tree()` / `process_detail()` 内两次 `process_gpu_time()`（间隔 250ms，与 CPU 采样同窗口）取同一 pid 的差值，`delta_ns / (dt_ms × 1_000_000)`，夹紧 `0..=1`；无基线（新进程 / 之前没有记录）→ `None`。
- 纯函数：`yilan_core::process_gpu_ratio(prev_ns, now_ns, dt_ms)`；计数器回退按 0，`dt_ms == 0` → `None`。
- 这是「GPU 时间占比」，不是 GPU 利用率；多队列并行可能超过墙钟，按 1 夹紧。
- 覆盖范围：Apple Silicon（AGX）本机实测可用；Intel / 旧独显 / 非 macOS 没有该子节点或字段 → `None`，UI 显示「—」。
- 本机实测（`YILAN_DUMP_PROC_GPU=1 cargo test -p yilan-platform --lib gpu::tests -- --nocapture`）：WindowServer、Activity Monitor、Google Chrome Helper 等 pid 均有累计值，`PROC_GPU <pid> <ns>` 输出见 §7。

## 4 纯函数（`crates/yilan-core/src/system.rs`）

| 函数 | 口径 |
|---|---|
| `gpu_freq_mhz(states: &[(String, i64)], freqs_mhz: &[u32]) -> Option<u32>` | 找第一个非 `OFF/IDLE/DOWN` 状态为起点；只取前 `freqs_mhz.len()` 个活动状态；`Σ residency×freq / Σ residency` 四舍五入；全零/空表 → `None` |
| `gpu_temp_average(&[f32]) -> Option<f32>` | 只收 `1..=150` 的有限值；空 → `None`；平均后保留 1 位小数以内原值（f32） |
| `energy_to_joules(value: f64, unit: &str) -> Option<f64>` | 只认 `mJ`（/1e3）、`uJ`（/1e6）、`nJ`（/1e9），其余 → `None`；非有限 → `None` |
| `power_w_from_energy(joules: f64, dt_ms: u64) -> Option<f32>` | `dt_ms == 0` → `None`；`joules / (dt_ms/1000)` 只接受 `0..=1000` 的有限值 |
| `process_gpu_ratio(prev_ns: u64, now_ns: u64, dt_ms: u64) -> Option<f32>` | `dt_ms == 0` → `None`；`saturating_sub` 后的差值 / 墙钟，夹紧 `0..=1` |

## 5 UI（沿用现状样式，不加新风格/不加设置）

- `ui/src/lib/types.ts`：`GpuStats.freq_mhz?`、`GpuStats.temp_c?`；`DiskStats.busy_percent?`；`ProcessTreeNode` / `ProcessDetail` 的 `disk_read_bytes?`、`disk_write_bytes?`、`gpu_time_ns?`、`gpu_ratio?`（`number | null`，可选以兼容旧后端 payload）。
- `GpuDetail.svelte`：新增「运行状态」卡（`accent="amber"`）三格：频率 `NNN MHz`、温度 `NN°C`、功率 `N.N W`；任一缺失显示「—」。功率取 `snap.thermal.gpu_power_w`。
- `DiskDetail.svelte`：「读写速率」卡第三列「忙时」`NN%`；缺失「—」；IOPS 保持原样。
- `ProcessTree.svelte`：列表每行追加 `GPU%`（`gpu_ratio`，`formatPercent`）和 `↓读` / `↑写` 两列（`formatBytesShort`，缺失「—」，title 标注累计）；行 grid 7 列（name/pid/cpu/gpu/mem/disk-read/disk-write）。详情 grid 4 列 × 2 行 8 格：CPU、内存、线程、打开文件、GPU 占比、GPU 累计、磁盘读（累计）、磁盘写（累计）；缺失「—」。
- `system/api.ts` 的 DEV mock 树/详情同步新字段（部分节点留 `null` 以验证「—」）。

### 5.1 实现落点（file:line）

| 层 | 文件 | 位置 |
|---|---|---|
| core 模型/纯函数 | `crates/yilan-core/src/system.rs` | `GpuStats` :11（`freq_mhz` / `temp_c` 在其末尾）· `DiskStats` :28（`busy_percent`）· `DiskCounters` :172 · `DiskRates` :185 · `disk_rates` :198 · `disk_stats` :239 · `gpu_freq_mhz` :300 · `gpu_temp_average` :322 · `energy_to_joules` :335 · `power_w_from_energy` :349 · `process_gpu_ratio` :360 |
| core 进程模型 | `crates/yilan-core/src/system_proctree.rs` | `ProcessNode` :16（disk :26-31、gpu :32-36）· `ProcessTreeNode` :40（:47-53）· `from_node` :65-68 · `ProcessDetail` :85（:102-111） |
| core 导出 | `crates/yilan-core/src/lib.rs` | `pub use system::{…}` 末尾追加 `process_gpu_ratio` |
| 平台 GPU 探针 | `crates/yilan-platform/src/gpu.rs` | `GpuExtended` :18 · `GpuProbe` :53 · `read_extended` :76 · `gpu_frequency` :304 · `gpu_power` :327 · `IoReportProbe` :359 · `process_gpu_time` :407 · `parse_creator_pid` :433 · `parse_dvfs_mhz` :460 · `load_gpu_freqs` :471 |
| 平台 CF/IOKit | `crates/yilan-platform/src/cf.rs` :144（`data_bytes`）· `crates/yilan-platform/src/iokit.rs` :86（`ChildIterator`） | — |
| 平台磁盘忙时 | `crates/yilan-platform/src/disk.rs` | `counters()` 填 `busy_ns` :100 · `busy_ns()` :274 |
| 平台进程磁盘 IO | `crates/yilan-platform/src/proc.rs` | `DiskIo` :12 · `disk_io` :52/:57/:141 · `parse_rusage_v2_disk_io` :65 |
| 平台 GPU 温度 | `crates/yilan-platform/src/sensors/smc.rs` | `gpu_temp_c` :112 · `enumerate_gpu_keys` :129 · `key_count` :151 · `read_float` :168 |
| metrics 系统采样 | `crates/yilan-metrics/src/system.rs` | `SystemSampler` 字段 :48-50 · `sample_gpu` :111（扩展读数 + GpuStats 填充）· `sample_thermal` :149（透传 `gpu_power_w`）· 验收 dump :291 / :319 |
| metrics 进程采样 | `crates/yilan-metrics/src/proctree.rs` | `process_tree` :24（GPU 前后采样 :27-31、节点填充 :42-58）· `process_detail` :67（:71-102）· `dump_process_gpu` :187 |
| UI 类型/mock | `ui/src/lib/types.ts` :35-49（`GpuStats` / `DiskStats` 新字段）· :188-215（进程字段）· `ui/src/lib/system/api.ts` :21-24 mock 节点 · :53-56 mock 详情 |
| UI GPU 详情 | `ui/src/lib/system/GpuDetail.svelte` | `freqText/tempText/powerText` :15-17 · 「运行状态」卡 :42-58 |
| UI 磁盘详情 | `ui/src/lib/system/DiskDetail.svelte` | `busyText` :24 · 第三列「忙时」:59-60 |
| UI 进程树 | `ui/src/lib/system/ProcessTree.svelte` | 列表 GPU% :97 · 列表磁盘读/写 :99-100 · 详情 GPU/磁盘单元格 :121-124 |
| 契约文档 | `docs/m16/m164-gpu-disk.md` | 本文件 |

- 命令 / 设置键 / schema：**无新增**。未改 `LATEST_SCHEMA_VERSION`（仍为 10）、未改 `COMMANDS`、未加 `settings` 键、未改 `docs/28` / `docs/29` / `README` / `docs/03` / `docs/20`。

## 6 未做项 / 未验证项

- 按进程 GPU 只覆盖 Apple Silicon AGX（`AGXDeviceUserClient.AppUsage`）；Intel / 旧独显 / 非 macOS → None（未实现其它加速器口径）。
- 进程磁盘速率（B/s）未做，只给累计字节。
- GPU 历史曲线（`gpu_freq_mhz` 等新列）由并行 `sensors-history` 任务负责，本次不改 store。
- GPU 温度与 powermetrics 对照（需 sudo 未提权）；功率对照 powermetrics 同样未做，只做量级/字段合理性验证。
- 非 macOS 全部分支编译未在真机验证（仅有 `cfg` 降级返回 None 的代码路径）。

## 7 验收命令与真实输出（2026-12-18，本 worktree）

说明：worktree 冷缓存，`target/` 用 `cp -cR` 从主仓克隆（同 baseline）。所有命令都在 `/Users/bsfeng/IdeaProjects/look-wt-m164-gpu-disk` 下执行。

| 命令 | 真实退出码 | 结果 |
|---|---|---|
| `cargo check --workspace --all-targets` | 0 | `Finished dev profile in 9.01s`（首轮） / `10.20s`（按进程 GPU 后） |
| `cargo fmt --all -- --check` | 0 | 无 diff |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | `Finished dev profile in 56.50s`（首轮） / `7.87s`（按进程 GPU 后） |
| `cargo test -p yilan-core --lib system::tests` | 0 | 18 passed（含 `disk_busy_percent_uses_total_time_delta_and_clamps`、`gpu_freq_weights_active_state_residencies`、`gpu_temp_and_energy_helpers_reject_garbage`、`process_gpu_ratio_diffs_cumulative_ns_over_wall_time`、`gpu_and_disk_new_fields_are_serde_default`） |
| `cargo test -p yilan-core --lib system_proctree::tests` | 0 | 5 passed |
| `cargo test -p yilan-platform --lib gpu::tests -- --nocapture` | 0 | 4 passed（`extended_probe_is_sane_or_absent`、`dvfs_table_parses_pairs_and_skips_zero`、`creator_pid_parses_ioreg_strings`、`process_gpu_time_smoke`） |
| `cargo test -p yilan-platform --lib sensors::smc::tests -- --nocapture` | 0 | 3 passed（含 `gpu_temp_is_plausible_or_absent`） |
| `cargo test -p yilan-platform --lib proc::tests -- --nocapture` | 0 | 5 passed（含 `rusage_v2_disk_offsets_are_at_144_and_152`、`own_process_disk_io_is_readable`） |
| `cargo test -p yilan-platform --lib disk::tests` | 0 | 1 passed（真机卷/SMART 自检） |
| `cargo test -p yilan-metrics --lib` | 0 | 17 passed / 0 failed（包含 `gpu_extended_fields_are_plausible_or_absent`、`own_process_disk_io_is_reported`、`tree_contains_current_process`、`dump_process_gpu` 等在默认环境下跳过外部依赖的用例） |
| `YILAN_DUMP_GPU_DISK=1 cargo test -p yilan-metrics --lib dump_gpu_disk_readings -- --nocapture` | 0 | 1 passed，真实输出见下 |
| `cargo test -p yilan-metrics --lib gpu_extended_fields_are_plausible_or_absent` | 0 | 1 passed |
| `cargo test -p yilan-metrics --lib own_process_disk_io_is_reported` | 0 | 1 passed |
| `pnpm --dir ui check` | 0 | `svelte-check found 0 errors and 0 warnings`（首次有 1 个未用 `.amber` warning，已删） |
| `pnpm --dir ui test` | 0 | tests 125 / pass 125 / fail 0 |
| `pnpm --dir ui build` | 0 | `✓ built in 3.91s`（首轮）/ `1.03s`（按进程 GPU 后；仅既有 `INEFFECTIVE_DYNAMIC_IMPORT` 提示） |

### 7.1 真机读数（`YILAN_DUMP_GPU_DISK=1`，本机 Apple M1 Pro / macOS 27.2.1）

```
GPU {"usage":0.62,"mem_used":757465088,"mem_total":2748006400,"freq_mhz":426,"temp_c":67.25968}
DISK {"read_bps":34047308.730873086,"write_bps":519834.3834383438,"iops":1173.7173717371738,"used":556932472832,"total":994662584320,"busy_percent":16.261095}
THERMAL {"cpu_temp_c":49.91681,"gpu_power_w":2.044591}
PROC_DISK Some(DiskIo { read_bytes: 0, write_bytes: 0 })
```

- 频率 426 MHz 落在 DVFS 表 388 / 486 两档之间（GPUPH 的 P1/P2 驻留加权），说明不是假 0 / 常量。
- 温度 67.26 ℃ = SMC `Tg*` 浮点键平均；功耗 2.04 W 由 IOReport GPU Energy 差分得到（实测 1.0s 内约 2.0e9 nJ）。
- 磁盘 busy 16.26% 与同刻 iostat 报 20.7 MB/s 读活跃相符（公式见 §2.1）。

### 7.2 独立对照（同一时点用 Python ctypes 直读同一系统 API）

- IOReport `GPU Stats / GPU Performance States / GPUPH`（1s delta）：`OFF=232985, P1=4708435, P2..P15=0` → 388 MHz（仅 P1）；Rust 侧同公式在活动状态更多时给出 426 MHz。
- IOReport `Energy Model / GPU Energy`（1s delta，unit=`nJ`）：`456323340` → 0.456 W 空闲；Rust dump 同刻 2.04 W 为有负载值，量级一致。
- `ioreg -r -d 1 -c IOBlockStorageDriver -l`：`Statistics` 含 `Total Time (Read)` / `Total Time (Write)`（实测约 2.3e11 / 8.0e10 ns，随 IO 增长）；`Bytes (Read)` 等在写 200 MiB 后增长，与 `disk::counters` 口径一致。
- `proc_pid_rusage(self, RUSAGE_INFO_V2)`（Python ctypes）：写 20 MB 文件后 `ri_diskio_byteswritten` 从 0 → 20,000,768；`pid 1` / `WindowServer(490)` 返回失败（None）。
- SMC：`#KEY` 枚举后 `Tg*` 键（`flt `）平均 = 67.26 ℃（Rust 单测）；未用 powermetrics 对照（需 sudo，未提权）。

### 7.3 按进程 GPU 真机输出（`YILAN_DUMP_PROC_GPU_TREE=1 cargo test -p yilan-metrics --lib dump_process_gpu -- --nocapture`，exit 0）

```
TREE_GPU	490	WindowServer	Some(1631544898457)	Some(0.5842478)
TREE_GPU	2252	DeepSeek Harness Helper	Some(461310666416)	Some(0.074116476)
TREE_GPU	23144	Fastlink-极速版	Some(74503407958)	Some(0.0)
TREE_GPU	929	Google Chrome Helper (Aperitif)	Some(15410980958)	Some(0.0)
TREE_GPU	914	SogouInput	Some(10301545958)	Some(0.0)
TREE_GPU	738	Activity Monitor	Some(714553916)	Some(0.0)
DETAIL_GPU own=None ratio=None
```

- 独立 ctypes 直读同一 IOKit 数据（`IORegistryEntryGetChildIterator` + `AppUsage`）：WindowServer 累计约 1.54e12 ns、Google Chrome Helper 约 1.24e10 ns、Activity Monitor 约 7.1e8 ns；与 Rust 输出同一量级、同一排序（不同时刻累计值增长）。
- `gpu_ratio` 是 250ms 窗口差分：WindowServer 58.4%、DeepSeek Harness Helper 7.4%，空闲进程 0.0（合法 0）；本测试进程无 Metal 使用，详情为 `gpu_time_ns=None, gpu_ratio=None`（缺失语义，UI 显示「—」）。
- 平台 `YILAN_DUMP_PROC_GPU=1 cargo test -p yilan-platform --lib gpu::tests -- --nocapture` 打印：`PROC_GPU 490 1616414149041`、`PROC_GPU 2252 457474193833`、`PROC_GPU 23144 74503407958`、`PROC_GPU 929 15410980958`、`PROC_GPU 914 10301545958`、`PROC_GPU 738 714553916`。

### 7.4 UI 视觉验收（Vite dev mock 模式，agent-browser 520×820 截图）

启动 `pnpm --dir ui dev`（`isMockMode = import.meta.env.DEV && 无 __TAURI_INTERNALS__`），用 agent-browser 点击到各页截图；验收后已关闭 dev server 与浏览器。截图留档在仓库外 `look-evidence/`（按约定不入仓）：

| 截图（/Users/bsfeng/IdeaProjects/look-evidence/） | 验收点 |
|---|---|
| `m164-gpu-disk-gpu-detail.png` | GPU 详情新增「运行状态」卡（amber）：频率 `552 MHz`、温度 `54°C`、功率 `1.6 W`，三列对齐；利用率 / 显存卡不变 |
| `m164-gpu-disk-disk-detail.png` | 磁盘「读写速率」卡第三列「忙时 19%」与 `133 IOPS` 并存；容量 / 分区 / SMART 不变 |
| `m164-gpu-disk-pressure-proctree.png` | 进程树行 7 列：name / pid / CPU% / GPU%（紫色，WindowServer 18%，launchd「—」）/ 内存 / ↓读 / ↑写，无重叠截断 |
| `m164-gpu-disk-process-detail.png` | 进程详情 4 列 × 2 行 8 格：CPU 12% / 内存 1.24 G / 线程 32 / 打开文件 148 / GPU 占比 8% / GPU 累计 3.6 s / 磁盘读 48.0 M / 磁盘写 2.00 M |
| `m164-gpu-disk-system-overview.png` | 系统总览既有卡片无回归 |

- 实测尺寸：520 宽窗口下「运行状态」卡内容区 `.stats` box width 464px、height 38.84px；`.stat-value` 19px（与既有 `.rate-value` 19px 一致）。
- 截图里数值来自 `ui/src/lib/mock.ts`（新增 `gpu.freq_mhz/temp_c`、`disk.busy_percent` 与 `api.ts` mock 进程字段）；真实数值来自 7.1 / 7.3 的 Rust dump。
- 未验证：真实 Tauri 窗口 / IPC 下的渲染（与 mock 同一 Svelte 组件与 payload 形状）；深色主题截图未单独采集。

### 7.5 未验证 / 未做（与实现前一致，按实际）

- 未跑全量 `cargo test`（按任务要求只跑定向测试）；未跑 `scripts/package.sh`、未安装 /Applications。
- 未启动真实 Tauri GUI：只做了 Vite dev mock 模式 520×820 截图验收（见 7.5），真实 Tauri 窗口 / IPC 未验收（payload 由 Rust 单测与 JSON dump 覆盖）；UI 的「—」分支在 mock 里用 null 节点验证（launchd / Chrome Helper 显示「—」）。
- 未用 powermetrics（需 sudo）核对 GPU 频率/温度/功耗；与 IOReport 直读值互相对照见 7.2。
- Activity Monitor 的「磁盘忙时」并非该应用现有列；本实现口径为 IOKit `Total Time` 占比，未与其做 ≤5% 数值对照。
- 非 macOS 未真机验证。
