<script lang="ts">
  import type { MetricsSnapshot, SensorCategory } from "../types";
  import { formatTemp } from "../format";
  import DetailShell from "./DetailShell.svelte";
  import HistoryCurve from "./HistoryCurve.svelte";
  import { historySegments } from "./history";
  import { systemSensorHistory, type SensorHistory, type SensorHistorySeries } from "./api";
  import { groupSensors, sensorValueText } from "./shared";

  /// 传感器详情（原型 system/06-sensors.html）：重点传感器历史、温度/风扇历史切换、逐路读数分组与复制。
  let { snap, onBack }: { snap: MetricsSnapshot | null; onBack: () => void } = $props();

  const sensorSnap = $derived(snap?.sensors ?? null);
  const groups = $derived(groupSensors(sensorSnap?.sensors));
  const fans = $derived(sensorSnap?.fans ?? []);
  const totalCount = $derived(sensorSnap?.sensors.length ?? 0);
  const availableCount = $derived(
    (sensorSnap?.sensors ?? []).filter((sensor) => sensor.value !== null && sensor.value !== undefined).length,
  );

  /// 默认展开 CPU 组（原型状态），其余分类折叠；点分类头切换。
  let expanded = $state<Set<SensorCategory>>(new Set(["cpu"]));
  let copiedKey = $state<string | null>(null);
  /// 精简：温度历史与风扇历史量纲不同、不同时展示，切页签看（高度 −1 张曲线卡）。
  let historyKind = $state<"temp" | "fan">("temp");

  /// 白名单传感器 / 风扇的 24h 历史（M16.4 · S7）：传感器快照可用后拉一次；当前值仍走 live snap 逐拍刷新。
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

  const liveText = $derived(
    Object.fromEntries(historySeries.map((item) => [item.key, seriesText(item)])),
  );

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

<DetailShell
  title="传感器"
  subtitle={sensorSnap ? `IOHID · ${totalCount} 路${fans.length ? ` · ${fans.length} 风扇` : ""}` : "—"}
  {onBack}
  dataView="system/sensors"
  anchorPrefix="sen"
>
  <section class="sys-card" aria-label="重点传感器历史" data-od-id="sen-card-rows">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot violet"></i>重点传感器历史</span>
      <span class="sys-meta">{historySeries.length > 0 ? `${historySeries.length} 路 · 10s 采样 · 24h` : "—"}</span>
    </div>
    {#if !sensorSnap}
      <p class="sys-empty">传感器探针不可用（私有 API 缺失或非 macOS）</p>
    {:else if historyLoading && historySeries.length === 0}
      <p class="sys-empty">载入历史…</p>
    {:else if historyFailed && historySeries.length === 0}
      <p class="sys-empty">历史读取失败 —</p>
    {:else if historySeries.length === 0}
      <p class="sys-empty">暂无历史采样 —</p>
    {:else}
      <div class="sys-hrows" data-od-id="sen-hrows">
        {#each historySeries as item, i (item.key)}
          {@const path = sparkPath(item)}
          <div class="sys-hrow" data-od-id={i === 0 ? "sen-hrow-0" : i === 1 ? "sen-hrow-1" : i === 4 ? "sen-hrow-4" : undefined}>
            <span class="sys-hname" title={item.label}>{item.label}</span>
            <strong class="sys-hvalue">{seriesText(item)}</strong>
            <svg class="sys-hspark" viewBox="0 0 64 24" preserveAspectRatio="none" aria-hidden="true">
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
      <span class="sys-history-note">白名单：CPU 温度 ×2、GPU 温度、SSD 温度、风扇 RPM ×4；有读数才记，缺失显示「—」</span>
    {/if}
  </section>

  {#if tempSeries.length > 0 || fanSeries.length > 0}
    <div class="sys-histbar" data-od-id="sen-histbar">
      <span class="sys-histbar-label">历史</span>
      <div class="sys-seg" role="group" aria-label="传感器历史类型">
        <button type="button" aria-pressed={historyKind === "temp"} onclick={() => (historyKind = "temp")}>温度</button>
        <button type="button" aria-pressed={historyKind === "fan"} onclick={() => (historyKind = "fan")}>风扇</button>
      </div>
    </div>
    {#if tempSeries.length > 0}
      <HistoryCurve title="温度历史" accent="amber" unit="celsius" series={tempSeries} mode="sensors" {liveText} anchor="sen-card-temp" plotAnchor="sen-temp-plot" hidden={historyKind !== "temp"} />
    {/if}
    {#if fanSeries.length > 0}
      <HistoryCurve title="风扇历史" accent="cyan" unit="rpm" series={fanSeries} mode="sensors" {liveText} anchor="sen-card-fan" hidden={historyKind !== "fan"} />
    {/if}
  {/if}

  <section class="sys-card" aria-label="逐路读数" data-od-id="sen-card-groups">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot blue"></i>逐路读数</span>
      <span class="sys-meta">{availableCount} / {totalCount} 有读数</span>
    </div>
    {#if groups.length === 0}
      <p class="sys-empty">传感器探针不可用（私有 API 缺失或非 macOS）</p>
    {:else}
      <div class="sys-groups" data-od-id="sen-groups">
        {#each groups as group (group.category)}
          {@const open = expanded.has(group.category)}
          {@const rowsId = `sys-srows-${group.category}`}
          <button
            type="button"
            class="sys-group-head"
            aria-expanded={open}
            aria-controls={rowsId}
            data-testid="sensor-group"
            data-od-id={["cpu", "battery", "storage", "other"].includes(group.category) ? `sen-group-${group.category}` : undefined}
            onclick={() => toggle(group.category)}
          >
            <span class="sys-chev"><svg viewBox="0 0 10 10" aria-hidden="true"><path d="m3.4 2 3.4 3-3.4 3" /></svg></span>
            <span class="sys-group-label">{group.label}</span>
            <span class="sys-group-meta">{group.available} / {group.sensors.length} 路有读数</span>
          </button>
          <div class="sys-srows" id={rowsId} hidden={!open}>
            {#each group.sensors as sensor (sensor.key)}
              <button
                type="button"
                class="sys-srow"
                class:copied={copiedKey === sensor.key}
                data-od-id={sensor.key === "PMU tdie0" ? "sen-row-0" : sensor.key === "gas gauge battery" ? "sen-row-battery" : sensor.key === "NAND CH0 temp" ? "sen-row-storage" : sensor.key === "PMU ibuck8" ? "sen-row-other" : undefined}
                title={`${sensor.name} · 来源 ${group.label} · ${sensor.kind}`}
                onclick={() => copyRow(sensor.name, sensorValueText(sensor), sensor.key)}
              >
                <span class="sys-sname">{sensor.name}</span>
                <span class="sys-ssrc">{group.label}</span>
                <span class="sys-sval" class:missing={sensor.value === null || sensor.value === undefined}>{sensorValueText(sensor)}</span>
                <span class="sys-scopy">{copiedKey === sensor.key ? "已复制" : "复制"}</span>
              </button>
            {/each}
          </div>
        {/each}
      </div>
    {/if}
  </section>
</DetailShell>
