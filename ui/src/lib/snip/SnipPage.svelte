<script lang="ts">
  /// M14.3 面板「截图」页：最近截图历史（缩略图 / 时间 / 尺寸 / 操作）+ 贴图管理入口。
  /// 数据走 page_api（离屏 mock 用合成数据，真实 Tauri 走历史/贴图命令）。
  import { onMount } from "svelte";
  import Card from "../Card.svelte";
  import { isMockMode } from "../mock";
  import { settingsGet, settingsPatch } from "../settings/api";
  import type { Settings, OutputPreset } from "../settings/types";
  import type { HistoryView, PinView } from "./api";
  import * as backend from "./page_api";
  import {
    buildCombineRequest,
    buildRotateRequest,
    buildScaleRequest,
    combinePlan,
    toggleSelection,
    COMBINE_GAP_DEFAULT,
    COMBINE_GAP_MAX,
    COMBINE_LAYOUTS,
    SCALE_PERCENT_DEFAULT,
    SCALE_PERCENT_MAX,
    SCALE_PERCENT_MIN,
    type CombineLayout,
  } from "./outputTools";
  import {
    baseName,
    formatSnipTime,
    modeLabel,
    pinTypeLabel,
    PRESET_OPTIONS,
    presetLabel,
    previewTemplate,
    relativeSnipTime,
  } from "./page";

  let settings = $state<Settings | null>(null);
  let entries = $state<HistoryView[]>([]);
  let pins = $state<PinView[]>([]);
  let limit = $state(20);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let toast = $state("");
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let confirming = $state<string | null>(null);
  let busyId = $state<string | null>(null);
  let templateDraft = $state("");
  let mockPreview = $state<{ entry: HistoryView; sessionId: string } | null>(null);
  let pinBusy = $state(false);

  // M16.4 输出工具：多选合并 / 旋转缩放（每条操作另存新历史条目）
  let selected = $state<string[]>([]);
  let combineLayout = $state<CombineLayout>("vertical");
  let combineGap = $state(String(COMBINE_GAP_DEFAULT));
  let combineBackground = $state("");
  let combining = $state(false);
  let scaleDrafts = $state<Record<string, string>>({});

  const selectedPreset = $derived(settings?.snip.outputPreset ?? "none");
  /// 预设说明只显示当前选中项一行（全部 5 个说明仍在各自按钮 title 里），避免 520 宽下 5 列文字折三行。
  const presetDesc = $derived(
    PRESET_OPTIONS.find((option) => option.slug === selectedPreset)?.description ?? "",
  );
  const templatePreview = $derived(previewTemplate(templateDraft));
  const visiblePins = $derived(pins.length);
  const orderedIds = $derived(entries.map((entry) => entry.id));
  const combinePreview = $derived.by(() => {
    const chosen = entries.filter((entry) => selected.includes(entry.id));
    if (chosen.length === 0) return { text: "勾选至少 2 张后可合并", bad: false };
    if (chosen.length < 2) return { text: `已选 ${chosen.length} 张，再选 1 张`, bad: false };
    const gapText = combineGap.trim();
    const gap = /^\d+$/.test(gapText) ? Math.min(COMBINE_GAP_MAX, Number(gapText)) : COMBINE_GAP_DEFAULT;
    const plan = combinePlan(
      chosen.map((entry) => {
        const scale = entry.scale > 0 ? entry.scale : 1;
        return {
          w: Math.max(1, Math.round(entry.width * scale)),
          h: Math.max(1, Math.round(entry.height * scale)),
        };
      }),
      combineLayout,
      gap,
    );
    return plan.ok
      ? { text: `合并后 ${plan.value.width} × ${plan.value.height} px`, bad: false }
      : { text: plan.error, bad: true };
  });

  function notify(message: string) {
    toast = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = ""), 3200);
  }

  async function load() {
    loading = true;
    error = null;
    try {
      const [nextSettings, history, pinList] = await Promise.all([
        settingsGet(),
        backend.fetchHistory(),
        backend.fetchPins(),
      ]);
      settings = nextSettings;
      templateDraft = nextSettings.snip.namingTemplate;
      entries = history.entries;
      selected = selected.filter((id) => history.entries.some((entry) => entry.id === id));
      limit = history.limit;
      pins = pinList;
    } catch (cause) {
      error = String(cause);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
    return () => {
      if (toastTimer) clearTimeout(toastTimer);
    };
  });

  async function applyPreset(slug: string) {
    if (!settings || settings.snip.outputPreset === slug) return;
    try {
      settings = await settingsPatch({ snip: { outputPreset: slug as OutputPreset } });
      notify(`默认输出预设：${presetLabel(slug)}`);
    } catch (cause) {
      notify(`保存预设失败：${String(cause)}`);
    }
  }

  async function applyTemplate() {
    if (!settings) return;
    const next = templateDraft.trim();
    if (next === settings.snip.namingTemplate) return;
    try {
      settings = await settingsPatch({ snip: { namingTemplate: next } });
      templateDraft = settings.snip.namingTemplate;
      notify("命名模板已保存");
    } catch (cause) {
      notify(`保存命名模板失败：${String(cause)}`);
    }
  }

  async function reopen(entry: HistoryView) {
    if (!entry.originalExists) {
      notify("原图已缺失，无法重新标注");
      return;
    }
    busyId = entry.id;
    try {
      const result = await backend.reopenHistory(entry.id);
      if (isMockMode) {
        mockPreview = { entry, sessionId: result.sessionId };
      } else {
        notify("已在标注窗打开；保存后生成新条目");
      }
    } catch (cause) {
      notify(`重开失败：${String(cause)}`);
    } finally {
      busyId = null;
    }
  }

  async function copyEntry(entry: HistoryView) {
    if (!entry.exists) {
      notify("成品文件缺失，无法复制");
      return;
    }
    busyId = entry.id;
    try {
      const ok = await backend.copyHistory(entry.id);
      notify(ok ? "已复制成品图到剪贴板" : "复制失败（文件可能已缺失）");
      if (!ok) entries = await backend.fetchHistory().then((result) => result.entries);
    } catch (cause) {
      notify(`复制失败：${String(cause)}`);
    } finally {
      busyId = null;
    }
  }

  async function revealEntry(entry: HistoryView) {
    if (!entry.exists) {
      notify("成品文件缺失，无法在 Finder 显示");
      return;
    }
    try {
      const ok = await backend.revealHistory(entry.id);
      notify(ok ? "已在 Finder 显示" : "未找到成品文件");
    } catch (cause) {
      notify(`显示失败：${String(cause)}`);
    }
  }

  async function removeEntry(entry: HistoryView) {
    busyId = entry.id;
    try {
      const ok = await backend.removeHistory(entry.id);
      confirming = null;
      if (ok) {
        entries = entries.filter((item) => item.id !== entry.id);
        selected = selected.filter((id) => id !== entry.id);
        notify("已删除历史记录（成品文件保留）");
      } else {
        notify("删除失败（条目可能已不存在）");
      }
    } catch (cause) {
      notify(`删除失败：${String(cause)}`);
    } finally {
      busyId = null;
    }
  }

  function scaleDraft(id: string): string {
    return scaleDrafts[id] ?? String(SCALE_PERCENT_DEFAULT);
  }

  function togglePick(id: string) {
    selected = toggleSelection(orderedIds, selected, id);
  }

  async function refreshEntries() {
    entries = (await backend.fetchHistory()).entries;
    selected = selected.filter((id) => entries.some((entry) => entry.id === id));
  }

  async function combineSelected() {
    const built = buildCombineRequest(selected, combineLayout, combineGap, combineBackground);
    if (!built.ok) {
      notify(built.error);
      return;
    }
    combining = true;
    try {
      const result = await backend.combineHistory(
        built.value.ids,
        built.value.layout,
        built.value.gap,
        built.value.background,
      );
      await refreshEntries();
      selected = [];
      notify(`已合并为新条目（${result.pixelW} × ${result.pixelH} px）`);
    } catch (cause) {
      notify(`合并失败：${String(cause)}`);
    } finally {
      combining = false;
    }
  }

  async function rotateEntry(entry: HistoryView) {
    if (!entry.originalExists) {
      notify("原图缺失，无法旋转");
      return;
    }
    const built = buildRotateRequest(90);
    if (!built.ok) {
      notify(built.error);
      return;
    }
    busyId = entry.id;
    try {
      const result = await backend.transformHistory(entry.id, built.value, null);
      await refreshEntries();
      notify(`已旋转 ${built.value}° 并另存为新条目（${result.pixelW} × ${result.pixelH} px）`);
    } catch (cause) {
      notify(`旋转失败：${String(cause)}`);
    } finally {
      busyId = null;
    }
  }

  async function scaleEntry(entry: HistoryView) {
    if (!entry.originalExists) {
      notify("原图缺失，无法缩放");
      return;
    }
    const built = buildScaleRequest(scaleDraft(entry.id));
    if (!built.ok) {
      notify(built.error);
      return;
    }
    busyId = entry.id;
    try {
      const result = await backend.transformHistory(entry.id, null, built.value);
      await refreshEntries();
      notify(`已缩放至 ${built.value}% 并另存为新条目（${result.pixelW} × ${result.pixelH} px）`);
    } catch (cause) {
      notify(`缩放失败：${String(cause)}`);
    } finally {
      busyId = null;
    }
  }

  async function refreshPins() {
    try {
      pins = await backend.fetchPins();
    } catch (cause) {
      notify(`刷新贴图失败：${String(cause)}`);
    }
  }

  async function pinAct(pin: PinView, action: string, message: string) {
    pinBusy = true;
    try {
      const ok = await backend.pinAction(pin.id, action);
      await refreshPins();
      notify(ok ? message : "贴图操作失败（可能已关闭）");
    } catch (cause) {
      notify(`贴图操作失败：${String(cause)}`);
    } finally {
      pinBusy = false;
    }
  }

  async function allPins(hide: boolean) {
    pinBusy = true;
    try {
      if (hide) await backend.hideAllPins();
      else await backend.restorePins();
      await refreshPins();
      notify(hide ? "已隐藏全部贴图" : "已恢复显示全部贴图");
    } catch (cause) {
      notify(`操作失败：${String(cause)}`);
    } finally {
      pinBusy = false;
    }
  }
</script>

<div class="snip-page">
  <header class="snip-head">
    <div class="snip-title">
      <h2>截图</h2>
      <span class="snip-sub">最近 {limit} 张 · 可重新打开继续标注</span>
    </div>
    <div class="snip-head-actions">
      <span class="count-pill">{entries.length} / {limit}</span>
      <button type="button" class="ghost" onclick={() => void load()} disabled={loading}>刷新</button>
    </div>
  </header>

  {#if error}
    <p class="error-line">加载失败：{error}</p>
  {/if}

  <Card title="输出增强" accent="violet">
    <div class="preset-row">
      <div class="preset-grid" role="radiogroup" aria-label="默认输出增强预设">
        {#each PRESET_OPTIONS as option (option.slug)}
          <button
            type="button"
            class="preset-option"
            class:active={selectedPreset === option.slug}
            role="radio"
            aria-checked={selectedPreset === option.slug}
            disabled={!settings}
            title={option.description}
            onclick={() => void applyPreset(option.slug)}
          >
            <span class="preset-name">{option.label}</span>
          </button>
        {/each}
      </div>
      <span class="preset-desc" title={presetDesc}>{presetDesc}</span>
    </div>
    <div class="template-row">
      <label class="template-label" for="snip-naming-template">命名模板</label>
      <input
        id="snip-naming-template"
        class="template-input"
        value={templateDraft}
        spellcheck="false"
        placeholder={"Snipaste_{date}_{time}"}
        oninput={(event) => (templateDraft = (event.currentTarget as HTMLInputElement).value)}
        onchange={() => void applyTemplate()}
      />
      <span class="template-preview" title={templatePreview}>{templatePreview}</span>
    </div>
    <p class="hint-line">
      占位符 <code>{'{date}'}</code> <code>{'{time}'}</code> <code>{'{datetime}'}</code>
      <code>{'{timestamp}'}</code> <code>{'{seq}'}</code>；同秒冲突自动追加 _2。默认「无」保持原图字节不变。
    </p>
  </Card>

  <Card title="最近截图" accent="blue">
    {#if loading}
      <p class="empty-copy">正在读取历史…</p>
    {:else if entries.length === 0}
      <div class="empty">
        <div class="empty-icon" aria-hidden="true">
          <svg width="34" height="34" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.4">
            <path d="M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2" />
            <rect x="8" y="8" width="8" height="8" rx="1.5" />
          </svg>
        </div>
        <div class="empty-title">还没有截图</div>
        <div class="empty-copy">按 <kbd>⌃⇧S</kbd> 框选区域，保存后会出现在这里（最多保留 {limit} 条）。</div>
      </div>
    {:else}
      <div class="combine-bar" role="group" aria-label="多图合并">
        <div class="combine-head">
          <span class="combine-label">多选合并</span>
          <span class="count-pill">已选 {selected.length} 张</span>
          <span class="combine-hint" class:bad={combinePreview.bad}>{combinePreview.text}</span>
        </div>
        <div class="combine-row">
          <select class="combine-select" aria-label="合并布局" bind:value={combineLayout}>
            {#each COMBINE_LAYOUTS as option (option.slug)}
              <option value={option.slug}>{option.label}</option>
            {/each}
          </select>
          <label class="combine-field">
            间距
            <input
              class="combine-input gap"
              type="number"
              min="0"
              max={COMBINE_GAP_MAX}
              step="1"
              aria-label="合并间距（px）"
              value={combineGap}
              oninput={(event) => (combineGap = (event.currentTarget as HTMLInputElement).value)}
            />
            px
          </label>
          <label class="combine-field">
            背景
            <input
              class="combine-input bg"
              type="text"
              spellcheck="false"
              placeholder={settings?.snip.outputBackground ?? "#F2F2F7"}
              title="留空沿用设置 snip.outputBackground"
              aria-label="合并背景色（#RRGGBB）"
              value={combineBackground}
              oninput={(event) => (combineBackground = (event.currentTarget as HTMLInputElement).value)}
            />
          </label>
          <button
            type="button"
            class="btn primary"
            disabled={combining || selected.length < 2}
            onclick={() => void combineSelected()}
          >{combining ? "合并中…" : "合并为新条目"}</button>
        </div>
      </div>
      <ul class="history-list">
        {#each entries as entry (entry.id)}
          <li class="history-row" class:missing={!entry.exists}>
            <input
              type="checkbox"
              class="pick"
              checked={selected.includes(entry.id)}
              disabled={!entry.originalExists}
              aria-label={`选择 ${baseName(entry.outputPath)} 用于合并`}
              title={entry.originalExists ? "勾选后可合并为新条目" : "原图缺失，无法合并"}
              onchange={() => togglePick(entry.id)}
            />
            <div class="thumb-wrap">
              {#if entry.thumb}
                <img class="thumb" src={entry.thumb} alt={`截图缩略图 ${formatSnipTime(entry.createdAt)}`} />
              {:else}
                <div class="thumb thumb-empty">无缩略图</div>
              {/if}
            </div>
            <div class="meta">
              <div class="meta-top">
                <span class="file-name" title={entry.outputPath}>{baseName(entry.outputPath)}</span>
                {#if !entry.exists}<span class="tag danger">成品缺失</span>{/if}
                {#if !entry.originalExists}<span class="tag warn">原图缺失</span>{/if}
                {#if !entry.sidecarExists}<span class="tag warn">无标注文件</span>{/if}
              </div>
              <div class="meta-sub">
                <span title={formatSnipTime(entry.createdAt)}>{relativeSnipTime(entry.createdAt)} · {formatSnipTime(entry.createdAt).slice(5, 16)}</span>
                <span class="dot-sep">·</span>
                <span class="mono">{entry.pixelWidth} × {entry.pixelHeight} px</span>
                <span class="dot-sep">·</span>
                <span class="meta-val">{modeLabel(entry.mode)}</span>
                <span class="dot-sep">·</span>
                <span class="meta-val">{presetLabel(entry.preset)}</span>
                {#if entry.annotationCount > 0}
                  <span class="tag anno">{entry.annotationCount} 标注</span>
                {/if}
              </div>
            </div>
            <div class="row-tools">
              <div class="row-actions">
                {#if confirming === entry.id}
                  <span class="confirm-text">只删历史，成品保留</span>
                  <button type="button" class="btn danger" disabled={busyId === entry.id} onclick={() => void removeEntry(entry)}>确认删除</button>
                  <button type="button" class="btn" onclick={() => (confirming = null)}>取消</button>
                {:else}
                  <button
                    type="button"
                    class="btn primary"
                    disabled={busyId === entry.id || !entry.originalExists}
                    title={entry.originalExists ? "打开到标注窗，恢复原图与当时标注" : "原图缺失，无法重开"}
                    onclick={() => void reopen(entry)}
                  >继续标注</button>
                  <button type="button" class="btn" disabled={!entry.exists} title="复制成品图到剪贴板" onclick={() => void copyEntry(entry)}>复制</button>
                  <button type="button" class="btn" disabled={!entry.exists} title="在 Finder 显示成品" onclick={() => void revealEntry(entry)}>Finder</button>
                  <button type="button" class="btn quiet" title="删除这条历史（不删成品文件）" onclick={() => (confirming = entry.id)}>删除</button>
                {/if}
              </div>
              <div class="meta-tools">
                <button
                  type="button"
                  class="btn"
                  disabled={busyId === entry.id || !entry.originalExists}
                  title="顺时针旋转 90° 并另存为新条目"
                  onclick={() => void rotateEntry(entry)}
                >旋转 90°</button>
                <label class="scale-label">
                  缩放
                  <input
                    class="scale-input"
                    type="number"
                    min={SCALE_PERCENT_MIN}
                    max={SCALE_PERCENT_MAX}
                    step="10"
                    aria-label="缩放比例（%）"
                    disabled={!entry.originalExists}
                    value={scaleDraft(entry.id)}
                    oninput={(event) =>
                      (scaleDrafts = {
                        ...scaleDrafts,
                        [entry.id]: (event.currentTarget as HTMLInputElement).value,
                      })}
                  />%
                </label>
                <button
                  type="button"
                  class="btn"
                  disabled={busyId === entry.id || !entry.originalExists}
                  title="按比例缩放并另存为新条目（10–400%）"
                  onclick={() => void scaleEntry(entry)}
                >缩放另存</button>
              </div>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </Card>

  <Card title="贴图管理" accent="amber">
    <div class="pin-head-actions">
      <span class="count-pill">{visiblePins} 张</span>
      <button type="button" class="ghost" disabled={pinBusy || pins.length === 0} onclick={() => void allPins(true)}>全部隐藏</button>
      <button type="button" class="ghost" disabled={pinBusy || pins.length === 0} onclick={() => void allPins(false)}>恢复显示</button>
    </div>
    {#if pins.length === 0}
      <div class="empty compact">
        <div class="empty-title">没有贴图</div>
        <div class="empty-copy">截图后点工具条的「贴图」，或在剪贴板详情条点「贴到屏幕」（文本 / 图片 / 文件 / 颜色），贴图会悬浮在屏幕上，这里可统一显隐与关闭。</div>
      </div>
    {:else}
      <ul class="pin-list">
        {#each pins as pin (pin.id)}
          <li class="pin-row" class:is-hidden={pin.hidden}>
            <span class="pin-id">#{pin.id}</span>
            <span class="tag">{pinTypeLabel(pin.content)}</span>
            <span class="pin-geo mono">{Math.round(pin.w)} × {Math.round(pin.h)} pt</span>
            <span class="pin-pos mono">x {Math.round(pin.x)} · y {Math.round(pin.y)}</span>
            <span class="pin-alpha">透明度 {Math.round(pin.alpha * 100)}%</span>
            {#if pin.group}<span class="tag">{pin.group}</span>{/if}
            {#if pin.clickThrough}<span class="tag">点击穿透</span>{/if}
            {#if pin.hidden}<span class="tag warn">已隐藏</span>{/if}
            {#if pin.rotated > 0}<span class="tag">{pin.rotated}°</span>{/if}
            <span class="pin-actions">
              <button type="button" class="btn" disabled={pinBusy} onclick={() => void pinAct(pin, "focus", "已定位贴图")}>显示</button>
              <button type="button" class="btn" disabled={pinBusy} onclick={() => void pinAct(pin, "clickThrough", pin.clickThrough ? "已恢复鼠标交互" : "已开启点击穿透")}>{pin.clickThrough ? "找回穿透" : "穿透"}</button>
              <button type="button" class="btn quiet" disabled={pinBusy} onclick={() => void pinAct(pin, "close", "已关闭贴图")}>关闭</button>
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </Card>

  <p class="foot-note">历史原图 / 标注 sidecar 存在 <code>&lt;config_dir&gt;/yilan/snips/</code>；最多 20 条，超出自动清理最旧条目（不删你的成品文件）。</p>
</div>

{#if mockPreview}
  <div class="preview-mask" role="dialog" aria-label="历史重开预览">
    <div class="preview-card">
      <div class="preview-head">
        <strong>历史重新标注</strong>
        <span class="preview-sub">mock 预览 · 真实应用会弹出标注窗</span>
      </div>
      {#if mockPreview.entry.thumb}
        <img class="preview-image" src={mockPreview.entry.thumb} alt="重开的历史原图预览" />
      {/if}
      <div class="preview-meta">
        <span>{baseName(mockPreview.entry.outputPath)}</span>
        <span class="mono">{mockPreview.entry.width} × {mockPreview.entry.height} pt</span>
        <span>{mockPreview.entry.annotationCount} 条标注已恢复</span>
      </div>
      <p class="preview-note">session {mockPreview.sessionId} · 原图 + sidecar 标注已载入；继续编辑后保存会生成一条新历史，旧条目保留。</p>
      <div class="preview-actions">
        <button type="button" class="btn primary" onclick={() => (mockPreview = null)}>关闭预览</button>
      </div>
    </div>
  </div>
{/if}

{#if toast}
  <div class="toast" role="status">{toast}</div>
{/if}

<style>
  .snip-page { display: flex; flex-direction: column; gap: 0; }

  /* Card.svelte 在截图页的节奏：8px 间隔、10px 内边距、13px 卡片标题。 */
  .snip-page :global(.card) {
    margin-bottom: 8px;
    padding: 8px 10px 9px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    background: var(--card);
    box-shadow: inset 0 0.5px 0 var(--card-highlight);
  }

  .snip-page :global(.card-head) { margin-bottom: 5px; }
  .snip-page :global(.card-title) { font-size: 13px; font-weight: 600; gap: 6px; }

  /* 页头：17px 标题 + 11.5px meta + 26px 刷新，与剪贴板页同一条节奏。 */
  .snip-head { display: flex; align-items: center; gap: 8px; min-height: 36px; padding: 4px 2px 8px; }
  .snip-title { display: flex; align-items: baseline; gap: 8px; min-width: 0; }
  .snip-title h2 { margin: 0; font-size: 17px; font-weight: 700; letter-spacing: -0.01em; line-height: 22px; white-space: nowrap; }
  .snip-sub { font-size: 11.5px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .snip-head-actions { margin-left: auto; display: flex; align-items: center; gap: 6px; flex: 0 0 auto; }

  .count-pill {
    font-size: 11.5px;
    line-height: 18px;
    font-variant-numeric: tabular-nums;
    color: var(--ink-2);
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--fill);
    white-space: nowrap;
  }

  .ghost {
    appearance: none;
    height: 26px;
    border: 1px solid var(--hairline);
    background: var(--control);
    box-shadow: var(--control-highlight), var(--shadow-control);
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    line-height: 24px;
    padding: 0 10px;
    border-radius: var(--r-control);
    cursor: pointer;
    white-space: nowrap;
    transition: color var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease);
  }

  .ghost:hover:not(:disabled) { color: var(--ink); border-color: var(--hairline-strong); }
  .ghost:disabled { opacity: 0.45; cursor: default; }
  .ghost:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent); outline-offset: 1px; }
  .error-line { margin: 0 4px 8px; font-size: 12px; color: var(--danger); }

  /* 输出增强：5 个预设压成一条 macOS 分段控件，右侧只显示当前项说明（其余说明在各按钮 title）。 */
  .preset-row { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .preset-grid {
    flex: 0 0 auto;
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border-radius: 9px;
    background: var(--fill);
    box-shadow: inset 0 0.5px 0 color-mix(in srgb, var(--ink) 7%, transparent);
  }

  .preset-option {
    appearance: none;
    height: 24px;
    padding: 0 8px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    line-height: 24px;
    cursor: pointer;
    white-space: nowrap;
    transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
  }

  .preset-option:hover:not(:disabled) { color: var(--ink); }
  .preset-option.active {
    background: var(--control);
    color: var(--ink);
    font-weight: 600;
    box-shadow: var(--control-highlight), var(--shadow-control);
  }
  .preset-option:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent); outline-offset: 1px; }
  .preset-option:disabled { opacity: 0.55; cursor: default; }
  .preset-name { font-size: 12px; font-weight: inherit; color: inherit; }
  .preset-desc { flex: 1 1 auto; min-width: 0; font-size: 11.5px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .template-row { display: flex; align-items: center; gap: 8px; margin-top: 6px; min-width: 0; }
  .template-label { flex: 0 0 auto; font-size: 11.5px; color: var(--ink-2); white-space: nowrap; }
  .template-input {
    flex: 0 1 190px;
    min-width: 0;
    height: 28px;
    padding: 0 8px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    outline: none;
  }
  .template-input:focus { border-color: var(--accent); box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 14%, transparent); }
  .template-preview { flex: 1 1 auto; min-width: 0; font-size: 11px; color: var(--ink-3); font-family: var(--font-mono); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .hint-line { margin: 6px 0 0; font-size: 11.5px; line-height: 1.55; color: var(--ink-3); }
  .hint-line code, .foot-note code, .empty-copy kbd {
    font-family: var(--font-mono);
    font-size: 11px;
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--fill);
    color: var(--ink-2);
  }

  /* 多选合并：两行控制带（title+hint / 控件），去掉内层描边框。 */
  .combine-bar {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0 0 4px;
    padding: 0 0 8px;
    border-bottom: 1px solid var(--hairline);
    font-size: 11.5px;
    color: var(--ink-2);
  }
  .combine-head { display: flex; align-items: center; gap: 6px; min-width: 0; min-height: 20px; }
  .combine-label { font-size: 12px; font-weight: 600; color: var(--ink); white-space: nowrap; }
  .combine-hint { margin-left: auto; font-size: 11.5px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .combine-hint.bad { color: var(--danger); }
  .combine-row { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .combine-field { display: inline-flex; align-items: center; gap: 4px; font-size: 11.5px; color: var(--ink-3); white-space: nowrap; }
  .combine-select, .combine-input {
    height: 26px;
    font: inherit;
    font-size: 12px;
    padding: 0 6px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    color: var(--ink);
    outline: none;
  }
  .combine-select:focus, .combine-input:focus, .scale-input:focus { border-color: var(--accent); box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 12%, transparent); }
  .combine-input.gap { width: 54px; }
  .combine-input.bg { width: 86px; font-family: var(--font-mono); }

  /* 历史列表：融合成一张卡（行间 hairline），每条两行：名称/元信息 + 操作/工具。 */
  .history-list, .pin-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  .history-row {
    display: grid;
    grid-template-columns: 16px 56px minmax(0, 1fr);
    column-gap: 7px;
    row-gap: 5px;
    align-items: center;
    padding: 6px 2px;
  }
  .history-row + .history-row { border-top: 1px solid var(--hairline); }
  .history-row.missing { opacity: 0.72; }
  .pick { grid-column: 1; width: 15px; height: 15px; margin: 0; accent-color: var(--accent); cursor: pointer; }
  .pick:disabled { cursor: default; opacity: 0.4; }
  .thumb-wrap { grid-column: 2; position: relative; flex: 0 0 auto; width: 56px; height: 38px; }
  .thumb {
    width: 56px;
    height: 38px;
    object-fit: cover;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    display: block;
    background: var(--fill);
  }
  .thumb-empty { display: flex; align-items: center; justify-content: center; font-size: 11px; color: var(--ink-3); }
  .meta { grid-column: 3; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .meta-top { display: flex; align-items: center; flex-wrap: wrap; gap: 4px; min-width: 0; }
  .file-name { font-size: 12.5px; font-weight: 600; color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .meta-sub { display: flex; align-items: center; flex-wrap: wrap; gap: 4px; font-size: 11.5px; line-height: 16px; color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .meta-val { color: var(--ink-2); }
  .dot-sep { color: var(--ink-3); }
  .mono { font-family: var(--font-mono); font-size: 11px; font-variant-numeric: tabular-nums; }
  .tag { font-size: 11px; line-height: 16px; padding: 0 5px; border-radius: 4px; background: var(--fill); color: var(--ink-2); white-space: nowrap; }
  .tag.warn { background: var(--warning-tint); color: var(--warning); }
  .tag.danger { background: var(--danger-tint); color: var(--danger); }
  .tag.anno { background: var(--accent-tint); color: var(--accent-ink); font-weight: 500; }

  .row-tools { grid-column: 1 / -1; display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
  .row-actions { display: flex; align-items: center; gap: 4px; }
  .meta-tools { display: flex; align-items: center; gap: 4px; margin-left: auto; }
  .scale-label { display: inline-flex; align-items: center; gap: 3px; font-size: 11.5px; color: var(--ink-3); white-space: nowrap; }
  .scale-input {
    width: 46px;
    height: 24px;
    font: inherit;
    font-size: 12px;
    padding: 0 4px;
    border: 1px solid var(--hairline);
    border-radius: 6px;
    background: var(--control);
    color: var(--ink);
    outline: none;
  }
  .scale-input:disabled { opacity: 0.45; }
  .confirm-text { font-size: 11.5px; color: var(--ink-3); margin-right: 2px; white-space: nowrap; }

  .btn {
    appearance: none;
    height: 26px;
    border: 1px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    line-height: 24px;
    padding: 0 8px;
    border-radius: var(--r-control);
    cursor: pointer;
    white-space: nowrap;
    transition: color var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease), background var(--dur-fast) var(--ease);
  }
  .btn:hover:not(:disabled) { border-color: var(--hairline-strong); color: var(--ink); }
  .btn:disabled { opacity: 0.4; cursor: default; }
  .btn:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent); outline-offset: 1px; }
  .btn.primary { background: var(--accent); border-color: transparent; color: var(--on-accent); font-weight: 600; box-shadow: var(--shadow-control); }
  .btn.primary:hover:not(:disabled) { background: var(--accent-hover); color: var(--on-accent); border-color: transparent; }
  .btn.danger { background: var(--danger-fill); border-color: transparent; color: var(--on-accent); font-weight: 600; }
  /* 列表每行都有一个「继续标注」：用 accent 淡底（tint）而不是 6 个实心蓝块抢视觉。 */
  .history-row .btn.primary { background: var(--accent-tint); color: var(--accent-ink); border-color: transparent; box-shadow: none; }
  .history-row .btn.primary:hover:not(:disabled) { background: color-mix(in srgb, var(--accent) 20%, transparent); color: var(--accent-ink); border-color: transparent; }
  .btn.quiet { color: var(--ink-3); background: transparent; }
  .btn.quiet:hover:not(:disabled) { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 35%, var(--hairline)); }

  .empty { display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 22px 12px; text-align: center; }
  .empty.compact { padding: 12px 10px; }
  .empty-icon { color: var(--ink-3); opacity: 0.8; }
  .empty-title { font-size: 13px; font-weight: 600; color: var(--ink-2); }
  .empty-copy { margin: 0; font-size: 11.5px; color: var(--ink-3); line-height: 1.6; }

  .pin-head-actions { display: flex; align-items: center; gap: 6px; margin-bottom: 6px; }
  .pin-list { gap: 0; }
  .pin-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    padding: 6px 2px;
    font-size: 11.5px;
    color: var(--ink-2);
  }
  .pin-row + .pin-row { border-top: 1px solid var(--hairline); }
  .pin-row.is-hidden { opacity: 0.66; }
  .pin-id { font-weight: 700; color: var(--ink); font-size: 12px; font-variant-numeric: tabular-nums; }
  .pin-actions { margin-left: auto; display: flex; gap: 4px; }
  .foot-note { margin: 2px 4px 0; font-size: 11.5px; line-height: 1.6; color: var(--ink-3); }

  .preview-mask {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--scrim);
    padding: 18px;
  }
  .preview-card {
    width: min(520px, 100%);
    max-height: 90vh;
    overflow: auto;
    background: linear-gradient(var(--raised), var(--raised)), var(--raised);
    color: var(--ink);
    border-radius: var(--r-card);
    padding: 14px 16px 12px;
    box-shadow: var(--shadow-pop);
    border: 1px solid var(--hairline);
  }
  .preview-head { display: flex; align-items: baseline; justify-content: space-between; gap: 10px; margin-bottom: 8px; }
  .preview-sub { font-size: 11.5px; color: var(--ink-3); }
  .preview-image { width: 100%; max-height: 300px; object-fit: contain; border-radius: 8px; border: 1px solid var(--hairline); background: var(--fill); display: block; }
  .preview-meta { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-top: 8px; font-size: 12px; color: var(--ink-2); }
  .preview-note { margin: 6px 0 10px; font-size: 11.5px; line-height: 1.6; color: var(--ink-3); }
  .preview-actions { display: flex; justify-content: flex-end; }

  .toast {
    position: fixed;
    left: 50%;
    bottom: 18px;
    transform: translateX(-50%);
    z-index: 80;
    background: var(--raised);
    color: var(--ink);
    border: 1px solid var(--hairline);
    font-size: 12px;
    padding: 6px 14px;
    border-radius: 999px;
    box-shadow: var(--shadow-pop);
    pointer-events: none;
    max-width: 90vw;
    text-align: center;
  }
</style>
