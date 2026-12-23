<script lang="ts">
  import { formatRate } from "../format";

  /// 缓存命中率走势（原型 #tk-line）：每桶一个点、null 断线、孤立点画圆；悬停读数，点击进单桶详情。
  let {
    series,
    labels,
    axisNote,
    onpick,
  }: {
    series: (number | null)[];
    labels: string[];
    axisNote: string;
    onpick: (index: number) => void;
  } = $props();

  const PAD_L = 44;
  const PAD_R = 8;
  const PAD_T = 6;
  const PAD_B = 16;
  const H = 112;
  const PLOT_H = H - PAD_T - PAD_B;

  let active = $state<number | null>(null);
  let chartWidth = $state(0);
  let svgEl: SVGSVGElement | undefined = $state();

  const list = $derived(series);
  const validVals = $derived(list.filter((value): value is number => value != null));
  const lo = $derived(validVals.length ? Math.min(...validVals) : 0);
  const hi = $derived(validVals.length ? Math.max(...validVals) : 1);
  const W = $derived(Math.max(240, Math.round(chartWidth || 392)));
  const plotW = $derived(Math.max(24, W - PAD_L - PAD_R));
  const rg = $derived.by(() => {
    let a = lo;
    let b = hi;
    if (!validVals.length) return { lo: 0, hi: 1 };
    if (b - a < 0.002) {
      const mid = (b + a) / 2;
      a = Math.max(0, mid - 0.004);
      b = Math.min(1, mid + 0.004);
    }
    const pad = (b - a) * 0.15;
    return { lo: Math.max(0, a - pad), hi: Math.min(1, b + pad) };
  });
  const tsub = $derived(
    active == null
      ? `${list.length} 桶 · 缺口断开`
      : `${labels[active] ?? ""} · ${list[active] == null ? "— 无有效桶" : formatRate(list[active])}`,
  );

  function xAt(index: number): number {
    return list.length <= 1 ? PAD_L + plotW / 2 : PAD_L + (index / (list.length - 1)) * plotW;
  }
  function yOf(value: number): number {
    return PAD_T + PLOT_H - ((value - rg.lo) / (rg.hi - rg.lo || 1)) * PLOT_H;
  }
  function pathOf(points: { x: number; y: number }[]): string {
    return points.map((point, idx) => `${idx === 0 ? "M" : "L"}${point.x.toFixed(2)},${point.y.toFixed(2)}`).join(" ");
  }

  const segments = $derived.by(() => {
    const out: { pts: { x: number; y: number; i: number; v: number }[]; iso: boolean; d: string }[] = [];
    let cur: { x: number; y: number; i: number; v: number }[] = [];
    list.forEach((value, index) => {
      if (value == null) {
        if (cur.length) {
          out.push({ pts: cur, iso: cur.length === 1, d: pathOf(cur) });
          cur = [];
        }
        return;
      }
      cur.push({ x: xAt(index), y: yOf(value), i: index, v: value });
    });
    if (cur.length) out.push({ pts: cur, iso: cur.length === 1, d: pathOf(cur) });
    return out;
  });

  function indexAt(event: PointerEvent | MouseEvent): number | null {
    const rect = svgEl?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return null;
    const pw = Math.max(24, rect.width - PAD_L - PAD_R);
    const rel = event.clientX - rect.left - PAD_L;
    return Math.round(Math.max(0, Math.min(1, rel / pw)) * (list.length - 1));
  }
  function onMove(event: PointerEvent): void {
    if (!list.length) return;
    const index = indexAt(event);
    if (index == null) return;
    if (index !== active) active = index;
  }
  function onLeave(): void {
    if (active != null) active = null;
  }
  function onClick(event: MouseEvent): void {
    if (!list.length) return;
    const index = indexAt(event);
    if (index == null) return;
    onpick(index);
  }
  function onKey(event: KeyboardEvent): void {
    if (!list.length) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      onpick(active ?? Math.max(0, list.length - 1));
    } else if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      event.preventDefault();
      const base = active ?? Math.max(0, list.length - 1);
      active = Math.min(list.length - 1, Math.max(0, base + (event.key === "ArrowLeft" ? -1 : 1)));
    }
  }
</script>

<section class="tk-card tk-trend" aria-label="命中率走势" data-od-id="tkc-trend">
  <div class="tk-thead">
    <span class="tk-ttitle">命中率走势</span>
    <span class="tk-tnote" id="tk-axisnote">{axisNote}</span>
    <span class="tk-tsub" class:on={active != null} id="tk-tsub">{tsub}</span>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="tk-linechart"
    id="tk-line"
    data-od-id="tkc-line"
    title="悬停读数，点击查看单桶详情"
    bind:clientWidth={chartWidth}
    onpointermove={onMove}
    onpointerleave={onLeave}
    onpointercancel={onLeave}
    onclick={onClick}
    onkeydown={onKey}
    role="img"
    aria-label={`缓存命中率走势：${axisNote}（左右键读数，Enter 查看单桶详情）`}
    tabindex="0"
  >
    <svg bind:this={svgEl} width={W} height={H} viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`缓存命中率走势：${axisNote}`}>
      {#each [0, 0.5, 1] as ratio (ratio)}
        {@const y = PAD_T + PLOT_H - ratio * PLOT_H}
        <line class="tk-line-grid" x1={PAD_L} x2={W - PAD_R} y1={y.toFixed(1)} y2={y.toFixed(1)} />
        <text class="tk-line-axis" x={PAD_L - 5} y={(y + 4).toFixed(1)} text-anchor="end">{formatRate(rg.lo + (rg.hi - rg.lo) * ratio)}</text>
      {/each}
      {#if segments.length === 0}
        <text class="tk-line-axis" x={PAD_L + plotW / 2} y={PAD_T + PLOT_H / 2} text-anchor="middle" font-size="12">无有效桶 · {list.length} 桶</text>
      {:else}
        {#each segments as seg, i (i)}
          {#if seg.iso}
            <circle class="tk-line-dot" cx={seg.pts[0].x.toFixed(2)} cy={seg.pts[0].y.toFixed(2)} r="2.6" />
          {:else}
            <path class="tk-line-path" d={seg.d} />
          {/if}
        {/each}
      {/if}
      {#if active != null && active < list.length}
        {@const ax = xAt(active)}
        {@const av = list[active]}
        <line class="tk-line-x" x1={ax.toFixed(2)} x2={ax.toFixed(2)} y1={PAD_T} y2={PAD_T + PLOT_H} />
        {#if av != null}
          <circle class="tk-line-dot" cx={ax.toFixed(2)} cy={yOf(av).toFixed(2)} r="3.4" />
        {/if}
      {/if}
      {#if labels[0]}<text class="tk-line-axis" x={PAD_L} y={H - 4} text-anchor="start">{labels[0]}</text>{/if}
      {#if labels[labels.length - 1]}<text class="tk-line-axis" x={W - PAD_R} y={H - 4} text-anchor="end">{labels[labels.length - 1]}</text>{/if}
    </svg>
  </div>
</section>
