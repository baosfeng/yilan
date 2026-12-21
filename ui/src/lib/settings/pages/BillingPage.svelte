<script lang="ts">
  /// 额度 Provider：启用只影响查询与展示（凭据保留）、凭据替换 / 清除、刷新节奏只读、三类额度通知与回升阈值。
  /// 启用位唯一真源是 SQLite billing_instance，经 billing_snapshot 的 enabled 提供（ProviderRowState）；
  /// 设置页不再读写 settings.billing.enabled（M15 对齐）。
  import Card from "../Card.svelte";
  import EventRow from "../controls/EventRow.svelte";
  import Stepper from "../controls/Stepper.svelte";
  import Switch from "../controls/Switch.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import StatePill from "../StatePill.svelte";
  import { eventById, eventPatch, resolveEvent } from "../events";
  import type { ProviderRowState } from "../api";
  import type { DeepPartial, NotifyEventConfig, NotifyEventId, Settings } from "../types";

  let {
    settings,
    patch,
    providers,
    onToggle,
    onSaveCredential,
    onClearCredential,
  }: {
    settings: Settings;
    patch: (value: DeepPartial<Settings>) => void;
    providers: ProviderRowState[];
    onToggle: (id: string, enabled: boolean) => Promise<boolean>;
    onSaveCredential: (id: string, credential: string) => Promise<boolean>;
    onClearCredential: (id: string) => Promise<boolean>;
  } = $props();

  /// 事件行 + 搜索锚点（catalog key → row-<anchor> DOM id，INT-04）。
  const NOTIFY_EVENTS: { id: NotifyEventId; anchor: string }[] = [
    { id: "billingAlert", anchor: "billingAlertEvent" },
    { id: "billingWindowReset", anchor: "billingResetEvent" },
    { id: "billingRecovery", anchor: "billingRecoveryEvent" },
  ];

  let editing = $state<string | null>(null);
  let secret = $state("");

  const enabledCount = $derived(providers.filter((item) => item.enabled).length);
  const configuredCount = $derived(providers.filter((item) => item.configured && item.enabled).length);
  const pillText = $derived(`${configuredCount} 个已配置 · ${enabledCount} 个启用`);

  function onEventChange(id: NotifyEventId, next: NotifyEventConfig) {
    patch(eventPatch(id, next));
  }
</script>

<PageHeader title="额度 Provider" subtitle="启用只影响查询与展示，凭据保留；三类额度通知">
  {#snippet pill()}<StatePill tone={configuredCount > 0 ? "ok" : "warn"} text={pillText} />{/snippet}
</PageHeader>

<div class="set-stack">
  <Card title="Provider" meta={`${providers.length} 个实例`}>
    {#if providers.length === 0}
      <Row title="尚未登记实例" hint="在额度页新增 provider 实例后，这里会出现启用开关与凭据入口">
        <span class="set-rowvalue">—</span>
      </Row>
    {/if}
    {#each providers as item, index (item.id)}
      {@const enabled = item.enabled}
      <Row
        title={item.title}
        hint={`${item.provider} · 刷新 ${item.intervalSec}s`}
        anchor={index === 0 ? "providerList" : ""}
        dimmed={!enabled}
      >
        <span class="state" class:on={item.configured}>{item.configured ? "已配置" : "未配置"}</span>
        <button
          type="button"
          class="plain"
          onclick={() => {
            editing = editing === item.id ? null : item.id;
            secret = "";
          }}
        >{item.configured ? "替换…" : "配置…"}</button>
        <Switch checked={enabled} label="{item.title} 启用" onchange={(value) => void onToggle(item.id, value)} />
      </Row>

      {#if editing === item.id}
        <div class="cred">
          <input
            type="password"
            bind:value={secret}
            placeholder={item.configured ? "粘贴新凭据以替换（不回显旧值）" : "粘贴凭据，例如 sk-…"}
            autocomplete="off"
            spellcheck="false"
          />
          <button
            type="button"
            class="primary"
            disabled={!secret.trim()}
            onclick={async () => {
              if (await onSaveCredential(item.id, secret)) {
                secret = "";
                editing = null;
              }
            }}
          >保存并查询</button>
          {#if item.configured}
            <button
              type="button"
              class="danger"
              onclick={async () => {
                if (await onClearCredential(item.id)) {
                  secret = "";
                  editing = null;
                }
              }}
            >清除凭据</button>
          {/if}
          <button type="button" class="plain" onclick={() => { editing = null; secret = ""; }}>取消</button>
        </div>
      {/if}
    {/each}
  </Card>

  <Card title="额度通知" meta="8 类事件中的 3 类">
    {#each NOTIFY_EVENTS as entry (entry.id)}
      {#if eventById(entry.id)}
        <div class="event-anchor" id={`row-${entry.anchor}`}>
          <EventRow
            meta={eventById(entry.id)!}
            config={resolveEvent(settings.notify, entry.id)}
            onchange={(next) => onEventChange(entry.id, next)}
          />
        </div>
      {/if}
    {/each}
    <Row title="回升最小百分点" hint="额度从低点回升超过该百分点才提醒（1–50）" anchor="recoveryMinPercent">
      <Stepper
        label="回升最小百分点"
        value={settings.billing.alerts.recovery.minPercent}
        min={1}
        max={50}
        suffix="%"
        onchange={(value) => patch({ billing: { alerts: { recovery: { minPercent: value } } } })}
      />
    </Row>
    <Row title="恢复提醒" hint="额度窗口重置时提醒；关掉即不再投递">
      <Switch
        checked={settings.billing.alerts.reset.enabled}
        label="恢复提醒"
        onchange={(value) => patch({ billing: { alerts: { reset: { enabled: value } } } })}
      />
    </Row>
  </Card>

  <Card title="查询节奏" meta="只读">
    <Row title="刷新间隔">
      <span class="set-rowvalue">{providers[0] ? `${providers[0].intervalSec} s（按 provider 限流档）` : "—"}</span>
    </Row>
    <Row title="最近刷新">
      <span class="set-rowvalue">
        {providers[0]?.lastRefreshAt
          ? new Date(providers[0].lastRefreshAt).toLocaleTimeString("zh-CN", { hour12: false })
          : "—"}
      </span>
    </Row>
  </Card>

  <p class="set-note">
    关闭开关不会删除凭据，重新启用后会立即查询一次。凭据只保存在本机，不写入设置文件；
    实例的新增与改名可在额度页完成。
  </p>
</div>

<style>
  .state {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--warning);
    padding: 2px 7px;
    border-radius: 6px;
    background: var(--warning-tint);
  }

  .state.on { color: var(--success); background: var(--success-tint); }

  /* 事件行外包锚点后，兄弟分隔线从 .event + .event 转到包裹层。 */
  .event-anchor + .event-anchor { box-shadow: inset 0 1px 0 var(--hairline); }

  .cred {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px 10px 24px;
    background: var(--fill);
  }

  .cred input {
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

  .cred input::placeholder { color: var(--ink-3); }
  .cred input:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }

  .plain,
  .primary,
  .danger {
    appearance: none;
    height: 26px;
    padding: 0 11px;
    border-radius: var(--r-control);
    border: 1px solid var(--hairline);
    background: var(--control);
    box-shadow: var(--control-highlight);
    font: inherit;
    font-size: 12px;
    color: var(--ink-2);
    cursor: pointer;
    white-space: nowrap;
  }

  .plain:hover { color: var(--ink); border-color: var(--hairline-strong); }
  .primary { background: var(--accent); border-color: transparent; box-shadow: var(--shadow-control); color: var(--on-accent); font-weight: 500; }
  .primary:hover:not(:disabled) { background: var(--accent-hover); }
  .primary:disabled { opacity: 0.45; cursor: default; }
  .danger { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 35%, transparent); }
  .danger:hover { background: var(--danger-tint); }
</style>
