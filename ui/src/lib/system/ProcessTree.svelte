<script lang="ts">
  import { onMount } from "svelte";
  import { formatBytesShort, formatPercent } from "../format";
  import type { ProcessDetail, ProcessTreeNode } from "../types";
  import { systemProcessDetail, systemProcessTree } from "./api";
  import { flattenTree, formatStartTime } from "./shared";

  let tree = $state<ProcessTreeNode[]>([]);
  let loading = $state(false);
  let detailLoading = $state(false);
  let error = $state<string | null>(null);
  let query = $state("");
  let expanded = $state<Set<number>>(new Set([1]));
  let selected = $state<number | null>(null);
  let detail = $state<ProcessDetail | null>(null);
  let requestId = 0;

  const visible = $derived(flattenTree(tree, expanded, query));
  const totalNodes = $derived(countNodes(tree));

  function countNodes(nodes: ProcessTreeNode[]): number {
    return nodes.reduce((sum, node) => sum + 1 + countNodes(node.children), 0);
  }

  async function loadTree() {
    loading = true;
    error = null;
    try {
      tree = await systemProcessTree();
    } catch (err) {
      error = `进程树读取失败：${String(err)}`;
      tree = [];
    } finally {
      loading = false;
    }
  }

  function toggle(pid: number) {
    const next = new Set(expanded);
    if (next.has(pid)) next.delete(pid);
    else next.add(pid);
    expanded = next;
  }

  async function openDetail(node: ProcessTreeNode) {
    selected = node.pid;
    detail = null;
    detailLoading = true;
    const mine = ++requestId;
    try {
      const next = await systemProcessDetail(node.pid);
      if (mine === requestId) detail = next;
    } catch (err) {
      if (mine === requestId) error = `进程详情读取失败：${String(err)}`;
    } finally {
      if (mine === requestId) detailLoading = false;
    }
  }

  onMount(loadTree);
</script>

<div class="toolbar">
  <input
    class="search"
    type="search"
    placeholder="搜索进程名 / pid"
    bind:value={query}
    aria-label="搜索进程"
    data-testid="proc-search"
  />
  <span class="muted">{loading ? "读取中…" : `${totalNodes} 节点`}</span>
  <button type="button" class="refresh" onclick={loadTree} disabled={loading}>刷新</button>
</div>

{#if error}
  <p class="error">{error}</p>
{/if}

{#if visible.length === 0 && !loading}
  <p class="empty">没有匹配的进程</p>
{:else}
  <div class="thead" aria-hidden="true">
    <span class="th-caret"></span>
    <div class="th-cols">
      <span class="th-name">进程</span>
      <span>PID</span>
      <span>CPU</span>
      <span>GPU</span>
      <span>内存</span>
      <span>读</span>
      <span>写</span>
    </div>
  </div>
  <div class="tree" data-testid="proc-tree">
    {#each visible as row (row.node.pid)}
      <div class="row" class:selected={selected === row.node.pid} style={`--depth:${row.depth}`}>
        <button
          type="button"
          class="caret"
          aria-label={row.hasChildren ? (expanded.has(row.node.pid) ? "折叠" : "展开") : "叶子节点"}
          disabled={!row.hasChildren}
          onclick={() => toggle(row.node.pid)}
        >{row.hasChildren ? (expanded.has(row.node.pid) ? "▾" : "▸") : "·"}</button>
        <button type="button" class="main" onclick={() => openDetail(row.node)} title={row.node.name}>
          <span class="pname" title={row.node.name}>{row.node.name}</span>
          <span class="pid">{row.node.pid}</span>
          <span class="cpu">{row.node.cpu !== null ? formatPercent(row.node.cpu) : "—"}</span>
          <span class="gpu" title="采样窗口 GPU 时间占比">{row.node.gpu_ratio != null ? formatPercent(row.node.gpu_ratio) : "—"}</span>
          <span class="mem">{row.node.mem !== null ? formatBytesShort(row.node.mem) : "—"}</span>
          <span class="disk" title="累计磁盘读">{row.node.disk_read_bytes != null ? `↓${formatBytesShort(row.node.disk_read_bytes)}` : "—"}</span>
          <span class="disk" title="累计磁盘写">{row.node.disk_write_bytes != null ? `↑${formatBytesShort(row.node.disk_write_bytes)}` : "—"}</span>
        </button>
      </div>
    {/each}
  </div>
{/if}

{#if selected !== null}
  <div class="detail" data-testid="proc-detail">
    {#if detailLoading}
      <p class="empty">读取中…</p>
    {:else if detail}
      <div class="dhead">
        <strong class="dname">{detail.name}</strong>
        <span class="muted">pid {detail.pid} · ppid {detail.ppid}</span>
      </div>
      <div class="grid">
        <div class="cell"><span class="label">CPU</span><strong>{detail.cpu !== null ? formatPercent(detail.cpu) : "—"}</strong></div>
        <div class="cell"><span class="label">内存</span><strong>{detail.mem !== null ? formatBytesShort(detail.mem) : "—"}</strong></div>
        <div class="cell"><span class="label">线程</span><strong>{detail.threads ?? "—"}</strong></div>
        <div class="cell"><span class="label">打开文件</span><strong>{detail.open_files ?? "—"}</strong></div>
        <div class="cell"><span class="label">GPU 占比</span><strong>{detail.gpu_ratio != null ? formatPercent(detail.gpu_ratio) : "—"}</strong></div>
        <div class="cell"><span class="label">GPU 累计</span><strong>{detail.gpu_time_ns != null ? `${(detail.gpu_time_ns / 1_000_000_000).toFixed(1)} s` : "—"}</strong></div>
        <div class="cell"><span class="label">磁盘读（累计）</span><strong>{detail.disk_read_bytes != null ? formatBytesShort(detail.disk_read_bytes) : "—"}</strong></div>
        <div class="cell"><span class="label">磁盘写（累计）</span><strong>{detail.disk_write_bytes != null ? formatBytesShort(detail.disk_write_bytes) : "—"}</strong></div>
      </div>
      <div class="paths">
        <span class="label">启动</span>
        <span class="path plain">{formatStartTime(detail.start_ms)}</span>
        <span class="label">路径</span>
        <span class="path" title={detail.exe ?? ""}>{detail.exe ?? "—"}</span>
        <span class="label">命令行</span>
        <span class="path" title={detail.cmd ?? ""}>{detail.cmd ?? "—"}</span>
      </div>
    {:else}
      <p class="empty">进程已退出</p>
    {/if}
  </div>
{/if}

<style>
  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 6px;
  }

  .search {
    flex: 1 1 auto;
    min-width: 0;
    appearance: none;
    height: 28px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    padding: 0 9px;
    font: inherit;
    font-size: 11.5px;
    color: var(--ink);
    outline: none;
  }

  .search:focus { border-color: var(--accent); box-shadow: 0 0 0 2px var(--accent-tint); }
  .search::placeholder { color: var(--ink-3); }

  .refresh {
    appearance: none;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 11.5px;
    height: 28px;
    padding: 0 10px;
    cursor: pointer;
    transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
  }

  .refresh:hover:not(:disabled) { color: var(--ink); background: color-mix(in srgb, var(--ink) 5%, var(--control)); }
  .refresh:disabled { opacity: 0.5; }

  .muted { color: var(--ink-3); font-size: 11px; }

  /* 紧凑表头：与下方每行同一套列宽（进程名 1fr + 6 个数字列）。 */
  .thead {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 0 0 2px;
    font-size: 11px;
    line-height: 1.3;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .th-caret { width: 14px; flex: 0 0 auto; }

  .th-cols {
    flex: 1 1 auto;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 36px 34px 34px 42px 52px 50px;
    align-items: center;
    gap: 4px;
    padding: 0 2px;
  }

  .th-cols span { text-align: right; }
  .th-cols .th-name { text-align: left; }

  .tree {
    max-height: 260px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .tree::-webkit-scrollbar { width: 6px; }
  .tree::-webkit-scrollbar-thumb { background: var(--hairline-strong); border-radius: 3px; }

  .row {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-left: calc(var(--depth) * 10px);
    border-radius: 6px;
  }

  .row.selected { background: var(--selected); }

  .caret {
    appearance: none;
    border: 0;
    background: transparent;
    width: 14px;
    flex: 0 0 auto;
    color: var(--ink-3);
    font-size: 11px;
    cursor: pointer;
    padding: 0;
  }

  .caret:disabled { cursor: default; }

  .main {
    flex: 1 1 auto;
    min-width: 0;
    appearance: none;
    border: 0;
    background: transparent;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 36px 34px 34px 42px 52px 50px;
    align-items: center;
    gap: 4px;
    font: inherit;
    font-size: 11.5px;
    color: var(--ink);
    padding: 2px 2px;
    border-radius: 6px;
    cursor: pointer;
    text-align: left;
  }

  .main:hover { background: var(--fill); }

  .pname { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pid { color: var(--ink-3); font-size: 11px; font-variant-numeric: tabular-nums; text-align: right; white-space: nowrap; }
  .cpu { color: var(--accent); font-variant-numeric: tabular-nums; text-align: right; white-space: nowrap; }
  .gpu { color: var(--purple); font-variant-numeric: tabular-nums; text-align: right; font-size: 11px; white-space: nowrap; }
  .mem { color: var(--ink-2); font-variant-numeric: tabular-nums; text-align: right; white-space: nowrap; }
  .disk { color: var(--ink-3); font-variant-numeric: tabular-nums; text-align: right; font-size: 11px; white-space: nowrap; }

  .detail {
    margin-top: 8px;
    border-top: 1px solid var(--hairline);
    padding-top: 7px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .dhead { display: flex; align-items: baseline; gap: 8px; }
  .dname { font-size: 12.5px; }

  .grid {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 6px;
  }

  .cell {
    background: var(--fill);
    border-radius: 8px;
    padding: 4px 8px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .cell strong { font-size: 12px; font-variant-numeric: tabular-nums; font-weight: 650; }

  .label { font-size: 11px; color: var(--ink-3); }

  .paths { display: grid; grid-template-columns: 44px minmax(0, 1fr); gap: 2px 6px; }

  .path {
    font-size: 11px;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono);
  }

  .path.plain { font-family: inherit; font-variant-numeric: tabular-nums; }

  .empty { margin: 4px 0; font-size: 12px; color: var(--ink-3); }
  .error { margin: 2px 0 6px; font-size: 12px; color: var(--danger); }
</style>
