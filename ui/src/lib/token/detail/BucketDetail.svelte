<script lang="ts">
  import type { TokenBucketDetail } from "../types";
  import { usageTotal } from "../types";
  import { formatCount, formatClock, formatShare, formatTokensShort } from "../format";

  let { detail }: { detail: TokenBucketDetail } = $props();

  const usage = $derived(detail.usage);
  const total = $derived(usageTotal(usage));
  const previousTotal = $derived(usageTotal(detail.previous));
  const delta = $derived(
    usage && detail.previous && previousTotal > 0 ? (total - previousTotal) / previousTotal : null,
  );
  const rows = $derived(
    usage
      ? [
          { label: "缓存读", value: usage.cache_read, color: "var(--violet)", share: total > 0 ? usage.cache_read / total : null },
          { label: "未缓存输入", value: usage.uncached_in, color: "var(--blue)", share: total > 0 ? usage.uncached_in / total : null },
          { label: "输出", value: usage.output, color: "var(--green)", share: total > 0 ? usage.output / total : null },
          { label: "缓存写", value: usage.cache_write, color: "var(--ink-3)", share: total > 0 ? usage.cache_write / total : null },
        ]
      : [],
  );
  const maxShare = $derived(detail.top_models.reduce((max, row) => Math.max(max, row.share), 0.0001));
</script>

<div class="hero card">
  <div class="hero-main">
    <span class="label">{detail.bucket_label} · 单桶明细</span>
    <span class="total" class:missing={usage == null}>
      {usage == null ? "—" : formatTokensShort(total)}
      {#if usage != null}<em>tok</em>{/if}
    </span>
  </div>
  <div class="hero-side">
    <span class="req">{formatCount(detail.requests)} 请求</span>
    <span class="prev">{detail.previous_label} {usage == null ? "—" : formatTokensShort(previousTotal)}</span>
    <span class="delta" class:up={delta != null && delta > 0} class:down={delta != null && delta < 0}>
      {delta == null ? "—" : `${delta > 0 ? "↑" : delta < 0 ? "↓" : "持平"} ${Math.abs(delta * 100).toFixed(1)}%`}
    </span>
  </div>
</div>

{#if usage == null}
  <div class="empty card">
    <span class="empty-title">该桶无数据（—）</span>
    <span class="empty-sub">这一桶没有会话落地，图上按空列处理；不补 0、不插值。</span>
  </div>
{:else}
  <div class="split card">
    {#each rows as row (row.label)}
      <div class="srow">
        <i class="dot" style:background={row.color}></i>
        <span class="sname">{row.label}</span>
        <span class="sbar">
          {#if row.share != null}<i style:width={`${(row.share * 100).toFixed(1)}%`} style:background={row.color}></i>{/if}
        </span>
        <span class="sshare">{row.share == null ? "—" : formatShare(row.share)}</span>
        <span class="svalue">{formatTokensShort(row.value)}</span>
      </div>
    {/each}
    <div class="srow meta">
      <span class="sname">起始</span>
      <span class="mvalue">{formatClock(detail.start_ms)} · UTC+8</span>
      <span class="svalue">{formatCount(detail.requests)} req</span>
    </div>
  </div>

  <div class="models card">
    <div class="mhead">
      <span class="mtitle">Top 模型</span>
      <span class="msub">按本桶四桶合计</span>
    </div>
    {#each detail.top_models as model (model.label)}
      <div class="mrow">
        <span class="mname" title={model.label}>{model.label}</span>
        <span class="mbar"><i style:width={`${Math.max(3, (model.share / maxShare) * 100).toFixed(1)}%`}></i></span>
        <span class="mshare">{formatShare(model.share)}</span>
        <span class="mvalue">{formatTokensShort(usageTotal(model.usage))}</span>
      </div>
    {/each}
  </div>

  <p class="note">单桶 = 该小时 / 该天窗口内的事件合计；provider 只在悬停文案里给出。</p>
{/if}

<style>
  .card {
    background: var(--card);
    border: 0.5px solid var(--hairline);
    border-radius: var(--r-card);
    flex: 0 0 auto;
  }

  .hero {
    min-height: 88px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 12px;
  }

  .hero-main { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
  .label { font-size: 11.5px; color: var(--ink-2); white-space: nowrap; }

  .total {
    font-family: var(--font-num);
    font-size: 25px;
    font-weight: 700;
    line-height: 1.05;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.3px;
    white-space: nowrap;
  }

  .total.missing { color: var(--ink-3); }
  .total em { font-style: normal; font-size: 11.5px; font-weight: 500; color: var(--ink-3); margin-left: 4px; }

  .hero-side { display: flex; flex-direction: column; align-items: flex-end; gap: 4px; }
  .req { font-size: 11.5px; color: var(--ink-2); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .prev { font-size: 11px; color: var(--ink-3); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .delta { font-size: 11.5px; color: var(--ink-2); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .delta.up { color: var(--warning); }
  .delta.down { color: var(--success); }

  .split { padding: 6px 12px; }

  .srow { display: flex; align-items: center; gap: 6px; height: 26px; }
  .dot { width: 6px; height: 6px; border-radius: 2px; flex: 0 0 auto; }
  .sname { font-size: 12px; color: var(--ink-2); flex: 0 0 76px; white-space: nowrap; }
  .sbar { flex: 1 1 auto; height: 4px; border-radius: 2px; background: var(--track); overflow: hidden; }
  .sbar i { display: block; height: 100%; border-radius: 2px; }
  .sshare { flex: 0 0 46px; text-align: right; font-size: 11px; color: var(--ink-3); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .svalue { flex: 0 0 64px; text-align: right; font-family: var(--font-num); font-size: 12px; font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .meta { border-top: 0.5px solid var(--hairline); margin-top: 4px; padding-top: 4px; height: 30px; }
  .mvalue { font-size: 11px; color: var(--ink-3); white-space: nowrap; }

  .models { padding: 7px 12px 9px; }
  .mhead { display: flex; align-items: baseline; gap: 6px; height: 22px; }
  .mtitle { font-size: 12.5px; font-weight: 600; white-space: nowrap; }
  .msub { font-size: 11px; color: var(--ink-3); white-space: nowrap; }
  .mrow { display: flex; align-items: center; gap: 6px; height: 24px; }
  .mname { flex: 0 0 190px; font-size: 11.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mbar { flex: 1 1 auto; height: 4px; border-radius: 2px; background: var(--track); overflow: hidden; }
  .mbar i { display: block; height: 100%; border-radius: 2px; background: var(--blue); }
  .mshare { flex: 0 0 46px; text-align: right; font-size: 11px; color: var(--ink-3); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .models .mvalue { flex: 0 0 58px; text-align: right; font-family: var(--font-num); font-size: 12px; font-weight: 600; font-variant-numeric: tabular-nums; color: var(--ink); }

  .empty { padding: 26px 14px; display: flex; flex-direction: column; gap: 5px; align-items: center; text-align: center; }
  .empty-title { font-size: 13px; font-weight: 600; color: var(--ink); }
  .empty-sub { font-size: 11.5px; line-height: 1.5; color: var(--ink-3); }

  .note { margin: 2px 0 0; font-size: 11px; line-height: 1.45; color: var(--ink-3); padding: 0 2px; }
</style>
