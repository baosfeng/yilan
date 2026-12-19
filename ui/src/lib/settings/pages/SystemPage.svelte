<script lang="ts">
  /// 系统设置页（M14.1）：采样周期（真正驱动 state.rs 采样循环）与面板显示项（过滤系统页卡片）。
  import Card from "../Card.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import Segmented from "../controls/Segmented.svelte";
  import Switch from "../controls/Switch.svelte";
  import type { DeepPartial, Settings } from "../types";

  let { settings, patch }: { settings: Settings; patch: (value: DeepPartial<Settings>) => void } = $props();

  const BASE_INTERVALS = [500, 1_000, 2_000, 5_000];
  /// 契约夹紧范围 500–5000ms；旧配置里的非标准值也列出，避免控件显示无选中。
  const intervals = $derived.by(() => {
    const current = settings.systemMonitor.sampleInterval;
    const values = BASE_INTERVALS.includes(current)
      ? [...BASE_INTERVALS]
      : [...BASE_INTERVALS, current].sort((a, b) => a - b);
    return values.map((ms) => ({ id: String(ms), label: `${ms / 1000}s` }));
  });

  const PANEL_ITEMS = [
    { id: "cpu", label: "CPU", hint: "CPU 卡与顶部 CPU 读数", anchor: "panelCpu" },
    { id: "gpu", label: "GPU", hint: "GPU 卡与顶部 GPU 读数", anchor: "panelGpu" },
    { id: "memory", label: "内存", hint: "内存四段卡与顶部内存读数", anchor: "panelMemory" },
    { id: "disk", label: "磁盘", hint: "磁盘读写与容量卡", anchor: "panelDisk" },
    { id: "thermal", label: "SoC 温度", hint: "传感器卡与状态带温度读数", anchor: "panelThermal" },
  ] as const;

  function setInterval(id: string) {
    patch({ systemMonitor: { sampleInterval: Number(id) } });
  }

  const NET_INTERVALS = [3, 5, 10, 30, 60];

  /// 间隔键允许 3–60 任意整数（读时 clamp）；旧配置里的非标准值也列出，避免控件无选中。
  const netIntervals = $derived.by(() => {
    const current = settings.systemMonitor.processNet.intervalSecs;
    const values = NET_INTERVALS.includes(current) ? [...NET_INTERVALS] : [...NET_INTERVALS, current].sort((a, b) => a - b);
    return values.map((secs) => ({ id: String(secs), label: `${secs}s` }));
  });

  function setNetInterval(id: string) {
    patch({ systemMonitor: { processNet: { intervalSecs: Number(id) } } });
  }

  const RETENTION_OPTIONS = [
    { id: "7", label: "7 天" },
    { id: "14", label: "14 天" },
    { id: "30", label: "30 天" },
  ];

  /// 保留期键允许 7–30 任意整数（读时 clamp）；旧配置里的非标准值也列出，避免控件无选中。
  const retentionOptions = $derived.by(() => {
    const current = settings.systemMonitor.historyRetentionDays;
    if (RETENTION_OPTIONS.some((option) => option.id === String(current))) return RETENTION_OPTIONS;
    return [...RETENTION_OPTIONS, { id: String(current), label: `${current} 天` }].sort(
      (a, b) => Number(a.id) - Number(b.id),
    );
  });

  function setRetention(id: string) {
    patch({ systemMonitor: { historyRetentionDays: Number(id) } });
  }

  function setPanel(id: (typeof PANEL_ITEMS)[number]["id"], value: boolean) {
    patch({ systemMonitor: { panel: { [id]: value } } } as DeepPartial<Settings>);
  }
</script>

<PageHeader title="系统" subtitle="采样周期与面板显示项" />

<div class="set-stack">
  <Card title="采样" meta={`${settings.systemMonitor.sampleInterval} ms`}>
    <Row title="采样周期" hint="500–5000ms；改后下一次采样即按新间隔，面板与菜单栏一起生效" anchor="sampleInterval">
      <Segmented
        label="采样周期"
        options={intervals}
        value={String(settings.systemMonitor.sampleInterval)}
        onchange={setInterval}
      />
    </Row>
    <Row title="历史保留期" hint="7 / 14 / 30 天；默认 7 天，读取时 clamp 到 7–30 天" anchor="historyRetentionDays">
      <Segmented
        label="历史保留期"
        options={retentionOptions}
        value={String(settings.systemMonitor.historyRetentionDays)}
        onchange={setRetention}
      />
    </Row>
    <Row
      title="传感器历史"
      hint="每 10 秒记录白名单温度 / 风扇（CPU×2、GPU、SSD、风扇×4），保留 24h；关闭后停止采样"
      anchor="sensorHistoryEnabled"
    >
      <Switch
        checked={settings.systemMonitor.sensorHistoryEnabled}
        label="传感器历史"
        onchange={(value) => patch({ systemMonitor: { sensorHistoryEnabled: value } })}
      />
    </Row>
  </Card>

  <Card title="进程网络历史" meta={settings.systemMonitor.processNet.enabled ? "采集中" : "已关闭"}>
    <Row
      title="进程级网络历史"
      hint="每拍 nettop 差分写入 network_history，保留 1 小时；关闭后不再起 nettop 子进程、不写历史"
      anchor="processNetEnabled"
    >
      <Switch
        checked={settings.systemMonitor.processNet.enabled}
        label="启用进程级网络历史"
        onchange={(value) => patch({ systemMonitor: { processNet: { enabled: value } } })}
      />
    </Row>
    <Row
      title="进程网络采样间隔"
      hint="3–60 秒；默认 5 秒，读取时 clamp 到 3–60 秒"
      anchor="processNetInterval"
    >
      <Segmented
        label="进程网络采样间隔"
        options={netIntervals}
        value={String(settings.systemMonitor.processNet.intervalSecs)}
        onchange={setNetInterval}
      />
    </Row>
  </Card>

  <Card title="菜单栏" meta={settings.systemMonitor.menuBar.showsCPU ? "CPU 已强制" : "未强制"}>
    <Row title="菜单栏显示 CPU" hint="开启后强制把 CPU 使用率追加进菜单栏；已勾选 CPU 时不重复" anchor="menubarShowsCPU">
      <Switch
        checked={settings.systemMonitor.menuBar.showsCPU}
        label="菜单栏显示 CPU"
        onchange={(value) => patch({ systemMonitor: { menuBar: { showsCPU: value } } })}
      />
    </Row>
  </Card>

  <Card title="面板显示项" meta={`${PANEL_ITEMS.filter((item) => settings.systemMonitor.panel[item.id]).length} / 5 开`}>
    {#each PANEL_ITEMS as item (item.id)}
      <Row title={item.label} hint={item.hint} anchor={item.anchor}>
        <Switch
          checked={settings.systemMonitor.panel[item.id]}
          label={`面板显示 ${item.label}`}
          onchange={(value) => setPanel(item.id, value)}
        />
      </Row>
    {/each}
    <p class="set-note card-note">
      关闭某项后，系统页对应卡片与读数隐藏，采样本身不停止；归零或被隐藏的项不会伪造 0。
    </p>
  </Card>

  <p class="set-note">
    采样周期写入 <code>systemMonitor.sampleInterval</code>，由桌面端采样线程消费；
    传感器历史写入 <code>systemMonitor.sensorHistoryEnabled</code>，每 10 秒节流采样白名单温度 / 风扇；
    进程网络历史写入 <code>systemMonitor.processNet.enabled / intervalSecs</code>，由进程探针线程消费；
    菜单栏 CPU 写入 <code>systemMonitor.menuBar.showsCPU</code>，已在勾选 CPU 时不重复；
    面板显示项写入 <code>systemMonitor.panel.*</code>，由面板系统页消费。
  </p>
</div>

<style>
  .card-note { margin: 0; padding: 4px 12px 10px; }
</style>
