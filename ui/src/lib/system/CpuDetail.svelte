<script lang="ts">
  import Card from "../Card.svelte";
  import { formatPercent, sparklinePath } from "../format";
  import type { MetricsSnapshot } from "../types";
  import DetailShell from "./DetailShell.svelte";
  import HistoryCurve from "./HistoryCurve.svelte";
  import { clamp01 } from "./shared";

  let {
    snap,
    history = [],
    onBack,
  }: { snap: MetricsSnapshot | null; history?: number[]; onBack: () => void } = $props();

  const cores = $derived(snap?.cpu_per_core ?? []);
  const historySeries = [{ key: "cpu" as const, label: "总利用率", color: "var(--accent)" }];
</script>

<DetailShell title="CPU 详情" subtitle={cores.length ? `${cores.length} 核` : "—"} {onBack}>
  <Card title="总利用率" accent="blue">
    {#snippet right()}<span class="muted">近 48s</span>{/snippet}
    <div class="hero-row">
      <strong class="hero blue">{snap ? formatPercent(snap.cpu) : "—"}</strong>
      <svg class="spark" viewBox="0 0 300 64" preserveAspectRatio="none" aria-hidden="true">
        <path
          d={sparklinePath(history, 300, 64)}
          fill="none"
          stroke="var(--accent)"
          stroke-width="1.6"
          stroke-linejoin="round"
        />
      </svg>
    </div>
  </Card>

  <HistoryCurve title="CPU 历史" accent="blue" series={historySeries} />

  <Card title="每核热力" accent="cyan">
    {#snippet right()}<span class="muted">当前采样</span>{/snippet}
    {#if cores.length === 0}
      <p class="empty">每核利用率 —</p>
    {:else}
      <div class="heat">
        {#each cores as value, i (i)}
          <div class="tile" style={`--load:${Math.round(clamp01(value) * 100)}%`}>
            <span class="tile-idx">核心 {i}</span>
            <strong class="tile-val">{formatPercent(value)}</strong>
          </div>
        {/each}
      </div>
    {/if}
  </Card>
</DetailShell>

<style>
  .muted { color: var(--ink-3); font-size: 11px; }
  .blue { color: var(--accent); }

  .hero-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .hero {
    font-family: var(--font-num);
    font-size: 21px;
    font-weight: 680;
    letter-spacing: -0.03em;
    line-height: 1;
    font-variant-numeric: tabular-nums;
    min-width: 60px;
  }

  .spark { flex: 1 1 auto; height: 44px; min-width: 0; }

  .heat {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 5px;
  }

  .tile {
    border-radius: var(--r-control);
    padding: 4px 6px;
    display: flex;
    flex-direction: column;
    gap: 1px;
    background: color-mix(in srgb, var(--accent) calc(var(--load) * 0.5), var(--card));
    border: 1px solid color-mix(in srgb, var(--accent) calc(var(--load) * 0.35), var(--hairline));
  }

  .tile-idx { font-size: 11px; line-height: 1.25; color: var(--ink-2); }

  .tile-val {
    font-family: var(--font-num);
    font-size: 13.5px;
    font-weight: 680;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
    line-height: 1.2;
  }

  .empty { margin: 6px 0 2px; font-size: 12px; color: var(--ink-3); }
</style>
