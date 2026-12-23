<script lang="ts">
  import { formatBytesShort, formatPercent } from "../format";
  import type { ProcessDetail as ProcessDetailData, ProcessTreeNode } from "../types";
  import { procMeta } from "./processMeta";
  import ProcessIcon from "./ProcessIcon.svelte";
  import { formatStartTime } from "./shared";

  /// 进程详情内容（原型 system/09-process-detail.html + 05-pressure 内嵌 .sys-pd）：
  /// inline=true 供进程树卡片内嵌；否则直接放进独立详情页的 .sys-card。
  let {
    detail = null,
    fallback = null,
    pid = null,
    loading = false,
    exited = false,
    error = null,
    inline = false,
    onClose = undefined,
    closeHref = undefined,
    onCloseNavigate = undefined,
    fullHref = undefined,
    onFullNavigate = undefined,
  }: {
    detail?: ProcessDetailData | null;
    fallback?: ProcessTreeNode | null;
    pid?: number | null;
    loading?: boolean;
    exited?: boolean;
    error?: string | null;
    inline?: boolean;
    onClose?: () => void;
    closeHref?: string;
    onCloseNavigate?: () => void;
    /// 独立进程详情页入口（?tab=system&detail=process-detail&pid=…）。
    fullHref?: string;
    onFullNavigate?: () => void;
  } = $props();

  const resolvedName = $derived(detail?.name ?? fallback?.name ?? "");
  const meta = $derived(procMeta(resolvedName));
  const pidText = $derived(detail?.pid ?? fallback?.pid ?? pid ?? null);
  const ppidText = $derived(detail?.ppid ?? fallback?.ppid ?? null);
  const cpu = $derived(detail?.cpu ?? fallback?.cpu ?? null);
  const mem = $derived(detail?.mem ?? fallback?.mem ?? null);
  const gpuRatio = $derived(detail?.gpu_ratio ?? fallback?.gpu_ratio ?? null);
  const gpuTime = $derived(detail?.gpu_time_ns ?? fallback?.gpu_time_ns ?? null);
  const diskRead = $derived(detail?.disk_read_bytes ?? fallback?.disk_read_bytes ?? null);
  const diskWrite = $derived(detail?.disk_write_bytes ?? fallback?.disk_write_bytes ?? null);
  const threads = $derived(detail?.threads ?? null);
  const openFiles = $derived(detail?.open_files ?? null);
  const startText = $derived(formatStartTime(detail?.start_ms));

  function pct(value: number | null | undefined): string {
    return value === null || value === undefined ? "—" : formatPercent(value);
  }
  function bytes(value: number | null | undefined): string {
    return value === null || value === undefined ? "—" : formatBytesShort(value);
  }
  function gpuSeconds(value: number | null | undefined): string {
    return value === null || value === undefined ? "—" : `${(value / 1_000_000_000).toFixed(1)} s`;
  }
</script>

{#snippet cell(k: string, v: string)}
  <div class="sys-pd-cell"><span class="sys-pd-k">{k}</span><span class="sys-pd-v" title={v}>{v}</span></div>
{/snippet}

{#snippet content()}
  <div class="sys-pd-head">
    <ProcessIcon name={resolvedName} large />
    <div class="sys-pd-id">
      {#if fullHref && resolvedName}
        <a class="sys-pd-name" href={fullHref} title={`${meta.zh} · ${resolvedName}`} onclick={(event) => { if (onFullNavigate) { event.preventDefault(); onFullNavigate(); } }}>{meta.zh}</a>
      {:else}
        <span class="sys-pd-name" title={resolvedName ? `${meta.zh} · ${resolvedName}` : "进程详情"}>{resolvedName ? meta.zh : "—"}</span>
      {/if}
      <span class="sys-pd-sub">
        <span class="sys-pd-raw" title={resolvedName}>{resolvedName || "—"}</span>
        <span class="sys-meta">pid {pidText ?? "—"} · ppid {ppidText ?? "—"}</span>
      </span>
    </div>
    {#if closeHref}
      <a class="sys-iconbtn" href={closeHref} aria-label="关闭进程详情并返回进程树" title="关闭并返回进程树" onclick={(event) => { if (onCloseNavigate) { event.preventDefault(); onCloseNavigate(); } }}>
        <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="m4 4 8 8M12 4l-8 8" /></svg>
      </a>
    {:else if onClose}
      <button type="button" class="sys-iconbtn" aria-label="关闭进程详情" title="关闭进程详情" onclick={onClose}>
        <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="m4 4 8 8M12 4l-8 8" /></svg>
      </button>
    {/if}
  </div>
  {#if loading}
    <p class="sys-proc-loading">读取中…</p>
  {:else if error}
    <p class="sys-proc-error"><span>{error}</span></p>
  {:else if exited || !detail}
    <p class="sys-proc-empty">进程已退出</p>
  {:else}
    <div class="sys-pd-body">
      <div class="sys-pd-grid">
        {@render cell("CPU", pct(cpu))}
        {@render cell("内存", bytes(mem))}
        {@render cell("线程", threads !== null ? String(threads) : "—")}
        {@render cell("打开文件", openFiles !== null ? String(openFiles) : "—")}
        {@render cell("GPU 占比", pct(gpuRatio))}
        {@render cell("GPU 累计", gpuSeconds(gpuTime))}
        {@render cell("磁盘读（累计）", bytes(diskRead))}
        {@render cell("磁盘写（累计）", bytes(diskWrite))}
      </div>
      <div class="sys-pd-paths">
        <span class="sys-pd-pl">启动</span><span class="sys-pd-pv">{startText}</span>
        <span class="sys-pd-pl">路径</span><span class="sys-pd-pv mono wrap" title={detail.exe ?? ""}>{detail.exe ?? "—"}</span>
        <span class="sys-pd-pl">命令行</span><span class="sys-pd-pv mono wrap" title={detail.cmd ?? ""}>{detail.cmd ?? "—"}</span>
      </div>
    </div>
  {/if}
{/snippet}

{#if inline}
  <div class="sys-pd" data-testid="proc-detail">{@render content()}</div>
{:else}
  {@render content()}
{/if}
