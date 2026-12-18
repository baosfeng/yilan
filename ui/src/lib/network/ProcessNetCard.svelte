<script lang="ts">
  import Card from "../Card.svelte";
  import { formatBytesShort, formatRate } from "../format";
  import { networkProcessHistory, type NetworkProcessHistory } from "../system/api";
  import type { ProcessTraffic } from "../types";
  import NetworkRateCurve from "./NetworkRateCurve.svelte";

  let { top, enabled = true }: { top: ProcessTraffic[]; enabled?: boolean } = $props();

  type Mode = "app" | "process";
  interface Row {
    key: string;
    mode: Mode;
    name: string;
    pid?: number;
    rx_bps: number;
    tx_bps: number;
    rx_bytes: number | null;
    tx_bytes: number | null;
    processCount?: number;
  }
  interface Selected extends Row {}

  const REFRESH_MS = 5_000;
  const DETAIL_MINUTES = 5;

  let mode = $state<Mode>("app");
  let query = $state("");
  let history = $state<NetworkProcessHistory | null>(null);
  let failed = $state(false);
  let selected = $state<Selected | null>(null);
  let detail = $state<NetworkProcessHistory | null>(null);
  let detailLoading = $state(false);
  let detailFailed = $state(false);
  let detailSeq = 0;

  $effect(() => {
    let alive = true;
    const load = () => {
      networkProcessHistory(60)
        .then((next) => {
          if (!alive) return;
          history = next;
          failed = false;
        })
        .catch(() => {
          if (alive) failed = true;
        });
    };
    load();
    const timer = setInterval(load, REFRESH_MS);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  let rows: Row[] = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const matches = (name: string, pid?: number) =>
      q === "" || name.toLowerCase().includes(q) || (pid !== undefined && String(pid).includes(q));
    if (mode === "app") {
      if (history && history.apps.length > 0) {
        return history.apps
          .map((app): Row => ({
            key: `app:${app.name}`,
            mode: "app",
            name: app.name,
            rx_bps: app.rx_bps,
            tx_bps: app.tx_bps,
            rx_bytes: app.rx_bytes,
            tx_bytes: app.tx_bytes,
            processCount: app.process_count,
          }))
          .filter((row) => matches(row.name))
          .slice(0, 10);
      }
      // 历史尚未落库（首拍前）回退到既有实时 Top10；总量未知显示「—」。
      return top
        .map((process): Row => ({
          key: `live:${process.pid}:${process.name}`,
          mode: "app",
          name: process.name,
          rx_bps: process.rx,
          tx_bps: process.tx,
          rx_bytes: null,
          tx_bytes: null,
        }))
        .filter((row) => matches(row.name, row.pid))
        .slice(0, 10);
    }
    if (!history) return [];
    return history.processes
      .map((process): Row => ({
        key: `pid:${process.pid}`,
        mode: "process",
        name: process.name,
        pid: process.pid,
        rx_bps: process.rx_bps,
        tx_bps: process.tx_bps,
        rx_bytes: process.rx_bytes,
        tx_bytes: process.tx_bytes,
      }))
      .filter((row) => matches(row.name, row.pid))
      .slice(0, 10);
  });

  const emptyText = $derived.by(() => {
    if (!enabled) return "进程网络采集已关闭（可在 设置 → 系统 开启）";
    if (failed) return "进程网络历史读取失败 —";
    if (query.trim() !== "") return "没有匹配的进程";
    if (mode === "process") return "暂无进程级历史 —";
    return top.length === 0 ? "采样中…" : "暂无进程流量 —";
  });

  const detailSummary = $derived.by(() => {
    const sel = selected;
    if (!sel) return null;
    const h = detail;
    if (h) {
      if (sel.mode === "app") {
        const app = h.apps.find((item) => item.name === sel.name);
        if (app) {
          return { rx_bps: app.rx_bps, tx_bps: app.tx_bps, rx_bytes: app.rx_bytes, tx_bytes: app.tx_bytes };
        }
      } else {
        const proc = h.processes.find((item) => item.pid === sel.pid);
        if (proc) {
          return { rx_bps: proc.rx_bps, tx_bps: proc.tx_bps, rx_bytes: proc.rx_bytes, tx_bytes: proc.tx_bytes };
        }
      }
    }
    return { rx_bps: sel.rx_bps, tx_bps: sel.tx_bps, rx_bytes: sel.rx_bytes, tx_bytes: sel.tx_bytes };
  });

  async function open(row: Row) {
    selected = { ...row };
    detail = null;
    detailFailed = false;
    detailLoading = true;
    const seq = ++detailSeq;
    try {
      const next = await networkProcessHistory(
        DETAIL_MINUTES,
        row.mode === "process" ? { pid: row.pid } : { name: row.name },
      );
      if (seq !== detailSeq) return;
      detail = next;
      detailLoading = false;
    } catch {
      if (seq !== detailSeq) return;
      detailFailed = true;
      detailLoading = false;
    }
  }

  function closeDetail() {
    detailSeq += 1;
    selected = null;
    detail = null;
    detailLoading = false;
    detailFailed = false;
  }

  function switchMode(next: Mode) {
    if (mode === next) return;
    mode = next;
    closeDetail();
  }
</script>

<Card title="进程流量" accent="cyan">
  {#snippet right()}
    <span class="muted">{enabled ? "按实时速率 · Top 10" : "采集已关闭"}</span>
  {/snippet}
  <div class="toolbar">
    <div class="modes" role="group" aria-label="进程流量聚合方式">
      <button
        type="button"
        class:on={mode === "app"}
        aria-pressed={mode === "app"}
        onclick={() => switchMode("app")}
      >按应用</button>
      <button
        type="button"
        class:on={mode === "process"}
        aria-pressed={mode === "process"}
        onclick={() => switchMode("process")}
      >按进程</button>
    </div>
    <input
      class="search"
      type="search"
      placeholder="搜索进程名或 PID"
      aria-label="搜索进程流量"
      bind:value={query}
    />
  </div>
  {#if rows.length === 0}
    <p class="empty">{emptyText}</p>
  {:else}
    <div class="toplist">
      {#each rows as row, i (row.key)}
        <button
          type="button"
          class="toprow"
          class:selected={selected?.key === row.key}
          aria-pressed={selected?.key === row.key}
          onclick={() => open(row)}
        >
          <span class="rank">{i + 1}</span>
          <span class="pname" title={row.name}>
            {row.name}{#if row.mode === "process"}<em class="pid">#{row.pid}</em>{/if}
          </span>
          <span class="pval">
            <span class="rx">↓{formatBytesShort(row.rx_bps)}</span>
            <span class="tx">↑{formatBytesShort(row.tx_bps)}</span>
          </span>
        </button>
      {/each}
    </div>
  {/if}
  {#if selected}
    <div class="detail">
      <div class="detail-head">
        <div class="detail-title">
          <strong>{selected.name}</strong>
          {#if selected.mode === "process" && selected.pid !== undefined}
            <span class="muted">PID {selected.pid}</span>
          {:else if selected.mode === "app"}
            <span class="muted">同名合并{selected.processCount ? ` · ${selected.processCount} 个进程` : ""}</span>
          {/if}
        </div>
        <button type="button" class="close" aria-label="关闭进程详情" onclick={closeDetail}>×</button>
      </div>
      <div class="detail-metrics">
        <div class="metric">
          <span class="muted">当前下行</span>
          <strong class="blue">{formatRate(detailSummary?.rx_bps ?? selected.rx_bps)}</strong>
        </div>
        <div class="metric">
          <span class="muted">当前上行</span>
          <strong class="violet">{formatRate(detailSummary?.tx_bps ?? selected.tx_bps)}</strong>
        </div>
        <div class="metric">
          <span class="muted">近 5 分钟 ↓</span>
          <strong>
            {detailSummary && detailSummary.rx_bytes !== null && detailSummary.rx_bytes !== undefined
              ? formatBytesShort(detailSummary.rx_bytes)
              : "—"}
          </strong>
        </div>
        <div class="metric">
          <span class="muted">近 5 分钟 ↑</span>
          <strong>
            {detailSummary && detailSummary.tx_bytes !== null && detailSummary.tx_bytes !== undefined
              ? formatBytesShort(detailSummary.tx_bytes)
              : "—"}
          </strong>
        </div>
      </div>
      <NetworkRateCurve
        points={detail?.series ?? []}
        loading={detailLoading}
        failed={detailFailed}
        minutes={DETAIL_MINUTES}
      />
    </div>
  {/if}
</Card>

<style>
  .muted { color: var(--ink-3); font-size: 11px; }

  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin: 0 0 5px;
  }

  .modes {
    display: inline-flex;
    gap: 1px;
    padding: 1px;
    border-radius: 7px;
    background: rgba(15, 23, 42, 0.05);
  }

  .modes button {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 10px;
    line-height: 1.4;
    padding: 1px 7px;
    border-radius: 6px;
  }

  .modes button.on {
    background: var(--card);
    color: var(--ink);
    font-weight: 650;
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.1);
  }

  .search {
    flex: 0 1 170px;
    min-width: 90px;
    height: 22px;
    padding: 0 7px;
    border: 1px solid rgba(15, 23, 42, 0.1);
    border-radius: 6px;
    background: transparent;
    color: var(--ink);
    font-size: 11px;
    outline: none;
  }

  .search:focus { border-color: var(--blue); }
  .search::placeholder { color: var(--ink-3); }

  .blue { color: var(--blue); }
  .violet { color: var(--violet); }

  .empty { margin: 8px 0; font-size: 12px; color: var(--ink-3); }

  .toplist {
    display: grid;
    grid-template-columns: 1fr 1fr;
    grid-template-rows: repeat(5, auto);
    grid-auto-flow: column;
    column-gap: 16px;
    row-gap: 2px;
  }

  .toprow {
    display: grid;
    grid-template-columns: 12px minmax(0, 1fr) auto;
    align-items: baseline;
    gap: 5px;
    font-size: 11px;
    line-height: 1.3;
    color: inherit;
    text-align: left;
    font-family: inherit;
    border: 0;
    background: transparent;
    padding: 1px 2px;
    border-radius: 4px;
    cursor: pointer;
    min-width: 0;
  }

  .toprow:hover { background: rgba(15, 23, 42, 0.04); }
  .toprow.selected { background: rgba(15, 23, 42, 0.07); }

  .rank {
    color: var(--ink-3);
    font-size: 10px;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .pname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink);
  }

  .pid {
    font-style: normal;
    color: var(--ink-3);
    font-size: 9px;
    margin-left: 4px;
    font-variant-numeric: tabular-nums;
  }

  .pval {
    display: inline-flex;
    gap: 5px;
    font-size: 10px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .pval .rx { color: var(--blue); }
  .pval .tx { color: var(--violet); }

  .detail {
    margin-top: 8px;
    padding-top: 7px;
    border-top: 1px solid rgba(15, 23, 42, 0.08);
  }

  .detail-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .detail-title {
    display: inline-flex;
    align-items: baseline;
    gap: 7px;
    min-width: 0;
  }

  .detail-title strong {
    font-size: 12px;
    font-weight: 650;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .close {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 14px;
    line-height: 1;
    padding: 0 3px;
    cursor: pointer;
  }

  .close:hover { color: var(--ink); }

  .detail-metrics {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 3px 12px;
    margin: 4px 0 5px;
  }

  .metric {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px;
    min-width: 0;
  }

  .metric strong {
    font-size: 11px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
