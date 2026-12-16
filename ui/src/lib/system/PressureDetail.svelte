<script lang="ts">
  import Card from "../Card.svelte";
  import { formatBytesShort, formatLoad, formatPercent } from "../format";
  import type { MetricsSnapshot, ProcessLoad } from "../types";
  import DetailShell from "./DetailShell.svelte";
  import ProcessTree from "./ProcessTree.svelte";
  import { rankProcesses, type RankMetric } from "./shared";

  let { snap, onBack }: { snap: MetricsSnapshot | null; onBack: () => void } = $props();

  let metric = $state<RankMetric>("cpu");

  const load = $derived(snap?.load ?? null);
  const rows = $derived(rankProcesses(metric === "cpu" ? snap?.top_cpu : snap?.top_mem, metric, 10));
  const peak = $derived(
    rows.reduce((max, row) => Math.max(max, row[metric] ?? 0), 0),
  );

  function valueText(process: ProcessLoad): string {
    if (metric === "cpu") return process.cpu != null ? formatPercent(process.cpu) : "—";
    return process.mem != null ? formatBytesShort(process.mem) : "—";
  }

  function shareOf(process: ProcessLoad): number {
    const value = process[metric] ?? 0;
    return peak > 0 ? Math.min(1, value / peak) : 0;
  }
</script>

<DetailShell title="压力详情" {onBack}>
  <Card title="平均负载" accent="amber">
    {#snippet right()}<span class="muted">{snap ? `${snap.cpu_per_core.length} 核` : "—"}</span>{/snippet}
    <div class="loads">
      <div class="load-cell">
        <span class="load-label">1 分钟</span>
        <strong class="load-value amber">{load ? formatLoad(load.one) : "—"}</strong>
      </div>
      <div class="load-cell">
        <span class="load-label">5 分钟</span>
        <strong class="load-value">{load ? formatLoad(load.five) : "—"}</strong>
      </div>
      <div class="load-cell">
        <span class="load-label">15 分钟</span>
        <strong class="load-value">{load ? formatLoad(load.fifteen) : "—"}</strong>
      </div>
    </div>
  </Card>

  <Card title="进程 Top 10" accent="red">
    {#snippet right()}
      <span class="switch" role="tablist" aria-label="榜单口径">
        <button type="button" class:active={metric === "cpu"} onclick={() => (metric = "cpu")} role="tab" aria-selected={metric === "cpu"}>CPU</button>
        <button type="button" class:active={metric === "mem"} onclick={() => (metric = "mem")} role="tab" aria-selected={metric === "mem"}>内存</button>
      </span>
    {/snippet}
    {#if rows.length === 0}
      <p class="empty">Top 进程 —</p>
    {:else}
      <div class="toplist">
        {#each rows as process, i (process.pid)}
          <div class="toprow" title={process.name}>
            <span class="rank">{i + 1}</span>
            <span class="pname">{process.name}</span>
            <span class="pbar"><span class="pfill" style={`width:${Math.round(shareOf(process) * 100)}%`}></span></span>
            <span class="pval">{valueText(process)}</span>
          </div>
        {/each}
      </div>
    {/if}
  </Card>

  <Card title="进程树" accent="blue">
    {#snippet right()}<span class="muted">默认折叠 · 点进程看详情</span>{/snippet}
    <ProcessTree />
  </Card>
</DetailShell>

<style>
  .muted { color: var(--ink-3); font-size: 11px; }
  .amber { color: var(--amber); }

  .loads {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }

  .load-cell {
    background: rgba(15, 23, 42, 0.03);
    border-radius: 9px;
    padding: 6px 10px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .load-label { font-size: 10px; color: var(--ink-3); }

  .load-value {
    font-size: 19px;
    font-weight: 650;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
  }

  .switch {
    display: inline-flex;
    background: rgba(15, 23, 42, 0.06);
    border-radius: 7px;
    padding: 1px;
  }

  .switch button {
    appearance: none;
    border: 0;
    background: transparent;
    font: inherit;
    font-size: 10px;
    color: var(--ink-2);
    padding: 2px 8px;
    border-radius: 6px;
    cursor: pointer;
  }

  .switch button.active {
    background: var(--card);
    color: var(--ink);
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.1);
  }

  .toplist { display: grid; gap: 3px; }

  .toprow {
    display: grid;
    grid-template-columns: 14px minmax(0, 1fr) 84px auto;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }

  .rank {
    color: var(--ink-3);
    font-size: 10px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .pname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pbar {
    height: 5px;
    border-radius: 3px;
    background: rgba(15, 23, 42, 0.07);
    overflow: hidden;
  }

  .pfill {
    display: block;
    height: 100%;
    border-radius: 3px;
    background: var(--red);
    opacity: 0.75;
  }

  .pval {
    font-size: 11px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    text-align: right;
    min-width: 44px;
  }

  .empty { margin: 6px 0; font-size: 12px; color: var(--ink-3); }
</style>
