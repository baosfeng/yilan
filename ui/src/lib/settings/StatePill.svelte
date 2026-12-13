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
    height: 20px;
    padding: 0 8px;
    border-radius: 6px;
    background: var(--set-band);
    border: 1px solid var(--set-card-border);
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
    color: var(--ink-2);
    white-space: nowrap;
  }

  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--ink-3); }
  .ok .dot { background: var(--green); }
  .warn .dot { background: var(--amber); }
</style>
