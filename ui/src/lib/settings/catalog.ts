/// 侧栏 11 分类与设置项索引（契约 §1 表 + §2 的 76 行；M14 起三页改为真实页面，索引跟随页面行）。
/// 这里是「搜索」与「空态计划项」的唯一真源：加分类 / 加行只改本文件。
import type { SectionId } from "./types";

export type SectionGroup = "常规" | "功能" | "系统";

export interface SectionDef {
  id: SectionId;
  label: string;
  group: SectionGroup;
  /// 页头副标题（老口径，契约 §1 表）。
  subtitle: string;
  /// P0 = 本里程碑可用；P1/P2 = 空态页，文案写明随哪个里程碑落地。
  phase: "P0" | "P1" | "P2";
  /// 互传在 M7 未开工前不进侧栏，但仍可用 ?tab=transfer 直达。
  hidden?: boolean;
  /// 空态页顶部一句「什么时候会有」。
  pending?: string;
}

export const SECTIONS: SectionDef[] = [
  { id: "general", label: "通用", group: "常规", subtitle: "启动行为、额度提醒、通知与显示排序", phase: "P0" },
  { id: "appearance", label: "外观", group: "常规", subtitle: "主题与渲染帧率档", phase: "P0" },
  { id: "providers", label: "额度 Provider", group: "功能", subtitle: "启用只影响查询与展示，凭据保留；三类额度通知", phase: "P0" },
  { id: "clipboard", label: "剪贴板", group: "功能", subtitle: "面板唤起、采集范围、操作通知与权限", phase: "P0" },
  { id: "capture", label: "截图与贴图", group: "功能", subtitle: "截图、标注、贴图与截图完成通知的默认参数", phase: "P0" },
  { id: "transfer", label: "局域网互传", group: "功能", subtitle: "接收目录、免配对窗口与传输完成通知", phase: "P2", hidden: true, pending: "该页随 M7 局域网互传一起落地" },
  { id: "notifications", label: "通知与音效", group: "功能", subtitle: "通知权限、应用内音量与音效库；事件行跟随功能页", phase: "P0" },
  { id: "token", label: "Token 用量", group: "功能", subtitle: "会话目录、索引状态与解压工具", phase: "P0" },
  { id: "system", label: "系统", group: "系统", subtitle: "采样周期与面板显示项", phase: "P0" },
  { id: "permissions", label: "系统权限", group: "系统", subtitle: "五类授权集中一处", phase: "P0" },
  { id: "about", label: "关于", group: "系统", subtitle: "版本信息与项目地址", phase: "P0" },
];

export const GROUPS: SectionGroup[] = ["常规", "功能", "系统"];

/// 侧栏实际渲染的项：hidden 的留在表里（直达路由与分期不丢），但默认不占位。
export function visibleSections(): SectionDef[] {
  return SECTIONS.filter((s) => !s.hidden);
}

export function sectionById(id: string): SectionDef | undefined {
  return SECTIONS.find((s) => s.id === id);
}

export function isSectionId(id: string | null): id is SectionId {
  return !!id && SECTIONS.some((s) => s.id === id);
}

/// 设置项：`key` 有值的行在页面上带 DOM 锚点，搜索命中后可直接滚到并高亮。
export interface SettingItem {
  id: string;
  section: SectionId;
  sectionLabel: string;
  label: string;
  key?: string;
  keywords: string[];
}

type Raw = [SectionId, string, string?];

const RAW: Raw[] = [
  ["general", "开机自启动"],
  ["general", "额度用尽提醒", "billingAlerts"],
  ["general", "数值单位", "numberUnit"],
  ["general", "快捷模板", "menubarTemplate"],
  ["general", "菜单栏密度", "menubarDensity"],
  ["general", "菜单栏单位档", "menubarUnit"],
  ["general", "菜单栏标签档", "menubarLabelStyle"],
  ["general", "菜单栏布局", "menubarLayout"],
  ["general", "逐项自定义前缀", "menubarCustomLabels"],
  ["general", "每指标模板", "menubarMetricTemplates"],
  ["general", "菜单栏 sparkline 指标", "menubarSparkline"],
  ["general", "菜单栏显示 CPU", "menubarShowsCPU"],
  ["general", "菜单栏指标（勾选 + 顺序）", "menubarMetrics"],
  ["general", "面板分页顺序", "panelTabs"],
  ["general", "菜单栏超限告警"],
  ["general", "平滑滚动参数", "smoothing"],
  ["general", "面板展开收起事件行"],
  ["appearance", "主题", "theme"],
  ["appearance", "玻璃拟态"],
  ["appearance", "渲染帧率", "renderTier"],
  ["providers", "provider 启用开关", "providerList"],
  ["providers", "凭据配置 / 替换 / 清除"],
  ["providers", "实例增删改名"],
  ["providers", "刷新节奏（只读）"],
  ["providers", "额度提醒（事件行）", "billingAlertEvent"],
  ["providers", "额度恢复（事件行）", "billingResetEvent"],
  ["providers", "额度回升（事件行）", "billingRecoveryEvent"],
  ["providers", "回升最小百分点", "recoveryMinPercent"],
  ["clipboard", "呼出面板快捷键", "clipHotkey"],
  ["clipboard", "面板位置", "clipPanelPosition"],
  ["clipboard", "面板最后位置", "clipLastPosition"],
  ["clipboard", "置顶项位置", "clipPinTo"],
  ["clipboard", "面板高度", "clipPanelHeight"],
  ["clipboard", "快速粘贴（⌘1–⌘9）"],
  ["clipboard", "暂停采集"],
  ["clipboard", "采集模式", "captureMode"],
  ["clipboard", "图片文字识别"],
  ["clipboard", "最大条数", "maxItems"],
  ["clipboard", "保留天数", "retentionDays"],
  ["clipboard", "忽略的应用", "ignoredApps"],
  ["clipboard", "存储（占用 / 上限 / 清空）", "clipStorage"],
  ["clipboard", "剪贴板访问 + 辅助功能权限"],
  ["clipboard", "剪贴板动作事件行"],
  ["clipboard", "链接视觉预览", "linkPreview"],
  ["clipboard", "口令锁屏（设置 / 清除口令）", "clipLock"],
  ["clipboard", "空闲自动锁定", "lockTimeout"],
  ["clipboard", "导出包含敏感条目"],
  ["capture", "截图快捷键（六个）", "snipHotkeys"],
  ["capture", "仅复制时同时保存"],
  ["capture", "提交后默认动作", "afterCaptureAction"],
  ["capture", "提交后快速动作条", "showQuickActions"],
  ["capture", "用配置 App 打开", "openWith"],
  ["capture", "输出格式", "saveFormat"],
  ["capture", "JPEG 质量", "jpegQuality"],
  ["capture", "快速保存目录", "quickSaveDir"],
  ["capture", "输出增强预设", "outputPreset"],
  ["capture", "输出背景色", "outputBackground"],
  ["capture", "命名模板", "namingTemplate"],
  ["capture", "最近截图历史条数", "historyLimit"],
  ["capture", "标注默认（色 / 线宽 / 虚线 / 字号）", "annotation"],
  ["capture", "滚轮调数值"],
  ["capture", "长截图模式与最大高度"],
  ["capture", "贴图默认透明度", "pinAlpha"],
  ["capture", "可恢复贴图数", "pinRecoverable"],
  ["capture", "图片文件优先显示图像"],
  ["capture", "识别后贴图"],
  ["capture", "工具条（提示 / 位置 / 常驻 / 动作）"],
  ["capture", "截图完成事件行"],
  ["capture", "屏幕录制权限"],
  ["transfer", "接收目录"],
  ["transfer", "免配对开关"],
  ["transfer", "免配对窗口时长"],
  ["transfer", "剩余倒计时 / 重新计时"],
  ["transfer", "体积阈值"],
  ["transfer", "传输完成事件行"],
  ["notifications", "系统通知权限", "notifyPermission"],
  ["notifications", "应用内音量", "inAppVolume"],
  ["notifications", "内建音效（咔哒）"],
  ["notifications", "自定义音效库"],
  ["notifications", "系统告警（阈值 / 持续 / 冷却）", "systemAlert"],
  ["notifications", "GPU 使用率告警", "systemAlert-gpuUsage"],
  ["notifications", "内存压力告警", "systemAlert-memoryPressure"],
  ["notifications", "网络断开告警", "systemAlert-networkDown"],
  ["notifications", "SMART 磁盘健康告警", "systemAlert-smartStatus"],
  ["notifications", "恢复默认（八类 + 音量）"],
  ["token", "会话目录", "sessionsDir"],
  ["token", "索引状态", "tokenIndex"],
  ["token", "重建索引", "tokenRebuild"],
  ["token", "定价快照", "tokenPricing"],
  ["token", "解压工具", "decompressor"],
  ["system", "采样周期", "sampleInterval"],
  ["system", "传感器历史（10s 节流 / 24h 保留）", "sensorHistoryEnabled"],
  ["system", "进程网络历史", "processNetEnabled"],
  ["system", "进程网络采样间隔", "processNetInterval"],
  ["system", "面板显示项（CPU / GPU / 内存 / 磁盘 / 温度）", "panelCpu"],
  ["system", "面板显示 CPU", "panelCpu"],
  ["system", "面板显示 GPU", "panelGpu"],
  ["system", "面板显示内存", "panelMemory"],
  ["system", "面板显示磁盘", "panelDisk"],
  ["system", "显示 SoC 温度", "panelThermal"],
  ["permissions", "屏幕录制", "permission-screen_recording"],
  ["permissions", "辅助功能", "permission-accessibility"],
  ["permissions", "通知权限", "permission-notifications"],
  ["permissions", "剪贴板权限", "permission-clipboard"],
  ["permissions", "开机自启", "permission-autostart"],
  ["permissions", "刷新权限快照", "permissionRefresh"],
  ["about", "版本 / 构建号 / 项目地址 / 退出"],
  ["about", "检查更新（未接入更新源）"],
];

/// 搜索补充词：只放用户会脱口而出、标题里没有的同义词。
const EXTRA: Record<string, string[]> = {
  额度用尽提醒: ["提醒", "阈值"],
  主题: ["深色", "浅色", "暗色", "dark", "light"],
  渲染帧率: ["帧率", "性能", "省电"],
  provider启用开关: ["额度", "provider"],
  呼出面板快捷键: ["热键", "快捷键", "hotkey"],
  面板位置: ["位置", "屏幕", "主屏", "活动窗口", "cursorScreen", "mainScreen", "activeWindow", "lastPosition", "上次位置"],
  面板最后位置: ["位置", "lastPosition", "重置", "拖动"],
  置顶项位置: ["置顶", "置底", "pinTo", "pin", "收藏"],
  面板高度: ["高度", "尺寸", "紧凑", "加高", "compact", "tall", "standard"],
  最大条数: ["条数", "容量"],
  保留天数: ["保留", "天数", "过期"],
  忽略的应用: ["白名单", "忽略", "应用"],
  截图快捷键: ["截图", "快捷键"],
  快速保存目录: ["目录", "路径", "保存"],
  应用内音量: ["音量", "声音"],
  自定义音效库: ["音效", "声音", "上传"],
  面板显示项: ["面板", "显示项"],
  索引状态: ["索引", "事件数", "扫描"],
  重建索引: ["重建", "重新索引", "rebuild"],
  定价快照: ["定价", "快照", "刷新", "立即刷新", "litellm", "pricing"],
  解压工具: ["解压", "zstd"],
  采样周期: ["采样", "间隔", "频率"],
  进程网络历史: ["进程", "网络", "nettop", "流量"],
  进程网络采样间隔: ["进程", "网络", "采样", "间隔"],
  屏幕录制: ["录屏", "截图权限", "tcc"],
  辅助功能: ["辅助", "粘贴", "accessibility"],
  开机自启: ["自启", "登录项", "launchagent"],
};

export const ITEMS: SettingItem[] = RAW.map(([section, label, key], index) => ({
  id: `${section}-${index}`,
  section,
  sectionLabel: sectionById(section)?.label ?? section,
  label,
  key,
  keywords: EXTRA[label.replace(/[（(].*$/, "").replace(/[ /]/g, "")] ?? [],
}));

export function itemsOfSection(section: SectionId): SettingItem[] {
  return ITEMS.filter((item) => item.section === section);
}
