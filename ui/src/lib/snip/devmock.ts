/** Vite dev（非 Tauri）截图域 mock：安装 __TAURI_INTERNALS__.invoke shim 供覆盖层真实交互演练；生产不走这里。 */
import { isMockMode } from "../mock";
import type { Annotation, Rect, ToolKind, WindowView } from "./types";
import type { OcrFlowState, OcrResult } from "./ocr";

export const DEMO_PATH = "~/Pictures/Yilan/Snipaste_2026-12-23_21-36-12.png";
const MOCK_WINDOW: WindowView = { id: 101, x: 120, y: 64, w: 960, h: 640, owner: "一览", title: "系统", layer: 0, dock: false };

const DESKTOP_SVG = [
  '<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="800" viewBox="0 0 1280 800">',
  '<defs><linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#cfdff7"/><stop offset=".55" stop-color="#d5e0f2"/><stop offset="1" stop-color="#ded8f4"/></linearGradient></defs>',
  '<rect width="1280" height="800" fill="url(#bg)"/>',
  '<circle cx="140" cy="40" r="300" fill="#0a84ff" fill-opacity=".22"/><circle cx="1140" cy="120" r="320" fill="#bf5af2" fill-opacity=".2"/><circle cx="980" cy="820" r="340" fill="#ff9f0a" fill-opacity=".16"/>',
  '<rect x="0" y="0" width="1280" height="28" fill="#fff" fill-opacity=".72"/>',
  '<circle cx="20" cy="14" r="7" fill="#0a84ff"/><text x="32" y="18" font-family="-apple-system,PingFang SC,sans-serif" font-size="12" font-weight="700" fill="#1c1c1e">一览</text>',
  '<text x="76" y="18" font-family="-apple-system,PingFang SC,sans-serif" font-size="12" fill="#555">文件</text><text x="112" y="18" font-size="12" font-family="-apple-system,PingFang SC,sans-serif" fill="#555">编辑</text><text x="148" y="18" font-size="12" font-family="-apple-system,PingFang SC,sans-serif" fill="#555">显示</text><text x="184" y="18" font-size="12" font-family="-apple-system,PingFang SC,sans-serif" fill="#555">窗口</text><text x="220" y="18" font-size="12" font-family="-apple-system,PingFang SC,sans-serif" fill="#555">帮助</text>',
  '<text x="1262" y="18" text-anchor="end" font-family="-apple-system,PingFang SC,sans-serif" font-size="11.5" fill="#555">12月23日 周三 21:36</text>',
  '<g><rect x="120" y="64" width="960" height="640" rx="10" fill="#fff" stroke="#d9dbe2"/>',
  '<path d="M130 64h940a10 10 0 0 1 10 10v22H120V74a10 10 0 0 1 10-10z" fill="#f5f6f8"/>',
  '<circle cx="140" cy="80" r="5" fill="#ff5f57"/><circle cx="156" cy="80" r="5" fill="#febc2e"/><circle cx="172" cy="80" r="5" fill="#28c840"/>',
  '<text x="600" y="84" text-anchor="middle" font-family="-apple-system,PingFang SC,sans-serif" font-size="11.5" font-weight="600" fill="#666">一览 · 系统 — 主面板（模拟桌面）</text>',
  '<rect x="132" y="101" width="224" height="28" rx="7" fill="#fff"/><text x="180" y="119" text-anchor="middle" font-family="-apple-system,PingFang SC,sans-serif" font-size="12" fill="#444">网络</text><text x="296" y="119" text-anchor="middle" font-family="-apple-system,PingFang SC,sans-serif" font-size="12" fill="#444">额度</text><text x="412" y="119" text-anchor="middle" font-family="-apple-system,PingFang SC,sans-serif" font-size="12" fill="#444">Token</text><rect x="480" y="101" width="224" height="28" rx="7" fill="#eaf2ff"/><text x="592" y="119" text-anchor="middle" font-family="-apple-system,PingFang SC,sans-serif" font-size="12" font-weight="600" fill="#0a84ff">系统</text>',
  '<text x="140" y="164" font-family="-apple-system,PingFang SC,sans-serif" font-size="18" font-weight="700" fill="#1c1c1e">系统</text><text x="196" y="164" font-family="-apple-system,PingFang SC,sans-serif" font-size="11.5" fill="#888">采样 1s · 486 进程</text>',
  '<rect x="140" y="176" width="920" height="62" rx="10" fill="#fbfbfd" stroke="#e4e6ec"/>',
  '<text x="156" y="200" font-family="-apple-system,PingFang SC,sans-serif" font-size="11" fill="#888">CPU</text><text x="156" y="226" font-family="-apple-system,PingFang SC,sans-serif" font-size="23" font-weight="700" fill="#0a84ff">38.2%</text>',
  '<text x="386" y="200" font-family="-apple-system,PingFang SC,sans-serif" font-size="11" fill="#888">GPU</text><text x="386" y="226" font-family="-apple-system,PingFang SC,sans-serif" font-size="23" font-weight="700" fill="#bf5af2">24%</text>',
  '<text x="616" y="200" font-family="-apple-system,PingFang SC,sans-serif" font-size="11" fill="#888">内存</text><text x="616" y="226" font-family="-apple-system,PingFang SC,sans-serif" font-size="23" font-weight="700" fill="#34c759">82%</text>',
  '<text x="846" y="200" font-family="-apple-system,PingFang SC,sans-serif" font-size="11" fill="#888">负载</text><text x="846" y="226" font-family="-apple-system,PingFang SC,sans-serif" font-size="23" font-weight="700" fill="#ff9500">2.14</text>',
  '<rect x="140" y="250" width="452" height="150" rx="10" fill="#fbfbfd" stroke="#e4e6ec"/><rect x="608" y="250" width="452" height="150" rx="10" fill="#fbfbfd" stroke="#e4e6ec"/>',
  '<rect x="140" y="412" width="452" height="120" rx="10" fill="#fbfbfd" stroke="#e4e6ec"/><rect x="608" y="412" width="452" height="120" rx="10" fill="#fbfbfd" stroke="#e4e6ec"/>',
  '<rect x="140" y="544" width="920" height="140" rx="10" fill="#fbfbfd" stroke="#e4e6ec"/>',
  '<text x="156" y="278" font-family="-apple-system,PingFang SC,sans-serif" font-size="12.5" font-weight="600" fill="#1c1c1e">GPU 显存</text><text x="156" y="316" font-family="-apple-system,PingFang SC,sans-serif" font-size="23" font-weight="700" fill="#bf5af2">24%</text><rect x="156" y="336" width="420" height="4" rx="2" fill="#eee"/><rect x="156" y="336" width="100" height="4" rx="2" fill="#bf5af2"/><text x="156" y="362" font-family="-apple-system,PingFang SC,sans-serif" font-size="11" fill="#888">3.84 G / 16 G · 486 MHz · 52°C</text>',
  '<text x="624" y="278" font-family="-apple-system,PingFang SC,sans-serif" font-size="12.5" font-weight="600" fill="#1c1c1e">内存压力</text><text x="624" y="316" font-family="-apple-system,PingFang SC,sans-serif" font-size="23" font-weight="700" fill="#ff9500">2.14</text><text x="624" y="362" font-family="-apple-system,PingFang SC,sans-serif" font-size="11" fill="#888">内存压力 正常 · 交换 1.50 G / 4 G</text>',
  '<text x="156" y="440" font-family="-apple-system,PingFang SC,sans-serif" font-size="12.5" font-weight="600" fill="#1c1c1e">磁盘</text><text x="156" y="474" font-family="-apple-system,PingFang SC,sans-serif" font-size="14" font-weight="600" fill="#0a84ff">↓ 3.2 MB/s　↑ 1.1 MB/s</text><text x="156" y="504" font-family="-apple-system,PingFang SC,sans-serif" font-size="11" fill="#888">容量 402 G / 1 T · 忙碌 18%</text>',
  '<text x="624" y="440" font-family="-apple-system,PingFang SC,sans-serif" font-size="12.5" font-weight="600" fill="#1c1c1e">内存</text><text x="624" y="474" font-family="-apple-system,PingFang SC,sans-serif" font-size="23" font-weight="700" fill="#34c759">82%</text><text x="624" y="504" font-family="-apple-system,PingFang SC,sans-serif" font-size="11" fill="#888">已用 13.2 G / 16 G</text>',
  '<text x="156" y="572" font-family="-apple-system,PingFang SC,sans-serif" font-size="12.5" font-weight="600" fill="#1c1c1e">CPU 趋势</text><polyline points="156,660 220,640 300,648 380,620 470,630 560,600 650,612 760,588 860,600 960,576 1040,590" fill="none" stroke="#0a84ff" stroke-width="2"/>',
  '</g>',
  '<rect x="560" y="742" width="160" height="46" rx="16" fill="#fff" fill-opacity=".72" stroke="#d8dbe4"/>',
  '<rect x="574" y="752" width="26" height="26" rx="7" fill="#4facfe"/><rect x="606" y="752" width="26" height="26" rx="7" fill="#34c759"/><rect x="638" y="752" width="26" height="26" rx="7" fill="#ffb340"/><rect x="670" y="752" width="26" height="26" rx="7" fill="#bf5af2"/><rect x="702" y="752" width="26" height="26" rx="7" fill="#64d2ff"/>',
  '</svg>',
].join("");

export function mockDesktopImage(): string {
  return "data:image/svg+xml;charset=utf-8," + encodeURIComponent(DESKTOP_SVG);
}

const delay = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

const OCR_BLOCKS = [
  { text: "差旅费用报销单", confidence: 0.98, line: 0, pixel: { x: 30, y: 20, w: 180, h: 30 } },
  { text: "申请人：林小满·产品设计部", confidence: 0.96, line: 1, pixel: { x: 30, y: 95, w: 260, h: 24 } },
  { text: "手机号：13800138000", confidence: 0.97, line: 2, pixel: { x: 30, y: 150, w: 220, h: 24 } },
  { text: "邮箱：lin.xiaoman@example.com", confidence: 0.94, line: 3, pixel: { x: 30, y: 205, w: 300, h: 24 } },
  { text: "银行卡号：6222021234567890123", confidence: 0.93, line: 4, pixel: { x: 30, y: 260, w: 320, h: 24 } },
];

export function mockOcrResult(): OcrResult {
  return {
    width: 620,
    height: 402,
    text: OCR_BLOCKS.map((block) => block.text).join("\n"),
    blocks: OCR_BLOCKS,
    barcodes: [{ payload: "https://yilan.app/reimburse/TK-20261218", symbology: "二维码" }],
    candidates: [
      { category: "phone", text: "13800138000", blockIndex: 2, pixel: { x: 110, y: 148, w: 140, h: 28 } },
      { category: "email", text: "lin.xiaoman@example.com", blockIndex: 3, pixel: { x: 80, y: 203, w: 220, h: 28 } },
      { category: "bank_card", text: "6222021234567890123", blockIndex: 4, pixel: { x: 110, y: 258, w: 240, h: 28 } },
    ],
  };
}

const BASE_STYLE = {
  color: "#FF3B30",
  lineWidth: 4,
  filled: false,
  dashed: false,
  fontSize: 24,
  bold: true,
  block: 8,
  blurRadius: 8,
  feather: 0,
  opacity: 0.3,
  arrowStyle: "standard" as const,
  smooth: false,
};

let serial = 1;
function ann(kind: ToolKind, x: number, y: number, w: number, h: number, extra: { text?: string; color?: string; fontSize?: number; feather?: number; anchor?: Annotation["anchor"] } = {}): Annotation {
  const style = { ...BASE_STYLE, ...(extra.color ? { color: extra.color } : {}), ...(extra.fontSize ? { fontSize: extra.fontSize } : {}), ...(extra.feather !== undefined ? { feather: extra.feather } : {}) };
  return {
    id: serial++,
    kind,
    start: { x, y },
    end: { x: x + w, y: y + h },
    points: [],
    text: extra.text ?? "",
    rotation: 0,
    style,
    z: serial,
    ...(extra.anchor ? { anchor: extra.anchor } : {}),
  };
}

/** 标注态演示标注（屏幕本地点 = 选区原点 + 相对坐标）。 */
function sceneAnnotations(area: Rect, variant: "annotate" | "options" | "text" | "pinEdit"): Annotation[] {
  const { x, y } = area;
  if (variant === "options") {
    return [
      ann("spotlight", x + 34, y + 470, 280, 96, { feather: 0 }),
      ann("rectangle", x + 48, y + 128, 290, 104, { color: "#0A84FF" }),
      ann("arrow", x + 470, y + 206, 230, 46, { color: "#FF9500" }),
      ann("text", x + 560, y + 452, 120, 30, { text: "双击改字", fontSize: 24 }),
      ann("bubble", x + 600, y + 500, 180, 48, { text: "拖四角缩放" }),
      ann("watermark", x + 846, y + 140, 60, 24, { text: "Yilan", anchor: "middleRight" }),
    ];
  }
  const base = [
    ann("ellipse", x + 20, y + 112, 140, 52, { color: "#34C759" }),
    ann("rectangle", x + 14, y + 170, 458, 92),
    ann("arrow", x + 490, y + 232, 190, 44, { color: "#FF9500" }),
    ann("text", x + 560, y + 486, 240, 30, { text: "CPU 偏高，先看这个进程" }),
    ann("number", x + 450, y + 166, 26, 26, { text: "1" }),
    ann("number", x + 450, y + 258, 26, 26, { text: "2" }),
    ann("mosaic", x + 498, y + 286, 116, 36),
    ann("highlight", x + 34, y + 296, 300, 20),
    ann("bubble", x + 56, y + 424, 200, 48, { text: "这里要点两下" }),
    ann("watermark", x + 846, y + 368, 60, 24, { text: "Yilan", anchor: "middleRight" }),
  ];
  if (variant === "text") {
    return [
      ann("bubble", x + 86, y + 62, 200, 48, { text: "这里要点两下" }),
      ann("rectangle", x + 44, y + 196, 176, 38),
      ann("number", x + 56, y + 136, 26, 26, { text: "1" }),
      ann("number", x + 56, y + 248, 26, 26, { text: "2" }),
    ];
  }
  return base;
}

export interface DemoScene {
  selection?: Rect | null;
  annotations?: Annotation[];
  tool?: ToolKind | null;
  textEdit?: { x: number; y: number; value: string } | null;
  ocr?: OcrFlowState;
  scroll?: { phase: "running" | "done"; status: "success" | "partial" | "failed" | ""; mode: "auto" | "manual" | "up"; segments: number; heightPt: number; pixelW: number; pixelH: number; stitchedHeight: number | null; path: string; reason: string; message: string };
  multiRegions?: Rect[];
  quickActions?: { path: string; openWith: string; notice: string; error: string };
  cursor?: { x: number; y: number };
  hoverWindow?: WindowView;
  hoverRect?: Rect;
  fontSize?: number;
  color?: string;
  pickColorHex?: string;
}

/** 开发直达 demo=<view> 的预置状态（仅 dev mock 生效）。 */
export function demoScene(view: string): DemoScene | null {
  const area: Rect = { x: 120, y: 64, w: 960, h: 640 };
  const ocrSelection: Rect = { x: 140, y: 180, w: 620, h: 402 };
  const baseOcr: OcrFlowState = { open: false, runId: 0, phase: "idle", result: null, message: "", selection: null, history: [], continuous: false, reselect: false, options: { scale: 1, singleLine: false } };
  switch (view) {
    case "select":
      return { cursor: { x: 320, y: 280 } };
    case "window":
      return { cursor: { x: 560, y: 300 }, hoverWindow: MOCK_WINDOW, hoverRect: { x: MOCK_WINDOW.x, y: MOCK_WINDOW.y, w: MOCK_WINDOW.w, h: MOCK_WINDOW.h } };
    case "annotate":
      return { selection: area, tool: "rectangle", annotations: sceneAnnotations(area, "annotate"), color: "#FF3B30", fontSize: 24 };
    case "hints":
      return { selection: area, tool: "rectangle", annotations: sceneAnnotations(area, "annotate"), color: "#FF3B30", fontSize: 24 };
    case "options":
      return { selection: area, tool: "arrow", annotations: sceneAnnotations(area, "options"), color: "#FF9500", fontSize: 24 };
    case "text": {
      const textArea: Rect = { x: 150, y: 90, w: 900, h: 560 };
      return {
        selection: textArea,
        tool: "text",
        annotations: sceneAnnotations(textArea, "text"),
        textEdit: { x: textArea.x + 240, y: textArea.y + 190, value: "登录入口改到这里" },
        color: "#FF3B30",
        fontSize: 24,
      };
    }
    case "ocr-flow": {
      const result = mockOcrResult();
      return {
        selection: ocrSelection,
        ocr: {
          ...baseOcr,
          open: true,
          runId: 12,
          phase: "running",
          result: null,
          selection: ocrSelection,
          history: [{ id: 11, result: { ...result, text: "发布说明 v0.4.2 这次更新把截图从主面板里独立出来…" }, selection: ocrSelection, message: "" }],
        },
      };
    }
    case "ocr-panel": {
      const result = mockOcrResult();
      const prev = { ...result, text: "发布说明 v0.4.2 这次更新把截图从主面板里独立出来…" };
      return {
        selection: ocrSelection,
        ocr: { ...baseOcr, open: true, runId: 12, phase: "done", result, selection: ocrSelection, history: [{ id: 11, result: prev, selection: ocrSelection, message: "" }, { id: 12, result, selection: ocrSelection, message: "" }] },
      };
    }
    case "scroll":
      return {
        selection: { x: 210, y: 96, w: 760, h: 430 },
        scroll: {
          phase: "running",
          status: "",
          mode: "auto",
          segments: 0,
          heightPt: 0,
          pixelW: 0,
          pixelH: 0,
          stitchedHeight: null,
          path: "",
          reason: "",
          message: "正在逐段抓取并拼接…",
        },
      };
    case "multi":
      return {
        multiRegions: [
          { x: 136, y: 170, w: 456, h: 96 },
          { x: 600, y: 170, w: 456, h: 96 },
          { x: 136, y: 270, w: 456, h: 96 },
        ],
      };
    case "quick":
      return {
        selection: { x: 210, y: 118, w: 620, h: 380 },
        quickActions: { path: DEMO_PATH, openWith: "预览", notice: "", error: "" },
        pickColorHex: "#0A84FF",
      };
    case "pin-edit": {
      const pinArea: Rect = { x: 0, y: 0, w: 1280, h: 800 };
      return { tool: "rectangle", annotations: sceneAnnotations(pinArea, "pinEdit"), color: "#FF3B30", fontSize: 24 };
    }
    default:
      return null;
  }
}

let installed = false;
type Args = Record<string, unknown>;
const handlers: Record<string, (args: Args) => unknown> = {
  snip_begin: () => true,
  snip_capture_begin: () => ({ sessionId: "mock-capture", displayId: 0, scale: 1 }),
  snip_overlay_backdrop: () => ({ image: mockDesktopImage(), windows: [MOCK_WINDOW] }),
  snip_permission_status: () => ({ screen_recording: true, accessibility: true }),
  snip_control_at: () => null,
  snip_capture_regions: () => ({ path: DEMO_PATH.replace("Snipaste_2026-12-23_21-36-12", "Snipaste_multi"), pixelW: 1280, pixelH: 300, scale: 1, bytes: 120000, regions: 2, gapPx: 16, saved: true }),
  snip_commit: (args) => ({ path: DEMO_PATH, pixelW: 620, pixelH: 380, scale: 1, bytes: 148000, annotations: Array.isArray(args.annotations) ? (args.annotations as unknown[]).length : 0, saved: true, quickActions: true }),
  snip_overlay_copy_text: () => null,
  snip_cancel: () => true,
  snip_pick_save_directory: () => DEMO_PATH.slice(0, DEMO_PATH.lastIndexOf("/")),
  snip_scroll_capture: async () => {
    await sleep(1200);
    return { segments: 5, pixelW: 1280, pixelH: 3200, heightPt: 3200, path: DEMO_PATH, bytes: 512000, reason: "", message: "已保存到 " + DEMO_PATH, status: "success", stitchedHeight: 3200, mode: "auto", maxHeight: 0, log: [] };
  },
  snip_scroll_stop: () => true,
  snip_scroll_finish: () => true,
  snip_open_file: () => null,
  snip_reveal_path: () => null,
  snip_copy_path: () => null,
  snip_open_with: () => null,
  snip_ocr: async () => {
    await sleep(600);
    return mockOcrResult();
  },
  snip_pin_from_selection: () => 1,
  snip_upload: () => ({ url: "https://yilan.app/u/demo", copied: "https://yilan.app/u/demo", format: "markdown", path: DEMO_PATH }),
  snip_pin_edit: (args) => (args.action === "backdrop" ? { image: mockDesktopImage(), width: 1280, height: 800, scale: 1 } : true),
  snip_history_backdrop: () => ({ image: mockDesktopImage(), annotations: [], selection: { x: 0, y: 0, w: 1280, h: 800 }, scale: 1, width: 1280, height: 800, mode: "region" }),
  snip_output_options: () => ({
    presets: [
      { slug: "none", label: "无", description: "保持原图" },
      { slug: "padding", label: "留白", description: "四周加背景留白" },
      { slug: "rounded", label: "圆角留白", description: "留白 + 圆角" },
      { slug: "shadow", label: "阴影留白", description: "留白 + 阴影" },
      { slug: "card", label: "卡片", description: "留白 + 圆角 + 阴影" },
    ],
    defaultPreset: "none",
    background: "#ffffff",
  }),
  snip_sheet_open: (args) => {
    const kind = args.kind === "pin-manager" ? "pin-manager" : "history-gallery";
    window.location.href = `?overlay=${kind}&display=0&scale=1`;
    return null;
  },
  snip_sheet_close: () => null,
  snip_combine_history: (args: Args): { historyId: string; path: string; pixelW: number; pixelH: number; bytes: number; scale: number; mode: string } => {
    void args;
    return { historyId: "mock-combine-" + Date.now(), path: DEMO_PATH, pixelW: 1280, pixelH: 1600, bytes: 200000, scale: 1, mode: "combine" };
  },
  snip_transform_history: () => ({ historyId: "mock-transform-" + Date.now(), path: DEMO_PATH, pixelW: 800, pixelH: 1280, bytes: 150000, scale: 1, mode: "transform" }),
  snip_history_remove: () => true,
  snip_history_copy: () => true,
  snip_history_reveal: () => true,
  snip_pin_list: () => [],
  snip_pin_action: () => true,
  snip_pin_hide_all: () => true,
  snip_pin_restore: () => true,
};

export function installSnipDevMock(): void {
  if (!isMockMode || installed) return;
  installed = true;
  const host = window as unknown as { __TAURI_INTERNALS__?: Record<string, unknown> };
  const existing = host.__TAURI_INTERNALS__ ?? {};
  host.__TAURI_INTERNALS__ = {
    ...existing,
    invoke: async (cmd: string, args: Args = {}) => {
      const handler = handlers[cmd];
      if (!handler) throw new Error(`snip dev mock 未实现命令：${cmd}`);
      return handler(args);
    },
  };
}

/** keep delay referenced for callers that want a deferred mock response. */
export const mockDelay = delay;
