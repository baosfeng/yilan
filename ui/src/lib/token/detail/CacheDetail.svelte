<script lang="ts">
  import type { TokenCacheDetail } from "../types";
  import { usageTotal } from "../types";
  import { formatRate, formatShare, formatTokens, formatTokensShort } from "../format";
  import Ring from "../charts/Ring.svelte";
  import TokenLine from "../charts/TokenLine.svelte";

  let { detail }: { detail: TokenCacheDetail } = $props();

  const usage = $derived(detail.usage);
  const input = $derived(usage.cache_read + usage.uncached_in);
  const rate = $derived(detail.hit_rate);
  const previous = $derived(detail.previous_hit_rate);
  const pointDelta = $derived(rate != null && previous != null ? (rate - previous) * 100 : null);
  const valid = $derived(detail.series.filter((value): value is number => value != null));
  const axisNote = $derived.by(() => {
    if (valid.length === 0) return `无有效桶 · ${detail.total_buckets} 桶`;
    const lo = Math.min(...valid);
    const hi = Math.max(...valid);
    if (hi - lo < 0.0005) return `纵轴 ${formatRate(hi)} 持平`;
    return `纵轴 ${formatRate(lo)} – ${formatRate(hi)}`;
  });
  const rows = $derived([
    { label: "缓存读", value: formatTokensShort(usage.cache_read), raw: formatTokens(usage.cache_read), share: input > 0 ? usage.cache_read / input : null, color: "var(--violet)" },
    { label: "未缓存输入", value: formatTokensShort(usage.uncached_in), raw: formatTokens(usage.uncached_in), share: input > 0 ? usage.uncached_in / input : null, color: "var(--blue)" },
    { label: "输出", value: formatTokensShort(usage.output), raw: formatTokens(usage.output), share: null, color: "var(--green)" },
    { label: "节省倍数", value: detail.saved_ratio == null ? "—" : `${detail.saved_ratio.toFixed(1)}×`, raw: "缓存读 ÷ 未缓存输入", share: null, color: "var(--amber)" },
  ]);
</script>

<div class="hero card">
  <Ring value={rate} size={62} stroke={6} />
  <div class="hero-text">
    <span class="rate">{formatRate(rate)}</span>
    <span class="label">缓存命中率 · 输出不进分母</span>
  </div>
  <div class="hero-side">
    <span class="cmp">上期 {formatRate(previous)}</span>
    <span class="delta" class:up={pointDelta != null && pointDelta > 0} class:down={pointDelta != null && pointDelta < 0}>
      {pointDelta == null
        ? "无同期数据"
        : `${pointDelta > 0 ? "↑" : pointDelta < 0 ? "↓" : "持平"} ${Math.abs(pointDelta).toFixed(2)} pt`}
    </span>
    <span class="total">窗口合计 {formatTokensShort(usageTotal(usage))} tok</span>
  </div>
</div>

<div class="split card">
  {#each rows as row (row.label)}
    <div class="srow">
      <i class="dot" style:background={row.color}></i>
      <span class="sname">{row.label}</span>
      <span class="sbar">
        {#if row.share != null}<i style:width={`${(row.share * 100).toFixed(1)}%`} style:background={row.color}></i>{/if}
      </span>
      <span class="sshare">{row.share == null ? "" : formatShare(row.share)}</span>
      <span class="svalue" title={row.raw}>{row.value}</span>
    </div>
  {/each}
</div>

<div class="trend card">
  <div class="thead">
    <span class="ttitle">命中率走势</span>
    <span class="tnote">{axisNote}</span>
    <span class="tsub">{detail.total_buckets} 桶 · 缺口断开</span>
  </div>
  <div class="line">
    <TokenLine values={detail.series} labels={detail.labels} height={96} />
  </div>
</div>

<div class="sample card">
  <div class="sline"><span>对照</span><b>{detail.compare_label}</b><span class="muted">· {detail.compare_note}</span></div>
  <div class="sline"><span>样本</span><b>{detail.valid_buckets} / {detail.total_buckets} 桶有效</b><span class="muted">· 分母为 0 的桶显示「—」，不补 0</span></div>
</div>

<style>
  .card {
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 10px;
    flex: 0 0 auto;
  }

  .hero {
    height: 88px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
  }

  .hero-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .rate {
    font-size: 25px;
    font-weight: 700;
    line-height: 1;
    letter-spacing: -0.4px;
    font-variant-numeric: tabular-nums;
  }

  .label {
    font-size: 9px;
    color: var(--ink-3);
  }

  .hero-side {
    margin-left: auto;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 3px;
  }

  .cmp { font-size: 9.5px; color: var(--ink-2); }
  .delta { font-size: 10px; color: var(--ink-2); font-variant-numeric: tabular-nums; }
  .delta.up { color: var(--green); }
  .delta.down { color: var(--amber); }
  .total { font-size: 9.5px; color: var(--ink-3); font-variant-numeric: tabular-nums; }

  .split {
    padding: 4px 12px;
  }

  .srow {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 21px;
  }

  .dot { width: 6px; height: 6px; border-radius: 2px; flex: 0 0 auto; }
  .sname { font-size: 9.5px; color: var(--ink-2); flex: 0 0 62px; }
  .sbar { flex: 1 1 auto; height: 4px; border-radius: 2px; background: color-mix(in srgb, var(--ink-3) 12%, transparent); overflow: hidden; }
  .sbar i { display: block; height: 100%; border-radius: 2px; }
  .sshare { flex: 0 0 42px; text-align: right; font-size: 8.5px; color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .svalue { flex: 0 0 58px; text-align: right; font-size: 10px; font-weight: 600; font-variant-numeric: tabular-nums; }

  .trend {
    padding: 6px 8px 4px;
  }

  .thead {
    display: flex;
    align-items: baseline;
    gap: 6px;
    padding: 0 2px 2px;
  }

  .ttitle { font-size: 10px; font-weight: 600; }
  .tnote { font-size: 8.5px; color: var(--ink-2); font-variant-numeric: tabular-nums; }
  .tsub { margin-left: auto; font-size: 8.5px; color: var(--ink-3); }

  .line { height: 96px; }

  .sample {
    padding: 5px 12px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .sline {
    display: flex;
    align-items: baseline;
    gap: 5px;
    font-size: 8.5px;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .sline b { font-weight: 600; color: var(--ink); flex: 0 0 auto; }
  .muted { color: var(--ink-3); overflow: hidden; text-overflow: ellipsis; }
</style>
