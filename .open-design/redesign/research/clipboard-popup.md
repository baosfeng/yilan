# 剪贴板弹出条竞品调研（一览重设计）

> 抓取日期 2026-12-22（官网 / 官方帮助 / 官方仓库 README，经本机 7890 代理）。tree=tree-02e8df23afef6764 · task=research。
> 参考截图：[Pesty 底部条动图](shots/pesty-strip.gif)、[Paste 官网主视觉](shots/paste-og.png)、[PasteNow 快捷键流程](shots/pastenow-full-keyboard-control.png)、[PasteNow 预览](shots/pastenow-preview-and-edit.png)、[PasteNow Smart List](shots/pastenow-smart-list.png)。来源编号见文末；未核实项标「未核实」。

## 1. 结论速览

1. **「屏幕底部弹出的剪贴板条」是成熟范式**：Paste 官方原话是 “The Paste window sits as a bar across the bottom of your screen”，左右方向键或滚轮/触摸板切换，Return 把选中项插入前台 App 光标处 [P1]；Pesty 是「全宽半透明条从激活屏幕底部滑出」[E1]；Clipbara 是「面板从屏幕底部滑入，且不抢当前 App 焦点」[B1]。三者都是横向卡片条，不是面板内列表。
2. **一行横排 + 卡片内联摘要，没有「吸底详情条」**：Paste 每张卡片自带预览/来源 App/时间，全文和图片靠 Space（Quick Look）或选中预览 [P1][P9]；Pesty 卡片自带头部来源色带、时间、字符数、快粘数字角标 [E1][E2]；PasteNow 也把大预览做成 Space/左侧独立预览，而不是常驻详情区 [N4]。
3. **Return = 直接粘贴，但必须有「无辅助功能权限」的降级**：Paste 无权限时 Return/双击退化为「复制到剪贴板，再手动粘贴」[P1]；Pesty 的直装/Homebrew 版首次粘贴要辅助功能，Mac App Store 沙盒版无权限，只复制并把焦点还给原 App [E1]；Clipbara 默认只放回剪贴板、由用户再按 ⌘V，只有打开 Settings › Pasting › Paste into the Active App 才需要辅助功能 [B1]；Maccy 粘贴要打开 “Paste automatically” + Accessibility [M1]。
4. **纯文本与「仅复制」都靠修饰键区分，且各产品默认不一致**：Paste 是 ⇧Return（纯文本），⌘C 仅复制，⌘1–9 快粘、⌘⇧1–9 纯文本快粘，修饰键可在设置里换成任意单键 [P2][P6][P7]；Maccy 是 Enter 复制、⌥Enter 粘贴、⌥⇧Enter 无格式粘贴 [M1]；Pesty 是 ⇧+数字纯文本 [E1]；Copy’em 是按住 ⌥ 粘贴为纯文本 [K1]。一览需要固定一套并写在页脚。
5. **收藏/集合的三种主流做法**：Paste 的 Pinboards 是带名字/颜色的集合，pin 不脱离历史、每项只属一个 board、⌘←/→ 切换，另有可锁定的 Pinboard [P4]；Pesty/Clipbara 的 Pinboard 直接做成条顶 tab（Clipbara ⌘1–9 切 History/Pinboard）[B1]；Maccy 是 ⌥P 置顶（置顶项被移到顶部并给一个永久快捷键）[M1]。Raycast 用 ⌘. 单条 pin [R1]；Flycut 用 f/F 切收藏夹与收藏 [F1]。
6. **所有竞品都是「唤起即输入、输入即筛」，没有二级搜索页**：Paste 输入即搜（⌘F 再聚焦），筛选 Type/App/Pinboard/Date/Device 以内联 chip 显示在搜索框里，可叠加，还支持图内文字 [P3]；Raycast 按名称搜、⌘P 按类型过滤、OCR 提取图内文字 [R1]；Pesty 类型 chips 与搜索/Pinboard 叠加，⌘⇧F 循环 [E1]；CopyQ、Copy’em、PasteNow（手册未细述）均为输入即滤 [C1][K1]。
7. **其他形态的快捷键值得借鉴，形态不要照抄**：Maccy 菜单栏弹出 [M1]、Alfred 默认关闭的 Clipboard Viewer [A1]、Raycast 命令窗口 [R1]、CopyQ 独立主窗口/托盘菜单 [C1]、Copy’em 可开在鼠标处或固定位置的浮窗 [K1]、Clipy 菜单栏下拉菜单 [Y1]、Flycut 屏幕中部半透明 Bezel [F1]、Windows Win+V 系统面板 [W1]。它们贡献的是 ⌘1–9、Space、⌘E、Delete、Esc 分层、数字键直选等键盘约定。
8. **首次使用与空态是普遍空白**：只有 Paste（首启 setup 选打开方式/历史时长/集成）[P1]、Alfred（默认禁用，需启用 + 授权）[A1]、Win+V（首次按 Win+V 后点 Turn on）[W1]、Pesty / Clipbara（首粘的权限/默认行为说明）[E1][B1] 有交代；几乎没有产品公开描述「无历史 / 搜索无结果」的空态——一览应把它做成明确的引导与出口。

## 2. 竞品对照

### 2.1 形态、唤出、导航、搜索与回车动作

| 产品（来源） | 唤出热键 · 位置/形态 | 导航 | 搜索 · 筛选 | 回车动作 · 权限 |
|---|---|---|---|---|
| **Paste**（macOS）[P1][P2][P3][P9] | ⇧⌘V 或菜单栏图标；屏幕底部横条（bar across the bottom）；多屏在正在工作的屏打开，无固定屏设置；可拖顶边调高，变矮自动进 Compact Mode | ←→ 或滚轮/触摸板；⌘↑/⌘↓ 首/尾；⇧←→ 扩展选择；⌘A 全选；⌘1–9 快粘（⌘⇧1–9 纯文本）；Tab 在搜索框与结果间切换 | 输入即搜（⌘F 再次聚焦）；索引标题/内容/元数据 + 图内文字 OCR；筛选 Type、App、Pinboard、Date、Device 可叠加；搜索排除锁定 Pinboard | Return/双击/拖拽 = 粘贴到当前 App 光标处（需辅助功能）；无权限时 Return/双击退化为复制到剪贴板；⇧Return = 纯文本粘贴；⌘C = 复制；拖动顶边可调高度 |
| **PasteNow**（macOS/iOS）[N1][N2][N3][N4] | 官网流程图：⌘⇧V 激活 → ↑/↓ 选 → Enter 粘贴；垂直列表浮窗（Simple / Rich / Grid 三视图），非底部条；支持拖放、双击插入光标位置 | ↑/↓ 选择（官网图）；全键盘可定制；双击/拖拽粘贴；Space 预览；右键编辑 | 官网与手册未描述搜索细节（未核实）；Smart List 按 App / 创建日期 / 内容类型 / 包含文本自动分类 | Enter 粘贴（官网图）；双击或拖拽插入光标位置；有「How to Paste Text Without Format」专页（细节未读，未核实）；权限未提及 |
| **Maccy**（macOS，开源）[M1] | ⇧⌘C 或点菜单栏图标弹出列表（非底部条）；窗口位置/弹出位置设置见未核实项 | 直接打字；Enter、点击或 ⌘n = 复制；⌥Enter、⌥点击或 ⌥n = 粘贴；⌥⇧Enter = 无格式粘贴；⌥⌫ 删除；⌥P 置顶；工具提示显示全文 | 输入即搜（README：Type what you want to find） | Enter = 放回剪贴板（不注入）；⌥Enter = 粘贴到前台 App，需 Preferences 打开 Paste automatically + 辅助功能；⌥⇧Enter = 无格式粘贴；⇧⌘C 唤起 |
| **Raycast Clipboard History**（macOS）[R1] | Root Search 里的 Clipboard History 命令，可设 alias / 热键；Raycast 命令窗口内列表（非底部条，窗口位置属 Raycast 全局行为，未核实） | ↵ 粘贴；⌘K 打开 Action Panel；⌘P 按类型过滤；⌘↵ 仅复制；⌘. pin；⌘X 删除；⇧⌘X 批量删；⌘E 重命名（↑↓ 导航属 Raycast 通用交互，本页未逐条写） | 按名称/内容搜索；⌘P 过滤 Text、Images、Files、Links、Emails、Colors；OCR 图内文字可搜；QR 取文字 | ↵ = 粘贴到活动输入框（主操作可在命令设置改为 Paste to Active App 或 Copy to Clipboard）；⌘↵ = Copy to Clipboard；支持 Paste as Plain Text、Paste as PNG；权限细节未在本页描述（未核实） |
| **Alfred Clipboard History**（macOS，Powerpack）[A1] | 自定义热键/关键词弹出 Clipboard Viewer（Alfred 浮层内的历史列表，非底部条）；功能默认关闭 | 输入词/短语过滤；↩ 粘贴到最前 App；⌘C 复制；fn⌫ 删单条；clear 关键词清空（5 分钟/15 分钟/全部）；⌘S 存片段 | 输入任意词或短语即筛 | ↩ = 粘贴到前台 App（Advanced 里 auto-paste 默认开）；⌘C = 复制到剪贴板；需先在 Preferences › Features › Clipboard 启用并授予辅助功能权限 |
| **CopyQ**（Win/macOS/Linux，开源）[C1][C2] | 托盘图标/主窗口/可配全局热键显示隐藏窗口或弹出托盘菜单；独立应用窗口，非底部条 | ↑↓/PgUp/PgDn/Home/End 列表导航；←→ 或 Ctrl+Tab 切 tab；Ctrl+1–9 切 tab；F2 编辑、Ctrl+E 外部编辑、F5 动作对话框、Delete；Esc 取消搜索/隐藏 | 主窗口与托盘菜单内输入即筛（子串包含，如输入 Example）；Enter 复制首个匹配；更复杂的过滤走脚本命令（面向高级） | Enter = 放回剪贴板；默认同时回到原窗口自动粘贴（Paste to current window，可关）；托盘菜单选中项仅复制到剪贴板 |
| **Windows Win+V**（Win10/11）[W1] | Win+V 打开剪贴板历史面板（位置在屏幕右下角上方；官方支持页未描述位置，未核实）；首次按 Win+V 后点 Turn on | 官方支持页未列键盘导航（未核实）；条目 ⋯ 菜单可删除、置顶 | 官方支持页未提搜索（未核实） | 面板中选条目即粘贴到当前应用；上限 25 条、单条 4 MB，支持文本/HTML/Bitmap；清除全部保留 pinned；重启后未置顶项清空 |
| **Pesty**（macOS，开源）[E1][E2] | 默认 ⌘⇧V（可配）；全宽半透明条从激活屏幕底部滑出；卡片按来源 App 色带、脚部字符数与快粘数字；条下方一行类型 chips；菜单栏常驻 | ←→↑↓ 移动；⇧←→（或 ⇧/⌘ 点击）扩展多选；⌘1–9 快粘（+纯文本修饰键，默认 ⇧）；⌘C 复制；⌫（搜索为空）/⌘⌫ 删除；Esc：清选择→清搜索→清筛选→关闭；⌘⇧F 循环类型；⌘⇧P 暂停；⌘⇧S 设置 | 输入即筛；类型 chips（文本/富文本/链接/图片/文件/颜色）与搜索、Pinboard 叠加 | Return = 直接粘贴进原来那个 App（多选文本换行拼接，图片/混合逐条粘贴）；直装/Homebrew 首次粘贴请求辅助功能；Mac App Store 沙盒版无需权限，只复制并回焦，用户自按 ⌘V |
| **Clipbara**（macOS/iOS 伴侣）[B1] | ⌘⇧V；面板从屏幕底部滑入，不抢当前 App 焦点；可隐藏菜单栏图标、可设无动画打开 | 打字搜索或 ←→；Space 开/关 Quick Look；⌘E 编辑文本；Delete 删除（在 Pinboard 内只从该板删）；⌘Z 恢复；⌘1–9 切 History 与 Pinboards；⌘, 设置；Esc：清搜索→后退→关闭；⌘⇧⌫ 清未 pin；粘贴时按 ⇧ 临时纯文本；右键重命名/编辑/移入 Pinboard/删除；拖动 Pinboard 标签排序 | 按内容或标题搜索，带类型与日期过滤 | 单击或 Return = 放回剪贴板并关闭面板，用户再按 ⌘V；在 Settings › Pasting 打开 Paste into the Active App 后才自动按 ⌘V（需要辅助功能）；Clip Queue 用 ⌘V 按序粘贴且不需要权限 |
| **Copy’em**（macOS）[K1][K2] | 点菜单栏图标或按自定义快捷键唤出浮动窗口；窗口可开在鼠标处或固定位置（非底部条）；可自动关闭或保持常开 | 点击条目或输入数字键粘贴；窗口内最多 36 个本地粘贴快捷键（0–9、a–z）；Space 或 ← 打开大预览，再按 Space/→ 关闭；列表间滑动或快捷键切换；⌥ 纯文本；批量选择后 Enter | 输入即搜；按来源 App 与内容类型过滤；可搜全部或仅当前列表；条目可命名且名字可搜；可选自动聚焦/自动清空 | 点击/数字键/Enter（批量粘贴）直接粘到最前 App；辅助功能权限需开启（FAQ）；⌥ 粘贴为纯文本；T 按钮进入持续纯文本模式 |
| **Clipy**（macOS，开源）[Y1] | 菜单栏 app；主菜单 ⇧⌘V、历史 ⌃⌘V、片段 ⇧⌘B、设置 ⌃⌥⇧⌘V（均为默认，可改）；菜单栏下拉菜单 | README 未列（未核实） | README 未列（未核实） | README 未列（未核实） |
| **Flycut**（macOS，开源）[F1] | ⇧⌘V 或菜单栏图标；Bezel = 出现在屏幕中部的半透明框（非底部条） | ⌘+↑/↓（或左右）：↓/→ 更旧、↑/← 更新（Sticky Bezel 可免按 ⌘）；1–9、0 跳到第 n 项；Home/End/PgUp/PgDn；Return 粘贴并关；Esc 关且保留位置；Fn-Return 移到最前；Backspace/Delete 删除并关；f 切主历史/收藏；F 收藏并移出主历史 | 未提搜索（README 未列） | Return = 粘贴当前显示项并关闭 Bezel；无权限说明（未核实） |

### 2.2 收藏/集合、快捷动作、预览、隐私与首次使用

| 产品 | 收藏 / pin / 集合 / 标签 | 快捷动作 | 预览（文本/图片/文件） | 隐私 / 锁定 | 首次使用 / 空态 |
|---|---|---|---|---|---|
| **Paste** [P1][P2][P4][P5][P6][P8] | Pinboards：命名 + 颜色，可分享、可锁定，拖拽排序；pin 不离开历史；每项同时只属一个 board；⌘←/→ 切 board，⇧⌘N 新建；⌘A/⇧ 点击多选后右键 Pin | Space Quick Look；⌘E 编辑、⌘R 重命名、⌘N 新建文本、⌘O 打开链接/文件、Delete、⌘Z 撤销、⌘T 暂停；右键 Paste as Plain Text；Paste Stack（⇧⌘C 激活，⌘V 逐条粘，⌥⌘V 一次粘完，可 Reverse Order）；图片可旋转/OCR；链接内置浏览器预览 | 卡片内联预览；Space Quick Look 看文本、图片、PDF、链接；选中项出现预览，可在预览里直接编辑 | 默认规则忽略密码/敏感 App；锁定 Pinboard 不参与搜索，删除锁定 board 会删其全部内容；iCloud 跨设备；本地处理 | 首次启动有简短 setup：选择打开方式、历史容量、与 macOS/其它 App 的集成；空态未描述 |
| **PasteNow** [N1][N2][N3][N4][N5][N6][N7] | Normal List 手动列表（片段可加入普通列表）；Smart List 动态筛选（按 App、日期、类型、包含文本）；iCloud 同步；pin / 锁定未提及（未核实） | 双击/拖拽粘贴；Space 预览；右键 Edit Text / Edit Image；列表 + 新建列表/智能列表 | Space 打开预览（文本/代码全文，图片较大缩略图）；预览/编辑页显示左侧大图 + 右侧列表 + 右键菜单（Edit Text / Add Title / Add to List）[N4] | 按 App 排除 + 其他规则（默认忽略来自 iOS 的数据、Concealed、Auto Generated）；更细的锁定未提及 | 免费试用（Notion 页面顶栏）；空态未描述 |
| **Maccy** [M1] | ⌥P 置顶（置顶项移到顶部并获得随机但永久的快捷键），再按取消；无集合/片段；⌥⌘⌫ 清空未置顶，⇧⌥⌘⌫ 含置顶 | ⌥⌫ 删除；等待片刻 tooltip 显示全文；可设「Paste automatically」；⌥ 点击菜单栏图标禁用监听，⌥⇧ 点击忽略下一次复制；Preferences 可设粘贴行为 | 等 2 秒 tooltip 看全文（无独立图片预览描述） | 默认忽略 Transient / Concealed / AutoGenerated 类型以及 1Password、KeeWeb 等自定义类型；可忽略 Universal Clipboard 来源；本地存储 | 无描述；空态未描述 |
| **Raycast** [R1] | Pin Entry（⌘.）置顶；无集合；可「Save as Snippet」把条目存为 Raycast Snippet；Renaming（⌘E / Ctrl E） | Paste as Plain Text、Paste as PNG、Copy to Clipboard（⌘↵）、Share…、Copy Text from Image（OCR）、Copy Text from QR Code、Send to AI Chat、Edit Content、Save as Snippet、Delete（⌘X）、按时间窗口批量删（⇧⌘X） | 链接可显示社交卡片图/favicon（设置项）；OCR/QR 取文字；其余图片预览未在本页详述（未核实） | Disabled Applications 默认含密码管理器等；保留 1 天–无限（长档 Pro）；Universal Clipboard 选择；本地 | 设置顶部开关启停；空态未描述 |
| **Alfred** [A1] | 历史内无 pin；⌘S 把文本 clip 存为 Snippet，Snippets 为独立功能（自动展开）；无标签/集合 | Clipboard Merging（⌘CC 快速双击 C 追加到上次文本）；自动粘贴开关；最大 clip 大小限制；历史类型与保留时长（24h / 7d / 1m / 3m）；clear 关键词分级清理 | 帮助页未描述（未核实） | 默认忽略常见密码 App 与 Concealed 数据，可拖 App 进 Ignore Apps；历史类型可选（隐私默认关闭整个功能） | 默认关闭，需 Preferences › Features › Clipboard 启用并授予辅助功能；空态未描述 |
| **CopyQ** [C3][C4][C5] | Pin（固定当前行，不被新项挤走、不被历史上限淘汰；灰条标记；需先 unpin 才能删）；Tabs 多标签集合（可树形分组、拖拽/命令移动条目）；Tags 按正则自动匹配的小图标/短文本（右上角，可配样式） | F2 编辑、Ctrl+E 外部编辑器、F5 动作对话框、Delete；Ctrl+T/Ctrl+W 新建/删除 tab；Ctrl+↑/↓ 移动条目；托盘菜单数字键选条目；命令/脚本可自动整理（如把图片移到 Images tab） | 支持存储/浏览图片；预览细节未核实 | Password Protection、Secret Clipboard Data、忽略指定窗口/文本的规则（文档有独立章节）；本地 | 启动后托盘/主窗口；空态未描述 |
| **Windows Win+V** [W1] | Pin 置顶：pinned 项重启后保留、Clear all 不删；无集合/标签 | 条目 ⋯ › Delete 删除；同步到 Microsoft 账户（自动/手动）；清除全部（保留 pinned）；设置里清设备+云端历史 | 官方支持页只说明支持文本/HTML/Bitmap；预览未描述 | 无锁定描述；同步绑定 Microsoft 账户 | 首次 Win+V 后点 Turn on；空态未描述 |
| **Pesty** [E1][E2] | Pinboards：命名 + 颜色标签的集合，永不过期；iCloud Drive 可选同步；无独立片段/标签/锁定描述 | ←→↑↓、多选、⌘C、删除、Esc 栈、⌘⇧F 循环类型、⌘⇧P 暂停监听、⌘⇧S 设置；无 Quick Look/编辑描述 | 卡片内联：来源色带 + App 图标 + 类型 + 时间 + 预览 + 字符数 + 快粘数字；无大预览描述（未核实） | 忽略密码管理器标记为 concealed 的剪贴项；历史文件权限 0600；本地存储、无服务器 | 首次粘贴：直装版请求辅助功能（设置→Permissions 可改）；MAS 版只复制+回焦；空态未描述 |
| **Clipbara** [B1] | Pinboards（可把条目移入/在板间移动；拖动 tab 排序）；History 与 Pinboards 用 ⌘1–9 切换；Clip Queue 顺序粘贴；无锁定描述 | Space Quick Look、⌘E 编辑、Delete 删除、⌘Z 恢复、⌘⇧⌫ 清未 pin、⇧ 临时纯文本、右键改名/编辑/移动/删除、⌘, 设置、JSON 导入导出、clipbara:// URL、排除 App、历史按数量/年龄限制 | Space 开/关 Quick Look（鼠标指针下或选中项）；⌘E 文本编辑 | 默认只复制不改剪贴板；排除 App；iCloud 同步（App Store 版，默认关，私人库）；无账号/无服务器/无统计；辅助功能只在开启自动粘贴时请求 | 无描述；空态未描述 |
| **Copy’em** [K1][K2] | 收藏星标；收藏夹按「列表（topics）」分组，数量不限可拖拽排序；Auto-Star 自动把新项收进当前列表；未收藏默认保留最近 1000 条，可改或退出时清；每列表可独立排序（创建/最近使用/粘贴频率） | 本地 36 个粘贴快捷键（0–9、a–z，窗口内）；可配全局快捷键粘贴指定项；T 纯文本模式与文本变换（大小写/去空白）；⌥ 单次纯文本；批量粘贴；图片/文本当文件贴；导出/导入；iCloud 同步；去重；暂停/恢复采集；粘贴后关闭窗口可配；可粘贴到虚拟机里的应用 | Space 或 ← 打开大号、可调整的 popover 预览（Space/→ 关闭） | 按 App 排除；忽略 TextExpander/TypeItForMe 临时剪贴板；数据在用户自己的 iCloud；辅助功能用于粘贴 | 无描述；空态未描述 |
| **Clipy** [Y1] | 片段（Snippets）与历史分开，⇧⌘B 直接打开片段菜单；其余未列（未核实） | README 未列（未核实） | 未列（未核实） | 未列（未核实） | 未列（未核实） |
| **Flycut** [F1] | 主历史外有收藏夹（favorites store）：f 在两者间切换，F 把当前项存进收藏并移出主历史；收藏夹 Bezel 为黄色底 | s/S 把当前项存到桌面文件（S 同时删）；Option 点菜单图标暂停/恢复跟踪；菜单内清空全部、合并全部 | 无（Bezel 单项显示） | 无隐藏类型规则描述；靠手动暂停跟踪处理敏感复制 | 无描述；空态未描述 |

**未核实项（不要当事实引用）**：① Win+V 面板位置（右下角）与键盘导航细节——微软支持页只讲功能；② Maccy 现行版是否支持光标处/居中弹出位置——仅在社区旧版 README 镜像见 `popupPosition`；③ PasteNow 的搜索、pin/锁定、默认纯文本键、⌘1–9 快粘、窗口定位——官方手册未覆盖，第三方文章的口径（⌥⌘V 等）未采用；④ Clipy 的搜索/预览/隐私；⑤ Alfred 的预览与图片细节；⑥ Raycast 窗口位置与 ↑↓ 细节；⑦ 全部产品的空态界面。

## 3. 对「一览」的设计建议（可执行）

以下为建议，不是竞品事实。目标是把剪贴板从「432×620 主面板页 + 吸底详情条」改成「屏幕底部弹出的取用条」；主面板只保留管理入口。

### 3.1 形态、尺寸与层级
- **独立浮层窗口，不是主面板子视图**：无边框、圆角 16、沿用 M17 的毛玻璃与 `src/tokens.css` token；non-activating 面板，唤起时不抢前台 App 焦点（Clipbara 做法 [B1]）；层级高于 Dock 与主面板、低于截图浮层（level 1000）。
- **位置**：底部居中，跟随前台 App 所在屏（Paste：在正在工作的屏打开、无固定屏设置 [P1]）；不跟随光标（光标处弹出适合竖向列表，如 Copy’em 可选项 [K1]；底部条跟光标会遮输入位置）。底边距用 `NSScreen.visibleFrame.minY` 避开 Dock。
- **尺寸（建议值）**：`width = min(1100, 86vw)`，最小 760，1280 参考屏 ≈ 1100；`height` 默认 232（搜索/集合行 48 + 卡片区 132 + 页脚 32 + 上下内边距 20），可拖顶边在 164–360 间调，并记住用户高度；矮到 <180 时进入紧凑态（隐页脚、预览 2 行）。
- **一行展示数量**：卡片宽 136、间距 10、左右内边距 16 → 1280 屏约 7 张完整卡 + 第 8 张露 28px 边（提示可横向滚动）；1440 约 8 张、1680 约 10 张。卡片高度固定 132，预览文本始终截断（不因内容抖动）。参照：Pesty 820px 宽显示约 6 张 ~120px 卡 [E2]，一览可略宽以承载来源/时间/字符数/角标。
- **与主面板 432×560 的关系**：主面板 = 管理入口（四页签 + 剪贴板管理页：集合/标签 CRUD、片段编辑、最近删除、导入导出、锁定设置、多选批量整理）；底部条 = 高频取用（搜索、选卡、粘贴、收藏、预览）。两者共享数据源与选中项；条内右键/⋯ 提供「在主面板中打开」。剪贴板管理页去掉吸底详情条与操作条，改为在卡片/行内展开或进二级页。
- **原型落地**：剪贴板条用 `kind=free` 视图（如 `canvas=1280x800`）：虚化的前台编辑器作背景（带一个光标位置），条 `position:fixed; bottom:12px; left:50%; transform:translateX(-50%); width:min(1100px,86vw); border-radius:16px`；同时提供 `?theme=dark`。另加一个 432×560 的主面板管理页对照，说明「热键唤起的是底部条，不是主面板」。

### 3.2 条内结构（三段）
- **顶行**（高 48）：左侧搜索框（宽 220–260，占位「搜索剪贴板… ⌘F」）→ 收藏 chip（星标 + 收藏）→ 类型 chips（全部 / 文本 / 链接 / 图片 / 文件，单选）→ 分隔线 → 集合 chips（全部 · 常用 · 工作，可横向滚）→ 右侧「＋ 片段」入口与 `?` 速查。当前项用 accent 底/描边，未选为文字按钮。
- **卡片行**（高 132）：卡片 136×132，圆角 10。内部四段：① 头部（14px 来源 App 图标 + 11px App 名 + 右侧 16px 星标按钮，命中区 28px）；② 中部预览（约 56px，文本 3 行、代码保留等宽、图片缩略图、文件图标+名）；③ 底部（11px 字符数/尺寸/文件数 + 类型小徽标）；④ 右下角 1–9 快粘角标（仅前 9 张）。来源 App 颜色只用作卡片顶部 2px 色条或头部底色浅 tint，不做 Pesty 式大色块（保住一览既有设计语言）。
- **页脚**（高 32）：左侧键盘提示 `↵ 粘贴 · ⌥↵ 纯文本 · ⌘↵ 仅复制 · 空格 预览 · ⌘D 收藏`；右侧 `7 / 248` 或当前集合名 + 选中项位置。提示文案固定，不随选中项变化而跳动。
- **不做吸底详情条**：选中项的全文走 Space 预览，图片走大图；卡片内摘要始终可见。

### 3.3 搜索与筛选
- **唤起即可打字**：条激活时键盘焦点进入搜索输入（面板不抢前台窗口焦点，但接收键盘事件）；⌘F 显式聚焦/再按显示全部筛选；Tab 在搜索框与卡片区之间切换（Paste [P2]）。
- **匹配规则**：大小写不敏感；空格分词 AND；命中范围 = 标题/正文/来源 App/集合名；命中词在卡片预览中高亮（最多 2 处）；不做正则（高级规则放主面板）。搜索覆盖全部历史与集合（除锁定项），当前集合 chip 作为筛选条件叠加。
- **Esc 分层**：预览打开 → 先关预览；有搜索词 → 清空搜索；有筛选/集合 → 回「全部」；否则关闭条（Pesty/Clipbara 的 Esc 栈 [E1][B1]）。
- **Backspace**：搜索为空时删除选中项（Pesty）；有文字时正常退格。**无结果**：卡片区居中显示「没有匹配 “…” 的内容」+「清除搜索（Esc）」按钮，保留顶行，不清空界面。

### 3.4 选择、滚轮/触摸板语义与快捷键表
- **键盘**：←/→ 为主，↑/↓ 等效（PasteNow 官方图用 ↑↓，Paste 用 ←→ [N1][P1]）；Home/End 或 ⌘↑/⌘↓ 首尾；⌘1–9 直接粘贴第 N 张；⇧←/→ 扩展多选；⇧⌘←/→ 或 ⌘←/→ 切集合；Tab 切搜索与卡片区；选中焦点保持在条容器（`role=listbox` + `aria-activedescendant`），不要求聚焦到卡片。
- **滚轮/触摸板 = 移动选中，不是滚动容器**：监听 `wheel`，取 `max(|deltaX|, |deltaY|)` 的方向——触摸板左右滑、鼠标滚轮上下滚、Shift+滚轮都推进当前选中；累积到约 40px 步进 1 张，90ms 冷却防一滚跳多张；到首尾钳制不回环（避免 1–9 角标错位）。选中变化后 `scrollIntoView({inline:"center", behavior:"smooth"})`；原型里直接对 wheel 事件做同一映射，保证鼠标也能演示。
- **鼠标**：悬停只做 hover 视觉，不改键盘选中；单击选中（不粘贴），双击粘贴；右键开上下文菜单；可选拖拽卡片到前台窗口（Paste/Pesty 支持）。
- **推荐按键表（一览固定口径）**：

| 键 | 动作 | 竞品依据 |
|---|---|---|
| `↵` | 粘贴到前台 App 光标处（合成 ⌘V 或注入）；保留前台窗口焦点 | Paste/Pesty/Raycast 默认 [P1][E1][R1] |
| `⌥↵` | 纯文本粘贴（仅文字，去格式） | 与 Maccy ⌥Enter、Copy’em 按住 ⌥ 一致 [M1][K1]；避开 Paste 的 ⇧Return 与 ⇧ 多选的冲突，作为一览固定口径 |
| `⌘↵` | 仅复制到剪贴板并关闭，不注入 | Raycast Copy to Clipboard ⌘↵ [R1] |
| `⌘1–9` | 快速粘贴第 N 张（⌥⌘1–9 纯文本快粘） | Paste/Pesty [P2][E1] |
| `Space` | 打开/关闭大预览（文本、代码、图片、链接、文件） | Paste/Clipbara/PasteNow/Copy’em [P1][B1][N4][K1] |
| `⌘E` | 编辑选中项文本（条上方小编辑器，保存即替换） | Paste/Clipbara/Raycast ⌘E [P2][B1][R1] |
| `⌘D`（或 ⌥P） | 收藏星标 toggle | 对应 Maccy ⌥P、Raycast ⌘. [M1][R1]；⌘D 更易记 |
| `⌘F` / `Tab` | 聚焦搜索 / 在搜索与卡片间切换 | Paste [P2] |
| `⌘←` / `⌘→` | 上一个/下一个集合（全部 → 收藏 → 自定义集合） | Paste 切 Pinboard [P2] |
| `⌘S` | 选中文本存为片段（预填内容） | Alfred ⌘S 存 Snippet [A1] |
| `Delete` / `⌘⌫` | 删除选中项（进最近删除，⌘Z 可撤销） | Pesty/Clipbara [E1][B1] |
| `⌘T` | 暂停/恢复剪贴板监听（条顶显示「已暂停」） | Paste ⌘T、Pesty ⌘⇧P [P2][E1] |
| `Esc` | 关预览 → 清搜索 → 清筛选 → 关闭条 | Pesty/Clipbara 分层 [E1][B1] |
| `?` | 打开快捷键速查（沿用主面板 `?`） | 一览现有 |

- **权限降级（必须做）**：`↵` 首次遇到未授予辅助功能时，不弹系统设置硬跳转；页脚区替换为非模态提示「直接粘贴需要辅助功能权限 · 去开启 ｜ 仅复制」。点「仅复制」执行 ⌘↵ 语义并关闭条，焦点回到原 App；设置页常显权限状态。参考 Paste/Pesty/Clipbara 三家的降级行为 [P1][E1][B1]。

### 3.5 收藏、集合与片段
- **收藏 = 星标 toggle，不重排**：星标按钮在卡片右上角（选中或悬停时更明显，命中区 28px）；切换后卡片位置不变、选中不变（Maccy 的置顶会移到顶部并分配随机快捷键 [M1]，会打断连续选择，不采纳）。顶行「收藏」chip 作为筛选，可与其他筛选叠加；空收藏态显示「按 ⌘D 收藏常用内容」+ 当前筛选状态。
- **集合 = 顶行 chips**：全部 / 收藏 / 用户集合；`⌘←/→` 循环切换；集合的新建、重命名、删除、排序、标签整理放主面板或 `⋯ › 管理集合` 弹层，条内不展开表单（顶部 chips 本身可右键「管理」）。
- **片段 = 常驻入口 + 轻量填写**：顶行右侧「片段」按钮 → 条上方滑出二级条（搜索片段 + 片段卡片，Esc 返回历史）；`⌘S` 把选中文本存为新片段（预填内容）；含 `{{占位符}}` 的片段在 `↵` 时先弹出 1 行填写区（最多 3 个字段，Enter 确认，Esc 取消），填完再粘贴；未填完不允许直接粘贴原始模板。
- **上下文菜单（右键 / 长按 / `⋯`）**：粘贴、纯文本粘贴、仅复制、收藏/取消收藏、编辑文本、重命名、加入集合 ▸、贴到屏幕、复制为图片（可选）、在 Finder 中显示（文件类）、删除、在主面板中打开。低频危险项（清空未收藏、删除集合）只放主面板并确认。

### 3.6 卡片类型与预览
- **文本**：3 行正文截断，行高 15；命中词高亮；末尾省略号。**代码**：等宽字体、保留缩进、去掉语法高亮色以减少杂讯（可选保留）。**链接**：域名首字母色块/favicon + 域名 + 标题 2 行（不联网抓 OG 卡；有标题用标题）。**图片**：缩略图 contain + 右下尺寸徽标（`1280×720`）；未加载完用 shimmer 占位。**文件**：类型图标 + 文件名 2 行 + 大小/数量。**颜色/密钥**：沿用一览已有类型图标与色板条，密钥预览始终打码，仅 Space 显示明文（延续主面板锁定/详情条逻辑）。
- **Space 预览**：条上方居中的浮层 popover（宽 560–720，最大高 480，圆角 12/16），不改变条本身高度与位置；文本/代码可滚动，图片按 contain 大图，链接显示完整 URL + 「打开」，PDF/文件显示图标、大小、路径；`Esc` 先关预览（不关条），再按 Space 也可关闭。预览内 `⌘E` 可进入编辑（文本类）。
- **粘贴后反馈**：条关闭后 1.2s 内不重复弹条；成功粘贴以主面板/菜单栏轻提示（可选），失败（目标 App 不接受该类型，如图片进终端 [B1 FAQ]）提示「该应用不接受图片，已复制到剪贴板」，不静默失败。

### 3.7 空态、加载、失败、锁定与隐私
- **首启/无历史**：条内保留顶行，卡片区显示三步引导（① 先复制任意文字或图片 ② 按 `⌘⇧V` 唤起本条 ③ 用 `↵` 粘贴回原应用）+ 「打开主面板」「查看快捷键」按钮；不放伪造示例数据。
- **加载**：唤起即展示内存缓存，不闪 spinner（速度是竞品共同卖点 [M1][E1]）；仅缩略图首帧骨架占位；超过 200ms 才显示顶部 2px 进度线。
- **失败**：读取/解密失败时卡片区一行内联错误「读取剪贴板失败 · 重试」+ 次操作「打开主面板查看」，不清空搜索词；剪贴板监听暂停时条顶出现「采集已暂停 · ⌘T 恢复」细条。
- **锁定**：一览已锁定 → 唤起时条内只显示锁头 +「一览已锁定」+「解锁」按钮（Touch ID/密码沿用主面板流程），卡片内容 blur + 不可搜索/不可收藏/片段不可用；解锁后原位恢复当前集合与选中项；锁定时绝不把卡片文字渲染进 DOM（原型可用遮罩示意，实现层注意）。
- **隐私**：默认忽略密码管理器的 concealed/transient 项（Maccy/Pesty/Alfred/PasteNow 都作为默认或内置规则 [M1][E1][A1][N7]）；提供按 App 排除（主面板设置）；`⌘T` 暂停监听；无遥测、无网络请求时卡片不抓外链预览。

### 3.8 主面板侧要跟着改的地方
- 剪贴板管理页（432×620）不再放「吸底详情条 + 操作条」：列表行改为可展开摘要或点击进二级页（`detail-strip` 从吸底改为行内展开/二级页）；批量多选与粘贴栈保留为管理页操作，但说明它们与底部条的快捷键关系。
- 在剪贴板管理页头部放一行轻入口：「`⌘⇧V` 在任意应用唤起底部剪贴板条」+ 当前热键显示/修改入口；主面板顶栏不加「剪贴板」页签（保持四页签 网络/额度/Token/系统 不变，符合 M18 决策）。
- 片段/集合/标签/最近删除/导入导出/锁定设置的弹层继续由主面板承载；底部条只调用、不复制一套表单。

## 4. 要避免的反模式

1. **把剪贴板做成主面板页面 + 吸底详情条**（本次用户指出的现状问题）——底部条应是独立浮层窗口。
2. **选中后在底部常驻详情面板**：挤压卡片、离眼睛远、打断横向浏览；摘要放卡内，全文走 Space。
3. **多行网格 / 垂直长列表 / 卡片高度随内容抖动**：固定 132 高、截断预览；只保留一行横向卡片。
4. **单击即粘贴、悬停改变选中**：误触与键盘/鼠标状态错乱；单击选中、双击粘贴、悬停仅视觉。
5. **滚轮当成容器滚动、只认横滚 deltaX、无防抖、到端点循环**：鼠标是垂直滚轮；必须映射为选中移动、阈值 + 冷却、钳制。
6. **Return 依赖辅助功能且没有降级**：无权限时卡死或静默失败；必须退化为复制并提示，给「去开启 / 仅复制」。
7. **收藏后重排列表**（选择位置跳动）；或同时铺开 收藏/集合/片段/标签 四套概念——首版只显 收藏 + 集合 + 片段入口，标签放管理页。
8. **条内做 CRUD 表单**（新建集合、编辑标签、多字段模板）：放主面板或二级弹层，条内只选择与轻量填写。
9. **每次唤起重加载/闪屏/重置全部状态**：保留上次集合与选中项，仅清空搜索词；首次显示用缓存。
10. **空态空白、无结果无出口、权限弹窗只跳系统设置**：都要有一句说明 + 一个可点的出口。
11. **抢走前台 App 焦点 / 固定主屏 / 跟随光标**：输入框失焦、输入法状态丢失、多屏时在错误的屏弹出。
12. **大面积彩色 App 色块覆盖一览既有语言，或缩小字号硬塞信息**：沿用 token 与既有毛玻璃；靠删减元数据保持密度，字号下限 11px（关键文字 12–13px）。

## 5. 来源列表（均于 2026-12-22 抓取）

- [P1] Paste Help — Paste on Mac: clipboard history & pinboards · https://pasteapp.io/help/paste-on-mac
- [P2] Paste Help — Keyboard shortcuts · https://pasteapp.io/help/keyboard-shortcuts
- [P3] Paste Help — Search and filters · https://pasteapp.io/help/search-and-filters
- [P4] Paste Help — Organize with Pinboards · https://pasteapp.io/help/organize-with-pinboards
- [P5] Paste Help — Paste directly to other applications · https://pasteapp.io/help/paste-directly-to-other-applications
- [P6] Paste Help — Paste as Plain Text · https://pasteapp.io/help/paste-as-plain-text
- [P7] Paste Help — Quick Paste with numbered shortcuts · https://pasteapp.io/help/quick-paste-with-numbered-shortcuts
- [P8] Paste Help — Using Paste Stack · https://pasteapp.io/help/using-paste-stack
- [P9] Paste 官网（主视觉：Mac 底部卡片条 + Pinboard chips）· https://pasteapp.io/
- [E1] Pesty README（底部滑出条、快捷键表、首粘权限）· https://github.com/momenbasel/pesty/blob/main/README.md （raw: https://raw.githubusercontent.com/momenbasel/pesty/main/README.md）
- [E2] Pesty 演示动图（已存 shots/pesty-strip.gif）· https://raw.githubusercontent.com/momenbasel/pesty/main/docs/assets/demo.gif
- [B1] Clipbara README（底部不抢焦点面板、默认只复制、Quick Look、Pinboards、Clip Queue）· https://github.com/mobrava/Clipbara/blob/main/README.md
- [N1] PasteNow 官网（⌘⇧V → ↑/↓ → Enter 流程图、三种视图、Space 预览/右键编辑）· https://pastenow.app/
- [N2] PasteNow Manual — Key Features Overview · https://chipped-gastonia-7e2.notion.site/PasteNow-Key-Features-Overview-3b4c590f4a7b431cbfe66cc7d2cded7c
- [N3] PasteNow Manual — How to Paste Specific or Multiple Items Quickly · https://chipped-gastonia-7e2.notion.site/PasteNow-101-How-to-Paste-Specific-or-Multiple-Items-Quickly-6868a7e025554d2a9bac421da9487a94
- [N4] PasteNow Manual — How to Preview and Edit Text or Image · https://chipped-gastonia-7e2.notion.site/PasteNow-101-How-to-Preview-and-Edit-Text-or-Image-64cbdf85f0cf41a7944d503880c5e912
- [N5] PasteNow Manual — How to Add Frequently Used Snippets to Normal List · https://chipped-gastonia-7e2.notion.site/PasteNow-101-How-to-Add-Frequently-Used-Snippets-to-Normal-List-abaf0385341641c4b29e8d56cf8cfbca
- [N6] PasteNow Manual — How to Organize Effortlessly with Smart List · https://chipped-gastonia-7e2.notion.site/PasteNow-101-How-to-Organize-Effortlessly-with-Smart-List-664d91de73ae4eec919bc696b6bed17d
- [N7] PasteNow Manual — Exclusion Rules · https://chipped-gastonia-7e2.notion.site/Exclusion-Rules-6eae5489017948258a19cd4f2e858533
- [M1] Maccy README（用法快捷键、FAQ 权限、忽略类型）· https://github.com/p0deje/Maccy/blob/master/README.md ；官网 https://maccy.app/
- [R1] Raycast Manual — Clipboard History · https://manual.raycast.com/clipboard-history
- [A1] Alfred Help — Clipboard History · https://www.alfredapp.com/help/features/clipboard/
- [C1] CopyQ docs — Basic Usage · https://copyq.readthedocs.io/en/latest/basic-usage.html
- [C2] CopyQ docs — Keyboard · https://copyq.readthedocs.io/en/latest/keyboard.html
- [C3] CopyQ docs — Tabs and Items · https://copyq.readthedocs.io/en/latest/tabs-and-items.html
- [C4] CopyQ docs — Pin Items · https://copyq.readthedocs.io/en/latest/pin-items.html
- [C5] CopyQ docs — Tags · https://copyq.readthedocs.io/en/latest/tags.html
- [W1] Microsoft Support — Using the clipboard · https://support.microsoft.com/en-us/windows/apps/using-the-clipboard
- [K1] Apprywhere — Copy ’Em for Mac · https://www.apprywhere.com/ce-mac.html
- [K2] Apprywhere — Copy ’Em for Mac FAQs（辅助功能权限等）· https://www.apprywhere.com/ce-mac-faqs.html
- [Y1] Clipy README（默认快捷键表）· https://github.com/Clipy/Clipy/blob/master/README.md
- [F1] Flycut help.md（Bezel 位置、按键表、收藏夹）· https://github.com/TermiT/Flycut/blob/master/help.md

**未采用的第三方线索**：社区旧版 Maccy 镜像 README（`popupPosition` 光标处/居中）· https://github.com/1c7/Maccy ；PasteNow 第三方指南（⌥⌘V、⌘1–9、⌘F 等口径，与官网图不一致）· https://www.23mac.com/blogs/jiaocheng/23038/ ；Minimal Paste 对比文（PasteNow 可在鼠标处显示）· https://www.minimalpaste.com/blog/pastenow-vs-minimal-paste 。
