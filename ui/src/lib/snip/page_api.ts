/** 截图页数据入口：mock 模式走内存合成数据（无真实屏幕数据），否则走 Tauri 命令。 */

import { isMockMode } from "../mock";
import * as api from "./api";
import type {
  CombineLayout,
  HistoryListResult,
  HistoryOutputResult,
  HistoryReopenResult,
  PinView,
} from "./api";

async function mockSnip() {
  return (await import("../mock")).mockSnip;
}

export async function fetchHistory(): Promise<HistoryListResult> {
  if (isMockMode) return (await mockSnip()).list();
  return api.listSnipHistory();
}

export async function fetchPins(): Promise<PinView[]> {
  if (isMockMode) return (await mockSnip()).pins();
  return api.listPins();
}

export async function reopenHistory(id: string): Promise<HistoryReopenResult> {
  if (isMockMode) return (await mockSnip()).reopen(id);
  return api.reopenSnipHistory(id);
}

export async function removeHistory(id: string): Promise<boolean> {
  if (isMockMode) return (await mockSnip()).remove(id);
  return api.removeSnipHistory(id);
}

export async function copyHistory(id: string): Promise<boolean> {
  if (isMockMode) return (await mockSnip()).copy();
  return api.copySnipHistory(id);
}

export async function revealHistory(id: string): Promise<boolean> {
  if (isMockMode) return (await mockSnip()).reveal(id);
  return api.revealSnipHistory(id);
}

export async function combineHistory(
  ids: string[],
  layout: CombineLayout,
  gap: number,
  background: string | null,
): Promise<HistoryOutputResult> {
  if (isMockMode) return (await mockSnip()).combine(ids, layout, gap, background);
  return api.combineSnipHistory(ids, layout, gap, background ?? undefined);
}

export async function transformHistory(
  id: string,
  rotate: number | null,
  scalePercent: number | null,
): Promise<HistoryOutputResult> {
  if (isMockMode) return (await mockSnip()).transform(id, rotate, scalePercent);
  return api.transformSnipHistory(id, rotate ?? undefined, scalePercent ?? undefined);
}

export async function pinAction(id: number, action: string): Promise<boolean> {
  if (isMockMode) return (await mockSnip()).pinAction(id, action);
  return api.pinAction(id, action);
}

export async function hideAllPins(): Promise<void> {
  if (isMockMode) {
    (await mockSnip()).pinAction(0, "hideAll");
    return;
  }
  await api.hideAllPins();
}

export async function restorePins(): Promise<void> {
  if (isMockMode) {
    (await mockSnip()).pinRestore();
    return;
  }
  await api.restorePins();
}
