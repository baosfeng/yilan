/// 均匀消耗线（even pace）的 UI 侧纯函数 —— 与 `crates/yilan-core/src/billing/pace.rs` 同一口径。
/// 后端契约未新增字段（不新增命令类型）：UI 用快照里的 `duration_secs` / `resets_at_ms` / `remaining`
/// 以 `snapshot.generated_ms` 为「现在」现场计算。两边的边界向量由各自单测逐条锁定。
import type { WindowView } from "./types";

/// 判定「在均匀线上」的容差（1 个百分点），与 core `PACE_TOLERANCE` 一致。
export const PACE_TOLERANCE = 0.01;

export type PaceState = "ahead" | "behind" | "on_pace";

export interface Pace {
  expected_remaining: number;
  actual_remaining: number;
  /// `expected_remaining - actual_remaining`；正 = 消耗超前。
  deviation: number;
  state: PaceState;
}

export function classifyDeviation(deviation: number): PaceState {
  if (deviation >= PACE_TOLERANCE) return "ahead";
  if (deviation <= -PACE_TOLERANCE) return "behind";
  return "on_pace";
}

/// 显式字段版：与 core `pace_at` 同口径；缺失 / 越界一律 `null`（不伪造对照线）。
export function paceAt(
  remaining: number | null | undefined,
  durationSecs: number | null | undefined,
  resetsAtMs: number | null | undefined,
  nowMs: number,
): Pace | null {
  if (remaining == null || !Number.isFinite(remaining)) return null;
  if (remaining < 0 || remaining > 1) return null;
  if (durationSecs == null || !Number.isFinite(durationSecs) || durationSecs <= 0) return null;
  if (resetsAtMs == null || !Number.isFinite(resetsAtMs)) return null;
  const durationMs = durationSecs * 1000;
  const expected = Math.min(1, Math.max(0, (resetsAtMs - nowMs) / durationMs));
  const deviation = expected - remaining;
  return {
    expected_remaining: expected,
    actual_remaining: remaining,
    deviation,
    state: classifyDeviation(deviation),
  };
}

/// 单个窗口的 pace；缺 `resets_at_ms` / `duration_secs` / `remaining` 时为 null。
export function paceForWindow(window: WindowView, nowMs: number): Pace | null {
  return paceAt(window.remaining, window.duration_secs, window.resets_at_ms, nowMs);
}

/// 合并卡的 pace：同一窗口多账号「均匀线」按与剩余聚合相同的权重取加权平均，再与合并后的实际剩余比较。
/// `windows` 是参与聚合的账号窗口（与 `weights` 一一对应）。
export function mergedPace(
  windows: WindowView[],
  weights: number[],
  actualRemaining: number | null | undefined,
  nowMs: number,
): Pace | null {
  if (actualRemaining == null || !Number.isFinite(actualRemaining)) return null;
  if (actualRemaining < 0 || actualRemaining > 1) return null;
  let expectedSum = 0;
  let weightSum = 0;
  windows.forEach((window, index) => {
    const pace = paceForWindow(window, nowMs);
    if (!pace) return;
    const weight = weights[index] != null && weights[index] > 0 && Number.isFinite(weights[index]) ? weights[index] : 1;
    expectedSum += pace.expected_remaining * weight;
    weightSum += weight;
  });
  if (weightSum <= 0) return null;
  const expected = expectedSum / weightSum;
  const deviation = expected - actualRemaining;
  return {
    expected_remaining: expected,
    actual_remaining: actualRemaining,
    deviation,
    state: classifyDeviation(deviation),
  };
}

/// 收起态行内短标签：`↑ 12pt`（超前）/ `↓ 8pt`（落后）/ `持平`。
export function paceShort(pace: Pace | null | undefined): string {
  if (!pace) return "";
  if (pace.state === "on_pace") return "持平";
  const points = Math.round(Math.abs(pace.deviation) * 100);
  return `${pace.state === "ahead" ? "↑" : "↓"} ${points}pt`;
}

/// 完整解释（tooltip / aria-label）：当前消耗相对均匀线是超前还是落后。
export function paceTitle(pace: Pace | null | undefined): string {
  if (!pace) return "";
  const pct = (value: number) => `${(value * 100).toFixed(1)}%`;
  const points = Math.round(Math.abs(pace.deviation) * 100);
  const state =
    pace.state === "ahead" ? `消耗超前 ${points} 个百分点` : pace.state === "behind" ? `消耗落后 ${points} 个百分点` : "与均匀线持平";
  return `均匀线应剩 ${pct(pace.expected_remaining)} · 实际剩余 ${pct(pace.actual_remaining)} · ${state}（竖线 = 均匀线）`;
}

/// 原型行内状态文案：↑ 超前 / ↓ 落后 / 持平。
export function paceLabel(pace: Pace | null | undefined): string {
  if (!pace) return "";
  if (pace.state === "ahead") return "↑ 超前";
  if (pace.state === "behind") return "↓ 落后";
  return "持平";
}

/// 三列窄卡片只放箭头（标题给完整解释）。
export function paceArrow(pace: Pace | null | undefined): string {
  if (!pace) return "";
  if (pace.state === "ahead") return "↑";
  if (pace.state === "behind") return "↓";
  return "";
}
