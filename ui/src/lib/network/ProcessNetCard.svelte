<script lang="ts">
  import { formatBytesShort } from "../format";
  import { networkProcessHistory, type NetworkProcessHistory } from "../system/api";
  import type { ProcessTraffic } from "../types";
  import { procMeta } from "../system/processMeta";
  import ProcessIcon from "../system/ProcessIcon.svelte";
  import { navigate } from "../router.svelte";
  import { appRows, compactBytes, processRows, rowMatches, rowParams, rowTitle, type NetMode, type NetRow } from "./rows";

  /// 网络页「进程流量」卡：按应用 / 按进程、搜索、点击进入进程详情（?tab=network&detail=network-process）。
  let {
    top,
    enabled = true,
    active = true,
    refreshKey = 0,
  }: { top: ProcessTraffic[]; enabled?: boolean; active?: boolean; refreshKey?: number } = $props();

  const REFRESH_MS = 5_000;
  let mode = $state<NetMode>("app");
  let query = $state("");
  let history = $state<NetworkProcessHistory | null>(null);
  let failed = $state(false);
  let searchEl: HTMLInputElement | undefined = $state();

  /// 拉取近 60 秒进程历史；失败只置标记，由失败态的「重试」或定时轮询恢复。
  async function load(): Promise<void> {
    try {
      const next = await networkProcessHistory(60);
      history = next;
      failed = false;
    } catch {
      failed = true;
    }
  }

  $effect(() => {
    let alive = true;
    const tickLoad = () => {
      if (!alive) return;
      void load();
    };
    tickLoad();
    const timer = setInterval(tickLoad, REFRESH_MS);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  /// ⌘R 刷新（D1）：App 广播后立即重拉一次。
  $effect(() => {
    if (refreshKey > 0) void load();
  });

  function isEditable(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false;
    if (target.isContentEditable) return true;
    return ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
  }

  /// 进程流量搜索框：⌘F 或 / 聚焦（输入框已聚焦时 / 当普通字符输入）。
  function onKeydown(event: KeyboardEvent): void {
    if (!active || event.defaultPrevented) return;
    if (event.isComposing || event.keyCode === 229) return;
    const mod = event.metaKey || event.ctrlKey;
    const find = mod && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "f";
    const slash = !mod && !event.altKey && event.key === "/" && !isEditable(event.target);
    if (!find && !slash) return;
    event.preventDefault();
    searchEl?.focus();
    searchEl?.select();
  }

  const rows = $derived.by((): NetRow[] => {
    const all = mode === "app" ? appRows(history, top) : processRows(history);
    return all.filter((row) => rowMatches(row, query));
  });

  const emptyText = $derived.by(() => {
    if (!enabled) return "进程网络采集已关闭（可在 设置 → 系统 开启）";
    if (failed) return "进程网络历史读取失败 —";
    if (query.trim() !== "") return "没有匹配的进程";
    if (mode === "process") return "暂无进程级历史 —";
    return top.length === 0 ? "采样中…" : "暂无进程流量 —";
  });

  function open(row: NetRow) {
    navigate("network", { detail: "network-process", params: rowParams(row) });
  }
</script>

<svelte:window onkeydown={onKeydown} />

<section class="ph-card ph-n-proc" aria-label="进程流量" data-od-id="nw-proc">
  <div class="ph-n-card-head">
    <span class="ph-block-title">进程流量</span>
    <span class="ph-muted">{enabled ? "按实时速率 · Top 10 · 点击展开近 5 分钟曲线" : "采集已关闭"}</span>
  </div>
  <div class="ph-n-proc-ctl">
    <div class="ph-n-modes" role="group" aria-label="进程流量聚合方式" data-od-id="nw-proc-modes">
      <button type="button" aria-pressed={mode === "app"} onclick={() => (mode = "app")}>按应用</button>
      <button type="button" aria-pressed={mode === "process"} onclick={() => (mode = "process")}>按进程</button>
    </div>
    <label class="ph-n-search" data-od-id="nw-proc-search">
      <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><circle cx="7" cy="7" r="4.2" /><path d="m10.2 10.2 3 3" /></svg>
      <input
        type="search"
        placeholder="搜索中文名 / 英文名 / PID"
        aria-label="搜索进程流量"
        bind:value={query}
        bind:this={searchEl}
        autocomplete="off"
        spellcheck="false"
      />
    </label>
  </div>
  {#if rows.length > 0}
    <div class="ph-n-toplist" data-od-id="nw-proc-list">
      {#each rows as row, i (row.key)}
        {@const meta = procMeta(row.name)}
        <button type="button" class="ph-n-prow" title={rowTitle(row)} onclick={() => open(row)}>
          <span class="ph-n-rank">{i + 1}</span>
          <ProcessIcon name={row.name} />
          <span class="ph-n-pinfo">
            <span class="ph-n-pname">{meta.zh}{#if row.mode === "process" && row.pid !== undefined}<em>#{row.pid}</em>{/if}</span>
            <span class="ph-n-pmeta">
              <span class="ph-n-praw">{row.name}</span>
              <span class="ph-n-pval"><span class="rx">↓{compactBytes(formatBytesShort(row.rx_bps))}</span><span class="tx">↑{compactBytes(formatBytesShort(row.tx_bps))}</span></span>
            </span>
          </span>
        </button>
      {/each}
    </div>
  {:else}
    <p class="ph-n-empty">
      {emptyText}
      {#if failed && enabled}
        <button type="button" class="ph-btn" data-testid="network-proc-retry" onclick={() => void load()}>重试</button>
      {/if}
    </p>
  {/if}
</section>
