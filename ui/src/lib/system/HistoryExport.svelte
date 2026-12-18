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
    gap: 6px;
    min-width: 0;
  }
  .export.start { justify-content: flex-start; }
  .actions { display: inline-flex; gap: 4px; }
  button {
    border: 1px solid var(--line);
    background: var(--card);
    color: var(--ink-2);
    font-size: 10px;
    line-height: 1.5;
    padding: 1px 7px;
    border-radius: 6px;
    white-space: nowrap;
  }
  button:hover:not(:disabled) { color: var(--ink); }
  button:disabled { opacity: 0.55; }
  .ranges {
    display: inline-flex;
    gap: 1px;
    padding: 1px;
    border-radius: 7px;
    background: rgba(15, 23, 42, 0.05);
  }
  .ranges button {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    padding: 1px 6px;
    box-shadow: none;
  }
  .ranges button.on {
    background: var(--card);
    color: var(--ink);
    font-weight: 650;
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.1);
  }
  .msg {
    font-size: 10px;
    color: var(--ink-3);
    max-width: 100%;
    overflow-wrap: anywhere;
  }
  .msg.err { color: var(--red); }
</style>
