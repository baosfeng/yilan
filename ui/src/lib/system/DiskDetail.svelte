<script lang="ts">
  import { onMount } from "svelte";
  import Card from "../Card.svelte";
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

<DetailShell title="磁盘详情" subtitle={disk ? "IOBlockStorageDriver" : "—"} {onBack}>
  <Card title="读写速率" accent="blue">
    {#snippet right()}<span class="muted">{disk && disk.iops !== null ? `${formatIops(disk.iops)} IOPS` : "IOPS —"}</span>{/snippet}
    <div class="rates">
      <div class="rate">
        <span class="rate-label"><i class="blue">↓</i>读</span>
        <strong class="rate-value blue">{disk ? formatRate(disk.read_bps) : "—"}</strong>
      </div>
      <div class="rate">
        <span class="rate-label"><i class="violet">↑</i>写</span>
        <strong class="rate-value violet">{disk ? formatRate(disk.write_bps) : "—"}</strong>
      </div>
      <div class="rate">
        <span class="rate-label"><i class="amber">●</i>忙时</span>
        <strong class="rate-value amber">{busyText}</strong>
      </div>
    </div>
    <svg class="spark" viewBox="0 0 420 48" preserveAspectRatio="none" aria-hidden="true">
      <path d={sparklinePath(readHistory, 420, 48, peak)} fill="none" stroke="var(--blue)" stroke-width="1.4" stroke-linejoin="round" />
      <path d={sparklinePath(writeHistory, 420, 48, peak)} fill="none" stroke="var(--violet)" stroke-width="1.4" stroke-linejoin="round" opacity="0.75" />
    </svg>
  </Card>

  <Card title="容量" accent="cyan">
    {#snippet right()}<span class="muted">{disk ? formatPercent(usedRatio) : "—"}</span>{/snippet}
    <div class="caprow">
      <strong class="cap-value">{disk ? formatBytesShort(disk.used) : "—"}</strong>
      <span class="muted">{disk ? ` / ${formatBytesShort(disk.total)}` : " / —"}</span>
      <span class="muted cap-free">{disk ? `可用 ${formatBytesShort(disk.total - disk.used)}` : "—"}</span>
    </div>
    <div class="track">
      <span class="fill" style={`width:${Math.round(clamp01(usedRatio) * 100)}%`}></span>
    </div>
  </Card>

  <Card title="分区容量" accent="violet">
    {#snippet right()}<span class="muted">{volumes.length > 0 ? `${volumes.length} 个卷` : "—"}</span>{/snippet}
    {#if volumes.length === 0}
      <p class="empty">分区容量 —</p>
    {:else}
      <div class="vols">
        {#each volumes as volume (volume.mount_point)}
          <div class="vol" title={`${volume.name} · ${volume.mount_point} · ${volume.fs_type}`}>
            <div class="vol-head">
              <span class="vol-name">{volume.name}</span>
              <span class="vol-type">{volume.fs_type}</span>
              <span class="vol-size">{formatBytesShort(volume.used)} / {formatBytesShort(volume.total)}</span>
            </div>
            <div class="vol-track">
              <span class="vol-fill" style={`width:${Math.round(clamp01(volumeRatio(volume.used, volume.total)) * 100)}%`}></span>
            </div>
            <span class="vol-mount">{volume.mount_point}</span>
          </div>
        {/each}
      </div>
    {/if}
  </Card>

  <Card title="SMART" accent={smart?.status === "failing" ? "red" : "green"}>
    {#snippet right()}<span class="badge {smartBadge.tone}">{smartBadge.text}</span>{/snippet}
    <div class="smart-row">
      <span class="muted">设备</span>
      <strong class="smart-device">{smart?.device ? smart.device : "—"}</strong>
    </div>
    <p class="smart-note muted">
      {#if smart?.status === "verified"}
        整盘自检通过；SMART 是硬盘将坏的早期信号，定期看这里。
      {:else if smart?.status === "unsupported"}
        该盘不支持 SMART（外置 USB / 虚拟盘常见）。
      {:else if smart?.status === "failing"}
        自检失败：尽快备份。
      {:else}
        读不到（diskutil 不可用或超时），本格显示「—」而不是「正常」。
      {/if}
    </p>
  </Card>
</DetailShell>

<style>
  .muted { color: var(--ink-3); font-size: 11px; }
  .blue { color: var(--blue); }
  .violet { color: var(--violet); }
  .amber { color: var(--amber); }

  .rates { display: grid; grid-template-columns: repeat(3, 1fr); gap: 14px; margin-bottom: 4px; }
  .rate { display: flex; flex-direction: column; gap: 0; min-width: 0; }
  .rate-label { display: inline-flex; align-items: center; gap: 4px; font-size: 11px; color: var(--ink-2); }
  .rate-label i { font-style: normal; }
  .rate-value { font-size: 19px; font-weight: 650; letter-spacing: -0.02em; line-height: 1.15; font-variant-numeric: tabular-nums; }
  .spark { width: 100%; height: 62px; display: block; margin-top: 4px; }
  .caprow { display: flex; align-items: baseline; gap: 4px; margin-bottom: 6px; }
  .cap-value { font-size: 20px; font-weight: 650; font-variant-numeric: tabular-nums; letter-spacing: -0.02em; }
  .cap-free { margin-left: auto; }
  .track { height: 10px; border-radius: 5px; background: rgba(15, 23, 42, 0.08); overflow: hidden; }
  .fill { display: block; height: 100%; border-radius: 5px; background: var(--cyan); }

  .vols { display: flex; flex-direction: column; gap: 6px; }
  .vol { display: flex; flex-direction: column; gap: 3px; }
  .vol-head { display: flex; align-items: baseline; gap: 6px; font-size: 11px; }
  .vol-name { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .vol-type { color: var(--ink-3); font-size: 10px; text-transform: uppercase; }
  .vol-size { margin-left: auto; color: var(--ink-2); font-variant-numeric: tabular-nums; font-size: 10px; }
  .vol-track { height: 5px; border-radius: 3px; background: rgba(15, 23, 42, 0.08); overflow: hidden; }
  .vol-fill { display: block; height: 100%; border-radius: 3px; background: var(--violet); }
  .vol-mount { font-size: 10px; color: var(--ink-3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .smart-row { display: flex; align-items: baseline; gap: 8px; }
  .smart-device { font-size: 14px; font-variant-numeric: tabular-nums; }
  .smart-note { margin: 4px 0 0; line-height: 1.45; }
  .badge { font-size: 10px; line-height: 1.5; padding: 0 7px; border-radius: 999px; font-weight: 600; }
  .badge.green { background: color-mix(in srgb, var(--green) 14%, transparent); color: var(--green); }
  .badge.amber { background: color-mix(in srgb, var(--amber) 16%, transparent); color: var(--amber); }
  .badge.red { background: color-mix(in srgb, var(--red) 14%, transparent); color: var(--red); }
  .badge.neutral { background: rgba(15, 23, 42, 0.06); color: var(--ink-2); }
  .empty { margin: 6px 0; font-size: 12px; color: var(--ink-3); }
</style>