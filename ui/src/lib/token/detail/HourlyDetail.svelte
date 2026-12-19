<script lang="ts">
  import type { TokenBucket, TokenHourlyDetail } from "../types";
  import { formatTokensShort } from "../format";
  import TokenBars from "../charts/TokenBars.svelte";
  import { FAMILY } from "../charts/palette";

  let { detail, onbucket }: { detail: TokenHourlyDetail; onbucket?: (index: number) => void } = $props();

  /// 三段拆分复用主图组件：全 null 的小时仍为 null，柱留空列。
  const buckets = $derived<TokenBucket[]>(
    detail.hours.map((hour, index) => ({
      label: hour.label,
      start_ms: index,
      usage:
        hour.cache_read == null && hour.uncached_in == null && hour.output == null
          ? null
          : {
              cache_read: hour.cache_read ?? 0,
              uncached_in: hour.uncached_in ?? 0,
              output: hour.output ?? 0,
              cache_write: 0,
            },
      requests: 0,
      previous: null,
    })),
  );

  const totals = $derived.by(() => {
    let cache = 0;
    let uncached = 0;
    let output = 0;
    for (const hour of detail.hours) {
      cache += hour.cache_read ?? 0;
      uncached += hour.uncached_in ?? 0;
      output += hour.output ?? 0;
    }
    return { cache, uncached, output };
  });

  const active = $derived(detail.hours.filter((hour) => hour.cache_read != null || hour.uncached_in != null).length);
</script>

<div class="head card">
  <div class="hrow">
    <span class="title">24 小时三段拆分</span>
    <span class="sub">{active} / {detail.hours.length} 小时有会话</span>
  </div>
  <div class="legend">
    {#each FAMILY as family (family.key)}
      <span class="key"><i style:background={family.color}></i>{family.label}</span>
    {/each}
    <span class="foot-hint">空列 = 该小时无会话</span>
  </div>
</div>

<div class="chart card">
  <TokenBars buckets={buckets} mode="stacked" metric="tokens" height={188} onbar={onbucket} />
</div>

<div class="sum card">
  <div class="cell"><span>缓存读</span><b>{formatTokensShort(totals.cache)}</b></div>
  <div class="cell"><span>未缓存输入</span><b>{formatTokensShort(totals.uncached)}</b></div>
  <div class="cell"><span>输出</span><b>{formatTokensShort(totals.output)}</b></div>
</div>

<p class="note">三段互斥相加 = 当日总量；未到的小时与无会话的小时留空，不补 0、不插值。</p>

<style>
  .card {
    background: var(--card);
    border: 0.5px solid var(--hairline);
    border-radius: var(--r-card);
    flex: 0 0 auto;
  }

  .head { padding: 8px 12px 6px; }
  .hrow { display: flex; align-items: baseline; gap: 6px; }
  .title { font-size: 12.5px; font-weight: 600; white-space: nowrap; }
  .sub { margin-left: auto; font-size: 11px; color: var(--ink-3); font-variant-numeric: tabular-nums; white-space: nowrap; }

  .legend { display: flex; align-items: center; gap: 10px; margin-top: 5px; font-size: 11px; color: var(--ink-3); white-space: nowrap; }
  .key { display: inline-flex; align-items: center; gap: 4px; }
  .key i { width: 6px; height: 6px; border-radius: 2px; display: inline-block; }
  /* 不叫 .hint：避免与 snip/overlay.css 的全局顶部浮条同名。 */
  .foot-hint { margin-left: auto; }

  .chart { padding: 6px 10px 3px; }

  .sum {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
    padding: 8px 12px;
  }

  .cell { display: flex; flex-direction: column; gap: 1px; }
  .cell span { font-size: 11px; line-height: 1.25; color: var(--ink-3); }
  .cell b { font-family: var(--font-num); font-size: 15px; line-height: 1.2; font-weight: 620; font-variant-numeric: tabular-nums; }

  .note { margin: 2px 0 0; font-size: 11px; line-height: 1.45; color: var(--ink-3); padding: 0 2px; }
</style>
