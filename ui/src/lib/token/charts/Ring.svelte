<script lang="ts">
  /// 命中率环：value 为 0..1；null 表示分母为 0（只画底环，不画进度，UI 另显示「—」）。
  let {
    value = null,
    size = 30,
    stroke = 3.2,
    tone = "var(--violet)",
  }: { value?: number | null; size?: number; stroke?: number; tone?: string } = $props();

  const radius = $derived((size - stroke) / 2);
  const circumference = $derived(2 * Math.PI * radius);
  const ratio = $derived(value == null ? 0 : Math.max(0, Math.min(1, value)));
  const dash = $derived(circumference * ratio);
</script>

<svg
  class="ring"
  width={size}
  height={size}
  viewBox={`0 0 ${size} ${size}`}
  role="img"
  aria-label={value == null ? "缓存命中率无数据" : `缓存命中率 ${(ratio * 100).toFixed(1)}%`}
>
  <circle cx={size / 2} cy={size / 2} r={radius} fill="none" stroke="var(--line)" stroke-width={stroke} />
  {#if value != null && ratio > 0}
    <circle
      cx={size / 2}
      cy={size / 2}
      r={radius}
      fill="none"
      stroke={tone}
      stroke-width={stroke}
      stroke-linecap="round"
      stroke-dasharray={`${dash} ${circumference - dash}`}
      transform={`rotate(-90 ${size / 2} ${size / 2})`}
      class="progress"
    />
  {/if}
</svg>

<style>
  .ring {
    display: block;
    flex: 0 0 auto;
  }

  .progress {
    transition: stroke-dasharray 160ms ease;
  }
</style>
