<script lang="ts">
  import { pickDirectory } from "../settings/api";
  import { route, setParams } from "../router.svelte";
  import { systemHistoryExport, type HistoryExportFormat, type HistoryRange } from "./api";
  import DetailShell from "./DetailShell.svelte";

  /// 历史导出二级页（原型 system/08-history-export.html）：?tab=system&detail=history-export[&range=…&format=…]。
  /// 范围与格式一次选定，导出前弹系统目录选择器；范围/格式同步到 URL 便于返回与深链。
  const RANGES: Array<{ id: HistoryRange; title: string; cell: string; points: number }> = [
    { id: "1h", title: "桶宽 15 秒，共 240 个点", cell: "15s · 240 点", points: 240 },
    { id: "6h", title: "桶宽 90 秒，共 240 个点", cell: "90s · 240 点", points: 240 },
    { id: "24h", title: "桶宽 5 分钟，共 288 个点", cell: "5m · 288 点", points: 288 },
    { id: "7d", title: "桶宽 1 小时，共 168 个点", cell: "1h · 168 点", points: 168 },
  ];
  const FORMATS: Array<{ id: HistoryExportFormat; name: string; desc: string }> = [
    { id: "csv", name: "CSV", desc: "表格格式：时间戳与各指标列，适合 Numbers / Excel 查看。" },
    { id: "json", name: "JSON", desc: "结构化数据：保留缺失值 null 与采样元信息，适合脚本处理。" },
  ];
  const CHIPS = [
    "CPU 利用率", "网络收 / 发", "内存占比", "内存压力", "交换空间", "磁盘读 / 写",
    "GPU 利用率", "GPU 功率", "电池电量", "风扇均值", "压缩内存",
  ];

  function isRange(value: string | undefined): value is HistoryRange {
    return value === "1h" || value === "6h" || value === "24h" || value === "7d";
  }

  const range = $derived.by((): HistoryRange => {
    const value = route.params.range;
    return isRange(value) ? value : "24h";
  });
  const format = $derived<HistoryExportFormat>(route.params.format === "json" ? "json" : "csv");
  const rangeMeta = $derived(RANGES.find((item) => item.id === range) ?? RANGES[2]);

  let exporting = $state(false);
  let result = $state<{ ok: boolean; text: string } | null>(null);

  function chooseRange(id: HistoryRange) {
    result = null;
    setParams({ range: id, format }, { replace: true });
  }

  function chooseFormat(id: HistoryExportFormat) {
    result = null;
    setParams({ range, format: id }, { replace: true });
  }

  async function exportNow() {
    if (exporting) return;
    exporting = true;
    result = null;
    try {
      const dir = await pickDirectory();
      if (!dir) return;
      const path = await systemHistoryExport(range, format, dir);
      result = { ok: true, text: `已导出：${path}` };
    } catch (err) {
      result = { ok: false, text: `导出失败：${err instanceof Error ? err.message : String(err)}` };
    } finally {
      exporting = false;
    }
  }

  const buttonText = $derived(
    exporting
      ? "正在导出…"
      : result
        ? result.ok
          ? `再次导出 ${format.toUpperCase()}`
          : `重新导出 ${format.toUpperCase()}`
        : `选择目录并导出 ${format.toUpperCase()}`,
  );
</script>

<DetailShell title="历史导出" subtitle="系统指标历史" dataView="system/history-export" anchorPrefix="he">
  <p class="sys-note" data-od-id="he-note">入口：<b>系统总览页头 → 导出</b>。范围与格式在一次面板内选定；导出位置在导出前由系统目录选择器决定。</p>

  <section class="sys-card" aria-label="导出时间范围" data-od-id="he-card-range">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot blue"></i>导出范围</span>
      <span class="sys-meta">{range} · {rangeMeta.points} 个点</span>
    </div>
    <div class="sys-range-grid" role="group" aria-label="导出时间范围" data-od-id="he-range-grid">
      {#each RANGES as option (option.id)}
        <button type="button" class="sys-range-opt" data-od-id={`he-range-${option.id}`} aria-pressed={option.id === range} title={option.title} onclick={() => chooseRange(option.id)}>
          <b>{option.id}</b><span>{option.cell}</span>
        </button>
      {/each}
    </div>
  </section>

  <section class="sys-card" aria-label="导出格式" data-od-id="he-card-format">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot violet"></i>导出格式</span>
      <span class="sys-meta">CSV / JSON</span>
    </div>
    <div class="sys-fmt-grid" role="group" aria-label="导出格式" data-od-id="he-fmt-grid">
      {#each FORMATS as option (option.id)}
        <button type="button" class="sys-fmt-opt" data-od-id={`he-fmt-${option.id}`} aria-pressed={option.id === format} onclick={() => chooseFormat(option.id)}>
          <span class="sys-fmt-top"><span class="sys-fmt-name">{option.name}</span><span class="sys-radio" aria-hidden="true"></span></span>
          <span class="sys-fmt-desc">{option.desc}</span>
        </button>
      {/each}
    </div>
  </section>

  <section class="sys-card" aria-label="导出执行" data-od-id="he-card-export">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot green"></i>导出到磁盘</span>
      <span class="sys-meta">每次导出前选择目录</span>
    </div>
    <div class="sys-export-dest" data-od-id="he-export-dest">
      <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M2 4.5a1 1 0 0 1 1-1h3.2l1.3 1.5H13a1 1 0 0 1 1 1V11a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z" /></svg>
      <span>目标位置：<b>导出前在系统对话框中选择目录</b></span>
    </div>
    <div class="sys-export-actions" data-od-id="he-export-actions">
      <button type="button" class="sys-btn primary" data-od-id="he-export-btn" disabled={exporting} onclick={exportNow}>{buttonText}</button>
    </div>
    <div class="sys-msg" class:ok={result?.ok} class:err={result ? !result.ok : false} hidden={!result} data-od-id="he-msg" role="status" aria-live="polite">{result?.text ?? ""}</div>
  </section>

  <section class="sys-card" aria-label="导出覆盖的指标序列" data-od-id="he-card-chips">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot cyan"></i>覆盖的指标序列</span>
      <span class="sys-meta">system_history_export</span>
    </div>
    <div class="sys-chips" data-od-id="he-chips">
      {#each CHIPS as chip (chip)}<span class="sys-chip">{chip}</span>{/each}
    </div>
    <p class="sys-smart-note" data-od-id="he-smart-note">导出范围对应系统历史降采样桶；整桶缺失时保留为空值（null），不补 0。</p>
  </section>
</DetailShell>
