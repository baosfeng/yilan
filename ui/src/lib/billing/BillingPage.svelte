<script lang="ts">
  /// 额度域入口：数据加载 / 订阅 / 统一路由视图分发（docs/46 §2）。
  /// 样式直接复用原型域 CSS（billing.css / panel.css / panel-billing.css），不另抄一份。
  import { onMount, tick } from "svelte";
  import "../../../../.open-design/redesign/src/domains/billing.css";
  import "../../../../.open-design/redesign/src/domains/panel.css";
  import "../../../../.open-design/redesign/src/domains/panel-billing.css";
  import type { AlertPrefs, BillingSnapshot, InstanceView } from "./types";
  import * as api from "./api";
  import { isMockMode } from "../mock";
  import { route, navigate } from "../router.svelte";
  import {
    credentialReturnDetail,
    credentialReturnParams,
    detailForKind,
    detailIdOf,
    pickInstance,
    recoveryKey,
    resolveView,
  } from "./view-model";
  import BillingList from "./BillingList.svelte";
  import OllamaDetail from "./OllamaDetail.svelte";
  import MergedDetail from "./MergedDetail.svelte";
  import ProviderDetail from "./ProviderDetail.svelte";
  import UsageTrendScreen from "./UsageTrendScreen.svelte";
  import InstancesScreen from "./InstancesScreen.svelte";
  import CredentialDialog from "./CredentialDialog.svelte";
  import BillingLink from "./BillingLink.svelte";

  const view = $derived(resolveView(route.detail, route.params));
  const viewKey = $derived(detailIdOf(view));

  let snapshot = $state<BillingSnapshot | null>(null);
  let prefs = $state<AlertPrefs | null>(null);
  let prefsError = $state<string | null>(null);
  let loading = $state(true);
  let failure = $state<string | null>(null);
  let refreshing = $state(false);
  let aggregateOpen = $state(route.params.agg === "1");
  let toastText = $state<string | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let lastViewKey = "";

  const instances = $derived(snapshot?.instances ?? []);
  const nowMs = $derived(snapshot?.generated_ms ?? Date.now());
  const ollamaInstance = $derived(
    view.kind === "ollama" || view.kind === "usage" ? pickInstance(instances, "ollama", null) : null,
  );
  const providerInstance = $derived(
    view.kind === "provider" ? pickInstance(instances, view.detail.kind, view.instanceId) : null,
  );
  const credentialInstance = $derived.by((): InstanceView | null => {
    if (view.kind !== "credential") return null;
    if (view.instanceId) {
      const exact = instances.find((item) => item.id === view.instanceId);
      if (exact) return exact;
    }
    if (view.provider) {
      const byKind = instances.find((item) => item.kind === view.provider);
      if (byKind) return byKind;
    }
    return instances[0] ?? null;
  });

  const PREF_LABELS: Record<string, string> = { exhausted: "用尽 / 偏低", recovered: "恢复", recovery: "回升" };

  function errorText(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
  }

  function toast(message: string): void {
    toastText = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastText = null;
      toastTimer = undefined;
    }, 1800);
  }

  function fail(error: unknown): void {
    toast(errorText(error));
  }

  function instanceOf(id: string): InstanceView | undefined {
    return snapshot?.instances.find((item) => item.id === id);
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

  async function refreshSnapshot(): Promise<BillingSnapshot | null> {
    if (refreshing) return null;
    refreshing = true;
    try {
      const next = await api.billingRefresh(true);
      snapshot = next;
      failure = null;
      return next;
    } catch (error) {
      if (!snapshot) failure = errorText(error);
      return null;
    } finally {
      refreshing = false;
    }
  }

  async function refreshMain(): Promise<void> {
    if (refreshing) return;
    toast("正在刷新额度…");
    const next = await refreshSnapshot();
    if (next) toast(`已刷新 ${next.instances.length} 个实例 · ${next.aggregate.window_count} 窗口`);
    else toast("刷新失败 · 请稍后重试");
  }

  async function onretry(instanceId?: string): Promise<void> {
    toast("正在重试…");
    const next = await refreshSnapshot();
    if (!next) {
      toast("重试失败 · 请稍后重试");
      return;
    }
    const fresh = instanceId ? next.instances.find((item) => item.id === instanceId) : null;
    if (fresh && fresh.error_text) toast(`重试失败 · ${fresh.error_text}`);
    else toast("重试成功 · 已更新");
  }

  async function loadPrefs(): Promise<void> {
    try {
      prefs = await api.billingAlertPrefs();
      prefsError = null;
    } catch (error) {
      prefsError = errorText(error);
    }
  }

  async function setEnabled(id: string, enabled: boolean): Promise<void> {
    const inst = instanceOf(id);
    try {
      snapshot = await api.billingSetEnabled(id, enabled);
      toast(`「${inst?.title ?? "实例"}」已${enabled ? "启用" : "停用"}`);
    } catch (error) {
      fail(error);
    }
  }

  async function rename(id: string, title: string): Promise<void> {
    try {
      snapshot = await api.billingRenameInstance(id, title);
      toast(`已重命名为「${title}」`);
    } catch (error) {
      fail(error);
    }
  }

  async function remove(id: string): Promise<void> {
    const inst = instanceOf(id);
    try {
      snapshot = await api.billingRemoveInstance(id);
      toast(`已删除实例「${inst?.title ?? "实例"}」`);
    } catch (error) {
      fail(error);
    }
  }

  async function add(kind: string, slug: string, title: string): Promise<void> {
    try {
      snapshot = await api.billingAddInstance(kind, slug, title || undefined);
      toast(`已添加实例「${title}」· 待配置凭据`);
    } catch (error) {
      fail(error);
    }
  }

  async function clearCredential(id: string): Promise<void> {
    const inst = instanceOf(id);
    try {
      snapshot = await api.billingClearCredential(id);
      toast(`已清除「${inst?.title ?? "实例"}」凭据`);
    } catch (error) {
      fail(error);
    }
  }

  async function setRange(id: string, range: string): Promise<void> {
    try {
      snapshot = await api.billingSetRange(id, range);
    } catch (error) {
      fail(error);
    }
  }

  async function updatePrefs(patch: Partial<AlertPrefs>): Promise<void> {
    try {
      prefs = await api.billingSetAlertPrefs(patch);
      const keys = Object.keys(patch);
      if (keys.length === 1) {
        const key = keys[0];
        const value = (patch as Record<string, unknown>)[key];
        if (key in PREF_LABELS && typeof value === "boolean") {
          toast(`${PREF_LABELS[key]}提醒已${value ? "开启" : "关闭"}`);
        }
      }
    } catch (error) {
      fail(error);
    }
  }

  function openCredential(instanceId: string): void {
    const inst = instanceOf(instanceId);
    const from = view.kind === "credential" ? "instances" : detailIdOf(view);
    navigate("billing", {
      detail: "credential",
      params: { from, instance: instanceId, provider: inst?.kind ?? "" },
    });
  }

  function closeCredential(saved: boolean): void {
    if (view.kind !== "credential") {
      navigate("billing", { detail: "instances" });
      return;
    }
    const credView = view;
    const inst = credentialInstance;
    const target = credentialReturnDetail(credView.from);
    navigate("billing", { detail: target, params: credentialReturnParams(credView) });
    if (saved && inst) toast(`${inst.title} 已保存`);
  }

  async function saveCredential(credential: string): Promise<{ ok: boolean; error?: string }> {
    if (view.kind !== "credential" || !credentialInstance) {
      return { ok: false, error: "未找到要配置凭据的实例" };
    }
    const inst = credentialInstance;
    try {
      snapshot = await api.billingSaveCredential(inst.id, credential);
      if (inst.kind === "open-design") {
        try {
          sessionStorage.setItem(recoveryKey(inst.id), "1");
        } catch {
          /* sessionStorage 不可用时只是不显示恢复提示 */
        }
      }
      return { ok: true };
    } catch (error) {
      return { ok: false, error: errorText(error) };
    }
  }

  function openDetailFromRow(item: InstanceView): void {
    const detail = detailForKind(item.kind);
    const params: Record<string, string> = item.id !== item.kind ? { instance: item.id } : {};
    navigate("billing", { detail, params });
  }

  function goBack(): void {
    if (view.kind === "usage") {
      navigate("billing", { detail: "ollama" });
      return;
    }
    navigate("billing", { detail: null });
  }

  async function closePanel(): Promise<void> {
    if (isMockMode) {
      (document.activeElement as HTMLElement | null)?.blur();
      return;
    }
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().hide();
  }

  /// Esc：凭据弹层回来源页；二级详情回来源（usage-chart 回 Ollama 详情）；主屏收起面板。
  function onKeydown(event: KeyboardEvent): void {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    if (view.kind === "credential") {
      event.preventDefault();
      closeCredential(false);
      return;
    }
    if (view.kind !== "main") {
      event.preventDefault();
      goBack();
      return;
    }
    event.preventDefault();
    void closePanel();
  }

  /// 路由切到新视图时回到内容区顶部（凭据弹层不重置底下的实例列表滚动）。
  $effect(() => {
    const key = viewKey;
    if (key === lastViewKey) return;
    lastViewKey = key;
    if (view.kind === "credential") return;
    void tick().then(() => {
      const el = document.querySelector("#panel-content");
      if (el) el.scrollTop = 0;
    });
  });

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
</script>

<svelte:window onkeydown={onKeydown} />

{#if view.kind === "credential"}
  <div class="rd rd-billing" data-view="billing/credential-dialog" data-od-id="cd-root">
    <div class="bt-view bt-cred" data-od-id="cd-view">
      <div class="bt-under" aria-hidden="true" data-od-id="cd-under">
        <InstancesScreen
          {snapshot}
          {prefs}
          {prefsError}
          underlay={true}
          onback={() => {}}
          onenabled={() => {}}
          onrename={() => {}}
          oncredential={() => {}}
          onclear={() => {}}
          onremove={() => {}}
          onadd={() => {}}
          onprefs={() => {}}
          onretryprefs={() => {}}
          onrefresh={() => {}}
          ondetail={() => {}}
        />
      </div>
      {#if credentialInstance}
        <CredentialDialog instance={credentialInstance} onclose={closeCredential} onsave={saveCredential} />
      {/if}
    </div>
  </div>
{:else if view.kind === "instances"}
  {#if failure && !snapshot}
    <div class="rd rd-billing" data-view="billing/instances">
      <div class="bt-view">
        <header class="bt-bar">
          <BillingLink to={null} class="bt-back" title="返回额度" ariaLabel="返回额度"><span>额度</span></BillingLink>
          <h2 class="bt-h2">额度来源</h2>
        </header>
        <section class="bt-card bt-sec" data-testid="billing-failed">
          <div class="bt-shead"><span class="bt-sectitle">额度数据不可用</span></div>
          <p class="bt-note">{failure}</p>
          <div class="bt-actionsrow"><button type="button" class="bt-btn primary sm" onclick={() => load()}>重试</button></div>
        </section>
      </div>
    </div>
  {:else}
    <InstancesScreen
      {snapshot}
      {prefs}
      {prefsError}
      onback={goBack}
      onenabled={setEnabled}
      onrename={rename}
      oncredential={openCredential}
      onclear={clearCredential}
      onremove={remove}
      onadd={add}
      onprefs={updatePrefs}
      onretryprefs={() => void loadPrefs()}
      onrefresh={refreshSnapshot}
      ondetail={openDetailFromRow}
      ontoast={toast}
      toastText={toastText}
    />
  {/if}
{:else if view.kind === "ollama"}
  <OllamaDetail
    instance={ollamaInstance}
    {nowMs}
    onrange={(range) => {
      if (ollamaInstance) void setRange(ollamaInstance.id, range);
    }}
    onrefresh={refreshSnapshot}
    ontoast={toast}
    toastText={toastText}
  />
{:else if view.kind === "merged"}
  <MergedDetail
    {snapshot}
    provider={view.provider}
    {nowMs}
    oncredential={openCredential}
    onretry={onretry}
    toastText={toastText}
  />
{:else if view.kind === "usage"}
  <UsageTrendScreen
    usage={ollamaInstance?.usage ?? null}
    title={ollamaInstance?.title ?? "Ollama"}
    activeRange={ollamaInstance?.range ?? "24h"}
    onrange={(range) => {
      if (ollamaInstance) void setRange(ollamaInstance.id, range);
    }}
    onrefresh={refreshSnapshot}
    ontoast={toast}
    toastText={toastText}
  />
{:else if view.kind === "provider"}
  <ProviderDetail
    detail={view.detail}
    instance={providerInstance}
    {snapshot}
    {nowMs}
    onrefresh={refreshSnapshot}
    ontoast={toast}
    toastText={toastText}
  />
{:else}
  <BillingList
    {snapshot}
    {loading}
    {failure}
    {refreshing}
    {aggregateOpen}
    {nowMs}
    onrefresh={refreshMain}
    ontoggleAggregate={() => (aggregateOpen = !aggregateOpen)}
    onretry={() => load()}
    onretrycard={onretry}
    oncredential={openCredential}
    toastText={toastText}
  />
{/if}
