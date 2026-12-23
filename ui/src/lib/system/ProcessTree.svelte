<script lang="ts">
  import { onMount } from "svelte";
  import { formatBytesShort, formatPercent } from "../format";
  import type { ProcessDetail as ProcessDetailData, ProcessTreeNode } from "../types";
  import { href, navigate } from "../router.svelte";
  import { systemProcessDetail, systemProcessTree } from "./api";
  import { flattenTree } from "./shared";
  import { procMeta } from "./processMeta";
  import ProcessIcon from "./ProcessIcon.svelte";
  import ProcessDetail from "./ProcessDetail.svelte";

  /// 进程树（原型 system/07-process-tree.html + 压力详情内嵌卡片）：搜索、展开/折叠、内嵌详情。
  /// scroll=true 用于压力详情内嵌（限高滚动）；showCount=false 用于独立页（节点数在页头副标题）。
  let {
    scroll = false,
    showCount = true,
    onTotal = undefined,
    /// 独立进程树页默认选中一个进程并展开其祖先（原型 07 的默认态：展开 1/420、选中 Chrome）；
    /// 压力详情内嵌（scroll）不自动选中，默认折叠。
    autoSelect = false,
    /// 原型锚点（压力内嵌 prs-* / 独立进程树页 pt-*）；逐项同名落到产品态元素，缺省不输出。
    anchors = undefined,
  }: {
    scroll?: boolean;
    showCount?: boolean;
    onTotal?: (count: number | null) => void;
    autoSelect?: boolean;
    anchors?: {
      toolbar?: string;
      search?: string;
      refresh?: string;
      error?: string;
      loading?: string;
      tree?: string;
      empty?: string;
      detail?: string;
    };
  } = $props();

  let tree = $state<ProcessTreeNode[]>([]);
  let loaded = $state(false);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let query = $state("");
  let expanded = $state<Set<number>>(new Set([1]));
  let selectedNode = $state<ProcessTreeNode | null>(null);
  let detail = $state<ProcessDetailData | null>(null);
  let detailLoading = $state(false);
  let detailError = $state<string | null>(null);
  let detailExited = $state(false);
  let requestId = 0;
  let autoSelected = false;
  let searchInput: HTMLInputElement | undefined = $state();

  const visible = $derived(flattenTree(tree, expanded, query));
  const totalNodes = $derived(countNodes(tree));
  const hasValue = $derived(query.length > 0);

  $effect(() => {
    onTotal?.(loaded ? totalNodes : null);
  });

  function countNodes(nodes: ProcessTreeNode[]): number {
    return nodes.reduce((sum, node) => sum + 1 + countNodes(node.children), 0);
  }

  function pct(value: number | null | undefined): string {
    return value === null || value === undefined ? "—" : formatPercent(value);
  }
  function bytes(value: number | null | undefined): string {
    return value === null || value === undefined ? "—" : formatBytesShort(value);
  }
  function errorText(err: unknown): string {
    return err instanceof Error ? err.message : String(err);
  }

  function pickDefault(nodes: ProcessTreeNode[]): ProcessTreeNode | null {
    const flat: ProcessTreeNode[] = [];
    const walk = (list: ProcessTreeNode[]) => {
      for (const node of list) {
        flat.push(node);
        walk(node.children);
      }
    };
    walk(nodes);
    return (
      flat.find((node) => node.name === "Google Chrome" || node.name.startsWith("Google Chrome Helper")) ??
      flat.find((node) => node.ppid !== 0 && node.children.length > 0) ??
      flat.find((node) => node.ppid !== 0) ??
      flat[0] ??
      null
    );
  }

  /// 选中节点到根的祖先 pid 列表（用于展开命中分支）。
  function ancestorIds(nodes: ProcessTreeNode[], pid: number): number[] | null {
    for (const node of nodes) {
      if (node.pid === pid) return [];
      const below = ancestorIds(node.children, pid);
      if (below !== null) return [node.pid, ...below];
    }
    return null;
  }

  async function loadTree() {
    loading = true;
    error = null;
    try {
      const next = await systemProcessTree();
      tree = next;
      loaded = true;
      if (autoSelect && !autoSelected && selectedNode === null) {
        autoSelected = true;
        const pick = pickDefault(next);
        if (pick) {
          const ancestors = ancestorIds(next, pick.pid) ?? [];
          if (ancestors.length > 0) expanded = new Set([...expanded, ...ancestors]);
          void openDetail(pick);
        }
      }
    } catch (err) {
      error = `进程树读取失败：${errorText(err)}`;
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

  function clearSearch() {
    query = "";
    searchInput?.focus();
  }

  async function openDetail(node: ProcessTreeNode) {
    selectedNode = node;
    detail = null;
    detailError = null;
    detailExited = false;
    detailLoading = true;
    const mine = ++requestId;
    try {
      const next = await systemProcessDetail(node.pid);
      if (mine !== requestId) return;
      if (next === null) detailExited = true;
      else detail = next;
    } catch (err) {
      if (mine === requestId) detailError = `进程详情读取失败：${errorText(err)}`;
    } finally {
      if (mine === requestId) detailLoading = false;
    }
  }

  function closeDetail() {
    requestId += 1;
    selectedNode = null;
    detail = null;
    detailError = null;
    detailExited = false;
    detailLoading = false;
  }

  function openFull(node: ProcessTreeNode) {
    navigate("system", { detail: "process-detail", params: { pid: String(node.pid) } });
  }

  onMount(loadTree);
</script>

<div class="sys-proc-toolbar" data-od-id={anchors?.toolbar}>
  <label class="sys-search" class:has-value={hasValue} data-od-id={anchors?.search}>
    <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><circle cx="7" cy="7" r="4.2" /><path d="m10.2 10.2 3 3" /></svg>
    <input
      type="search"
      bind:this={searchInput}
      bind:value={query}
      placeholder="搜索中文名 / 英文名 / PID"
      aria-label="搜索进程"
      autocomplete="off"
      data-testid="proc-search"
    />
    <button type="button" class="sys-search-clear" aria-label="清空搜索" title="清空搜索" onclick={clearSearch}>
      <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="m4 4 8 8M12 4l-8 8" /></svg>
    </button>
  </label>
  {#if showCount}<span class="sys-meta">{loaded ? `${totalNodes} 节点` : "—"}</span>{/if}
  <button type="button" class="sys-btn" onclick={loadTree} disabled={loading} data-od-id={anchors?.refresh}>{loading ? "读取中…" : "刷新"}</button>
</div>

{#if error || anchors?.error}
  <p class="sys-proc-error" role="alert" hidden={!error} data-od-id={anchors?.error}><span>{error ?? "进程树读取失败：无法连接指标服务"}</span></p>
{/if}
{#if loading || anchors?.loading}
  <p class="sys-proc-loading" hidden={!loading} data-od-id={anchors?.loading}>读取中…</p>
{/if}

{#if visible.length > 0 || anchors?.tree}
  <div class="sys-proc{scroll ? ' sys-proc--scroll' : ''}" role="tree" aria-label="进程树" hidden={visible.length === 0} style={loading ? "visibility:hidden" : undefined} data-testid="proc-tree" data-od-id={anchors?.tree}>
    {#each visible as row (row.node.pid)}
      {@const n = row.node}
      {@const m = procMeta(n.name)}
      {@const isOpen = expanded.has(n.pid)}
      <div class="sys-prow" class:selected={selectedNode?.pid === n.pid} data-pid={n.pid} style={`--depth:${row.depth}`}>
        {#if row.hasChildren}
          <button
            type="button"
            class="sys-caret"
            class:open={isOpen}
            data-toggle={n.pid}
            aria-label={`${isOpen ? "折叠" : "展开"} ${m.zh}`}
            aria-expanded={isOpen}
            onclick={() => toggle(n.pid)}
          >
            <svg viewBox="0 0 10 10" aria-hidden="true"><path d="m3.4 2 3.4 3-3.4 3" /></svg>
          </button>
        {:else}
          <button type="button" class="sys-caret" disabled tabindex="-1" aria-label="叶子节点"><span class="dotmark"></span></button>
        {/if}
        <button
          type="button"
          class="sys-pmain"
          data-open={n.pid}
          title={`${m.zh} · ${n.name}`}
          aria-label={`${m.zh}（${n.name}）`}
          onclick={() => openDetail(n)}
        >
          <span class="sys-pmain-l1">
            <ProcessIcon name={n.name} />
            <span class="sys-pmain-name">{m.zh}</span>
            <span class="sys-pmain-raw">{n.name}</span>
            <span class="sys-pmain-cpu">{pct(n.cpu)}</span>
          </span>
          <span class="sys-pmain-l2">
            <span><span class="k">PID</span><span class="v">{n.pid}</span></span>
            <span><span class="k">GPU</span><span class="v" class:gpu={n.gpu_ratio != null} class:miss={n.gpu_ratio == null}>{pct(n.gpu_ratio)}</span></span>
            <span><span class="k">内存</span><span class="v">{bytes(n.mem)}</span></span>
            <span class="sp"></span>
            <span><span class="k">↓</span><span class="v">{bytes(n.disk_read_bytes)}</span></span>
            <span><span class="k">↑</span><span class="v">{bytes(n.disk_write_bytes)}</span></span>
          </span>
        </button>
      </div>
    {/each}
  </div>
{/if}
{#if visible.length === 0 || anchors?.empty}
  <p class="sys-proc-empty" hidden={!(visible.length === 0 && !loading && !error)} data-od-id={anchors?.empty}>没有匹配的进程</p>
{/if}

{#if selectedNode}
  {@const selected = selectedNode}
  <ProcessDetail
    inline
    detail={detail}
    fallback={selected}
    loading={detailLoading}
    exited={detailExited}
    error={detailError}
    onClose={closeDetail}
    anchor={anchors?.detail}
    fullHref={href("system", { detail: "process-detail", params: { pid: String(selected.pid) } })}
    onFullNavigate={() => openFull(selected)}
  />
{:else if anchors?.detail}
  <div class="sys-pd" hidden data-od-id={anchors.detail}></div>
{/if}
