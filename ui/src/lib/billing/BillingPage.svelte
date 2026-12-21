<script lang="ts">
  /// 额度页：页头 28 + 聚合带 32 + 可滚动卡片列表（内容预算 524pt，一屏 5 张收起卡）。
  /// 数据只经 api.ts；DEV 浏览器走 mock，Tauri 里走后端命令并订阅推送。
  import { onMount, tick } from "svelte";
  import type { AlertPrefs, BillingSnapshot } from "./types";
  import { isExpandable } from "./types";
  import { groupInstances } from "./merge";
  import * as api from "./api";
  import { isMockMode } from "../mock";
  import { formatClock } from "./format";
  import Icon from "./Icon.svelte";
  import AggregateBand from "./AggregateBand.svelte";
  import BillingHead from "./BillingHead.svelte";
  import InstanceCard from "./InstanceCard.svelte";
  import MergedCard from "./MergedCard.svelte";
  import InstancesScreen from "./InstancesScreen.svelte";
  import CredentialDialog from "./CredentialDialog.svelte";

  // 开发/截图直达：?tab=billing&screen=instances / &expand=ollama / &agg=1 / &cred=deepseek / &case=fresh
  const params = new URLSearchParams(location.search);
  let screen = $state<"list" | "instances">(params.get("screen") === "instances" ? "instances" : "list");
  let expandedId = $state<string | null>(params.get("expand"));
  let aggregateOpen = $state(params.get("agg") === "1");
  let credentialId = $state<string | null>(params.get("cred"));
  let snapshot = $state<BillingSnapshot | null>(null);
  let prefs = $state<AlertPrefs | null>(null);
  let prefsError = $state<string | null>(null);
  let loading = $state(true);
  let failure = $state<string | null>(null);
  let refreshing = $state(false);
  let toastText = $state<string | null>(null);
  let toastLeaving = $state(false);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;

  const visible = $derived((snapshot?.instances ?? []).filter((item) => item.visible));
  /// 同 provider 的多个可见实例合成一张卡；单实例仍走原 InstanceCard。
  const groups = $derived(groupInstances(visible));
  const nowMs = $derived(snapshot?.generated_ms ?? Date.now());
  const configuredCount = $derived((snapshot?.instances ?? []).filter((item) => item.configured).length);
  const totalCount = $derived(snapshot?.instances.length ?? 0);
  const credentialInstance = $derived(
    credentialId ? (snapshot?.instances.find((item) => item.id === credentialId) ?? null) : null,
  );

  function toast(message: string): void {
    toastLeaving = false;
    toastText = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toastLeaving = true), 1800);
  }

  /// 到期先播 100ms 淡出（.toast.leaving），animationend 再卸载；新 toast 取消退场并重计时。
  function finishToastExit(): void {
    toastText = null;
    toastLeaving = false;
  }

  function fail(error: unknown): void {
    toast(error instanceof Error ? error.message : String(error));
  }

  function errorText(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
  }

  async function load(): Promise<void> {
    loading = true;
    try {
      snapshot = await api.billingSnapshot();
      failure = null;
    } catch (error) {
      failure = errorText(error);
    }
    loading = false;
  }

  async function refresh(): Promise<void> {
    if (refreshing) return;
    refreshing = true;
    try {
      snapshot = await api.billingRefresh(true);
      failure = null;
    } catch (error) {
      failure = errorText(error);
      fail(error);
    }
    refreshing = false;
  }

  async function loadPrefs(): Promise<void> {
    try {
      prefs = await api.billingAlertPrefs();
      prefsError = null;
    } catch (error) {
      prefsError = errorText(error);
    }
  }

  async function retry(): Promise<void> {
    toast("正在重试…");
    await refresh();
  }

  function toggle(id: string): void {
    const instance = snapshot?.instances.find((item) => item.id === id);
    if (!instance || !isExpandable(instance)) return;
    expandedId = expandedId === id ? null : id;
  }

  function toggleGroup(key: string): void {
    expandedId = expandedId === key ? null : key;
  }

  async function setRange(id: string, range: string): Promise<void> {
    try {
      snapshot = await api.billingSetRange(id, range);
    } catch (error) {
      fail(error);
    }
  }

  async function saveCredential(credential: string): Promise<void> {
    if (!credentialId) return;
    const id = credentialId;
    const instance = snapshot?.instances.find((item) => item.id === id);
    try {
      snapshot = await api.billingSaveCredential(id, credential);
      credentialId = null;
      toast(`${instance?.title ?? "凭据"} 已保存`);
    } catch (error) {
      fail(error);
    }
  }

  async function clearCredential(id: string): Promise<void> {
    try {
      snapshot = await api.billingClearCredential(id);
      toast("已清除凭据");
    } catch (error) {
      fail(error);
    }
  }

  async function setEnabled(id: string, enabled: boolean): Promise<void> {
    try {
      snapshot = await api.billingSetEnabled(id, enabled);
    } catch (error) {
      fail(error);
    }
  }

  async function rename(id: string, title: string): Promise<void> {
    try {
      snapshot = await api.billingRenameInstance(id, title);
    } catch (error) {
      fail(error);
    }
  }

  async function remove(id: string): Promise<void> {
    try {
      snapshot = await api.billingRemoveInstance(id);
      toast("已删除实例");
    } catch (error) {
      fail(error);
    }
  }

  async function add(kind: string, slug: string, title: string): Promise<void> {
    try {
      snapshot = await api.billingAddInstance(kind, slug, title || undefined);
      toast("已添加实例");
    } catch (error) {
      fail(error);
    }
  }

  async function updatePrefs(patch: Partial<AlertPrefs>): Promise<void> {
    try {
      prefs = await api.billingSetAlertPrefs(patch);
    } catch (error) {
      fail(error);
    }
  }

  /// 展开后把卡片滚进视野（点列表末尾的卡不会只露出半张）。
  $effect(() => {
    const id = expandedId;
    /// 依赖快照：首屏快照晚于 URL 参数到达，卡片还没挂到 DOM 时要等它就位再滚。
    if (!snapshot) return;
    if (!id) return;
    const el = document.querySelector<HTMLElement>(`[data-instance="${id}"]`);
    if (!el) return;
    void tick().then(() => el.scrollIntoView({ block: "nearest" }));
  });

  function openInstances(): void {
    screen = "instances";
    if (prefs == null) void loadPrefs();
  }

  async function closePanel(): Promise<void> {
    if (isMockMode) {
      (document.activeElement as HTMLElement | null)?.blur();
      return;
    }
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().hide();
  }

  /// Esc：先关凭据弹层，再退出二级页，最后才是收起面板（与 Token 页一致）。
  function onKeydown(event: KeyboardEvent): void {
    if (event.key !== "Escape") return;
    if (credentialId) {
      event.preventDefault();
      credentialId = null;
      return;
    }
    if (screen === "instances") {
      event.preventDefault();
      screen = "list";
      return;
    }
    event.preventDefault();
    void closePanel();
  }

  onMount(() => {
    void load();
    void loadPrefs();
    let disposed = false;
    let stop: (() => void) | undefined;
    api
      .subscribeBilling((next) => (snapshot = next))
      .then((unlisten) => (disposed ? unlisten() : (stop = unlisten)))
      .catch((reason) => console.warn("订阅额度更新失败：", reason));
    return () => {
      disposed = true;
      stop?.();
      if (toastTimer) clearTimeout(toastTimer);
    };
  });

  const generated = $derived(snapshot ? formatClock(snapshot.generated_ms) : "—");
  const emptyTitle = $derived(
    configuredCount === 0 ? "还没有配置任何额度来源" : "没有可显示的额度来源",
  );
  const emptyHint = $derived(
    totalCount === 0
      ? "添加一个 provider 并填入凭据后，这里会显示余额与限额。"
      : configuredCount === 0
        ? `${totalCount} 个来源等待配置凭据（API Key 或 Cookie），只保存在本机密文存储。`
        : "已配置的来源都被停用了，去「额度来源」里启用。",
  );
</script>

<svelte:window onkeydown={onKeydown} />

<div class="page" data-testid="billing-page">
  {#if screen === "instances"}
    {#if failure}
      <div class="failed" data-testid="billing-failed">
        <p class="failed-title">额度数据不可用</p>
        <p class="failed-sub">{failure}</p>
        <div class="failed-actions">
          <button type="button" class="retry-wide" onclick={() => load()}>重试</button>
          <button type="button" class="retry-wide" onclick={() => (screen = "list")}>返回额度</button>
        </div>
      </div>
    {:else}
      <InstancesScreen
        {snapshot}
        {prefs}
        {prefsError}
        onback={() => (screen = "list")}
        onenabled={setEnabled}
        onrename={rename}
        oncredential={(id) => (credentialId = id)}
        onclear={clearCredential}
        onremove={remove}
        onadd={add}
        onprefs={updatePrefs}
        onretryprefs={loadPrefs}
        onrefresh={refresh}
      />
    {/if}
  {:else}
    <BillingHead
      {generated}
      paused={snapshot?.paused ?? false}
      {refreshing}
      onmanage={openInstances}
      onrefresh={refresh}
    />

    {#if snapshot}
      <AggregateBand
        aggregate={snapshot.aggregate}
        instances={snapshot.instances}
        paused={snapshot.paused}
        retryAfterMs={snapshot.retry_after_ms}
        open={aggregateOpen}
        ontoggle={() => (aggregateOpen = !aggregateOpen)}
      />
    {/if}

    <div class="list" data-testid="billing-list">
      {#if failure}
        <div class="failed" data-testid="billing-failed">
          <p class="failed-title">额度数据不可用</p>
          <p class="failed-sub">{failure}</p>
          <button type="button" class="retry-wide" onclick={() => load()}>重试</button>
        </div>
      {:else if groups.length > 0}
        {#each groups as group (group.key)}
          {#if group.merged}
            <MergedCard
              {group}
              expanded={expandedId === group.key}
              ontoggle={() => toggleGroup(group.key)}
              onretry={retry}
              oncredential={(id) => (credentialId = id)}
              {nowMs}
            />
          {:else}
            {@const item = group.instances[0]}
            <InstanceCard
              instance={item}
              expanded={expandedId === item.id}
              ontoggle={() => toggle(item.id)}
              onretry={retry}
              onrange={(range) => setRange(item.id, range)}
              oncredential={() => (credentialId = item.id)}
              {nowMs}
            />
          {/if}
        {/each}
      {:else if !loading && snapshot}
        <div class="empty" data-testid="billing-empty">
          <span class="empty-ico"><Icon name="shield" size={20} /></span>
          <p class="empty-title">{emptyTitle}</p>
          <p class="empty-hint">{emptyHint}</p>
          <button type="button" class="primary" onclick={openInstances}>去管理额度来源</button>
        </div>
      {:else}
        <div class="placeholder">加载额度…</div>
      {/if}
    </div>
  {/if}

  {#if credentialInstance}
    <CredentialDialog
      instance={credentialInstance}
      onclose={() => (credentialId = null)}
      onsave={saveCredential}
    />
  {/if}

  {#if toastText}
    <div class="toast" class:leaving={toastLeaving} data-testid="billing-toast" onanimationend={() => { if (toastLeaving) finishToastExit(); }}>{toastText}</div>
  {/if}
</div>

<style>
  .page {
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
    position: relative;
  }

  /* 内层滚动列表：底部 18px 渐隐提示还有内容（设计规格 §6.7）。
     底部 padding 18px 让滚到底时最后一张卡完整露出，不被渐隐吃掉。 */
  .list {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 4px;
    padding-right: 2px;
    padding-bottom: 14px;
    -webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - 14px), transparent 100%);
    mask-image: linear-gradient(to bottom, #000 calc(100% - 14px), transparent 100%);
  }

  .list::-webkit-scrollbar { width: 0; }

  .placeholder {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    color: var(--ink-3);
  }

  .failed {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    text-align: center;
  }

  .failed-title { margin: 0; font-size: 12.5px; font-weight: 600; color: var(--ink); }
  .failed-sub { margin: 0; font-size: 11.5px; line-height: 1.5; color: var(--ink-3); max-width: 380px; }

  .failed-actions { display: flex; gap: 8px; }

  .retry-wide {
    font: inherit;
    font-size: 11.5px;
    height: 26px;
    padding: 0 12px;
    border-radius: var(--r-control);
    border: 0.5px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    cursor: pointer;
  }

  .empty {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    text-align: center;
    padding: 0 20px;
  }

  .empty-ico {
    width: 40px;
    height: 40px;
    border-radius: 12px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: color-mix(in srgb, var(--ink-3) 12%, transparent);
    color: var(--ink-2);
  }

  .empty-title {
    margin: 0;
    font-size: 12.5px;
    font-weight: 650;
    color: var(--ink);
  }

  .empty-hint {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.55;
    color: var(--ink-3);
    max-width: 320px;
  }

  .primary {
    margin-top: 6px;
    font: inherit;
    font-size: 12px;
    height: 28px;
    padding: 0 14px;
    border: 0;
    border-radius: var(--r-control);
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
    cursor: pointer;
  }

  .toast {
    position: absolute;
    left: 50%;
    bottom: 10px;
    transform: translateX(-50%);
    background: var(--raised);
    color: var(--ink);
    border: 0.5px solid var(--hairline-strong);
    box-shadow: var(--shadow-pop);
    font-size: 11.5px;
    padding: 6px 12px;
    border-radius: 8px;
    white-space: nowrap;
    pointer-events: none;
    z-index: 30;
    animation: yilan-toast-in 160ms var(--ease);
  }

  /* 退出仅淡出（100ms），动画结束由 onanimationend 卸载。 */
  .toast.leaving {
    animation: yilan-toast-out var(--dur-exit) var(--ease) forwards;
  }
</style>
