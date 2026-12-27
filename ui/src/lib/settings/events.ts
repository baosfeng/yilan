/// 通知事件表：逐字照抄 `crates/yilan-core/src/settings2/notify/mod.rs` 的 `default_config()` 与白名单。
import type { DeepPartial, NotifyEventConfig, NotifyEventId, NotifySettings, Settings } from "./types";

export interface EventDefaults extends NotifyEventConfig {
  enabled: boolean;
  sound: string;
  presentation: string;
  haptic: string;
}

export interface EventMeta {
  id: NotifyEventId;
  label: string;
  /// 事件源现状（M5/M3 已接的才真正会弹）。
  source: string;
  connected: boolean;
  /// core 的 postsSystemNotification：只有这 4 类可用系统通知方式。
  systemNotification: boolean;
  defaults: EventDefaults;
}

const base = (enabled: boolean, haptic: "off" | "standard" = "off"): EventDefaults => ({
  enabled,
  sound: "builtin",
  presentation: "bannerSound",
  haptic,
});

export const EVENTS: EventMeta[] = [
  { id: "billingAlert", label: "额度提醒", source: "已接", connected: true, systemNotification: true, defaults: base(true) },
  { id: "billingWindowReset", label: "额度恢复", source: "已接", connected: true, systemNotification: true, defaults: base(true) },
  { id: "billingRecovery", label: "额度回升", source: "已接", connected: true, systemNotification: true, defaults: base(true) },
  { id: "snipCaptured", label: "截图完成", source: "已接", connected: true, systemNotification: false, defaults: base(false, "standard") },
  { id: "clipboardAction", label: "剪贴板动作", source: "已接", connected: true, systemNotification: false, defaults: base(false, "standard") },
  { id: "transferFinished", label: "传输完成", source: "未接（互传已取消）", connected: false, systemNotification: true, defaults: base(false) },
  { id: "panelToggle", label: "面板展开收起", source: "已接", connected: true, systemNotification: false, defaults: base(false) },
  { id: "systemAlert", label: "系统告警", source: "已接", connected: true, systemNotification: true, defaults: base(false) },
];

export function eventById(id: string): EventMeta | undefined {
  return EVENTS.find((event) => event.id === id);
}

/// 事件键在 JSON 里摊在 notify 根上（core 用 flatten），缺字段回落事件默认。
export function resolveEvent(notify: NotifySettings, id: NotifyEventId): EventDefaults {
  const meta = eventById(id)!;
  const stored = notify[id];
  return {
    enabled: stored?.enabled ?? meta.defaults.enabled,
    sound: stored?.sound ?? meta.defaults.sound,
    presentation: stored?.presentation ?? meta.defaults.presentation,
    haptic: stored?.haptic ?? meta.defaults.haptic,
  };
}

/// 写回整条事件配置：四个字段都显式给，避免「写了不生效」的缺省歧义。
export function eventPatch(id: NotifyEventId, config: NotifyEventConfig): DeepPartial<Settings> {
  return { notify: { [id]: config } as unknown as NotifySettings };
}

/// 与 core 的 SOUNDS / PRESENTATIONS / HAPTICS 白名单一致。
export const SOUND_OPTIONS = [
  { id: "builtin", title: "内建" },
  { id: "custom", title: "自定义" },
];

/// 选项顺序以「仅横幅（静音）」为首选；值语义保持不变，事件默认仍由 core 决定。
export const PRESENTATIONS = [
  { id: "banner", title: "仅横幅（静音）" },
  { id: "bannerSound", title: "横幅+声音" },
  { id: "sound", title: "仅声音" },
  { id: "none", title: "不弹" },
];

/// 非系统通知事件（snipCaptured / clipboardAction / panelToggle）的提醒方式：
/// 只有提示音 / 静默两种；core 归一化保留 none。
export const APP_PRESENTATIONS = [
  { id: "bannerSound", title: "提示音" },
  { id: "none", title: "静默" },
];

export const HAPTICS = [
  { id: "off", title: "关" },
  { id: "standard", title: "标准" },
];
