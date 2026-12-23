<script lang="ts">
  import { formatBytesShort } from "../format";
  import { networkProcessHistory, type NetworkProcessHistory } from "../system/api";
  import type { ProcessTraffic } from "../types";
  import { procMeta } from "../system/processMeta";
  import ProcessIcon from "../system/ProcessIcon.svelte";
  import { navigate } from "../router.svelte";
  import { appRows, compactBytes, processRows, rowMatches, rowParams, rowTitle, type NetMode, type NetRow } from "./rows";

  /// 网络页「进程流量」卡：按应用 / 按进程、搜索、点击进入进程详情（?tab=network&detail=network-process）。
  let { top, enabled = true }: { top: ProcessTraffic[]; enabled?: boolean } = $props();

  const REFRESH_MS = 5_000;
  let mode = $state<NetMode>("app");
  let query = $state("");
  let history = $state<NetworkProcessHistory | null>(null);
  let failed = $state(false);

  $effect(() => {
    let alive = true;
    const load = () => {
      networkProcessHistory(60)
        .then((next) => {
          if (!alive) return;
          history = next;
          failed = false;
        })
        .catch(() => {
          if (alive) failed = true;
        });
    };
    load();
    const timer = setInterval(load, REFRESH_MS);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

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
    <p class="ph-n-empty">{emptyText}</p>
  {/if}
</section>
