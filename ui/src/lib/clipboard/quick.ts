/// Quick Mode 纯状态机（M16.2 · G2）：键盘事件在 UI 层；这里不碰 DOM，可单测。
///
/// 启用且面板聚焦时：按住配置的修饰键、重复按主键 → 每次把选中下移一位（不粘贴）；
/// 松开任一配置修饰键 → confirm（粘贴当前项并关面板）一次；Esc → cancel（不粘贴）。
/// confirm 后锁存，直到 reset()，避免按住修饰键期间重复 keyup 触发双粘贴。
export type QuickAction = "ignored" | "activate" | "next" | "confirm" | "cancel";

export interface QuickConfig {
  enabled: boolean;
  mainKey: string;
  modifiers: string[];
}

/// 修饰键规范化：option→alt、cmd/command→meta、control→ctrl；其余小写保留。
export function normalizeModifier(modifier: string): string | null {
  switch (modifier.trim().toLowerCase()) {
    case "alt":
    case "option":
      return "alt";
    case "meta":
    case "cmd":
    case "command":
      return "meta";
    case "ctrl":
    case "control":
      return "ctrl";
    case "shift":
      return "shift";
    case "fn":
      return "fn";
    default:
      return null;
  }
}

/// 从 clipboard.hotkey.* 生成状态机配置（未知修饰键丢弃；空主键 = 未配置）。
export function quickConfigFromHotkey(
  enabled: boolean,
  modifiers: readonly string[],
  key: string,
): QuickConfig {
  const normalized = Array.from(
    new Set(modifiers.map(normalizeModifier).filter((item): item is string => !!item)),
  );
  return { enabled, mainKey: key.trim().toLowerCase(), modifiers: normalized };
}

export class QuickModeState {
  active = false;
  confirmed = false;

  reset(): void {
    this.active = false;
    this.confirmed = false;
  }

  /// 主键按下（含按键自动重复）：第 1 次进入 active 并下移 1 位，之后每次继续下移 1 位。
  keydown(config: QuickConfig, key: string, pressedModifiers: readonly string[]): QuickAction {
    if (this.confirmed || !config.enabled) return "ignored";
    if (!config.mainKey || config.modifiers.length === 0) return "ignored";
    if (key.toLowerCase() !== config.mainKey) return "ignored";
    const pressed = new Set(
      pressedModifiers.map(normalizeModifier).filter((item): item is string => !!item),
    );
    if (!config.modifiers.every((modifier) => pressed.has(modifier))) return "ignored";
    if (this.active) return "next";
    this.active = true;
    return "activate";
  }

  /// 任意配置修饰键松开：仅 active 时确认一次；之后重复 keyup 忽略。
  keyupModifier(config: QuickConfig, modifier: string): QuickAction {
    if (!this.active || this.confirmed) return "ignored";
    const normalized = normalizeModifier(modifier);
    if (!normalized || !config.modifiers.includes(normalized)) return "ignored";
    this.active = false;
    this.confirmed = true;
    return "confirm";
  }

  /// Esc：仅 active 时取消；不锁存，后续按键照常可用。
  escape(): QuickAction {
    if (!this.active) return "ignored";
    this.active = false;
    return "cancel";
  }
}
