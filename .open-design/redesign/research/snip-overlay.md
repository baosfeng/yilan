# 截图覆盖层与贴图竞品调研（一览重设计）

> 抓取日期 2026-12-23（官网 / 官方帮助页，经本机 7890 代理 `curl`）。tree=tree-aff420acc4c5e80d · task=snip-redo。
> 来源编号见文末；凡未在所抓页面出现或只来自第三方的内容一律标「未核实」，不当事实引用。

## 1. 结论速览

1. **截图不是页面，而是「热键 → 冻结屏幕 → 框选 / 窗口吸附 → 工具条 → 复制 / 保存 / 贴图 / OCR / 长截图」的一整段屏幕内流程**。Snipaste 官网：按 F1 开始截取，按 F3 把结果贴成浮动窗口；PixPin：按 Ctrl+1 后屏幕变暗进入截图状态，选好范围后选区旁边出现工具栏；CleanShot X 把「冻结屏幕 + 十字线 + 放大镜」列为高级截取模式 [S1][P1][C1]。
2. **窗口 / 元素吸附是默认能力，不是附加模式**：Snipaste 列出 Auto detect UI elements；PixPin 把鼠标移到窗口或元素上会高亮范围，单击选中，也可以拖动框选；Xnip 窗口截图带自然阴影并支持 Shift 点选多个窗口 [S1][P1][X1]。一览按 Tab 在「窗口层 / 控件层」间切换（蓝 / 绿），并支持 Shift+点击多选区域拼合，是把这条线做成显式层级。
3. **工具条贴着选区出现，工具分组是「标注 / 样式 / 快捷动作 / 提交」**：PixPin 描述为「左侧标注工具，右侧选择接下来要做的事（贴图 / 保存 / 关闭 / 复制）」；CleanShot X 标注工具包括裁剪、像素化、四种箭头、模糊（安全 / 平滑）、聚光、序号、铅笔自动平滑、高亮智能文字大小、实心与描边矩形、直线、椭圆、文字预设、取色板、多图合并 [P1][C1]。一览的 18 工具 + 8 色 + 线宽 2/4/8 + 字号 14/18/24 + 快捷动作与之一致，另加 Aa 三档提示（图标+文字 → 仅图标+悬停 → 仅图标）。
4. **放大镜与像素级取色是专业工具的标配**：Snipaste 把 pixel-level control 与 color picker（F1 → C → F3）列为核心特性；CleanShot X 可开关十字线与放大镜；Shottr 把 TAB 取色、Shift+TAB 取文字颜色（20×20 区域里最深的像素）、C 取选区平均色写成操作技巧 [S1][C1][H1]。一览用 120 pt 镜头、8× 倍率、15×15 像素格，坐标与 HEX/RGB 跟随光标，按住 Shift 切格式。
5. **贴图（Pin）是「浮在最上层的无边框窗口」，且自带一整套变换键位**：Snipaste 官网列出缩放（滚轮或 +/-）、旋转（1/2）、翻转（3/4）、透明度（Ctrl+滚轮或 Ctrl +/-）、鼠标点击穿透、图像编辑（Space）、缩略图模式（Shift+双击）、隐藏（双击）、取色（Alt）、拖放、分组、自动备份恢复；PixPin 贴图支持拖动移动、滚轮缩放、双击关闭、Space 再标注、右键菜单、Ctrl+3 恢复刚关闭 [S1][P1]。一览贴图窗的 1–6 变换、⌃+滚轮透明度、中键重置、空格再标注、右键菜单与 ⌃⇧V 找回穿透沿用同一家族，并额外提供分组显隐 / 关闭。
6. **提交后的下一步动作是独立浮层**：CleanShot X 的 Quick Access Overlay 是截取后在屏幕角上出现的小浮层，可直接保存、复制、拖放、查看信息、重新打开刚关闭的浮层，并可调位置与自动关闭；PixPin 的贴图与长截图都提供「复制 / 保存 / 贴图」出口 [C1][P1]。一览的「快速动作卡」（打开文件 / 在 Finder 显示 / 复制路径 / 用配置 App 打开 / 关闭；Esc 关闭且不重复保存或复制）沿用这一范式，并把它放在覆盖层底部居中。
7. **长截图 / 连续 OCR / 隐私打码属于同一工具条的延伸**：CleanShot X 滚动截取支持纵向与横向并可在任意 App 使用；Shottr 长截图适用于任何可滚动内容，OCR 同时识别二维码；PixPin 长截图可手动滚轮或按 A 自动滚动，旁边实时预览 [C1][H1][P1]。一览长截图给出进行中卡片（自动 / 手动 / 向上 · 已拼 — px）与完成态（已拼接 5 段 · 1280×3200 像素），OCR 结果面板把文本块、二维码/条码、隐私候选（手机号 / 邮箱 / 银行卡）放在同一右侧浮层，并提供一键全部马赛克 + 二次确认 + ⌘Z 撤销。
8. **macOS 原生截屏是「键位基线」，不是设计上限**：Shift-Command-3 整屏、Shift-Command-4 选区（Esc 取消、拖移时按住空格移动选区）、Shift-Command-4 再按空格窗口 / 菜单（按住 Option 去阴影）、Shift-Command-5 截屏 App（计时器、保存位置、浮动缩略图、显示鼠标指针）；Control 组合键或右键缩略图可保存到剪贴板 [A1]。原生能力里没有截图后标注工具条、OCR 浮层、滚动长截图或贴图窗（详见「未核实项」对缩略图编辑深度的边界）。一览保留「冻结 → 框选 → 完成保存并复制」心智，但把选区、工具条与后续动作都做成屏幕上的独立对象，而非主面板里的一个页签。
9. **对一览的直接推论**：截图入口只走热键 / 托盘 / 截图历史浮层；主面板不再有「截图」页与吸底详情条（面板只保留最近截图与贴图管理入口的实现细节由历史浮层承接）；旧 `pin-manager` / `history-edit` 432×560 二级详情页、`toolbar` / `magnifier` / `ocr-panel` 规格陈列页全部作废，重做为桌面上的覆盖层、贴图与浮层；唯一保留的规格页是 `snip-spec` 并打 `data-demo-only`。

## 2. 形态与流程对照

| 产品（来源） | 唤醒与冻结 | 选择方式 | 工具条 / 标注 | 完成后去向 | OCR / 二维码 | 长截图 | 贴图（Pin） |
|---|---|---|---|---|---|---|---|
| **Snipaste** [S1] | F1 开始截取；官网称支持多屏与 HiDPI | 自动检测 UI 元素 + 像素级控制 + 颜色取样 | 矩形、椭圆、线条、箭头、铅笔、记号笔、文字；马赛克、高斯模糊、橡皮擦、撤销重做 | F3 贴图为置顶浮窗；剪贴板也可直接转浮窗 | 官网首页未列 OCR（未核实） | 官网首页未列（未核实） | 悬停在最上层；缩放 / 旋转 / 翻转 / 透明度 / 点击穿透 / Space 编辑 / 双击隐藏 / Alt 取色 / 拖放 / 分组 / 自动备份恢复；GIF 可逐帧跳转与设速 |
| **CleanShot X** [C1] | 区域 / 窗口 / 全屏 / 自拍延时 / 滚动；可显示十字线与放大镜、冻结屏幕 | 区域、窗口、全屏、All-In-One（可锁宽高比并记住上次选区） | 裁剪（可设比例/吸附边）、像素化（随机化更安全）、4 种箭头（含曲线）、模糊（安全/平滑）、聚光、序号、铅笔自动平滑、高亮（智能文字尺寸）、实心与描边矩形、直线、椭圆、文字 7 预设、取色板、多图合并、可继续编辑的工程文件 | Quick Access Overlay（保存 / 复制 / 拖放 / 文件信息 / 调整位置与大小 / 自动关闭 / 恢复最近关闭）；Cloud；历史最多 1 个月（可按类型筛选） | 完全在设备端 OCR，可读二维码，30+ 语言 | 纵向与横向滚动截取，任意 App | Floating Screenshots：置顶、调尺寸与透明度、方向键定位、Lock Mode 可交互下层；无「穿透后热键找回」的公开描述（未核实） |
| **Shottr** [H1] | 热键后框选；官网强调 17ms 抓取、约 165ms 显示 | 框选；⌘ 点击单色物体；A 智能选择；⌥ 预览选区调整；↑↓←→ 当尺子量尺寸 | 文字、自由绘制、高亮、聚光等；文字气泡（可多指向）；叠加图片可做前后对比 / 动图；像素化或移除敏感内容（Text 模式）；放大镜式逐像素查看；缩放快捷键 ⌘+/−、⌘1 / ⌘2 / Q / W | 指定文件夹 ⌘S 保存；可上传 S3 iCloud；合并多张截图（Add Capture）；点右上角尺寸可重采样 | 热键 + 选区即识别文字并复制，同时读二维码；Shift+TAB 取文字颜色，C 取区域平均色 | 任何 App 任何窗口的滚动截取 | Pin Screenshots：置顶无边框浮窗，适合参考图与临时存放 |
| **PixPin** [P1] | Ctrl+1 截图（屏幕变暗进入截图状态）；自定义截图与延时截图见手册目录 | 自动识别窗口 / 按钮 / 图片并高亮：单击选中，也可拖动框选；拖边缘控制点调整大小；双击即复制 | 左侧标注工具（框、箭头、文字、马赛克、序号等），右侧贴图 / 保存 / 关闭 / 复制；Ctrl+Z 撤销 | 单击或 Enter 复制；贴图；保存；贴图浮于所有窗口上层 | 快速上手页未列 OCR 结果面板细节（未核实） | 工具栏「长截图」或 L；手动滚轮逐段拼接并预览，按 A 自动滚动；可复制并关闭 / 贴图 / 保存 | Ctrl+2 贴剪贴板内容、Ctrl+T 从截图贴图；拖动移动、滚轮缩放、双击关闭；右键菜单；Ctrl+3 恢复刚关闭；Space 在贴图上显示标注工具条；支持图片 / 文本 / 颜色（官网功能页） |
| **Xnip** [X1] | 一个快捷键完成「截取并标注」；100% 离线设备端 | 窗口截取带自然 macOS 阴影；Shift 可一次选多个窗口；标注时可调整截取区域大小 | Markup / Draw / Pixelate / Steps / Highlight / Text | 未在首页详述（未核实） | 设备端快速 OCR | 网页、长对话、文档、代码的滚动截取 | Pin images：置顶浮动窗口 |
| **macOS 原生截屏** [A1] | ⇧⌘3 整屏 / ⇧⌘4 选区 / ⇧⌘4 再按空格窗口 / ⇧⌘5 截屏 App；截屏 App 可设计时器 | 十字线拖移框选；拖移时按住空格移动选区；窗口模式按住 Option 去阴影；Esc 取消；截屏 App 可显示鼠标指针 | 官网支持页未描述标注工具条（未核实；截屏后点缩略图可编辑，细节未抓取） | 默认存桌面「截屏 [日期] [时间]」；缩略图可拖放；Control 组合键或右键缩略图「保存到剪贴板」 | 官网支持页未列 OCR（未核实） | 官网支持页未列（未核实） | 官网支持页未列贴图窗（未核实） |

## 3. 键位与交互对照

| 维度 | 竞品公开口径 | 一览默认口径（CONTRACT + 本次重做） |
|---|---|---|
| 唤醒热键 | Snipaste F1 / F3；PixPin Ctrl+1 截图、Ctrl+2 贴图、Ctrl+T 贴图、Ctrl+3 恢复刚关闭、Space 再标注；Shottr ⌘S 保存、TAB / Shift+TAB 取色、⌘1 / ⌘2 / Q / W 缩放 [S1][P1][H1] | ⌃⇧S 区域 · ⌃⇧W 窗口 · ⌃⇧F 全屏 · ⌃⇧L 滚动长截图 · ⌃⇧O OCR · ⌃⇧P 贴图 · ⌃⇧V 找回穿透（设置可改 6 项） |
| 完成 / 复制 / 取消 | PixPin Enter 复制、双击选区复制、Esc 退出 [P1]；Snipaste 官网未列完整键位表（文档站点为 SPA，未核实） | Enter 完成（保存并复制）· ⌘⇧C 仅复制不保存 · Esc 取消 |
| 层级切换 | Snipaste 自动识别 UI 元素 [S1]；PixPin 窗口 / 元素自动高亮 [P1]；Xnip Shift 多选窗口 [X1] | Tab 切窗口层 ↔ 控件层（蓝 / 绿）· ⇧Tab 窗口循环 · Shift+点击多选区域，Enter 拼合，Esc 清空 |
| 标注编辑 | Snipaste 撤销重做 [S1]；CleanShot X 可继续编辑的工程文件 [C1]；Shottr Enter 裁剪 [H1] | ⌘Z 撤销 · ⌘Y 重做 · ⌘⇧Z 清空 · Delete 删选中对象 · ⌘D 复制 · ⌘] / ⌘[ 层级 · 裸字母切工具 · 选择工具下拖四角缩放、双击改字 |
| OCR | Shottr OCR + 二维码 [H1]；CleanShot X 本地 OCR + 二维码 30+ 语言 [C1] | ⌘O 对选区 / 整屏识别；结果面板：单行 / 1x·2x / 连续识别 / 重新选择、全选复制 / 贴图结果 / 返回标注、逐块与二维码复制、隐私候选一键马赛克（二次确认 + ⌘Z 撤销） |
| 长截图 | CleanShot X 纵向与横向 + 冻结屏幕 [C1]；PixPin L 进入、A 自动滚动、实时预览 [P1]；Shottr 任何可滚动内容 [H1] | ⌃⇧L 或工具条「长截图」；自动 / 手动 / 向上三模式；进行中「已拼 — px」与 Esc 停止并保留已抓段；完成「已拼接 5 段 · 1280×3200 像素」 |
| 贴图变换 | Snipaste：滚轮或 +/- 缩放、1/2 旋转、3/4 翻转、Ctrl+滚轮或 Ctrl +/- 透明度、Space 编辑、双击隐藏、Alt 取色、分组 [S1]；PixPin：滚轮缩放、双击关闭、右键菜单、Space 再标注 [P1] | 滚轮缩放 · ⌃+滚轮透明度 ±0.1 · 中键重置缩放与透明度 · 1 顺时针 / 2 逆时针 · 3 水平 / 4 垂直镜像 · 5 灰度 / 6 反色 · 双击关闭 · 右键菜单 · 空格再标注 · ⌃⇧V 找回穿透 |
| 贴图再标注 | Snipaste Space 图像编辑 [S1]；PixPin Space 显示标注工具条 [P1]；CleanShot X Lock Mode 可交互下层 [C1] | 空格进入覆盖层再标注：顶部 chip「贴图再标注 · 完成写回贴图」/ 历史「保存为新条目」；工具条只保留贴纸 / 撤销 / 重做 / 清空 / 取消 / 保存 / 完成，隐藏长截图 / 识别 / 上传与仅复制（生产 pinEdit 口径） |
| 提交后 | CleanShot X Quick Access Overlay（保存 / 复制 / 拖放 / 自动关闭）[C1] | 快速动作卡：截图已保存 + 路径 + 打开文件 / 在 Finder 显示 / 复制路径 / 用配置 App 打开 / 关闭；Esc 关闭且不重复保存或复制；可带取色提示「已复制 #0A84FF 到剪贴板，可直接粘贴」 |

## 4. 一览的取舍（建议，不是竞品事实）

### 4.1 保留（与竞品一致的成熟范式）
- **屏幕内闭环**：热键唤起即全屏冻结；选区、尺寸标签、放大镜、窗口 / 控件高亮、工具条、OCR 面板、滚动卡片、拼合栏、倒计时、快速动作卡都长在桌面上，全部 absolute 在 1280×800 的 `.rd-snip.snip-free` 画布里。
- **一个主强调色 #0A84FF 只给选中 / 主操作**；窗口层蓝、控件层绿 #30D158；HUD 在浅 / 深主题下都是深色悬浮 chrome（`--hud-*` 局部 token）；覆盖层文字最小 11px、可点区 ≥28px（关键 32px）。
- **工具条结构**：18 工具 + Aa 提示档 → 8 色 / 线宽 2·4·8 / 字号 14·18·24 → 快捷动作（贴纸 / 长截图 / 识别 / 上传）+ 撤销 / 重做 / 清空 → 上下文选项行（箭头三式、聚光羽化 0/16/40、水印 Yilan / 15·30·50% / 九宫格、选择对象复制·上移·下移·删除、裁剪提示、平滑）→ 取消 / 仅复制 / 完成。
- **贴图窗口无 chrome**：只有图片 / 颜色 / 文本 / 文件本体与悬停标签；右键菜单分组（复制来源文本、贴图再标注、点击穿透、缩放与透明度、变换与滤镜、分组、关闭贴图），不做右侧说明栏。

### 4.2 借鉴并强化（一览已有功能的口径细化）
- **穿透可找回**：点击穿透中给橙色提示「点击穿透中 · 右键找回」，并固定 ⌃⇧V 找回穿透 / 恢复最近关闭的 1 张；穿透时透明度上限降到 50%（竞品公开描述里 Snipaste 只写 click-through，PixPin 写 Ctrl+3 恢复刚关闭，未描述穿透找回，标未核实 → 作为一览取舍而非竞品事实）。
- **OCR 隐私候选块级马赛克**：先「全部马赛克（3）」→ 二次确认「确认对 3 个候选块应用马赛克？」→「已应用马赛克 · 可撤销（⌘Z）」；这是竞品公开页面未描述的增强（CleanShot / Shottr 只写文字识别 / 二维码），属于一览本地 Vision 的差异化。
- **历史浮层而非主面板详情页**：托盘「截图历史…」打开屏幕浮层，最近 20 张一行显示缩略图、时间、尺寸、模式、输出增强预设、标注数、缺失标签（原图缺失 / 成品缺失 / 无标注文件）；继续标注、多选合并（勾选 2 张 → 布局竖排 / 横排 / 2 列、间距、背景色、合并为新条目）、⋯ 更多（复制 / Finder / 旋转 90° / 缩放比例另存 / 删除）、输出增强 5 预设、命名模板 `Snipaste_{date}_{time}`、延时截图 3/5/10 秒、贴图管理入口；含空态「还没有截图」。
- **延迟截图倒计时**：大数字 + 「延时截图 · 现在可以打开菜单 / 悬浮层」+「倒计时结束后自动抓屏」，3 / 5 / 10 秒三档；对应 macOS 原生截屏 App 的计时器选项与 PixPin 延时截图。

### 4.3 不做 / 延后
- 不做 Cloud 上传链接管理、团队评论、截图翻译、文档 / Excel / LaTeX 识别（CleanShot Cloud、PixPin Pro 功能，不在本版范围）。
- 不做录屏 / GIF、连拍、点击高亮、按键显示（CleanShot / PixPin 的录屏域，与本次截图覆盖层重做无关）。
- 不把主面板「截图」页保留成入口：历史与贴图管理改由托盘 / 历史浮层 / 贴图管理浮层承载（面板内的实现细节由 leader 同步旧页作废）。
- 不引入新的视觉风格：沿用 `src/tokens.css` 与 M17–M20 材质、圆角、字阶；覆盖层 HUD 仅使用既有 `--hud-*` 深色 chrome 口径。

## 5. 来源

- [S1] Snipaste 官网：<https://www.snipaste.com/>（下载 / 特性 / 贴图操作列表；抓取 2026-12-23）
- [P1] PixPin 使用手册 · 快速上手：<https://pixpin.cn/docs/getting-started/quick-start>（抓取 2026-12-23；另参考 PixPin 官网功能页对 Pin to Screen 的描述）
- [C1] CleanShot X · All Features：<https://cleanshot.com/features>（Annotate / Background / Quick Access Overlay / Screenshots / Scrolling capture / Floating Screenshots / OCR / All-In-One Mode / Capture history；抓取 2026-12-23）
- [H1] Shottr 官网：<https://shottr.cc/>（功能列表与 Tips and Tricks：缩放键位、TAB / Shift+TAB / C 取色、Enter 裁剪、智能选择等；抓取 2026-12-23）
- [X1] Xnip 官网：<https://xnipapp.com/>（One Shortcut, Scrolling Capture, Window Capture, Annotation, Text Recognition, Pin Images；抓取 2026-12-23）
- [A1] Apple 支持 · 在 Mac 上截屏：<https://support.apple.com/zh-cn/102646>（抓取 2026-12-23）

## 6. 未核实项（不要当事实引用）

1. **Snipaste 详细键位表**：`docs.snipaste.com` 是 docsify 单页应用，抓取到的 HTML 只有壳（约 5.8KB，无正文）；本报告只采信官网首页可见的 F1 / F3 / C / 1–4 / Space / Alt / 双击 / Shift+双击等口径，其余键位（如 Esc / Enter / Tab 细节）未核实，一览的 ⌃⇧S 等默认热键来自项目自身设置契约而非 Snipaste。
2. **CleanShot X 默认热键**：官网 All Features 页未给出具体键位，仅描述功能；本报告不引用第三方文章的键位口径。
3. **CleanShot X 穿透后找回**：公开功能页只描述 Lock Mode「与下层应用交互」，未描述点击穿透后的热键找回；未核实。
4. **PixPin 的 OCR 结果面板与隐私打码细节**：快速上手页只列文字识别入口与快捷键，未展开结果面板；贴图设置细节（如穿透透明度上限）来自项目内既有调研 `docs/41-M20-手感调研.md` 的转述，本次未从官网独立核实。
5. **Shottr 的 OCR 语言数量、贴图快捷键细节**：官网只写「OCR 同时读二维码」「Pin Screenshots 置顶无边框」，未列具体键位表。
6. **Xnip 的 OCR 语言、历史记录、完成后的动作**：官网首页未描述，未核实。
7. **macOS 原生截屏的缩略图编辑深度**：Apple 支持页只说点按缩略图以编辑截屏、拖移缩略图，未描述标注工具清单或 OCR；未核实。
8. **各产品空态界面与首次使用引导**：官网页面未展示，未核实。

## 7. 对本次原型实现的映射

| 原型 id | 形态 | 对应生产文件（口径） |
|---|---|---|
| `overlay-select` | 全屏冻结暗幕 + 框选 / 窗口悬停 / Tab 切层 + 放大镜 + 顶部提示 | `ui/src/lib/snip/Overlay.svelte`、`Magnifier.svelte`、`magnifier.ts`、`targets.ts` |
| `overlay-window` | 窗口（蓝） / 控件（绿）吸附高亮 + 应用名 / 窗口名标签 + 尺寸预览，点击即选 | `Overlay.svelte`（targetLayer / hoverControl / layerStatus）、`targets.ts` |
| `overlay-annotate` | 选区 + 已画标注 + 18 工具条（颜色 / 线宽 / 字号 / 快捷动作 / 撤销重做清空 / 取消·仅复制·完成）+ 选择工具对象操作条 | `Toolbar.svelte`、`Overlay.svelte`、`tools.ts`、`keys.ts`、`annotations.ts` |
| `overlay-options` | 箭头三式 / 聚光羽化 / 水印（文字·透明度·九宫格）/ 选择·裁剪操作 / Aa 三档提示 | `Toolbar.svelte`、`tools.ts`（ARROW_STYLES / SPOTLIGHT_FEATHERS / WATERMARK_OPACITIES / WATERMARK_ANCHORS / HINT_TIERS） |
| `overlay-text` | 选区内 inline 文本输入（可输入「登录入口改到这里」）+ 气泡 + 序号自动递增 + 字号 / 颜色切换 | `Overlay.svelte`（textEdit / submitText）、`Toolbar.svelte`（FONT_SIZES / COLORS） |
| `overlay-ocr-flow` | 选区 + 识别中 / 结果 / 连续识别 / 失败状态切换 + 连续识别提示 | `Overlay.svelte`（ocrFlowReduce）、`ocr.ts`（OcrFlowState / continuous / reselect） |
| `ocr-panel` | 左侧选区文档 + 右侧真实 OCR 浮层：5 文本块 / 620×402 / 1 二维码 / 3 隐私候选 + 工具 / 动作 / 复制 / 马赛克确认与撤销 / 最近识别 | `OcrPanel.svelte`、`ocr.ts`、`Overlay.svelte` |
| `overlay-scroll` | 滚动长截图进行中（自动 / 手动 / 向上 · 已拼 — px）与完成态（5 段 · 1280×3200） | `Overlay.svelte`（scroll card）、`SnipPage.svelte` / `outputTools.ts`（历史条目） |
| `overlay-multi` | Shift+点击多区域 1/2/3 + 拼合截图 / 清空 | `Overlay.svelte`（multiRegions / captureMulti）、`multi.rs` |
| `overlay-delay` | 倒计时大数字 3 + 3/5/10 秒切换 + 「现在可以打开菜单 / 悬浮层」 | `Overlay.svelte`（countdown）、`SnipPage.svelte`（DELAY_SECONDS） |
| `overlay-quick` | 提交后快速动作卡 + 路径 + 打开文件 / Finder / 复制路径 / 配置 App / 关闭 + 取色提示 | `Overlay.svelte`（quick-card）、`quickActions.ts` |
| `overlay-pin-edit` | 贴图再标注 / 历史重新标注 chip + pinEdit 工具条 + 写回 / 新条目反馈 | `Overlay.svelte`（pinEdit / historyEdit）、`Toolbar.svelte`（pinEdit 隐藏会话级动作） |
| `pin-window` | 桌面上的图片 / 颜色（点击穿透中）/ 文本 / 文件贴图 + 右键菜单 + 空格再标注 + 滚轮缩放 / 透明度 | `pin_window.rs`、`pin.rs`、`pin_store.rs`、`pin_actions.rs` |
| `pin-menu` | 贴图右键菜单与快捷键（⌘⇧C、空格、点击穿透、透明度 ±0.1、重置、1–6 变换、分组、⌃⇧V 找回） | `pin_window.rs`、`pin_image.rs`、`pin_actions.rs`、`hotkey.rs` |
| `history-gallery` | 托盘「截图历史…」屏幕浮层：20 条列表 + 继续标注 + 多选合并 + ⋯ 菜单 + 输出增强 5 预设 + 命名模板 + 延时 3/5/10 秒 + 贴图管理入口 + 空态 | `SnipPage.svelte`、`page.ts`（PRESET_OPTIONS / 命名模板）、`outputTools.ts`、`history_store.rs` |
| `pin-manager` | 贴图管理浮层：全部隐藏 / 恢复显示 + #1 图片 / #2 颜色（穿透）/ #3 文本（已隐藏）+ 分组 / 位置 / 尺寸 / 透明度 + 显示 / 穿透 / 关闭 + 空态 | `pin_window.rs`（allPins / pinAct）、`pin_store.rs`、`SnipPage.svelte`（pin 区） |
| `snip-spec` | 唯一交互规格速查页（`data-demo-only`）：热键、键位、18 工具、放大镜、尺寸与交互口径、演示隔离说明 | 汇总 `tools.ts`、`keys.ts`、`ocr.ts`、各 Svelte 口径 |

