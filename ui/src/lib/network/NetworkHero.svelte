<script lang="ts">
  import type { MetricsSnapshot } from "../types";
  import { formatBytesShort, formatRate } from "../format";
  import NetworkHistory from "./NetworkHistory.svelte";

  /// M18.2 hero：实时速率 + 速率历史 + 今日流量，三段用 hairline 分开而不是三张卡。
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

<section class="n2-card n2-hero" aria-label="实时速率、速率历史与今日流量">
  <div class="n2-hero-head">
    <span class="n2-block-title">实时速率</span>
    <span class="n2-meta">采样 1s · {snap?.process_count ?? "—"} 进程</span>
    <span class="n2-meta n2-total">合计 <b>{net ? formatRate(net.rx_rate + net.tx_rate) : "—"}</b></span>
  </div>
  <div class="n2-live-row">
    <div class="n2-live">
      <span class="n2-live-k down"><span aria-hidden="true">↓</span>下行</span>
      <div class="n2-live-v down">{rxParts.value}{#if rxParts.unit}<span class="n2-unit">{rxParts.unit}</span>{/if}</div>
    </div>
    <div class="n2-live">
      <span class="n2-live-k up"><span aria-hidden="true">↑</span>上行</span>
      <div class="n2-live-v up">{txParts.value}{#if txParts.unit}<span class="n2-unit">{txParts.unit}</span>{/if}</div>
    </div>
  </div>
  <NetworkHistory />
  <div class="n2-today">
    <div class="n2-today-line">
      <span class="n2-today-t">今日流量</span>
      <span class="n2-leg down"><i></i>下行 <b>{net ? formatBytesShort(net.today_rx) : "—"}</b><em>{downPct === null ? "—" : `${downPct}%`}</em></span>
      <span class="n2-leg up"><i></i>上行 <b>{net ? formatBytesShort(net.today_tx) : "—"}</b><em>{upPct === null ? "—" : `${upPct}%`}</em></span>
      <span class="n2-today-total">合计 {net ? formatBytesShort(todayTotal) : "—"}</span>
    </div>
    <div class="n2-segbar" aria-hidden="true">
      {#if downPct !== null && upPct !== null}
        <i class="d" style={`width:${downPct}%`}></i>
        <i class="u" style={`width:${upPct}%`}></i>
      {/if}
    </div>
  </div>
</section>
