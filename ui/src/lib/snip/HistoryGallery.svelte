<script lang="ts">
  /** 截图历史浮层（原型 15-history-gallery）：模板/类名沿用 .rd-snip 原型域。 */
  import { onMount, tick } from "svelte";
  import { isMockMode } from "../mock";
  import { settingsGet, settingsPatch } from "../settings/api";
  import type { Settings, OutputPreset } from "../settings/types";
  import { beginSnip, closeSnipSheet, type HistoryView, type PinView } from "./api";
  import * as backend from "./page_api";
  import {
    buildCombineRequest,
    combinePlan,
    toggleSelection,
    COMBINE_GAP_DEFAULT,
    COMBINE_GAP_MAX,
    COMBINE_LAYOUTS,
    type CombineLayout,
  } from "./outputTools";
  import { baseName, modeLabel, presetLabel, previewTemplate, relativeSnipTime, PRESET_OPTIONS } from "./page";
  import { mockDesktopImage } from "./devmock";

  interface Props {
    /** dev mock 原型直达：显示模拟桌面并按原型绝对位置摆放浮层窗口。 */
    demo?: boolean;
  }
  let { demo = false }: Props = $props();
  /** 原型 15-history-gallery 锚点（仅 dev demo 输出，供 prototype-parity 对表）。 */
  const A = $derived(
    demo
      ? { root: "hg-root", desk: "hg-desk", veil: "hg-veil", win: "hg-win", head: "hg-head", body: "hg-body", foot: "hg-foot", menu: "hg-menu", reopen: "hg-reopen", toast: "hg-toast" }
      : null,
  );

  let settings = $state<Settings | null>(null);
  let entries = $state<HistoryView[]>([]);
  let pins = $state<PinView[]>([]);
  let limit = $state(20);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let toast = $state("");
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let templateDraft = $state("");
  let selected = $state<string[]>([]);
  let activeId = $state<string | null>(null);
  let combineLayout = $state<CombineLayout>("vertical");
  let combineGap = $state(String(COMBINE_GAP_DEFAULT));
  let combineBg = $state("#F2F2F7");
  let combineOpen = $state(false);
  let combining = $state(false);
  let busyId = $state<string | null>(null);
  let menuId = $state<string | null>(null);
  let confirmDelete = $state(false);
  let scaleDrafts = $state<Record<string, string>>({});
  let menuPos = $state({ left: 0, top: 0 });
  let rootEl: HTMLDivElement | undefined = $state();
  let listEl: HTMLUListElement | undefined = $state();
  let menuEl: HTMLDivElement | undefined = $state();
  let menuTriggerEl: HTMLElement | null = null;
  interface PendingDelete {
    entry: HistoryView;
    index: number;
    timer: ReturnType<typeof setTimeout> | undefined;
  }
  /** M23 B10：删除先本地移除，UNDO_DELETE_MS 后才真正删记录（⌘Z 可撤销）。 */
  let pendingDelete: PendingDelete | null = null;
  const UNDO_DELETE_MS = 8000;
  /** 当前 toast 是否仍在承诺某条待删记录的「⌘Z 撤销」；落库 / 关闭 / 新删除时同步更新文案。 */
  let toastUndoDeleteId: string | null = null;

  function notify(message: string, duration = 3200) {
    toast = message;
    toastUndoDeleteId = null;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = ""), duration);
  }

  function deleteNotice(entry: HistoryView, undoable: boolean): string {
    const base = `已删除历史记录（成品文件保留）：${baseName(entry.outputPath)}`;
    return undoable ? `${base} · ⌘Z 撤销` : base;
  }

  const selectedPreset = $derived(settings?.snip.outputPreset ?? "none");
  const presetDesc = $derived.by(() => {
    const option = PRESET_OPTIONS.find((item) => item.slug === selectedPreset);
    if (!option) return "";
    return selectedPreset === "none" ? `${option.description}（默认「无」保持原图字节不变）` : `${option.description} · 新截图保存时自动合成`;
  });
  const templatePreview = $derived(previewTemplate(templateDraft || "Snipaste_{date}_{time}"));
  const throughCount = $derived(pins.filter((pin) => pin.clickThrough).length);
  const orderedIds = $derived(entries.map((entry) => entry.id));
  const empty = $derived(!loading && !error && entries.length === 0);
  const chosen = $derived(entries.filter((entry) => selected.includes(entry.id)));
  const combinePlanResult = $derived.by(() => {
    if (chosen.length < 2) return null;
    const gapText = combineGap.trim();
    const gap = /^\d+$/.test(gapText) ? Math.min(COMBINE_GAP_MAX, Number(gapText)) : 0;
    const plan = combinePlan(
      chosen.map((entry) => {
        const factor = entry.scale > 0 ? entry.scale : 1;
        return { w: Math.max(1, Math.round(entry.width * factor)), h: Math.max(1, Math.round(entry.height * factor)) };
      }),
      combineLayout,
      gap,
    );
    return plan.ok ? { w: plan.value.width, h: plan.value.height, gap } : null;
  });
  const combineHint = $derived.by(() => {
    if (chosen.length < 2) return chosen.length === 1 ? "已选 1 张 · 再勾选 1 张后可合并" : "勾选至少 2 张后可合并";
    const plan = combinePlanResult;
    if (!plan) return "勾选至少 2 张后可合并";
    const label = COMBINE_LAYOUTS.find((item) => item.slug === combineLayout)?.label ?? "竖排";
    return `合并后 ${plan.w} × ${plan.h} px（${label} · 间距 ${plan.gap} px · 背景 ${combineBg}）`;
  });
  const combineExpanded = $derived(combineOpen || selected.length >= 2);
  const menuEntry = $derived(entries.find((entry) => entry.id === menuId) ?? null);

  function scaleDraft(id: string): string {
    return scaleDrafts[id] ?? "100";
  }

  async function load() {
    loading = true;
    error = null;
    try {
      const [nextSettings, history, pinList] = await Promise.all([settingsGet(), backend.fetchHistory(), backend.fetchPins()]);
      settings = nextSettings;
      templateDraft = nextSettings.snip.namingTemplate || "Snipaste_{date}_{time}";
      entries = history.entries;
      selected = selected.filter((id) => history.entries.some((entry) => entry.id === id));
      if (!activeId || !history.entries.some((entry) => entry.id === activeId)) {
        activeId = history.entries[0]?.id ?? null;
      }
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
      // 卸载时浮层与 toast 一起消失（不再承诺 ⌘Z）；仍未落库的待删记录立即提交。
      const pending = pendingDelete;
      pendingDelete = null;
      if (pending) {
        if (pending.timer) clearTimeout(pending.timer);
        void backend.removeHistory(pending.entry.id).catch((cause) => console.warn("删除历史记录失败", cause));
      }
    };
  });

  async function closeSheet() {
    // M23 B10：关浮层后 ⌘Z 不再可达——先把待删记录落库，并把 toast 同步改成不再承诺撤销的文案。
    const pending = takePendingDelete();
    if (pending) await commitDeletedRecord(pending, true);
    if (demo) return;
    try {
      await closeSnipSheet("history");
    } catch (cause) {
      console.warn("关闭截图历史浮层失败", cause);
    }
  }

  async function applyPreset(slug: string) {
    if (!settings || settings.snip.outputPreset === slug) return;
    try {
      settings = await settingsPatch({ snip: { outputPreset: slug as OutputPreset } });
      notify(`默认输出增强已设为：${presetLabel(slug)}`);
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
      notify(`命名模板已保存：${templatePreview}`);
    } catch (cause) {
      notify(`保存命名模板失败：${String(cause)}`);
    }
  }

  async function startDelayed(seconds: number) {
    try {
      await beginSnip(seconds * 1000, "region");
      notify(`延时 ${seconds} 秒截图已启动 · ${seconds} 秒后进入选区（面板会先收起）`);
    } catch (cause) {
      notify(`延时截图启动失败：${String(cause)}`);
    }
  }

  async function captureRegion() {
    if (isMockMode) {
      notify("按 ⌃⇧S 开始框选区域 · 保存后会出现在这里");
      return;
    }
    try {
      await beginSnip(0, "region");
    } catch (cause) {
      notify(`截取区域启动失败：${String(cause)}`);
    }
  }

  async function reopen(entry: HistoryView) {
    if (!entry.originalExists) {
      notify("原图缺失，无法重新标注");
      return;
    }
    busyId = entry.id;
    try {
      await backend.reopenHistory(entry.id);
      notify("已在标注窗打开；保存后生成新条目");
    } catch (cause) {
      notify(`重开失败：${String(cause)}`);
    } finally {
      busyId = null;
    }
  }

  function togglePick(entry: HistoryView) {
    if (!entry.originalExists) {
      notify("原图缺失，无法用于合并");
      return;
    }
    selected = toggleSelection(orderedIds, selected, entry.id);
    activeId = entry.id;
    notify(selected.includes(entry.id) ? `已勾选 ${baseName(entry.outputPath)} · 已选 ${selected.length} 张` : `已取消勾选 · 已选 ${selected.length} 张`);
  }

  async function refreshEntries() {
    entries = (await backend.fetchHistory()).entries;
    selected = selected.filter((id) => entries.some((entry) => entry.id === id));
  }

  async function combineSelected() {
    if (chosen.length < 2) {
      notify("勾选至少 2 张后可合并");
      return;
    }
    const built = buildCombineRequest(selected, combineLayout, combineGap, combineBg);
    if (!built.ok) {
      notify(built.error);
      return;
    }
    combining = true;
    try {
      const result = await backend.combineHistory(built.value.ids, built.value.layout, built.value.gap, built.value.background);
      await refreshEntries();
      selected = [];
      combineOpen = false;
      activeId = entries[0]?.id ?? null;
      notify(`已合并为新条目（${result.pixelW} × ${result.pixelH} px）`);
    } catch (cause) {
      notify(`合并失败：${String(cause)}`);
    } finally {
      combining = false;
    }
  }

  function openMenu(entry: HistoryView, event: MouseEvent) {
    if (menuId === entry.id) {
      closeMenu();
      return;
    }
    const trigger = event.currentTarget as HTMLElement | null;
    const root = rootEl?.getBoundingClientRect();
    if (trigger && root) {
      const rect = trigger.getBoundingClientRect();
      const width = 248;
      const height = confirmDelete ? 150 : 320;
      const x = Math.max(8, Math.min((rootEl?.clientWidth ?? 1280) - width - 8, rect.right - root.left - width));
      const y = Math.max(8, Math.min((rootEl?.clientHeight ?? 800) - height - 8, rect.bottom - root.top + 4));
      menuPos = { left: x, top: y };
    }
    menuId = entry.id;
    activeId = entry.id;
    confirmDelete = false;
    scaleDrafts[entry.id] = scaleDrafts[entry.id] ?? "100";
    menuTriggerEl = trigger;
    void focusFirstMenuItem();
  }

  function closeMenu() {
    menuId = null;
    confirmDelete = false;
    const trigger = menuTriggerEl;
    menuTriggerEl = null;
    // M23 B10：Esc 关行菜单后把焦点还给触发它的 ⋯ 按钮（行已删除则回到列表）。
    if (trigger && trigger.isConnected) trigger.focus({ preventScroll: true });
    else listEl?.focus({ preventScroll: true });
  }

  function enabledMenuItems(): HTMLElement[] {
    return Array.from(
      menuEl?.querySelectorAll<HTMLElement>(".hg-menu-item:not(:disabled), .hg-menu-confirm .btn:not(:disabled)") ?? [],
    );
  }

  async function focusFirstMenuItem() {
    await tick();
    enabledMenuItems()[0]?.focus({ preventScroll: true });
  }

  function moveMenuFocus(delta: number) {
    const items = enabledMenuItems();
    if (items.length === 0) return;
    const current = items.indexOf(document.activeElement as HTMLElement);
    const next =
      delta > 0
        ? current < 0 || current === items.length - 1
          ? 0
          : current + 1
        : current <= 0
          ? items.length - 1
          : current - 1;
    items[next].focus({ preventScroll: true });
  }

  function activeEntry(): HistoryView | null {
    return entries.find((entry) => entry.id === activeId) ?? entries[0] ?? null;
  }

  function moveActive(delta: number) {
    if (entries.length === 0) return;
    const current = entries.findIndex((entry) => entry.id === activeId);
    const base = current < 0 ? 0 : current;
    const next = Math.max(0, Math.min(entries.length - 1, base + delta));
    activeId = entries[next].id;
    // 焦点留在列表容器上：下一次 Enter 走「继续标注」而不是触发某一行的按钮。
    listEl?.focus({ preventScroll: true });
  }

  async function copyEntry(entry: HistoryView) {
    if (!entry.exists) {
      notify("成品文件缺失，无法复制");
      return;
    }
    try {
      const ok = await backend.copyHistory(entry.id);
      notify(ok ? `已复制成品图到剪贴板，可直接粘贴：${baseName(entry.outputPath)}` : "复制失败（文件可能已缺失）");
    } catch (cause) {
      notify(`复制失败：${String(cause)}`);
    }
    closeMenu();
  }

  async function revealEntry(entry: HistoryView) {
    if (!entry.exists) {
      notify("成品文件缺失，无法在 Finder 显示");
      return;
    }
    try {
      const ok = await backend.revealHistory(entry.id);
      notify(ok ? `已在 Finder 显示：${baseName(entry.outputPath)}` : "未找到成品文件");
    } catch (cause) {
      notify(`显示失败：${String(cause)}`);
    }
    closeMenu();
  }

  /** 取出并清理待删记录（清定时器），返回快照。 */
  function takePendingDelete(): PendingDelete | null {
    const pending = pendingDelete;
    pendingDelete = null;
    if (pending?.timer) clearTimeout(pending.timer);
    return pending;
  }

  /**
   * 真正落库删除记录（成品文件保留）。announce=true 时：若 toast 仍承诺该条目的 ⌘Z，
   * 成功后同步改成不再承诺撤销的文案；失败回滚本地列表并提示。
   */
  async function commitDeletedRecord(pending: PendingDelete, announce: boolean) {
    try {
      const ok = await backend.removeHistory(pending.entry.id);
      if (!ok) {
        if (announce && toastUndoDeleteId === pending.entry.id) {
          toastUndoDeleteId = null;
          notify("删除失败（条目可能已不存在）");
        }
        return;
      }
      if (announce && toastUndoDeleteId === pending.entry.id) {
        toastUndoDeleteId = null;
        notify(deleteNotice(pending.entry, false), 2600);
      }
    } catch (cause) {
      const at = Math.min(pending.index, entries.length);
      if (!entries.some((item) => item.id === pending.entry.id)) {
        entries = [...entries.slice(0, at), pending.entry, ...entries.slice(at)];
      }
      if (toastUndoDeleteId === pending.entry.id) toastUndoDeleteId = null;
      if (announce) notify(`删除失败：${String(cause)}`);
      else console.warn("删除历史记录失败", cause);
    }
  }

  /** 撤销窗口到期：落库并把 toast 的「⌘Z 撤销」承诺同步去掉。 */
  async function commitPendingDelete() {
    const pending = takePendingDelete();
    if (!pending) return;
    await commitDeletedRecord(pending, true);
  }

  /** 删除后把焦点落在列表（空态回退关闭按钮），不落 BODY。 */
  function focusAfterDelete() {
    void tick().then(() => {
      const target = listEl ?? rootEl?.querySelector<HTMLElement>(".sheet-close");
      target?.focus({ preventScroll: true });
    });
  }

  /** M23 B10：Delete/⌫ 删除选中行（只删记录、成品保留；⌘Z 或撤销窗口内可恢复）。 */
  function deleteEntry(entry: HistoryView) {
    const index = entries.findIndex((item) => item.id === entry.id);
    if (index < 0) return;
    // 上一条待删记录立即落库（不再可撤销）；新删除接管 toast 的撤销承诺。
    const previous = takePendingDelete();
    if (previous) void commitDeletedRecord(previous, false);
    entries = entries.filter((item) => item.id !== entry.id);
    selected = selected.filter((id) => id !== entry.id);
    if (activeId === entry.id) activeId = entries[Math.min(index, entries.length - 1)]?.id ?? null;
    if (menuId === entry.id) closeMenu();
    const timer = setTimeout(() => void commitPendingDelete(), UNDO_DELETE_MS);
    pendingDelete = { entry, index, timer };
    notify(deleteNotice(entry, true), UNDO_DELETE_MS);
    toastUndoDeleteId = entry.id;
    focusAfterDelete();
  }

  function undoDelete() {
    const pending = takePendingDelete();
    if (!pending) {
      notify("没有可撤销的删除");
      return;
    }
    const at = Math.min(pending.index, entries.length);
    entries = [...entries.slice(0, at), pending.entry, ...entries.slice(at)];
    activeId = pending.entry.id;
    notify(`已撤销删除 · 恢复：${baseName(pending.entry.outputPath)}`);
  }

  async function rotateEntry(entry: HistoryView) {
    if (!entry.originalExists) {
      notify("原图缺失，无法旋转");
      return;
    }
    try {
      const result = await backend.transformHistory(entry.id, 90, null);
      await refreshEntries();
      activeId = entries[0]?.id ?? null;
      closeMenu();
      notify(`已旋转 90° 并另存为新条目（${result.pixelW} × ${result.pixelH} px）`);
    } catch (cause) {
      notify(`旋转失败：${String(cause)}`);
    }
  }

  async function scaleEntry(entry: HistoryView) {
    if (!entry.originalExists) {
      notify("原图缺失，无法缩放");
      return;
    }
    const raw = Number.parseInt(scaleDraft(entry.id), 10);
    const value = Math.max(10, Math.min(400, Number.isFinite(raw) ? raw : 100));
    try {
      const result = await backend.transformHistory(entry.id, null, value);
      await refreshEntries();
      activeId = entries[0]?.id ?? null;
      closeMenu();
      notify(`已缩放至 ${value}% 并另存为新条目（${result.pixelW} × ${result.pixelH} px）`);
    } catch (cause) {
      notify(`缩放失败：${String(cause)}`);
    }
  }

  async function openPins() {
    try {
      const { openSnipSheet } = await import("./api");
      await openSnipSheet("pin-manager");
    } catch (cause) {
      notify(`打开贴图管理失败：${String(cause)}`);
    }
  }

  function onKeydown(event: KeyboardEvent) {
    const meta = event.metaKey || event.ctrlKey;
    const key = event.key.toLowerCase();
    // M23 B10：Esc 逐层——先关行菜单并把焦点还给 ⋯ 按钮，再 Esc 才关浮层。
    if (event.key === "Escape") {
      event.preventDefault();
      if (menuId) {
        closeMenu();
        return;
      }
      void closeSheet();
      return;
    }
    if (menuId) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        moveMenuFocus(event.key === "ArrowDown" ? 1 : -1);
      }
      // Enter 由聚焦的菜单项原生触发 click；其它键不穿透到列表。
      return;
    }
    const target = event.target as HTMLElement | null;
    if (target && (target.tagName === "INPUT" || target.tagName === "SELECT" || target.tagName === "TEXTAREA")) return;
    const entry = activeEntry();
    if (meta && key === "c") {
      event.preventDefault();
      if (entry) void copyEntry(entry);
      return;
    }
    if (meta && key === "f") {
      event.preventDefault();
      if (entry) void revealEntry(entry);
      return;
    }
    if (meta && key === "z") {
      event.preventDefault();
      undoDelete();
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      moveActive(event.key === "ArrowDown" ? 1 : -1);
      return;
    }
    if (event.key === "Enter") {
      // 焦点在按钮 / 链接等控件上时让控件自己处理（如「继续标注」原生 click、⋯ 打开菜单）。
      if (target?.closest("button, a")) return;
      event.preventDefault();
      if (entry) void reopen(entry);
      return;
    }
    if (event.key === "Delete" || event.key === "Backspace") {
      event.preventDefault();
      if (entry) deleteEntry(entry);
    }
  }
</script>

<svelte:window
  onkeydown={onKeydown}
  onpointerdown={(event) => {
    if (!menuId) return;
    const target = event.target as HTMLElement | null;
    if (target && (target.closest(".hg-menu") || target.closest("[data-more]"))) return;
    closeMenu();
  }}
/>

<div class={`rd rd-snip snip-free ${demo ? "" : "snip-sheet-live"}`} bind:this={rootEl} data-od-id={A?.root}>
  {#if demo}
    <div class="snip-desk" data-od-id={A?.desk} aria-hidden="true">
      <img class="snip-backdrop" src={mockDesktopImage()} alt="" />
    </div>
    <div class="sheet-veil" data-veil data-od-id={A?.veil}></div>
  {/if}
  <div class="sheet-win hg-win" role="dialog" aria-label="截图历史" data-od-id={A?.win} style={demo ? "left:70px;top:52px;width:1140px;height:660px" : ""}>
    <header class="sheet-head" data-od-id={A?.head}>
      <div class="sheet-title">
        <h2>截图历史</h2>
        <span class="sheet-sub">最近 {limit} 张 · 可重新打开继续标注</span>
      </div>
      <span class="sheet-pill accent">{entries.length} / {limit}</span>
      <span class="sheet-spring"></span>
      <button type="button" class="sheet-close" aria-label="关闭截图历史" title="关闭（Esc）" onclick={() => void closeSheet()}>×</button>
    </header>
    <div class="hg-body" data-od-id={A?.body}>
      <section class="hg-main">
        {#if !empty}
          <div class="hg-bar">
            <button type="button" class="hg-combine-toggle" aria-expanded={combineExpanded} aria-controls="hg-combine" onclick={() => { if (selected.length >= 2) { notify(`已选 ${selected.length} 张 · 选择布局后点击「合并为新条目」`); return; } combineOpen = !combineOpen; }}>
              <span>多选合并</span>
              {#if selected.length > 0}<span class="count-pill">已选 {selected.length} 张</span>{/if}
              <svg class="chev" viewBox="0 0 10 10" aria-hidden="true"><path d="M2 3.5 5 6.5 8 3.5" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" /></svg>
            </button>
            <span class="hg-hint">{selected.length < 2 ? "勾选至少 2 张后可合并" : combineHint}</span>
          </div>
          {#if combineExpanded}
            <div class="hg-combine" id="hg-combine" role="group" aria-label="多图合并">
              <div class="hg-combine-row">
                <select class="hg-select" bind:value={combineLayout} aria-label="合并布局">
                  {#each COMBINE_LAYOUTS as item (item.slug)}<option value={item.slug}>{item.label}</option>{/each}
                </select>
                <label class="hg-field">间距 <input class="hg-input gap" type="number" min="0" max="200" step="1" bind:value={combineGap} aria-label="合并间距（px）" /> px</label>
                <label class="hg-field">背景 <input class="hg-input bg" type="text" spellcheck="false" bind:value={combineBg} aria-label="合并背景色（#RRGGBB）" /></label>
                <button type="button" class="btn primary" disabled={chosen.length < 2 || combining} onclick={() => void combineSelected()}>{combining ? "合并中…" : "合并为新条目"}</button>
              </div>
              <div class="hg-plan"><b>{combineHint}</b></div>
            </div>
          {/if}
        {/if}

        {#if loading}
          <div class="hg-empty"><div class="et">正在读取历史…</div></div>
        {:else if error}
          <div class="hg-empty">
            <div class="et">历史读取失败</div>
            <p class="ec">{error}</p>
            <button type="button" class="btn primary" onclick={() => void load()}>重试</button>
          </div>
        {:else if empty}
          <div class="hg-empty">
            <span class="ei">
              <svg width="40" height="40" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2" /><rect x="8" y="8" width="8" height="8" rx="1.5" /></svg>
            </span>
            <div class="et">还没有截图</div>
            <p class="ec">按 <kbd>⌃⇧S</kbd> 框选区域，保存后会出现在这里（最多保留 20 条）。也可以按 <kbd>⌃⇧W</kbd> 截窗口、<kbd>⌃⇧L</kbd> 滚动长截图。</p>
            <button type="button" class="btn primary" onclick={() => void captureRegion()}>截取区域</button>
          </div>
        {:else}
          <ul class="hg-list" role="list" tabindex="-1" bind:this={listEl} aria-label="截图历史列表">
            {#each entries as entry, index (entry.id)}
              {@const name = baseName(entry.outputPath)}
              {@const missing = !entry.originalExists ? "原图缺失" : !entry.exists ? "成品缺失" : !entry.sidecarExists ? "无标注文件" : ""}
              <li class={`hg-row${entry.id === activeId ? " is-active" : ""}${selected.includes(entry.id) ? " is-picked" : ""}${missing ? " is-missing" : ""}`}>
                <button type="button" class="hg-pick" role="checkbox" aria-checked={selected.includes(entry.id)} aria-label={`选择 ${name} 用于合并`} title={!entry.originalExists ? "原图缺失，无法合并" : "勾选后可合并为新条目"} disabled={!entry.originalExists} onclick={() => togglePick(entry)}><i></i></button>
                <span
                  class={`hg-thumb t${index % 6}${entry.pixelHeight > entry.pixelWidth * 1.8 ? " tall" : ""}`}
                  style={entry.thumb ? `background-image:url(${entry.thumb});background-size:cover;background-position:center` : ""}
                >{#if !entry.thumb}<i></i>{/if}</span>
                <div class="hg-meta">
                  <div class="hg-name" title={name}>{name}</div>
                  <div class="hg-sub">
                    <span>{relativeSnipTime(entry.createdAt)}</span><span class="dot">·</span>
                    <span class="mono">{entry.pixelWidth} × {entry.pixelHeight} px</span><span class="dot">·</span>
                    <span>{modeLabel(entry.mode)}</span><span class="dot">·</span>
                    <span>{presetLabel(entry.preset)}</span>
                    {#if entry.annotationCount > 0}<span class="tag anno">{entry.annotationCount} 标注</span>{/if}
                    {#if missing}<span class={`tag ${missing === "成品缺失" ? "danger" : "warn"}`}>{missing}</span>{/if}
                  </div>
                </div>
                <div class="hg-acts">
                  <button type="button" class="btn primary" disabled={!entry.originalExists || busyId === entry.id} title="打开到标注窗，恢复原图与当时标注" onclick={() => void reopen(entry)}>继续标注</button>
                  <button type="button" class="hg-more" class:open={menuId === entry.id} data-more aria-label={`更多操作：${name}`} aria-haspopup="menu" aria-expanded={menuId === entry.id} title="更多操作：复制 / Finder / 旋转 90° / 缩放另存 / 删除" onclick={(event) => openMenu(entry, event)}>⋯</button>
                </div>
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      <aside class="hg-side">
        <section class="hg-sec">
          <div class="hg-sec-h"><b>输出增强</b><span>保存 / 导出时合成到成品</span></div>
          <div class="hg-preset" role="radiogroup" aria-label="默认输出增强预设">
            {#each PRESET_OPTIONS as option (option.slug)}
              <button type="button" class="hg-preset-btn" class:active={selectedPreset === option.slug} role="radio" aria-checked={selectedPreset === option.slug} title={option.description} onclick={() => void applyPreset(option.slug)}>{option.label}</button>
            {/each}
          </div>
          <div class="hg-desc">{presetDesc}</div>
        </section>
        <section class="hg-sec">
          <div class="hg-sec-h"><b>命名模板</b><span>{"{date} {time} {datetime} {seq} …"}</span></div>
          <div class="hg-template">
            <label for="hg-tpl">模板</label>
            <input id="hg-tpl" class="hg-tpl-input" spellcheck="false" autocomplete="off" aria-label="命名模板" bind:value={templateDraft} onchange={() => void applyTemplate()} />
          </div>
          <div class="hg-tpl-preview" title="同秒冲突自动追加 _2">预览 <b>{templatePreview}</b></div>
        </section>
        <section class="hg-sec">
          <div class="hg-sec-h"><b>延时截图</b><span>倒计时后可打开菜单</span></div>
          <div class="hg-delay">
            <span class="lab">延时</span>
            {#each [3, 5, 10] as seconds (seconds)}
              <button type="button" class="btn" onclick={() => void startDelayed(seconds)}>{seconds} 秒</button>
            {/each}
          </div>
        </section>
        <section class="hg-sec">
          <div class="hg-sec-h"><b>贴图管理</b><span>{pins.length} 张贴图 · {throughCount} 张点击穿透</span></div>
          <button type="button" class="btn soft hg-pin-link" onclick={() => void openPins()}>打开贴图管理 →</button>
        </section>
      </aside>
    </div>
    <footer class="sheet-foot" data-od-id={A?.foot}>
      <span><code>⌃⇧S</code> 区域 · <code>⌃⇧W</code> 窗口 · <code>⌃⇧F</code> 全屏 · <code>⌃⇧L</code> 滚动长截图 · <code>⌃⇧O</code> OCR</span>
      <span>↑↓ 选择 · ↵ 继续标注 · ⌘C 复制 · ⌘F Finder · Delete 删除（⌘Z 撤销） · Esc 关闭菜单 / 逐层关闭</span>
    </footer>
  </div>

  <div class="hg-menu" role="menu" aria-label="历史的更多操作" hidden={!menuEntry} bind:this={menuEl} data-od-id={A?.menu} style={`left:${menuPos.left}px;top:${menuPos.top}px`}>
  {#if menuEntry}
    {@const entry = menuEntry}
    {@const originalOk = entry.originalExists}
      {#if confirmDelete}
        <div class="hg-menu-note">删除这条历史记录？</div>
        <div class="hg-menu-note">只删历史，成品保留 · {baseName(entry.outputPath)}</div>
        <div class="hg-menu-confirm">
          <button type="button" class="btn danger" role="menuitem" onclick={() => { confirmDelete = false; deleteEntry(entry); }}>确认删除</button>
          <button type="button" class="btn" role="menuitem" onclick={() => { confirmDelete = false; void focusFirstMenuItem(); }}>取消</button>
        </div>
      {:else}
        <div class="hg-menu-note">{baseName(entry.outputPath)}</div>
        <button type="button" class="hg-menu-item" role="menuitem" disabled={!entry.exists} onclick={() => void copyEntry(entry)}>复制<span class="hint">⌘C</span></button>
        <button type="button" class="hg-menu-item" role="menuitem" disabled={!entry.exists} onclick={() => void revealEntry(entry)}>Finder<span class="hint">⌘F</span></button>
        <div class="hg-menu-sep"></div>
        <button type="button" class="hg-menu-item" role="menuitem" disabled={!originalOk} onclick={() => void rotateEntry(entry)}>旋转 90°<span class="hint">顺时针 · 另存</span></button>
        <div class="hg-menu-scale">
          <label>缩放 <input class="hg-scale-input" type="number" min="10" max="400" step="10" disabled={!originalOk} value={scaleDraft(entry.id)} oninput={(event) => (scaleDrafts[entry.id] = (event.currentTarget as HTMLInputElement).value)} /> %</label>
          <button type="button" class="btn" disabled={!originalOk} onclick={() => void scaleEntry(entry)}>缩放另存</button>
        </div>
        <div class="hg-menu-sep"></div>
        <button type="button" class="hg-menu-item danger" role="menuitem" onclick={() => { confirmDelete = true; void focusFirstMenuItem(); }}>删除<span class="hint">Delete · 可撤销</span></button>
      {/if}
  {/if}
  </div>
  {#if A?.reopen}
    <button type="button" class="snip-chip" hidden data-od-id={A.reopen} style="position:absolute;z-index:62;left:50%;top:50%;transform:translate(-50%,-50%);border:0">从托盘「截图历史…」重新打开</button>
  {/if}
  <div class="snip-toast top" class:show={toast !== ""} role="status" aria-live="polite" data-od-id={A?.toast}>{toast}</div>
</div>
