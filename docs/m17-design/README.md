# M17 设计决策说明 · Vibrancy

> 2026-12-19 · designer · 对应规格 `docs/m17-design/Design-Spec.md`

## 选了什么方向

**Vibrancy（原生材质上的克制毛玻璃）**：用户已拍板「macOS 原生毛玻璃 + 高信息密度」，没有再出多风格候选。表现为：系统材质负责模糊，WebView 只叠薄 veil；分段控制的顶栏（6 段，带图标）；inset grouped 半透明卡片 + hairline；SF Pro / PingFang 的 macOS 字阶；系统语义色；大数字（28–31px）；保留 520×620 / 760×540 的真实窗口尺寸设计。

另走过的路：`odops sketch live-dashboard --style apple` 的模版速稿只生成了 Acme/Notion 示例文案的通用 dashboard（`.open-design/drafts/s1-r1/`），**不采用**；它只作为反例——证明直接改模版会得到「Web 后台感」，不符合系统原生方向。

## 为什么（5 条关键决策）

1. **材质选 `.popover`，不选 `.hudWindow` / `.underWindowBackground`**：popover 是 AppKit 给菜单栏弹出的浮层语义材质，light/dark 自动随 NSAppearance；hudWindow 天生偏暗偏重；underWindowBackground 更像内容窗，留作面板备选与设置主区。设置侧栏 `.sidebar`、主区 `.underWindowBackground`，和系统设置一致。
2. **把 blur 交给原生，WebView 一个 `backdrop-filter` 都不要**：实测旧 `.panel` 的 `rgba(...,.975)` + 一层 blur 几乎没效果（近不透明白雾）。改成透明 WebView + veil token 后，系统只跑一个材质；省 GPU、省合成层，也符合「内存/性能不能高」。原型只有一个 `.window` 节点用 `backdrop-filter` 做 alpha 模拟，并标注 prototype-only。
3. **高密度靠结构，不靠小字**：520×620 装得下网络 hero + 6 行进程 + Wi-Fi + footer，是用「把实时/历史/今日合并为一张 217px hero」「进程行 28px」「gap 6」「padding 8 12」做到的，不是把字缩小——全站辅助字下限从旧 9.5–11 升到 11，正文 12–13，标题 18/22，Hero 28–31。
4. **顶部改成系统分段控件 + 图标**：6 个页签在 520 宽用等宽 30px 高白色 pill 分段（每段约 75px），一段一图标；选中的图标用 accent。比旧 12px 纯文字 + 蓝字更像 macOS，也更容易扫。
5. **动作分级**：520 宽不能把所有旧按钮平铺。剪贴板保留「复制 primary / 粘贴」+ 5 个 ghost + ⋯（标敏感/删除入 ⋯）；截图行只留「继续标注」+ ⋯（复制/Finder/旋转 90°/缩放另存/删除入菜单）；详情与高频动作仍一键可达。

## 取舍（为性能/密度舍弃了什么）

- **舍弃**：WebView 内背景模糊、卡片投影、卡片内渐变、任何外链字体/图片/JS 库、常驻动画、无限循环动效、堆叠 `backdrop-filter`。
- **舍弃**：截图行内的绝对时间（行内留相对时间，绝对时间放 `title`/详情）；贴图第 3 行首屏不显示（整页可滚/可后续排版）；额度页 16 家只 mock 8 家（同模板补齐）。
- **代价**：`.popover` 真机观感未验证（本交付是设计+原型，不是实现）；需在 macOS 14/15 实拍确认，如偏淡回退 `.underWindowBackground` 或 +0.04 veil。
- **代价**：设置 `titleBarStyle Overlay` 的交通灯与原型 `.s-lights` 可能有 2–4px 位置偏差，实现时以原生窗口按钮为准，不必强贴原型坐标。
- **新增 token**：`--accent-solid` / `--accent-solid-hover`（r1 补丁，白字实底 #0066d6 / #0a6fd8，对比 ≥5:1）。lead 同步的 `ui/src/app.css` 若是旧版 tokens.css 拷贝，请把这两个 token 补进去；现有 `--seg-active` 可保留等价于选中 pill。

## 交付物

- 交互原型：`.open-design/08-prototype.html`（?solo=1 可贴边截屏；?kind=settings&page=appearance&theme=dark 直达）
- 静态视图源：`.open-design/views/*.html`（12 张：panel 6 浅 + 网络深；settings 通用/外观/剪贴板/系统 浅 + 外观深）
- 截图：`../look-evidence/m17-design/screenshots/01…12-*.jpg`（520×620 / 760×540）与 `screenshots/2x/*@2x.png`（Chrome headless DSF=2，1040×1240 / 1520×1080）
- 规格：`docs/m17-design/Design-Spec.md`（材质/token/字阶/组件/每页骨架/降级/代码映射/改前改后）
- 量测证据：`.open-design/qa/metrics.txt`、`.open-design/qa/lint.json`

## 快速验证

- 面板首屏：网络/截图/Token/系统 `content ch=sh=546`；剪贴板 `cliplist 282/350` 自滚；额度 `546/727` 整页滚（底部 18px mask）。
- 设置：`760×540`，main 572 无横向溢出；外观 `462/462`；通用 700、剪贴板 958、系统 738（可滚）。
- 字号 <11px：0；非 ellipsis 截断：0；可点区 <28px：0；`odops lint 08-prototype.html` P0/P1/P2 全 0。
- 未验证：真机 NSVisualEffectView 效果（见规格 §9）。