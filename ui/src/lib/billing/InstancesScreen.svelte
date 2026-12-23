<script lang="ts">
  /// instances 二级页（原型 billing--instances）：多实例增删改 + 每家凭据配置/替换/清除 + 提醒开关。
  /// underlay=true 时只渲染凭据弹层底下的静态实例列表（原型 billing--credential-dialog 的 bt-under）。
  import type { AlertPrefs, BillingSnapshot, InstanceView } from "./types";
  import { PROVIDERS, isValidSlug, providerMeta } from "./providers";
  import Icon from "./Icon.svelte";
  import BillingLink from "./BillingLink.svelte";
  import BillingToast from "./BillingToast.svelte";
  import InstanceRow from "./InstanceRow.svelte";

  let {
    snapshot,
    prefs,
    prefsError,
    onenabled,
    onrename,
    oncredential,
    onclear,
    onremove,
    onadd,
    onprefs,
    onretryprefs,
    onrefresh,
    ondetail,
    ontoast = () => {},
    underlay = false,
    toastText = null,
  }: {
    snapshot: BillingSnapshot | null;
    prefs: AlertPrefs | null;
    prefsError: string | null;
    onback: () => void;
    onenabled: (id: string, enabled: boolean) => void;
    onrename: (id: string, title: string) => void;
    oncredential: (id: string) => void;
    onclear: (id: string) => void;
    onremove: (id: string) => void;
    onadd: (kind: string, slug: string, title: string) => void;
    onprefs: (patch: Partial<AlertPrefs>) => void;
    onretryprefs: () => void;
    onrefresh: () => Promise<unknown> | void;
    ondetail: (item: InstanceView) => void;
    ontoast?: (message: string) => void;
    underlay?: boolean;
    toastText?: string | null;
  } = $props();

  const instances = $derived(snapshot?.instances ?? []);
  const configuredCount = $derived(instances.filter((item) => item.configured).length);
  const bi = (name: string): string | undefined => (underlay ? undefined : name);

  let adding = $state(false);
  let addKind = $state("ollama");
  let addSlug = $state("");
  let addTitle = $state("");
  let lastKind = "ollama";
  let refreshing = $state(false);

  const slugError = $derived.by(() => {
    const slug = addSlug.trim();
    if (!adding) return "";
    if (!slug) return "要一个 slug 才能与同 provider 的默认实例区分";
    if (!isValidSlug(slug)) return "slug 只能用小写字母 / 数字 / 连字符，最长 24 位";
    if (instances.some((item) => item.id === `${addKind}::${slug}`)) return "这个 slug 已经存在";
    return "";
  });

  function openAdd(): void {
    adding = true;
    addKind = lastKind;
    addSlug = "";
    addTitle = "";
  }

  function submitAdd(): void {
    if (slugError) return;
    const kind = addKind;
    const slug = addSlug.trim();
    const title = addTitle.trim() || `${providerMeta(kind).name} · ${slug}`;
    lastKind = kind;
    adding = false;
    addSlug = "";
    addTitle = "";
    onadd(kind, slug, title);
  }

  function togglePref(key: "exhausted" | "recovered" | "recovery"): void {
    if (!prefs) return;
    onprefs({ [key]: !prefs[key] });
  }

  async function refreshNow(): Promise<void> {
    if (refreshing) return;
    refreshing = true;
    ontoast("正在刷新额度…");
    const next = await onrefresh();
    refreshing = false;
    ontoast(next ? "已刷新额度 · 刚刚更新" : "刷新失败 · 请稍后重试");
  }
</script>

{#snippet content()}
  <header class="bt-bar" data-od-id={underlay ? "cd-under-bar" : "bi-bar"}>
    <BillingLink to={null} class="bt-back" title="返回额度" ariaLabel="返回额度" anchorId={bi("bi-back")}>
      <Icon name="chevron-left" size={13} /><span>额度</span>
    </BillingLink>
    <h2 class="bt-h2" data-od-id={bi("bi-title")}>额度来源</h2>
    <span class="bt-count" data-od-id={bi("bi-count")}>{configuredCount} / {instances.length} 已配置</span>
    <button
      type="button"
      class="bt-iconbtn bt-push"
      class:is-spinning={refreshing}
      id={underlay ? undefined : "bt-refresh"}
      aria-label="刷新额度"
      title="刷新额度"
      disabled={refreshing}
      onclick={refreshNow}
      data-od-id={bi("bi-refresh")}
    ><Icon name="refresh" size={14} /></button>
  </header>

  <section class="bt-card bt-prefs" aria-label="提醒开关" data-od-id={underlay ? "cd-under-prefs" : "bi-prefs"}>
    <div class="bt-ghead" data-od-id={bi("bi-prefs-head")}>
      <span class="bt-gtitle">数据源</span>
      <span class="bt-gsub">提醒开关 · 同一额度同周期只提醒一次</span>
    </div>
    {#if prefs}
      <div class="bt-prefrow" data-od-id={bi("bi-prefrow")}>
        <button type="button" class="bt-chip" class:on={prefs.exhausted} data-pref="exhausted" aria-pressed={prefs.exhausted} onclick={() => togglePref("exhausted")} data-od-id={bi("bi-pref-exhausted")}>
          <i class="bt-dot"></i>用尽 / 偏低
        </button>
        <button type="button" class="bt-chip" class:on={prefs.recovered} data-pref="recovered" aria-pressed={prefs.recovered} onclick={() => togglePref("recovered")} data-od-id={bi("bi-pref-recovered")}>
          <i class="bt-dot"></i>恢复
        </button>
        <button type="button" class="bt-chip" class:on={prefs.recovery} data-pref="recovery" aria-pressed={prefs.recovery} onclick={() => togglePref("recovery")} data-od-id={bi("bi-pref-recovery")}>
          <i class="bt-dot"></i>回升
        </button>
        <label class="bt-thr" class:off={!prefs.recovery} data-od-id={bi("bi-thr")}>
          回升 ≥
          <input
            type="number"
            min="1"
            max="50"
            value={prefs.recovery_min_percent}
            inputmode="numeric"
            aria-label="回升提醒阈值（百分点）"
            disabled={!prefs.recovery}
            onchange={(event) => {
              const raw = Number((event.currentTarget as HTMLInputElement).value);
              const clamped = Math.min(50, Math.max(1, Math.round(Number.isFinite(raw) ? raw : 10)));
              (event.currentTarget as HTMLInputElement).value = String(clamped);
              onprefs({ recovery_min_percent: clamped });
            }}
          />
          个百分点
        </label>
      </div>
    {:else if prefsError}
      <div class="bt-prefrow" role="alert">
        <span class="bt-gsub">提醒偏好读取失败：{prefsError}</span>
        <button type="button" class="bt-mini" onclick={onretryprefs}>重试</button>
      </div>
    {:else}
      <div class="bt-prefrow"><span class="bt-gsub">读取提醒偏好…</span></div>
    {/if}
  </section>

  <section class="bt-card bt-listcard" aria-label="额度实例" data-od-id={underlay ? "cd-under-listcard" : "bi-listcard"}>
    <div class="bt-listhead bt-ghead" data-od-id={bi("bi-listhead")}>
      <span class="bt-gtitle">实例</span>
      <span class="bt-gsub">未配置只在「已启用」后才会出现在额度页 · 点名称查看详情</span>
    </div>
    <div class="bt-list" id={underlay ? undefined : "bt-list"} data-od-id={bi("bi-list")}>
      {#each instances as item (item.id)}
        <InstanceRow
          {item}
          {ondetail}
          {onenabled}
          {onrename}
          {oncredential}
          {onclear}
          {onremove}
        />
      {/each}
    </div>
    {#if !underlay}
      {#if adding}
        <div class="bt-addform">
          <div class="bt-addrow">
            <select bind:value={addKind} aria-label="provider" onchange={() => (lastKind = addKind)}>
              {#each PROVIDERS as provider (provider.kind)}
                <option value={provider.kind}>{provider.name}</option>
              {/each}
            </select>
            <input
              bind:value={addSlug}
              id="bt-addslug"
              type="text"
              placeholder="slug（如 work）"
              aria-label="实例 slug"
              autocomplete="off"
              spellcheck="false"
              onkeydown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  submitAdd();
                }
                if (event.key === "Escape") {
                  event.stopPropagation();
                  adding = false;
                }
              }}
            />
            <input
              bind:value={addTitle}
              id="bt-addtitle"
              type="text"
              placeholder="标题（可选）"
              aria-label="实例标题"
              autocomplete="off"
              onkeydown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  submitAdd();
                }
                if (event.key === "Escape") {
                  event.stopPropagation();
                  adding = false;
                }
              }}
            />
          </div>
          <div class="bt-adderr" class:show={!!slugError} role="alert">{slugError}</div>
          <div class="bt-addactions">
            <button type="button" class="bt-mini primary" disabled={!!slugError} onclick={submitAdd} data-testid="instance-add-submit">添加</button>
            <button type="button" class="bt-mini" onclick={() => (adding = false)}>取消</button>
          </div>
        </div>
      {:else}
        <button type="button" class="bt-addbtn" onclick={openAdd} data-testid="instance-add"><Icon name="plus" size={13} />添加实例</button>
      {/if}
    {/if}
  </section>
{/snippet}

{#if underlay}
  {@render content()}
{:else}
  <div class="rd rd-billing" data-view="billing/instances" data-od-id="bi-root">
    <div class="bt-view" data-od-id="bi-view">
      {@render content()}
      <BillingToast variant="billing" text={toastText} anchorId="bi-toast" />
    </div>
  </div>
{/if}
