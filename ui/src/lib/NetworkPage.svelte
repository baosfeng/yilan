<script lang="ts">
  import type { MetricsSnapshot, WifiLink } from "./types";
  import { formatBytesShort, formatMbps, formatPercent, formatRate } from "./format";
  import Card from "./Card.svelte";
  import HistoryCurve from "./system/HistoryCurve.svelte";

  let {
    snap,
    rxHistory = [],
    txHistory = [],
  }: {
    snap: MetricsSnapshot | null;
    rxHistory?: number[];
    txHistory?: number[];
  } = $props();

  const net = $derived(snap?.network ?? null);
  const wifi = $derived(net?.wifi ?? null);
  const top = $derived(net?.top_processes.slice(0, 10) ?? []);
  const todayTotal = $derived(net ? net.today_rx + net.today_tx : 0);
  const todayRxShare = $derived(net && todayTotal > 0 ? net.today_rx / todayTotal : 0);
  const historySeries = [
    { key: "rx_bps" as const, label: "下行", color: "var(--blue)" },
    { key: "tx_bps" as const, label: "上行", color: "var(--violet)" },
  ];

  const wifiTone = $derived(
    wifi === null ? null : wifi.rssi >= -62 ? "good" : wifi.rssi >= -75 ? "fair" : "poor",
  );

  /// 历史点按各自序列的最大值归一化；不足两点时不出线。
  function sparkline(values: number[], w: number, h: number): string {
    if (values.length < 2) return "";
    let hi = 0;
    for (const v of values) hi = Math.max(hi, v);
    if (hi <= 0) hi = 1;
    return values
      .map((v, i) => {
        const x = (i / (values.length - 1)) * w;
        const y = h - Math.min(1, Math.max(0, v / hi)) * (h - 2) - 1;
        return `${i === 0 ? "M" : "L"}${x.toFixed(2)},${y.toFixed(2)}`;
      })
      .join(" ");
  }

  /// RSSI -92..-37 dBm 线性映射到 0..1，用于信号条与链路条。
  function rssiRatio(rssi: number): number {
    return Math.min(1, Math.max(0, (rssi + 92) / 55));
  }

  /// macOS 27 无位置权限时系统返回字面量 <redacted>，属真实值；对用户统一显示「已连接」。
  const REDACTED_SSID = "<redacted>";

  function displaySsid(link: WifiLink | null): string {
    if (link === null) return "—";
    const name = link.ssid.trim();
    return name === "" || name === REDACTED_SSID ? "已连接" : name;
  }

  const wifiName = $derived(displaySsid(wifi));
</script>

<div class="pagehead">
  <h1>网络</h1>
  <span class="muted">采样 1s · {snap?.process_count ?? "—"} 进程</span>
</div>

<Card title="实时速率" accent="blue">
  {#snippet right()}
    <span class="muted">{net ? `合计 ${formatRate(net.rx_rate + net.tx_rate)}` : "无数据"}</span>
  {/snippet}
  <div class="rates">
    <div class="rate">
      <span class="rate-label"><i class="arrow blue">↓</i>下行</span>
      <strong class="rate-value blue">{net ? formatRate(net.rx_rate) : "—"}</strong>
      <svg class="spark" viewBox="0 0 216 30" preserveAspectRatio="none">
        <path d={sparkline(rxHistory, 216, 30)} fill="none" stroke="var(--blue)" stroke-width="1.5" stroke-linejoin="round" />
      </svg>
    </div>
    <div class="rate">
      <span class="rate-label"><i class="arrow violet">↑</i>上行</span>
      <strong class="rate-value violet">{net ? formatRate(net.tx_rate) : "—"}</strong>
      <svg class="spark" viewBox="0 0 216 30" preserveAspectRatio="none">
        <path d={sparkline(txHistory, 216, 30)} fill="none" stroke="var(--violet)" stroke-width="1.5" stroke-linejoin="round" />
      </svg>
    </div>
  </div>
</Card>

<HistoryCurve title="速率历史" accent="blue" unit="rate" series={historySeries} />

<Card title="今日流量" accent="green">
  {#snippet right()}
    <span class="muted">合计 {net ? formatBytesShort(todayTotal) : "—"}</span>
  {/snippet}
  <div class="today">
    <div class="today-cell">
      <span class="muted">下行</span>
      <strong class="today-value green">{net ? formatBytesShort(net.today_rx) : "—"}</strong>
      <span class="share">{net ? formatPercent(todayRxShare) : "—"}</span>
    </div>
    <div class="today-cell">
      <span class="muted">上行</span>
      <strong class="today-value violet">{net ? formatBytesShort(net.today_tx) : "—"}</strong>
      <span class="share">{net ? formatPercent(1 - todayRxShare) : "—"}</span>
    </div>
  </div>
  <div class="splitbar">
    <span class="split-rx" style={`width:${Math.round(todayRxShare * 100)}%`}></span>
  </div>
</Card>

<Card title="进程 Top 10" accent="cyan">
  {#snippet right()}<span class="muted">按实时速率</span>{/snippet}
  {#if top.length === 0}
    <p class="empty">采样中…</p>
  {:else}
    <div class="toplist">
      {#each top as p, i (p.pid)}
        <div class="toprow">
          <span class="rank">{i + 1}</span>
          <span class="pname" title={p.name}>{p.name}</span>
          <span class="pval"><span class="rx">↓{formatBytesShort(p.rx)}</span><span class="tx">↑{formatBytesShort(p.tx)}</span></span>
        </div>
      {/each}
    </div>
  {/if}
</Card>

<Card title="Wi-Fi 链路" accent="cyan">
  {#snippet right()}
    <span class="muted">{wifi ? `信道 ${wifi.channel}` : "—"}</span>
  {/snippet}
  <div class="wifi">
    <span class="bars" class:good={wifiTone === "good"} class:fair={wifiTone === "fair"} class:poor={wifiTone === "poor"}>
      {#each [1, 2, 3, 4] as level (level)}
        <i
          class="bar"
          style={`height:${6 + level * 3}px`}
          class:on={wifi !== null && rssiRatio(wifi.rssi) >= level / 4 - 0.06}
        ></i>
      {/each}
    </span>
    <strong class="ssid">{wifiName}</strong>
    <span class="meter" class:good={wifiTone === "good"} class:fair={wifiTone === "fair"} class:poor={wifiTone === "poor"}>
      <span class="meter-fill" style={`width:${wifi ? Math.round(rssiRatio(wifi.rssi) * 100) : 0}%`}></span>
    </span>
    <span class="rssi">{wifi ? `${wifi.rssi} dBm` : "—"}</span>
    <span class="linkrate">{wifi ? formatMbps(wifi.tx_rate_mbps) : "—"}</span>
  </div>
</Card>

<style>
  .pagehead {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin: 2px 0 6px;
  }

  .pagehead h1 { font-size: 14px; margin: 0; font-weight: 650; }

  .muted { color: var(--ink-3); font-size: 11px; }

  .blue { color: var(--blue); }
  .violet { color: var(--violet); }
  .green { color: var(--green); }

  .rates {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
  }

  .rate {
    display: flex;
    flex-direction: column;
    gap: 0;
    min-width: 0;
  }

  .rate-label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--ink-2);
  }

  .arrow { font-style: normal; font-size: 11px; }

  .rate-value {
    font-size: 19px;
    font-weight: 650;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    line-height: 1.1;
  }

  .spark {
    width: 100%;
    height: 24px;
    display: block;
    margin-top: 2px;
  }

  .today {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
    margin-bottom: 5px;
  }

  .today-cell {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }

  .today-value {
    font-size: 15px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
  }

  .share { margin-left: auto; font-size: 10px; color: var(--ink-3); }

  .splitbar {
    display: flex;
    height: 6px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--violet) 30%, rgba(15, 23, 42, 0.06));
    overflow: hidden;
  }

  .split-rx { display: block; height: 100%; background: var(--green); }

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
  }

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

  .pval {
    display: inline-flex;
    gap: 5px;
    font-size: 10px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .pval .rx { color: var(--blue); }
  .pval .tx { color: var(--violet); }

  .wifi {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .bars {
    display: inline-flex;
    align-items: flex-end;
    gap: 2px;
    height: 18px;
  }

  .bar {
    display: block;
    width: 3px;
    border-radius: 1px;
    background: rgba(15, 23, 42, 0.12);
  }

  .bars.good .bar.on { background: var(--green); }
  .bars.fair .bar.on { background: var(--amber); }
  .bars.poor .bar.on { background: var(--red); }

  .ssid {
    font-size: 12px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meter {
    flex: 1 1 auto;
    min-width: 24px;
    height: 6px;
    border-radius: 3px;
    background: rgba(15, 23, 42, 0.08);
    overflow: hidden;
  }

  .meter-fill {
    display: block;
    height: 100%;
    border-radius: 3px;
    background: var(--green);
    transition: width 0.4s ease;
  }

  .meter.fair .meter-fill { background: var(--amber); }
  .meter.poor .meter-fill { background: var(--red); }

  .rssi,
  .linkrate {
    font-size: 10px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .linkrate { color: var(--ink-3); }
</style>