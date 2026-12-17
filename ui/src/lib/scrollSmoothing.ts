/// 平滑滚动纯计算（无 DOM 依赖，node --test 直接可测）。
/// 语义见 docs/m15-gap/general.md §3.1：speedGain 放大单次 wheel 位移，minStep 是单次事件位移下限，
/// duration 是 cubic ease-out 的时长，reverse 反转方向。

export interface SmoothingConfig {
  enabled: boolean;
  speedGain: number;
  duration: number;
  minStep: number;
  reverse: boolean;
}

export interface WheelScrollContext {
  deltaX: number;
  deltaY: number;
  /// WheelEvent.deltaMode：0 像素 / 1 行 / 2 页。
  deltaMode: number;
  ctrlKey?: boolean;
  /// deltaMode=2 时一页的高度（通常取滚动容器 clientHeight）。
  viewportHeight?: number;
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
}

/// WheelEvent 的 line 模式按 16px/行换算。
export const WHEEL_LINE_PX = 16;

function clamp(value: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, value));
}

export function normalizeWheelDelta(deltaY: number, deltaMode: number, viewportHeight: number): number {
  if (!Number.isFinite(deltaY)) return 0;
  if (deltaMode === 1) return deltaY * WHEEL_LINE_PX;
  if (deltaMode === 2) return deltaY * Math.max(1, viewportHeight);
  return deltaY;
}

/// 返回本次 wheel 应滚动的像素位移；返回 null 表示不接管，交还原生滚动。
export function wheelScrollDelta(context: WheelScrollContext, config: SmoothingConfig): number | null {
  if (!config.enabled) return null;
  /// 捏合缩放 / 横向滚动（含触控板左右滑）交还原生。
  if (context.ctrlKey) return null;
  if (Math.abs(context.deltaX) > Math.abs(context.deltaY)) return null;
  const raw = normalizeWheelDelta(context.deltaY, context.deltaMode, context.viewportHeight ?? 0);
  if (!Number.isFinite(raw) || raw === 0) return null;
  const gain = clamp(config.speedGain, 0.1, 10, 1);
  const minStep = clamp(config.minStep, 0, 100, 0.5);
  let delta = Math.sign(raw) * Math.max(Math.abs(raw) * gain, minStep);
  if (config.reverse) delta = -delta;
  const maxScroll = Math.max(0, context.scrollHeight - context.clientHeight);
  /// 容器不可纵向滚动，或已在边界继续向外：交还原生（保留系统橡皮筋/回弹）。
  if (maxScroll <= 0) return null;
  if (delta < 0 && context.scrollTop <= 0) return null;
  if (delta > 0 && context.scrollTop >= maxScroll) return null;
  return delta;
}

export function clampScrollTop(top: number, scrollHeight: number, clientHeight: number): number {
  const maxScroll = Math.max(0, scrollHeight - clientHeight);
  if (!Number.isFinite(top)) return 0;
  return Math.min(maxScroll, Math.max(0, top));
}

/// cubic ease-out：起步快、收尾慢。
export function easeOutCubic(t: number): number {
  const x = Math.min(1, Math.max(0, t));
  return 1 - (1 - x) ** 3;
}

export interface SmoothFrameInput {
  from: number;
  to: number;
  elapsed: number;
  duration: number;
}

/// 计算某一帧的 scrollTop 与是否结束；duration<=0 视为立即到位。
export function smoothScrollFrame(input: SmoothFrameInput): { top: number; done: boolean } {
  const { from, to, elapsed, duration } = input;
  if (!(duration > 0) || elapsed >= duration) return { top: to, done: true };
  if (!(elapsed > 0)) return { top: from, done: false };
  return { top: from + (to - from) * easeOutCubic(elapsed / duration), done: false };
}
