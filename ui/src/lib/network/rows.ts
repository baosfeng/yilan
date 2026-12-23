/// 进程流量榜的纯数据整形：历史摘要（按应用 / 按进程）与实时兜底 → 统一行模型。
import type { NetworkAppSummary, NetworkProcessHistory, NetworkProcessSummary } from "../system/api";
import { procMatches, procMeta } from "../system/processMeta.ts";
import type { ProcessTraffic } from "../types";

export type NetMode = "app" | "process";

export interface NetRow {
  key: string;
  mode: NetMode;
  name: string;
  pid?: number;
  /// 同名合并时的全部 PID（搜索 PID 命中与 title 展示）。
  pids: number[];
  rx_bps: number;
  tx_bps: number;
  rx_bytes: number | null;
  tx_bytes: number | null;
  processCount?: number;
}

const TOP_LIMIT = 10;

function byRate(a: NetRow, b: NetRow): number {
  return b.rx_bps + b.tx_bps - (a.rx_bps + a.tx_bps) || a.name.localeCompare(b.name);
}

function appRow(app: NetworkAppSummary, pids: number[]): NetRow {
  return {
    key: `app:${app.name}`,
    mode: "app",
    name: app.name,
    pids,
    rx_bps: app.rx_bps,
    tx_bps: app.tx_bps,
    rx_bytes: app.rx_bytes,
    tx_bytes: app.tx_bytes,
    processCount: app.process_count,
  };
}

function processRow(proc: NetworkProcessSummary): NetRow {
  return {
    key: `pid:${proc.pid}`,
    mode: "process",
    name: proc.name,
    pid: proc.pid,
    pids: [proc.pid],
    rx_bps: proc.rx_bps,
    tx_bps: proc.tx_bps,
    rx_bytes: proc.rx_bytes,
    tx_bytes: proc.tx_bytes,
  };
}

/// 按应用聚合：同名进程的 PID 集合从 processes 反查；历史尚未落库（首拍前）回退实时 Top10，
/// 此时总量未知（null → UI「—」）。
export function appRows(history: NetworkProcessHistory | null, liveTop: ProcessTraffic[]): NetRow[] {
  if (history && history.apps.length > 0) {
    const pidsByApp = new Map<string, number[]>();
    for (const proc of history.processes) {
      const list = pidsByApp.get(proc.name) ?? [];
      list.push(proc.pid);
      pidsByApp.set(proc.name, list);
    }
    return history.apps
      .map((app) => appRow(app, pidsByApp.get(app.name) ?? []))
      .sort(byRate)
      .slice(0, TOP_LIMIT);
  }
  return liveTop
    .map((proc): NetRow => ({
      key: `live:${proc.pid}:${proc.name}`,
      mode: "app",
      name: proc.name,
      pid: proc.pid,
      pids: [proc.pid],
      rx_bps: proc.rx,
      tx_bps: proc.tx,
      rx_bytes: null,
      tx_bytes: null,
    }))
    .sort(byRate)
    .slice(0, TOP_LIMIT);
}

/// 按进程：同一 PID 一条，按实时速率降序 Top10。
export function processRows(history: NetworkProcessHistory | null): NetRow[] {
  if (!history) return [];
  return history.processes.map(processRow).sort(byRate).slice(0, TOP_LIMIT);
}

/// 搜索匹配中文名 / 英文名 / 别名 / PID（应用行用同名合并的全部 PID）。
export function rowMatches(row: NetRow, query: string): boolean {
  if (query.trim() === "") return true;
  if (procMatches(row.name, row.pid ?? null, query)) return true;
  return row.pids.some((pid) => String(pid).includes(query.trim()));
}

/// 行 title：中文名（英文名）· 同名合并 N 个进程 · PID …
export function rowTitle(row: NetRow): string {
  const m = procMeta(row.name);
  if (row.mode === "process" && row.pid !== undefined) {
    return `${m.zh}（${row.name}）· PID ${row.pid} · 点击查看详情`;
  }
  const count = row.processCount ?? row.pids.length;
  const pids = row.pids.length > 0 ? ` · PID ${row.pids.join(" / ")}` : "";
  return `${m.zh}（${row.name}）· 同名合并 ${count} 个进程${pids} · 点击查看详情`;
}

/// 点击行的路由参数：应用行带 app 名；进程行另带 mode/pid。
export function rowParams(row: NetRow): Record<string, string> {
  const params: Record<string, string> = { app: row.name };
  if (row.mode === "process" && row.pid !== undefined) {
    params.mode = "process";
    params.pid = String(row.pid);
  }
  return params;
}

/// 去掉单位里的空格，列表里「↓1.32M」与原型一致。
export function compactBytes(text: string): string {
  return text.replace(" ", "");
}
