# 38 · 系统详情页精简 + Token 事件按需加载（M18.4）

> 2026-12-20 · 用户：「我们详情页目前的宽高还是很大，需要进一步的精简一下。同时占用的内存也很大，也需要精简和优化」。
> 范围：系统二级详情页（`CPU / GPU / 内存 / 磁盘 / 压力 / 传感器` —— UI 中唯一以「详情」命名的页面）六页尺寸；
> 主进程常驻内存。证据：`../look-evidence/m18.4-detail-perf/`。

## 1. 详情页：改前 → 改后（432×560，内容区 500）

| 页面 | scrollHeight 改前 → 改后 | 卡片数 | 卡片高度合计 |
|---|---|---|---|
| CPU | 500 → 500 | 3 → 3 | 272 → **253** |
| 内存 | **544** → 500 | 5 → **4** | 478 → **401** |
| 磁盘 | 500 → 500 | 4 → 4 | 342 → 326 |
| GPU | 500 → 500 | 3 → 3 | 179 → 167 |
| 压力 | 500 → 500 | 3 → 3 | 419 → 407 |
| 传感器 | **687** → 500 | 5 → **3** | 620 → **413** |

改后六页 **scrollHeight 全是 500（一屏，无滚动）**；字号未缩（最小 11px），返回按钮保持 24（原值）。

改动：

- 新增 `ui/src/lib/system/detail-compact.css`，`DetailShell` import：详情页内 `.card` 内边距 `5px 10px 5px` → `3px 9px 4px`、卡间距 5 → 4、`.card-head` 底距 1 → 0、`.chart` 高度 32 → 26、`.dhead` 下距 6 → 3、`.axis` 上距 1 → 0。
- `MemoryDetail.svelte`：去掉「交换空间与压力」整张卡（63px），并入「四段构成」卡：头部 badge 变成 `高压 34%`，页脚加一行 `交换空间（已用 / 总量） 1.61 G / 4.29 G`；三张历史曲线不动。
- `SensorsScreen.svelte`：去掉重复的「风扇」卡（106px，风扇 RPM 仍在「重点传感器历史」行里，副标题加 `· 2 风扇`）；「温度历史」与「风扇历史」量纲不同、改为单个「历史」区 + 温度/风扇 分段（28 槽、段 24，`aria-pressed`），一次只画一张曲线，省 1 张卡。
- 其余四页只吃共用紧凑样式（卡片内距 / 间距 / 曲线高度），内容与信息不删。

实测（agent-browser，`?tab=system`，432×560 mock）：改后 `scrollH` 全 500、`clientH` 500；点「风扇」→ 标题 `风扇历史`、`aria-pressed=false,true`、scrollH 仍 500。
截图：`before/system-*.png`（六页）· `after-*.png` · `after-sensors-fan.png`；量测：`before-details.json` / `after-details.json` / `measure-details.js`。

## 2. 内存：Token 事件不再常驻 60 天全量

### 诊断

- 基线（安装版 /Applications/一览.app，启动 20s 后）：主进程 RSS 123.7 MB、**physical footprint 100.5 MB**；WebContent RSS 55.0 MB / footprint 43.7 MB。
- `heap`：898k malloc nodes / 84 MB，`non-object` 77 MB；`malloc_history -allBySize` 显示约 **194,694 次小分配 ×2 ≈ 21 MB** + 一次 **35 MB realloc**，来自 `TokenState` 的读取。
- `apps/yilan-desktop/src/token/mod.rs` 的 `TokenState.events: RwLock<Arc<Vec<TokenEvent>>>` 在启动扫描后无条件 `reload`：`load_start_ms` = 今日 0 点前 60 天 → 当前库 **194,984 / 256,298** 条事件全部装载（每条 4 个 owned String：avg 38.9/37.0/10.4/18.3 字符）→ ~46 MB 常驻。

### 改动

- `crates/yilan-core/src/token/windows.rs` 新增两个纯函数 + 3 个单测：
  - `snapshot_load_start_ms(range, now)` = min(当前窗口, 上一周期, 14 天 sparkline 起点)：今日/7 天只需 14 天，30 天 = 30+30 天。
  - `detail_load_start_ms(trend, range, now)`：趋势页固定 33 天（与 range 无关），其余只需当前 + 上一周期（今日仅 2 天）。
- `apps/yilan-desktop/src/token/mod.rs`：
  - `events` 改为 `RwLock<Option<LoadedEvents { since_ms, events: Arc<Vec<TokenEvent>> }>>`；`events_for(since)` 命中（`cached.since_ms <= since`）复用，否则按窗口 `token_events_since(since)` 重载。
  - `snapshot()` / `detail()` 各自按 range 计算窗口再取事件；`detail(trend)` 用 33 天。
  - 启动扫描不再无条件 `reload`：`reload_loaded` 只在「已加载过窗口」时按同 since 刷新；未打开 Token 页 = 不读事件。`invalidate` 置 None。

事件量（当前库）：60 天 194,984 → 今日/7 天快照窗口 **20,173**（−90%）；趋势详情 33 天 77,810；30 天快照 59 天 192,018。

### 同流程 A/B（kill → open → 等 20s → vmmap --summary）

| | 旧包（pending-delete 备份） | 新包（/Applications） | 变化 |
|---|---|---|---|
| 主进程 physical footprint | 100.5 MB | **51.9 MB** | **−48.6 MB（−48.4%）** |
| 主进程 RSS | 123,696 KB | 133,232 KB | 噪声大（后续另采 110.9 MB） |
| WebContent footprint | 43.7 MB | 37.2 MB | −6.5 MB |

证据：`before-memory.json`、`after-memory.json`、`memory-ab.json`。另：首轮 20s 基线 103.8 MB → 改后 47.4 / 43.7 MB。

## 3. 验证

- `cargo ck` exit 0；`cargo fmt --all -- --check` exit 0；`cargo t` 全量 exit 0（含新增 3 条窗口单测）。
- `pnpm --dir ui check` 0 errors 0 warnings；`pnpm --dir ui test` 174 pass；`pnpm --dir ui build` exit 0。
- 打包：`APPLE_SIGNING_IDENTITY='NetworkMonitor Local Signing' bash scripts/package.sh` exit 0；新 app 已安装 `/Applications/一览.app`（旧包备份 `../look-evidence/pending-delete/yilan-app-before-m184-20261220.app`）；启动后设置仍为旧版迁移值（未被重置）。

## 4. 未验证 / 局限

- 真机 Token 页交互未驱动（cua 对「一览」的授权请求超时，未拿到权限）；按需窗口加载只有 core 单测 + cargo 全量测试 + 实机启动内存数据，**没有在真实窗口点开 Token 页确认数字**。
- 详情页视觉验收是 mock 浏览器 432×560 截图 + 量测，未在真机 Tauri 窗口截图。
- 「详情页」按系统二级详情页理解（UI 中只有它们叫「xx 详情」）；若指别处需另改。
- 30 天范围 / 趋势详情仍会加载 59 / 33 天窗口（未再做列式 / 字符串驻留压缩）。
- WebContent 内存只测了总量，未做专项优化。
