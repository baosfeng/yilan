<script lang="ts">
  import type { TokenTrendDetail } from "../types";
  import { usageTotal } from "../types";
  import { formatCount, formatRate, formatTokens, formatTokensShort } from "../format";

  let { detail }: { detail: TokenTrendDetail } = $props();

  const valid = $derived(detail.days.filter((day) => day.usage != null));
  const total = $derived(valid.reduce((sum, day) => sum + usageTotal(day.usage), 0));
  const requests = $derived(valid.reduce((sum, day) => sum + day.requests, 0));
  const cacheRead = $derived(valid.reduce((sum, day) => sum + (day.usage?.cache_read ?? 0), 0));
  const uncached = $derived(valid.reduce((sum, day) => sum + (day.usage?.uncached_in ?? 0), 0));
  const overallRate = $derived(uncached + cacheRead > 0 ? cacheRead / (cacheRead + uncached) : null);
  const maxTotal = $derived(valid.reduce((max, day) => Math.max(max, usageTotal(day.usage)), 1));
</script>

<div class="head card">
  <div class="hrow">
    <span class="title">天趋势明细</span>
    <span class="sub">{valid.length} / {detail.days.length} 天有数据</span>
  </div>
  <div class="kpis">
    <span>合计 <b>{formatTokensShort(total)}</b></span>
    <span>请求 <b>{formatCount(requests)}</b></span>
    <span>命中率 <b>{formatRate(overallRate)}</b></span>
    <span class="foot-hint">最多展示 33 天</span>
  </div>
</div>

<div class="table card">
  <div class="trow thead">
    <span class="c-date">日期</span>
    <span class="c-bar"></span>
    <span class="c-total">总量</span>
    <span class="c-num">未缓存</span>
    <span class="c-num">输出</span>
    <span class="c-num">缓存读</span>
    <span class="c-num">请求</span>
    <span class="c-rate">命中率</span>
  </div>
  {#each detail.days as day (day.label)}
    <div class="trow" class:empty={day.usage == null} title={day.usage == null ? `${day.label} 无会话` : `${day.label} · ${formatTokens(usageTotal(day.usage))} tok`}>
      <span class="c-date">{day.label}</span>
      <span class="c-bar">
        {#if day.usage}<i style:width={`${Math.max(2, (usageTotal(day.usage) / maxTotal) * 100).toFixed(1)}%`}></i>{/if}
      </span>
      <span class="c-total">{day.usage == null ? "—" : formatTokensShort(usageTotal(day.usage))}</span>
      <span class="c-num">{day.usage == null ? "—" : formatTokensShort(day.usage.uncached_in)}</span>
      <span class="c-num">{day.usage == null ? "—" : formatTokensShort(day.usage.output)}</span>
      <span class="c-num">{day.usage == null ? "—" : formatTokensShort(day.usage.cache_read)}</span>
      <span class="c-num">{day.usage == null ? "—" : formatCount(day.requests)}</span>
      <span class="c-rate">{formatRate(day.hit_rate)}</span>
    </div>
  {/each}
</div>

<style>
  .card {
    background: var(--card);
    border: 0.5px solid var(--hairline);
    border-radius: var(--r-card);
    flex: 0 0 auto;
  }

  .head { padding: 8px 12px 7px; }
  .hrow { display: flex; align-items: baseline; gap: 6px; }
  .title { font-size: 12.5px; font-weight: 600; white-space: nowrap; }
  .sub { margin-left: auto; font-size: 11px; color: var(--ink-3); font-variant-numeric: tabular-nums; white-space: nowrap; }

  .kpis { display: flex; align-items: baseline; gap: 12px; margin-top: 6px; font-size: 11px; color: var(--ink-3); white-space: nowrap; }
  .kpis b { font-family: var(--font-num); font-size: 12.5px; color: var(--ink); font-weight: 620; font-variant-numeric: tabular-nums; }
  /* 不叫 .hint：避免与 snip/overlay.css 的全局顶部浮条同名。 */
  .foot-hint { margin-left: auto; }

  .table { padding: 4px 10px 6px; }

  .trow {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    border-top: 0.5px solid color-mix(in srgb, var(--hairline) 65%, transparent);
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .trow.thead {
    height: 22px;
    border-top: 0;
    font-size: 11px;
    color: var(--ink-3);
  }

  .trow.empty span { color: var(--ink-3); }

  .c-date { flex: 0 0 48px; color: var(--ink-2); }
  .c-bar { flex: 1 1 auto; height: 4px; border-radius: 2px; background: var(--track); overflow: hidden; }
  .c-bar i { display: block; height: 100%; border-radius: 2px; background: var(--violet); }
  .c-total { flex: 0 0 54px; text-align: right; font-weight: 620; color: var(--ink); }
  .c-num { flex: 0 0 52px; text-align: right; color: var(--ink-2); }
  .c-rate { flex: 0 0 46px; text-align: right; color: var(--ink-2); }
</style>
