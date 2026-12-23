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

  /// 进程树内各锚点（原型 05-pressure 的 prs-*；独立进程树页用 pt-*）。
  const PRESSURE_ANCHORS = {
    toolbar: "prs-tree-toolbar",
    search: "prs-search",
    refresh: "prs-refresh",
    error: "prs-proc-error",
    loading: "prs-proc-loading",
    tree: "prs-tree",
    empty: "prs-proc-empty",
    detail: "prs-pd",
  };

  function openTree(event: MouseEvent) {
    event.preventDefault();
    navigate("system", { detail: "process-tree" });
  }
</script>

<DetailShell title="压力详情" subtitle={snap ? `${snap.cpu_per_core.length} 核` : "—"} {onBack} dataView="system/pressure" anchorPrefix="prs">
  <section class="sys-card" aria-label="平均负载" data-od-id="prs-card-loads">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot amber"></i>平均负载</span>
      <span class="sys-meta">1 / 5 / 15 分钟</span>
    </div>
    <div class="sys-loads" data-od-id="prs-loads">
      <div class="sys-load-cell" data-od-id="prs-load-0"><span class="sys-load-label">1 分钟</span><strong class="sys-load-value">{load ? formatLoad(load.one) : "—"}</strong></div>
      <div class="sys-load-cell" data-od-id="prs-load-1"><span class="sys-load-label">5 分钟</span><strong class="sys-load-value">{load ? formatLoad(load.five) : "—"}</strong></div>
      <div class="sys-load-cell" data-od-id="prs-load-2"><span class="sys-load-label">15 分钟</span><strong class="sys-load-value">{load ? formatLoad(load.fifteen) : "—"}</strong></div>
    </div>
  </section>

  <section class="sys-card" aria-label="进程 Top 10" data-od-id="prs-card-top">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot red"></i>进程 Top 10</span>
      <div class="sys-seg" role="tablist" aria-label="榜单口径" data-od-id="prs-top-seg">
        <button type="button" role="tab" aria-selected={metric === "cpu"} onclick={() => (metric = "cpu")}>CPU</button>
        <button type="button" role="tab" aria-selected={metric === "mem"} onclick={() => (metric = "mem")}>内存</button>
      </div>
    </div>
    <div class="sys-toplist" role="tabpanel" aria-label="进程排行" data-od-id="prs-toplist">
      {#if rows.length === 0}
        <p class="sys-top-empty">Top 进程 —</p>
      {:else}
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
      {/if}
    </div>
  </section>

  <section class="sys-card" aria-label="进程树" data-od-id="prs-card-tree">
    <div class="sys-chead">
      <a class="sys-ctitle" href={href("system", { detail: "process-tree" })} title="打开进程树页面" onclick={openTree}><i class="sys-dot blue"></i>进程树</a>
      <span class="sys-meta">默认折叠 · 点进程看详情</span>
    </div>
    <ProcessTree scroll anchors={PRESSURE_ANCHORS} />
  </section>
</DetailShell>
