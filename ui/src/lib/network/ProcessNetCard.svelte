<script lang="ts">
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

<section class="n2-card n2-proc" aria-label="进程流量">
  <div class="n2-card-head">
    <span class="n2-block-title">进程流量</span>
    <span class="n2-meta">{enabled ? "按实时速率 · Top 10" : "采集已关闭"}</span>
  </div>
  <div class="n2-proc-ctl">
    <div class="n2-modes" role="group" aria-label="进程流量聚合方式">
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
    <label class="n2-search">
      <svg
        class="ic"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        aria-hidden="true"
      >
        <circle cx="7" cy="7" r="4.2" />
        <path d="m10.2 10.2 3 3" />
      </svg>
      <input
        type="search"
        placeholder="搜索进程名或 PID"
        aria-label="搜索进程流量"
        bind:value={query}
      />
    </label>
  </div>
  {#if rows.length === 0}
    <p class="n2-proc-empty">{emptyText}</p>
  {:else}
    <div class="n2-toplist">
      {#each rows as row, i (row.key)}
        <button
          type="button"
          class="n2-toprow"
          class:selected={selected?.key === row.key}
          aria-pressed={selected?.key === row.key}
          title={row.name}
          onclick={() => open(row)}
        >
          <span class="n2-rank">{i + 1}</span>
          <span class="n2-pname" title={row.mode === "process" ? `${row.name} · PID ${row.pid}` : row.name}>
            <span class="n2-pname-text">{row.name}</span>
            {#if row.mode === "process"}<em class="n2-pid">#{row.pid}</em>{/if}
          </span>
          <span class="n2-pval">
            <span class="rx">↓{formatBytesShort(row.rx_bps)}</span>
            <span class="tx">↑{formatBytesShort(row.tx_bps)}</span>
          </span>
        </button>
      {/each}
    </div>
  {/if}
  {#if selected}
    <div class="n2-detail">
      <div class="n2-detail-head">
        <div class="n2-detail-title">
          <strong>{selected.name}</strong>
          {#if selected.mode === "process" && selected.pid !== undefined}
            <span class="n2-meta">PID {selected.pid}</span>
          {:else if selected.mode === "app"}
            <span class="n2-meta">同名合并{selected.processCount ? ` · ${selected.processCount} 个进程` : ""}</span>
          {/if}
        </div>
        <button type="button" class="n2-detail-close" aria-label="关闭进程详情" onclick={closeDetail}>×</button>
      </div>
      <div class="n2-detail-metrics">
        <div class="n2-metric">
          <span class="n2-meta">当前下行</span>
          <strong class="rx">{formatRate(detailSummary?.rx_bps ?? selected.rx_bps)}</strong>
        </div>
        <div class="n2-metric">
          <span class="n2-meta">当前上行</span>
          <strong class="tx">{formatRate(detailSummary?.tx_bps ?? selected.tx_bps)}</strong>
        </div>
        <div class="n2-metric">
          <span class="n2-meta">近 5 分钟 ↓</span>
          <strong>
            {detailSummary && detailSummary.rx_bytes !== null && detailSummary.rx_bytes !== undefined
              ? formatBytesShort(detailSummary.rx_bytes)
              : "—"}
          </strong>
        </div>
        <div class="n2-metric">
          <span class="n2-meta">近 5 分钟 ↑</span>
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
</section>
