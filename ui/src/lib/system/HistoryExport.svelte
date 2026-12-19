<script lang="ts">
  import { pickDirectory } from "../settings/api";
  import {
    HISTORY_RANGES,
    systemHistoryExport,
    type HistoryExportFormat,
    type HistoryRange,
  } from "./api";

  /// range 传入时锁定为曲线当前范围；不传时显示范围选择（默认 24h）。
  let { range = undefined, align = "end" }: { range?: HistoryRange; align?: "start" | "end" } = $props();

  let chosen = $state<HistoryRange>("24h");
  let exporting = $state(false);
  let message = $state("");
  let failed = $state(false);
  const active = $derived(range ?? chosen);

  async function exportFile(format: HistoryExportFormat) {
    if (exporting) return;
    const target = active;
    exporting = true;
    message = "";
    failed = false;
    try {
      const dir = await pickDirectory();
      if (!dir) return;
      const path = await systemHistoryExport(target, format, dir);
      message = `已导出：${path}`;
    } catch (err) {
      failed = true;
      message = `导出失败：${err instanceof Error ? err.message : String(err)}`;
    } finally {
      exporting = false;
    }
  }
</script>

<div class="export" class:start={align === "start"}>
  {#if !range}
    <div class="ranges" role="group" aria-label="导出时间范围">
      {#each HISTORY_RANGES as option (option)}
        <button type="button" class:on={option === chosen} aria-pressed={option === chosen} onclick={() => (chosen = option)}>{option}</button>
      {/each}
    </div>
  {/if}
  <div class="actions">
    <button type="button" disabled={exporting} onclick={() => exportFile("csv")}>导出 CSV</button>
    <button type="button" disabled={exporting} onclick={() => exportFile("json")}>导出 JSON</button>
  </div>
  {#if message}<span class="msg" class:err={failed} title={message}>{message}</span>{/if}
</div>

<style>
  .export {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    min-width: 0;
  }
  .export.start { justify-content: flex-start; }
  .actions { display: inline-flex; gap: 4px; }
  button {
    appearance: none;
    border: 1px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 11px;
    line-height: 1;
    height: 22px;
    padding: 0 7px;
    border-radius: 6px;
    white-space: nowrap;
    cursor: default;
    transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
  }
  button:hover:not(:disabled) {
    color: var(--ink);
    background: color-mix(in srgb, var(--ink) 5%, var(--control));
  }
  button:disabled { opacity: 0.55; }
  .ranges {
    display: inline-flex;
    align-items: center;
    gap: 1px;
    height: 24px;
    padding: 1px;
    border-radius: var(--r-control);
    background: var(--fill);
  }
  .ranges button {
    border: 0;
    background: transparent;
    color: var(--ink-2);
    height: 22px;
    padding: 0 6px;
    box-shadow: none;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }
  .ranges button:hover:not(:disabled) { background: transparent; }
  .ranges button.on {
    background: var(--control);
    color: var(--ink);
    font-weight: 600;
    box-shadow:
      var(--control-highlight),
      0 0.5px 1.5px color-mix(in srgb, var(--ink) 16%, transparent);
  }
  .msg {
    font-size: 11px;
    color: var(--ink-3);
    max-width: 100%;
    overflow-wrap: anywhere;
  }
  .msg.err { color: var(--danger); }
</style>
