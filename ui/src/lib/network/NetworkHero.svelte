<script lang="ts">
  import type { MetricsSnapshot } from "../types";
  import { formatBytesShort, formatRate } from "../format";
  import NetworkHistory from "./NetworkHistory.svelte";

  /// 网络页 hero：实时速率 + 速率历史 + 今日流量（原型 panel/01-network.html 的结构与文案）。
  let { snap }: { snap: MetricsSnapshot | null } = $props();

  const net = $derived(snap?.network ?? null);
  const todayTotal = $derived(net ? net.today_rx + net.today_tx : 0);
  /// 无今日流量（或整体无数据）时占比显示「—」，不塞假的 0% / 100%。
  const downPct = $derived(
    net && todayTotal > 0 ? Math.round((net.today_rx / todayTotal) * 100) : null,
  );
  const upPct = $derived(downPct === null ? null : 100 - downPct);

  /// 速率文案「8.34 MB/s」拆成数值与单位：数值 26px、单位 11.5px。
  function splitRate(text: string): { value: string; unit: string } {
    const cut = text.lastIndexOf(" ");
    return cut < 0 ? { value: text, unit: "" } : { value: text.slice(0, cut), unit: text.slice(cut + 1) };
  }
  const rxParts = $derived(splitRate(net ? formatRate(net.rx_rate) : "—"));
  const txParts = $derived(splitRate(net ? formatRate(net.tx_rate) : "—"));
</script>

<section class="ph-card ph-n-hero" aria-label="实时速率、速率历史与今日流量" data-od-id="nw-hero">
  <div class="ph-n-hero-head" data-od-id="nw-hero-head">
    <span class="ph-block-title">实时速率</span>
    <span class="ph-muted">采样 1s · {snap?.process_count ?? "—"} 进程</span>
    <span class="ph-muted ph-n-total" data-od-id="nw-hero-total">合计 <b>{net ? formatRate(net.rx_rate + net.tx_rate) : "—"}</b></span>
  </div>
  <div class="ph-n-live-row">
    <div class="ph-n-live" data-od-id="nw-live-down">
      <span class="ph-n-live-k down"><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v9M4.5 8.5 8 12l3.5-3.5" /></svg>下行</span>
      <div class="ph-n-live-v down">{rxParts.value}{#if rxParts.unit}<span class="ph-n-unit">{rxParts.unit}</span>{/if}</div>
    </div>
    <div class="ph-n-live" data-od-id="nw-live-up">
      <span class="ph-n-live-k up"><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 13V4M4.5 7.5 8 4l3.5 3.5" /></svg>上行</span>
      <div class="ph-n-live-v up">{txParts.value}{#if txParts.unit}<span class="ph-n-unit">{txParts.unit}</span>{/if}</div>
    </div>
  </div>
  <NetworkHistory />
  <div class="ph-n-today" data-od-id="nw-today">
    <div class="ph-n-today-line">
      <span class="ph-n-today-t">今日流量</span>
      <span class="ph-n-leg down"><i></i>下行 <b>{net ? formatBytesShort(net.today_rx) : "—"}</b><em>{downPct === null ? "—" : `${downPct}%`}</em></span>
      <span class="ph-n-leg up"><i></i>上行 <b>{net ? formatBytesShort(net.today_tx) : "—"}</b><em>{upPct === null ? "—" : `${upPct}%`}</em></span>
      <span class="ph-n-today-total" data-od-id="nw-today-total">合计 {net ? formatBytesShort(todayTotal) : "—"}</span>
    </div>
    <div class="ph-n-segbar" aria-hidden="true">
      {#if downPct !== null && upPct !== null}
        <i class="d" style={`width:${downPct}%`}></i>
        <i class="u" style={`width:${upPct}%`}></i>
      {/if}
    </div>
  </div>
</section>
