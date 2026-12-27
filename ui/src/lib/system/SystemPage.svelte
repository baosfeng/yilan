<script lang="ts">
  import { onMount } from "svelte";
  import type { MetricsSnapshot } from "../types";
  import { route, navigate } from "../router.svelte";
  import { registerPanelBack } from "../panelKeys";
  import SystemOverview from "./SystemOverview.svelte";
  import CpuDetail from "./CpuDetail.svelte";
  import GpuDetail from "./GpuDetail.svelte";
  import MemoryDetail from "./MemoryDetail.svelte";
  import DiskDetail from "./DiskDetail.svelte";
  import PressureDetail from "./PressureDetail.svelte";
  import SensorsScreen from "./SensorsScreen.svelte";
  import ProcessTreePage from "./ProcessTreePage.svelte";
  import ProcessDetailPage from "./ProcessDetailPage.svelte";
  import HistoryExportPage from "./HistoryExportPage.svelte";
  import { isSubView, pushHistory, type SubView } from "./shared";
  import "../../../../.open-design/redesign/src/shell.css";
  import "../../../../.open-design/redesign/src/domains/panel.css";
  import "../../../../.open-design/redesign/src/domains/system.css";

  /// M21 系统页（原型 panel/system + system/* 9 个详情）：二级页由统一路由决定，
  /// ?tab=system&detail=cpu|gpu|memory|disk|pressure|sensors|process-tree|history-export|process-detail；
  /// 不再用组件内 state 切页——返回/Esc/刷新/深链都保 URL 与主题。
  let {
    snap,
    cpuHistory = [],
    initialDetail = null,
    panel = undefined,
    sampleInterval = 1_000,
  }: {
    snap: MetricsSnapshot | null;
    cpuHistory?: number[];
    /// 兼容 App 既有入参（旧 queryDetail 只认 6 个）；页面以 route.detail 为准。
    initialDetail?: SubView | null;
    /// 设置页 systemMonitor.panel.*：过滤系统总览卡片。
    panel?: { cpu: boolean; gpu: boolean; memory: boolean; disk: boolean; thermal: boolean } | undefined;
    sampleInterval?: number;
  } = $props();

  /// route.detail 为准；旧 initialDetail 仅在路由缺省时兜底（同一 URL 解析，保持旧调用方兼容）。
  const view = $derived<SubView | null>(
    isSubView(route.detail) ? route.detail : isSubView(initialDetail) ? initialDetail : null,
  );

  function open(next: SubView) {
    navigate("system", { detail: next });
  }
  function back() {
    navigate("system", { detail: null });
  }

  /// Esc 统一由 App 处理（D1）：系统详情逐层返回；process-detail → process-tree → pressure → 总览。
  onMount(() => registerPanelBack("system", () => {
    if (view === null) return false;
    if (view === "process-detail") navigate("system", { detail: "process-tree" });
    else if (view === "process-tree") navigate("system", { detail: "pressure" });
    else back();
    return true;
  }));

  /// 磁盘与内存的历史只在详情页用，跟随采样累积（最多 48 点）。
  let diskRead = $state<number[]>([]);
  let diskWrite = $state<number[]>([]);
  let memRatioHistory = $state<number[]>([]);
  /// 非响应式：仅用于判定是否是新一帧，避免 effect 自触发。
  let lastSampled = 0;

  $effect(() => {
    const current = snap;
    if (!current || current.sampled_at_ms === lastSampled) return;
    lastSampled = current.sampled_at_ms;
    if (current.disk) {
      diskRead = pushHistory(diskRead, current.disk.read_bps);
      diskWrite = pushHistory(diskWrite, current.disk.write_bps);
    }
    if (current.mem_total > 0) {
      memRatioHistory = pushHistory(memRatioHistory, current.mem_used / current.mem_total);
    }
  });
</script>

{#if view === null}
  <SystemOverview {snap} {cpuHistory} {panel} {sampleInterval} onOpen={open} />
{:else if view === "cpu"}
  <CpuDetail {snap} history={cpuHistory} onBack={back} />
{:else if view === "gpu"}
  <GpuDetail {snap} onBack={back} />
{:else if view === "memory"}
  <MemoryDetail {snap} onBack={back} />
{:else if view === "sensors"}
  <SensorsScreen {snap} onBack={back} />
{:else if view === "disk"}
  <DiskDetail {snap} readHistory={diskRead} writeHistory={diskWrite} onBack={back} />
{:else if view === "pressure"}
  <PressureDetail {snap} onBack={back} />
{:else if view === "process-tree"}
  <ProcessTreePage />
{:else if view === "process-detail"}
  <ProcessDetailPage />
{:else if view === "history-export"}
  <HistoryExportPage />
{/if}
