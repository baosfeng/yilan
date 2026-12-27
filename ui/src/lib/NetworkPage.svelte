<script lang="ts">
  import { onMount } from "svelte";
  import type { MetricsSnapshot, WifiLink } from "./types";
  import { formatMbps } from "./format";
  import { navigate, route } from "./router.svelte";
  import { onPanelRefresh, registerPanelBack } from "./panelKeys";
  import NetworkHero from "./network/NetworkHero.svelte";
  import ProcessNetCard from "./network/ProcessNetCard.svelte";
  import ProcessNetDetail from "./network/ProcessNetDetail.svelte";
  import "../../../.open-design/redesign/src/shell.css";
  import "../../../.open-design/redesign/src/domains/panel.css";

  /// M21 网络页（原型 panel/network + panel/network-process）：hero（实时 + 历史 + 今日）→ 进程流量 → Wi‑Fi。
  /// 详情态由统一路由 ?tab=network&detail=network-process 决定；保留 rxHistory / txHistory 入参，App 调用点不动。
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
  const inDetail = $derived(route.tab === "network" && route.detail === "network-process");
  /// ⌘R 刷新（D1）：App 广播后网络页重新拉近 5 分钟进程历史（卡片与详情都跟着变）。
  let refreshKey = $state(0);

  onMount(() => registerPanelBack("network", () => {
    if (route.tab === "network" && route.detail === "network-process") {
      navigate("network", { detail: null });
      return true;
    }
    return false;
  }));
  onMount(() => onPanelRefresh(() => {
    if (route.tab === "network") refreshKey += 1;
  }));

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
  const wifiTitle = $derived(
    wifi === null
      ? "Wi‑Fi 未连接"
      : wifiSsid !== null
        ? `Wi‑Fi 已连接 · ${wifiSsid}`
        : "已连接（系统未授予定位权限，SSID 不下发）",
  );
</script>

{#if inDetail}
  <ProcessNetDetail {snap} enabled={processNetEnabled} {refreshKey} />
{:else}
  <div class="rd rd-panel" data-view="panel/network" data-od-id="nw-root">
    <div class="ph-page ph-net" data-od-id="nw-page">
      <NetworkHero {snap} />
      <ProcessNetCard {top} enabled={processNetEnabled} active={route.tab === "network"} {refreshKey} />
      <section class="ph-card ph-n-wifi" aria-label="Wi‑Fi 链路" title={wifiTitle} data-od-id="nw-wifi">
        <span class="ph-n-wico">
          <svg class="ic" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true">
            <path d="M2.2 5.8a8.6 8.6 0 0 1 11.6 0M4.5 8.3a5.2 5.2 0 0 1 7 0M6.6 10.6a2.1 2.1 0 0 1 2.8 0" />
            <circle cx="8" cy="12.6" r=".7" fill="currentColor" stroke="none" />
          </svg>
        </span>
        <span class="ph-n-wname">Wi‑Fi</span>
        <span class="ph-n-wstate" class:off={wifi === null} data-od-id="nw-wifi-state"><i></i>{wifi ? "已连接" : "—"}</span>
        <span class="ph-n-wmeta">
          <span>信道 {wifi ? wifi.channel : "—"}</span>
          <span>{wifi ? `${wifi.rssi < 0 ? "−" : ""}${Math.abs(wifi.rssi)} dBm` : "—"}</span>
          <span>{wifi ? formatMbps(wifi.tx_rate_mbps) : "—"}</span>
          <span class="ph-n-sig" aria-hidden="true">
            {#each [1, 2, 3, 4] as level (level)}
              <i class:on={wifi !== null && rssiRatio(wifi.rssi) >= level / 4 - 0.06}></i>
            {/each}
          </span>
        </span>
      </section>
    </div>
  </div>
{/if}
