<script lang="ts">
  import type { MetricsSnapshot } from "../types";
  import SystemOverview from "./SystemOverview.svelte";
  import CpuDetail from "./CpuDetail.svelte";
  import GpuDetail from "./GpuDetail.svelte";
  import MemoryDetail from "./MemoryDetail.svelte";
  import DiskDetail from "./DiskDetail.svelte";
  import PressureDetail from "./PressureDetail.svelte";
  import SensorsScreen from "./SensorsScreen.svelte";
  import { pushHistory, type SubView } from "./shared";

  let {
    snap,
    cpuHistory = [],
    initialDetail = null,
    panel = undefined,
    sampleInterval = 1_000,
  }: {
    snap: MetricsSnapshot | null;
    cpuHistory?: number[];
    initialDetail?: SubView | null;
    /// 设置页 systemMonitor.panel.*：过滤系统总览卡片。
    panel?: { cpu: boolean; gpu: boolean; memory: boolean; disk: boolean; thermal: boolean } | undefined;
    sampleInterval?: number;
  } = $props();

  /// 面板内切换，不跳路由、不新开窗口；返回按钮回到总览。
  // svelte-ignore state_referenced_locally -- 只读一次初始值，后续由用户点击改变。
  let view = $state<SubView | null>(initialDetail);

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
  <SystemOverview {snap} {cpuHistory} {panel} {sampleInterval} onOpen={(next) => (view = next)} />
{:else if view === "cpu"}
  <CpuDetail {snap} history={cpuHistory} onBack={() => (view = null)} />
{:else if view === "gpu"}
  <GpuDetail {snap} onBack={() => (view = null)} />
{:else if view === "memory"}
  <MemoryDetail {snap} onBack={() => (view = null)} />
{:else if view === "sensors"}
  <SensorsScreen {snap} onBack={() => (view = null)} />
{:else if view === "disk"}
  <DiskDetail {snap} readHistory={diskRead} writeHistory={diskWrite} onBack={() => (view = null)} />
{:else}
  <PressureDetail {snap} onBack={() => (view = null)} />
{/if}
