# M16.4 · 截图 OCR 增强：二维码 / 单行 / 倍率 / 连续识别

> 分支 `m164/ocr-enhance`（基线 `main@455f451`）· 调研依据：`docs/research/04-M16-截图贴图深挖.md` P1-5
> 定界：只增强「截图 OCR」（`snip_ocr` + `OcrPanel`），不改剪贴板图片 OCR 入库链路，不改 `docs/28`、`docs/29`、`README`、`docs/03`、`docs/20`。

## 1. 语义定稿

- **识别引擎不变**：macOS Vision `VNRecognizeTextRequest`（accurate、语言校对、最小字号 0）；继续只在本机识别，不上传图片。新增同一次 handler 里的 `VNDetectBarcodesRequest`（默认扫描全部 symbology），只回 `payloadStringValue` 非空的条码。
- **默认调用完全保持旧行为**：`recognize_png(path)` / `recognize_rgba(rgba,w,h)` 签名与结果不变（等同 `OcrOptions::default()`：默认语言 `zh-Hans,en-US`、倍率 1、非单行、无条码时 `barcodes: []`）。旧 JSON（无 `barcodes`）反序列化为空列表。
- **选项只对本次识别生效**：`OcrOptions { languages?, scale?: 1|2, single_line? }`；`scale=2` 由平台层把图片放大 2 倍后再交 Vision，`OcrOutput.width/height` 仍是原图尺寸，归一化框与像素框口径不变（Vision 框是归一化的，无需二次换算）。`scale` 只接受 1 / 2，其它值返回 `OcrError::InvalidOption`；`languages` 去空白后为空则回落默认语言；UI 本轮不暴露语言选择。
- **单行**：只把 `OcrOutput.text` 合并成一行（沿用既有「两侧都不是全角才补空格」规则，无换行）；`blocks` 仍保留逐块 `line` 供展示与隐私打码框定位。
- **条码结果**：`Barcode { payload, symbology, bbox }`；`symbology` 是 Vision 原始常量（如 `VNBarcodeSymbologyQR`）；`payload` 为空的条码丢弃，不识别时返回空列表。条码和文字在同一次请求里返回。
- **二维码 UI**：面板新增「二维码 / 条码」区，每条 payload 可单独复制；payload 是纯文本时同样按文本复制（不假设一定是 URL）。
- **连续识别（会话级，不落设置）**：
  - 默认关闭：识别完成后画布锁定（旧行为）。
  - 打开「连续识别」后：一次识别完成自动进入「待重新选择」态（`reselect=true`），画布解锁，直接拖选新区域即开始下一次识别；每次结果按顺序进入「最近识别」列表（含当前这一次），最多保留 **8** 条，超出丢最旧。
  - 「重新选择」入口：任意非 running 状态都可点，进入 `reselect=true` 等待拖选新区域；`Esc` 先取消重选（回到锁定态），再按 `Esc` 关面板；关面板/「返回标注」丢弃当次结果与历史。
  - 连续模式下每次新识别会替换「当前结果」（面板主体 + 隐私候选 + 贴图/打码作用于当前结果），历史列表只读展示 + 复制文本。
  - 改「单行 / 倍率」：更新会话选项；若当前是 `done` 且不在重选中且已有选区，自动对同一选区重跑一次（结果进入历史）；其它状态只影响下一次识别。
  - 现有 `snip.ocrPinResult` 自动贴图、隐私候选一键马赛克、复制、返回标注、贴图行为保留，作用于当前结果与其选区。
- **不新增设置键 / 不改 schema**：单行、倍率、连续识别均为会话级 UI 状态（overlay 窗口生命周期内保留，关 overlay 重置）；`LATEST_SCHEMA_VERSION` 仍为 10，keys 表/行数/defaults/types/catalog/mock 不变。

## 2. 契约表

### 2.1 `yilan-core::ocr`（纯逻辑）

```rust
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrOptions {
    #[serde(default)] pub languages: Option<Vec<String>>,
    #[serde(default)] pub scale: Option<u32>,        // 只允许 1 / 2
    #[serde(default)] pub single_line: Option<bool>,
}
pub struct EffectiveOcrOptions { pub languages: Vec<String>, pub scale: u32, pub single_line: bool }
impl OcrOptions { pub fn effective(&self) -> Result<EffectiveOcrOptions, OcrError>; }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Barcode { pub payload: String, pub symbology: String, pub bbox: NormRect }

pub struct OcrOutput {
    pub width: u32, pub height: u32, pub blocks: Vec<TextBlock>, pub text: String,
    #[serde(default)] pub barcodes: Vec<Barcode>,   // 新增；旧 JSON 缺省 = []
}
impl OcrOutput {
    pub fn with_barcodes(self, barcodes: Vec<Barcode>) -> Self; // 过滤空 payload
    pub fn apply_single_line(&mut self);                        // 只改 text
}
pub enum OcrError { Unsupported, Io(String), Decode(String), Failed(String), InvalidOption(String) }
```

| 字段 | 默认 | 说明 |
|---|---|---|
| `options.languages` | `["zh-Hans","en-US"]` | 去空白/空串，全空回落默认；原样交 Vision |
| `options.scale` | `1` | 仅 `1`/`2`；其它 → `InvalidOption` |
| `options.singleLine` | `false` | 只合并 `text` |
| `OcrOutput.barcodes[].payload` | — | 空 payload 丢弃 |
| `OcrOutput.barcodes[].symbology` | — | Vision 原始 symbology 字符串 |
| `OcrOutput.barcodes[].bbox` | — | 归一化左下原点（Vision 原样） |

### 2.2 `yilan-platform::ocr`

- 新增：`recognize_png_with(path, &OcrOptions) -> Result<OcrOutput, OcrError>`、`recognize_rgba_with(rgba, w, h, &OcrOptions)`。
- 保留：`recognize_png(path)`、`recognize_rgba(rgba, w, h)`（内部传默认 options，行为不变）。
- mac：同一 `VNImageRequestHandler` 跑 `VNRecognizeTextRequest` + `VNDetectBarcodesRequest`；scale=2 先解码→Lanczos3 放大 2x→重编码 PNG 再交 Vision，结果宽高仍为原图。
- 非 mac：`OcrError::Unsupported`（选项非法时先返回 `InvalidOption`）。

### 2.3 desktop `snip_ocr` 命令

- 新增可选入参 `options: Option<OcrOptionsDto>`（camelCase：`languages?` / `scale?` / `singleLine?`）；缺省 / null = 旧行为。
- 返回 `OcrResultDto` 原有字段不变（`width/height/text/blocks/candidates`），新增 `barcodes: [{ payload, symbology }]`（无条码 = `[]`）。
- `blocks` 的 `line` 不因 `singleLine` 改写；`text` 无换行。

### 2.4 UI 状态机（`ui/src/lib/snip/ocr.ts`）

```ts
export interface OcrBarcode { payload: string; symbology: string }
export interface OcrResult { ...原有字段; barcodes?: OcrBarcode[] } // 可选：旧 mock/桩缺省按 []
export interface OcrUiOptions { scale: 1 | 2; singleLine: boolean }
export interface OcrFlowState {
  open: boolean; runId: number; phase: "idle" | "running" | "done" | "error";
  result: OcrResult | null; message: string; selection: Rect | null;
  history: { id: number; result: OcrResult; selection: Rect; message: string }[];
  continuous: boolean; reselect: boolean; options: OcrUiOptions;
}
export const OCR_HISTORY_LIMIT = 8;
export type OcrFlowEvent =
  | { type: "start"; selection: Rect }
  | { type: "finish"; runId: number; result: OcrResult; message: string }
  | { type: "fail"; runId: number; message: string }
  | { type: "setOptions"; patch: Partial<OcrUiOptions> }
  | { type: "toggleContinuous" }
  | { type: "reselect" }
  | { type: "cancelReselect" }
  | { type: "close" };
export function ocrFlowInitial(): OcrFlowState;
export function ocrFlowReduce(state: OcrFlowState, event: OcrFlowEvent): OcrFlowState;
export function requestOptions(state: OcrFlowState): OcrOptions;
export function resultBarcodes(result: OcrResult | null): OcrBarcode[];
```

| 事件 | 前置 | 结果 |
|---|---|---|
| `start` | 非 running | open=true, phase=running, runId+1, result=null, selection=event.selection, reselect=false |
| `finish` | open && running && runId 匹配 | phase=done, result/message 更新, history 追加当前 run（上限 8）, reselect=continuous |
| `fail` | open && running && runId 匹配 | phase=error, result=null, reselect=false, 不追加历史 |
| `setOptions` | 任意 | 只更新 options（scale 仅 1/2） |
| `toggleContinuous` | 任意 | 翻转；`done` 时转 true → reselect=true，转 false → reselect=false |
| `reselect` | open && 非 running | reselect=true |
| `cancelReselect` | open | reselect=false |
| `close` | 任意 | open=false, phase=idle, result/message/selection/history 清空, reselect=false；**保留 options 与 continuous** |

### 2.5 UI 面板 / Overlay 交互

| 控件 / 位置 | 行为 |
|---|---|
| 「单行」切换（`aria-pressed`） | 改 `options.singleLine`；`done` 且非重选 → 同选区重跑 |
| 「1x / 2x」分段（`aria-pressed`） | 改 `options.scale`；同上重跑 |
| 「连续识别」切换（`aria-pressed`） | `toggleContinuous` |
| 「重新选择」按钮 | `reselect`；面板保持，画布解锁；提示「拖选新区域继续识别 · Esc 取消」 |
| 二维码 / 条码区 | 每条 `payload` + 「复制」→ 写入剪贴板（复用 `copyOcrBlock`） |
| 「最近识别」列表 | 每条：序号 + 文本摘要（1 行省略，纯码结果显示「N 个二维码/条码」）+「复制」；当前条目标「当前」不再重复复制按钮；最多 8 条，最新在上，多于 1 条才出现 |
| Overlay 拖选完成 | `ocr.open && ocr.reselect` 或 `entryMode === "ocr"` → `runOcr` |
| Overlay `Esc`（OCR 面板开） | `reselect` → `cancelReselect`；否则 `close`（进行中请求结果被 runId/状态守卫丢弃） |
| 请求参数 | `ocrRegion({..., options: { scale, singleLine } })`；`languages` UI 不传 |

## 3. 实现落点

### 3.1 `yilan-core`（纯逻辑）

- `crates/yilan-core/src/ocr/mod.rs`
  - `:27` `OcrOptions`（serde camelCase，字段全可选）；`:38` `EffectiveOcrOptions`；`:59` `OcrOptions::effective()`（默认语言 / 倍率 1|2 校验 / 语言去空白 / 单行默认）。
  - `:167` `Barcode { payload, symbology, bbox }`；`:199` `OcrOutput.barcodes`（`#[serde(default)]`）；`:280` `with_barcodes`（过滤空 payload）；`:290` `apply_single_line`（只改 `text`）。
  - `:214` `OcrError::InvalidOption(String)`。
- `crates/yilan-core/src/ocr/tests.rs`：`:230` 默认值、`:269` 单行合并、`:295` 旧 JSON 兼容 + 空 payload 丢弃；`:239` 附近含 camelCase 解析 / 非法倍率。

### 3.2 `yilan-platform`（Vision）

- `crates/yilan-platform/src/ocr/mod.rs`：`:27` `recognize_png_with`、`:49` `recognize_rgba_with`、`:74` `recognize_data`（选项/尺寸校验、2x 分支、单行收尾）、`:104` `upscale_png`（Lanczos3 2x，宽高输出仍原图）。原有 `recognize_png` / `recognize_rgba` 转发默认 options。
- `crates/yilan-platform/src/ocr/vision.rs`：`:17` `recognize_data` 组装 `OcrOutput + barcodes`；`:38` `run_requests`（同一 `VNImageRequestHandler` 同时 `VNRecognizeTextRequest` + `VNDetectBarcodesRequest`，语言来自 options）；`:80` `collect_blocks`；`:111` `collect_barcodes`（`payloadStringValue` 空 / 缺失丢弃，`symbology().to_string()`，`boundingBox` 归一化）。
- `crates/yilan-platform/src/ocr/unsupported.rs`：签名加 options，仍 `Err(Unsupported)`。
- `crates/yilan-platform/Cargo.toml`：`objc2-vision` features 增 `VNDetectBarcodesRequest`。
- `crates/yilan-platform/src/ocr/tests.rs`：`:29` 非法倍率在平台分派前被拒；`:158` 真机选项探针（`#[ignore]`）。

### 3.3 desktop `snip_ocr`

- `apps/yilan-desktop/src/snip/commands.rs`：`:664` `OcrResultDto`（新增 `barcodes: Vec<OcrBarcodeDto>`）、`:677` `OcrBarcodeDto`、`:685` `OcrOptionsDto`（Deserialize camelCase，全 `#[serde(default)]`）、`:694` `From<OcrOptionsDto> for yilan_core::ocr::OcrOptions`、`:759` `snip_ocr(..., options: Option<OcrOptionsDto>)`（`:781` 调 `recognize_rgba_with`；`:812` 映射 barcodes）。
- 测试：`:979` options DTO 默认值 / 映射 / 非法倍率；`:1003` 结果 DTO 旧字段 + `barcodes` 序列化。

### 3.4 UI

- `ui/src/lib/snip/ocr.ts`：`:157` `OcrOptions`、`:164` `OcrUiOptions`、`:179` `OcrFlowState`、`:196` `OCR_HISTORY_LIMIT = 8`、`:198` `ocrFlowInitial`、`:224` `ocrFlowReduce`（start/finish/fail/setOptions/toggleContinuous/reselect/cancelReselect/close）、`:296` `requestOptions`、`:301` `resultBarcodes`、`:306` `symbologyLabel`。
- `ui/src/lib/snip/ocr.test.ts`：`:111` 选项默认 / 1x|2x、`:124` start→finish + 连续解锁、`:164` 历史上限 8、`:182` 过期/关闭响应与失败、`:206` 关闭保留选项、`:223` 条码读取与旧结果兼容。
- `ui/src/lib/snip/api.ts:247`：`ocrRegion` 入参新增可选 `options?: OcrOptions`。
- `ui/src/lib/snip/Overlay.svelte`：`:168` `ocr: OcrFlowState`；`:482` `onPointerDown`（`reselect` 时忽略工具、直接框选/点窗口）；`:571` `onPointerMove`；`:639` 拖选完成触发 `runOcr`；`:888` `runOcr(targetOverride?)`（按 runId 认领结果、传 options、空结果文案含二维码）；`:991` `setOcrOptions`（done 且非重选 → 同选区重跑）；`:1000` `toggleOcrContinuous`；`:1004` `reselectOcr`；`:1128` Esc 先取消重选再关面板；`:1513` `OcrPanel` 接线。
- `ui/src/lib/snip/OcrPanel.svelte`：`:107` 选项行（单行 / 1x / 2x / 连续识别 / 重新选择）、`:162` 二维码 / 条码区、`:237` 最近识别列表；样式 `:364` / `:457` / `:594`。

## 4. 验收命令与真实输出

全部在 worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-ocr-enhance` 执行；日志与截图留档在仓库同级 `look-evidence/m164-ocr/`（不进仓库）。

| 命令 | 真实结果 |
|---|---|
| `cargo check -p yilan-core -p yilan-platform -p yilan-desktop` | exit 0（Finished dev profile 45.58s） |
| `cargo test -p yilan-core ocr` | exit 0：`29 passed; 0 failed; 0 ignored; 663 filtered out` |
| `cargo test -p yilan-platform ocr` | exit 0：`8 passed; 0 failed; 2 ignored; 92 filtered out`（2 ignored = 真机探针） |
| `cargo test -p yilan-desktop snip::commands` | exit 0：`4 passed; 0 failed; 0 ignored; 150 filtered out`（lib）；main 0 tests |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo ck` | exit 0（workspace --all-targets，16.79s） |
| `cargo lint` | exit 0（clippy workspace --all-targets -D warnings，14.69s，0 warning/error） |
| `pnpm --dir ui check` | exit 0：`svelte-check found 0 errors and 0 warnings` |
| `pnpm --dir ui test` | exit 0：`tests 131 / pass 131 / fail 0`（含 `ocr.test.ts` 9 条：5 旧 + 4 新组） |
| `pnpm --dir ui build` | exit 0：`✓ built in 970ms`（只有既有 INEFFECTIVE_DYNAMIC_IMPORT 警告） |

### 4.1 真机 Vision 探针（合成 PNG，非伪造）

- 生成物在 `look-evidence/m164-ocr/`：`qr.png`（Swift CoreImage 生成，payload `https://example.com/yilan/ocr?m164=1`）与 `text.png`（PIL 12px/9px 英文 4 行）。
- `YILAN_OCR_PNG=…/qr.png cargo test -p yilan-platform ocr_selftest_probe -- --ignored --nocapture` → exit 0：
  `text == ""`、`blocks == []`、`barcodes == [{ payload: "https://example.com/yilan/ocr?m164=1", symbology: "VNBarcodeSymbologyQR", bbox: {x:0.0323,y:0.0323,w:0.9355,h:0.9355} }]`。
- `YILAN_OCR_PNG=…/qr.png cargo test -p yilan-platform ocr_options_selftest_probe -- --ignored --nocapture` → exit 0：`base_blocks=0 scaled_blocks=0 base_has_newline=false single_has_newline=false`，条码仍识别。
- `YILAN_OCR_PNG=…/text.png cargo test -p yilan-platform ocr_options_selftest_probe -- --ignored --nocapture` → exit 0：`base_blocks=4 scaled_blocks=4 base_has_newline=true single_has_newline=false barcodes=[]`；`single_text=Invoice INV-2026 13800138000 Email: zhang.san@example.com Total: 128.50 USD tiny footnote Iine two words`（单行无换行；2x 行数 ≥ 1x，本样张两者都 4 块、未出现提升）。

### 4.2 UI 离屏预览（临时 Vite harness，测完已删；截图留档）

用同一份 `OcrPanel` 真实组件在 1280×577 视口渲染：before = 基线 `OcrPanel` + 3 块文本 + 2 隐私候选；after = 新 `OcrPanel` + 选项/二维码/隐私/2 条历史（当前结果 1 块）。`agent-browser` 实测 `getBoundingClientRect()`：

| 指标 | 改前 | 改后 |
|---|---|---|
| 面板宽 × 高 | 366 × 353.94 px | 366 × 483.36 px |
| 面板 top / bottom | 16 / 369.94 | 16 / 499.36（577 视口内，未溢出） |
| 面板 scrollH / clientH | 352 / 352 | 481 / 481（无纵向溢出） |
| 选项 chips | 0 | 4（单行 / 1x / 2x / 连续识别） |
| 二维码行 / 历史行 | 0 / 0 | 1 / 2 |
| 文本块区 clientH / scrollH | 134 / 134（3 块） | 47 / 47（当前结果 1 块） |

截图：`/Users/bsfeng/IdeaProjects/look-evidence/m164-ocr/ocr-panel-before.png`、`ocr-panel-after.png`。目读：标题/选项行/提示条/按钮/二维码/隐私/文本块/历史/页脚均无重叠、未截断；面板宽度沿用既有 340px（含 padding 366px），未换肤。

## 5. 未验证项

- **真机 Tauri 覆盖层端到端未跑**：未启动桌面 app 交互点击「重新选择 / 连续识别」拖选、未验证真实 IPC `snip_ocr` 带 options 的窗口端到端；只验证了 Rust 定向测试 + 平台真机 Vision 探针 + 临时 Vite harness 的组件渲染/几何。
- **2x 提升效果未在真实截图样本上证明**：合成 12px/9px 英文图 1x 与 2x 都识别 4 块（`4 >= 4` 满足下限），小字图 scale=2 是否提升行数仍需真实小字截图复测；`scale=2` 路径的真机调用已验证（纯色/QR/文本图均能跑通并返回原图宽高）。
- **非 macOS 未实测**：`unsupported` 分支只有单测（返回 `Unsupported`）；`recognize_rgba_with` 在非 mac 的 2x 解码分支未在非 mac 机器跑。
- **真机性能/内存**：2x 大图放大耗时与峰值内存未测量。
- **旧调用方回归**：未跑全量 `cargo test`（按纪律只跑本范围定向测试）；`--cli ocr` 未重新执行（输出结构将多 `barcodes: []`，未用真实图片验证 CLI stdout）。
- **设置页**：本轮不加设置键，设置 UI 未改。
## 6. 未做项

- 语言选择 UI（`OcrOptions.languages` 只在平台/命令层可用，本轮 OcrPanel 不加语言下拉）。
- 在线翻译 / 表格 / 公式识别（调研卡 P2，本地隐私定位不做）。
- 设置持久化（单行 / 倍率 / 连续识别默认值不写 `snip.*` 设置键；仅会话级）。
- 条码框在覆盖层上高亮 / 打码（本轮只返回 payload / symbology / bbox，UI 只做复制）。
- 剪贴板图片 OCR 入库链路、CLI `--cli ocr` 的参数/输出不变（CLI 未加 options flag；平台默认输出会多 `barcodes` 字段，`--privacy` 口径不变）。
