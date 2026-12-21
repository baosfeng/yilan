/// 快捷键速查的纯数据（契约 §3.1）：分组 + 行。
/// 全局热键实时来自 settings；页面内键位只列代码真实处理的分支（见各组件 keydown / resolveKey）。
import {
  formatHotkey,
  parseChord,
  SNIP_HOTKEY_FIELDS,
  SNIP_HOTKEY_LABELS,
} from "./settings/hotkey.ts";
import type { Hotkey, Settings } from "./settings/types";

export type ShortcutGroupId = "global" | "clipboard" | "snip" | "settings";

export interface ShortcutRow {
  keys: string[];
  label: string;
}

export interface ShortcutGroup {
  id: ShortcutGroupId;
  title: string;
  rows: ShortcutRow[];
}

export type ShortcutSettings = Pick<Settings, "clipboard" | "snip">;

/// 剪贴板页 onkeydown：mod = metaKey || ctrlKey；输入框聚焦时只响应带修饰键的分支。
const CLIPBOARD_ROWS: ShortcutRow[] = [
  { keys: ["⌘/⌃", "F"], label: "搜索剪贴板" },
  { keys: ["⌘/⌃", "⇧", "M"], label: "切换搜索模式：混合 / 精确 / 模糊 / 正则" },
  { keys: ["⌘/⌃", "1–9"], label: "快速粘贴第 N 条（设置中开启后生效）" },
  { keys: ["⌘/⌃", "V"], label: "粘贴选中条目（焦点在输入框时不生效）" },
  { keys: ["⇧", "↵"], label: "粘贴为纯文本" },
  { keys: ["↑", "↓", "←", "→"], label: "切换选中条目" },
  { keys: ["Home", "End"], label: "跳到第一项 / 最后一项" },
  { keys: ["↵"], label: "粘贴选中条目" },
  { keys: ["Delete", "⌫"], label: "删除选中条目（多选时为批量删除）" },
  { keys: ["P"], label: "收藏 / 取消收藏选中条目" },
  { keys: ["Tab", "⇧Tab"], label: "切换类型筛选（焦点在面板空白或列表时）" },
  { keys: ["⌘/⌃", "A"], label: "多选模式下全选当前列表" },
  { keys: ["Esc"], label: "依次收起浮层 / 清空搜索或筛选 / 收起面板" },
];

/// 截图覆盖层 resolveKey（meta = metaKey || ctrlKey）+ SnipPage 行菜单 Esc。
const SNIP_ROWS: ShortcutRow[] = [
  { keys: ["Esc"], label: "取消截图；先取消选中、清空多选区" },
  { keys: ["↵"], label: "确认：保存并复制（多选区拼合；滚动截图手动模式完成）" },
  { keys: ["⌘/⌃", "⇧", "C"], label: "仅复制（不落盘，除非开启「仅复制时同时保存」）" },
  { keys: ["⌘/⌃", "Z"], label: "撤销" },
  { keys: ["⌘/⌃", "⇧", "Z"], label: "清空全部标注" },
  { keys: ["⌘/⌃", "Y"], label: "重做" },
  { keys: ["⌘/⌃", "A"], label: "全选整屏" },
  { keys: ["⌘/⌃", "F"], label: "全屏提交" },
  { keys: ["⌘/⌃", "O"], label: "识别文字（OCR）" },
  { keys: ["⌘/⌃", "D"], label: "复制选中的标注对象" },
  { keys: ["⌘/⌃", "]", "⌘/⌃", "["], label: "选中对象上移 / 下移一层" },
  { keys: ["⌫ / Delete"], label: "删除选中对象；无选中时删除最后一条" },
  { keys: ["Space"], label: "回到移动模式（清空当前工具与选中）" },
  { keys: ["Tab", "⇧Tab"], label: "切换控件层 / 窗口层" },
  { keys: ["V", "R", "O", "A", "L", "F", "T", "N"], label: "工具：选择 / 矩形 / 椭圆 / 箭头 / 直线 / 画笔 / 文字 / 序号" },
  { keys: ["M", "B", "H", "S", "W", "G", "P", "E", "X", "C"], label: "工具：马赛克 / 模糊 / 高亮 / 聚光 / 水印 / 放大 / 气泡 / 擦除 / 裁剪 / 取色" },
  { keys: ["Esc"], label: "关闭截图历史的行菜单，焦点回到 ⋯ 按钮" },
];

/// 设置搜索 SearchBox + 热键录制 HotkeyRecorder。
const SETTINGS_ROWS: ShortcutRow[] = [
  { keys: ["↑", "↓"], label: "在设置搜索结果间移动" },
  { keys: ["↵"], label: "打开当前选中的设置项" },
  { keys: ["Esc"], label: "清空设置搜索，焦点回到搜索框" },
  { keys: ["Esc"], label: "录制快捷键时取消本次录制" },
];

function globalRows(settings: ShortcutSettings | null): ShortcutRow[] {
  if (!settings) {
    return [{ keys: ["—"], label: "设置读取中或读取失败；热键以设置页为准" }];
  }
  const hotkeys = settings.snip.hotkey;
  return [
    { keys: [formatHotkey(settings.clipboard.hotkey)], label: "剪贴板：呼出 / 收起面板" },
    ...SNIP_HOTKEY_FIELDS.map((field) => ({
      keys: [formatHotkey(parseChord(hotkeys[field] ?? ""))],
      label: SNIP_HOTKEY_LABELS[field],
    })),
  ];
}

function quickModeRow(hotkey: Hotkey): ShortcutRow {
  return {
    keys: [formatHotkey(hotkey)],
    label: "Quick Mode：按住修饰键连按主键逐项下移，松开粘贴当前项；Esc 取消",
  };
}

export function buildShortcutGroups(settings: ShortcutSettings | null): ShortcutGroup[] {
  const clipboardRows = [...CLIPBOARD_ROWS];
  if (settings) clipboardRows.push(quickModeRow(settings.clipboard.hotkey));
  return [
    { id: "global", title: "全局", rows: globalRows(settings) },
    { id: "clipboard", title: "剪贴板", rows: clipboardRows },
    { id: "snip", title: "截图", rows: SNIP_ROWS },
    { id: "settings", title: "设置", rows: SETTINGS_ROWS },
  ];
}
