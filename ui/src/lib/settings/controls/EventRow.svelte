<script lang="ts">
  /// 事件行（core notify.EventConfig）：开关 + 声音 + 提醒方式 + 触觉。
  /// 声音/方式/触觉取 core 白名单；系统通知事件保留四档方式，应用内事件只给「提示音 / 静默」。
  import Select from "./Select.svelte";
  import Switch from "./Switch.svelte";
  import type { EventDefaults, EventMeta } from "../events";
  import { APP_PRESENTATIONS, HAPTICS, PRESENTATIONS, SOUND_OPTIONS } from "../events";
  import type { NotifyEventConfig } from "../types";

  let {
    meta,
    config,
    onchange,
  }: {
    meta: EventMeta;
    config: EventDefaults;
    onchange: (next: NotifyEventConfig) => void;
  } = $props();

  const silent = $derived(!meta.systemNotification && config.presentation === "none");
  /// 事件行显式标注 core 默认值（D6）：默认开启/关闭 + 默认带声/静音。
  const defaultLabel = $derived(
    `${meta.defaults.enabled ? "默认开启" : "默认关闭"} · ${
      meta.defaults.presentation === "bannerSound" || meta.defaults.presentation === "sound" ? "默认带声" : "默认静音"
    }`,
  );
  const presentationOptions = $derived(meta.systemNotification ? PRESENTATIONS : APP_PRESENTATIONS);
  const presentationValue = $derived(
    meta.systemNotification ? config.presentation : silent ? "none" : "bannerSound",
  );

  function emit(patch: Partial<NotifyEventConfig>) {
    onchange({ enabled: config.enabled, sound: config.sound, presentation: config.presentation, haptic: config.haptic, ...patch });
  }
</script>

<div class="event" class:muted={!config.enabled}>
  <div class="name">
    <span class="title">{meta.label}</span>
    <span class="source">{meta.source} · <span class="defaults" data-testid={`event-default-${meta.id}`}>{defaultLabel}</span></span>
  </div>

  <div class="ctrls">
    <Switch checked={config.enabled} label="{meta.label}通知" onchange={(enabled) => emit({ enabled })} />
    <Select
      width={76}
      label="{meta.label}声音"
      value={config.sound}
      options={SOUND_OPTIONS}
      disabled={!config.enabled || silent}
      onchange={(sound) => emit({ sound })}
    />
    <Select
      width={96}
      label="{meta.label}提醒方式"
      value={presentationValue}
      options={presentationOptions}
      disabled={!config.enabled}
      onchange={(presentation) => emit({ presentation })}
    />
    <Select
      width={64}
      label="{meta.label}触觉"
      value={config.haptic}
      options={HAPTICS}
      disabled={!config.enabled}
      onchange={(haptic) => emit({ haptic })}
    />
  </div>
</div>

<style>
  .event {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
    padding: 6px 12px;
  }

  .event + :global(.event) { box-shadow: inset 0 1px 0 var(--hairline); }
  .event.muted .title { color: var(--ink-2); }

  .name { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .title { font-size: 12.5px; font-weight: 500; line-height: 1.3; color: var(--ink); }
  .source { font-size: 11px; line-height: 1.3; color: var(--ink-3); }
  .defaults { white-space: nowrap; }
  .ctrls { flex: 0 0 auto; display: flex; align-items: center; gap: 6px; }
</style>
