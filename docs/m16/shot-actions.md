# M16.1 · 截图 after-capture：仅复制动作与 `snip.autoSaveAfterCopy`

> 分支 `m16/shot-actions`（基线 `e609507`）· write scope：`crates/yilan-core/src/snip/{after_capture.rs,mod.rs}`、`crates/yilan-core/src/settings2/keys/rows.rs`（仅标签）、`apps/yilan-desktop/src/snip/{commit_flow.rs,commands.rs,export.rs,mod.rs}`、`ui/src/lib/snip/{keys.ts,keys.test.ts,api.ts,Overlay.svelte,Toolbar.svelte}`、`ui/src/lib/settings/{pages/CapturePage.svelte,catalog.ts}`、`ui/tsconfig.json`、`docs/m16/shot-actions.md`。

## 1. 语义定稿（leader 拍板，C 方案）

- **默认确认（Enter / 「完成」/ ⌘F 全屏确认）逐字节不变**：落盘（预设 + 格式/质量 + 命名模板）→ 剪贴板预算写入 → 写历史 → 关覆盖层 → `snipCaptured` 通知。`autoSaveAfterCopy` 不参与默认确认。
- 新增显式动作 **「仅复制」**，语义 = 只写剪贴板；`snip.autoSaveAfterCopy` 只控制「仅复制时是否同时落盘并写历史」。
- `snip.autoSaveAfterCopy` 默认 `false`（既有键，值不变）：仅复制 → 只写剪贴板，不落盘、不建目录、不写历史、不产生历史条目、不发 `snipCaptured`（其文案是「已保存」）。
- `snip.autoSaveAfterCopy = true`：仅复制 → 与默认确认同口径落盘 + 复制 + 写历史 + 关窗 + `snipCaptured`。
- 既有设置键复用，不加新键、不改 `settings2` 键表/行数/计数、不改 store schema；仅把 rows.rs 与 catalog.ts 的显示标签同步为「仅复制时同时保存」。

## 2. 交互契约

| 入口 | 触发 | 行为 |
|---|---|---|
| Enter / 「完成」/ ⌘F | 默认确认 | 保存 + 复制 + 历史 + 关窗（不变） |
| 「仅复制」按钮（Toolbar 底部，⌘⇧C 提示） | 显式动作 | 按 `autoSaveAfterCopy` 走仅复制口径 |
| `⌘⇧C`（meta+shift+c） | 显式动作 | 同上；不与现有 ⌘Z/⌘Y/⌘⇧Z/⌘A/⌘F/⌘O/⌘S/⌘T/⌘C 等冲突（overlay 目前未占用 ⌘⇧C） |

- 按钮在 `pinEdit` / `historyEdit` 不显示（这两种模式不经过 `snip_commit`，写回语义不同）；快捷键在这两种模式下无效（不落盘/不改变既有确认路径）。
- 仅复制与默认确认使用同一份选区压平 PNG 与同一个输出预设覆盖（overlay `preset`）；预设仍生效（复制成品）。
- 复制失败（port 写失败 / 编码失败）：返回 `Err`，覆盖层保持打开（不调用 `finish_commit`），用户可重试；默认保存路径维持既有「复制失败只记日志、不影响落盘」不变。
- 默认保存路径在合成/编码前即关覆盖层（既有行为不变）；仅复制路径在剪贴板写入成功后才关窗。

## 3. 字段 / 命令契约

### 3.1 `snip_commit`（扩展，向后兼容）

- 新增可选入参 `copyOnly: bool`（Rust `copy_only: Option<bool>`，缺省 `false`）——缺省/`false` = 默认确认，行为/字节不变。
- 其余入参（`sessionId` / `displayId` / `rect` / `annotations` / `cropPngBase64` / `preset`）不变。
- 返回 `SnipCommitDto`（camelCase）扩展字段 `saved: bool`（`#[serde(default)]`，缺省反序列化为 `false`）；旧字段 `path / pixelW / pixelH / scale / bytes / annotations` 保留：
  - `saved = true`：`path` = 落盘绝对路径，`bytes` = 落盘文件字节数（与旧行为一致）。
  - `saved = false`（仅复制且 autoSaveAfterCopy=false）：`path = ""`，`bytes` = 写入剪贴板的载荷字节数（无落盘文件，不伪造 0），`pixelW/pixelH/scale` 为成品尺寸。
- `CommitResult`（UI TS）同步加 `saved?: boolean`（旧 mock/桩缺省视为 `true` 亦可），其余可选字段不变。

### 3.2 纯逻辑（yilan-core）

`yilan_core::snip::after_capture`：

```rust
pub struct CommitPlan { pub save_file: bool, pub copy: bool, pub record_history: bool, pub notify: bool }
pub fn commit_plan(copy_only: bool, auto_save_after_copy: bool) -> CommitPlan
```

- `copy_only=false` → `{save_file:true, copy:true, record_history:true, notify:true}`（`autoSaveAfterCopy` 被忽略）。
- `copy_only=true, autoSaveAfterCopy=false` → `{save_file:false, copy:true, record_history:false, notify:false}`。
- `copy_only=true, autoSaveAfterCopy=true` → 同默认确认四项全 `true`。

### 3.3 导出层（yilan-desktop `snip/export.rs`）

- 新增 `copy_selection_output(png, scale, snip, preset_override, port: &dyn ClipboardPort) -> Result<CopiedImage, String>`：应用输出预设 → 剪贴板预算选档 → 写剪贴板；**不读/不创建保存目录、不写文件、不写历史**。
- `save_selection_output` 签名与行为不变（默认路径 / 上传路径继续用）。
- `finish_commit` 的 `path` 改为 `Option<&Path>`：未落盘时事件 `path = null`；其余字段不变。

## 4. 设置页文案

- `CapturePage` 的「复制后自动保存」开关：去掉 `disabled`，去掉「待拍板」；标题/说明改为「仅复制时同时保存」——关闭（默认）：按「仅复制」（⌘⇧C）只写剪贴板、不落盘不写历史；开启：仅复制时也保存文件并写历史；Enter/完成 始终保存并复制。
- `ui/src/lib/settings/defaults.ts` / `types.ts` 不改（键与默认 `false` 保持既有）。

## 5. 未做 / 后置（明确列出）

- 提交后常驻快速动作条（打开文件 / 在 Finder 显示 / 复制路径）：需要新结果窗或延迟关窗的 UX，本批不做；现有历史页 Finder/复制入口保持可用。
- 用配置 App 打开（`snip.afterCapture.openWith`）、`saveOnly` 动作、`afterCapture.action` 设置键：未做（本轮只落定 C 方案的最小闭环）。
- 真机 Tauri 窗口/剪贴板端到端取证未在隔离 HOME 下跑（需真实屏幕录制权限与桌面）；本轮证据为 Rust 单测 + `cargo check` + UI 纯逻辑测试。

## 5.1 实现落点（已完成）

- `yilan-core snip::after_capture::commit_plan`：默认确认恒四项全 true；仅复制时按 `auto_save_after_copy` 决定 `save_file/record_history/notify`。
- `apps/yilan-desktop snip::export::copy_selection_output`：预设 → 剪贴板预算选档 → `port.write_image`，返回 `CopiedImage{bytes,pixel_w,pixel_h,scale}`；不触碰保存目录。
- `apps/yilan-desktop snip::commit_flow`：`finalize_commit` 按计划走仅复制/落盘 + 历史；`record_history` 改为注入 `Option<&HistoryStore>`，测试用临时 store；`commit_blocking` 不再内联历史逻辑。
- `snip_commit` / `SnipCommitDto`：见 §3.1；`finish_commit` 的 path 为 `Option<&Path>`（未落盘事件 path=null）。
- UI：`keys.ts` 增 `copyOnly`（⌘⇧C），`Overlay` 的 `commit(rectOverride?, copyOnly=false)` 透传；`Toolbar` footer 增「仅复制」按钮（`onCopyOnly` 可选，贴图/历史编辑不传）；`CapturePage` 开关启用并改文案。
- `ui/src/lib/snip/keys.ts` 的 `./tools` 改为 `./tools.ts`（Node ESM 测试可解析）；`ui/tsconfig.json` 加 `noEmit: true` + `allowImportingTsExtensions: true`（svelte-check 0 error）。
- 设置目录/行标签：`ui/src/lib/settings/catalog.ts` 与 `crates/yilan-core/src/settings2/keys/rows.rs` 的「复制后自动保存」→「仅复制时同时保存」（与控件一致；键数/行数不变）。
- 测试：`crates/yilan-core/src/snip/after_capture.rs`（2 条计划）、`apps/yilan-desktop/src/snip/commit_flow.rs`（仅复制不落盘不写历史 / 仅复制+autoSave 落盘写历史 / 默认确认与旧 `save_selection_output` 产物字节一致且写历史）、`ui/src/lib/snip/keys.test.ts`（⌘⇧C / Enter / 既有组合）。

## 6. 验收命令（真 exit code，禁止接 tail）

- `cargo test -p yilan-core snip::after_capture`
- `cargo test -p yilan-desktop snip`
- `cd ui && node --test src/lib/snip/keys.test.ts`（或 `pnpm test`）
- `cargo fmt --all -- --check` · `cargo lint`（或受影响 crate clippy）· `cd ui && pnpm check`
