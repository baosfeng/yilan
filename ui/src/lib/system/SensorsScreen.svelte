<script lang="ts">
  import Card from "../Card.svelte";
  import type { MetricsSnapshot, SensorCategory } from "../types";
  import { formatTemp } from "../format";
  import DetailShell from "./DetailShell.svelte";
  import HistoryCurve from "./HistoryCurve.svelte";
  import { historySegments } from "./history";
  import { systemSensorHistory, type SensorHistory, type SensorHistorySeries } from "./api";
  import { fanSummary, groupSensors, sensorValueText } from "./shared";

  let { snap, onBack }: { snap: MetricsSnapshot | null; onBack: () => void } = $props();

  const sensorSnap = $derived(snap?.sensors ?? null);
  const groups = $derived(groupSensors(sensorSnap?.sensors));
  const fans = $derived(sensorSnap?.fans ?? []);
  const totalCount = $derived(sensorSnap?.sensors.length ?? 0);
  const availableCount = $derived(
    (sensorSnap?.sensors ?? []).filter((sensor) => sensor.value !== null && sensor.value !== undefined).length,
  );

  /// 默认全部折叠（64 路温度 + 100 路电源轨一次铺开没法看），点分类展开。
  let expanded = $state<Set<SensorCategory>>(new Set());
  let copiedKey = $state<string | null>(null);

  /// 白名单传感器 / 风扇的 24h 历史（M16.4 · S7）：进入页面且传感器快照可用后拉一次；
  /// 当前值仍走 live snap 逐拍刷新。
  let sensorHistory = $state<SensorHistory | null>(null);
  let historyLoading = $state(true);
  let historyFailed = $state(false);
  let historyRequested = false;

  $effect(() => {
    if (historyRequested || !sensorSnap) return;
    historyRequested = true;
    systemSensorHistory("24h")
      .then((history) => {
        sensorHistory = history;
        historyLoading = false;
      })
      .catch(() => {
        historyLoading = false;
        historyFailed = true;
      });
  });

  const SERIES_COLORS = ["var(--accent)", "var(--teal-fill)", "var(--purple-fill)", "var(--success-fill)", "var(--warning-fill)", "var(--danger-fill)"];
  const historySeries = $derived(sensorHistory?.series ?? []);
  const tempSeries = $derived(
    historySeries
      .filter((item) => item.kind === "temperature")
      .map((item, index) => ({ key: item.key, label: item.label, color: SERIES_COLORS[index % SERIES_COLORS.length] })),
  );
  const fanSeries = $derived(
    historySeries
      .filter((item) => item.kind === "rpm")
      .map((item, index) => ({ key: item.key, label: item.label, color: SERIES_COLORS[(index + 1) % SERIES_COLORS.length] })),
  );

  /// 当前值优先取 live snap（按 sensor_key / fan_index 对回）；快照里没有时才退回最近历史点；都缺 → null（「—」）。
  function currentValue(item: SensorHistorySeries): number | null {
    if (item.fan_index !== null && item.fan_index !== undefined) {
      const fan = fans.find((candidate) => candidate.index === item.fan_index);
      if (fan) return typeof fan.rpm === "number" && Number.isFinite(fan.rpm) ? fan.rpm : null;
    } else if (item.sensor_key) {
      const sensor = (sensorSnap?.sensors ?? []).find((candidate) => candidate.key === item.sensor_key);
      if (sensor) return typeof sensor.value === "number" && Number.isFinite(sensor.value) ? sensor.value : null;
    }
    for (let i = item.points.length - 1; i >= 0; i--) {
      if (Number.isFinite(item.points[i].value)) return item.points[i].value;
    }
    return null;
  }

  function seriesText(item: SensorHistorySeries): string {
    const value = currentValue(item);
    if (value === null) return "—";
    return item.kind === "temperature" ? formatTemp(value) : `${Math.round(value)} RPM`;
  }

  /// 每路历史 sparkline（与 HistoryCurve 同一套断线 / 归一化逻辑；单点只画 M 不显示是预期）。
  function sparkPath(item: SensorHistorySeries): string {
    let yMax = 0;
    for (const point of item.points) yMax = Math.max(yMax, point.value);
    if (yMax <= 0) yMax = 1;
    return historySegments(item.points, "value", yMax, 64, 24, 2, 2).join(" ");
  }

  function toggle(category: SensorCategory) {
    const next = new Set(expanded);
    if (next.has(category)) next.delete(category);
    else next.add(category);
    expanded = next;
  }

  async function copyRow(name: string, value: string, key: string) {
    try {
      await navigator.clipboard.writeText(`${name}\t${value}`);
      copiedKey = key;
      setTimeout(() => (copiedKey = copiedKey === key ? null : copiedKey), 1200);
    } catch {
      copiedKey = null;
    }
  }
</script>

<DetailShell title="传感器" subtitle={sensorSnap ? `IOHID · ${totalCount} 路` : "—"} {onBack}>
  <Card title="风扇" accent="cyan">
    {#snippet right()}
      <span class="muted">{fans.length > 0 ? `${fans.length} 个` : "—"}</span>
    {/snippet}
    {#if fans.length === 0}
      <div class="fan-empty">
        <strong class="fan-value muted-strong">—</strong>
        <span class="muted">本机未暴露风扇转速（无风扇机型，或 SMC 没有可读的 FNum / F0Ac 键）</span>
      </div>
    {:else}
      <div class="fans">
        {#each fans as fan (fan.index)}
          <div class="fan">
            <span class="muted">风扇 {fan.index + 1}</span>
            <strong class="fan-value">{fan.rpm !== null ? `${Math.round(fan.rpm)} RPM` : "—"}</strong>
            <span class="fan-range">
              {fan.min_rpm !== null ? Math.round(fan.min_rpm) : "—"} – {fan.max_rpm !== null ? Math.round(fan.max_rpm) : "—"} RPM
            </span>
          </div>
        {/each}
      </div>
    {/if}
    <span class="muted">{fanSummary(fans)}</span>
  </Card>

  <Card title="重点传感器历史" accent="violet">
    {#snippet right()}
      <span class="muted">{historySeries.length > 0 ? `${historySeries.length} 路 · 10s 采样 · 24h` : "—"}</span>
    {/snippet}
    {#if historyLoading && historySeries.length === 0}
      <p class="empty">载入历史…</p>
    {:else if historyFailed && historySeries.length === 0}
      <p class="empty">历史读取失败 —</p>
    {:else if historySeries.length === 0}
      <p class="empty">暂无历史采样 —</p>
    {:else}
      <div class="hrows">
        {#each historySeries as item (item.key)}
          {@const path = sparkPath(item)}
          <div class="hrow">
            <span class="hname" title={item.label}>{item.label}</span>
            <strong class="hvalue">{seriesText(item)}</strong>
            <svg class="spark" viewBox="0 0 64 24" preserveAspectRatio="none" aria-hidden="true">
              {#if path}
                <path
                  d={path}
                  fill="none"
                  stroke={item.kind === "temperature" ? "var(--warning-fill)" : "var(--teal-fill)"}
                  stroke-width="1.4"
                  stroke-linejoin="round"
                  stroke-linecap="round"
                  vector-effect="non-scaling-stroke"
                />
              {/if}
            </svg>
          </div>
        {/each}
      </div>
      <p class="muted history-note">白名单：CPU 温度 ×2、GPU 温度、SSD 温度、风扇 RPM ×4；有读数才记，缺失显示「—」</p>
    {/if}
  </Card>

  {#if tempSeries.length > 0}
    <HistoryCurve title="温度历史" accent="amber" unit="celsius" series={tempSeries} mode="sensors" />
  {/if}
  {#if fanSeries.length > 0}
    <HistoryCurve title="风扇历史" accent="cyan" unit="rpm" series={fanSeries} mode="sensors" />
  {/if}

  <Card title="逐路读数" accent="blue">
    {#snippet right()}
      <span class="muted">{availableCount} / {totalCount} 有读数</span>
    {/snippet}
    {#if groups.length === 0}
      <p class="empty">传感器探针不可用（私有 API 缺失或非 macOS）</p>
    {:else}
      <div class="groups">
        {#each groups as group (group.category)}
          {@const open = expanded.has(group.category)}
          <button
            type="button"
            class="group-head"
            aria-expanded={open}
            onclick={() => toggle(group.category)}
            data-testid="sensor-group"
          >
            <span class="chev" class:open>{open ? "▾" : "▸"}</span>
            <span class="group-label">{group.label}</span>
            <span class="group-meta">{group.available} / {group.sensors.length} 路有读数</span>
          </button>
          {#if open}
            <div class="rows">
              {#each group.sensors as sensor (sensor.key)}
                <button
                  type="button"
                  class="row"
                  title={`${sensor.name} · 来源 ${group.label} · ${sensor.kind}`}
                  onclick={() => copyRow(sensor.name, sensorValueText(sensor), sensor.key)}
                >
                  <span class="name">{sensor.name}</span>
                  <span class="src">{group.label}</span>
                  <span class="value" class:missing={sensor.value === null}>{sensorValueText(sensor)}</span>
                  <span class="copy">{copiedKey === sensor.key ? "已复制" : "复制"}</span>
                </button>
              {/each}
            </div>
          {/if}
        {/each}
      </div>
    {/if}
  </Card>
</DetailShell>

<style>
  .muted { color: var(--ink-3); font-size: 11px; line-height: 1.4; }
  .muted-strong { color: var(--ink-3); }

  .fans {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 6px;
    margin-bottom: 3px;
  }

  .fan {
    background: var(--fill);
    border-radius: var(--r-control);
    padding: 4px 8px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .fan-value {
    font-family: var(--font-num);
    font-size: 16px;
    font-weight: 680;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    line-height: 1.2;
  }

  .fan-range { font-size: 11px; color: var(--ink-3); font-variant-numeric: tabular-nums; }

  .fan-empty {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin-bottom: 2px;
  }

  .fan-empty .muted { flex: 1 1 auto; line-height: 1.4; }

  .groups { display: flex; flex-direction: column; gap: 2px; }

  .group-head {
    appearance: none;
    border: 0;
    background: var(--fill);
    border-radius: var(--r-control);
    padding: 3px 8px;
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    font: inherit;
    font-size: 11.5px;
    color: var(--ink);
    cursor: pointer;
    text-align: left;
    transition: background var(--dur-fast) var(--ease);
  }

  .group-head:hover { background: var(--fill-2); }

  .chev { color: var(--ink-3); font-size: 11px; width: 10px; }
  .group-label { font-weight: 600; }
  .group-meta { margin-left: auto; color: var(--ink-3); font-size: 11px; font-variant-numeric: tabular-nums; }

  .rows { display: flex; flex-direction: column; gap: 1px; padding: 1px 0 4px; }

  .row {
    appearance: none;
    border: 0;
    background: transparent;
    border-radius: 6px;
    padding: 2px 8px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 58px auto 42px;
    align-items: center;
    gap: 5px;
    font: inherit;
    font-size: 11.5px;
    line-height: 1.4;
    color: var(--ink-2);
    cursor: pointer;
    text-align: left;
  }

  .row:hover { background: var(--fill); }

  .name {
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .src { color: var(--ink-3); font-size: 11px; }

  .value {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    text-align: right;
  }

  .value.missing { color: var(--ink-3); font-weight: 500; }

  .copy { color: var(--ink-3); font-size: 11px; text-align: right; }

  .empty { margin: 6px 0; font-size: 12px; color: var(--ink-3); }

  .hrows { display: flex; flex-direction: column; gap: 1px; margin-bottom: 3px; }

  .hrow {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto 64px;
    align-items: center;
    gap: 6px;
    padding: 1px 2px;
  }

  .hrow + .hrow { border-top: 1px solid var(--hairline); }

  .hname {
    color: var(--ink);
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hvalue {
    font-size: 11.5px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    text-align: right;
    white-space: nowrap;
  }

  .spark { width: 64px; height: 20px; display: block; }

  .history-note { display: block; line-height: 1.4; margin-top: 2px; }
</style>
