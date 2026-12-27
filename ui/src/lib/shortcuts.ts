/// 快捷键口径的单一来源（契约 §3）：按「适用界面」分组的速查数据 + 弹窗键位判定纯函数。
/// 全局热键实时来自 settings；其余行的键位只列代码真实处理的分支（见各组件 keydown / resolveKey）。
/// 弹窗内的 Enter 模式 / 快贴 / 搜索框放行 / IME / 浮层焦点循环也在这里判定，组件只执行副作用。
import {
  formatHotkey,
  normalizeHotkey,
  parseChord,
  sameHotkey,
  SNIP_HOTKEY_FIELDS,
  SNIP_HOTKEY_LABELS,
} from "./settings/hotkey.ts";
import type { Hotkey, Settings } from "./settings/types";

export type ShortcutGroupId = "global" | "panel" | "tray" | "clipboard" | "clipboardPage" | "snip" | "ocr" | "pin" | "history" | "settings";

export interface ShortcutRow {
  keys: string[];
  label: string;
  /// 弹窗速查（ShortcutsPop）按小节展示；全局速查（ShortcutsSheet）按界面组展示，忽略小节。
  section?: string;
}

export interface ShortcutGroup {
  id: ShortcutGroupId;
  title: string;
  rows: ShortcutRow[];
}

export type ShortcutSettings = Pick<Settings, "clipboard" | "snip">;

/// 历史剪贴板弹窗（ClipboardPopup）真实处理且可达的键位；小节名沿用原型 popup-actions 速查。
/// 独立剪贴板页面（ClipboardPage）的键位单列一组（PAGE_ROWS），不混入弹窗组。
const POPUP_ROWS: ShortcutRow[] = [
  { keys: ["↑↓", "←→"], label: "选择上一张 / 下一张；滚轮 / 触摸板移动选中", section: "选择与导航" },
  { keys: ["Home", "End"], label: "首张 / 末张（⌘↑ / ⌘↓ 等效）", section: "选择与导航" },
  { keys: ["PageUp/PageDown"], label: "上移 / 下移 5 张", section: "选择与导航" },
  { keys: ["⌘←/→"], label: "切换集合", section: "选择与导航" },
  { keys: ["Tab"], label: "搜索框 ↔ 卡片区（浮层打开时 Tab 在浮层内循环）", section: "选择与导航" },
  { keys: ["⇧←/→"], label: "卡片区焦点时加入粘贴队列（多选）", section: "选择与导航" },
  { keys: ["↵"], label: "粘贴到前台光标（开启「粘贴后保持打开」时弹窗不收起，可连续粘贴）", section: "粘贴与快贴" },
  { keys: ["⇧↵"], label: "粘贴为纯文本（⌥↵ 保留为别名；开启「粘贴后保持打开」时同样不收起）", section: "粘贴与快贴" },
  { keys: ["⌘↵"], label: "仅复制并关闭弹窗", section: "粘贴与快贴" },
  { keys: ["⌘1–9"], label: "快贴第 N 张（设置开启后生效；关闭时角标隐藏、按键给 toast）", section: "粘贴与快贴" },
  { keys: ["⌥⌘1–9"], label: "纯文本快贴第 N 张", section: "粘贴与快贴" },
  { keys: ["⌘F"], label: "聚焦搜索框（输入即搜；↑↓ 仍移动列表选中）", section: "搜索与输入" },
  { keys: ["?"], label: "打开速查（只在焦点不处于输入框时触发）", section: "搜索与输入" },
  { keys: ["输入框内"], label: "? ← → Home End ⇧←→ 是文本 / 字符输入，不被列表拦截；↑↓ 仍移动列表选中", section: "搜索与输入" },
  { keys: ["空格"], label: "打开 / 关闭预览", section: "预览与管理" },
  { keys: ["⌘D"], label: "收藏 toggle · 按置顶设置重排（保持当前选中）", section: "预览与管理" },
  { keys: ["⌘E", "⌘R"], label: "编辑文本 / 重命名", section: "预览与管理" },
  { keys: ["⌘S"], label: "把选中文本存为片段", section: "预览与管理" },
  { keys: ["Delete"], label: "移入最近删除（⌘Z 撤销）", section: "预览与管理" },
  { keys: ["⌘T"], label: "暂停 / 恢复监听", section: "预览与管理" },
  { keys: ["⌘Z"], label: "撤销最近一次删除", section: "预览与管理" },
  { keys: ["浮层打开"], label: "焦点移入浮层 · Tab 在浮层内循环 · 主列表 Enter / 方向键 / Tab 禁用", section: "浮层与逐层关闭" },
  { keys: ["Esc"], label: "只关当前浮层并把焦点还给主区；逐层：浮层 → 预览 → 清搜索 → 清筛选 → 关闭", section: "浮层与逐层关闭" },
];

/// 独立剪贴板页面（ClipboardPage，主面板剪贴板页）真实处理的键位；与页面 onKeydown 逐条对齐。
const PAGE_ROWS: ShortcutRow[] = [
  { keys: ["↑↓", "←→"], label: "选择上一条 / 下一条", section: "选择与导航" },
  { keys: ["Home", "End"], label: "首张 / 末张", section: "选择与导航" },
  { keys: ["PageUp/PageDown"], label: "上移 / 下移 5 条", section: "选择与导航" },
  { keys: ["Tab", "⇧Tab"], label: "切换筛选（全部 / 文本 / 图片 / 文件 / 收藏；焦点在列表或空白处时）", section: "选择与导航" },
  { keys: ["⇧←/→"], label: "移动到相邻项并加入粘贴栈（多选）", section: "选择与导航" },
  { keys: ["↵"], label: "粘贴选中项到当前应用", section: "粘贴与快贴" },
  { keys: ["⇧↵"], label: "粘贴为纯文本", section: "粘贴与快贴" },
  { keys: ["⌘V"], label: "粘贴选中项（搜索框聚焦时不触发）", section: "粘贴与快贴" },
  { keys: ["⌘1–9"], label: "快贴第 N 条（设置开启后生效；关闭时给 toast）", section: "粘贴与快贴" },
  { keys: ["⌘F"], label: "聚焦搜索框", section: "搜索与输入" },
  { keys: ["⌘⇧M"], label: "切换搜索模式（混合 / 精确 / 模糊 / 正则）", section: "搜索与输入" },
  { keys: ["?"], label: "打开速查（输入框聚焦时不触发）", section: "搜索与输入" },
  { keys: ["P"], label: "收藏 / 取消收藏 · 按置顶设置重排", section: "预览与管理" },
  { keys: ["⌘A"], label: "进入多选并全选（多选态下在全选 / 清空间切换；搜索框内为文本全选）", section: "多选" },
  { keys: ["Space"], label: "多选态下切换当前项选中", section: "多选" },
  { keys: ["Delete", "Backspace"], label: "移入最近删除（多选态批量删除）", section: "多选" },
  { keys: ["Quick Mode"], label: "按住热键修饰键、重复按主键逐项下移，松开粘贴并关面板；Esc 取消", section: "Quick Mode" },
  { keys: ["Esc"], label: "逐层：速查 / 浮层 → 清搜索 → 清筛选 → 收起面板", section: "关闭" },
];

/// 截图覆盖层（Overlay / Toolbar / 快速动作条）。
const SNIP_ROWS: ShortcutRow[] = [
  { keys: ["↵"], label: "完成：保存并复制（多选区拼合；滚动截图手动模式完成）" },
  { keys: ["⌘S", "⌘⇧S", "⌘C", "⌘⇧C"], label: "保存 / 另存为（打开保存位置对话框，不受快速保存路径限制）/ 复制图像 / 仅复制（不落盘）" },
  { keys: ["⌘L", "⌘I", "⌘U"], label: "长截图 / 贴纸 / 上传（工具条按钮带键位徽标）" },
  { keys: ["↑", "↓", "←", "→", "⇧方向"], label: "方向键微调选区或选中标注对象 1px / Shift+方向 10px（夹在屏幕 / 选区内；无选区无选中忽略）" },
  { keys: ["滚动中", "Enter", "Esc"], label: "滚动截图进行中：Enter 手动完成 · Esc 取消" },
  { keys: ["F1"], label: "显示 / 隐藏键位提示层（按需显示，默认隐藏；当前工具键位徽标 + 高频动作）" },
  { keys: ["Esc"], label: "取消截图 / 分层返回（先取消选中、清空多选区）；倒计时阶段取消倒计时；滚动进行中取消" },
  { keys: ["Tab", "⇧Tab"], label: "切换窗口层 ↔ 控件层 / 上一个窗口（循环窗口）" },
  { keys: ["⌘Z", "⌘Y", "⌘⇧Z"], label: "撤销 / 重做 / 重做别名（macOS 标准）" },
  { keys: ["⌘⌫"], label: "清空全部标注（或点按钮，需确认；⌘Z 可撤销）" },
  { keys: ["⌘A", "⌘F"], label: "全选整屏 / 全屏提交" },
  { keys: ["⌘O"], label: "识别文字（OCR）" },
  { keys: ["⌘D", "⌘]", "⌘["], label: "复制选中的标注对象 / 上移一层 / 下移一层" },
  { keys: ["⌫ / Delete", "Space"], label: "删除选中对象（无选中删最后一条）/ 回移动模式" },
  { keys: ["V", "R", "O", "A", "L", "F", "T", "N", "M", "B", "H", "S", "W", "G", "P", "E", "X", "C"], label: "工具：选择 / 矩形 / 椭圆 / 箭头 / 直线 / 画笔 / 文字 / 序号 / 马赛克 / 模糊 / 高亮 / 聚光 / 水印 / 放大 / 气泡 / 擦除 / 裁剪 / 取色" },
  { keys: ["1–9"], label: "快速动作条：数字键触发对应动作（按钮带数字角标；Esc 关闭）" },
];

/// OCR 结果面板（面板打开后）。
const OCR_ROWS: ShortcutRow[] = [
  { keys: ["⌘C"], label: "复制全部（选中文本时复制选中）" },
  { keys: ["⌘A"], label: "全选文本" },
  { keys: ["↵"], label: "确认 / 复制" },
  { keys: ["Esc"], label: "只关 OCR 面板，不退出覆盖层" },
];

/// 贴图窗口（pin_keys.rs 现有键位 + 本轮新增 ⌘C / ⌘S）。
const PIN_ROWS: ShortcutRow[] = [
  { keys: ["⌘C", "⌘S"], label: "复制图像 / 保存" },
  { keys: ["⌘W", "Esc", "⇧Esc"], label: "关闭到恢复池 / 关闭 / 销毁（不进恢复池）" },
  { keys: ["Space"], label: "进入贴图再标注（完成写回贴图）" },
  { keys: ["+ / −", "⌃ + / ⌃ −"], label: "放大 / 缩小 · 透明度 ±0.1（中键重置缩放与透明度；右键菜单独立项含禁用态）" },
  { keys: ["1–6"], label: "旋转 90° 顺 / 逆时针 · 水平 / 垂直镜像 · 灰度 / 反色" },
  { keys: ["⌃⇧V", "⌘⇧C"], label: "恢复已关闭贴图 / 找回穿透贴图 / 复制来源文本" },
];

/// 截图历史浮层（history-gallery）。
const HISTORY_ROWS: ShortcutRow[] = [
  { keys: ["↑↓"], label: "移动选中条目" },
  { keys: ["↵"], label: "继续标注" },
  { keys: ["⌘C", "⌘F"], label: "复制成品图 / 在 Finder 显示" },
  { keys: ["Delete", "⌘Z"], label: "删除历史（成品保留）/ 撤销删除" },
  { keys: ["Esc", "↑↓", "↵"], label: "关闭行菜单并把焦点还给 ⋯ 按钮 / 菜单内移动 / 确认" },
];

/// 设置窗口（SettingsWindow + 热键录制器）。
const SETTINGS_ROWS: ShortcutRow[] = [
  { keys: ["⌘F"], label: "聚焦设置搜索" },
  { keys: ["Esc"], label: "先清空搜索，再关闭设置窗口" },
  { keys: ["⌘W"], label: "关闭设置窗口" },
  { keys: ["Esc"], label: "录制快捷键时取消本次录制" },
];

/// 主面板（D1）：键位只在 App 层统一处理（resolvePanelShortcut），页内不再各写一套。
const PANEL_ROWS: ShortcutRow[] = [
  { keys: ["⌘1–4"], label: "切换第 1–4 个页签：网络 / 额度 / Token / 系统（输入框聚焦时同样生效；IME 组合输入期间不触发；速查浮层打开时不触发）" },
  { keys: ["⌘R"], label: "刷新当前页数据（网络 / 额度 / Token / 系统各自刷新；有浮层打开时不触发）" },
  { keys: ["Esc"], label: "逐层关闭 / 收起：浮层 → 详情返回 → 主屏收起面板" },
  { keys: ["?"], label: "打开快捷键速查（⌘/ 等效）" },
  { keys: ["⌘,"], label: "打开设置窗口（与底带 ⚙ 设置入口同一深链）" },
];

/// 托盘 / 应用菜单（D2/D3）：菜单项文案带当前键位；热键设置变更后重建。
function trayRows(settings: ShortcutSettings | null): ShortcutRow[] {
  if (!settings) {
    return [{ keys: ["—"], label: "设置读取中或读取失败；热键以设置页为准" }];
  }
  const hotkeys = settings.snip.hotkey;
  return [
    { keys: [formatHotkey(parseChord(hotkeys.region ?? ""))], label: "区域截图（托盘菜单写明「区域」）" },
    { keys: [formatHotkey(parseChord(hotkeys.window ?? ""))], label: "窗口截图" },
    { keys: [formatHotkey(parseChord(hotkeys.fullScreen ?? ""))], label: "全屏截图" },
    { keys: [formatHotkey(parseChord(hotkeys.scroll ?? ""))], label: "滚动截图" },
    { keys: [formatHotkey(parseChord(hotkeys.ocr ?? ""))], label: "OCR 识别" },
    { keys: [formatHotkey(parseChord(hotkeys.pin ?? ""))], label: "截图并贴图" },
    { keys: [formatHotkey(settings.clipboard.hotkey)], label: "剪贴板弹窗（托盘「剪贴板…」）" },
    { keys: ["⌘,"], label: "设置…（应用菜单与托盘同一入口；已开则聚焦）" },
    { keys: ["⌘W"], label: "关闭窗口（文件 › 关闭窗口；设置窗关闭 / 主面板收起）" },
    { keys: ["⌘/"], label: "快捷键速查…（视图 › 快捷键速查，打开主面板速查浮层）" },
    { keys: ["托盘"], label: "另有：主面板与四页直达 · 贴图管理… · 截图历史… · 退出；应用菜单含标准编辑菜单与隐藏一览（⌘H）" },
  ];
}

/// 弹窗内速查只展示这一组（「历史剪贴板弹窗」）；与全局速查同源。
export function popupShortcutGroup(): ShortcutGroup {
  return { id: "clipboard", title: "历史剪贴板弹窗", rows: POPUP_ROWS };
}

/// 独立剪贴板页面速查组；页面内 `?` 速查与全局速查共用这一份。
export function pageShortcutGroup(): ShortcutGroup {
  return { id: "clipboardPage", title: "独立剪贴板页面", rows: PAGE_ROWS };
}

function globalRows(settings: ShortcutSettings | null): ShortcutRow[] {
  if (!settings) {
    return [{ keys: ["—"], label: "设置读取中或读取失败；热键以设置页为准" }];
  }
  const hotkeys = settings.snip.hotkey;
  return [
    { keys: [formatHotkey(settings.clipboard.hotkey)], label: "剪贴板：呼出 / 收起弹窗（设置可改，文案读设置）" },
    ...SNIP_HOTKEY_FIELDS.map((field) => ({
      keys: [formatHotkey(parseChord(hotkeys[field] ?? ""))],
      label: SNIP_HOTKEY_LABELS[field],
    })),
    { keys: ["⌃⇧V"], label: "贴图窗口：找回穿透贴图 / 恢复最近关闭的 1 张" },
  ];
}

export function buildShortcutGroups(settings: ShortcutSettings | null): ShortcutGroup[] {
  return [
    { id: "global", title: "全局热键", rows: globalRows(settings) },
    { id: "panel", title: "主面板", rows: PANEL_ROWS },
    { id: "tray", title: "托盘 / 应用菜单", rows: trayRows(settings) },
    popupShortcutGroup(),
    pageShortcutGroup(),
    { id: "snip", title: "截图覆盖层", rows: SNIP_ROWS },
    { id: "ocr", title: "OCR 结果面板", rows: OCR_ROWS },
    { id: "pin", title: "贴图窗口", rows: PIN_ROWS },
    { id: "history", title: "截图历史", rows: HISTORY_ROWS },
    { id: "settings", title: "设置窗口", rows: SETTINGS_ROWS },
  ];
}

/// ---- 弹窗键位判定（纯函数）----

export interface PopupKeyEvent {
  key: string;
  code?: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  isComposing?: boolean;
  keyCode?: number;
}

export type PopupEnterMode = "paste" | "plain" | "copy";
export type PopupSearchFieldRoute = "native" | "list";

/// IME composition 期间不拦截任何键（含 Esc 取消候选）。
export function isImeComposing(event: Pick<PopupKeyEvent, "isComposing" | "keyCode">): boolean {
  return event.isComposing === true || event.keyCode === 229;
}

/// ↵ 粘贴；⇧↵ / ⌥↵（保留别名）纯文本；⌘↵ 仅复制并关条。⌘⌥↵ 归粘贴栈，不在此模式。
export function resolvePopupEnter(event: PopupKeyEvent): PopupEnterMode | null {
  if (event.key !== "Enter") return null;
  const meta = event.metaKey || event.ctrlKey;
  if (meta) return !event.altKey && !event.shiftKey ? "copy" : null;
  if (event.shiftKey || event.altKey) return "plain";
  return "paste";
}

/// ⌘1–9 快贴；⌥⌘1–9 纯文本快贴。弹窗不支持 ⇧⌘1–9，不写进速查。
export function resolvePopupQuickPaste(event: PopupKeyEvent): { n: number; plain: boolean } | null {
  const meta = event.metaKey || event.ctrlKey;
  if (!meta || event.shiftKey || !/^[1-9]$/.test(event.key)) return null;
  return { n: Number(event.key), plain: event.altKey };
}

/// 搜索框聚焦时的键位路由：? ← → Home End ⇧←→ 归原生文本输入；↑↓ 仍移动列表选中。
export function routePopupSearchFieldKey(
  event: Pick<PopupKeyEvent, "key" | "metaKey" | "ctrlKey" | "altKey">,
): PopupSearchFieldRoute | null {
  const { key } = event;
  if (key === "ArrowLeft" || key === "ArrowRight" || key === "Home" || key === "End") return "native";
  if (key === "ArrowUp" || key === "ArrowDown") return "list";
  if (key === "?" && !event.metaKey && !event.ctrlKey && !event.altKey) return "native";
  return null;
}

/// 浮层内 Tab / ⇧Tab 的下一焦点下标（-1 = 当前焦点不在浮层内）。
export function cycleFocusIndex(current: number, length: number, backwards: boolean): number {
  if (length <= 0) return -1;
  if (backwards) return current <= 0 ? length - 1 : current - 1;
  return current < 0 || current >= length - 1 ? 0 : current + 1;
}

/// 弹窗「重新唤起」判断：事件是否命中设置里的 clipboard.hotkey。
/// 字母 / 数字优先用物理键码（macOS 上 ⌥V 的 event.key 是「√」而不是 v）。
export function matchesHotkeyEvent(hotkey: Hotkey | null | undefined, event: PopupKeyEvent): boolean {
  if (!hotkey || !hotkey.key) return false;
  const modifiers: string[] = [];
  if (event.ctrlKey) modifiers.push("ctrl");
  if (event.altKey) modifiers.push("alt");
  if (event.shiftKey) modifiers.push("shift");
  if (event.metaKey) modifiers.push("meta");
  const letter = /^Key([A-Z])$/.exec(event.code ?? "")?.[1];
  const digit = /^Digit([0-9])$/.exec(event.code ?? "")?.[1];
  const fromCode = letter ? letter.toLowerCase() : digit ?? null;
  // 先按 event.key（空格等具名键），不命中再用物理键码（macOS ⌥V 的 event.key 是「√」）。
  const candidates = [event.key, fromCode].filter((value): value is string => !!value);
  return candidates.some((raw) => {
    const key = raw === " " ? "space" : raw;
    const pressed = normalizeHotkey(modifiers, key);
    return pressed !== null && sameHotkey(pressed, hotkey);
  });
}
