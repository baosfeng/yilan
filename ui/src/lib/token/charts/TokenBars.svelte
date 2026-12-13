<script lang="ts">
  /// 主图 / 按小时三段：手绘 SVG 柱图。
  /// 空缺口径：usage 为 null 的桶不画柱（留空列 + 虚线条），不落 0。
  import type { TokenBucket } from "../types";
  import { usageTotal } from "../types";
  import { formatCount, formatTokensShort } from "../format";
  import { FAMILY } from "./palette";

  let {
    buckets,
    mode = "stacked",
    metric = "tokens",
    height = 96,
    onbar,
  }: {
    buckets: TokenBucket[];
    mode?: "stacked" | "compare";
    metric?: "tokens" | "requests";
    height?: number;
    onbar?: (index: number) => void;
  } = $props();

  const AXIS = 13;
  const TOP = 3;
  const TICK_W = 34;

  let width = $state(0);

  const plotW = $derived(Math.max(40, width - TICK_W - 6));
  const groupW = $derived(buckets.length > 0 ? plotW / buckets.length : plotW);
  const barW = $derived(mode === "compare" ? Math.min(8, groupW * 0.3) : Math.min(17, groupW * 0.6));

  function present(bucket: TokenBucket | undefined, previous = false): boolean {
    if (!bucket) return false;
    return previous ? bucket.previous != null : bucket.usage != null;
  }

  function valueOf(bucket: TokenBucket | undefined, previous = false): number {
    if (!bucket) return 0;
    const usage = previous ? bucket.previous : bucket.usage;
    if (!usage) return 0;
    return metric === "requests" ? bucket.requests : usageTotal(usage);
  }

  const rawMax = $derived.by(() => {
    let max = 0;
    for (const bucket of buckets) {
      max = Math.max(max, valueOf(bucket));
      if (mode === "compare") max = Math.max(max, valueOf(bucket, true));
    }
    return max;
  });

  const maxValue = $derived(rawMax > 0 ? rawMax : 1);
  const hasData = $derived(rawMax > 0);

  function yOf(value: number): number {
    return TOP + height - (value / maxValue) * height;
  }

  const gridLines = $derived([0.25, 0.5, 0.75, 1].map((ratio) => ({ ratio, y: TOP + height - ratio * height })));
  const tickLabels = $derived.by(() => {
    const format = metric === "requests" ? formatCount : formatTokensShort;
    if (!hasData) {
      return [
        { y: TOP + height + 3, text: "0" },
        { y: TOP + height / 2 + 3, text: "—" },
        { y: TOP + 3, text: "—" },
      ];
    }
    return [
      { y: TOP + height + 3, text: "0" },
      { y: TOP + height / 2 + 3, text: format(maxValue / 2) },
      { y: TOP + 3, text: format(maxValue) },
    ];
  });

  const labelStep = $derived(buckets.length > 20 ? 4 : buckets.length > 10 ? 2 : 1);

  function segments(bucket: TokenBucket) {
    if (!bucket.usage) return [];
    let cursor = TOP + height;
    return FAMILY.map((family) => {
      const value = bucket.usage ? bucket.usage[family.key] : 0;
      const h = (value / maxValue) * height;
      cursor -= h;
      return { key: family.key, color: family.color, y: cursor, h };
    }).filter((part) => part.h > 0.2);
  }
</script>

<div class="chart" bind:clientWidth={width} data-testid="token-bars">
  {#if width > 0}
    <svg width={width} height={TOP + height + AXIS} viewBox={`0 0 ${width} ${TOP + height + AXIS}`} role="img" aria-label="Token 柱状图">
      <g class="grid">
        {#each gridLines as line (line.ratio)}
          <line x1={TICK_W} x2={width - 4} y1={line.y} y2={line.y} stroke="var(--line)" stroke-width="1" stroke-dasharray="2 3" />
        {/each}
      </g>
      <g class="ticks">
        {#each tickLabels as tick (tick.y)}
          <text x={TICK_W - 5} y={tick.y} text-anchor="end" font-size="8.5" fill="var(--ink-3)">{tick.text}</text>
        {/each}
      </g>
      {#each buckets as bucket, index (index)}
        {@const cx = TICK_W + groupW * (index + 0.5)}
        {@const empty = !present(bucket)}
        <g class="col" class:empty>
          {#if onbar}
            <rect
              class="hit"
              x={TICK_W + groupW * index}
              y={TOP}
              width={groupW}
              height={height + AXIS}
              fill="transparent"
              role="button"
              tabindex="-1"
              aria-label={`${bucket.label} 明细`}
              onclick={() => onbar?.(index)}
              onkeydown={(event) => {
                if (event.key === "Enter" || event.key === " ") onbar?.(index);
              }}
            />
          {/if}
          {#if empty}
            <rect
              x={cx - barW / 2}
              y={TOP + height - 3}
              width={barW}
              height="3"
              fill="none"
              stroke="var(--ink-3)"
              stroke-width="1"
              stroke-dasharray="2 2"
              opacity="0.55"
            />
          {:else if mode === "compare"}
            {#if present(bucket, true)}
              <rect
                class="prev"
                x={cx - barW - 1.5}
                y={yOf(valueOf(bucket, true))}
                width={barW}
                height={TOP + height - yOf(valueOf(bucket, true))}
                rx="2"
                fill="var(--ink-3)"
                opacity="0.38"
              />
            {/if}
            <rect
              class="cur"
              x={cx + 1.5}
              y={yOf(valueOf(bucket))}
              width={barW}
              height={TOP + height - yOf(valueOf(bucket))}
              rx="2"
              fill="var(--blue)"
            />
          {:else if metric === "requests"}
            <rect
              x={cx - barW / 2}
              y={yOf(valueOf(bucket))}
              width={barW}
              height={TOP + height - yOf(valueOf(bucket))}
              rx="2"
              fill="var(--amber)"
            />
          {:else}
            {#each segments(bucket) as part (part.key)}
              <rect x={cx - barW / 2} y={part.y} width={barW} height={Math.max(0.6, part.h)} fill={part.color} />
            {/each}
          {/if}
          {#if index % labelStep === 0}
            <text
              x={cx}
              y={TOP + height + 10}
              text-anchor="middle"
              font-size="8"
              fill="var(--ink-3)"
            >{bucket.label}</text>
          {/if}
        </g>
      {/each}
      {#if !hasData}
        <text
          x={TICK_W + plotW / 2}
          y={TOP + height / 2 + 3}
          text-anchor="middle"
          font-size="9.5"
          fill="var(--ink-3)"
        >无数据 · {buckets.length} 桶均为空列</text>
      {/if}
      <line
        x1={TICK_W}
        x2={width - 4}
        y1={TOP + height}
        y2={TOP + height}
        stroke="var(--line)"
        stroke-width="1"
      />
    </svg>
  {/if}
</div>

<style>
  .chart {
    width: 100%;
    height: 100%;
  }

  .hit {
    cursor: pointer;
  }

  .hit:hover {
    fill: color-mix(in srgb, var(--blue) 7%, transparent);
  }

  .col.empty text {
    fill: var(--ink-3);
  }
</style>
