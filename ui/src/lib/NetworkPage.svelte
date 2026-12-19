<script lang="ts">
  import type { MetricsSnapshot, WifiLink } from "./types";
  import { formatBytesShort, formatMbps, formatPercent, formatRate } from "./format";
  import Card from "./Card.svelte";
  import HistoryCurve from "./system/HistoryCurve.svelte";
  import ProcessNetCard from "./network/ProcessNetCard.svelte";

  let {
    snap,
    rxHistory = [],
    txHistory = [],
    processNetEnabled = true,
  }: {
    snap: MetricsSnapshot | null;
    rxHistory?: number[];
    txHistory?: number[];
    processNetEnabled?: boolean;
  } = $props();

  const net = $derived(snap?.network ?? null);
  const wifi = $derived(net?.wifi ?? null);
  const top = $derived(net?.top_processes.slice(0, 10) ?? []);
  const todayTotal = $derived(net ? net.today_rx + net.today_tx : 0);
  const todayRxShare = $derived(net && todayTotal > 0 ? net.today_rx / todayTotal : 0);
  const historySeries = [
    { key: "rx_bps" as const, label: "下行", color: "var(--series-down)" },
    { key: "tx_bps" as const, label: "上行", color: "var(--series-up)" },
  ];

  /// 速率文案「8.34 MB/s」拆成数值与单位：数值 28px、单位 12px，量级一眼可读。
  function splitRate(text: string): { value: string; unit: string } {
    const cut = text.lastIndexOf(" ");
    return cut < 0 ? { value: text, unit: "" } : { value: text.slice(0, cut), unit: text.slice(cut + 1) };
  }
  const rxParts = $derived(splitRate(net ? formatRate(net.rx_rate) : "—"));
  const txParts = $derived(splitRate(net ? formatRate(net.tx_rate) : "—"));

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
      <span class="rate-label"><i class="arrow down">↓</i>下行</span>
      <div class="rate-main">
        <strong class="rate-value down">
          <span class="rate-num">{rxParts.value}</span>{#if rxParts.unit}<span class="rate-unit">{rxParts.unit}</span>{/if}
        </strong>
        <svg class="spark" viewBox="0 0 120 24" preserveAspectRatio="none" aria-hidden="true">
          <path d={sparkline(rxHistory, 120, 24)} fill="none" stroke="var(--series-down)" stroke-width="1.5" stroke-linejoin="round" />
        </svg>
      </div>
    </div>
    <div class="rate">
      <span class="rate-label"><i class="arrow up">↑</i>上行</span>
      <div class="rate-main">
        <strong class="rate-value up">
          <span class="rate-num">{txParts.value}</span>{#if txParts.unit}<span class="rate-unit">{txParts.unit}</span>{/if}
        </strong>
        <svg class="spark" viewBox="0 0 120 24" preserveAspectRatio="none" aria-hidden="true">
          <path d={sparkline(txHistory, 120, 24)} fill="none" stroke="var(--series-up)" stroke-width="1.5" stroke-linejoin="round" />
        </svg>
      </div>
    </div>
  </div>
</Card>

<HistoryCurve title="速率历史" accent="blue" unit="rate" series={historySeries} />

<Card title="今日流量" accent="blue">
  {#snippet right()}
    <span class="muted">合计 {net ? formatBytesShort(todayTotal) : "—"}</span>
  {/snippet}
  <div class="today">
    <div class="today-cell">
      <span class="today-label"><i class="dot down"></i>下行</span>
      <strong class="today-value down">{net ? formatBytesShort(net.today_rx) : "—"}</strong>
      <span class="share">{net ? formatPercent(todayRxShare) : "—"}</span>
    </div>
    <div class="today-cell">
      <span class="today-label"><i class="dot up"></i>上行</span>
      <strong class="today-value up">{net ? formatBytesShort(net.today_tx) : "—"}</strong>
      <span class="share">{net ? formatPercent(1 - todayRxShare) : "—"}</span>
    </div>
  </div>
  <div class="splitbar">
    <span class="split-rx" style={`width:${Math.round(todayRxShare * 100)}%`}></span>
  </div>
</Card>

<ProcessNetCard top={top} enabled={processNetEnabled} />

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
    <strong class="ssid" title={wifiName}>{wifiName}</strong>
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
    gap: 8px;
    margin: 0 0 6px;
  }

  .pagehead h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 700;
    letter-spacing: -0.01em;
    line-height: 1.25;
  }

  .muted {
    color: var(--ink-3);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }

  .down { color: var(--series-down); }
  .up { color: var(--series-up); }

  .rates {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }

  .rate {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .rate-label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
    font-weight: 500;
    line-height: 1.2;
    color: var(--ink-2);
  }

  .arrow { font-style: normal; font-size: 11px; line-height: 1; }

  .rate-main {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    min-width: 0;
  }

  .rate-value {
    flex: 0 0 auto;
    display: inline-flex;
    align-items: baseline;
    gap: 3px;
    font-family: var(--font-num);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .rate-num {
    font-size: 28px;
    font-weight: 680;
    letter-spacing: -0.025em;
    line-height: 1;
  }

  .rate-unit {
    font-family: var(--font-ui);
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0;
    color: var(--ink-3);
  }

  .spark {
    flex: 1 1 auto;
    min-width: 0;
    height: 22px;
    display: block;
    align-self: center;
    margin-bottom: 2px;
  }

  .today {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    margin-bottom: 4px;
  }

  .today-cell {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }

  .today-label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
    color: var(--ink-2);
    white-space: nowrap;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    display: inline-block;
    flex: 0 0 auto;
    background: var(--series-down);
  }

  .dot.up { background: var(--series-up); }

  .today-value {
    font-family: var(--font-num);
    font-size: 19px;
    font-weight: 680;
    letter-spacing: -0.02em;
    line-height: 1.1;
    font-variant-numeric: tabular-nums;
  }

  .share {
    margin-left: auto;
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .splitbar {
    display: flex;
    height: 5px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--series-up) 26%, var(--track));
    overflow: hidden;
  }

  .split-rx { display: block; height: 100%; background: var(--series-down); }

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
    flex: 0 0 auto;
  }

  .bar {
    display: block;
    width: 3px;
    border-radius: 1px;
    background: var(--fill-2);
  }

  .bars.good .bar.on { background: var(--success-fill); }
  .bars.fair .bar.on { background: var(--warning-fill); }
  .bars.poor .bar.on { background: var(--danger-fill); }

  .ssid {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--ink);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meter {
    flex: 1 1 auto;
    min-width: 24px;
    height: 5px;
    border-radius: 3px;
    background: var(--track);
    overflow: hidden;
  }

  .meter-fill {
    display: block;
    height: 100%;
    border-radius: 3px;
    background: var(--success-fill);
    transition: width var(--dur) var(--ease);
  }

  .meter.fair .meter-fill { background: var(--warning-fill); }
  .meter.poor .meter-fill { background: var(--danger-fill); }

  .rssi,
  .linkrate {
    font-size: 11px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .linkrate { color: var(--ink-3); }
</style>
