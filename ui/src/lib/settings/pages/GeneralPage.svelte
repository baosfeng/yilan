<script lang="ts">
  /// 通用：启动行为、额度提醒、菜单栏（指标顺序 + 单位档）、平滑滚动。改一项即生效。
  import Card from "../Card.svelte";
  import OrderedMetrics from "../controls/OrderedMetrics.svelte";
  import Segmented from "../controls/Segmented.svelte";
  import Stepper from "../controls/Stepper.svelte";
  import Switch from "../controls/Switch.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import { METRICS } from "../defaults";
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
</script>

<PageHeader title="通用" subtitle="启动行为、额度提醒、通知与显示排序" />

<div class="set-stack">
  <Card title="启动">
    <Row title="开机自启动" hint={autostart.reason ?? "读系统登录项登记态；注册失败会回滚并在此显示原因"}>
      <Switch checked={autostart.enabled} label="开机自启动" onchange={onAutostart} />
    </Row>
    <Row title="数值单位" hint="自动按量级切换 B / KB / MB" anchor="numberUnit">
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

  <Card title="菜单栏" meta={`${settings.menuBar.metrics.length} 项`}>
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
    <Row title="菜单栏指标" hint="勾选即显示，序号即排列顺序" anchor="menubarMetrics">
      <span class="value">前 {settings.menuBar.metrics.length} 项</span>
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

  <p class="set-note">
    菜单栏标签档 / 逐项自定义前缀、快捷模板、超限告警与面板分页顺序列 P1：
    排版函数要先支持多档，界面不先于实现。
  </p>
</div>

<style>
  .value { font-size: 11.5px; color: var(--ink-2); }
</style>
