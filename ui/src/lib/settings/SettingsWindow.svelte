<script lang="ts">
  /// 设置窗口壳：侧栏 + 搜索 + 路由 + 页容器（760×540，契约 §1/§8）。
  /// 数据只从 api.ts 取；写只走 settings_patch（本地先改、服务端回包再校正，失败回滚）。
  import { onMount, tick, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Sidebar from "./Sidebar.svelte";
  import SearchBox from "./SearchBox.svelte";
  import { SECTIONS, isSectionId, sectionById } from "./catalog";
  import GeneralPage from "./pages/GeneralPage.svelte";
  import AppearancePage from "./pages/AppearancePage.svelte";
  import ClipboardPage from "./pages/ClipboardPage.svelte";
  import BillingPage from "./pages/BillingPage.svelte";
  import CapturePage from "./pages/CapturePage.svelte";
  import NotificationsPage from "./pages/NotificationsPage.svelte";
  import AboutPage from "./pages/AboutPage.svelte";
  import TokenPage from "./pages/TokenPage.svelte";
  import SystemPage from "./pages/SystemPage.svelte";
  import PermissionsPage from "./pages/PermissionsPage.svelte";
  import ComingSoonPage from "./pages/ComingSoonPage.svelte";
  import { mergeInto } from "./patch";
  import { applyColorScheme, watchSystemScheme } from "./theme";
  import { isMockMode } from "../mock";
  import {
    aboutInfo,
    autostartGet,
    autostartSet,
    billingClearCredential,
    billingSaveCredential,
    billingSetEnabled,
    clipboardClear,
    clipboardStorage,
    notifyPreview,
    notifySoundDelete,
    notifySoundList,
    notifySoundPreview,
    notifySoundUpload,
    pickFile,
    providerRows,
    quitApp,
    settingsGet,
    settingsMigrationStatus,
    settingsPatch,
    settingsResetSection,
    settingsRestoreBackup,
    permissionsSnapshot,
  } from "./api";
  import type {
    AboutInfo,
    ClipStorage,
    DeepPartial,
    PermissionState,
    SectionId,
    Settings,
    SoundEntry,
  } from "./types";
  import type { ProviderRowState } from "./api";

  let { initialTab = null }: { initialTab?: string | null } = $props();

  /// initialTab 只作初值：窗口重建时 URL 决定落地页，之后由侧栏接管。
  let tab = $state<SectionId>(untrack(() => (isSectionId(initialTab) ? initialTab : "general")));
  let settings = $state<Settings | null>(null);
  let autostart = $state<{ enabled: boolean; reason?: string | null }>({ enabled: false });
  let storage = $state<ClipStorage | null>(null);
  let providers = $state<ProviderRowState[]>([]);
  let permissions = $state<PermissionState[]>([]);
  let sounds = $state<SoundEntry[]>([]);
  let soundsError = $state("");
  let about = $state<AboutInfo | null>(null);
  let migration = $state<{ version: number; report: unknown; error?: string | null } | null>(null);
  let loading = $state(true);
  let error = $state("");
  let errorLeaving = $state(false);
  let seq = 0;
  let errorTimer: ReturnType<typeof setTimeout> | undefined;
  let closed = $state(false);
  let searchBox = $state<{ focusSearch: () => void; clearQuery: () => void; hasContent: () => boolean } | undefined>();

  /// 辅助区块（设置本体之外的命令）：任一失败只标在对应区块上，不阻塞设置渲染与编辑。
  type AuxKey = "autostart" | "storage" | "providers" | "permissions" | "about" | "migration";
  const AUX_LABELS: Record<AuxKey, string> = {
    autostart: "开机自启状态",
    storage: "剪贴板存储",
    providers: "Provider 实例",
    permissions: "权限状态",
    about: "版本信息",
    migration: "设置迁移状态",
  };
  let auxErrors = $state<Partial<Record<AuxKey, string>>>({});
  let auxRetrying = $state(false);
  let auxSeq = 0;

  const auxErrorKeys = $derived(Object.keys(auxErrors) as AuxKey[]);
  const hasAuxErrors = $derived(auxErrorKeys.length > 0);
  const auxErrorLabels = $derived(auxErrorKeys.map((key) => AUX_LABELS[key]).join("、"));
  const auxErrorDetail = $derived(auxErrorKeys.map((key) => `${AUX_LABELS[key]}：${auxErrors[key]}`).join("\n"));

  function describe(reason: unknown): string {
    return reason instanceof Error ? reason.message : String(reason);
  }

  const notificationPermission = $derived(permissions.find((item) => item.kind === "notifications") ?? null);

  function notify(message: string) {
    errorLeaving = false;
    error = message;
    clearTimeout(errorTimer);
    errorTimer = setTimeout(() => (errorLeaving = true), 4200);
  }

  /// 到期先播 100ms 淡出（.toast.leaving），animationend 再卸载；新 toast 取消退场并重计时。
  function finishToastExit() {
    error = "";
    errorLeaving = false;
  }

  /// 保存并返回是否落盘成功：热键页等需要在保存后立即回读 / 重注册的调用方 await 它。
  async function patch(value: DeepPartial<Settings>): Promise<boolean> {
    if (!settings) return false;
    const previous = settings;
    settings = mergeInto(settings, value);
    const mine = ++seq;
    try {
      const next = await settingsPatch(value);
      if (mine === seq) settings = next;
      return true;
    } catch (reason) {
      if (mine === seq) {
        settings = previous;
        notify(`保存失败：${reason}`);
      }
      return false;
    }
  }

  async function bootstrap() {
    loading = true;
    errorLeaving = false;
    error = "";
    try {
      settings = await settingsGet();
    } catch (reason) {
      errorLeaving = false;
      error = `读取设置失败：${reason}`;
      loading = false;
      return;
    }
    loading = false;
    // 设置本体已可渲染；其余命令各自降级，绝不把整窗拖进「读取设置失败」。
    void loadAux();
  }

  /// 辅助区块并行拉取：allSettled，成功项覆盖、失败项记入顶部可见提示（保留上次成功值）。
  async function loadAux(): Promise<void> {
    const mine = ++auxSeq;
    auxRetrying = true;
    const [auto, store, billing, perms, info, migrationInfo] = await Promise.allSettled([
      autostartGet(),
      clipboardStorage(),
      providerRows(),
      permissionsSnapshot(),
      aboutInfo(),
      settingsMigrationStatus(),
    ]);
    if (mine !== auxSeq) return;
    const next: Partial<Record<AuxKey, string>> = {};
    if (auto.status === "fulfilled") autostart = auto.value;
    else next.autostart = describe(auto.reason);
    if (store.status === "fulfilled") storage = store.value;
    else next.storage = describe(store.reason);
    if (billing.status === "fulfilled") providers = billing.value;
    else next.providers = describe(billing.reason);
    if (perms.status === "fulfilled") permissions = perms.value;
    else next.permissions = describe(perms.reason);
    if (info.status === "fulfilled") about = info.value;
    else next.about = describe(info.reason);
    if (migrationInfo.status === "fulfilled") migration = migrationInfo.value;
    else next.migration = describe(migrationInfo.reason);
    auxErrors = next;
    auxRetrying = false;
    await loadSounds();
  }

  /// 音效库失败不拖垮整个设置页：清空列表并显式报错（绝不回落 mock 音效）。
  async function loadSounds() {
    try {
      sounds = await notifySoundList();
      soundsError = "";
    } catch (reason) {
      sounds = [];
      soundsError = String(reason);
    }
  }

  async function previewSound(id: string) {
    try {
      await notifySoundPreview(id);
    } catch (reason) {
      notify(`试听音效失败：${reason}`);
    }
  }

  async function previewEvent(event: string) {
    try {
      await notifyPreview(event);
    } catch (reason) {
      notify(`试听通知失败：${reason}`);
    }
  }

  /// 上传：先走系统文件选择器拿到真实路径，再交给后端校验 / 复制；取消不算错误。
  async function chooseSound() {
    let path: string | null = null;
    try {
      path = await pickFile();
    } catch (reason) {
      notify(`选择音效文件失败：${reason}`);
      return;
    }
    if (!path) return;
    try {
      sounds = await notifySoundUpload(path);
      soundsError = "";
      notify("已添加自定义音效");
    } catch (reason) {
      notify(`上传音效失败：${reason}`);
    }
  }

  async function removeSound(id: string) {
    try {
      sounds = await notifySoundDelete(id);
      notify("已删除自定义音效");
    } catch (reason) {
      notify(`删除音效失败：${reason}`);
    }
  }

  onMount(() => {
    bootstrap();
    const stopTheme = watchSystemScheme(() => {
      if (settings) applyColorScheme(settings.appearance.theme);
    });
    /// 后端写成功后广播 section 列表；设置窗口自己也订阅，保证双入口（额度页/托盘）一致。
    let unlisten: (() => void) | undefined;
    if (!isMockMode) {
      listen("settings:changed", () => bootstrap())
        .then((off) => (unlisten = off))
        .catch((reason) => console.warn("订阅 settings:changed 失败：", reason));
    }
    return () => {
      stopTheme();
      unlisten?.();
    };
  });

  $effect(() => {
    if (settings) applyColorScheme(settings.appearance.theme);
  });

  function select(next: SectionId) {
    tab = next;
  }

  async function navigate(next: SectionId, key: string) {
    tab = next;
    await tick();
    const node = key ? document.getElementById(`row-${key}`) : null;
    if (node) {
      node.scrollIntoView({ block: "center", behavior: "smooth" });
      node.setAttribute("data-hit", "1");
      setTimeout(() => node?.removeAttribute("data-hit"), 1600);
    } else if (key) {
      notify(`已跳到「${sectionById(next)?.label ?? next}」页`);
    }
  }

  async function setAutostart(enabled: boolean) {
    autostart = { enabled, reason: null };
    try {
      const result = await autostartSet(enabled);
      autostart = result;
      patch({ general: { launchAtStartup: result.enabled } });
      if (result.reason) notify(result.reason);
    } catch (reason) {
      autostart = { enabled: !enabled, reason: String(reason) };
      notify(`自启动注册失败：${reason}`);
    }
  }

  async function clearClipboard() {
    try {
      await clipboardClear();
      storage = await clipboardStorage();
      notify("已清空剪贴板历史");
    } catch (reason) {
      notify(`清空剪贴板失败：${reason}`);
    }
  }

  async function refreshPermissions() {
    permissions = await permissionsSnapshot();
  }

  async function toggleInstance(id: string, enabled: boolean): Promise<boolean> {
    try {
      providers = await billingSetEnabled(id, enabled);
      return true;
    } catch (reason) {
      notify(`切换 Provider 启用失败：${reason}`);
      return false;
    }
  }

  async function saveCredential(id: string, credential: string): Promise<boolean> {
    try {
      providers = await billingSaveCredential(id, credential);
      notify("凭据已保存，正在重新查询");
      return true;
    } catch (reason) {
      notify(`保存凭据失败：${reason}`);
      return false;
    }
  }

  async function clearCredential(id: string): Promise<boolean> {
    try {
      providers = await billingClearCredential(id);
      notify("凭据已清除，保留启用状态");
      return true;
    } catch (reason) {
      notify(`清除凭据失败：${reason}`);
      return false;
    }
  }

  async function resetNotifications() {
    try {
      seq += 1;
      settings = await settingsResetSection("notifications");
      notify("通知偏好已恢复默认");
    } catch (reason) {
      notify(`恢复默认失败：${reason}`);
    }
  }

  async function restoreBackup() {
    try {
      seq += 1;
      settings = await settingsRestoreBackup();
      notify("已从 settings.json.bak 恢复");
    } catch (reason) {
      notify(`恢复备份失败：${reason}`);
    }
  }

  async function quit() {
    try {
      await quitApp();
    } catch (reason) {
      notify(`退出应用失败：${reason}`);
    }
  }

  /// 关闭设置窗：真实 Tauri 调窗口 API；浏览器 mock 没有窗口可关，翻成本地关闭态（DOM 可验证）。
  async function closeWindow() {
    if (closed) return;
    if (isMockMode) {
      closed = true;
      return;
    }
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().close();
    } catch (reason) {
      notify(`关闭窗口失败：${reason}`);
    }
  }

  /// 设置窗快捷键（契约 C13）：⌘F 聚焦并选中搜索词；Esc 先清空搜索、再按一次关窗；⌘W 关窗。
  /// 录制器在录制中用 capture 阶段拦下按键，不会走到这里。
  function onWindowKeydown(event: KeyboardEvent) {
    if (closed || event.defaultPrevented) return;
    const key = event.key.toLowerCase();
    if (event.metaKey && !event.altKey && !event.ctrlKey && !event.shiftKey) {
      if (key === "f") {
        event.preventDefault();
        searchBox?.focusSearch();
        return;
      }
      if (key === "w") {
        event.preventDefault();
        void closeWindow();
        return;
      }
    }
    if (event.key === "Escape") {
      if (searchBox?.hasContent()) {
        event.preventDefault();
        searchBox.clearQuery();
        return;
      }
      event.preventDefault();
      void closeWindow();
    }
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="settings" class:closed data-window-closed={closed ? "true" : "false"} data-testid="settings-window">
  <Sidebar current={tab} onselect={select} />

  <div class="main">
    <div class="toolbar" data-tauri-drag-region>
      <span class="spring" data-tauri-drag-region></span>
      <SearchBox onselect={navigate} bind:this={searchBox} />
    </div>

    <div class="scroll">
      {#if settings && hasAuxErrors}
        <div class="aux-warning" role="status" title={auxErrorDetail}>
          <span>部分信息读取失败：{auxErrorLabels}</span>
          <button type="button" class="retry aux-retry" disabled={auxRetrying} onclick={() => void loadAux()}>
            {auxRetrying ? "重试中…" : "重试"}
          </button>
        </div>
      {/if}
      {#if loading && !settings}
        <p class="state-hint">正在读取设置…</p>
      {:else if !settings}
        <div class="state-error">
          <p class="state-hint danger">设置读取失败，未显示任何缓存或示例数据。</p>
          {#if error}<p class="state-detail">{error}</p>{/if}
          <button type="button" class="retry" onclick={() => void bootstrap()}>重试</button>
        </div>
      {:else if tab === "general"}
        <GeneralPage {settings} {patch} {autostart} onAutostart={setAutostart} />
      {:else if tab === "appearance"}
        <AppearancePage {settings} {patch} />
      {:else if tab === "clipboard"}
        <ClipboardPage {settings} {patch} {storage} onClear={clearClipboard} />
      {:else if tab === "providers"}
        <BillingPage
          {settings}
          {patch}
          providers={providers}
          onToggle={toggleInstance}
          onSaveCredential={saveCredential}
          onClearCredential={clearCredential}
        />
      {:else if tab === "capture"}
        <CapturePage {settings} {patch} />
      {:else if tab === "notifications"}
        <NotificationsPage
          {settings}
          {patch}
          {sounds}
          {soundsError}
          permission={notificationPermission}
          onPreview={previewEvent}
          onPickSound={chooseSound}
          onPreviewSound={previewSound}
          onDeleteSound={removeSound}
          onReset={resetNotifications}
        />
      {:else if tab === "token"}
        <TokenPage />
      {:else if tab === "system"}
        <SystemPage {settings} {patch} />
      {:else if tab === "permissions"}
        <PermissionsPage {permissions} onRefresh={refreshPermissions} />
      {:else if tab === "about"}
        <AboutPage
          {settings}
          {about}
          {migration}
          onRestore={restoreBackup}
          onQuit={quit}
          onChecked={() => patch({ update: { lastCheckAt: Date.now() } })}
        />
      {:else}
        <ComingSoonPage section={sectionById(tab) ?? SECTIONS[0]} />
      {/if}
    </div>

    {#if error}
      <div class="toast" class:leaving={errorLeaving} role="status" onanimationend={() => { if (errorLeaving) finishToastExit(); }}>{error}</div>
    {/if}
  </div>
</div>

{#if closed}
  <div class="closed-state" data-testid="settings-closed" role="status">设置窗口已关闭</div>
{/if}

<style>
  /* 设置窗口：原生 UnderWindowBackground 毛玻璃（NSVisualEffectView）之上只叠薄 veil；
     侧栏用 --sidebar、主区用 --pane；透明标题栏（Overlay）由原生保住红黄绿按钮。 */
  .settings {
    display: flex;
    height: 100vh;
    width: 100vw;
    overflow: hidden;
    background: var(--pane);
    color: var(--ink);
    border-radius: 12px;
  }

  .settings.closed { display: none; }

  .closed-state {
    display: grid;
    place-items: center;
    height: 100vh;
    width: 100vw;
    background: var(--pane);
    color: var(--ink-3);
    font-size: 12px;
  }

  .main { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; }

  /* 顶部工具条：无面包屑（页面自己有标题），只留搜索与窗口拖动区。 */
  .toolbar {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 48px;
    padding: 10px 20px 4px 22px;
  }

  .spring { flex: 1 1 auto; align-self: stretch; }

  .scroll {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 4px 22px 24px;
    scrollbar-width: thin;
  }

  .scroll::-webkit-scrollbar { width: 8px; }
  .scroll::-webkit-scrollbar-thumb { background: color-mix(in srgb, var(--ink-3) 32%, transparent); border-radius: 4px; }
  .scroll::-webkit-scrollbar-track { background: transparent; }

  /* 辅助区块局部失败：主区顶部一条可重试提示，其余设置照常可编辑。 */
  .aux-warning {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 2px 0 10px;
    padding: 6px 10px;
    border: 1px solid color-mix(in srgb, var(--warning) 34%, var(--hairline));
    border-radius: 8px;
    background: var(--warning-tint);
    color: var(--ink-2);
    font-size: 11.5px;
    line-height: 1.45;
  }
  .aux-warning span { flex: 1 1 auto; min-width: 0; overflow-wrap: anywhere; }
  .aux-retry { flex: 0 0 auto; height: 24px; padding: 0 10px; }

  .state-hint { margin: 40px 0; text-align: center; font-size: 12px; color: var(--ink-3); }
  .state-hint.danger { color: var(--red); }

  .state-error { margin: 40px 0; display: flex; flex-direction: column; align-items: center; gap: 8px; }
  .state-error .state-hint { margin: 0; }
  .state-detail { margin: 0; max-width: 460px; text-align: center; font-size: 11.5px; color: var(--ink-3); overflow-wrap: anywhere; }
  .retry {
    font: inherit;
    font-size: 12px;
    height: 28px;
    padding: 0 14px;
    border-radius: 7px;
    border: 1px solid var(--hairline);
    background: var(--control);
    color: var(--ink);
    cursor: pointer;
  }
  .retry:hover { background: var(--raised); }

  /* toast：浅深色都用 --raised + --ink（旧版 invert 底 + on-accent 字在深色下对比不足）。 */
  .toast {
    position: absolute;
    left: 50%;
    bottom: 14px;
    transform: translateX(-50%);
    max-width: 420px;
    padding: 7px 12px;
    border-radius: 8px;
    border: 1px solid var(--hairline);
    background: var(--raised);
    color: var(--ink);
    font-size: 12px;
    box-shadow: var(--shadow-pop);
    z-index: 30;
    animation: yilan-toast-in 160ms var(--ease);
  }

  /* 退出仅淡出（100ms），动画结束由 onanimationend 卸载。 */
  .toast.leaving {
    animation: yilan-toast-out var(--dur-exit) var(--ease) forwards;
  }
</style>
