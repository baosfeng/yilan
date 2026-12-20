<script lang="ts">
  /// 通用：启动行为、额度提醒、菜单栏（指标顺序 + 单位档）、数值单位、平滑滚动、面板分页顺序。改一项即生效。
  import Card from "../Card.svelte";
  import OrderedMetrics from "../controls/OrderedMetrics.svelte";
  import PanelTabOrder from "../controls/PanelTabOrder.svelte";
  import Segmented from "../controls/Segmented.svelte";
  import Select from "../controls/Select.svelte";
  import Stepper from "../controls/Stepper.svelte";
  import Switch from "../controls/Switch.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import { MENU_TEMPLATE_MAX_CHARS, METRICS, PANEL_TABS, SPARKLINE_OPTIONS } from "../defaults";
  import { resolvePanelTabs } from "../panelOrder";
  import type { DeepPartial, NumberUnitStyle, Settings } from "../types";

  let {
    settings,
    patch,
    autostart,
    onAutostart,
  }: {
    settings: Settings;
    patch: (value: DeepPartial<Settings>) => void;
    autostart: { enabled: boolean; reason?: string | null };
    onAutostart: (enabled: boolean) => void;
  } = $props();

  const UNITS = [
    { id: "automatic", label: "自动" },
    { id: "short", label: "短" },
    { id: "full", label: "完整" },
  ];

  const MENU_UNITS = [
    { id: "short", label: "短" },
    { id: "full", label: "完整" },
  ];

  /// 菜单栏密度三档：项间分隔符在 core `menubar::render_title_styled` 消费。
  const MENU_DENSITIES = [
    { id: "compact", label: "紧凑" },
    { id: "comfortable", label: "舒适" },
    { id: "spacious", label: "宽松" },
  ];

  const MENU_LAYOUTS = [
    { id: "singleLine", label: "单行" },
    { id: "twoLine", label: "双行" },
  ];

  /// 快捷模板三档：core `menubar::render_title_with` 消费（default/custom 同管线，minimal 强制精简）。
  const MENU_TEMPLATES = [
    { id: "default", label: "默认" },
    { id: "minimal", label: "极简" },
    { id: "custom", label: "自定义" },
  ];

  /// 标签档三档：full 现状 / compact 短标签 / hidden 只留数值。
  const MENU_LABEL_STYLES = [
    { id: "full", label: "完整" },
    { id: "compact", label: "短标签" },
    { id: "hidden", label: "纯数值" },
  ];

  /// 逐项自定义前缀的占位提示：给出该指标内置标签，便于对照。
  const PREFIX_HINTS: Record<string, string> = {
    downlink: "↓",
    uplink: "↑",
    todayTotal: "Σ",
    weekTotal: "本周",
    cpu: "CPU",
    gpu: "GPU",
    memory: "MEM",
    pressure: "压力",
    disk: "磁盘",
    temp: "温度",
    power: "功耗",
    wifi: "Wi‑Fi",
    battery: "电池",
    load: "负载",
    tokenToday: "Token",
    token7d: "7天",
    cacheHitRate: "命中",
  };

  /// 自定义前缀只对当前勾选的指标开放输入（顺序与菜单栏一致）。
  const selectedMetrics = $derived.by(() => {
    const byId = new Map(METRICS.map((metric) => [metric.id, metric]));
    return settings.menuBar.metrics
      .map((id) => byId.get(id))
      .filter((metric): metric is (typeof METRICS)[number] => !!metric);
  });

  const customCount = $derived(
    settings.menuBar.metrics.filter((id) => (settings.menuBar.customLabels[id] ?? "").trim() !== "").length,
  );

  /// M19：「显示 CPU」并入 menuBar.metrics，开启即追加 cpu（等价于在指标列表勾选 CPU）。
  const cpuEnabled = $derived(settings.menuBar.metrics.includes("cpu"));

  const enabledSummary = $derived(
    selectedMetrics.length === 0 ? "未启用（只显示托盘图标）" : selectedMetrics.map((metric) => metric.label).join("、"),
  );

  function setShowsCpu(value: boolean) {
    const metrics = settings.menuBar.metrics.filter((id) => id !== "cpu");
    if (value) metrics.push("cpu");
    patch({ menuBar: { metrics } });
  }

  /// 已设置逐指标模板的勾选指标数（与 core 归一化同口径：trim 后非空）。
  const templateCount = $derived(
    settings.menuBar.metrics.filter((id) => (settings.menuBar.metricTemplates[id] ?? "").trim() !== "").length,
  );

  /// 生效顺序 = 设置里的已知 id 在前 + 遗漏默认页按默认顺序追加 + 未知忽略。
  const panelTabs = $derived(resolvePanelTabs(settings.settings.order.panelTabs, PANEL_TABS));

  function setCustomLabel(id: string, value: string) {
    patch({ menuBar: { customLabels: { [id]: value } } });
  }

  /// 每指标模板：写进 metricTemplates 的该指标键；留空串由 core 归一化移除 = 回退全局模板。
  function setMetricTemplate(id: string, value: string) {
    patch({ menuBar: { metricTemplates: { [id]: value } } });
  }
</script>

<PageHeader title="通用" subtitle="启动行为、额度提醒、通知与显示排序" />

<div class="set-stack">
  <Card title="启动">
    <Row title="开机自启动" hint={autostart.reason ?? "写入系统「登录项」：登录时打开一览；失败会回滚并在此显示原因"}>
      <Switch checked={autostart.enabled} label="开机自启动" onchange={onAutostart} />
    </Row>
    <Row
      title="数值单位"
      hint="自动沿用现状：容量紧凑（K/M）、速率完整（KB/s、MB/s）；短：全部紧凑；完整：全部完整"
      anchor="numberUnit"
    >
      <Segmented
        label="数值单位"
        options={UNITS}
        value={settings.display.numberUnitStyle}
        onchange={(value) => patch({ display: { numberUnitStyle: value as NumberUnitStyle } })}
      />
    </Row>
  </Card>

  <Card title="提醒">
    <Row title="额度用尽提醒" hint="任一 provider 用尽时提醒一次，同一周期折叠不刷屏" anchor="billingAlerts">
      <Switch
        checked={settings.billing.alerts.enabled}
        label="额度用尽提醒"
        onchange={(value) => patch({ billing: { alerts: { enabled: value } } })}
      />
    </Row>
  </Card>

  <Card title="菜单栏" meta={settings.menuBar.metrics.length === 0 ? "仅图标" : `${settings.menuBar.metrics.length} 项`}>
    <Row title="快捷模板" hint="默认按下列样式；极简单行紧凑只留数值；自定义只看已填前缀" anchor="menubarTemplate">
      <Segmented
        label="菜单栏快捷模板"
        options={MENU_TEMPLATES}
        value={settings.menuBar.template}
        onchange={(value) => patch({ menuBar: { template: value } })}
      />
    </Row>
    <Row title="单位档" hint="菜单栏标题里用短单位还是完整单位" anchor="menubarUnit">
      <Segmented
        label="菜单栏单位档"
        options={MENU_UNITS}
        value={settings.menuBar.unitStyle}
        onchange={(value) => patch({ menuBar: { unitStyle: value } })}
      />
    </Row>
    <Row title="密度" hint="项间分隔：紧凑 1 空格 / 舒适 2 空格 / 宽松 ·" anchor="menubarDensity">
      <Segmented
        label="菜单栏密度"
        options={MENU_DENSITIES}
        value={settings.menuBar.density}
        onchange={(value) => patch({ menuBar: { density: value } })}
      />
    </Row>
    <Row title="布局" hint="双行把勾选的指标均衡拆成两行显示" anchor="menubarLayout">
      <Segmented
        label="菜单栏布局"
        options={MENU_LAYOUTS}
        value={settings.menuBar.layout}
        onchange={(value) => patch({ menuBar: { layout: value } })}
      />
    </Row>
    <Row title="标签档" hint="完整 CPU/MEM；短标签 C/M；纯数值不显示标签" anchor="menubarLabelStyle">
      <Segmented
        label="菜单栏标签档"
        options={MENU_LABEL_STYLES}
        value={settings.menuBar.labelStyle}
        onchange={(value) => patch({ menuBar: { labelStyle: value } })}
      />
    </Row>
    <Row
      title="逐项自定义前缀"
      hint="默认模板下覆盖标签前缀（留空沿用标签档）；极简与自定义模板未填只留数值"
      anchor="menubarCustomLabels"
      value={customCount > 0 ? `已自定义 ${customCount} 项` : "未自定义"}
    />
    <div class="prefix-list">
      {#each selectedMetrics as metric (metric.id)}
        <label class="prefix-row">
          <span class="prefix-name">{metric.label}</span>
          <input
            class="text-input"
            aria-label={`${metric.label} 自定义前缀`}
            placeholder={PREFIX_HINTS[metric.id] ?? "默认无标签"}
            value={settings.menuBar.customLabels[metric.id] ?? ""}
            onchange={(event) => setCustomLabel(metric.id, (event.currentTarget as HTMLInputElement).value)}
          />
        </label>
      {/each}
    </div>
    <Row
      title="逐指标模板"
      hint={`可用占位符 {label} {labelShort} {value} {unit}；最多 ${MENU_TEMPLATE_MAX_CHARS} 字符，留空沿用全局模板；缺数据仍显示 —`}
      anchor="menubarMetricTemplates"
      value={templateCount > 0 ? `已自定义 ${templateCount} 项` : "未设置"}
    />
    <div class="prefix-list">
      {#each selectedMetrics as metric (metric.id)}
        <label class="prefix-row">
          <span class="prefix-name">{metric.label}</span>
          <input
            class="text-input"
            aria-label={`${metric.label} 每指标模板`}
            placeholder={"{label} {value}{unit}"}
            maxlength={MENU_TEMPLATE_MAX_CHARS}
            value={settings.menuBar.metricTemplates[metric.id] ?? ""}
            onchange={(event) => setMetricTemplate(metric.id, (event.currentTarget as HTMLInputElement).value)}
          />
        </label>
      {/each}
    </div>
    <Row
      title="sparkline 指标"
      hint="托盘火花线取哪个指标的趋势；关 = 不叠加火花线（默认）；选中的指标画真实趋势，未采集的指标不画（不伪造）"
      anchor="menubarSparkline"
    >
      <Select
        label="菜单栏 sparkline 指标"
        width={172}
        options={SPARKLINE_OPTIONS}
        value={settings.menuBar.sparklineMetric}
        onchange={(value) => patch({ menuBar: { sparklineMetric: value } })}
      />
    </Row>
    <Row title="显示 CPU" hint="开启即把 CPU 加入菜单栏指标（与下方勾选 CPU 等价，已勾选不重复）" anchor="menubarShowsCPU">
      <Switch checked={cpuEnabled} label="菜单栏显示 CPU" onchange={setShowsCpu} />
    </Row>
    <Row title="菜单栏指标" hint="勾选即显示，序号即排列顺序；全部取消只保留托盘图标" anchor="menubarMetrics">
      <span class="value">{enabledSummary}</span>
    </Row>
    <OrderedMetrics
      options={METRICS}
      value={settings.menuBar.metrics}
      onchange={(value) => patch({ menuBar: { metrics: value } })}
    />
  </Card>

  <Card title="平滑滚动" meta="5 项">
    <Row title="启用平滑滚动" hint="仅影响面板内的滚动手感" anchor="smoothing">
      <Switch
        checked={settings.scroll.smoothing.enabled}
        label="启用平滑滚动"
        onchange={(value) => patch({ scroll: { smoothing: { enabled: value } } })}
      />
    </Row>
    <Row title="速度增益">
      <Stepper
        label="速度增益"
        value={settings.scroll.smoothing.speedGain}
        min={0.1}
        max={10}
        step={0.1}
        decimals={1}
        suffix="×"
        disabled={!settings.scroll.smoothing.enabled}
        onchange={(value) => patch({ scroll: { smoothing: { speedGain: value } } })}
      />
    </Row>
    <Row title="缓动时长">
      <Stepper
        label="缓动时长"
        value={settings.scroll.smoothing.duration}
        min={0}
        max={2000}
        step={20}
        suffix="ms"
        disabled={!settings.scroll.smoothing.enabled}
        onchange={(value) => patch({ scroll: { smoothing: { duration: value } } })}
      />
    </Row>
    <Row title="最小步进">
      <Stepper
        label="最小步进"
        value={settings.scroll.smoothing.minStep}
        min={0}
        max={100}
        step={0.5}
        decimals={1}
        suffix="px"
        disabled={!settings.scroll.smoothing.enabled}
        onchange={(value) => patch({ scroll: { smoothing: { minStep: value } } })}
      />
    </Row>
    <Row title="反向滚动" hint="触控板方向与系统相反时开启">
      <Switch
        checked={settings.scroll.smoothing.reverse}
        label="反向滚动"
        disabled={!settings.scroll.smoothing.enabled}
        onchange={(value) => patch({ scroll: { smoothing: { reverse: value } } })}
      />
    </Row>
  </Card>

  <Card title="面板" meta={`${panelTabs.length} 页`}>
    <Row
      title="面板分页顺序"
      hint="↑↓ 调整页签顺序；四页始终保留，遗漏的页按默认顺序追加（剪贴板/截图由热键或托盘菜单打开）"
      anchor="panelTabs"
    >
      <span class="value">{panelTabs.map((tab) => tab.label).join(" › ")}</span>
    </Row>
    <PanelTabOrder
      options={PANEL_TABS}
      value={settings.settings.order.panelTabs}
      onchange={(value) => patch({ settings: { order: { panelTabs: value } } })}
    />
  </Card>

</div>

<style>
  .value { font-size: 12px; color: var(--ink-2); }

  .prefix-list {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px 14px;
    padding: 6px 12px 12px;
  }

  .prefix-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .prefix-name {
    flex: 0 0 62px;
    font-size: 11.5px;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .text-input {
    flex: 1 1 auto;
    min-width: 0;
    height: 28px;
    padding: 0 9px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    box-shadow: var(--control-highlight);
    color: var(--ink);
    font: inherit;
    font-size: 12px;
  }

  .text-input::placeholder { color: var(--ink-3); }
  .text-input:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; border-color: var(--accent); }
</style>
