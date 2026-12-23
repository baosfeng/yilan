/// 进程显示元数据（CONTRACT §2）：中文名 + 内联 SVG logo + 搜索别名，网络 / 系统共用。
/// 与原型片段（panel/01-network.html、system/05-pressure.html、07-process-tree.html）里的
/// PROC_ICONS / PROC_META 逐字对齐；未知进程回退原名 + 通用进程图标。

export interface ProcMeta {
  zh: string;
  icon: string;
  alias: string[];
}

export const PROC_ICONS: Record<string, string> = {
  "chrome": "<circle cx=\"12\" cy=\"12\" r=\"10.5\" fill=\"#fff\"/><path fill=\"#ea4335\" d=\"M12 12 2.91 6.75A10.5 10.5 0 0 1 21.09 6.75z\"/><path fill=\"#fbbc05\" d=\"M12 12v10.5A10.5 10.5 0 0 1 2.91 6.75z\"/><path fill=\"#34a853\" d=\"M12 12l9.09-5.25A10.5 10.5 0 0 1 12 22.5z\"/><circle cx=\"12\" cy=\"12\" r=\"5.4\" fill=\"#fff\"/><circle cx=\"12\" cy=\"12\" r=\"4.2\" fill=\"#4285f4\"/>",
  "safari": "<circle cx=\"12\" cy=\"12\" r=\"10.5\" fill=\"#1a8cff\"/><circle cx=\"12\" cy=\"12\" r=\"8.9\" fill=\"none\" stroke=\"#fff\" stroke-opacity=\".85\" stroke-width=\"1.2\"/><path d=\"M12 2.6v1.8M12 19.6v1.8M2.6 12h1.8M19.6 12h1.8\" stroke=\"#fff\" stroke-width=\"1.3\" stroke-linecap=\"round\"/><path d=\"M16.6 7.4 13 13 7.4 16.6 11 11z\" fill=\"#fff\"/><path d=\"M16.6 7.4 13 13l-2-2z\" fill=\"#ff3b30\"/><circle cx=\"12\" cy=\"12\" r=\"1.15\" fill=\"#1a8cff\"/>",
  "node": "<path d=\"M12 1.6 21 6.8v10.4L12 22.4 3 17.2V6.8z\" fill=\"#43a047\"/><g fill=\"none\" stroke=\"#fff\" stroke-width=\"1.55\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M10.6 8.7v4.2a1.9 1.9 0 0 1-3.8 0\"/><path d=\"M16 10.3c-.4-.8-2.8-.8-2.8.4 0 1.3 3.1.7 3.1 2.1 0 1.2-2.5 1.3-3.1.4\"/></g>",
  "mail": "<rect x=\"1.5\" y=\"3.5\" width=\"21\" height=\"17\" rx=\"4.5\" fill=\"#1a9bff\"/><path d=\"M4.2 7.6 12 13l7.8-5.4\" fill=\"none\" stroke=\"#fff\" stroke-width=\"1.9\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
  "slack": "<g fill=\"none\" stroke-width=\"3.1\" stroke-linecap=\"round\"><path stroke=\"#36c5f0\" d=\"M9 4v5.2M9 9h5\"/><path stroke=\"#2eb67d\" d=\"M15 4v5M15 9h5\"/><path stroke=\"#e01e5a\" d=\"M4 15h5M9 15v5\"/><path stroke=\"#ecb22e\" d=\"M15 15h5M15 15v5\"/></g>",
  "telegram": "<circle cx=\"12\" cy=\"12\" r=\"10.5\" fill=\"#2aabee\"/><path fill=\"#fff\" d=\"M5.8 11.7 17.4 7.1c.5-.2 1 .1.8.9l-2 9.4c-.1.6-.5.7-1 .4l-2.9-2.1-1.4 1.3c-.2.2-.3.3-.6.3l.2-2.9 5.3-4.8-6.5 4.1-2.8-.9c-.6-.2-.6-.6.1-.9z\"/>",
  "spotify": "<circle cx=\"12\" cy=\"12\" r=\"10.5\" fill=\"#1db954\"/><g fill=\"none\" stroke=\"#fff\" stroke-linecap=\"round\"><path d=\"M6.4 8.6c3.9-1.2 7.8-.9 11.1 1.1\" stroke-width=\"2.1\"/><path d=\"M7 12.1c3.2-1 6.4-.7 9.1 1\" stroke-width=\"1.85\"/><path d=\"M7.6 15.3c2.5-.8 5.1-.5 7.2.8\" stroke-width=\"1.6\"/></g>",
  "dropbox": "<g fill=\"#0061ff\"><path d=\"M7 3.2 12 6.2 7 9.2 2 6.2z\"/><path d=\"M17 3.2 22 6.2 17 9.2 12 6.2z\"/><path d=\"M7 9.4 12 12.4 7 15.4 2 12.4z\"/><path d=\"M17 9.4 22 12.4 17 15.4 12 12.4z\"/><path d=\"M12 13.2 17 16.2 12 19.2 7 16.2z\"/></g>",
  "vscode": "<path fill=\"#007acc\" d=\"M17.4 2.3 22 4.4v15.2l-4.6 2.1-8.3-6.5-4.5 3.5L2 16.4l4.2-4.4L2 7.6l2.6-2.3 4.5 3.5z\"/><path fill=\"#4fb8f5\" d=\"M17.4 2.3 22 4.4v15.2l-4.6 2.1z\"/>",
  "docker": "<rect x=\"1.2\" y=\"1.2\" width=\"21.6\" height=\"21.6\" rx=\"5\" fill=\"#1d63ed\"/><g fill=\"#fff\"><rect x=\"5.6\" y=\"11.2\" width=\"2.9\" height=\"2.9\" rx=\".5\"/><rect x=\"8.9\" y=\"11.2\" width=\"2.9\" height=\"2.9\" rx=\".5\"/><rect x=\"12.2\" y=\"11.2\" width=\"2.9\" height=\"2.9\" rx=\".5\"/><rect x=\"15.5\" y=\"11.2\" width=\"2.9\" height=\"2.9\" rx=\".5\"/><rect x=\"8.9\" y=\"7.8\" width=\"2.9\" height=\"2.9\" rx=\".5\"/><rect x=\"12.2\" y=\"7.8\" width=\"2.9\" height=\"2.9\" rx=\".5\"/><rect x=\"12.2\" y=\"4.5\" width=\"2.9\" height=\"2.9\" rx=\".5\"/><path d=\"M3.4 15.6h16.9c1.2 0 2.2.4 2.9 1.2-.9.4-2 .2-2.8-.3-.3 2.8-2.5 4.5-5.7 4.5H9.2c-2.7 0-4.7-1.5-5.6-4.3-.1-.4-.2-.8-.2-1.1z\"/></g>",
  "figma": "<path fill=\"#f24e1e\" d=\"M12 3H9a3 3 0 0 0 0 6h3z\"/><path fill=\"#ff7262\" d=\"M12 3h3a3 3 0 0 1 0 6h-3z\"/><path fill=\"#a259ff\" d=\"M12 9H9a3 3 0 0 0 0 6h3z\"/><circle cx=\"15\" cy=\"12\" r=\"3\" fill=\"#1abcfe\"/><path fill=\"#0acf83\" d=\"M12 15H9a3 3 0 1 0 3 3z\"/>",
  "arc": "<g fill=\"none\" stroke-width=\"4.4\"><path d=\"M12 4a8 8 0 0 1 8 8\" stroke=\"#ff8a3d\"/><path d=\"M20 12a8 8 0 0 1-8 8\" stroke=\"#8b5cf6\"/><path d=\"M12 20a8 8 0 0 1-8-8\" stroke=\"#ff4fa3\"/><path d=\"M4 12a8 8 0 0 1 8-8\" stroke=\"#ff5c5c\"/></g>",
  "terminal": "<rect x=\"1.2\" y=\"2.6\" width=\"21.6\" height=\"18.8\" rx=\"4.2\" fill=\"#1e1e22\"/><path fill=\"#2c2c31\" d=\"M5.4 2.6h13.2a4.2 4.2 0 0 1 4.2 4.2v1H1.2v-1a4.2 4.2 0 0 1 4.2-4.2z\"/><path d=\"M6.2 12.2l3.2 2.8-3.2 2.8M11.6 17.8h5.4\" fill=\"none\" stroke=\"#fff\" stroke-width=\"1.9\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
  "launchd": "<g stroke=\"currentColor\" fill=\"none\"><circle cx=\"12\" cy=\"12\" r=\"4.3\" stroke-width=\"2.2\"/><g stroke-width=\"2.5\" stroke-linecap=\"round\"><path d=\"M12 3v2.5M12 18.5V21M3 12h2.5M18.5 12H21M5.64 5.64l1.77 1.77M16.59 16.59l1.77 1.77M18.36 5.64l-1.77 1.77M7.41 16.59l-1.77 1.77\"/></g></g>",
  "windowserver": "<g fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linejoin=\"round\"><rect x=\"2.8\" y=\"4\" width=\"18.4\" height=\"16\" rx=\"2.8\"/><path d=\"M2.8 8.8h18.4\" stroke-width=\"1.6\"/><path d=\"M9 8.8V20M15 8.8V20\" stroke-width=\"1.6\"/></g><circle cx=\"5.6\" cy=\"6.4\" r=\".9\" fill=\"currentColor\"/><circle cx=\"8.2\" cy=\"6.4\" r=\".9\" fill=\"currentColor\" opacity=\".55\"/>",
  "kernel": "<g fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\"><rect x=\"6.4\" y=\"6.4\" width=\"11.2\" height=\"11.2\" rx=\"2.2\"/><path d=\"M9.2 3.4v3M12 3.4v3M14.8 3.4v3M9.2 17.6v3M12 17.6v3M14.8 17.6v3M3.4 9.2h3M3.4 12h3M3.4 14.8h3M17.6 9.2h3M17.6 12h3M17.6 14.8h3\" stroke-width=\"1.6\"/></g><rect x=\"9.6\" y=\"9.6\" width=\"4.8\" height=\"4.8\" rx=\"1\" fill=\"currentColor\"/>",
  "notion": "<rect x=\"2.2\" y=\"2.2\" width=\"19.6\" height=\"19.6\" rx=\"4\" fill=\"#fff\" stroke=\"#191919\" stroke-width=\"1.6\"/><path d=\"M8 17.2V7.4l1.6-.2 4.8 7.6V7h1.8v9.8l-1.6.2-4.8-7.6v7.6z\" fill=\"#191919\"/>",
  "generic": "<g fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><rect x=\"4.2\" y=\"5\" width=\"15.6\" height=\"14\" rx=\"2.8\"/><path d=\"M8 10l3 2.3L8 14.6M12.6 15h3.4\"/></g>"
};

export const PROC_META: Record<string, ProcMeta> = {
  "Google Chrome": {
    "zh": "谷歌浏览器",
    "icon": "chrome",
    "alias": [
      "chrome",
      "谷歌",
      "浏览器",
      "google"
    ]
  },
  "Google Chrome Helper": {
    "zh": "谷歌浏览器 · 辅助进程",
    "icon": "chrome",
    "alias": [
      "chrome",
      "谷歌",
      "浏览器",
      "helper",
      "辅助"
    ]
  },
  "Google Chrome Helper (Renderer)": {
    "zh": "谷歌浏览器 · 渲染进程",
    "icon": "chrome",
    "alias": [
      "chrome",
      "谷歌",
      "浏览器",
      "helper",
      "renderer",
      "渲染"
    ]
  },
  "Google Chrome Helper (GPU)": {
    "zh": "谷歌浏览器 · GPU 进程",
    "icon": "chrome",
    "alias": [
      "chrome",
      "谷歌",
      "浏览器",
      "helper",
      "gpu"
    ]
  },
  "Safari": {
    "zh": "Safari 浏览器",
    "icon": "safari",
    "alias": [
      "safari",
      "浏览器",
      "罗盘",
      "苹果"
    ]
  },
  "node": {
    "zh": "Node.js 运行时",
    "icon": "node",
    "alias": [
      "node",
      "nodejs",
      "运行时",
      "节点"
    ]
  },
  "worker": {
    "zh": "Node.js 工作进程",
    "icon": "node",
    "alias": [
      "node",
      "worker",
      "工作进程",
      "节点"
    ]
  },
  "com.apple.WebKit.Networking": {
    "zh": "Safari 网页网络服务",
    "icon": "safari",
    "alias": [
      "safari",
      "webkit",
      "浏览器",
      "网络",
      "网页"
    ]
  },
  "Mail": {
    "zh": "邮件",
    "icon": "mail",
    "alias": [
      "mail",
      "邮件",
      "邮箱"
    ]
  },
  "Slack": {
    "zh": "Slack 协作",
    "icon": "slack",
    "alias": [
      "slack",
      "协作"
    ]
  },
  "Telegram": {
    "zh": "Telegram 电报",
    "icon": "telegram",
    "alias": [
      "telegram",
      "电报"
    ]
  },
  "Spotify": {
    "zh": "Spotify 音乐",
    "icon": "spotify",
    "alias": [
      "spotify",
      "音乐"
    ]
  },
  "Dropbox": {
    "zh": "Dropbox 云盘",
    "icon": "dropbox",
    "alias": [
      "dropbox",
      "云盘"
    ]
  },
  "Visual Studio Code": {
    "zh": "VS Code 编辑器",
    "icon": "vscode",
    "alias": [
      "vs code",
      "vscode",
      "visual studio code",
      "编辑器",
      "code"
    ]
  },
  "Docker Desktop": {
    "zh": "Docker 桌面",
    "icon": "docker",
    "alias": [
      "docker",
      "容器",
      "鲸鱼"
    ]
  },
  "Figma": {
    "zh": "Figma 设计",
    "icon": "figma",
    "alias": [
      "figma",
      "设计"
    ]
  },
  "Arc": {
    "zh": "Arc 浏览器",
    "icon": "arc",
    "alias": [
      "arc",
      "浏览器"
    ]
  },
  "Terminal": {
    "zh": "终端",
    "icon": "terminal",
    "alias": [
      "terminal",
      "终端"
    ]
  },
  "launchd": {
    "zh": "系统启动服务",
    "icon": "launchd",
    "alias": [
      "launchd",
      "启动",
      "服务",
      "系统"
    ]
  },
  "WindowServer": {
    "zh": "窗口服务",
    "icon": "windowserver",
    "alias": [
      "windowserver",
      "窗口",
      "服务"
    ]
  },
  "kernel_task": {
    "zh": "系统内核",
    "icon": "kernel",
    "alias": [
      "kernel_task",
      "kernel",
      "内核",
      "系统"
    ]
  },
  "Notion": {
    "zh": "Notion 笔记",
    "icon": "notion",
    "alias": [
      "notion",
      "笔记"
    ]
  }
};

/// 原始进程名 → 展示元数据；未收录进程保留原名，图标走 generic。
export function procMeta(raw: string): ProcMeta {
  const found = PROC_META[raw];
  if (found) return found;
  return { zh: raw, icon: "generic", alias: [] };
}

/// 进程 logo 内联 SVG（24×24 viewBox）；未知 key 回退通用图标。
export function procIconSvg(key: string): string {
  const body = PROC_ICONS[key] ?? PROC_ICONS.generic;
  return "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\" focusable=\"false\">" + body + "</svg>";
}

/// 搜索命中：中文名 / 原始英文名 / 别名 / PID（不区分大小写）。
export function procMatches(raw: string, pid: number | string | null | undefined, query: string): boolean {
  const kw = String(query ?? "").trim().toLowerCase();
  if (!kw) return true;
  const m = procMeta(raw);
  if (m.zh.toLowerCase().includes(kw)) return true;
  if (String(raw).toLowerCase().includes(kw)) return true;
  if (pid !== null && pid !== undefined && String(pid).includes(kw)) return true;
  return m.alias.some((alias) => alias.toLowerCase().includes(kw));
}
