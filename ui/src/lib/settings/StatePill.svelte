<script lang="ts">
  /// 页头状态胶囊：一个主语 + 一个状态，状态点只有 ok / warn / ghost 三态（契约 §1）。
  let {
    text,
    tone = "ghost",
  }: { text: string; tone?: "ok" | "warn" | "ghost" } = $props();
</script>

<span class="pill" class:ok={tone === "ok"} class:warn={tone === "warn"}>
  <span class="dot"></span>
  {text}
</span>

<style>
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    padding: 0 9px;
    border-radius: var(--r-pill);
    background: var(--fill);
    border: 1px solid var(--hairline);
    font-size: 11.5px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    color: var(--ink-2);
    white-space: nowrap;
  }

  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--ink-3); }
  .pill.ok {
    background: var(--success-tint);
    border-color: color-mix(in srgb, var(--success) 22%, transparent);
    color: var(--success);
  }
  .pill.ok .dot { background: var(--success-fill); }
  .pill.warn {
    background: var(--warning-tint);
    border-color: color-mix(in srgb, var(--warning) 24%, transparent);
    color: var(--warning);
  }
  .pill.warn .dot { background: var(--warning-fill); }
</style>
