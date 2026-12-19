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
  <Card title="主题与材质">
    <Row title="主题" hint="跟随系统时订阅系统外观事件；改完立即重绘，无需重启" anchor="theme">
      <Segmented
        label="主题"
        options={THEMES}
        value={settings.appearance.theme}
        onchange={(value) => patch({ appearance: { theme: value as Theme } })}
      />
    </Row>
    <div class="lookprev" role="img" aria-label="材质预览：壁纸、原生毛玻璃与内容卡片">
      <div class="lp-win">
        <div class="lp-k">实时速率 · 下行</div>
        <div class="lp-v">8.30<small>MB/s</small></div>
        <div class="lp-bar"><i></i></div>
        <span class="lp-btn">复制</span>
      </div>
      <div class="lp-tags">
        <span class="lp-pill">弹出面板</span>
        <span class="lp-pill">留白卡片</span>
      </div>
      <span class="lp-cap">壁纸 · 原生材质 · 内容层</span>
    </div>
  </Card>

  <Card title="渲染">
    <Row title="渲染帧率档" hint="暂未接入：当前版本没有持续渲染帧率调度，切换不会影响界面" anchor="renderTier">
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
    主题切换立即生效，无需重启；深色与浅色共用同一套布局与字号。
  </p>
</div>

<style>
  /* 材质预览：壁纸 → 原生毛玻璃 → 内容卡片（全走 token，浅深主题自适应，无 backdrop-filter）。 */
  .lookprev {
    position: relative;
    height: 124px;
    margin: 2px 12px 12px;
    border-radius: 10px;
    border: 1px solid var(--hairline);
    overflow: hidden;
    background:
      radial-gradient(120% 120% at 8% 0%, color-mix(in srgb, var(--accent) 46%, transparent) 0%, transparent 55%),
      radial-gradient(100% 100% at 96% 8%, color-mix(in srgb, var(--purple) 40%, transparent) 0%, transparent 55%),
      linear-gradient(135deg, color-mix(in srgb, var(--accent) 26%, var(--card)), color-mix(in srgb, var(--warning) 22%, var(--card)));
  }

  .lp-win {
    position: absolute;
    left: 14px;
    top: 14px;
    width: 190px;
    height: 96px;
    padding: 9px 11px;
    border-radius: 11px;
    background: var(--window-veil);
    border: 0.5px solid var(--window-bevel);
    box-shadow: var(--shadow-pop);
  }

  .lp-k { font-size: 11px; line-height: 14px; color: var(--ink-2); }
  .lp-v {
    font-family: var(--font-num);
    font-size: 22px;
    line-height: 26px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    color: var(--ink);
  }
  .lp-v small { margin-left: 3px; font-family: var(--font-ui); font-size: 11px; font-weight: 500; color: var(--ink-3); }
  .lp-bar { height: 4px; margin-top: 5px; border-radius: 2px; background: var(--track); overflow: hidden; }
  .lp-bar i { display: block; height: 100%; width: 62%; border-radius: 2px; background: var(--accent); }
  .lp-btn {
    display: inline-flex;
    align-items: center;
    height: 20px;
    margin-top: 7px;
    padding: 0 9px;
    border-radius: 5px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 11px;
    font-weight: 600;
  }

  .lp-tags {
    position: absolute;
    right: 12px;
    top: 14px;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
  }
  .lp-pill {
    display: inline-flex;
    align-items: center;
    height: 24px;
    padding: 0 10px;
    border-radius: var(--r-pill);
    background: var(--control);
    border: 1px solid var(--hairline);
    box-shadow: var(--shadow-control);
    font-size: 11.5px;
    color: var(--ink);
    white-space: nowrap;
  }
  .lp-cap {
    position: absolute;
    right: 14px;
    bottom: 12px;
    padding: 2px 9px;
    border-radius: var(--r-pill);
    background: var(--control);
    border: 1px solid var(--hairline);
    font-size: 11px;
    color: var(--ink-2);
  }
</style>
