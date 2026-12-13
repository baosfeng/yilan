<script lang="ts">
  /// 四族卡的小走势：0 值原样画（契约里 sparkline 是 u64，不区分「无数据」）。
  let {
    values = [],
    width = 72,
    height = 22,
    tone = "var(--blue)",
  }: { values?: number[]; width?: number; height?: number; tone?: string } = $props();

  const path = $derived.by(() => {
    if (values.length < 2) return "";
    let hi = 0;
    for (const value of values) hi = Math.max(hi, value);
    if (hi <= 0) hi = 1;
    return values
      .map((value, index) => {
        const x = (index / (values.length - 1)) * (width - 2) + 1;
        const y = height - 2 - Math.min(1, Math.max(0, value / hi)) * (height - 4);
        return `${index === 0 ? "M" : "L"}${x.toFixed(2)},${y.toFixed(2)}`;
      })
      .join(" ");
  });
</script>

<svg width={width} height={height} viewBox={`0 0 ${width} ${height}`} class="spark" aria-hidden="true">
  {#if path}<path d={path} fill="none" stroke={tone} stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />{/if}
</svg>

<style>
  .spark {
    display: block;
    overflow: visible;
  }
</style>
