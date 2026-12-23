<script lang="ts">
  import { formatBytesShort, formatLoad, formatPercent } from "../format";
  import type { MetricsSnapshot, ProcessLoad } from "../types";
  import { href, navigate } from "../router.svelte";
  import { procMeta } from "./processMeta";
  import ProcessIcon from "./ProcessIcon.svelte";
  import DetailShell from "./DetailShell.svelte";
  import ProcessTree from "./ProcessTree.svelte";
  import { rankProcesses, type RankMetric } from "./shared";

  let { snap, onBack }: { snap: MetricsSnapshot | null; onBack: () => void } = $props();

  let metric = $state<RankMetric>("cpu");

  const load = $derived(snap?.load ?? null);
  const rows = $derived(rankProcesses(metric === "cpu" ? snap?.top_cpu : snap?.top_mem, metric, 10));
  const peak = $derived(rows.reduce((max, row) => Math.max(max, row[metric] ?? 0), 0));

  function valueText(process: ProcessLoad): string {
    if (metric === "cpu") return process.cpu != null ? formatPercent(process.cpu) : "—";
    return process.mem != null ? formatBytesShort(process.mem) : "—";
  }

  function shareOf(process: ProcessLoad): number {
    const value = process[metric] ?? 0;
    return peak > 0 ? Math.min(1, value / peak) : 0;
  }

  function openTree(event: MouseEvent) {
    event.preventDefault();
    navigate("system", { detail: "process-tree" });
  }
</script>

<DetailShell title="压力详情" subtitle={snap ? `${snap.cpu_per_core.length} 核` : "—"} {onBack} dataView="system/pressure">
  <section class="sys-card" aria-label="平均负载">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot amber"></i>平均负载</span>
      <span class="sys-meta">1 / 5 / 15 分钟</span>
    </div>
    <div class="sys-loads">
      <div class="sys-load-cell"><span class="sys-load-label">1 分钟</span><strong class="sys-load-value">{load ? formatLoad(load.one) : "—"}</strong></div>
      <div class="sys-load-cell"><span class="sys-load-label">5 分钟</span><strong class="sys-load-value">{load ? formatLoad(load.five) : "—"}</strong></div>
      <div class="sys-load-cell"><span class="sys-load-label">15 分钟</span><strong class="sys-load-value">{load ? formatLoad(load.fifteen) : "—"}</strong></div>
    </div>
  </section>

  <section class="sys-card" aria-label="进程 Top 10">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot red"></i>进程 Top 10</span>
      <div class="sys-seg" role="tablist" aria-label="榜单口径">
        <button type="button" role="tab" aria-selected={metric === "cpu"} onclick={() => (metric = "cpu")}>CPU</button>
        <button type="button" role="tab" aria-selected={metric === "mem"} onclick={() => (metric = "mem")}>内存</button>
      </div>
    </div>
    {#if rows.length === 0}
      <p class="sys-top-empty">Top 进程 —</p>
    {:else}
      <div class="sys-toplist" role="tabpanel" aria-label="进程排行">
        {#each rows as process, i (process.pid)}
          {@const m = procMeta(process.name)}
          <div class="sys-toprow" title={`${m.zh} · ${process.name} · ${valueText(process)}`}>
            <span class="sys-rank">{i + 1}</span>
            <ProcessIcon name={process.name} />
            <span class="sys-pinfo"><span class="sys-pname">{m.zh}</span><span class="sys-praw" title={process.name}>{process.name}</span></span>
            <span class="sys-pbar"><span class="sys-pfill" style={`width:${Math.round(shareOf(process) * 100)}%`}></span></span>
            <span class="sys-pval">{valueText(process)}</span>
          </div>
        {/each}
      </div>
    {/if}
  </section>

  <section class="sys-card" aria-label="进程树">
    <div class="sys-chead">
      <a class="sys-ctitle" href={href("system", { detail: "process-tree" })} title="打开进程树页面" onclick={openTree}><i class="sys-dot blue"></i>进程树</a>
      <span class="sys-meta">默认折叠 · 点进程看详情</span>
    </div>
    <ProcessTree scroll />
  </section>
</DetailShell>
