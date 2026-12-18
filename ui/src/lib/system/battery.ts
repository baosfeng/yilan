// 电池卡片的纯展示逻辑（M16.4）：状态文案 / ETA / 功率；与 core `battery_state`、`battery_eta_text` 同口径。
import type { BatteryHealth, BatteryStats, BatteryState } from "../types";

/// 电池状态：优先后端归一化的 `state`；旧 payload 缺省时按字段回退（与 core 同口径）。
export function batteryState(battery: BatteryStats | null | undefined): BatteryState | null {
  if (!battery) return null;
  if (battery.state) return battery.state;
  if (battery.charging) return "charging";
  if (battery.on_ac && battery.percent >= 100) return "full";
  return "discharging";
}

/// 剩余时间（分钟）→ 「3 小时 12 分」；不可得 / 0 → 「—」。
export function formatMinutes(minutes: number | null | undefined): string {
  if (minutes === null || minutes === undefined || !Number.isFinite(minutes) || minutes <= 0) return "—";
  const hours = Math.floor(minutes / 60);
  const rest = Math.round(minutes % 60);
  if (hours === 0) return `${rest} 分钟`;
  return rest === 0 ? `${hours} 小时` : `${hours} 小时 ${rest} 分`;
}

/// 电池 ETA 文案：充电「充满还需 X」/ 放电「剩余 X」/ 满电「已充满」；取不到时间显示「—」。
export function batteryEtaText(
  battery: BatteryStats | null | undefined,
  health: BatteryHealth | null | undefined,
): string {
  const state = batteryState(battery);
  if (state === "charging") return `充满还需 ${formatMinutes(battery?.time_to_full_min)}`;
  if (state === "full") return "已充满";
  if (state === "discharging") return `剩余 ${formatMinutes(health?.time_remaining_min)}`;
  return "—";
}

/// 功率文案：有符号 power_w 取绝对值，一位小数 + W；缺值「—」。
export function batteryPowerText(health: BatteryHealth | null | undefined): string {
  const watts = health?.power_w;
  if (watts === null || watts === undefined || !Number.isFinite(watts)) return "—";
  return `${Math.abs(watts).toFixed(1)} W`;
}
