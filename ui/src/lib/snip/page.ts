/** M14.3 截图页纯逻辑：格式化 / 标签 / 命名模板预览（可单测）。 */

export interface PresetOption {
  slug: string;
  label: string;
  description: string;
}

export const PRESET_OPTIONS: PresetOption[] = [
  { slug: "none", label: "无", description: "保持原图，不加修饰" },
  { slug: "padding", label: "留白", description: "四周加背景留白" },
  { slug: "rounded", label: "圆角留白", description: "留白 + 原图圆角" },
  { slug: "shadow", label: "阴影留白", description: "留白 + 柔和投影" },
  { slug: "card", label: "卡片", description: "留白 + 圆角 + 投影" },
];

function pad(value: number): string {
  return value < 10 ? `0${value}` : String(value);
}

/** 本地时间 yyyy-MM-dd HH:mm:ss。 */
export function formatSnipTime(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return "—";
  const date = new Date(ms);
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

/** 相对时间：刚刚 / N 分钟前 / N 小时前 / N 天前；≥30 天回退绝对时间。 */
export function relativeSnipTime(ms: number, now: number = Date.now()): string {
  const delta = Math.max(0, now - ms);
  if (delta < 60_000) return "刚刚";
  if (delta < 3_600_000) return `${Math.floor(delta / 60_000)} 分钟前`;
  if (delta < 86_400_000) return `${Math.floor(delta / 3_600_000)} 小时前`;
  if (delta < 30 * 86_400_000) return `${Math.floor(delta / 86_400_000)} 天前`;
  return formatSnipTime(ms);
}

export function modeLabel(mode: string): string {
  switch (mode) {
    case "window":
      return "窗口";
    case "fullScreen":
      return "全屏";
    case "scroll":
      return "长截图";
    case "historyEdit":
      return "重开编辑";
    case "combine":
      return "合并";
    case "transform":
      return "变换";
    case "ocr":
      return "OCR";
    default:
      return "区域";
  }
}

/// M16.2：贴图内容类型标签；旧后端缺 content 时按图片。
export function pinTypeLabel(content?: { kind?: string } | null): string {
  switch (content?.kind) {
    case "text":
      return "文本";
    case "file":
      return "文件";
    case "color":
      return "颜色";
    default:
      return "图片";
  }
}

export function presetLabel(preset: string): string {
  return PRESET_OPTIONS.find((item) => item.slug === preset)?.label ?? "无";
}

/** 文件路径取文件名；空串回退「未命名」。 */
export function baseName(path: string): string {
  const trimmed = path.trim();
  if (!trimmed) return "未命名";
  const parts = trimmed.split(/[\\/]/);
  return parts[parts.length - 1] || "未命名";
}

/** 命名模板预览（用当前时间；{seq} 首次为空）。 */
export function previewTemplate(template: string, now: number = Date.now()): string {
  const source = template.trim() || "Snipaste_{date}_{time}";
  const date = new Date(now);
  const y = date.getFullYear();
  const mo = pad(date.getMonth() + 1);
  const d = pad(date.getDate());
  const h = pad(date.getHours());
  const mi = pad(date.getMinutes());
  const s = pad(date.getSeconds());
  const expanded = source
    .split("{datetime}").join(`${y}-${mo}-${d}_${h}-${mi}-${s}`)
    .split("{date}").join(`${y}-${mo}-${d}`)
    .split("{time}").join(`${h}-${mi}-${s}`)
    .split("{timestamp}").join(String(Math.floor(now / 1000)))
    .split("{seq}").join("")
    .split("{year}").join(String(y))
    .split("{month}").join(mo)
    .split("{day}").join(d)
    .split("{hour}").join(h)
    .split("{minute}").join(mi)
    .split("{second}").join(s);
  const cleaned = expanded
    .replace(/[\\/:*?"<>|\u0000-\u001f\u007f]/g, "_")
    .trim()
    .replace(/[. ]+$/g, "");
  return `${cleaned || "Snipaste_"}.png`;
}
