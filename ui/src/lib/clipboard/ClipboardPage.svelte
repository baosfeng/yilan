<script lang="ts">
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type {
    BackupNotice,
    ClipCollection,
    ClipFilter,
    ClipImportPreview,
    ClipItem,
    ClipLockStatus,
    ClipQuery,
    ClipSettings,
    ClipSource,
    ClipStack,
    ClipStatus,
    ClipTag,
    ClipSortMode,
    SearchMode,
  } from "./types";
  import * as api from "./api";
  import { sourceFilterValue } from "./source";
  import { canReorder, moveItem } from "./organize";
  import { pruneSelection, selectAll, toggleSelected } from "./selection";
  import { hotkeyHint } from "./hotkey";
  import { QuickModeState, quickConfigFromHotkey } from "./quick";
  import { clipPinTargets } from "./pin";
  import { favToast, pagedIndex } from "./popup";
  import { pageShortcutGroup, type ShortcutRow } from "../shortcuts";
  import {
    beginReveal,
    clearRevealState,
    createReveal,
    revealRemaining,
    visibleRevealId,
    type RevealState,
  } from "./secret";
  import BackupBar from "./BackupBar.svelte";
  import BatchBar from "./BatchBar.svelte";
  import ClipCard from "./ClipCard.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import DetailStrip from "./DetailStrip.svelte";
  import FilterChips from "./FilterChips.svelte";
  import ImportConfirm from "./ImportConfirm.svelte";
  import OrganizeDialog from "./OrganizeDialog.svelte";
  import SearchModeChip from "./SearchModeChip.svelte";
  import SnippetsPanel from "./SnippetsPanel.svelte";
  import StackBar from "./StackBar.svelte";
  import TrashDialog from "./TrashDialog.svelte";
  import { isMockMode } from "../mock";
  import { pickDirectory, settingsPatch } from "../settings/api";
  import { formatHotkey } from "../settings/hotkey";

  /// 视图状态。列表、栈、状态全部来自命令层；mock 与真实后端同一条路径。
  let items = $state<ClipItem[]>([]);
  let status = $state<ClipStatus | null>(null);
  let settings = $state<ClipSettings | null>(null);
  let stack = $state<ClipStack>({ ordered_ids: [], total: 0 });
  let filter = $state<ClipFilter>("all");
  /// 排序模式（M16.2 · G3）：存 settings2 的 clipboard.sortMode，重启保持。
  let sortMode = $state<ClipSortMode>("lastCopiedAt");
  /// Quick Mode 状态机（M16.2 · G2）：纯 TS 模块，按键事件只在这里驱动。
  const quickState = new QuickModeState();
  /// 模板读这个 $state 镜像：每次状态机迁移后同步，纯 TS 类本身不是响应式依赖。
  let quickActive = $state(false);
  const quickConfig = $derived(
    quickConfigFromHotkey(
      settings?.quick_mode_enabled ?? true,
      settings?.hotkey?.modifiers ?? [],
      settings?.hotkey?.key ?? "",
    ),
  );
  /// 来源筛选（M12.3）：null = 不过滤，`__none__` = 只看空来源；与类型/搜索/收藏可叠加。
  let source = $state<string | null>(null);
  let sources = $state<ClipSource[]>([]);
  let query = $state("");
  let searchOpen = $state(false);
  let selectedId = $state<string | null>(null);
  let loading = $state(true);
  let failed = $state(false);
  let toast = $state<string | null>(null);
  let toastLeaving = $state(false);
  /// 搜索模式（M12.2）：默认混合，与老行为一致；不持久化（与类型过滤同口径）。
  let mode = $state<SearchMode>("mixed");
  let searchError = $state<string | null>(null);
  /// 溢出菜单 / 导入确认浮层 / 导出导入结果条。
  let menuOpen = $state(false);
  let busy = $state(false);
  let capturing = $state(false);
  let importPreview = $state<ClipImportPreview | null>(null);
  let backupNotice = $state<BackupNotice | null>(null);
  /// 标签 / 集合聚合（M12.5）：筛选下拉与整理弹层共用。
  let tags = $state<ClipTag[]>([]);
  let collections = $state<ClipCollection[]>([]);
  let tagFilter = $state<string | null>(null);
  let collectionFilter = $state<number | null>(null);
  /// 多选态（M12.7）：卡片点击切换选中，底栏批量收藏 / 软删。
  let selecting = $state(false);
  let selection = $state<Set<string>>(new Set());
  let snippetsOpen = $state(false);
  /// M24 D9：页面内 `?` 速查浮层，只展示「独立剪贴板页面」组。
  let shortcutsOpen = $state(false);
  let organizeItem = $state<ClipItem | null>(null);
  let trashOpen = $state(false);
  let confirmDelete = $state<{ ids: string[]; count: number } | null>(null);
  /// 拖拽排序态（M12.7）。
  let dragId = $state<string | null>(null);
  let dragOverId = $state<string | null>(null);
  /// M16.4 · G9 阶段 A：口令锁屏。锁定态只渲染解锁层，不加载 / 展示条目。
  let lockStatus = $state<ClipLockStatus | null>(null);
  let locked = $state(false);
  let passcode = $state("");
  let unlockError = $state<string | null>(null);
  let unlocking = $state(false);
  let lockInputEl: HTMLInputElement | undefined = $state();
  /// M16.4 · G8：显式「显示」态；30 秒后自动回掩码，切换选中 / 失焦 / 重载立即清除。
  let revealed = $state<ClipItem | null>(null);
  let revealState: RevealState = createReveal();
  let revealTimer: ReturnType<typeof setTimeout> | undefined;
  let lockTimer: ReturnType<typeof setInterval> | undefined;
  let lastTouchAt = 0;
  let includeSecretExport = $state(false);

  let searchEl: HTMLInputElement | undefined = $state();
  let listEl: HTMLDivElement | undefined = $state();

  const selected = $derived(items.find((item) => item.id === selectedId) ?? null);
  const selectedIndex = $derived(items.findIndex((item) => item.id === selectedId));
  /// 详情区展示的条目：显式显示时用 reveal 拿到的原文快照；卡片始终用掩码快照。
  const displayItem = $derived(revealed && revealed.id === selectedId ? revealed : selected);
  const selectedRevealed = $derived(!!revealed && revealed.id === selectedId);
  /// 「收藏」也走后端：kind=all + pinned=true（M12.5），不再前端过滤结果集。
  const kindParam = $derived(filter === "pinned" ? "all" : filter);
  const pinnedParam = $derived(filter === "pinned" ? true : null);
  const canPaste = $derived(status?.accessibility !== false);
  const countText = $derived(status ? `${status.item_count} / ${settings?.max_items ?? "—"}` : "— / —");
  const filtering = $derived(
    filter !== "all" ||
      query.trim() !== "" ||
      source !== null ||
      tagFilter !== null ||
      collectionFilter !== null,
  );
  const hotkeyNotice = $derived(hotkeyHint(status));
  const allSelected = $derived(items.length > 0 && items.every((item) => selection.has(item.id)));
  const reorderEnabled = $derived(
    canReorder({ filter, query, source, tag: tagFilter, collection: collectionFilter, selecting }),
  );

  const emptyText = $derived.by(() => {
    if (failed || status?.db_ready === false) return "历史暂不可用";
    if (filtering) return "没有匹配条目";
    return "暂无剪贴板记录";
  });

  const pageShortcutSections = pageShortcutGroup().rows.reduce<{ title: string; rows: ShortcutRow[] }[]>((out, row) => {
    const title = row.section ?? "";
    const last = out[out.length - 1];
    if (last && last.title === title) last.rows.push(row);
    else out.push({ title, rows: [row] });
    return out;
  }, []);

  let loadSeq = 0;
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  let toastTimer: ReturnType<typeof setTimeout> | undefined;

  async function loadList(): Promise<void> {
    const seq = ++loadSeq;
    const q = query.trim();
    const filterQuery: ClipQuery = {
      kind: kindParam,
      source,
      pinned: pinnedParam,
      tag: tagFilter,
      collection: collectionFilter,
      limit: q ? 100 : 200,
      offset: 0,
    };
    let rows: ClipItem[];
    let error: string | null = null;
    if (q) {
      // 带模式的搜索命令：非法正则只回 error，不抛异常、不返回半截结果。
      const result = await api.clipboardSearch(q, filterQuery, mode);
      rows = result.items;
      error = result.error;
    } else {
      rows = await api.clipboardList(filterQuery);
    }
    if (seq !== loadSeq) return;
    searchError = error;
    items = rows;
    selection = pruneSelection(selection, items.map((row) => row.id));
    if (!items.some((row) => row.id === selectedId)) selectedId = items[0]?.id ?? null;
  }

  async function reload(): Promise<void> {
    clearRevealed();
    loading = true;
    try {
      await loadList();
      failed = false;
    } catch {
      failed = true;
      items = [];
      selectedId = null;
    }
    loading = false;
  }

  /// 状态与设置只影响页头/按钮文案，拿不到不阻断列表。
  async function refreshMeta(): Promise<void> {
    try {
      const [nextStatus, nextSettings, nextStack, nextSources, nextTags, nextCollections] =
        await Promise.all([
          api.clipboardStatus(),
          api.clipboardSettings(),
          api.clipboardStackList(),
          api.clipboardSources(8),
          api.clipboardTags(),
          api.clipboardCollections(),
        ]);
      status = nextStatus;
      settings = nextSettings;
      sortMode = nextSettings.sort_mode ?? "lastCopiedAt";
      stack = nextStack;
      sources = nextSources;
      tags = nextTags;
      collections = nextCollections;
      // 选中的来源 / 标签 / 集合已经没有条目了：退回不筛选，不留一个空列表。
      let stale = false;
      if (source && !nextSources.some((entry) => sourceFilterValue(entry) === source)) {
        source = null;
        stale = true;
      }
      if (
        tagFilter &&
        !nextTags.some((entry) => entry.name.toLowerCase() === tagFilter!.toLowerCase())
      ) {
        tagFilter = null;
        stale = true;
      }
      if (collectionFilter !== null && !nextCollections.some((entry) => entry.id === collectionFilter)) {
        collectionFilter = null;
        stale = true;
      }
      if (stale) void reload();
    } catch {
      /* 保持上一次的元信息，列表仍可用 */
    }
  }

  // ---- M16.4：口令锁屏 + 敏感显示态 ----

  function clearRevealed(): void {
    clearTimeout(revealTimer);
    revealState = clearRevealState();
    revealed = null;
  }

  function armRevealTimer(): void {
    clearTimeout(revealTimer);
    const left = revealRemaining(revealState, Date.now());
    if (left <= 0) {
      clearRevealed();
      return;
    }
    revealTimer = setTimeout(() => {
      if (visibleRevealId(revealState, Date.now()) === null) clearRevealed();
    }, left);
  }

  async function showSecret(item: ClipItem): Promise<void> {
    try {
      const full = await api.clipboardRevealSecret(item.id);
      if (!full) return;
      revealed = full;
      revealState = beginReveal(revealState, item.id, Date.now());
      armRevealTimer();
    } catch {
      showToast("显示失败");
    }
  }

  function hideSecret(): void {
    clearRevealed();
  }

  async function toggleSecret(item: ClipItem): Promise<void> {
    try {
      const next = await api.clipboardSetSecret(item.id, !item.secret);
      if (item.id === selectedId) clearRevealed();
      if (next) showToast(next.secret ? "已标为敏感，默认隐藏" : "已取消敏感标记");
      await reload();
    } catch {
      showToast("更新敏感标记失败");
    }
  }

  function applyLockStatus(next: ClipLockStatus): void {
    lockStatus = next;
    if (next.locked) {
      const wasLocked = locked;
      locked = true;
      items = [];
      selectedId = null;
      selection = new Set();
      clearRevealed();
      closeSearch();
      menuOpen = false;
      // 只有从「未锁 → 锁定」才清空错误；重复上报 locked 不能抹掉刚显示的口令错误。
      if (!wasLocked) {
        unlockError = null;
        void tick().then(() => lockInputEl?.focus());
      }
    } else {
      locked = false;
    }
  }

  async function refreshLock(): Promise<ClipLockStatus | null> {
    try {
      const next = await api.clipboardLockStatus();
      applyLockStatus(next);
      return next;
    } catch {
      return null;
    }
  }

  async function unlockPanel(): Promise<void> {
    if (unlocking || !passcode) return;
    unlocking = true;
    unlockError = null;
    try {
      const result = await api.clipboardLockUnlock(passcode);
      if (result.ok) {
        passcode = "";
        const next = await refreshLock();
        if (next && !next.locked) {
          await refreshMeta();
          await reload();
          touchActivity(true);
        }
      } else {
        unlockError = result.message || "口令错误";
        await refreshLock();
      }
    } catch {
      unlockError = "解锁失败";
    }
    unlocking = false;
  }

  async function lockNow(): Promise<void> {
    menuOpen = false;
    try {
      applyLockStatus(await api.clipboardLock());
    } catch {
      /* 保持现状 */
    }
  }

  /// 用户活动节流（5s）上报后端刷新最近活动时间；锁定时不刷新。
  function touchActivity(force = false): void {
    if (locked || isMockMode) return;
    const now = Date.now();
    if (!force && now - lastTouchAt < 5_000) return;
    lastTouchAt = now;
    void api.clipboardLockTouch().catch(() => {});
  }

  function onLockKey(event: KeyboardEvent): void {
    if (event.key === "Enter") {
      event.preventDefault();
      void unlockPanel();
    } else if (event.key === "Escape") {
      event.preventDefault();
    }
  }

  async function bootstrap(): Promise<void> {
    const status = await refreshLock();
    if (status?.locked) return;
    await refreshMeta();
    await reload();
    touchActivity(true);
  }

  async function pollLock(): Promise<void> {
    const wasLocked = locked;
    const next = await refreshLock();
    if (wasLocked && next && !next.locked) {
      await refreshMeta();
      await reload();
      touchActivity(true);
    }
  }

  /// 来源筛选：再点同一个来源 = 取消筛选，避免用户被「卡」在某个 App 里。
  function setSource(next: string | null): void {
    const value = next === source ? null : next;
    source = value;
    selectedId = null;
    void reload();
  }

  /// 标签筛选：再选同一条 = 取消筛选（大小写不敏感）。
  function setTag(next: string | null): void {
    tagFilter =
      next && tagFilter && next.toLowerCase() === tagFilter.toLowerCase() ? null : next;
    selectedId = null;
    void reload();
  }

  function setCollection(next: number | null): void {
    collectionFilter = next === collectionFilter ? null : next;
    selectedId = null;
    void reload();
  }

  /// 排序模式：写回 settings2 并重载列表（搜索有 query 时后端仍按相关度）。
  async function setSortMode(next: ClipSortMode): Promise<void> {
    if (next === sortMode) return;
    const previous = sortMode;
    sortMode = next;
    selectedId = null;
    try {
      await settingsPatch({ clipboard: { sortMode: next } });
      await reload();
    } catch {
      sortMode = previous;
      showToast("排序设置保存失败");
    }
  }

  function exitSelecting(): void {
    selecting = false;
    selection = new Set();
  }

  function toggleSelecting(): void {
    if (selecting) {
      exitSelecting();
      return;
    }
    selecting = true;
    selection = new Set();
  }

  function toggleCheck(id: string): void {
    selection = toggleSelected(selection, id);
  }

  function onCardClick(id: string): void {
    selectedId = id;
    if (selecting) toggleCheck(id);
  }

  function toggleSelectAll(): void {
    selection = allSelected ? new Set() : selectAll(items.map((item) => item.id));
  }

  async function batchPin(pinned: boolean): Promise<void> {
    const ids = [...selection];
    if (ids.length === 0) return;
    try {
      const changed = await api.clipboardSetPinnedMany(ids, pinned);
      await Promise.all([reload(), refreshMeta()]);
      showToast(pinned ? `已收藏 ${changed} 条` : `已取消收藏 ${changed} 条`);
    } catch {
      showToast("批量操作失败");
    }
  }

  /// 批量删除先弹确认层（M12.7）；确认后走软删（最近删除 7 天可恢复）。
  function askBatchDelete(): void {
    if (selection.size === 0) return;
    confirmDelete = { ids: [...selection], count: selection.size };
  }

  async function confirmBatchDelete(): Promise<void> {
    if (!confirmDelete || busy) return;
    busy = true;
    try {
      const count = await api.clipboardDeleteMany(confirmDelete.ids);
      confirmDelete = null;
      selection = new Set();
      await Promise.all([reload(), refreshMeta()]);
      showToast(`已移到最近删除 ${count} 条，7 天内可恢复`);
    } catch {
      showToast("批量删除失败");
    }
    busy = false;
  }

  function startDrag(event: DragEvent, id: string): void {
    if (!reorderEnabled) {
      event.preventDefault();
      return;
    }
    dragId = id;
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/plain", id);
    }
  }

  function onDragOver(event: DragEvent, id: string): void {
    if (!dragId || id === dragId) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
    dragOverId = id;
  }

  function endDrag(): void {
    dragId = null;
    dragOverId = null;
  }

  async function onDrop(event: DragEvent, targetId: string): Promise<void> {
    event.preventDefault();
    const fromId = dragId;
    endDrag();
    if (!fromId || fromId === targetId || !reorderEnabled) return;
    const ids = items.map((item) => item.id);
    const from = ids.indexOf(fromId);
    const to = ids.indexOf(targetId);
    if (from < 0 || to < 0) return;
    const next = moveItem(ids, from, to);
    const byId = new Map(items.map((item) => [item.id, item]));
    items = next.map((id) => byId.get(id)).filter((item): item is ClipItem => !!item);
    try {
      const ok = await api.clipboardReorder(next);
      if (!ok) showToast("排序保存失败");
    } catch {
      showToast("排序保存失败");
    }
    await reload();
  }

  onMount(() => {
    void bootstrap();
    lockTimer = setInterval(() => {
      void pollLock();
    }, 1_500);
    if (isMockMode) {
      return () => {
        if (lockTimer) clearInterval(lockTimer);
        if (revealTimer) clearTimeout(revealTimer);
      };
    }
    let disposed = false;
    const stops: (() => void)[] = [];
    listen("clipboard:changed", () => {
      if (locked) return;
      void reload();
      void refreshMeta();
    })
      .then((un) => (disposed ? un() : stops.push(un)))
      .catch(() => {});
    listen<ClipStatus>("clipboard:status", (event) => {
      status = event.payload;
    })
      .then((un) => (disposed ? un() : stops.push(un)))
      .catch(() => {});
    return () => {
      disposed = true;
      if (lockTimer) clearInterval(lockTimer);
      if (revealTimer) clearTimeout(revealTimer);
      for (const stop of stops) stop();
    };
  });

  function showToast(message: string): void {
    toastLeaving = false;
    toast = message;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastLeaving = true;
    }, 2400);
  }

  /// 到期先播 100ms 淡出（.toast.leaving），animationend 再卸载；新 toast 取消退场并重计时。
  function finishToastExit(): void {
    toast = null;
    toastLeaving = false;
  }

  /// 立即采集当前剪贴板（手动触发；按需模式下也可用）；空 / 被忽略 / 失败都给明确反馈。
  async function captureNow(): Promise<void> {
    if (capturing) return;
    capturing = true;
    try {
      const item = await api.clipboardCaptureNow();
      if (item) {
        showToast(`已采集：${item.preview || item.kind}`);
        await Promise.all([reload(), refreshMeta()]);
      } else {
        showToast("未采集到新内容（剪贴板为空或被忽略）");
      }
    } catch (reason) {
      showToast(`采集失败：${reason}`);
    }
    capturing = false;
  }

  function setFilter(next: ClipFilter): void {
    if (filter === next) return;
    filter = next;
    void reload();
  }

  /// 无结果时按 Esc：清空筛选条件（filtering 为空态时），让「按 Esc 清空」提示与实际行为一致。
  function resetFilters(): void {
    query = "";
    filter = "all";
    source = null;
    tagFilter = null;
    collectionFilter = null;
    void reload();
  }

  /// 搜索模式：混合（默认）→ 精确 → 模糊 → 正则，循环切换；改模式立即重查。
  const MODE_ORDER: SearchMode[] = ["mixed", "exact", "fuzzy", "regex"];

  function setMode(next: SearchMode): void {
    if (mode === next) return;
    mode = next;
    if (query.trim()) void reload();
  }

  function cycleMode(): void {
    const index = MODE_ORDER.indexOf(mode);
    setMode(MODE_ORDER[(index + 1) % MODE_ORDER.length]);
  }

  async function exportBackup(targetDir?: string): Promise<void> {
    menuOpen = false;
    busy = true;
    try {
      const result = await api.clipboardExport(targetDir, includeSecretExport);
      backupNotice = { kind: "export", ok: result.ok, text: result.message, path: result.dir };
      showToast(
        result.ok
          ? `已导出 ${result.items} 条到 ${result.dir}（标签 / 片段不随包迁移）`
          : result.message,
      );
    } catch (reason) {
      showToast(`导出失败：${reason}`);
    }
    busy = false;
  }

  /// 导出到自选目录：先弹系统目录选择器；取消（null）不做任何事。
  async function exportBackupTo(): Promise<void> {
    menuOpen = false;
    busy = true;
    let dir: string | null = null;
    try {
      dir = await pickDirectory();
    } catch (reason) {
      showToast(`选择导出目录失败：${reason}`);
      busy = false;
      return;
    }
    if (!dir) {
      busy = false;
      return;
    }
    await exportBackup(dir);
  }

  /// 导入前先读清单并弹确认浮层：路径 / 条数 / 图片数 / 备份落哪都先给用户看。
  async function startImport(): Promise<void> {
    menuOpen = false;
    busy = true;
    try {
      const preview = await api.clipboardImportPreview();
      if (!preview.ok) {
        backupNotice = { kind: "import", ok: false, text: preview.message, path: preview.dir };
        showToast(preview.message || "没有可导入的备份");
      } else {
        importPreview = preview;
      }
    } catch {
      showToast("读取备份失败");
    }
    busy = false;
  }

  async function confirmImport(): Promise<void> {
    if (!importPreview) return;
    busy = true;
    try {
      const result = await api.clipboardImport(importPreview.dir);
      backupNotice = { kind: "import", ok: result.ok, text: result.message, path: result.dir };
      if (result.ok) {
        await Promise.all([reload(), refreshMeta()]);
        showToast(`已导入 ${result.imported} 条（标签 / 片段不随包迁移）`);
      } else {
        showToast(result.message || "导入失败");
      }
      importPreview = null;
    } catch {
      showToast("导入失败");
    }
    busy = false;
  }

  function cancelImport(): void {
    if (busy) return;
    importPreview = null;
  }

  async function revealBackup(): Promise<void> {
    const path = backupNotice?.path;
    if (!path) return;
    try {
      const ok = await api.clipboardReveal(path);
      if (!ok) showToast("无法在访达中打开，路径已显示在提示条上");
    } catch {
      showToast("无法在访达中打开");
    }
  }

  function cycleFilter(delta: number): void {
    const order: ClipFilter[] = ["all", "text", "image", "file", "pinned"];
    const index = order.indexOf(filter);
    setFilter(order[(index + delta + order.length) % order.length]);
  }

  function openSearch(): void {
    searchOpen = true;
    queueMicrotask(() => searchEl?.focus());
  }

  function closeSearch(): void {
    searchOpen = false;
    searchEl?.blur();
  }

  function queueSearch(): void {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      void reload();
    }, 150);
  }

  function clearQuery(): void {
    query = "";
    void reload();
    searchEl?.focus();
  }

  function moveSelection(delta: number): void {
    if (items.length === 0) return;
    const base = selectedIndex < 0 ? (delta > 0 ? -1 : items.length) : selectedIndex;
    const next = Math.max(0, Math.min(items.length - 1, base + delta));
    selectedId = items[next].id;
  }

  function selectEdge(which: "first" | "last"): void {
    const target = which === "first" ? items[0] : items[items.length - 1];
    if (target) selectedId = target.id;
  }

  async function copyItem(item: ClipItem): Promise<void> {
    try {
      const result = await api.clipboardPaste(item.id, "copy");
      showToast(result.message || "已复制，可在目标处粘贴");
    } catch {
      showToast("复制失败");
    }
  }

  /// 粘贴：默认保留原格式（有 RTF / HTML 的条目），`plainText` 时只写纯文本（⇧↵）。
  async function pasteItem(item: ClipItem, plainText = false): Promise<void> {
    try {
      const result = await api.clipboardPaste(item.id, "paste", plainText);
      if (result.outcome === "pasted") {
        showToast(result.message || (plainText ? "已粘贴为纯文本" : "已粘贴到当前应用"));
        return;
      }
      showToast(result.message || (result.outcome === "copied_only" ? "内容已复制，请手动粘贴" : "粘贴失败"));
    } catch {
      showToast("粘贴失败");
    }
  }

  /// M16.2：把详情条目的内容贴到屏幕；多文件逐张创建，部分失败保留已成功贴图并报告。
  async function pinItem(item: ClipItem): Promise<void> {
    const targets = clipPinTargets(item);
    if (targets.length === 0) {
      showToast("这一条没有可贴到屏幕的内容");
      return;
    }
    if (isMockMode) {
      showToast(`预览模式：将贴到屏幕 ${targets.length} 张`);
      return;
    }
    let pinned = 0;
    try {
      for (const target of targets) {
        await api.clipboardPin(target);
        pinned += 1;
      }
      showToast(`已贴到屏幕（${pinned} 张）`);
    } catch (reason) {
      showToast(pinned > 0 ? `已贴 ${pinned} 张，其余失败：${String(reason)}` : `贴图失败：${String(reason)}`);
    }
  }

  /// ⌘1–9 开关的短缓存：连按时不每条都走 IPC；500ms 内必失效（设置里关掉 1s 内不响应）。
  let quickPasteGate = { value: false, at: 0 };

  async function quickPasteEnabled(): Promise<boolean> {
    if (Date.now() - quickPasteGate.at < 500) return quickPasteGate.value;
    const value = await api.quickPasteEnabled();
    quickPasteGate = { value, at: Date.now() };
    return value;
  }

  /// ⌘1–9：把当前列表第 N 条直接贴到唤起前的目标 App（复用粘贴命令与降级路径）。
  /// 开关关闭时给 toast，不选中、不粘贴（M24 D9）。
  async function quickPaste(index: number): Promise<void> {
    if (!(await quickPasteEnabled())) {
      showToast("快贴已在设置中关闭");
      return;
    }
    const item = items[index - 1];
    if (!item) {
      showToast(`没有第 ${index} 张卡片`);
      return;
    }
    selectedId = item.id;
    await pasteItem(item);
  }

  async function togglePin(item: ClipItem): Promise<void> {
    try {
      const updated = await api.clipboardSetPinned(item.id, !item.is_pinned);
      await Promise.all([reload(), refreshMeta()]);
      // D11：列表重载后按 pinTo 重排；toast 与弹窗口径一致。
      showToast(favToast(updated?.is_pinned ?? !item.is_pinned, settings?.pin_to));
    } catch {
      showToast("收藏失败");
    }
  }

  async function deleteItem(item: ClipItem): Promise<void> {
    try {
      await api.clipboardDelete(item.id);
      await Promise.all([reload(), refreshMeta()]);
      showToast("已移到最近删除，7 天内可恢复");
    } catch {
      showToast("删除失败");
    }
  }

  /// 图片另存（M16.2 · G7）：先选目录（取消无副作用），成功 toast 目标路径。
  async function saveImage(item: ClipItem): Promise<void> {
    try {
      const dir = await pickDirectory();
      if (!dir) return;
      const path = await api.clipboardImageSave(item.id, dir);
      showToast(`已另存到 ${path}`);
    } catch (error) {
      const message =
        typeof error === "string" ? error : error instanceof Error ? error.message : "另存失败";
      showToast(message || "另存失败");
    }
  }

  async function pushItem(item: ClipItem): Promise<void> {
    try {
      stack = await api.clipboardStackPush(item.id);
      await reload();
      showToast(item.stack_position ? "已在粘贴栈中" : "已加入粘贴栈，可连续粘贴多条");
    } catch {
      showToast("入栈失败");
    }
  }

  /// ⇧←/→（M24 D9）：移动到相邻项并把它加入粘贴栈；到首尾不再入栈。
  function stepAndPush(direction: 1 | -1): void {
    if (items.length === 0) return;
    const base = selectedIndex < 0 ? (direction > 0 ? -1 : items.length) : selectedIndex;
    const next = Math.max(0, Math.min(items.length - 1, base + direction));
    if (next === selectedIndex) return;
    const target = items[next];
    if (!target) return;
    selectedId = target.id;
    void pushItem(target);
  }

  async function clearStack(): Promise<void> {
    try {
      stack = await api.clipboardStackClear();
      await reload();
      showToast("粘贴栈已清空");
    } catch {
      showToast("清空失败");
    }
  }

  function isTyping(target: EventTarget | null): boolean {
    const el = target as HTMLElement | null;
    return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable);
  }

  /// App 层已有全局 `?` 速查（窗口监听）；剪贴板页在 capture 阶段先接管 `?`，
  /// 只显示「独立剪贴板页面」组，避免同时打开全局速查。其它页仍走 App 的全局速查。
  function onKeydownCapture(event: KeyboardEvent): void {
    if (event.key !== "?" || event.metaKey || event.ctrlKey || event.altKey) return;
    if (locked || shortcutsOpen || isTyping(event.target)) return;
    if (confirmDelete || organizeItem || snippetsOpen || trashOpen || importPreview) return;
    if (document.querySelector('[data-testid="shortcuts-layer"]')) return;
    event.preventDefault();
    event.stopPropagation();
    shortcutsOpen = true;
  }

  function onKeydown(event: KeyboardEvent): void {
    if (locked) return;
    touchActivity();
    const mod = event.metaKey || event.ctrlKey;
    const typing = isTyping(event.target);

    // 速查浮层打开时吞掉页面键位，只保留 Esc 关闭。
    if (shortcutsOpen) {
      if (event.key === "Escape") {
        event.preventDefault();
        shortcutsOpen = false;
      }
      return;
    }

    // Quick Mode（M16.2 · G2）：active 时 Esc 只取消 Quick Mode，不关面板。
    if (event.key === "Escape" && quickState.active) {
      event.preventDefault();
      quickState.escape();
      quickActive = quickState.active;
      return;
    }
    if (!typing) {
      const quickAction = quickState.keydown(
        quickConfig,
        event.key,
        [
          event.altKey ? "alt" : "",
          event.metaKey ? "meta" : "",
          event.ctrlKey ? "ctrl" : "",
          event.shiftKey ? "shift" : "",
        ].filter(Boolean),
      );
      quickActive = quickState.active;
      if (quickAction === "activate" || quickAction === "next") {
        event.preventDefault();
        moveSelection(1);
        return;
      }
    }

    if (event.key === "Escape") {
      event.preventDefault();
      // 先收浮层/菜单，再收搜索，最后才收面板：避免一次 Esc 全关掉。
      if (confirmDelete) confirmDelete = null;
      else if (organizeItem) organizeItem = null;
      else if (snippetsOpen) snippetsOpen = false;
      else if (trashOpen) trashOpen = false;
      else if (importPreview) cancelImport();
      else if (menuOpen) menuOpen = false;
      else if (query) clearQuery();
      else if (searchOpen) closeSearch();
      else if (!loading && !failed && items.length === 0 && filtering) resetFilters();
      else void api.closePanel();
      return;
    }
    if (mod && event.key.toLowerCase() === "a") {
      if (typing) return;
      event.preventDefault();
      if (!selecting) {
        selecting = true;
        selection = selectAll(items.map((item) => item.id));
      } else {
        toggleSelectAll();
      }
      return;
    }
    if (mod && event.shiftKey && event.key.toLowerCase() === "m") {
      event.preventDefault();
      cycleMode();
      return;
    }
    if (mod && event.key.toLowerCase() === "f") {
      event.preventDefault();
      openSearch();
      return;
    }
    if (mod && /^[1-9]$/.test(event.key)) {
      event.preventDefault();
      void quickPaste(Number(event.key));
      return;
    }
    if (mod && event.key.toLowerCase() === "v") {
      if (typing) return;
      event.preventDefault();
      if (selected) void pasteItem(selected);
      return;
    }
    if (typing) return;

    if (event.key === "?" && !mod && !event.altKey) {
      event.preventDefault();
      shortcutsOpen = true;
      return;
    }

    // ⇧↵ = 粘贴为纯文本：与回车粘贴并排，不占用额外键位。
    if (event.key === "Enter" && event.shiftKey) {
      event.preventDefault();
      if (selected) void pasteItem(selected, true);
      return;
    }

    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        moveSelection(1);
        break;
      case "ArrowUp":
        event.preventDefault();
        moveSelection(-1);
        break;
      case "ArrowRight":
        event.preventDefault();
        if (event.shiftKey) stepAndPush(1);
        else moveSelection(1);
        break;
      case "ArrowLeft":
        event.preventDefault();
        if (event.shiftKey) stepAndPush(-1);
        else moveSelection(-1);
        break;
      case "Home":
        event.preventDefault();
        selectEdge("first");
        break;
      case "End":
        event.preventDefault();
        selectEdge("last");
        break;
      case "PageDown":
      case "PageUp": {
        event.preventDefault();
        const next = pagedIndex(selectedIndex, items.length, event.key === "PageDown" ? 1 : -1);
        if (next >= 0) selectedId = items[next].id;
        break;
      }
      case "Enter":
        event.preventDefault();
        if (selected) void pasteItem(selected);
        break;
      case "Delete":
      case "Backspace":
        event.preventDefault();
        if (selecting) askBatchDelete();
        else if (selected) void deleteItem(selected);
        break;
      case " ":
        if (selecting && selectedId) {
          event.preventDefault();
          toggleCheck(selectedId);
        }
        break;
      case "Tab": {
        const el = event.target as HTMLElement | null;
        if (!(el === document.body || (listEl && listEl.contains(el)))) break;
        event.preventDefault();
        cycleFilter(event.shiftKey ? -1 : 1);
        break;
      }
      default:
        if (event.key.toLowerCase() === "p") {
          event.preventDefault();
          if (selected) void togglePin(selected);
        }
    }
  }

  /// Quick Mode：松开配置的修饰键 → 粘贴当前选中项并关面板；confirm 一次后锁存防双粘贴。
  function onKeyup(event: KeyboardEvent): void {
    if (locked) return;
    const action = quickState.keyupModifier(quickConfig, event.key);
    quickActive = quickState.active;
    if (action !== "confirm") return;
    event.preventDefault();
    const item = selected;
    const finish = (): void => {
      void api.closePanel();
      // 面板关闭后解锁；300ms 内的重复 keyup 已因 active=false 被忽略。
      setTimeout(() => {
        quickState.reset();
        quickActive = false;
      }, 300);
    };
    if (!item) {
      finish();
      return;
    }
    void pasteItem(item).finally(finish);
  }

  /// 选中项变化后把它滚进可视区；外层容器都不滚动，列表自己滚。
  $effect(() => {
    const id = selectedId;
    if (!id || !listEl) return;
    const card = listEl.querySelector<HTMLElement>(`[data-clip-id="${CSS.escape(id)}"]`);
    card?.scrollIntoView({ block: "nearest" });
  });

  /// 切换选中条目立即收回敏感显示态（M16.4 · G8）。
  $effect(() => {
    const id = selectedId;
    if (revealed && revealed.id !== id) clearRevealed();
  });
</script>

<svelte:window
  onkeydown={onKeydown}
  onkeydowncapture={onKeydownCapture}
  onkeyup={onKeyup}
  onpointerdown={() => touchActivity()}
  onfocus={() => { quickState.reset(); quickActive = false; }}
  onblur={() => clearRevealed()}
/>

<div class="page" data-testid="clipboard-page">
  {#if locked}
    <div class="lock-screen" role="dialog" aria-modal="true" aria-label="剪贴板已锁定" data-testid="clip-lock-screen">
      <div class="lock-card">
        <svg class="lock-icon" viewBox="0 0 24 24" aria-hidden="true">
          <rect x="5" y="10.5" width="14" height="9.5" rx="2.4" fill="none" stroke="currentColor" stroke-width="1.6" />
          <path d="M8.2 10.5V8a3.8 3.8 0 0 1 7.6 0v2.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
          <circle cx="12" cy="15.2" r="1.2" fill="currentColor" />
        </svg>
        <h2>已锁定</h2>
        <p class="lock-sub">输入口令解锁剪贴板</p>
        <input
          bind:this={lockInputEl}
          bind:value={passcode}
          class="lock-input"
          type="password"
          placeholder="口令"
          aria-label="锁屏口令"
          autocomplete="off"
          spellcheck="false"
          disabled={unlocking}
          onkeydown={onLockKey}
        />
        {#if unlockError}<p class="lock-error" role="alert">{unlockError}</p>{/if}
        <button
          type="button"
          class="lock-btn"
          data-testid="clip-lock-unlock"
          onclick={() => void unlockPanel()}
          disabled={unlocking || !passcode}
        >{unlocking ? "解锁中…" : "解锁"}</button>
        {#if lockStatus && lockStatus.retry_after_secs > 0}
          <p class="lock-hint">请 {lockStatus.retry_after_secs} 秒后再试</p>
        {/if}
        <p class="lock-foot">锁定时暂停采集，解锁后恢复</p>
      </div>
    </div>
  {:else}
  <header class="pagehead">
    <h1>剪贴板</h1>
    <span class="count" title="历史条数 / 上限">{countText}</span>
    <div class="head-actions">
      <button
        type="button"
        class="text-btn"
        title="立即采集当前剪贴板（按需模式下也可手动触发）"
        data-testid="capture-now"
        disabled={capturing}
        onclick={captureNow}
      >立即采集</button>
      <button
        type="button"
        class="text-btn"
        title="片段（Snippets）"
        data-testid="open-snippets"
        onclick={() => (snippetsOpen = true)}
      >片段</button>
      <button
        type="button"
        class="icon-btn"
        class:active={selecting}
        aria-label={selecting ? "退出多选" : "多选"}
        aria-pressed={selecting}
        title="多选批量（⌘A 全选）"
        data-testid="toggle-multiselect"
        onclick={toggleSelecting}
      >
        <svg viewBox="0 0 14 14" aria-hidden="true">
          <rect x="2" y="2" width="10" height="10" rx="2.2" fill="none" stroke="currentColor" stroke-width="1.3" />
          <path d="m4.3 7.1 1.8 1.8 3.6-3.7" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
      <button
        type="button"
        class="icon-btn"
        class:active={menuOpen}
        aria-label="导入导出备份"
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        title="导入 / 导出（整库备份）"
        onclick={() => (menuOpen = !menuOpen)}
      >
        <svg viewBox="0 0 14 14" aria-hidden="true">
          <circle cx="3" cy="7" r="1.15" fill="currentColor" />
          <circle cx="7" cy="7" r="1.15" fill="currentColor" />
          <circle cx="11" cy="7" r="1.15" fill="currentColor" />
        </svg>
      </button>
      <button
        type="button"
        class="icon-btn"
        class:active={searchOpen}
        aria-label={searchOpen ? "收起搜索" : "搜索剪贴板"}
        title="搜索（⌘F）"
        onclick={() => (searchOpen ? closeSearch() : openSearch())}
      >
        <svg viewBox="0 0 14 14" aria-hidden="true">
          <circle cx="6.2" cy="6.2" r="4" fill="none" stroke="currentColor" stroke-width="1.4" />
          <path d="m9.4 9.4 3 3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        </svg>
      </button>
      <button
        type="button"
        class="icon-btn"
        class:active={shortcutsOpen}
        aria-label="快捷键速查"
        aria-haspopup="dialog"
        aria-expanded={shortcutsOpen}
        title="快捷键速查（?）"
        data-testid="clipboard-page-shortcuts"
        onclick={() => (shortcutsOpen = true)}
      ><span class="help-glyph" aria-hidden="true">?</span></button>
    </div>
  </header>

  {#if hotkeyNotice}
    <p class="hotkey-warn" role="alert" data-testid="hotkey-warn">⚠ {hotkeyNotice}</p>
  {/if}

  {#if quickActive}
    <p class="quick-hint" role="status" data-testid="quick-mode-hint">
      <span class="quick-dot" aria-hidden="true"></span>
      Quick Mode · 松开修饰键粘贴，Esc 取消
    </p>
  {/if}

  {#if menuOpen}
    <div class="menu-mask" role="presentation" onclick={() => (menuOpen = false)}></div>
    <div class="menu" role="menu" aria-label="剪贴板操作">
      <button type="button" role="menuitem" disabled={busy} onclick={() => exportBackup()}>导出备份…</button>
      <button type="button" role="menuitem" disabled={busy} onclick={exportBackupTo}>导出备份到…</button>
      <button type="button" role="menuitem" disabled={busy} onclick={startImport}>导入备份…</button>
      <button type="button" role="menuitem" onclick={() => { menuOpen = false; trashOpen = true; }}>最近删除…</button>
      <label class="menu-check">
        <input type="checkbox" bind:checked={includeSecretExport} />
        <span>导出时包含敏感条目</span>
      </label>
      {#if lockStatus?.has_passcode && lockStatus?.enabled}
        <button type="button" role="menuitem" onclick={() => void lockNow()}>立即锁定</button>
      {/if}
      <p class="menu-hint">默认目录 ~/Downloads/yilan-clipboard</p>
      <p class="menu-hint">标签 / 片段不随包迁移</p>
    </div>
  {/if}

  {#if searchOpen}
    <div class="searchbar" class:invalid={!!searchError}>
      <svg viewBox="0 0 14 14" aria-hidden="true">
        <circle cx="6.2" cy="6.2" r="4" fill="none" stroke="currentColor" stroke-width="1.4" />
        <path d="m9.4 9.4 3 3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      </svg>
      <input
        bind:this={searchEl}
        bind:value={query}
        oninput={queueSearch}
        type="search"
        placeholder="搜索文本、来源 App…"
        aria-label="搜索剪贴板"
        aria-invalid={!!searchError}
        spellcheck="false"
      />
      {#if query}
        <button class="clear" type="button" aria-label="清除搜索" onclick={clearQuery}>×</button>
      {/if}
      <SearchModeChip {mode} onchange={setMode} />
    </div>
    {#if searchError}<p class="error-hint" role="alert">{searchError}</p>{/if}
  {/if}

  <FilterChips
    value={filter}
    count={items.length}
    onchange={setFilter}
    {sources}
    {source}
    onsource={setSource}
    {tags}
    tag={tagFilter}
    ontag={setTag}
    {collections}
    collection={collectionFilter}
    oncollection={setCollection}
  />

  <div class="sortrow">
    <label for="clip-sort">排序</label>
    <select
      id="clip-sort"
      class="sortselect"
      value={sortMode}
      onchange={(event) => void setSortMode(event.currentTarget.value as ClipSortMode)}
    >
      <option value="lastCopiedAt">最近复制</option>
      <option value="firstCopiedAt">首次复制</option>
      <option value="numberOfCopies">复制次数</option>
    </select>
    {#if query.trim() && searchOpen}<span class="sortnote">搜索中按相关度</span>{/if}
  </div>

  {#if backupNotice}
    <BackupBar
      notice={backupNotice}
      onreveal={revealBackup}
      ondismiss={() => (backupNotice = null)}
    />
  {/if}

  <div class="list" bind:this={listEl} data-testid="clip-list" role="list">
    {#if loading && items.length === 0}
      <p class="list-hint">加载中…</p>
    {:else if items.length === 0}
      <div class="empty">
        <svg class="empty-icon" viewBox="0 0 32 32" aria-hidden="true">
          <rect x="7" y="6" width="18" height="22" rx="3" fill="none" stroke="currentColor" stroke-width="1.6" />
          <path d="M12 4.5h8a1.5 1.5 0 0 1 1.5 1.5v2h-11V6A1.5 1.5 0 0 1 12 4.5Z" fill="none" stroke="currentColor" stroke-width="1.6" />
          <path d="M12 14h8M12 19h8M12 24h5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
        <p>{emptyText}</p>
        {#if failed || status?.db_ready === false}
          <p class="empty-sub">数据库不可用时历史列表为空，不显示假数据。</p>
        {:else if filtering}
          <p class="empty-sub" data-testid="empty-filter-hint">
            {query.trim() ? "按 Esc 清空搜索词，或换个关键词再试。" : "按 Esc 清空筛选条件，找回全部记录。"}
          </p>
        {:else}
          <p class="empty-sub">复制任意文本或图片，它会出现在这里。</p>
          {#if settings?.hotkey?.key}
            <p class="empty-hotkey">呼出面板 <kbd>{formatHotkey(settings.hotkey)}</kbd></p>
          {/if}
          <button
            type="button"
            class="empty-action"
            data-testid="empty-capture-now"
            disabled={capturing}
            onclick={() => void captureNow()}
          >{capturing ? "采集中…" : "立即采集"}</button>
        {/if}
      </div>
    {:else}
      {#each items as item (item.id)}
        <div
          class="slot"
          role="listitem"
          class:dragging={dragId === item.id}
          class:dragover={dragOverId === item.id && dragId !== item.id}
          data-clip-id={item.id}
          draggable={reorderEnabled}
          ondragstart={(event) => startDrag(event, item.id)}
          ondragover={(event) => onDragOver(event, item.id)}
          ondrop={(event) => onDrop(event, item.id)}
          ondragend={endDrag}
        >
          {#if reorderEnabled}<span class="grip" title="拖动排序" aria-hidden="true">⋮⋮</span>{/if}
          <ClipCard
            {item}
            selected={selectedId === item.id}
            onclick={() => onCardClick(item.id)}
            {selecting}
            checked={selection.has(item.id)}
            oncheck={() => toggleCheck(item.id)}
            {collections}
            showSpecial={settings?.show_special_symbols ?? true}
          />
        </div>
      {/each}
    {/if}
  </div>

  {#if stack.total > 0}
    <StackBar {stack} onclear={clearStack} />
  {/if}

  {#if selecting}
    <BatchBar
      count={selection.size}
      total={items.length}
      {allSelected}
      {busy}
      onselectall={toggleSelectAll}
      onpin={() => batchPin(true)}
      onunpin={() => batchPin(false)}
      ondelete={askBatchDelete}
      onexit={exitSelecting}
    />
  {:else}
    <DetailStrip
      item={displayItem}
      revealed={selectedRevealed}
      {canPaste}
      oncopy={copyItem}
      onpaste={pasteItem}
      onplainpaste={(item) => pasteItem(item, true)}
      onpush={pushItem}
      onpin={pinItem}
      ondelete={deleteItem}
      onorganize={(item) => (organizeItem = item)}
      onsave={saveImage}
      onreveal={showSecret}
      onhide={hideSecret}
      onsecret={toggleSecret}
      onchanged={() => { void reload(); void refreshMeta(); }}
    />
  {/if}

  <div class="page-foot" role="note" aria-label="剪贴板页面键位提示" data-testid="clipboard-page-foot">
    <span><kbd>↑↓</kbd> 选择</span>
    <span><kbd>↵</kbd> 粘贴</span>
    <span><kbd>⇧←/→</kbd> 入栈</span>
    <span><kbd>P</kbd> 收藏</span>
    <span><kbd>Tab</kbd> 筛选</span>
    <span><kbd>?</kbd> 速查</span>
  </div>

  {#if importPreview}
    <ImportConfirm
      preview={importPreview}
      {busy}
      onconfirm={confirmImport}
      oncancel={cancelImport}
    />
  {/if}

  {#if confirmDelete}
    <ConfirmDialog
      title="删除所选条目"
      message={`将 ${confirmDelete.count} 条移入最近删除，7 天内可恢复；图片不会被立即回收。`}
      confirmLabel="移入最近删除"
      danger
      {busy}
      onconfirm={confirmBatchDelete}
      oncancel={() => (confirmDelete = null)}
    />
  {/if}

  {#if snippetsOpen}
    <SnippetsPanel onclose={() => (snippetsOpen = false)} />
  {/if}

  {#if organizeItem}
    <OrganizeDialog
      item={organizeItem}
      {tags}
      {collections}
      onclose={() => (organizeItem = null)}
      onsaved={() => { void reload(); void refreshMeta(); }}
    />
  {/if}

  {#if trashOpen}
    <TrashDialog
      onclose={() => (trashOpen = false)}
      onchanged={() => { void reload(); void refreshMeta(); }}
    />
  {/if}

  {#if shortcutsOpen}
    <div class="shortcuts-mask" role="presentation" onclick={() => (shortcutsOpen = false)}></div>
    <div class="shortcuts-pop" role="dialog" aria-modal="true" aria-label="快捷键速查（独立剪贴板页面）" data-testid="clipboard-page-shortcuts-pop">
      <div class="shortcuts-head">
        <div>
          <h2>快捷键速查</h2>
          <p>仅「独立剪贴板页面」· 其它界面见主面板右下角 <kbd>?</kbd> 速查</p>
        </div>
        <button type="button" aria-label="关闭快捷键速查" onclick={() => (shortcutsOpen = false)}>×</button>
      </div>
      <div class="shortcuts-body">
        {#each pageShortcutSections as section (section.title)}
          <div class="shortcuts-group">
            <h3>{section.title}</h3>
            {#each section.rows as row (`${row.keys.join("+")}-${row.label}`)}
              <div class="shortcuts-row">
                <span class="keys">{#each row.keys as key, index (`${row.label}-${index}`)}<kbd>{key}</kbd>{/each}</span>
                <span class="desc">{row.label}</span>
              </div>
            {/each}
          </div>
        {/each}
      </div>
    </div>
  {/if}

  {#if toast}<div class="toast" class:leaving={toastLeaving} role="status" aria-live="polite" onanimationend={() => { if (toastLeaving) finishToastExit(); }}>{toast}</div>{/if}
  {/if}
</div>

<style>
  .page {
    position: relative;
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: transparent;
  }

  /* 页头：17px 标题 + 11.5px 计数 + 26px 控件，与其它面板页同一节奏。 */
  .pagehead {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 34px;
    padding: 5px 12px 3px;
  }

  .pagehead h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 700;
    letter-spacing: -0.01em;
    line-height: 22px;
  }

  .count {
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .head-actions {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .icon-btn {
    width: 26px;
    height: 26px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--r-control);
    background: transparent;
    color: var(--ink-2);
    cursor: pointer;
    transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
  }

  .icon-btn svg { width: 14px; height: 14px; display: block; }

  .help-glyph { font-size: 12.5px; font-weight: 700; line-height: 1; }

  .icon-btn:hover { background: var(--fill); color: var(--ink); }

  .icon-btn.active {
    background: var(--selected);
    color: var(--accent-ink);
  }

  .icon-btn:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .text-btn {
    height: 26px;
    padding: 0 9px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    box-shadow: var(--control-highlight), var(--shadow-control);
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    line-height: 24px;
    cursor: pointer;
    white-space: nowrap;
    transition: color var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease);
  }

  .text-btn:hover {
    color: var(--ink);
    border-color: var(--hairline-strong);
  }

  .text-btn:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .text-btn:disabled { opacity: 0.5; cursor: default; }

  .hotkey-warn {
    flex: 0 0 auto;
    margin: 0 12px 6px;
    padding: 5px 9px;
    border: 1px solid color-mix(in srgb, var(--warning) 36%, var(--hairline));
    border-radius: 8px;
    background: var(--warning-tint);
    color: var(--warning);
    font-size: 11.5px;
    line-height: 1.4;
  }

  .quick-hint {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 12px 6px;
    padding: 5px 9px;
    border: 1px solid color-mix(in srgb, var(--accent) 32%, var(--hairline));
    border-radius: 8px;
    background: var(--accent-tint);
    color: var(--accent-ink);
    font-size: 11.5px;
    line-height: 1.4;
  }

  .quick-dot {
    flex: 0 0 auto;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }

  .menu-mask { position: fixed; inset: 0; z-index: 18; }

  .menu {
    position: absolute;
    top: 36px;
    right: 12px;
    z-index: 19;
    min-width: 196px;
    padding: 5px;
    border: 1px solid var(--hairline);
    border-radius: 10px;
    background: var(--raised);
    box-shadow: var(--shadow-pop);
  }

  .menu button {
    display: block;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }

  .menu button:hover:not(:disabled) { background: var(--fill); }

  .menu button:disabled { opacity: 0.5; cursor: default; }

  .menu-hint { margin: 3px 8px 4px; font-size: 11px; line-height: 1.45; color: var(--ink-3); }

  .searchbar {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    margin: 0 12px 6px;
    padding: 0 9px;
    border: 1px solid color-mix(in srgb, var(--accent) 30%, var(--hairline));
    border-radius: 8px;
    background: var(--fill);
    color: var(--ink-3);
  }

  .searchbar:focus-within {
    border-color: color-mix(in srgb, var(--accent) 58%, var(--hairline));
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 14%, transparent);
  }

  .searchbar.invalid {
    border-color: color-mix(in srgb, var(--danger) 62%, var(--hairline));
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--danger) 14%, transparent);
  }

  .error-hint {
    flex: 0 0 auto;
    margin: -3px 12px 5px;
    font-size: 11.5px;
    color: var(--danger);
  }

  .searchbar svg { width: 13px; height: 13px; flex: 0 0 auto; display: block; }

  .searchbar input {
    flex: 1 1 auto;
    min-width: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 12.5px;
    user-select: text;
  }

  .searchbar input::placeholder { color: var(--ink-3); }
  .searchbar input::-webkit-search-cancel-button { display: none; }

  .searchbar .clear {
    flex: 0 0 auto;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 15px;
    line-height: 1;
    padding: 0 2px;
    cursor: pointer;
  }

  .searchbar .clear:hover { color: var(--ink); }

  /* 排序行：26px 原生 popup，与搜索框/筛选同一条左对齐线。 */
  .sortrow {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 12px 5px;
    font-size: 11.5px;
    color: var(--ink-3);
  }

  .sortselect {
    height: 26px;
    padding: 0 4px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    cursor: default;
  }

  .sortselect:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .sortnote { margin-left: 2px; font-size: 11.5px; color: var(--ink-3); }

  /* M24 D9：页面底部键位提示条（⇧←/→ 入栈 / ? 速查入口）。 */
  .page-foot {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 12px 4px;
    font-size: 11px;
    line-height: 1.3;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
  }
  .page-foot span { display: inline-flex; align-items: center; gap: 3px; flex: 0 0 auto; }
  .page-foot kbd, .shortcuts-row kbd {
    font-family: var(--font-mono);
    font-size: 10.5px;
    line-height: 1.4;
    padding: 1px 4px;
    border-radius: 4px;
    border: 1px solid var(--hairline);
    background: var(--control);
    box-shadow: var(--control-highlight);
    color: var(--ink);
    white-space: nowrap;
  }

  .shortcuts-mask {
    position: absolute;
    inset: 0;
    z-index: 24;
    background: color-mix(in srgb, var(--window-veil) 66%, transparent);
  }

  .shortcuts-pop {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    z-index: 25;
    width: min(376px, calc(100% - 28px));
    max-height: min(480px, calc(100% - 28px));
    display: flex;
    flex-direction: column;
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    background: var(--raised);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
  }

  .shortcuts-head {
    flex: 0 0 auto;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    padding: 10px 12px 8px;
    border-bottom: 1px solid var(--hairline);
  }
  .shortcuts-head h2 { margin: 0; font-size: 13px; font-weight: 700; }
  .shortcuts-head p { margin: 3px 0 0; font-size: 11px; line-height: 1.45; color: var(--ink-3); }
  .shortcuts-head button {
    flex: none;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ink-3);
    font-size: 15px;
    line-height: 1;
    cursor: pointer;
  }
  .shortcuts-head button:hover { background: var(--fill); color: var(--ink); }

  .shortcuts-body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 12px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .shortcuts-group h3 { margin: 0 0 3px; font-size: 11px; font-weight: 600; color: var(--ink-3); }
  .shortcuts-row { display: flex; align-items: baseline; gap: 8px; padding: 2px 0; font-size: 11.5px; line-height: 1.45; }
  .shortcuts-row .keys { flex: 0 0 104px; display: inline-flex; flex-wrap: wrap; gap: 3px; }
  .shortcuts-row .desc { flex: 1 1 auto; color: var(--ink-2); }

  /* 列表：一张融合卡片承载所有条目，行间用 hairline 分隔，不再逐条套框。 */
  .list {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    margin: 0 10px 2px;
    padding: 0;
    background: var(--card);
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    box-shadow: inset 0 0.5px 0 var(--card-highlight);
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: transparent transparent;
  }

  .list:hover { scrollbar-color: color-mix(in srgb, var(--ink-3) 42%, transparent) transparent; }
  .list::-webkit-scrollbar { width: 6px; }  .list::-webkit-scrollbar-thumb { border-radius: 3px; background: transparent; }
  .list:hover::-webkit-scrollbar-thumb { background: color-mix(in srgb, var(--ink-3) 42%, transparent); }

  .slot { position: relative; }

  .slot[draggable="true"] { cursor: grab; }

  .slot.dragging { opacity: 0.42; }

  .slot.dragover { box-shadow: inset 0 2px 0 var(--accent); }

  .grip {
    position: absolute;
    left: 4px;
    top: 50%;
    transform: translateY(-50%);
    z-index: 1;
    font-size: 11px;
    line-height: 1;
    letter-spacing: -1px;
    color: color-mix(in srgb, var(--ink-3) 55%, transparent);
    pointer-events: none;
    user-select: none;
  }

  .list .slot[draggable="true"] :global(.card) { padding-left: 18px; }

  /* ClipCard 复用 Card.svelte；这里只在列表内把它压平成行（选中/悬停/分隔线）。 */
  .list .slot :global(.card) {
    margin: 0;
    padding: 4px 10px;
    border: 0;
    border-radius: 0;
    background: transparent;
    box-shadow: none;
    transition: background var(--dur-fast) var(--ease);
  }

  .list .slot + .slot :global(.card) { border-top: 1px solid var(--hairline); }

  .list .slot :global(.card-head) { margin-bottom: 2px; }
  .list .slot :global(.card-title) { font-size: 12.5px; font-weight: 600; gap: 6px; }
  .list .slot :global(.card-right) { gap: 5px; }

  .list .slot :global(.card.clickable:hover) {
    background: var(--fill);
    box-shadow: none;
    border-color: transparent;
  }

  .list .slot :global(.card.selected) {
    background: var(--selected);
    box-shadow: none;
    border-color: transparent;
  }

  .list .slot :global(.card.selected)::before {
    content: "";
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 3px;
    border-radius: 0 2px 2px 0;
    background: var(--accent);
  }

  .list .slot :global(.card.selected.clickable:hover) { background: var(--selected); }

  .list-hint { margin: 28px 0; text-align: center; font-size: 12px; color: var(--ink-3); }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 7px;
    padding: 28px 16px;
    color: var(--ink-3);
    text-align: center;
  }

  .empty-icon { width: 30px; height: 30px; color: color-mix(in srgb, var(--ink-3) 45%, transparent); }

  .empty p { margin: 0; font-size: 12.5px; }
  .empty-sub { font-size: 11.5px; line-height: 1.5; color: var(--ink-3); }
  .empty-hotkey { display: inline-flex; align-items: center; gap: 5px; font-size: 11.5px; color: var(--ink-2); }
  .empty kbd {
    font-family: var(--font-mono);
    font-size: 11px;
    line-height: 1.35;
    padding: 1px 5px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--control);
    box-shadow: var(--control-highlight);
    color: var(--ink);
    white-space: nowrap;
  }
  .empty-action {
    appearance: none;
    margin-top: 3px;
    height: 28px;
    padding: 0 14px;
    border: 0;
    border-radius: var(--r-control);
    background: var(--accent-solid);
    color: var(--on-accent);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    box-shadow: var(--shadow-control);
  }
  .empty-action:hover:not(:disabled) { background: var(--accent-solid-hover); }
  .empty-action:disabled { opacity: 0.5; cursor: default; }
  .empty-action:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }

  .toast {
    position: absolute;
    left: 50%;
    bottom: 140px;
    transform: translateX(-50%);
    max-width: 82%;
    padding: 5px 12px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-pill);
    background: var(--raised);
    color: var(--ink);
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
    box-shadow: var(--shadow-pop);
    z-index: 10;
    animation: yilan-toast-in 160ms var(--ease);
  }

  /* 退出仅淡出（100ms），动画结束由 onanimationend 卸载；期间不可见且不拦截点击。 */
  .toast.leaving {
    animation: yilan-toast-out var(--dur-exit) var(--ease) forwards;
  }

  .lock-screen {
    position: absolute;
    inset: 0;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: color-mix(in srgb, var(--window-veil) 88%, transparent);
  }

  .lock-card {
    width: min(280px, 100%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 22px 20px 18px;
    border: 1px solid var(--hairline);
    border-radius: 14px;
    background: linear-gradient(var(--raised), var(--raised)), var(--raised);
    box-shadow: var(--shadow-pop);
    text-align: center;
  }

  .lock-icon { width: 30px; height: 30px; color: var(--ink-3); }

  .lock-card h2 { margin: 2px 0 0; font-size: 16px; font-weight: 700; letter-spacing: -0.01em; }

  .lock-sub { margin: 0 0 4px; font-size: 12px; color: var(--ink-3); }

  .lock-input {
    width: 100%;
    height: 32px;
    box-sizing: border-box;
    padding: 0 10px;
    border: 1px solid var(--hairline);
    border-radius: 8px;
    background: var(--control);
    color: var(--ink);
    font: inherit;
    font-size: 12.5px;
    text-align: center;
  }

  .lock-input:focus {
    outline: 0;
    border-color: color-mix(in srgb, var(--accent) 55%, var(--hairline));
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 14%, transparent);
  }

  .lock-btn {
    width: 100%;
    height: 32px;
    border: 0;
    border-radius: 8px;
    background: var(--accent);
    color: var(--on-accent);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    cursor: pointer;
    box-shadow: var(--shadow-control);
  }

  .lock-btn:hover:not(:disabled) { background: var(--accent-hover); }
  .lock-btn:disabled { opacity: 0.45; cursor: default; }

  .lock-error { margin: 0; font-size: 11.5px; color: var(--danger); }

  .lock-hint { margin: 0; font-size: 11.5px; color: var(--ink-3); }

  .lock-foot { margin: 4px 0 0; font-size: 11.5px; color: var(--ink-3); }

  .menu-check {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    font-size: 12px;
    color: var(--ink-2);
    cursor: pointer;
  }

  .menu-check input { margin: 0; accent-color: var(--accent); }
</style>
