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
  let seq = 0;
  let errorTimer: ReturnType<typeof setTimeout> | undefined;

  const section = $derived(sectionById(tab));
  const notificationPermission = $derived(permissions.find((item) => item.kind === "notifications") ?? null);

  function notify(message: string) {
    error = message;
    clearTimeout(errorTimer);
    errorTimer = setTimeout(() => (error = ""), 4200);
  }

  function patch(value: DeepPartial<Settings>) {
    if (!settings) return;
    const previous = settings;
    settings = mergeInto(settings, value);
    const mine = ++seq;
    settingsPatch(value)
      .then((next) => {
        if (mine === seq) settings = next;
      })
      .catch((reason) => {
        if (mine === seq) {
          settings = previous;
          notify(`保存失败：${reason}`);
        }
      });
  }

  async function bootstrap() {
    try {
      const [next, auto, store, billing, perms, info, migrationInfo] = await Promise.all([
        settingsGet(),
        autostartGet(),
        clipboardStorage(),
        providerRows(),
        permissionsSnapshot(),
        aboutInfo(),
        settingsMigrationStatus(),
      ]);
      settings = next;
      autostart = auto;
      storage = store;
      providers = billing;
      permissions = perms;
      about = info;
      migration = migrationInfo;
      await loadSounds();
    } catch (reason) {
      error = `读取设置失败：${reason}`;
    } finally {
      loading = false;
    }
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
      listen("settings:changed", () => bootstrap()).then((off) => (unlisten = off)).catch(() => {});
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
    await clipboardClear();
    storage = await clipboardStorage();
    notify("已清空剪贴板历史");
  }

  async function refreshPermissions() {
    permissions = await permissionsSnapshot();
  }

  async function toggleInstance(id: string, enabled: boolean) {
    providers = await billingSetEnabled(id, enabled);
  }

  async function saveCredential(id: string, credential: string) {
    providers = await billingSaveCredential(id, credential);
    notify("凭据已保存，正在重新查询");
  }

  async function clearCredential(id: string) {
    providers = await billingClearCredential(id);
    notify("凭据已清除，保留启用状态");
  }

  async function resetNotifications() {
    seq += 1;
    settings = await settingsResetSection("notifications");
    notify("通知偏好已恢复默认");
  }

  async function restoreBackup() {
    seq += 1;
    settings = await settingsRestoreBackup();
    notify("已从 settings.json.bak 恢复");
  }

  async function quit() {
    await quitApp();
  }
</script>

<div class="settings">
  <Sidebar current={tab} onselect={select} />

  <div class="main">
    <div class="toolbar">
      <span class="crumb">
        <span class="group">{section?.group ?? "常规"}</span>
        <span class="slash">/</span>
        <span class="page">{section?.label ?? "通用"}</span>
      </span>
      <SearchBox onselect={navigate} />
    </div>

    <div class="scroll">
      {#if loading && !settings}
        <p class="state-hint">正在读取设置…</p>
      {:else if !settings}
        <p class="state-hint danger">设置读取失败，请查看日志后重试。</p>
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
          onPreview={(event) => notifyPreview(event).then(() => {})}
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
        />
      {:else}
        <ComingSoonPage section={sectionById(tab) ?? SECTIONS[0]} />
      {/if}
    </div>

    {#if error}
      <div class="toast" role="status">{error}</div>
    {/if}
  </div>
</div>

<style>
  .settings {
    display: flex;
    height: 100vh;
    width: 100vw;
    overflow: hidden;
    background: var(--set-surface);
    color: var(--ink);
  }

  .main { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; }

  .toolbar {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 42px;
    padding: 0 18px;
    border-bottom: 1px solid var(--set-row-line);
  }

  .crumb { flex: 1 1 auto; min-width: 0; display: flex; align-items: center; gap: 5px; font-size: 11px; }
  .crumb .group { color: var(--ink-3); }
  .crumb .slash { color: var(--ink-3); }
  .crumb .page { color: var(--ink-2); font-weight: 600; }

  .scroll {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 16px 18px 22px;
    scrollbar-width: thin;
  }

  .scroll::-webkit-scrollbar { width: 8px; }
  .scroll::-webkit-scrollbar-thumb { background: color-mix(in srgb, var(--ink-3) 32%, transparent); border-radius: 4px; }
  .scroll::-webkit-scrollbar-track { background: transparent; }

  .state-hint { margin: 40px 0; text-align: center; font-size: 11.5px; color: var(--ink-3); }
  .state-hint.danger { color: var(--red); }

  .toast {
    position: absolute;
    left: 50%;
    bottom: 14px;
    transform: translateX(-50%);
    max-width: 420px;
    padding: 6px 12px;
    border-radius: 7px;
    background: color-mix(in srgb, var(--ink) 88%, transparent);
    color: var(--on-accent);
    font-size: 11px;
    box-shadow: 0 8px 20px rgba(15, 23, 42, 0.2);
    z-index: 30;
  }
</style>
