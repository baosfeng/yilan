<script lang="ts">
  import type { MetricsSnapshot, WifiLink } from "./types";
  import { formatMbps } from "./format";
  import ProcessNetCard from "./network/ProcessNetCard.svelte";
  import NetworkHero from "./network/NetworkHero.svelte";
  import "./network/network-v2.css";

  /// M18.2 网络页：hero（实时 + 历史 + 今日）→ 进程流量 → Wi‑Fi 单行条。
  /// v2 不再画迷你 sparkline，但保留 rxHistory / txHistory 入参，App.svelte 的调用点不用动。
  let props: {
    snap: MetricsSnapshot | null;
    rxHistory?: number[];
    txHistory?: number[];
    processNetEnabled?: boolean;
  } = $props();

  const snap = $derived(props.snap);
  const processNetEnabled = $derived(props.processNetEnabled ?? true);
  const net = $derived(snap?.network ?? null);
  const wifi = $derived(net?.wifi ?? null);
  const top = $derived(net?.top_processes.slice(0, 10) ?? []);

  /// RSSI -92..-37 dBm 线性映射到 0..1，用于信号条。
  function rssiRatio(rssi: number): number {
    return Math.min(1, Math.max(0, (rssi + 92) / 55));
  }

  /// macOS 27 无位置权限时系统返回字面量 <redacted>，属真实值；此时不显示 SSID（行内状态按需求显示「已连接」）。
  const REDACTED_SSID = "<redacted>";

  /// 只有真实 SSID 才挂到 title 上；空 / <redacted> 一律返回 null。
  function displaySsid(link: WifiLink | null): string | null {
    if (link === null) return null;
    const name = link.ssid.trim();
    return name === "" || name === REDACTED_SSID ? null : name;
  }

  const wifiSsid = $derived(displaySsid(wifi));
</script>

<div class="n2-page">
  <h1 class="n2-sr">网络</h1>
  <NetworkHero {snap} />
  <ProcessNetCard top={top} enabled={processNetEnabled} />
  <section class="n2-card n2-wifi" aria-label="Wi‑Fi 链路" title={wifiSsid ?? undefined}>
    <span class="n2-wico">
      <svg
        class="ic"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        aria-hidden="true"
      >
        <path d="M2.2 5.8a8.6 8.6 0 0 1 11.6 0M4.5 8.3a5.2 5.2 0 0 1 7 0M6.6 10.6a2.1 2.1 0 0 1 2.8 0" />
        <circle cx="8" cy="12.6" r=".7" fill="currentColor" stroke="none" />
      </svg>
    </span>
    <span class="n2-wname">Wi‑Fi</span>
    <span class="n2-wstate" class:off={wifi === null}><i></i>{wifi ? "已连接" : "—"}</span>
    <span class="n2-wmeta">
      <span>信道 {wifi ? wifi.channel : "—"}</span>
      <span>{wifi ? `${wifi.rssi < 0 ? "−" : ""}${Math.abs(wifi.rssi)} dBm` : "—"}</span>
      <span>{wifi ? formatMbps(wifi.tx_rate_mbps) : "—"}</span>
      <span class="n2-sig" aria-hidden="true">
        {#each [1, 2, 3, 4] as level (level)}
          <i class:on={wifi !== null && rssiRatio(wifi.rssi) >= level / 4 - 0.06}></i>
        {/each}
      </span>
    </span>
  </section>
</div>
