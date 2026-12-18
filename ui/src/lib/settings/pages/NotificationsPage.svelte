<script lang="ts">
  /// 通知与音效：系统权限、应用内音量、音效库、八类事件行、系统告警阈值、恢复默认。
  /// 事件默认与白名单来自 core notify 模块，UI 只做合并展示。
  import Card from "../Card.svelte";
  import EventRow from "../controls/EventRow.svelte";
  import Slider from "../controls/Slider.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import StatePill from "../StatePill.svelte";
  import Stepper from "../controls/Stepper.svelte";
  import Switch from "../controls/Switch.svelte";
  import { EVENTS, eventPatch, resolveEvent } from "../events";
  import { systemPermissionOpen } from "../api";
  import type { DeepPartial, NotifyEventConfig, NotifyEventId, PermissionState, Settings, SoundEntry } from "../types";

  let {
    settings,
    patch,
    sounds,
    soundsError,
    permission,
    onPreview,
    onPickSound,
    onPreviewSound,
    onDeleteSound,
    onReset,
  }: {
    settings: Settings;
    patch: (value: DeepPartial<Settings>) => void;
    sounds: SoundEntry[];
    soundsError: string;
    permission: PermissionState | null;
    onPreview: (event: string) => Promise<void>;
    onPickSound: () => Promise<void>;
    onPreviewSound: (id: string) => Promise<void>;
    onDeleteSound: (id: string) => Promise<void>;
    onReset: () => Promise<void>;
  } = $props();

  const volume = $derived(Math.round(settings.notify.inAppVolume * 100));
  const authorized = $derived(permission?.state === "granted");
  const pillText = $derived((authorized ? "已授权" : "未授权") + " · 音量 " + volume + "%");


  type AlertRuleId = "cpu" | "memory" | "diskFree" | "thermal" | "swap" | "battery" | "gpuTemp" | "fanRpm";
  const ALERT_GROUPS = ["基础指标", "扩展指标（默认关闭）"] as const;

  /// 八条规则的名字 / 量程 / 方向文案；阈值、开关、持续、回差的真值在 settings.notify.systemAlertRules。
  /// 扩展指标只用既有快照真值，拿不到时引擎跳过（不塞假 0）。
  const ALERT_RULES: {
    id: AlertRuleId;
    title: string;
    hint: string;
    unit: string;
    min: number;
    max: number;
    recoverMax: number;
    group: (typeof ALERT_GROUPS)[number];
  }[] = [
    { id: "cpu", title: "CPU 占用", hint: "连续高于阈值触发", unit: "%", min: 10, max: 100, recoverMax: 100, group: "基础指标" },
    { id: "memory", title: "内存占用", hint: "连续高于阈值触发", unit: "%", min: 10, max: 100, recoverMax: 100, group: "基础指标" },
    { id: "diskFree", title: "磁盘剩余", hint: "连续低于阈值触发", unit: "%", min: 1, max: 100, recoverMax: 100, group: "基础指标" },
    { id: "thermal", title: "SoC 温度", hint: "连续高于阈值触发；拿不到传感器时跳过", unit: "℃", min: 30, max: 120, recoverMax: 90, group: "基础指标" },
    { id: "swap", title: "交换空间", hint: "swap 使用率连续高于阈值；无 swap 或读不到时跳过", unit: "%", min: 10, max: 100, recoverMax: 100, group: "扩展指标（默认关闭）" },
    { id: "battery", title: "电池电量", hint: "电量连续低于阈值；无电池时跳过", unit: "%", min: 0, max: 100, recoverMax: 100, group: "扩展指标（默认关闭）" },
    { id: "gpuTemp", title: "GPU 温度", hint: "GPU 温度传感器最大值连续高于阈值；无传感器时跳过", unit: "℃", min: 30, max: 120, recoverMax: 90, group: "扩展指标（默认关闭）" },
    { id: "fanRpm", title: "风扇转速", hint: "任一风扇转速连续低于阈值（停转告警）；无风扇时跳过", unit: "RPM", min: 0, max: 10_000, recoverMax: 10_000, group: "扩展指标（默认关闭）" },
  ];

  function alertRule(id: AlertRuleId) {
    return settings.notify.systemAlertRules[id];
  }

  function setAlertThreshold(id: AlertRuleId, threshold: number) {
    patch({ notify: { systemAlertRules: { [id]: { threshold } } } } as DeepPartial<Settings>);
  }

  function setAlertSustain(id: AlertRuleId, seconds: number) {
    patch({ notify: { systemAlertRules: { [id]: { sustain: Math.round(seconds * 1000) } } } } as DeepPartial<Settings>);
  }

  function setAlertEnabled(id: AlertRuleId, enabled: boolean) {
    patch({ notify: { systemAlertRules: { [id]: { enabled } } } } as DeepPartial<Settings>);
  }

  function setAlertRecover(id: AlertRuleId, recover: number) {
    patch({ notify: { systemAlertRules: { [id]: { recover } } } } as DeepPartial<Settings>);
  }

  function onEventChange(id: NotifyEventId, next: NotifyEventConfig) {
    patch(eventPatch(id, next));
  }

  let permissionError = $state("");

  async function openPermission(): Promise<void> {
    permissionError = "";
    try {
      const ok = await systemPermissionOpen("notifications");
      if (!ok) permissionError = "无法打开通知权限的系统设置";
    } catch (reason) {
      permissionError = `打开系统设置失败：${String(reason)}`;
    }
  }
</script>

<PageHeader title="通知与音效" subtitle="通知权限、应用内音量与音效库；事件行跟随功能页">
  {#snippet pill()}<StatePill tone={authorized ? "ok" : "warn"} text={pillText} />{/snippet}
</PageHeader>

<div class="set-stack">
  <Card title="系统通知权限">
    <Row title="允许一览发送通知" hint="未授权时不弹横幅，只记一条日志" anchor="notifyPermission">
      <span class="set-rowvalue">{permission?.state === "granted" ? "已允许" : permission ? "未允许" : "—"}</span>
      <button type="button" class="plain" onclick={() => void openPermission()}>打开系统设置</button>
    </Row>
    {#if permissionError}<p class="permission-error" role="status">{permissionError}</p>{/if}
  </Card>

  <Card title="应用内音量" meta={`${volume}%`}>
    <Row
      title="音量"
      hint="「试听」按额度提醒事件的声音与提醒方式执行；未授权系统通知时仍可试听音效"
      anchor="inAppVolume"
    >
      <Slider
        label="应用内音量"
        min={0}
        max={1}
        step={0.05}
        value={settings.notify.inAppVolume}
        format={(value) => Math.round(value * 100) + "%"}
        onchange={(value) => patch({ notify: { inAppVolume: value } })}
      />
      <button type="button" class="plain" onclick={() => onPreview("billingAlert")}>试听</button>
    </Row>
  </Card>

  <Card title="音效库" meta={`${Math.max(sounds.length - 1, 0)} 个自定义`}>
    {#if soundsError}
      <p class="sound-error" role="alert">音效库读取失败：{soundsError}</p>
    {/if}
    <Row title="内建音效" hint="随应用内置，不可删除">
      <span class="set-rowvalue">内建（咔哒）</span>
    </Row>
    {#each sounds.filter((item) => !item.builtin) as sound (sound.id)}
      <Row title={sound.title} hint="自定义音效">
        <button type="button" class="plain" onclick={() => onPreviewSound(sound.id)}>试听</button>
        <button type="button" class="danger" onclick={() => onDeleteSound(sound.id)}>删除</button>
      </Row>
    {/each}
    <Row title="上传自定义音效" hint="wav / aiff / aif / mp3 / m4a / caf，存进 …/yilan/sounds">
      <button type="button" class="plain" onclick={() => onPickSound()}>选择文件…</button>
    </Row>
  </Card>

  <Card title="事件" meta={`${EVENTS.length} 类`}>
    <div class="event-head">
      <span class="col-name">事件</span>
      <span class="col">开关</span>
      <span class="col">声音</span>
      <span class="col">方式</span>
      <span class="col">触觉</span>
    </div>
    {#each EVENTS as meta (meta.id)}
      <EventRow
        {meta}
        config={resolveEvent(settings.notify, meta.id)}
        onchange={(next) => onEventChange(meta.id, next)}
      />
    {/each}
  </Card>

  <Card title="系统告警阈值" meta="基础 4 条 + 扩展 4 条">
    {#each ALERT_GROUPS as group (group)}
      <div class="alert-group">{group}</div>
      {#each ALERT_RULES.filter((rule) => rule.group === group) as rule (rule.id)}
        <Row
          title={rule.title}
          hint={rule.hint}
          anchor={rule.id === "cpu" ? "systemAlert" : `systemAlert-${rule.id}`}
          dimmed={!alertRule(rule.id).enabled}
        >
          <div class="alert-ctl">
            <Switch
              checked={alertRule(rule.id).enabled}
              label={`${rule.title}启用`}
              onchange={(value) => setAlertEnabled(rule.id, value)}
            />
            <Slider
              label={`${rule.title}阈值`}
              min={rule.min}
              max={rule.max}
              step={1}
              width={120}
              value={alertRule(rule.id).threshold}
              format={(value) => `${value}${rule.unit}`}
              disabled={!alertRule(rule.id).enabled}
              onchange={(value) => setAlertThreshold(rule.id, value)}
            />
            <span class="alert-unit">
              <span class="alert-label">持续</span>
              <Stepper
                label={`${rule.title}持续时长`}
                value={alertRule(rule.id).sustain / 1000}
                min={0}
                max={600}
                step={1}
                suffix="秒"
                disabled={!alertRule(rule.id).enabled}
                onchange={(seconds) => setAlertSustain(rule.id, seconds)}
              />
            </span>
            <span class="alert-unit">
              <span class="alert-label">回差</span>
              <Stepper
                label={`${rule.title}回差`}
                value={alertRule(rule.id).recover}
                min={0}
                max={rule.recoverMax}
                step={1}
                suffix={rule.unit}
                width={42}
                disabled={!alertRule(rule.id).enabled}
                onchange={(value) => setAlertRecover(rule.id, value)}
              />
            </span>
          </div>
        </Row>
      {/each}
    {/each}
    <Row title="冷却期" hint="两条告警的最小间隔；恢复后再次越线也要等满它" anchor="systemAlertCooldown">
      <Stepper
        label="冷却期"
        value={settings.notify.systemAlertRules.cooldown / 1000}
        min={0}
        max={86_400}
        step={10}
        suffix="秒"
        onchange={(seconds) => patch({ notify: { systemAlertRules: { cooldown: Math.round(seconds * 1000) } } })}
      />
    </Row>
  </Card>

  <Card title="恢复默认">
    <Row title="恢复八类事件与音量" hint="保留自定义音效文件，只重置偏好">
      <button type="button" class="plain" onclick={onReset}>恢复默认</button>
    </Row>
  </Card>

  <p class="set-note">
    「提醒方式」只对会投系统通知的五类可用（额度三类 + 传输完成 + 系统告警），其余只走应用内；
    白名单与默认值以 core 的 notify 模块为准，界面不另立清单。
    事件行的声音 / 提醒方式 / 触觉会真实作用于投递：仅声音不发系统通知，未授权时仍播放音效；
    「自定义」取音效库中第一个自定义文件，库为空时回落内建音。
  </p>
</div>

  <style>
  .alert-group {
    padding: 8px 10px 2px;
    font-size: 10px;
    letter-spacing: 0.02em;
    color: var(--ink-3);
  }

  .alert-ctl {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 6px;
  }

  .alert-unit {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: 0 0 auto;
    white-space: nowrap;
  }

  .alert-label {
    font-size: 10.5px;
    color: var(--ink-3);
  }

  .event-head {
    display: grid;
    grid-template-columns: 1fr 34px 76px 92px 64px;
    gap: 10px;
    align-items: center;
    height: 24px;
    padding: 0 10px;
    border-bottom: 1px solid var(--set-row-line);
    font-size: 10px;
    color: var(--ink-3);
  }

  .col-name { padding-left: 2px; }
  .col { text-align: center; }

  .plain,
  .danger {
    appearance: none;
    height: 22px;
    padding: 0 9px;
    border-radius: 6px;
    border: 1px solid var(--set-card-border);
    background: var(--set-card);
    font: inherit;
    font-size: 11px;
    color: var(--ink-2);
    cursor: pointer;
  }

  .plain:hover { color: var(--ink); }
  .danger { color: var(--red); border-color: color-mix(in srgb, var(--red) 32%, transparent); }
  .sound-error {
    margin: 0;
    padding: 6px 10px;
    font-size: 11px;
    color: var(--red);
  }

  .permission-error {
    margin: 0;
    padding: 4px 10px 8px;
    font-size: 11px;
    color: var(--red);
  }
</style>
