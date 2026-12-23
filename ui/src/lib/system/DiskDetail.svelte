<script lang="ts">
  import { onMount } from "svelte";
  import { formatBytesShort, formatIops, formatPercent, formatRate, sparklinePath } from "../format";
  import type { DiskSmart, MetricsSnapshot } from "../types";
  import { systemDiskSmart } from "./api";
  import DetailShell from "./DetailShell.svelte";
  import { clamp01, smartLabel } from "./shared";

  let {
    snap,
    readHistory = [],
    writeHistory = [],
    onBack,
  }: {
    snap: MetricsSnapshot | null;
    readHistory?: number[];
    writeHistory?: number[];
    onBack: () => void;
  } = $props();

  const disk = $derived(snap?.disk ?? null);
  const usedRatio = $derived(disk && disk.total > 0 ? disk.used / disk.total : 0);
  const busyText = $derived(disk?.busy_percent != null ? `${Math.round(disk.busy_percent)}%` : "—");
  /// 读写共用同一上限，两条线的相对高低才有意义。
  const peak = $derived(Math.max(1, ...readHistory, ...writeHistory));
  const volumes = $derived(snap?.volumes ?? []);
  let smart = $state<DiskSmart | null>(null);
  const smartBadge = $derived(smartLabel(smart?.status));
  const smartNote = $derived.by(() => {
    if (smart?.status === "verified") return "整盘自检通过；SMART 是硬盘将坏的早期信号，定期看这里。";
    if (smart?.status === "unsupported") return "该盘不支持 SMART（外置 USB / 虚拟盘常见）。";
    if (smart?.status === "failing") return "自检失败：尽快备份。";
    return "读不到（diskutil 不可用或超时），本格显示「—」而不是「正常」。";
  });

  function volumeRatio(used: number, total: number): number {
    return total > 0 ? used / total : 0;
  }

  /// SMART 要 spawn diskutil（2s 超时），只在打开详情页时拉一次。
  onMount(async () => {
    try {
      smart = await systemDiskSmart();
    } catch {
      smart = null;
    }
  });
</script>

<DetailShell title="磁盘详情" subtitle={disk ? "IOBlockStorageDriver" : "—"} {onBack} dataView="system/disk" anchorPrefix="disk">
  <section class="sys-card" aria-label="磁盘读写速率" data-od-id="disk-card-rates">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot blue"></i>读写速率</span>
      <span class="sys-meta">{disk && disk.iops !== null ? `${formatIops(disk.iops)} IOPS` : "—"} · 近 48s</span>
    </div>
    <div class="sys-disk-rates" data-od-id="disk-rates">
      <div class="sys-disk-rate" data-od-id="disk-rate-0"><span class="sys-disk-rate-k"><i class="t-blue">↓</i>读</span><strong class="sys-disk-rate-v t-blue">{disk ? formatRate(disk.read_bps) : "—"}</strong></div>
      <div class="sys-disk-rate" data-od-id="disk-rate-1"><span class="sys-disk-rate-k"><i class="t-violet">↑</i>写</span><strong class="sys-disk-rate-v t-violet">{disk ? formatRate(disk.write_bps) : "—"}</strong></div>
      <div class="sys-disk-rate" data-od-id="disk-rate-2"><span class="sys-disk-rate-k"><i class="t-amber">●</i>忙时</span><strong class="sys-disk-rate-v t-amber">{busyText}</strong></div>
    </div>
    <svg class="sys-disk-spark" viewBox="0 0 420 48" preserveAspectRatio="none" aria-hidden="true">
      <line class="base" x1="0" x2="420" y1="47" y2="47" />
      <path class="line" d={sparklinePath(readHistory, 420, 48, peak)} stroke="var(--accent)" />
      <path class="line" d={sparklinePath(writeHistory, 420, 48, peak)} stroke="var(--purple-fill)" opacity=".75" />
    </svg>
  </section>

  <section class="sys-card" aria-label="磁盘容量" data-od-id="disk-card-cap">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot cyan"></i>容量</span>
      <span class="sys-meta">已用 {disk ? formatPercent(usedRatio) : "—"}</span>
    </div>
    <div class="sys-caprow" data-od-id="disk-caprow">
      <strong class="sys-cap-value">{disk ? formatBytesShort(disk.used) : "—"}</strong>
      <span class="sys-muted">/ {disk ? formatBytesShort(disk.total) : "—"}</span>
      <span class="sys-muted sys-cap-free">可用 {disk ? formatBytesShort(disk.total - disk.used) : "—"}</span>
    </div>
    <div class="sys-track" role="progressbar" aria-label="磁盘已用容量占比" aria-valuemin="0" aria-valuemax="100" aria-valuenow={disk ? Math.round(clamp01(usedRatio) * 100) : 0}>
      <span class="sys-fill cyan" style={`width:${disk ? Math.round(clamp01(usedRatio) * 100) : 0}%`}></span>
    </div>
  </section>

  <section class="sys-card" aria-label="分区容量" data-od-id="disk-card-vols">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot violet"></i>分区容量</span>
      <span class="sys-meta">{volumes.length > 0 ? `${volumes.length} 个卷` : "—"}</span>
    </div>
    {#if volumes.length === 0}
      <p class="sys-empty">分区容量 —</p>
    {:else}
      <div class="sys-vols" data-od-id="disk-vols">
        {#each volumes as volume, index (volume.mount_point)}
          <div class="sys-vol" data-od-id={index === 0 ? "disk-vol-0" : index === 1 ? "disk-vol-1" : undefined} title={`${volume.name} · ${volume.mount_point} · ${volume.fs_type}`}>
            <div class="sys-vol-head">
              <span class="sys-vol-name">{volume.name}</span>
              <span class="sys-vol-type">{volume.fs_type}</span>
              <span class="sys-vol-size">{formatBytesShort(volume.used)} / {formatBytesShort(volume.total)}</span>
            </div>
            <div class="sys-vol-track"><span class="sys-vol-fill" style={`width:${(clamp01(volumeRatio(volume.used, volume.total)) * 100).toFixed(1)}%`}></span></div>
            <span class="sys-vol-mount">{volume.mount_point}</span>
          </div>
        {/each}
      </div>
    {/if}
  </section>

  <section class="sys-card" aria-label="SMART 状态" data-od-id="disk-card-smart">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot {smart?.status === 'failing' ? 'red' : 'green'}"></i>SMART</span>
      <span class="sys-badge {smartBadge.tone}">{smartBadge.text}</span>
    </div>
    <div class="sys-smart-row" data-od-id="disk-smart-row"><span class="sys-muted">设备</span><strong class="sys-smart-device">{smart?.device ? smart.device : "—"}</strong></div>
    <p class="sys-smart-note" data-od-id="disk-smart-note">{smartNote}</p>
  </section>
</DetailShell>
