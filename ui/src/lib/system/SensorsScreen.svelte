<script lang="ts">
  import Card from "../Card.svelte";
  import type { MetricsSnapshot, SensorCategory } from "../types";
  import DetailShell from "./DetailShell.svelte";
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
  .muted { color: var(--ink-3); font-size: 10px; }
  .muted-strong { color: var(--ink-3); }

  .fans {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 8px;
    margin-bottom: 4px;
  }

  .fan {
    background: rgba(15, 23, 42, 0.03);
    border-radius: 9px;
    padding: 6px 10px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .fan-value {
    font-size: 18px;
    font-weight: 650;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    line-height: 1.2;
  }

  .fan-range { font-size: 10px; color: var(--ink-3); font-variant-numeric: tabular-nums; }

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
    background: rgba(15, 23, 42, 0.035);
    border-radius: 8px;
    padding: 5px 9px;
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    font: inherit;
    font-size: 12px;
    color: var(--ink);
    cursor: pointer;
    text-align: left;
  }

  .group-head:hover { background: rgba(15, 23, 42, 0.06); }

  .chev { color: var(--ink-3); font-size: 10px; width: 9px; }
  .group-label { font-weight: 600; }
  .group-meta { margin-left: auto; color: var(--ink-3); font-size: 10px; font-variant-numeric: tabular-nums; }

  .rows { display: flex; flex-direction: column; gap: 1px; padding: 2px 0 6px; }

  .row {
    appearance: none;
    border: 0;
    background: transparent;
    border-radius: 6px;
    padding: 3px 9px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 58px auto 42px;
    align-items: center;
    gap: 6px;
    font: inherit;
    font-size: 11px;
    color: var(--ink-2);
    cursor: pointer;
    text-align: left;
  }

  .row:hover { background: rgba(15, 23, 42, 0.04); }

  .name {
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .src { color: var(--ink-3); font-size: 10px; }

  .value {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    text-align: right;
  }

  .value.missing { color: var(--ink-3); font-weight: 500; }

  .copy { color: var(--ink-3); font-size: 10px; text-align: right; }

  .empty { margin: 6px 0; font-size: 12px; color: var(--ink-3); }
</style>