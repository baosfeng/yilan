/// 敏感内容掩码（M16.4 · G8）纯 TS 逻辑：30 秒显式显示计时，不碰 DOM。

export const SECRET_MASK = "•••••• 已隐藏";
/// 显式「显示」后自动回掩码的时间（毫秒）；与 core `REVEAL_MS` 同口径。
export const REVEAL_MS = 30_000;

export interface RevealState {
  id: string | null;
  expiresAt: number;
}

export function createReveal(): RevealState {
  return { id: null, expiresAt: 0 };
}

/// 显式显示某条：从现在起 30 秒后可读（同一时刻只允许一条）。
export function beginReveal(_state: RevealState, id: string, now: number): RevealState {
  return { id, expiresAt: now + REVEAL_MS };
}

export function clearRevealState(): RevealState {
  return createReveal();
}

/// 当前仍可见的条目 id；到期 / 时钟回拨之外的过期都视为隐藏。
export function visibleRevealId(state: RevealState, now: number): string | null {
  if (!state.id) return null;
  return now < state.expiresAt ? state.id : null;
}

/// 距离自动回掩码还剩多少毫秒（0 = 已到期 / 未显示）。
export function revealRemaining(state: RevealState, now: number): number {
  if (!state.id) return 0;
  return Math.max(0, state.expiresAt - now);
}
