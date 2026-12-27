<script lang="ts">
  import { untrack } from "svelte";
  import { formatBytesShort, formatRate } from "../format";
  import { networkProcessHistory, type NetworkProcessHistory } from "../system/api";
  import type { MetricsSnapshot } from "../types";
  import { procMeta } from "../system/processMeta";
  import ProcessIcon from "../system/ProcessIcon.svelte";
  import NetworkRateCurve from "./NetworkRateCurve.svelte";
  import { href, navigate, route } from "../router.svelte";
  import { appRows, compactBytes, processRows, rowParams, rowTitle, type NetMode, type NetRow } from "./rows";

  /// 网络进程详情（原型 panel/02-network-process.html）：?tab=network&detail=network-process&app=<名或下标>[&mode=process&pid=…]。
  let { snap, enabled = true, refreshKey = 0 }: { snap: MetricsSnapshot | null; enabled?: boolean; refreshKey?: number } = $props();

  const DETAIL_MINUTES = 5;
  const REFRESH_MS = 5_000;

  /// 模式来自路由参数；app 既支持原型里的下标（?app=0 深链）也支持真实应用名。
  const mode = $derived<NetMode>(route.params.mode === "process" ? "process" : "app");
  let history = $state<NetworkProcessHistory | null>(null);
  let failed = $state(false);
  let detail = $state<NetworkProcessHistory | null>(null);
  let detailLoading = $state(false);
  let detailFailed = $state(false);
  let detailSeq = 0;
  let lastDetailKey = "";

  async function loadHistory(): Promise<void> {
    try {
      const next = await networkProcessHistory(60);
      history = next;
      failed = false;
    } catch {
      failed = true;
    }
  }

  $effect(() => {
    let alive = true;
    const tickLoad = () => {
      if (alive) void loadHistory();
    };
    tickLoad();
    const timer = setInterval(tickLoad, REFRESH_MS);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  /// ⌘R 刷新（D1）：历史榜与当前选中进程的近 5 分钟明细一起重拉。
  $effect(() => {
    const key = refreshKey;
    if (key <= 0) return;
    untrack(() => {
      void loadHistory();
      const row = selected;
      if (row) {
        lastDetailKey = row.key;
        void loadDetail(row);
      }
    });
  });

  const rows = $derived<NetRow[]>(
    mode === "process"
      ? processRows(history)
      : appRows(history, snap?.network?.top_processes.slice(0, 10) ?? []),
  );

  /// 选中行：?pid= → ?app=<名> → ?app=<下标> → 第一行（与原型默认选中的兜底一致）。
  const selected = $derived.by((): NetRow | null => {
    if (rows.length === 0) return null;
    const app = route.params.app;
    if (mode === "process") {
      const pid = route.params.pid;
      if (pid !== undefined) {
        const hit = rows.find((row) => String(row.pid) === pid);
        if (hit) return hit;
      }
      if (app !== undefined) return rows.find((row) => row.name === app) ?? rows[0];
    } else if (app !== undefined) {
      if (/^\d+$/.test(app)) {
        const indexed = rows[Number(app)];
        if (indexed) return indexed;
      }
      const hit = rows.find((row) => row.name === app);
      if (hit) return hit;
    }
    return rows[0];
  });

  const selectedKey = $derived(selected?.key ?? "");

  $effect(() => {
    const key = selectedKey;
    const row = selected;
    if (!row) {
      lastDetailKey = "";
      detail = null;
      detailLoading = false;
      detailFailed = false;
      return;
    }
    if (key === lastDetailKey) return;
    lastDetailKey = key;
    void loadDetail(row);
  });

  async function loadDetail(row: NetRow) {
    const seq = ++detailSeq;
    detail = null;
    detailLoading = true;
    detailFailed = false;
    try {
      const next = await networkProcessHistory(
        DETAIL_MINUTES,
        row.mode === "process" && row.pid !== undefined ? { pid: row.pid } : { name: row.name },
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

  /// 近 5 分钟累计来自明细摘要；当前速率直接用刷新中的榜行，保证实时。
  const detailSummary = $derived.by(() => {
    const row = selected;
    const h = detail;
    if (!row || !h) return { rx_bytes: null as number | null, tx_bytes: null as number | null };
    if (row.mode === "app") {
      const app = h.apps.find((item) => item.name === row.name);
      if (app) return { rx_bytes: app.rx_bytes, tx_bytes: app.tx_bytes };
    } else {
      const proc = h.processes.find((item) => item.pid === row.pid);
      if (proc) return { rx_bytes: proc.rx_bytes, tx_bytes: proc.tx_bytes };
    }
    return { rx_bytes: null as number | null, tx_bytes: null as number | null };
  });

  const count = $derived(selected ? (selected.processCount ?? selected.pids.length) : null);

  const loadingText = $derived(!enabled ? "进程网络采集已关闭（可在 设置 → 系统 开启）" : failed ? "进程网络历史读取失败 —" : "载入进程流量…");

  function pick(row: NetRow) {
    navigate("network", { detail: "network-process", params: rowParams(row), replace: true });
  }

  function back() {
    navigate("network", { detail: null });
  }
</script>

<div class="rd rd-panel" data-view="panel/network-process" data-od-id="np-root">
  <div class="ph-page ph-net">
    <div class="ph-n-backbar" data-od-id="np-backbar">
      <a class="ph-btn ghost" data-od-id="np-back" href={href("network", { detail: null })} aria-label="返回进程流量列表" onclick={(event) => { event.preventDefault(); back(); }}>
        <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M10 3 5 8l5 5" /></svg>进程流量
      </a>
      <span class="ph-n-crumb" data-od-id="np-crumb">
        <span class="ph-n-crumb-k">{mode === "app" ? "按应用 /" : "按进程 /"}</span>
        {#if selected}
          <ProcessIcon name={selected.name} crumb />
          <b>{procMeta(selected.name).zh}</b>
        {:else}
          <b>—</b>
        {/if}
      </span>
      <span class="ph-spring"></span>
      <a class="ph-n-detail-close" data-od-id="np-close" href={href("network", { detail: null })} aria-label="关闭进程详情" title="关闭并返回网络页" onclick={(event) => { event.preventDefault(); back(); }}>×</a>
    </div>

    {#if selected}
      {@const meta = procMeta(selected.name)}
      <section class="ph-card ph-n-detail" aria-label="进程流量详情" data-od-id="np-detail">
        <div class="ph-n-detail-head" data-od-id="np-detail-head">
          <ProcessIcon name={selected.name} large />
          <div class="ph-n-detail-title">
            <strong>{meta.zh}</strong>
            <span class="ph-n-detail-subline">
              <span class="ph-n-detail-raw">{selected.name}</span>
              <span class="ph-muted">{selected.mode === "app" ? `同名合并 · ${count ?? "—"} 个进程` : `pid ${selected.pid ?? "—"} · 单进程`}</span>
            </span>
          </div>
        </div>
        <div class="ph-n-dmetrics" data-od-id="np-metrics">
          <div class="ph-n-metric" data-od-id="np-metric-down"><span>当前下行</span><strong class="rx">{formatRate(selected.rx_bps)}</strong></div>
          <div class="ph-n-metric" data-od-id="np-metric-up"><span>当前上行</span><strong class="tx">{formatRate(selected.tx_bps)}</strong></div>
          <div class="ph-n-metric" data-od-id="np-metric-5m-down"><span>近 5 分钟 ↓</span><strong>{detailSummary.rx_bytes !== null ? formatBytesShort(detailSummary.rx_bytes) : "—"}</strong></div>
          <div class="ph-n-metric" data-od-id="np-metric-5m-up"><span>近 5 分钟 ↑</span><strong>{detailSummary.tx_bytes !== null ? formatBytesShort(detailSummary.tx_bytes) : "—"}</strong></div>
        </div>
        <NetworkRateCurve
          points={detail?.series ?? []}
          loading={detailLoading}
          failed={detailFailed}
          minutes={DETAIL_MINUTES}
          label={`${meta.zh}（${selected.name}）近 5 分钟下行 / 上行速率`}
        />
        <p class="ph-n-note-line" data-od-id="np-note">
          <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="5.6" /><path d="M8 7.2v3.4M8 5.2v.3" /></svg>
          {#if selected.mode === "app"}
            <span><b>同名合并</b>：按应用聚合时，{count ?? "—"} 个同名进程{selected.pids.length > 0 ? `（PID ${selected.pids.join(" / ")}）` : ""}的实时速率相加为一条；切到「按进程」可按 PID 查看各自的曲线。</span>
          {:else}
            <span><b>单进程</b>：按 PID 查看该进程近 5 分钟的实时速率曲线；同名进程合并请切到「按应用」。</span>
          {/if}
        </p>
      </section>
    {:else}
      <section class="ph-card ph-n-detail" aria-label="进程流量详情" data-od-id="np-detail">
        <p class="ph-n-empty">{loadingText}</p>
      </section>
    {/if}

    <section class="ph-card ph-n-proc" aria-label="进程流量列表" data-od-id="np-proc">
      <div class="ph-n-card-head" data-od-id="np-proc-head">
        <span class="ph-block-title">进程流量</span>
        <span class="ph-muted">按实时速率 · Top 10 · 点击切换详情</span>
      </div>
      {#if rows.length > 0}
        <div class="ph-n-toplist" data-od-id="np-proc-list">
          {#each rows as row, i (row.key)}
            {@const rowMeta = procMeta(row.name)}
            <button
              type="button"
              class="ph-n-prow"
              class:selected={selected?.key === row.key}
              aria-pressed={selected?.key === row.key}
              title={rowTitle(row)}
              onclick={() => pick(row)}
            >
              <span class="ph-n-rank">{i + 1}</span>
              <ProcessIcon name={row.name} />
              <span class="ph-n-pinfo">
                <span class="ph-n-pname">{rowMeta.zh}{#if row.mode === "process" && row.pid !== undefined}<em>#{row.pid}</em>{/if}</span>
                <span class="ph-n-pmeta">
                  <span class="ph-n-praw">{row.name}</span>
                  <span class="ph-n-pval"><span class="rx">↓{compactBytes(formatBytesShort(row.rx_bps))}</span><span class="tx">↑{compactBytes(formatBytesShort(row.tx_bps))}</span></span>
                </span>
              </span>
            </button>
          {/each}
        </div>
      {:else}
        <p class="ph-n-empty">{loadingText}</p>
      {/if}
    </section>
  </div>
</div>
