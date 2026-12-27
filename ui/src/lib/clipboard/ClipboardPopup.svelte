<script lang="ts">
  /// M21 剪贴板底部弹出条：独立浮层窗口（?window=clipboard-popup）的完整交互。
  /// 模板沿用原型类名与 DOM 结构；样式直接 import 原型域 CSS（只落一份）。
  import "../../../../.open-design/redesign/src/domains/clip.css";
  import "../../../../.open-design/redesign/src/domains/clip-sheets.css";
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import * as api from "./api";
  import type {
    ClipCollection,
    ClipExportResult,
    ClipImportPreview,
    ClipImportResult,
    ClipItem,
    ClipLockStatus,
    ClipQuery,
    ClipSnippet,
    ClipSnippetInput,
    ClipSource,
    ClipStatus,
    ClipTag,
    SearchMode,
  } from "./types";
  import { isMockMode } from "../mock";
  import { pickDirectory, settingsGet } from "../settings/api";
  import { formatHotkey } from "../settings/hotkey";
  import type { Settings } from "../settings/types";
  import { applyColorScheme, watchSystemScheme } from "../settings/theme";
  import {
    cycleFocusIndex,
    isImeComposing,
    matchesHotkeyEvent,
    resolvePopupEnter,
    resolvePopupQuickPaste,
    routePopupSearchFieldKey,
  } from "../shortcuts";
  import { matchesSource, sourceFilterValue, sourceLabel } from "./source";
  import { clipPinTargets } from "./pin";
  import PopupCard from "./PopupCard.svelte";
  import PreviewPop from "./PreviewPop.svelte";
  import EditRenamePop from "./EditRenamePop.svelte";
  import FiltersPop from "./FiltersPop.svelte";
  import ActionsPop from "./ActionsPop.svelte";
  import ShortcutsPop from "./ShortcutsPop.svelte";
  import StackPop from "./StackPop.svelte";
  import SnippetsPop from "./SnippetsPop.svelte";
  import OrganizePop from "./OrganizePop.svelte";
  import TrashPop from "./TrashPop.svelte";
  import ImportPop from "./ImportPop.svelte";
  import LockZone from "./LockZone.svelte";
  import {
    MODE_LABEL,
    WheelStepper,
    applySort,
    cardKind,
    favToast,
    formatRelativeTime,
    matchesName,
    matchesType,
    nextSearchMode,
    pagedIndex,
    shouldKeepOpenAfterPaste,
    sourceName,
    typeLabel,
    type PopupSort,
    type TypeFilter,
  } from "./popup";

  const mockParams = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
  const mockView = isMockMode ? (mockParams.get("clipview") ?? "") : "";
  const mockEmpty = isMockMode ? (mockParams.get("clipempty") ?? "") : "";
  type OverlayKind = "preview" | "edit" | "rename" | "shortcuts" | "actions" | "filters" | "snippets" | "organize" | "trash" | "confirm" | "import" | "result" | "stack";

  // 原型 data-od-id 锚点（anchors 任务生成 spec）：按当前状态取对应视图的前缀与锚点集合，
  // 同名带到产品态元素上；data-demo-only 的桌面假 App 不进生产（dev mock 用空 .clip-desk 还原舞台）。
  const ANCHOR_PREFIX: Record<string, string> = {
    default: "cpd",
    search: "cps",
    favorites: "cpv",
    filters: "cpfl",
    preview: "cpp",
    actions: "cpa",
    stack: "cpk",
    snippets: "cpsn",
    organize: "cpo",
    trash: "cpt",
    confirm: "cpc",
    import: "cpi",
    lock: "cpl",
    empty: "cpe",
  };
  const COMMON_ANCHORS = [
    "root", "desk", "bar", "top", "search", "search-input", "fav-chip", "type-all", "type-text", "type-link",
    "coll-all", "coll-common", "snippets", "help", "cards", "foot", "keys", "toast",
  ];
  const ANCHOR_EXTRA: Record<string, string[]> = {
    default: [],
    search: ["search-pop", "suggest-label", "suggest-0", "suggest-1", "suggest-2"],
    favorites: ["empty"],
    filters: ["pop", "pop-head", "pop-body", "pop-foot"],
    preview: ["pop", "pop-head", "pop-body", "pop-foot", "pv-fav", "pv-copy", "pv-paste"],
    actions: ["pop", "pop-head", "actlist"],
    stack: ["pop", "pop-head", "pop-body", "pop-foot"],
    snippets: ["pop", "pop-head", "pop-top", "pop-body", "pop-foot"],
    organize: ["pop", "pop-head", "pop-body", "pop-foot"],
    trash: ["pop", "pop-head", "pop-body", "inner-confirm"],
    confirm: ["wrap", "card"],
    import: ["pop", "pop-head", "pop-body", "pop-foot", "result-pop", "result-card"],
    lock: ["lockzone"],
    empty: ["empty-noresult", "empty-paused", "empty-failed", "empty-nohistory", "paused-banner"],
  };
  const ANCHOR_SETS: Record<string, Set<string>> = Object.fromEntries(
    Object.entries(ANCHOR_EXTRA).map(([key, extra]) => [key, new Set([...COMMON_ANCHORS, ...extra])]),
  );

  // ---- 数据 ----
  let items = $state<ClipItem[]>([]);
  let names = $state<Record<string, string>>({});
  let status = $state<ClipStatus | null>(null);
  let tags = $state<ClipTag[]>([]);
  let collections = $state<ClipCollection[]>([]);
  let sources = $state<ClipSource[]>([]);
  let snippets = $state<ClipSnippet[]>([]);
  let trash = $state<ClipItem[]>([]);
  let trashLoading = $state(false);
  let loading = $state(true);
  let failed = $state(false);
  let searchError = $state<string | null>(null);
  let lockStatus = $state<ClipLockStatus | null>(null);
  let locked = $state(false);
  let settings = $state<Settings | null>(null);
  let overlayTrigger: HTMLElement | null = null;
  let lastOverlayKind: OverlayKind | null = null;

  // ---- 搜索 / 筛选 / 选中 ----
  let query = $state(mockView === "popup-search" ? (mockParams.get("clipq") ?? "ui") : "");
  let searchMode = $state<SearchMode>("mixed");
  let typeFilter = $state<TypeFilter>("all");
  let favOnly = $state(mockView === "popup-favorites");
  let collectionFilter = $state<number | null>(null);
  let sourceFilter = $state<string | null>(null);
  let tagFilter = $state<string | null>(null);
  let sortMode = $state<PopupSort>("recent");
  let selectedId = $state<string | null>(null);
  let multi = $state<string[]>([]);
  let stackHidden = $state(true);
  let lastDeleted: string[] = [];

  // ---- 浮层状态 ----
  let previewOpen = $state(mockView === "popup-preview");
  let revealed = $state<ClipItem | null>(null);
  let revealTimer: ReturnType<typeof setTimeout> | undefined;
  let editOpen = $state(false);
  let editValue = $state("");
  let editError = $state("");
  let editBusy = $state(false);
  let renameOpen = $state(false);
  let renameValue = $state("");
  let renameError = $state("");
  let renameBusy = $state(false);
  let filtersOpen = $state(mockView === "popup-filters");
  let actionsOpen = $state(false);
  let shortcutsOpen = $state(false);
  let snippetsOpen = $state(false);
  let snippetStartEditor = $state<{ id: string | null; name: string; body: string } | null>(null);
  let organizeOpen = $state(false);
  let trashOpen = $state(false);
  let confirmOpen = $state(false);
  let confirmIds = $state<string[]>([]);
  let confirmBusy = $state(false);
  let confirmProgress = $state(0);
  let importOpen = $state(false);
  let importPreview = $state<ClipImportPreview | null>(null);
  let importBusy = $state(false);
  let importProgress = $state(0);
  let resultNotice = $state<ClipImportResult | ClipExportResult | null>(null);
  let dialogBusy = $state(false);
  let stackBusy = $state(false);

  // ---- 锁定 ----
  let lockFormOpen = $state(false);
  let passcode = $state("");
  let lockMessage = $state("");
  let lockError = $state(false);
  let unlocking = $state(false);
  let lockCooldown = $state(0);
  let cooldownTimer: ReturnType<typeof setInterval> | undefined;

  // ---- 提示 / 窗口 ----
  let toast = $state("");
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let dismissed = $state(false);
  let currentTheme = "light";
  let barEl = $state<HTMLDivElement | undefined>();
  let cardsEl = $state<HTMLDivElement | undefined>();
  let trackEl = $state<HTMLDivElement | undefined>();
  let qEl = $state<HTMLInputElement | undefined>();
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  let refreshTimer: ReturnType<typeof setTimeout> | undefined;
  let wheelTimer: ReturnType<typeof setTimeout> | undefined;
  let lockPoll: ReturnType<typeof setInterval> | undefined;
  let loadSeq = 0;
  let unlisteners: (() => void)[] = [];
  let wheel = new WheelStepper();

  // ---- 派生 ----
  const itemsWithNames = $derived(
    items.map((item) => (names[item.id] ? { ...item, name: names[item.id] } : item)),
  );
  const pinTo = $derived(settings?.clipboard.pinTo ?? "top");
  const searching = $derived(query.trim() !== "");
  /// D11：收藏按 pinTo 置顶 / 置底；搜索态保持后端相关度顺序，与独立页面一致。
  const visible = $derived(applySort(itemsWithNames, sortMode, pinTo, searching));
  const selected = $derived(visible.find((item) => item.id === selectedId) ?? visible[0] ?? null);
  const selectedIndex = $derived(selected ? visible.findIndex((item) => item.id === selected.id) : -1);
  const itemsById = $derived<Record<string, ClipItem>>(
    Object.fromEntries(itemsWithNames.map((item) => [item.id, item])),
  );
  const queue = $derived(multi.filter((id) => itemsById[id]));
  const canPaste = $derived(status?.accessibility !== false);
  const clipboardHotkey = $derived(settings?.clipboard.hotkey ?? null);
  const clipboardHotkeyLabel = $derived(clipboardHotkey ? formatHotkey(clipboardHotkey) : "—");
  const quickPasteOn = $derived(settings !== null && settings.clipboard.quickPasteEnabled !== false);
  const showStack = $derived(
    queue.length > 0 && !stackHidden && !previewOpen && !editOpen && !renameOpen && !filtersOpen && !actionsOpen &&
      !shortcutsOpen && !snippetsOpen && !organizeOpen && !trashOpen && !confirmOpen && !importOpen && resultNotice === null,
  );
  /// 真实打开的弹窗内浮层（顺序与 handleEscape 一致）：焦点 trap / 禁用主列表 / 还焦点都看它，不靠焦点位置猜。
  /// 覆盖预览与粘贴栈（A1 验收 P1）：两者同样移焦、Tab 循环、Esc 只关自己并还焦点。
  const activeOverlayKind = $derived.by((): OverlayKind | null => {
    if (previewOpen) return "preview";
    if (editOpen) return "edit";
    if (renameOpen) return "rename";
    if (shortcutsOpen) return "shortcuts";
    if (actionsOpen) return "actions";
    if (filtersOpen) return "filters";
    if (snippetsOpen) return "snippets";
    if (organizeOpen) return "organize";
    if (trashOpen) return "trash";
    if (confirmOpen) return "confirm";
    if (importOpen) return "import";
    if (resultNotice !== null) return "result";
    if (showStack) return "stack";
    return null;
  });
  const hasActiveFilters = $derived(
    typeFilter !== "all" || favOnly || collectionFilter !== null || sourceFilter !== null || tagFilter !== null || sortMode !== "recent",
  );
  const overlayOpen = $derived(
    previewOpen || editOpen || renameOpen || filtersOpen || actionsOpen || shortcutsOpen || snippetsOpen ||
      organizeOpen || trashOpen || confirmOpen || importOpen || resultNotice !== null || (queue.length > 0 && !stackHidden),
  );
  const showNoHistory = $derived(
    !locked && !loading && !failed && (status?.item_count ?? 0) === 0 && !query.trim() && !hasActiveFilters && !status?.paused,
  );
  const showPausedEmpty = $derived(!locked && !loading && !failed && (status?.item_count ?? 0) === 0 && status?.paused === true);
  const showFailed = $derived(!locked && !loading && failed);
  const showFavEmpty = $derived(
    !locked && !loading && !failed && visible.length === 0 && favOnly && !query.trim() && !showNoHistory && !showPausedEmpty,
  );
  const showNoResult = $derived(
    !locked && !loading && !failed && visible.length === 0 && !showNoHistory && !showPausedEmpty && !showFavEmpty,
  );
  const searchSuggestions = $derived.by(() => {
    if (!query.trim()) return [] as { key: string; label: string; count: number | null; apply: () => void }[];
    const out: { key: string; label: string; count: number | null; apply: () => void }[] = [];
    if (typeFilter === "all") out.push({ key: "type", label: "只看文本", count: null, apply: () => chooseType("text") });
    const topSource = sources.find((entry) => sourceFilterValue(entry) !== sourceFilter);
    if (topSource && out.length < 3) {
      const value = sourceFilterValue(topSource);
      out.push({ key: "source", label: `来源：${sourceLabel(topSource)}`, count: topSource.count, apply: () => { sourceFilter = value; void loadList(); } });
    }
    const topTag = tags.find((entry) => entry.name !== tagFilter);
    if (topTag && out.length < 3) {
      out.push({ key: "tag", label: `标签：${topTag.name}`, count: topTag.count, apply: () => { tagFilter = topTag.name; void loadList(); } });
    }
    return out;
  });
  const editSub = $derived(selected ? `${sourceName(selected)} · ${formatRelativeTime(selected.created_at)} · 保存即替换正文` : "");
  const renameSub = $derived(selected ? `为「${sourceName(selected)} · ${(selected.preview || "").slice(0, 18)}…」设置显示名称（最多 40 字）` : "");
  const confirmItems = $derived(confirmIds.map((id) => itemsById[id]).filter((item): item is ClipItem => !!item));
  const anchorKey = $derived.by(() => {
    if (isMockMode && mockView.startsWith("popup-")) {
      const key = mockView.slice("popup-".length);
      if (key === "spec") return "actions";
      if (key in ANCHOR_PREFIX) return key;
    }
    if (locked) return "lock";
    if (organizeOpen) return "organize";
    if (trashOpen) return "trash";
    if (importOpen || resultNotice) return "import";
    if (confirmOpen) return "confirm";
    if (snippetsOpen) return "snippets";
    if (previewOpen) return "preview";
    if (filtersOpen) return "filters";
    if (actionsOpen || shortcutsOpen) return "actions";
    if (queue.length > 0 && !stackHidden) return "stack";
    if (showFavEmpty) return "favorites";
    if (showNoResult || showPausedEmpty || showFailed || showNoHistory) return "empty";
    if (query.trim()) return "search";
    return "default";
  });
  function aid(name: string): string | undefined {
    const key = anchorKey;
    return ANCHOR_SETS[key]?.has(name) ? `${ANCHOR_PREFIX[key] ?? "cpd"}-${name}` : undefined;
  }

  function flash(message: string) {
    toast = message;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = ""), 2400);
  }

  function isEditable(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false;
    if (target.isContentEditable) return true;
    return ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
  }

  /// `clipboard.pasteKeepOpen` 由 core / 设置类型与默认值登记（impl-system）；这里按可选字段读，缺键按 false。
  function pasteKeepOpenSetting(): boolean {
    return (settings?.clipboard as unknown as { pasteKeepOpen?: boolean } | undefined)?.pasteKeepOpen === true;
  }

  // ---- 数据加载 ----
  async function loadList(): Promise<void> {
    const seq = ++loadSeq;
    const q = query.trim();
    const kind = typeFilter === "image" ? "image" : typeFilter === "file" ? "file" : typeFilter === "all" ? "all" : "text";
    const filter: ClipQuery = {
      kind,
      source: sourceFilter,
      pinned: favOnly ? true : null,
      tag: tagFilter,
      collection: collectionFilter,
      limit: q ? 100 : 200,
      offset: 0,
    };
    try {
      let rows: ClipItem[] = [];
      let error: string | null = null;
      if (q) {
        const result = await api.clipboardSearch(q, filter, searchMode);
        rows = result.items;
        error = result.error;
        if (!error) {
          const known = new Set(rows.map((item) => item.id));
          const extraIds = Object.entries(names)
            .filter(([id, name]) => !known.has(id) && matchesName(name, q))
            .map(([id]) => id)
            .slice(0, 30);
          if (extraIds.length > 0) {
            const fetched = await Promise.all(extraIds.map((id) => api.clipboardGet(id)));
            const extra: ClipItem[] = [];
            for (const item of fetched) {
              if (!item) continue;
              if (kind !== "all" && item.kind !== kind) continue;
              if (favOnly && !item.is_pinned) continue;
              if (sourceFilter && !matchesSource(item, sourceFilter)) continue;
              if (tagFilter && !item.tags.some((tag) => tag.toLowerCase() === tagFilter!.toLowerCase())) continue;
              if (collectionFilter !== null && !item.collection_ids.includes(collectionFilter)) continue;
              if (!matchesType(item, typeFilter)) continue;
              extra.push(item);
            }
            rows = [...rows, ...extra];
          }
        }
      } else {
        rows = await api.clipboardList(filter);
      }
      if (seq !== loadSeq) return;
      searchError = error;
      failed = false;
      items = rows.filter((item) => matchesType(item, typeFilter));
      if (!items.some((item) => item.id === selectedId)) selectedId = items[0]?.id ?? null;
      loading = false;
    } catch {
      if (seq !== loadSeq) return;
      failed = true;
      loading = false;
      items = [];
      selectedId = null;
    }
  }

  async function loadMeta(): Promise<void> {
    try {
      const [nextStatus, nextNames, nextTags, nextCols, nextSources, nextSnippets, nextLock] = await Promise.all([
        api.clipboardStatus(),
        api.clipboardNames(),
        api.clipboardTags(),
        api.clipboardCollections(),
        api.clipboardSources(12),
        api.clipboardSnippets(),
        api.clipboardLockStatus(),
      ]);
      status = nextStatus;
      names = nextNames;
      tags = nextTags;
      collections = nextCols;
      sources = nextSources;
      snippets = nextSnippets;
      lockStatus = nextLock;
      locked = nextLock.locked;
      if (locked) {
        items = [];
        selectedId = null;
        return;
      }
      // 持久化粘贴栈不自动变成多选态：多选只在用户 ⌘/⇧ 点击（或 ⇧←→）时建立。
      if (sourceFilter && !nextSources.some((entry) => sourceFilterValue(entry) === sourceFilter)) sourceFilter = null;
      if (tagFilter && !nextTags.some((entry) => entry.name.toLowerCase() === tagFilter!.toLowerCase())) tagFilter = null;
      if (collectionFilter !== null && !nextCols.some((entry) => entry.id === collectionFilter)) collectionFilter = null;
    } catch {
      /* 保持上一次元信息，列表仍可用 */
    }
  }

  /// 读设置（主题 + clipboard.hotkey + 快贴开关）：唤起/恢复文案按注册热键回显，不写死 ⌥⌘V。
  async function refreshTheme(): Promise<void> {
    const forced = isMockMode ? mockParams.get("theme") : null;
    if (forced === "dark" || forced === "light") {
      currentTheme = forced;
      applyColorScheme(currentTheme);
    }
    try {
      const next = await settingsGet();
      settings = next;
      if (!forced) currentTheme = next.appearance.theme;
      applyColorScheme(currentTheme);
    } catch {
      /* 设置读取失败：保留上次读取值；从未读到则热键显示「—」，快贴按关闭处理 */
    }
  }

  async function rehydrate(): Promise<void> {
    try {
      lockStatus = await api.clipboardLockStatus();
      locked = lockStatus.locked;
    } catch {
      /* 保留上次锁定态 */
    }
    if (locked) {
      // 锁定态不加载条目；仅取集合等非敏感计数，保持条顶 chips 与原型一致。
      items = [];
      selectedId = null;
      loading = false;
      await loadMeta();
      return;
    }
    loading = true;
    await Promise.all([loadMeta(), loadList()]);
    if (!selectedId && visible.length > 0) selectedId = visible[0].id;
    await tick();
    focusInitial();
  }

  /// 初始焦点：真实运行 / 默认 / 搜索视图聚焦卡片区（输入即搜走单键兜底）；
  /// 其余 mock 直达视图保持卡片未聚焦，与各自 spec 的聚焦态一致（不抢浮层焦点）。
  function focusInitial() {
    // 浮层接管焦点（mock 直达浮层视图也要移焦：预览等浮层的 DOM 随数据到达后才挂载，effect 首次跑时可能还没有根）
    if (activeOverlayKind) {
      const root = overlayRoot();
      if (root) focusOverlay(root);
      return;
    }
    if (isMockMode && mockView && mockView !== "popup-search") {
      (document.activeElement as HTMLElement | null)?.blur();
      return;
    }
    cardsEl?.focus();
  }

  function focusSearch() {
    qEl?.focus();
    qEl?.select();
  }

  // ---- 浮层焦点（A1）：打开移焦、Tab 在浮层内循环、关闭还焦点 ----
  const OVERLAY_FOCUSABLE =
    'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

  function overlayRoot(kind: OverlayKind | null = activeOverlayKind): HTMLElement | null {
    switch (kind) {
      case "preview": return document.querySelector<HTMLElement>(".clip-pop--preview");
      case "stack": return document.querySelector<HTMLElement>(".clip-pop--stack");
      case "actions": return document.querySelector<HTMLElement>(".clip-pop--actions");
      case "shortcuts": return document.querySelector<HTMLElement>(".clip-pop--shortcuts");
      case "filters": return document.querySelector<HTMLElement>(".clip-pop--filters");
      case "snippets": return document.querySelector<HTMLElement>(".clip-pop--snippets");
      case "organize": return document.querySelector<HTMLElement>(".clip-pop--organize");
      case "trash": return document.querySelector<HTMLElement>(".clip-pop--trash");
      case "confirm": return document.querySelector<HTMLElement>(".clip-confirm-wrap");
      case "import": return document.querySelector<HTMLElement>(".clip-pop--import:not([hidden])");
      case "result": return document.querySelector<HTMLElement>(".clip-pop--result:not([hidden])");
      case "edit":
      case "rename": return document.querySelector<HTMLElement>(".clip-pop--edit");
      default: return null;
    }
  }

  function focusablesIn(root: HTMLElement): HTMLElement[] {
    return Array.from(root.querySelectorAll<HTMLElement>(OVERLAY_FOCUSABLE)).filter(
      (el) => el.getClientRects().length > 0,
    );
  }

  /// 首项 / 主按钮优先；速查与预览聚焦容器（预览保留「空格 关闭预览」；Tab 进浮层内按钮）；EditRenamePop 自己把焦点放进输入框。
  function initialFocusTarget(root: HTMLElement): HTMLElement | null {
    if (root.matches(".clip-pop--shortcuts, .clip-pop--preview")) return root;
    if (root.matches(".clip-pop--edit")) return null;
    const firstAction = root.querySelector<HTMLElement>(".clip-act-item");
    if (firstAction) return firstAction;
    const primary = Array.from(root.querySelectorAll<HTMLElement>(".clip-btn--primary, .clip-btn--danger-solid")).find(
      (el) => el.getClientRects().length > 0 && !(el as HTMLButtonElement).disabled,
    );
    if (primary) return primary;
    return focusablesIn(root)[0] ?? (root.hasAttribute("tabindex") ? root : null);
  }

  function focusOverlay(root: HTMLElement): void {
    if (root.contains(document.activeElement)) return;
    initialFocusTarget(root)?.focus({ preventScroll: true });
  }

  function cycleOverlayFocus(root: HTMLElement, backwards: boolean): void {
    const list = focusablesIn(root);
    const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const current = active ? list.indexOf(active) : -1;
    const next = cycleFocusIndex(current, list.length, backwards);
    if (next >= 0) list[next].focus({ preventScroll: true });
    else if (root.hasAttribute("tabindex")) root.focus({ preventScroll: true });
  }

  function focusMainArea(markReturn: boolean): void {
    const cards = cardsEl && cardsEl.getClientRects().length > 0 ? cardsEl : null;
    const target = cards ?? qEl ?? null;
    if (!target) return;
    target.focus({ preventScroll: true });
    if (markReturn && target === cardsEl) cardsEl?.classList.add("is-return");
  }

  function restoreMainFocus(): void {
    const trigger = overlayTrigger;
    overlayTrigger = null;
    const usable =
      trigger !== null && trigger.isConnected && trigger !== barEl && !!barEl?.contains(trigger) && trigger.getClientRects().length > 0;
    if (usable) {
      trigger.focus({ preventScroll: true });
      if (trigger === cardsEl) cardsEl?.classList.add("is-return");
      return;
    }
    focusMainArea(true);
  }

  /// 弹窗重新唤起判断读设置里的 clipboard.hotkey（含物理键码），不再硬编码 ⌥⌘V。
  function matchesClipboardHotkey(event: KeyboardEvent): boolean {
    return matchesHotkeyEvent(settings?.clipboard.hotkey ?? null, event);
  }

  function closeTransientOverlays() {
    previewOpen = false;
    editOpen = false;
    renameOpen = false;
    filtersOpen = false;
    actionsOpen = false;
    shortcutsOpen = false;
    snippetsOpen = false;
    organizeOpen = false;
    trashOpen = false;
    confirmOpen = false;
    importOpen = false;
    importPreview = null;
    resultNotice = null;
    stackHidden = true;
  }

  function clearReveal() {
    revealed = null;
    clearTimeout(revealTimer);
    revealTimer = undefined;
  }

  function resetOnShow() {
    dismissed = false;
    closeTransientOverlays();
    clearReveal();
    query = "";
    loading = true;
  }

  async function bootstrap(): Promise<void> {
    await refreshTheme();
    try {
      lockStatus = await api.clipboardLockStatus();
      locked = lockStatus.locked;
    } catch {
      /* 忽略 */
    }
    if (locked) {
      await loadMeta();
      loading = false;
      return;
    }
    if (mockEmpty === "paused") {
      try {
        status = await api.clipboardSetPaused(true);
      } catch {
        /* 忽略 */
      }
    }
    await Promise.all([loadMeta(), loadList()]);
    await applyMockView();
    await tick();
    focusInitial();
  }

  async function applyMockView(): Promise<void> {
    if (!mockView) return;
    if (mockView === "popup-actions") {
      const first = visible[0];
      if (first) selectedId = first.id;
      if (mockParams.get("clipdemo") === "keys") shortcutsOpen = true;
      else actionsOpen = true;
    } else if (mockView === "popup-organize") {
      const first = visible[0];
      if (first) selectedId = first.id;
      organizeOpen = true;
    } else if (mockView === "popup-snippets") {
      snippetsOpen = true;
    } else if (mockView === "popup-trash") {
      await openTrash();
    } else if (mockView === "popup-confirm") {
      const first = visible[0];
      if (first) { selectedId = first.id; confirmIds = [first.id]; confirmOpen = true; }
    } else if (mockView === "popup-import") {
      if (isMockMode) {
        try { await api.clipboardExport(); } catch { /* 忽略 */ }
      }
      try { importPreview = await api.clipboardImportPreview(); } catch { importPreview = null; }
      importOpen = true;
    } else if (mockView === "popup-preview") {
      const first = visible[0];
      if (first) selectedId = first.id;
      previewOpen = true;
    } else if (mockView === "popup-stack") {
      try {
        const snap = await api.clipboardStackList();
        multi = snap.ordered_ids;
      } catch {
        /* 保持空队列 */
      }
      stackHidden = false;
    }
  }

  // ---- 搜索 / 筛选 ----
  function queueSearch() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => void loadList(), 120);
  }

  function onQueryInput() {
    if (previewOpen) closePreview();
    queueSearch();
  }

  function clearSearch() {
    query = "";
    if (previewOpen) closePreview();
    void loadList();
    qEl?.focus();
  }

  function cycleMode() {
    searchMode = nextSearchMode(searchMode);
    if (query.trim()) void loadList();
    flash(`搜索模式：${MODE_LABEL[searchMode]}`);
  }

  function chooseType(next: TypeFilter) {
    typeFilter = next;
    favOnly = false;
    void loadList();
  }

  function toggleFavOnly() {
    favOnly = !favOnly;
    typeFilter = "all";
    void loadList();
  }

  function chooseCollection(id: number | null) {
    collectionFilter = id;
    favOnly = false;
    void loadList();
  }

  function cycleCollection(dir: number) {
    const ids: (number | null)[] = [null, ...collections.map((entry) => entry.id)];
    const current = ids.indexOf(collectionFilter);
    const next = ids[(Math.max(0, current) + dir + ids.length) % ids.length];
    collectionFilter = next;
    favOnly = false;
    void loadList();
    const hit = next === null ? null : collections.find((entry) => entry.id === next);
    flash(`集合：${hit?.name ?? "全部"}`);
  }

  function resetAllFilters() {
    typeFilter = "all";
    favOnly = false;
    collectionFilter = null;
    sourceFilter = null;
    tagFilter = null;
    sortMode = "recent";
    query = "";
    void loadList();
  }

  // ---- 选择 / 队列 ----
  function moveSelection(delta: number, extend = false) {
    if (visible.length === 0) return;
    const current = selectedIndex < 0 ? 0 : selectedIndex;
    const next = Math.max(0, Math.min(visible.length - 1, current + delta));
    if (next === current) return;
    selectedId = visible[next].id;
    if (extend) addToQueue(visible[next].id);
  }

  function jump(where: "first" | "last") {
    if (visible.length === 0) return;
    selectedId = visible[where === "last" ? visible.length - 1 : 0].id;
  }

  function selectItem(item: ClipItem, event: MouseEvent) {
    if (event.metaKey || event.ctrlKey || event.shiftKey) {
      toggleQueue(item.id);
    } else {
      selectedId = item.id;
    }
    cardsEl?.focus();
  }

  function syncStack() {
    const snapshot = [...multi];
    void (async () => {
      try {
        await api.clipboardStackClear();
        for (const id of snapshot) await api.clipboardStackPush(id);
      } catch {
        /* 栈持久化失败不阻断本地队列 */
      }
    })();
  }

  function addToQueue(id: string) {
    if (multi.includes(id)) return;
    multi = [...multi, id];
    stackHidden = false;
    syncStack();
    flash(`已加入队列 · 第 ${multi.length} 位`);
  }

  function removeFromQueue(id: string) {
    if (!multi.includes(id)) return;
    multi = multi.filter((value) => value !== id);
    if (multi.length === 0) stackHidden = true;
    syncStack();
    flash("已移出队列");
  }

  function toggleQueue(id: string) {
    if (multi.includes(id)) removeFromQueue(id);
    else addToQueue(id);
  }

  function clearQueue() {
    multi = [];
    stackHidden = true;
    syncStack();
    flash("已清空粘贴栈队列");
  }

  function switchFocus() {
    if (qEl && document.activeElement === qEl) cardsEl?.focus();
    else focusSearch();
  }

  function typeIntoSearch(ch: string) {
    if (!qEl) return;
    qEl.focus();
    query = query + ch;
    qEl.value = query;
    queueSearch();
  }

  // ---- 粘贴 / 复制 / 收藏 / 删除 ----
  function closeBarWith(message?: string) {
    closeTransientOverlays();
    clearReveal();
    if (message) flash(message);
    if (isMockMode) {
      dismissed = true;
      return;
    }
    void api.clipboardPopupHide().catch(() => undefined);
  }

  async function pasteItem(item: ClipItem, plainText = false, keepOpen = false): Promise<boolean> {
    // D7：粘贴栈显式 keepOpen；普通粘贴读设置 clipboard.pasteKeepOpen（缺键按 false）。
    const stayOpen = shouldKeepOpenAfterPaste(pasteKeepOpenSetting(), keepOpen);
    try {
      const result = await api.clipboardPaste(item.id, "paste", plainText);
      if (result.outcome === "pasted") {
        const message = result.message || (plainText ? "已粘贴为纯文本" : "已粘贴");
        if (!stayOpen) closeBarWith(message);
        else flash(message);
        return true;
      }
      if (result.outcome === "copied_only") {
        const message = result.message || "内容已复制，请手动粘贴";
        if (!stayOpen) closeBarWith(message);
        else flash(message);
        return true;
      }
      flash(result.message || "粘贴失败");
      return false;
    } catch {
      flash("粘贴失败");
      return false;
    }
  }

  async function copySelected(item: ClipItem): Promise<void> {
    try {
      const result = await api.clipboardPaste(item.id, "copy");
      closeBarWith(result.message || "已复制到剪贴板 · 按 ⌘V 手动粘贴");
    } catch {
      flash("复制失败");
    }
  }

  async function quickPaste(n: number, plain: boolean): Promise<void> {
    const item = visible[n - 1];
    if (!item) {
      flash(`没有第 ${n} 张卡片`);
      return;
    }
    // 按弹窗现有读取设置方式（settingsGet）：改设置后本次按键即生效；关闭时不静默。
    try {
      settings = await settingsGet();
    } catch {
      /* 保留上次读取值 */
    }
    if (!settings) {
      flash("快贴设置读取失败");
      return;
    }
    if (settings.clipboard.quickPasteEnabled === false) {
      flash("快贴已在设置中关闭");
      return;
    }
    selectedId = item.id;
    await pasteItem(item, plain);
  }

  async function toggleFav(item: ClipItem): Promise<void> {
    if (!item) return;
    try {
      const updated = await api.clipboardSetPinned(item.id, !item.is_pinned);
      if (!updated) {
        flash("收藏失败");
        return;
      }
      if (favOnly && !updated.is_pinned) {
        const index = visible.findIndex((entry) => entry.id === updated.id);
        items = items.filter((entry) => entry.id !== updated.id);
        if (selectedId === updated.id) {
          const remaining = visible.filter((entry) => entry.id !== updated.id);
          selectedId = remaining[Math.min(index, remaining.length - 1)]?.id ?? null;
        }
      } else {
        items = items.map((entry) =>
          entry.id === updated.id ? { ...entry, is_pinned: updated.is_pinned, pinned_at: updated.pinned_at } : entry,
        );
      }
      // 列表由 visible 派生按 pinTo 立即重排；选中项保持同一条。
      flash(favToast(updated.is_pinned, pinTo));
    } catch {
      flash("收藏失败");
    }
  }

  function softDeleteSelected() {
    const item = selected;
    if (!item) return;
    if (multi.includes(item.id) && queue.length > 1) {
      confirmIds = [...queue];
      confirmOpen = true;
      return;
    }
    void deleteIds([item.id]);
  }

  async function deleteIds(ids: string[]): Promise<void> {
    if (ids.length === 0) return;
    const index = visible.findIndex((entry) => entry.id === ids[0]);
    const remaining = visible.filter((entry) => !ids.includes(entry.id));
    try {
      const ok = ids.length > 1 ? (await api.clipboardDeleteMany(ids)) > 0 : await api.clipboardDelete(ids[0]);
      if (!ok) {
        flash("删除失败");
        return;
      }
      lastDeleted = [...ids];
      items = items.filter((entry) => !ids.includes(entry.id));
      multi = multi.filter((id) => !ids.includes(id));
      if (multi.length === 0) stackHidden = true;
      syncStack();
      if (selectedId && ids.includes(selectedId)) {
        selectedId = remaining[Math.min(Math.max(index, 0), remaining.length - 1)]?.id ?? null;
      }
      flash("已移入最近删除 · 7 天内可恢复");
      void loadMeta();
    } catch {
      flash("删除失败");
    }
  }

  async function undoDelete(): Promise<void> {
    if (lastDeleted.length === 0) {
      flash("没有可撤销的删除");
      return;
    }
    const ids = [...lastDeleted];
    lastDeleted = [];
    try {
      await api.clipboardRestore(ids);
      flash("已撤销删除 · 条目恢复原位");
      await loadList();
      void loadMeta();
    } catch {
      flash("撤销失败");
    }
  }

  async function runConfirmDelete(): Promise<void> {
    if (confirmBusy) return;
    confirmBusy = true;
    confirmProgress = 35;
    try {
      await deleteIds(confirmIds);
      confirmOpen = false;
      confirmIds = [];
    } finally {
      confirmBusy = false;
      confirmProgress = 0;
    }
  }

  async function togglePause(): Promise<void> {
    try {
      status = await api.clipboardSetPaused(!(status?.paused ?? false));
      flash(status.paused ? "已暂停监听 · 新复制不会记录 · ⌘T 恢复" : "已恢复监听");
    } catch {
      flash("切换监听状态失败");
    }
  }

  async function pinSelected(): Promise<void> {
    const item = selected;
    if (!item) return;
    const targets = clipPinTargets(item);
    if (targets.length === 0) {
      flash("这一条没有可贴到屏幕的内容");
      return;
    }
    if (isMockMode) {
      flash(`预览模式：将贴到屏幕 ${targets.length} 张`);
      return;
    }
    try {
      let count = 0;
      for (const target of targets) {
        await api.clipboardPin(target);
        count += 1;
      }
      flash(`已贴到屏幕（${count} 张）`);
    } catch {
      flash("贴图失败");
    }
  }

  // ---- 预览 / 编辑 / 重命名 ----
  function openPreview() {
    if (!selected) return;
    previewOpen = true;
  }

  function closePreview() {
    previewOpen = false;
    clearReveal();
  }

  async function toggleReveal(): Promise<void> {
    const item = selected;
    if (!item) return;
    if (revealed?.id === item.id) {
      clearReveal();
      return;
    }
    try {
      const full = await api.clipboardRevealSecret(item.id);
      if (!full) return;
      revealed = full;
      clearTimeout(revealTimer);
      revealTimer = setTimeout(clearReveal, 30_000);
    } catch {
      flash("无法显示敏感内容");
    }
  }

  function openEdit() {
    const item = selected;
    if (!item) return;
    if (!["text", "code", "link", "secret"].includes(cardKind(item))) {
      flash("仅文本类条目可编辑");
      return;
    }
    closePreview();
    renameOpen = false;
    actionsOpen = false;
    editValue = item.text ?? item.preview ?? "";
    editError = "";
    editOpen = true;
  }

  async function saveEdit(): Promise<void> {
    const item = selected;
    if (!item || editBusy) return;
    if (!editValue.trim()) {
      editError = "正文不能为空";
      return;
    }
    editBusy = true;
    try {
      const result = await api.clipboardEditText(item.id, editValue);
      if (!result.ok) {
        editError = result.message || "保存失败";
        return;
      }
      editOpen = false;
      editError = "";
      flash(`已保存修改 · ${sourceName(item)}`);
      await loadList();
      void loadMeta();
    } catch {
      editError = "保存失败";
    } finally {
      editBusy = false;
    }
  }

  function openRename() {
    const item = selected;
    if (!item) return;
    closePreview();
    editOpen = false;
    actionsOpen = false;
    renameValue = item.name ?? "";
    renameError = "";
    renameOpen = true;
  }

  async function saveRename(): Promise<void> {
    const item = selected;
    if (!item || renameBusy) return;
    renameBusy = true;
    try {
      const trimmed = renameValue.trim().slice(0, 40);
      names = await api.clipboardSetName(item.id, trimmed);
      renameOpen = false;
      renameError = "";
      flash(trimmed ? `已重命名为「${trimmed}」` : "已清除自定义名称");
    } catch {
      renameError = "保存名称失败";
    } finally {
      renameBusy = false;
    }
  }

  // ---- 片段 ----
  function openSnippets(startEditor: { id: string | null; name: string; body: string } | null = null) {
    actionsOpen = false;
    filtersOpen = false;
    previewOpen = false;
    snippetStartEditor = startEditor;
    snippetsOpen = true;
  }

  function saveSelectedAsSnippet() {
    const item = selected;
    if (!item) return;
    const kind = cardKind(item);
    if (kind === "secret" || !["text", "code", "link"].includes(kind)) {
      flash("仅文本类条目可存为片段");
      return;
    }
    const body = item.text ?? item.preview ?? "";
    if (!body.trim()) {
      flash("这一条没有可保存的文本");
      return;
    }
    openSnippets({ id: null, name: "", body });
  }

  async function saveSnippet(input: ClipSnippetInput): Promise<boolean> {
    try {
      const saved = await api.clipboardSaveSnippet(input);
      if (!saved) return false;
      snippets = await api.clipboardSnippets();
      return true;
    } catch {
      return false;
    }
  }

  async function deleteSnippet(id: string): Promise<boolean> {
    try {
      const ok = await api.clipboardDeleteSnippet(id);
      if (ok) snippets = await api.clipboardSnippets();
      return ok;
    } catch {
      return false;
    }
  }

  async function pasteSnippet(snippet: ClipSnippet, rendered: string): Promise<void> {
    try {
      const result = await api.clipboardSnippetPasteText(snippet.id, rendered, "paste");
      if (result.outcome === "pasted") {
        snippetsOpen = false;
        closeBarWith(result.message || "已粘贴片段");
        void loadMeta();
      } else if (result.outcome === "copied_only") {
        snippetsOpen = false;
        closeBarWith(result.message || "内容已复制，请手动粘贴");
      } else {
        flash(result.message || "粘贴片段失败");
      }
    } catch {
      flash("粘贴片段失败");
    }
  }

  async function copySnippet(rendered: string): Promise<void> {
    try {
      const result = await api.clipboardPasteText(rendered, "copy");
      flash(result.message || "已复制片段渲染结果");
    } catch {
      flash("复制片段失败");
    }
  }

  // ---- 整理 ----
  function openOrganize() {
    if (!selected) return;
    actionsOpen = false;
    filtersOpen = false;
    organizeOpen = true;
  }

  async function saveOrganize(nextTags: string[], collectionIds: number[]): Promise<boolean> {
    const item = selected;
    if (!item) return false;
    try {
      const [tagged, colled] = await Promise.all([
        api.clipboardSetTags(item.id, nextTags),
        api.clipboardSetCollections(item.id, collectionIds),
      ]);
      if (!tagged || !colled) {
        flash("整理保存失败");
        return false;
      }
      organizeOpen = false;
      flash("已保存标签与集合");
      await loadList();
      void loadMeta();
      return true;
    } catch {
      flash("整理保存失败");
      return false;
    }
  }

  async function createCollection(name: string) {
    try {
      const created = await api.clipboardSaveCollection(name, null);
      if (created) void loadMeta();
      return created;
    } catch {
      return null;
    }
  }

  async function deleteCollection(id: number): Promise<boolean> {
    try {
      const ok = await api.clipboardDeleteCollection(id);
      if (ok) {
        if (collectionFilter === id) collectionFilter = null;
        collections = collections.filter((entry) => entry.id !== id);
        void loadList();
        void loadMeta();
      }
      return ok;
    } catch {
      return false;
    }
  }

  // ---- 回收站 / 导入导出 / 确认 ----
  async function openTrash(): Promise<void> {
    trashOpen = true;
    trashLoading = true;
    try {
      trash = await api.clipboardTrash();
    } catch {
      trash = [];
      flash("读取最近删除失败");
    }
    trashLoading = false;
  }

  async function restoreTrash(ids: string[]): Promise<void> {
    try {
      const count = await api.clipboardRestore(ids);
      trash = trash.filter((item) => !ids.includes(item.id));
      flash(count > 0 ? "已恢复条目" : "恢复失败");
      await loadList();
      void loadMeta();
    } catch {
      flash("恢复失败");
    }
  }

  async function clearTrash(): Promise<void> {
    try {
      const count = await api.clipboardPurgeTrash();
      trash = [];
      flash(count > 0 ? `已永久删除 ${count} 条` : "最近删除已为空");
    } catch {
      flash("清空失败");
    }
  }

  async function openImport(): Promise<void> {
    dialogBusy = true;
    try {
      const dir = await pickDirectory();
      if (dir === null) return;
      importPreview = await api.clipboardImportPreview(dir);
      importOpen = true;
      resultNotice = null;
    } catch {
      flash("读取备份包失败");
    } finally {
      dialogBusy = false;
    }
  }

  async function confirmImport(): Promise<void> {
    if (!importPreview?.ok || importBusy) return;
    importBusy = true;
    importProgress = 15;
    const timer = setInterval(() => {
      importProgress = Math.min(90, importProgress + 12);
    }, 180);
    try {
      const result = await api.clipboardImport(importPreview.dir);
      clearInterval(timer);
      importProgress = 100;
      importBusy = false;
      importOpen = false;
      importPreview = null;
      resultNotice = result;
      await loadList();
      void loadMeta();
    } catch {
      clearInterval(timer);
      importBusy = false;
      importProgress = 0;
      const current = importPreview;
      if (current) importPreview = { ...current, ok: false, message: "导入失败，请检查备份包后重试" };
    }
  }

  async function exportHistory(): Promise<void> {
    try {
      resultNotice = await api.clipboardExport();
      importOpen = false;
      importPreview = null;
    } catch {
      flash("导出失败");
    }
  }

  async function revealPath(path: string): Promise<void> {
    try {
      await api.clipboardReveal(path);
    } catch {
      flash("无法在访达中显示");
    }
  }

  async function openMainPanel(): Promise<void> {
    if (isMockMode) {
      flash("打开主面板（预览模式）");
      return;
    }
    try {
      await api.openMainPanel();
    } catch {
      flash("无法打开主面板");
    }
  }

  // ---- 动作菜单 ----
  function openActionsFor(item: ClipItem) {
    selectedId = item.id;
    closePreview();
    filtersOpen = false;
    snippetsOpen = false;
    organizeOpen = false;
    trashOpen = false;
    importOpen = false;
    actionsOpen = true;
  }

  function handleAction(action: string) {
    const item = selected;
    if (action === "import") { actionsOpen = false; void openImport(); return; }
    if (action === "export") { actionsOpen = false; void exportHistory(); return; }
    if (action === "trash") { actionsOpen = false; void openTrash(); return; }
    if (action === "open") { actionsOpen = false; void openMainPanel(); return; }
    if (!item) { actionsOpen = false; return; }
    switch (action) {
      case "paste": actionsOpen = false; void pasteItem(item, false); break;
      case "plain": actionsOpen = false; void pasteItem(item, true); break;
      case "copy": actionsOpen = false; void copySelected(item); break;
      case "fav": void toggleFav(item); break;
      case "edit": actionsOpen = false; openEdit(); break;
      case "rename": actionsOpen = false; openRename(); break;
      case "coll": actionsOpen = false; openOrganize(); break;
      case "pin": actionsOpen = false; void pinSelected(); break;
      case "delete": actionsOpen = false; softDeleteSelected(); break;
      default: break;
    }
  }

  // ---- 粘贴栈 ----
  async function pasteQueueOne(id: string): Promise<void> {
    const item = itemsById[id];
    if (!item) { removeFromQueue(id); return; }
    stackBusy = true;
    const ok = await pasteItem(item, false, true);
    stackBusy = false;
    if (ok) removeFromQueue(id);
  }

  async function pasteQueueNext(): Promise<void> {
    const id = queue[0];
    if (!id) return;
    await pasteQueueOne(id);
  }

  async function pasteQueueAll(): Promise<void> {
    if (stackBusy || queue.length === 0) return;
    stackBusy = true;
    const ids = [...queue];
    let pasted = 0;
    for (const id of ids) {
      const item = itemsById[id];
      if (!item) continue;
      const ok = await pasteItem(item, false, true);
      if (ok) {
        pasted += 1;
        multi = multi.filter((value) => value !== id);
      } else {
        break;
      }
    }
    syncStack();
    stackBusy = false;
    closeBarWith(`已一次粘贴 ${pasted} 条`);
  }

  // ---- 锁定 ----
  function startCooldown(seconds: number) {
    lockCooldown = Math.max(1, Math.ceil(seconds));
    clearInterval(cooldownTimer);
    cooldownTimer = setInterval(() => {
      lockCooldown = Math.max(0, lockCooldown - 1);
      if (lockCooldown <= 0) {
        clearInterval(cooldownTimer);
        lockMessage = "";
        lockError = false;
      }
    }, 1000);
  }

  async function submitUnlock(code: string): Promise<void> {
    if (unlocking || lockCooldown > 0) return;
    if (!code.trim()) {
      lockMessage = "请输入口令";
      lockError = true;
      return;
    }
    unlocking = true;
    try {
      const result = await api.clipboardLockUnlock(code);
      if (result.ok) {
        lockFormOpen = false;
        passcode = "";
        lockMessage = "";
        lockError = false;
        lockStatus = await api.clipboardLockStatus();
        locked = lockStatus.locked;
        flash(result.message || "已解锁");
        if (!locked) await rehydrate();
      } else {
        lockMessage = result.message || "口令错误";
        lockError = true;
        if (result.retry_after_secs > 0) startCooldown(result.retry_after_secs);
      }
    } catch {
      lockMessage = "解锁失败";
      lockError = true;
    } finally {
      unlocking = false;
    }
  }

  async function checkLock(): Promise<void> {
    try {
      const next = await api.clipboardLockStatus();
      const wasLocked = locked;
      lockStatus = next;
      locked = next.locked;
      if (next.locked && !wasLocked) {
        items = [];
        selectedId = null;
        closeTransientOverlays();
        clearReveal();
      } else if (!next.locked && wasLocked) {
        lockFormOpen = false;
        await rehydrate();
      }
    } catch {
      /* 忽略轮询失败 */
    }
  }

  // ---- 滚轮 / 键盘 ----
  function onWheel(event: WheelEvent) {
    if (dismissed || locked) return;
    if (previewOpen || editOpen || renameOpen || filtersOpen || actionsOpen || shortcutsOpen || snippetsOpen || organizeOpen || trashOpen || confirmOpen || importOpen || resultNotice !== null) return;
    event.preventDefault();
    const now = performance.now();
    const step = wheel.feed(event.deltaX, event.deltaY, now);
    if (step !== 0) moveSelection(step);
    if (wheel.pending() && !wheelTimer) {
      wheelTimer = setTimeout(() => {
        wheelTimer = undefined;
        const next = wheel.flush(performance.now());
        if (next !== 0) moveSelection(next);
      }, 90);
    }
  }

  function handleEscape() {
    if (previewOpen) { closePreview(); return; }
    if (editOpen) { editOpen = false; return; }
    if (renameOpen) { renameOpen = false; return; }
    if (shortcutsOpen) { shortcutsOpen = false; return; }
    if (actionsOpen) { actionsOpen = false; return; }
    if (filtersOpen) { filtersOpen = false; return; }
    if (snippetsOpen) { snippetsOpen = false; return; }
    if (organizeOpen) { organizeOpen = false; return; }
    if (trashOpen) { trashOpen = false; return; }
    if (confirmOpen) { if (!confirmBusy) confirmOpen = false; return; }
    if (importOpen) { if (!importBusy) { importOpen = false; importPreview = null; } return; }
    if (resultNotice) { resultNotice = null; return; }
    if (queue.length > 0 && !stackHidden) { stackHidden = true; return; }
    if (query) { clearSearch(); return; }
    if (hasActiveFilters) { resetAllFilters(); flash("已清除筛选，回到全部"); return; }
    closeBarWith(`已关闭剪贴板条 · 按 ${clipboardHotkeyLabel} 或点击重新唤起`);
  }

  function onKeydown(event: KeyboardEvent) {
    if (isImeComposing(event)) return;
    if (event.defaultPrevented) return;
    if (locked) return;
    if (dismissed) {
      if (matchesClipboardHotkey(event)) {
        event.preventDefault();
        dismissed = false;
        void rehydrate();
      }
      return;
    }
    const target = event.target instanceof HTMLElement ? event.target : null;
    const inSearch = target === qEl;
    const inField = isEditable(target);
    const onButton = !!(target && target.closest("button, a, [role=button]"));
    const meta = event.metaKey || event.ctrlKey;
    const alt = event.altKey;
    const shift = event.shiftKey;
    const key = event.key;
    const lower = key.toLowerCase();

    if (key === "Escape") {
      event.preventDefault();
      handleEscape();
      return;
    }
    // 浮层打开时主列表 Enter / 方向键 / Tab / Space 禁用（不 preventDefault，浮层内原生行为保留）；
    // Tab 在浮层内循环，Esc 只关当前浮层（handleEscape + 还焦点 effect）。
    if (activeOverlayKind) {
      if (key === "Tab") {
        event.preventDefault();
        const root = overlayRoot();
        if (root) cycleOverlayFocus(root, shift);
        return;
      }
      const root = overlayRoot();
      const insideOverlay = !!(root && target && root.contains(target));
      // 预览浮层保留既有「空格 关闭预览」；焦点在浮层内按钮上时交给按钮原生激活。
      if (activeOverlayKind === "preview" && (key === " " || event.code === "Space") && !meta && !alt && !inField && !onButton) {
        event.preventDefault();
        closePreview();
        return;
      }
      // 焦点/事件源在浮层外（主列表）时吞掉原生键行为（Enter 泄漏成按钮激活、方向键滚动等）；浮层内保留按钮/输入框原生行为。
      if (!insideOverlay) event.preventDefault();
      return;
    }
    if (key === "?" && !meta && !alt && !inField) {
      event.preventDefault();
      shortcutsOpen = true;
      return;
    }
    if (meta && !alt && !shift) {
      if (lower === "d") { event.preventDefault(); if (selected) void toggleFav(selected); return; }
      if (lower === "e") { event.preventDefault(); openEdit(); return; }
      if (lower === "r") { event.preventDefault(); openRename(); return; }
      if (lower === "s") { event.preventDefault(); saveSelectedAsSnippet(); return; }
      if (lower === "t") { event.preventDefault(); void togglePause(); return; }
      if (lower === "f") { event.preventDefault(); focusSearch(); return; }
      if (lower === "z") { event.preventDefault(); void undoDelete(); return; }
      if (key === "ArrowLeft" || key === "ArrowRight") { event.preventDefault(); cycleCollection(key === "ArrowRight" ? 1 : -1); return; }
      if (key === "ArrowUp" || key === "ArrowDown") { event.preventDefault(); jump(key === "ArrowDown" ? "last" : "first"); return; }
    }
    if (meta && alt && key === "Enter") { event.preventDefault(); void pasteQueueAll(); return; }
    const quick = resolvePopupQuickPaste(event);
    if (quick) { event.preventDefault(); void quickPaste(quick.n, quick.plain); return; }
    const enter = resolvePopupEnter(event);
    if (enter) {
      if (!meta) {
        if (inField && !inSearch) return;
        if (onButton && !inSearch) return;
      }
      event.preventDefault();
      if (!selected) return;
      if (enter === "copy") void copySelected(selected);
      else void pasteItem(selected, enter === "plain");
      return;
    }
    if (key === "ArrowLeft" || key === "ArrowRight" || key === "ArrowUp" || key === "ArrowDown") {
      if (inField && !inSearch) return;
      if (onButton && !inSearch) return;
      // 搜索框内 ? ← → Home End ⇧←→ 归原生文本编辑；↑↓ 仍移动列表选中。
      if (inSearch && routePopupSearchFieldKey(event) === "native") return;
      event.preventDefault();
      const delta = key === "ArrowRight" || key === "ArrowDown" ? 1 : -1;
      moveSelection(delta, shift && (key === "ArrowLeft" || key === "ArrowRight"));
      return;
    }
    if (key === "Home" || key === "End") {
      if (inField) return;
      event.preventDefault();
      jump(key === "End" ? "last" : "first");
      return;
    }
    if (key === "PageUp" || key === "PageDown") {
      if (inField && !inSearch) return;
      if (onButton && !inSearch) return;
      event.preventDefault();
      const next = pagedIndex(selectedIndex, visible.length, key === "PageDown" ? 1 : -1);
      if (next >= 0) selectedId = visible[next].id;
      return;
    }
    if (key === " " || event.code === "Space") {
      if (inField || onButton || inSearch) return;
      if (meta) return;
      event.preventDefault();
      if (previewOpen) closePreview();
      else openPreview();
      return;
    }
    if (key === "Tab") {
      if (previewOpen) return;
      event.preventDefault();
      switchFocus();
      return;
    }
    if (key === "Delete" || key === "Backspace") {
      if (inSearch) {
        if ((qEl?.value ?? "") === "") { event.preventDefault(); softDeleteSelected(); }
        return;
      }
      if (inField || onButton) return;
      event.preventDefault();
      softDeleteSelected();
      return;
    }
    if (!inField && !meta && !event.ctrlKey && !alt && key.length === 1) {
      event.preventDefault();
      typeIntoSearch(key);
      return;
    }
  }

  function handleBlur() {
    if (isMockMode) return;
    if (dialogBusy || previewOpen || editOpen || renameOpen || filtersOpen || actionsOpen || shortcutsOpen ||
      snippetsOpen || organizeOpen || trashOpen || confirmOpen || importOpen || resultNotice !== null ||
      (queue.length > 0 && !stackHidden)) return;
    if (locked) return;
    void api.clipboardPopupHide().catch(() => undefined);
  }

  function centerSelected() {
    if (!cardsEl || !trackEl) return;
    const el = trackEl.querySelector<HTMLElement>(".clip-card.is-selected");
    if (!el) { trackEl.style.transform = "translateX(0px)"; return; }
    const viewW = cardsEl.clientWidth;
    const total = trackEl.scrollWidth;
    let offset = el.offsetLeft + el.offsetWidth / 2 - viewW / 2;
    offset = Math.max(0, Math.min(Math.max(0, total - viewW), offset));
    trackEl.style.transform = `translateX(${-offset}px)`;
  }

  $effect(() => {
    // 选中项变化才重新居中；aria-activedescendant 由模板绑定，不再手写 setAttribute 残留。
    const id = selected?.id;
    const count = visible.length;
    if (count < 0) return;
    if (id !== undefined) void tick().then(() => centerSelected());
  });

  /// 浮层打开：记录触发元素 / 移焦入浮层；关闭：把焦点还给触发元素或卡片区（原型 .is-return 焦点环）。
  $effect(() => {
    const kind = activeOverlayKind;
    const previous = lastOverlayKind;
    lastOverlayKind = kind;
    if (kind) {
      if (!previous) {
        const active = document.activeElement;
        overlayTrigger =
          active instanceof HTMLElement && active !== document.body && barEl?.contains(active) && !active.closest(".clip-pop, .clip-confirm-wrap")
            ? active
            : null;
      }
      cardsEl?.classList.remove("is-return");
      void tick().then(() => {
        if (activeOverlayKind !== kind) return;
        const root = overlayRoot(kind);
        if (root) focusOverlay(root);
      });
      return;
    }
    if (!previous) return;
    void tick().then(() => {
      if (activeOverlayKind || dismissed || locked) return;
      restoreMainFocus();
    });
  });

  $effect(() => {
    // 248 = 条 232 + 底边留白 16；浮层打开时窗口向上长高到底边固定。
    const height = overlayOpen ? 760 : 248;
    void api.clipboardPopupResize(height).catch(() => undefined);
  });

  $effect(() => {
    const id = previewOpen ? selected?.id : null;
    if (revealed && revealed.id !== id) clearReveal();
  });

  onMount(() => {
    void bootstrap();
    if (barEl) barEl.addEventListener("wheel", onWheel, { passive: false });
    const stopTheme = watchSystemScheme(() => applyColorScheme(currentTheme));
    if (!isMockMode) {
      const register = (promise: Promise<() => void>) => {
        void promise.then((unlisten) => unlisteners.push(unlisten)).catch(() => undefined);
      };
      register(listen("clipboard:changed", () => {
        if (locked) return;
        clearTimeout(refreshTimer);
        refreshTimer = setTimeout(() => { void loadList(); void loadMeta(); }, 150);
      }));
      register(listen<ClipStatus>("clipboard:status", (event) => {
        status = event.payload;
      }));
      register(listen("clipboard-popup:shown", () => {
        resetOnShow();
        void rehydrate();
      }));
      register(listen("clipboard-popup:blurred", () => {
        handleBlur();
      }));
      register(listen("settings:changed", () => {
        void refreshTheme();
      }));
      lockPoll = setInterval(() => void checkLock(), 6000);
    }
    return () => {
      if (barEl) barEl.removeEventListener("wheel", onWheel);
      stopTheme();
      clearTimeout(searchTimer);
      clearTimeout(refreshTimer);
      clearTimeout(wheelTimer);
      clearTimeout(toastTimer);
      clearTimeout(revealTimer);
      clearInterval(lockPoll);
      clearInterval(cooldownTimer);
      for (const unlisten of unlisteners) unlisten();
      unlisteners = [];
    };
  });
</script>

<svelte:window onkeydown={onKeydown} />

<div class="rd rd-clip rd-clip-s" class:clip-win={!isMockMode} class:clip-stage={isMockMode} data-od-id={aid("root")}>
  {#if isMockMode}
    <div class="clip-desk" aria-hidden="true" data-od-id={aid("desk")}></div>
  {/if}
  {#if dismissed && isMockMode}
    <button type="button" class="clip-recall" onclick={() => { dismissed = false; void rehydrate(); }}>
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8a5 5 0 1 1 1.6 3.7"/><path d="M3 11.6V8h3.6"/></svg>
      <span>按 <b>{clipboardHotkeyLabel}</b> 重新唤起剪贴板条</span>
    </button>
  {:else}
  <div class="clip-bar" bind:this={barEl} data-locked={locked ? "" : undefined} role="application" aria-label="一览剪贴板条" hidden={dismissed} data-od-id={aid("bar")}>
    <div class="clip-top" data-od-id={aid("top")}>
      <label class="clip-search" class:clip-search--wide={query.length > 0} data-od-id={aid("search")}>
        <svg viewBox="0 0 14 14" aria-hidden="true"><circle cx="6.2" cy="6.2" r="4"/><path d="m9.4 9.4 3 3"/></svg>
        <input class="clip-q" bind:this={qEl} type="search" placeholder="搜索剪贴板… ⌘F" aria-label="搜索剪贴板" spellcheck="false" autocomplete="off" bind:value={query} oninput={onQueryInput} disabled={locked} data-od-id={aid("search-input")} />
        <button type="button" class="clip-q-mode" title="切换搜索模式：混合 / 精确 / 模糊 / 正则" hidden={!query.trim()} onclick={cycleMode}>{MODE_LABEL[searchMode]}</button>
        <button type="button" class="clip-q-clear" aria-label="清除搜索" hidden={!query} onclick={clearSearch}>×</button>
      </label>
      <button type="button" class="clip-chip clip-chip--fav" class:is-on={favOnly} aria-pressed={favOnly} title="只看收藏 ⌘D 收藏选中项" onclick={toggleFavOnly} disabled={locked} data-od-id={aid("fav-chip")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.2 9.9 6l4.1.6-3 2.9.7 4.1L8 11.6l-3.7 2 .7-4.1-3-2.9L6.1 6z"/></svg>收藏</button>
      <span class="clip-vsep" aria-hidden="true"></span>
      <div class="clip-chips" role="group" aria-label="类型筛选">
        <button type="button" class="clip-chip" class:is-on={typeFilter === "all"} aria-pressed={typeFilter === "all"} onclick={() => chooseType("all")} disabled={locked} data-od-id={aid("type-all")}>全部</button>
        <button type="button" class="clip-chip" class:is-on={typeFilter === "text"} aria-pressed={typeFilter === "text"} onclick={() => chooseType("text")} disabled={locked} data-od-id={aid("type-text")}>文本</button>
        <button type="button" class="clip-chip" class:is-on={typeFilter === "link"} aria-pressed={typeFilter === "link"} onclick={() => chooseType("link")} disabled={locked} data-od-id={aid("type-link")}>链接</button>
        <button type="button" class="clip-chip" class:is-on={typeFilter === "image"} aria-pressed={typeFilter === "image"} onclick={() => chooseType("image")} disabled={locked}>图片</button>
        <button type="button" class="clip-chip" class:is-on={typeFilter === "file"} aria-pressed={typeFilter === "file"} onclick={() => chooseType("file")} disabled={locked}>文件</button>
      </div>
      <span class="clip-vsep" aria-hidden="true"></span>
      <div class="clip-chips clip-collchips" role="group" aria-label="集合">
        <button type="button" class="clip-chip" class:is-on={collectionFilter === null} aria-pressed={collectionFilter === null} onclick={() => chooseCollection(null)} disabled={locked} data-od-id={aid("coll-all")}>全部</button>
        {#each collections as collection, index (collection.id)}
          <button type="button" class="clip-chip" class:is-on={collectionFilter === collection.id} aria-pressed={collectionFilter === collection.id} onclick={() => chooseCollection(collection.id)} disabled={locked} data-od-id={index === 0 ? aid("coll-common") : undefined}>{collection.name}</button>
        {/each}
      </div>
      <span class="clip-spring"></span>
      <button type="button" class="clip-topbtn" title="片段：复用型文本模板" onclick={() => openSnippets(null)} disabled={locked} data-od-id={aid("snippets")}><svg viewBox="0 0 14 14" aria-hidden="true"><path d="M4.4 5 2.2 7l2.2 2M9.6 5l2.2 2-2.2 2M8 3.4 6 10.6"/></svg>片段</button>
      <button type="button" class="clip-help" aria-label="快捷键速查" title="快捷键速查（?）" onclick={() => { if (previewOpen) closePreview(); shortcutsOpen = true; }} data-od-id={aid("help")}>?</button>
    </div>
    <div class="clip-cards" class:clip-cards--focus-ring={anchorKey === "default" || anchorKey === "search"} bind:this={cardsEl} role="listbox" aria-label="剪贴板条目" tabindex="0" hidden={visible.length === 0} aria-activedescendant={selected ? `clip-card-${selected.id}` : undefined} data-od-id={aid("cards")}>
      <div class="clip-track" bind:this={trackEl}>
        {#each visible as item, index (item.id)}
          <PopupCard
            {item}
            {index}
            {query}
            quickPaste={quickPasteOn}
            selected={selected?.id === item.id}
            multiIndex={queue.indexOf(item.id)}
            onSelect={selectItem}
            onPaste={(target) => void pasteItem(target, false)}
            onFav={(target) => void toggleFav(target)}
            onActions={openActionsFor}
          />
        {/each}
      </div>
    </div>
    <div class="clip-empty" hidden={!showNoResult} data-od-id={aid("empty-noresult")}>
      <div class="clip-empty-title"><svg class="clip-empty-ico" viewBox="0 0 16 16" aria-hidden="true"><circle cx="6.8" cy="6.8" r="4"/><path d="m10 10 3.4 3.4"/></svg><span>{searchError ? `搜索出错：${searchError}` : query.trim() ? `没有匹配 “${query.trim()}” 的内容` : "没有匹配当前筛选的内容"}</span></div>
      <div class="clip-empty-sub">输入即搜 · 大小写不敏感 · 空格分词 AND · 可叠加筛选条件</div>
      <div class="clip-empty-actions"><button type="button" class="clip-btn clip-btn--sm" onclick={() => { if (query) clearSearch(); else resetAllFilters(); }}>清除搜索（Esc）</button><button type="button" class="clip-btn clip-btn--sm" onclick={() => (shortcutsOpen = true)}>查看快捷键</button></div>
    </div>
    <div class="clip-empty clip-s-empty" hidden={!showPausedEmpty} data-od-id={aid("empty-paused")}>
      <div class="clip-empty-title"><svg class="clip-empty-ico is-warn" viewBox="0 0 16 16" aria-hidden="true"><rect x="4.2" y="3.2" width="2.6" height="9.6" rx=".8" fill="currentColor" stroke="none"/><rect x="9.2" y="3.2" width="2.6" height="9.6" rx=".8" fill="currentColor" stroke="none"/></svg>监听已暂停</div>
      <div class="clip-empty-sub">暂停期间不会记录新的复制内容；恢复后继续采集，已有历史不受影响。</div>
      <div class="clip-empty-actions"><button type="button" class="clip-btn clip-btn--sm clip-btn--tint" onclick={() => void togglePause()}>恢复监听（⌘T）</button><button type="button" class="clip-btn clip-btn--sm" onclick={() => void openMainPanel()}>打开主面板</button></div>
    </div>
    <div class="clip-empty clip-s-empty" hidden={!showFailed} data-od-id={aid("empty-failed")}>
      <div class="clip-empty-title"><svg class="clip-empty-ico is-error" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.2 14.2 13.2H1.8z"/><path d="M8 6.4v3.4M8 11.5v.2"/></svg>读取剪贴板失败</div>
      <div class="clip-empty-sub">历史库可能正被其他进程占用或已损坏；搜索词与筛选会保留。</div>
      <div class="clip-empty-actions"><button type="button" class="clip-btn clip-btn--sm clip-btn--primary" onclick={() => void rehydrate()}>重试</button><button type="button" class="clip-btn clip-btn--sm" onclick={() => void openMainPanel()}>打开主面板查看</button></div>
    </div>
    <div class="clip-empty clip-s-empty" hidden={!showNoHistory} data-od-id={aid("empty-nohistory")}>
      <div class="clip-empty-title">还没有剪贴板记录</div>
      <div class="clip-steps">
        <span class="clip-step"><span class="clip-step-num">1</span>复制任意文字或图片</span>
        <span class="clip-step-arrow" aria-hidden="true">→</span>
        <span class="clip-step"><span class="clip-step-num">2</span>按 <kbd>{clipboardHotkeyLabel}</kbd> 唤起本条</span>
        <span class="clip-step-arrow" aria-hidden="true">→</span>
        <span class="clip-step"><span class="clip-step-num">3</span>用 <kbd>↵</kbd> 粘贴回原应用</span>
      </div>
      <div class="clip-empty-actions"><button type="button" class="clip-btn clip-btn--sm" onclick={() => void openMainPanel()}>打开主面板</button><button type="button" class="clip-btn clip-btn--sm" onclick={() => (shortcutsOpen = true)}>查看快捷键</button></div>
    </div>
    <div class="clip-empty" hidden={!showFavEmpty} data-od-id={aid("empty")}>
      <div class="clip-empty-title"><svg class="clip-empty-ico" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.2 9.9 6l4.1.6-3 2.9.7 4.1L8 11.6l-3.7 2 .7-4.1-3-2.9L6.1 6z"/></svg>还没有收藏</div>
      <div class="clip-empty-sub">按 ⌘D 收藏常用内容，收藏后按「置顶项位置」重排并保持当前选中</div>
      <div class="clip-empty-actions"><button type="button" class="clip-btn clip-btn--sm" onclick={() => { resetAllFilters(); qEl?.focus(); }}>查看全部（Esc）</button><button type="button" class="clip-btn clip-btn--sm" onclick={() => (shortcutsOpen = true)}>查看快捷键</button></div>
    </div>
    <div class="clip-foot" data-od-id={aid("foot")}>
      {#if canPaste}
        <div class="clip-keys" data-od-id={aid("keys")}><span><kbd>↑↓</kbd> 选择</span><span><kbd>↵</kbd> 粘贴</span><span><kbd>⇧↵</kbd> 纯文本</span><span><kbd>⌘F</kbd> 搜索</span><span><kbd>⌘1–9</kbd> 快贴</span><span><kbd>?</kbd> 速查</span></div>
      {:else}
        <span class="clip-fallback"><svg class="clip-ficon" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6"/><path d="M8 4.6v4M8 11.1v.2"/></svg><span>直接粘贴需要辅助功能权限 · <button type="button" class="clip-linkbtn" onclick={() => void api.openAccessibilitySettings()}>去开启</button><span class="clip-fallback-sep">｜</span><button type="button" class="clip-linkbtn" onclick={() => { if (selected) void copySelected(selected); }}>仅复制</button></span></span>
      {/if}
      <div class="clip-footnote"><b>{favOnly ? "收藏" : collectionFilter !== null ? (collections.find((entry) => entry.id === collectionFilter)?.name ?? "—") : "全部"}</b><span class="dot">·</span><span>{selectedIndex >= 0 ? selectedIndex + 1 : 0} / {visible.length}</span></div>
    </div>
    {#if locked}
      <LockZone formOpen={lockFormOpen} bind:passcode message={lockCooldown > 0 ? `请 ${lockCooldown} 秒后再试` : lockMessage} error={lockError} busy={unlocking} cooldown={lockCooldown} aid={aid} onUnlockClick={() => { lockFormOpen = true; lockMessage = ""; lockError = false; }} onCancel={() => { lockFormOpen = false; passcode = ""; lockMessage = ""; lockError = false; }} onSubmit={(code) => void submitUnlock(code)} />
    {/if}
  </div>

  <div class="clip-paused-banner" hidden={!(status?.paused && !locked && !dismissed)} data-od-id={aid("paused-banner")}><span class="clip-paused-dot"></span>采集已暂停 · <kbd>⌘T</kbd> 恢复</div>

  {#if query.trim() && !previewOpen && !filtersOpen && !actionsOpen && !shortcutsOpen && !snippetsOpen && !organizeOpen && !trashOpen && !confirmOpen && !importOpen && resultNotice === null}
    <div class="clip-search-pop" data-od-id={aid("search-pop")}>
      <span class="clip-suggest-lbl" data-od-id={aid("suggest-label")}>建议</span>
      {#each searchSuggestions as suggestion, index (suggestion.key)}
        <button type="button" class="clip-fchip" onclick={suggestion.apply} data-od-id={aid(`suggest-${index}`)}>{suggestion.label}{#if suggestion.count !== null}<span class="n">{suggestion.count}</span>{/if}</button>
      {/each}
    </div>
  {/if}

  {#if previewOpen && selected}
    <PreviewPop
      item={selected}
      revealed={revealed?.id === selected.id ? revealed : null}
      {query}
      aid={aid}
      onClose={closePreview}
      onToggleFav={() => selected && void toggleFav(selected)}
      onCopy={() => selected && void copySelected(selected)}
      onPaste={() => selected && void pasteItem(selected, false)}
      onToggleReveal={() => void toggleReveal()}
      onCopyOcr={() => { if (selected?.ocr_text) void api.clipboardPasteText(selected.ocr_text, "copy").then((result) => flash(result.message || "已复制图片文字")).catch(() => flash("复制失败")); }}
    />
  {/if}

  {#if editOpen && selected}
    <EditRenamePop mode="edit" sub={editSub} bind:value={editValue} error={editError} busy={editBusy} onSave={() => void saveEdit()} onCancel={() => (editOpen = false)} />
  {/if}
  {#if renameOpen && selected}
    <EditRenamePop mode="rename" sub={renameSub} bind:value={renameValue} error={renameError} busy={renameBusy} onSave={() => void saveRename()} onCancel={() => (renameOpen = false)} />
  {/if}

  {#if filtersOpen}
    <FiltersPop
      {typeFilter}
      {favOnly}
      {sourceFilter}
      {tagFilter}
      {collectionFilter}
      {sortMode}
      {sources}
      {tags}
      {collections}
      shownCount={visible.length}
      aid={aid}
      onType={chooseType}
      onSource={(value) => { sourceFilter = value; void loadList(); }}
      onTag={(value) => { tagFilter = value; void loadList(); }}
      onCollection={chooseCollection}
      onSort={(value) => { sortMode = value; }}
      onFavOnly={(value) => { favOnly = value; void loadList(); }}
      onReset={() => { resetAllFilters(); }}
      onClose={() => (filtersOpen = false)}
    />
  {/if}

  {#if actionsOpen}
    <ActionsPop selected={selected} onAction={handleAction} onClose={() => (actionsOpen = false)} aid={aid} />
  {/if}

  {#if shortcutsOpen}
    <ShortcutsPop onClose={() => (shortcutsOpen = false)} />
  {/if}

  {#if showStack}
    <StackPop
      {queue}
      {itemsById}
      busy={stackBusy}
      aid={aid}
      onPasteOne={(id) => void pasteQueueOne(id)}
      onRemove={removeFromQueue}
      onClear={clearQueue}
      onPasteNext={() => void pasteQueueNext()}
      onPasteAll={() => void pasteQueueAll()}
      onClose={() => (stackHidden = true)}
    />
  {/if}

  {#if snippetsOpen}
    <SnippetsPop
      {snippets}
      startEditor={snippetStartEditor}
      aid={aid}
      onClose={() => (snippetsOpen = false)}
      onPaste={(snippet, rendered) => void pasteSnippet(snippet, rendered)}
      onCopy={(_snippet, rendered) => void copySnippet(rendered)}
      onSave={saveSnippet}
      onDelete={deleteSnippet}
    />
  {/if}

  {#if organizeOpen && selected}
    <OrganizePop item={selected} allTags={tags} {collections} aid={aid} onClose={() => (organizeOpen = false)} onSave={saveOrganize} onCreateCollection={createCollection} onDeleteCollection={deleteCollection} />
  {/if}

  {#if trashOpen}
    <TrashPop items={trash} loading={trashLoading} aid={aid} onRestore={(ids) => void restoreTrash(ids)} onClearAll={() => void clearTrash()} onClose={() => (trashOpen = false)} />
  {/if}

  {#if confirmOpen}
    <div class="clip-confirm-wrap" role="dialog" aria-live="polite" aria-label="破坏性操作确认" data-od-id={aid("wrap")}>
      <div class="clip-confirm clip-s-confirm" data-od-id={aid("card")}>
        <div class="clip-s-cf-head">
          <span class="clip-s-cf-ico" class:is-busy={confirmBusy}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.6h10M6 4.6V3.2h4v1.4M4.2 4.6l.6 8.4h6.4l.6-8.4"/></svg></span>
          <h2>{confirmBusy ? "正在移入最近删除…" : "删除所选条目？"}</h2>
        </div>
        <p class="clip-s-cf-lead">{confirmBusy ? `正在处理 ${confirmIds.length} 条内容，请稍候。` : `${confirmIds.length} 条内容将移入最近删除，7 天内可恢复，不会影响其它历史。`}</p>
        <div class="clip-s-cf-ctx">
          {#each confirmItems.slice(0, 4) as item, index (item.id)}
            <div class="clip-s-cf-line"><span class="clip-s-cf-num">{index + 1}</span><b>{sourceName(item)}</b><span class="tag">{typeLabel(item)}</span><span class="clip-s-cf-txt">{item.name || item.preview}</span></div>
          {/each}
          {#if confirmItems.length > 4}<div class="clip-s-cf-line"><span class="clip-s-cf-txt">… 另外 {confirmItems.length - 4} 条</span></div>{/if}
        </div>
        {#if confirmBusy}
          <div class="clip-s-prog">
            <div class="clip-s-prog-top"><span>正在处理…</span><b>{confirmProgress}%</b></div>
            <div class="clip-s-prog-bar"><i style={`width:${confirmProgress}%`}></i></div>
          </div>
        {/if}
        <div class="clip-actions">
          <button type="button" class="clip-btn" disabled={confirmBusy} onclick={() => (confirmOpen = false)}>取消</button>
          <button type="button" class="clip-btn clip-btn--danger-solid" disabled={confirmBusy} onclick={() => void runConfirmDelete()}>移入最近删除</button>
        </div>
      </div>
    </div>
  {/if}

  {#if importOpen || resultNotice}
    <ImportPop
      preview={importOpen ? importPreview : null}
      busy={importBusy}
      progress={importProgress}
      result={resultNotice}
      aid={aid}
      onClose={() => { if (!importBusy) { importOpen = false; importPreview = null; } }}
      onCancel={() => { if (!importBusy) { importOpen = false; importPreview = null; } }}
      onConfirm={() => void confirmImport()}
      onReveal={(path) => void revealPath(path)}
      onResultClose={() => (resultNotice = null)}
    />
  {/if}

  {/if}
  <div class="clip-toast" role="status" aria-live="polite" hidden={!toast} data-od-id={aid("toast")}>{toast}</div>
</div>
