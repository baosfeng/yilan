<script lang="ts">
  /// 外观：core 的 appearance.theme（apple/graphite/cream/system/light/dark）与渲染帧率档。
  /// M8 只消费 system/light/dark；三个旧主题值按浅色渲染，不丢旧存档。
  import Card from "../Card.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import Segmented from "../controls/Segmented.svelte";
  import Select from "../controls/Select.svelte";
  import StatePill from "../StatePill.svelte";
  import type { DeepPartial, RenderTier, Settings, Theme } from "../types";

  let { settings, patch }: { settings: Settings; patch: (value: DeepPartial<Settings>) => void } = $props();

  const THEMES = [
    { id: "system", label: "跟随系统" },
    { id: "light", label: "浅色" },
    { id: "dark", label: "深色" },
    { id: "apple", label: "Apple 经典" },
  ];

  const TIERS = [
    { id: "high", title: "高（60fps）" },
    { id: "standard", title: "标准" },
    { id: "low", title: "省电" },
  ];

  const themeLabel = $derived(THEMES.find((item) => item.id === settings.appearance.theme)?.label ?? "旧主题");
  const tierLabel = $derived(TIERS.find((item) => item.id === settings.appearance.renderTier)?.title ?? "标准");
</script>

<PageHeader title="外观" subtitle="主题与渲染帧率档">
  {#snippet pill()}<StatePill tone="ok" text={`${themeLabel} · ${tierLabel}`} />{/snippet}
</PageHeader>

<div class="set-stack">
  <Card title="主题">
    <Row title="主题" hint="跟随系统时订阅系统外观事件；改完立即重绘，无需重启" anchor="theme">
      <Segmented
        label="主题"
        options={THEMES}
        value={settings.appearance.theme}
        onchange={(value) => patch({ appearance: { theme: value as Theme } })}
      />
    </Row>
    <div class="preview">
      <div class="swatch surface"><span>窗口底</span><code>--set-surface</code></div>
      <div class="swatch card"><span>卡片底</span><code>--set-card</code></div>
      <div class="swatch accent"><span>强调</span><code>--blue</code></div>
      <div class="swatch band"><span>状态带</span><code>--set-band</code></div>
    </div>
  </Card>

  <Card title="渲染">
    <Row title="渲染帧率档" hint="暂未接入（保留设置键）：本仓暂无持续渲染帧率调度，切换不会影响界面" anchor="renderTier">
      <Select
        label="渲染帧率档"
        width={130}
        options={TIERS}
        value={settings.appearance.renderTier}
        disabled={true}
        onchange={(value) => patch({ appearance: { renderTier: value as RenderTier } })}
      />
    </Row>
  </Card>

  <p class="set-note">
    core 的 THEMES 有六个值：apple / graphite / cream 是旧主题存档兼容，M8 只消费 system / light / dark，
    旧值一律按浅色渲染。深色是同一套 token 的 [data-theme="dark"] 覆盖，不是第二套主题。
  </p>
</div>

<style>
  .preview {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
    padding: 6px 10px 10px;
  }

  .swatch {
    height: 54px;
    border-radius: 7px;
    border: 1px solid var(--set-card-border);
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: 2px;
    padding: 6px 7px;
    font-size: 10px;
    color: var(--ink-2);
  }

  .swatch code { font-size: 9px; color: var(--ink-3); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
  .surface { background: var(--set-surface); }
  .card { background: var(--set-card); }
  .accent { background: color-mix(in srgb, var(--blue) 16%, var(--set-card)); }
  .band { background: var(--set-band); }
</style>
