<script lang="ts">
  /// provider 详情页（原型 billing--detail-quota-*/balance-*/key-*/error-*）：
  /// quota（多窗口配额）/ balance（余额）/ key（Key 额度）/ error（查询失败，重试 loading→失败或恢复）。
  import { onMount } from "svelte";
  import type { BillingSnapshot, InstanceView, WindowView } from "./types";
  import { cardTone } from "./types";
  import type { ProviderDetailRef } from "./view-model";
  import { recoveryKey } from "./view-model";
  import { providerLetter, providerMeta } from "./providers";
  import { barWidth, formatAmount, formatClock, formatQuotaPercent, resetLine, windowUsageText } from "./format";
  import { paceForWindow, paceLabel, paceTitle } from "./pace";
  import Icon from "./Icon.svelte";
  import BillingLink from "./BillingLink.svelte";
  import BillingToast from "./BillingToast.svelte";

  let {
    detail,
    instance,
    snapshot,
    nowMs = Date.now(),
    onrefresh,
    ontoast,
    toastText = null,
  }: {
    detail: ProviderDetailRef;
    instance: InstanceView | null;
    snapshot: BillingSnapshot | null;
    nowMs?: number;
    onrefresh: () => Promise<BillingSnapshot | null>;
    ontoast: (message: string) => void;
    toastText?: string | null;
  } = $props();

  const kind = $derived(detail.kind);
  const variant = $derived(detail.variant);
  const meta = $derived(providerMeta(kind));
  const prefix = $derived(detail.anchorPrefix);
  const title = $derived(instance?.title ?? meta.name);
  const balance = $derived(instance?.balance ?? null);
  const windows = $derived(balance?.windows ?? []);
  const currency = $derived(balance?.currency ?? "USD");
  const tone = $derived(instance ? cardTone(instance) : "unavailable");
  const accountCount = $derived((snapshot?.instances ?? []).filter((item) => item.kind === kind && item.visible).length);

  /// 原型 data-od-id 前缀：仅已画原型的 7 家带前缀，通用 provider 不挂锚点。
  function A(name: string): string | undefined {
    return prefix ? `${prefix}-${name}` : undefined;
  }

  const errorView = $derived(
    variant === "error" ? (!instance || !!instance.error_text || !balance) : false,
  );
  const chip = $derived.by(() => {
    if (variant === "error") {
      return errorView ? { label: "查询失败", cls: "danger" } : { label: "查询成功", cls: "ok" };
    }
    if (!instance) return { label: "不可得", cls: "" };
    if (tone === "exhausted") return { label: "已限流", cls: "danger" };
    if (instance.error_text && !balance) return { label: "查询失败", cls: "danger" };
    if (tone === "danger" || tone === "warn") return { label: "偏低", cls: "warn" };
    if (tone === "normal") return { label: "正常", cls: "ok" };
    return { label: "不可得", cls: "" };
  });

  const minWindow = $derived.by(() => {
    let best: (typeof windows)[number] | null = null;
    let bestValue: number | null = null;
    for (const w of windows) {
      const remaining = w.remaining;
      if (remaining == null) continue;
      if (bestValue == null || remaining < bestValue) {
        best = w;
        bestValue = remaining;
      }
    }
    return best;
  });
  const badgeWindow = $derived(windows.find((w) => !!w.badge) ?? null);
  const exhaustedError = $derived(variant === "quota" && tone === "exhausted" && !!badgeWindow);

  const hero = $derived.by(() => {
    if (variant === "balance") {
      const value = balance ? (balance.purchased ?? balance.included?.remaining ?? null) : null;
      return {
        value: formatAmount(value, currency),
        label: "账户余额",
        cur: balance?.currency ?? "—",
        cls: "",
        sub: "余额型 · 无周期窗口 · 无重置时间",
        showSub: true,
      };
    }
    if (variant === "key") {
      const w = windows[0] ?? null;
      const usedText = w ? windowUsageText(w) || "已用 —" : "已用 —";
      return {
        value: formatQuotaPercent(w?.remaining),
        label: "Key 额度剩余",
        cur: balance?.currency ?? "—",
        cls: tone === "danger" || tone === "exhausted" ? "danger" : tone === "warn" ? "warn" : "",
        sub: `${usedText} · ${resetLine(w?.resets_at_ms ?? null, nowMs)}`,
        showSub: true,
      };
    }
    const value = formatQuotaPercent(minWindow?.remaining);
    const label = minWindow
      ? windows.length === 1
        ? `${minWindow.title}剩余`
        : `最低剩余 · ${minWindow.title}`
      : "最低剩余";
    const cls = tone === "danger" || tone === "exhausted" ? "danger" : tone === "warn" ? "warn" : "";
    let sub = "";
    if (windows.length === 1) {
      const w = windows[0];
      sub = `${windowUsageText(w) || "已用 —"} · ${resetLine(w.resets_at_ms, nowMs)} · 单窗口（${w.title}）`;
    } else if (windows.length > 1) {
      sub = `${windows.length} 个周期窗口 · ${windows.map((w) => w.title).join(" / ")} · 该来源只提供额度百分比`;
    }
    return { value, label, cur: balance?.currency ?? "USD", cls, sub, showSub: kind !== "claude" && sub.length > 0 };
  });

  const stamp = $derived(instance?.last_success_ms != null ? `${formatClock(instance.last_success_ms)} 更新` : "—");
  const updatedText = $derived(instance?.last_success_ms != null ? formatClock(instance.last_success_ms) : "—");
  const lastSuccessText = $derived(instance?.last_success_ms != null ? formatClock(instance.last_success_ms) : "—（从未成功）");
  const credentialField = $derived(kind === "open-design" ? "__Secure-better-auth.session_token" : meta.credentialHint);

  const legend = $derived(
    kind === "claude"
      ? "竖线 = 均匀消耗线 · ↑ 超前 / ↓ 落后 · 额外用量为金额额度"
      : "竖线 = 均匀消耗线（按窗口已过时间）· ↑ 超前 = 消耗快于均匀节奏 · ↓ 落后",
  );
  const balanceNote = $derived.by(() => {
    if (kind === "deepseek") {
      return "该来源为余额型：只返回账户余额，不提供周期性配额窗口、重置时间或用量明细，因此没有百分比进度条与重置倒计时。余额以来源返回的 CNY 金额为准，点击右上角刷新可重新查询。";
    }
    if (kind === "moonshot") {
      return "该来源为余额型：只返回账户余额，不提供周期性配额窗口、重置时间或用量明细，因此没有百分比进度条与重置倒计时。国内站与 api.moonshot.ai 国际站是同一 provider 的两个实例，可在「管理来源」中分别配置凭据。";
    }
    return "该来源为余额型：只返回账户余额，不提供周期性配额窗口、重置时间或用量明细。";
  });
  const keyWindow = $derived(windows[0] ?? null);
  const keyNote = $derived(
    `OpenRouter 返回的是 Key 额度：已用 ${formatAmount(keyWindow?.used ?? null, currency)} / 限额 ${formatAmount(keyWindow?.limit ?? null, currency)}，剩余 ${formatQuotaPercent(keyWindow?.remaining)}；没有重置周期，也不提供请求用量明细。`,
  );

  /// 失败态没有余额窗口；隐藏的「恢复后」区块仍保留两行占位（display:none，不显示数据），
  /// 让原型锚点 eo-wrow-1/2 在失败态也存在（与原型静态 DOM 同构）。
  const OK_PLACEHOLDERS: WindowView[] = [0, 1].map((i) => ({
    id: `placeholder-${i}`,
    title: "—",
    remaining: null,
    used: null,
    limit: null,
    unit: null,
    resets_at_ms: null,
    window_kind: null,
    duration_secs: null,
    cycle_id: null,
    badge: null,
    level: "unavailable",
  }));
  const okWindows = $derived(windows.length > 0 ? windows : OK_PLACEHOLDERS);

  function wrowAnchor(index: number): string | undefined {
    if (!prefix) return undefined;
    if (prefix === "cu") return index === 0 ? "cu-wrow" : undefined;
    if (prefix === "cl" || prefix === "cx") return index < (prefix === "cl" ? 5 : 2) ? `${prefix}-wrow-${index + 1}` : undefined;
    return undefined;
  }

  function credParams(): Record<string, string> {
    const params: Record<string, string> = { from: detail.viewId, provider: kind };
    if (instance) params.instance = instance.id;
    return params;
  }

  let refreshing = $state(false);
  let retrying = $state(false);
  let retryMessage = $state("");
  let retryKind = $state<"" | "ok" | "warn">("");
  let justRecovered = $state(false);

  function freshOf(next: BillingSnapshot | null): InstanceView | null {
    if (!next) return null;
    return next.instances.find((item) => item.id === instance?.id) ?? next.instances.find((item) => item.kind === kind) ?? null;
  }

  async function refreshNow(): Promise<void> {
    if (refreshing) return;
    refreshing = true;
    ontoast(`正在刷新 ${title} 额度…`);
    const next = await onrefresh();
    refreshing = false;
    const fresh = freshOf(next);
    if (!next || !fresh || fresh.error_text || !fresh.balance) {
      ontoast(`查询失败 · ${fresh?.error_text ?? "请稍后重试"}`);
      return;
    }
    if (variant === "balance") {
      const value = fresh.balance.purchased ?? fresh.balance.included?.remaining ?? null;
      ontoast(`已刷新 ${title} · 账户余额 ${formatAmount(value, fresh.balance.currency)}`);
    } else if (variant === "key") {
      ontoast(`已刷新 ${title} · Key 额度 ${formatQuotaPercent(fresh.balance.windows[0]?.remaining)}`);
    } else {
      ontoast(`已刷新 ${title} · ${fresh.balance.windows.length} 个窗口`);
    }
  }

  async function retry(): Promise<void> {
    if (retrying) return;
    retrying = true;
    retryKind = "";
    retryMessage = `正在重试 ${title} 查询…`;
    const next = await onrefresh();
    retrying = false;
    const fresh = freshOf(next);
    if (next && fresh && !fresh.error_text && fresh.balance) {
      retryKind = "ok";
      retryMessage = "重试成功 · 额度查询已恢复";
      ontoast(`重试成功 · 已恢复 ${title} 额度`);
    } else {
      retryKind = "warn";
      retryMessage = `重试完成 · 仍无法查询：${fresh?.error_text ?? instance?.error_text ?? "请稍后重试"}`;
      ontoast("重试失败 · 凭据仍无效，请更新凭据");
    }
  }

  onMount(() => {
    if (!instance) return;
    try {
      const key = recoveryKey(instance.id);
      if (sessionStorage.getItem(key) === "1") {
        sessionStorage.removeItem(key);
        justRecovered = true;
        ontoast(`凭据已更新 · ${title} 查询已恢复`);
      }
    } catch {
      /* sessionStorage 不可用时只是不显示恢复提示 */
    }
  });
</script>

<div class="rd rd-billing" data-view={`billing/detail-${detail.viewId}`} data-od-id={A("root")}>
  <div class="bt-view bt-detail" data-od-id={A("view")}>
    <header class="bt-bar" data-od-id={A("bar")}>
      <BillingLink to={null} class="bt-back" title="返回额度" ariaLabel="返回额度" anchorId={A("back")}>
        <Icon name="chevron-left" size={13} /><span>额度</span>
      </BillingLink>
      <h2 class="bt-h2" data-od-id={A("title")}>{title}</h2>
      <span class={`bt-chip ${chip.cls}`.trim()} data-chip data-od-id={A("chip")}>{chip.label}</span>
      <button
        type="button"
        class="bt-iconbtn bt-push"
        class:is-spinning={refreshing}
        aria-label={`刷新 ${title} 额度`}
        title="刷新额度"
        aria-busy={refreshing}
        disabled={refreshing}
        onclick={refreshNow}
        data-od-id={A("refresh")}
      ><Icon name="refresh" size={14} /></button>
    </header>

    <section class="bt-card bt-hcard" aria-label={`${title} 概览`} data-od-id={A("hero-card")}>
      <div class="bt-prov" data-od-id={A("prov")}>
        <span class={`bt-psym ${kind}`} aria-hidden="true">{providerLetter(kind)}</span>
        <span class="bt-pname" data-od-id={kind === "claude" ? A("prov-name") : undefined}>{title}</span>
        <span class="bt-pstamp" data-stamp>{stamp}</span>
      </div>
      {#if variant === "error"}
        <div data-errview data-od-id={A("errview")} hidden={!errorView}>
          <div class="bt-errbox">
            <Icon name="warning" size={13} />
            <span class="txt"><b>{instance?.error_text ?? "查询失败"}</b><br>错误类型 {instance?.error_kind ?? "—"} · 最近成功 {instance?.last_success_ms != null ? formatClock(instance.last_success_ms) : "—"}</span>
          </div>
        </div>
        <div data-okview data-od-id={A("okview")} hidden={errorView}>
          <div class="bt-heroval">
            <b class={`bt-bignum ${hero.cls}`.trim()}>{hero.value}</b>
            <span class="bt-biglabel">{hero.label}</span>
            <span class="bt-bigcur">{hero.cur}</span>
          </div>
          <div class="bt-herosub">
            {errorView ? "" : `查询已恢复 · ${windows.length} 个周期窗口（${windows.map((w) => w.title).join(" / ")}）· 最近更新 ${updatedText}`}
          </div>
          <p class="bt-okmsg" class:show={justRecovered || !errorView} data-od-id={A("okmsg")}><Icon name="check" size={13} /><span>凭据已更新 · 额度查询已恢复</span></p>
        </div>
      {:else}
        {#if instance?.error_text && !balance}
          <div class="bt-errbox">
            <Icon name="warning" size={13} />
            <span class="txt"><b>{instance.error_text}</b><br>错误类型 {instance.error_kind ?? "—"} · 最近成功 {instance.last_success_ms != null ? formatClock(instance.last_success_ms) : "—"}</span>
          </div>
        {/if}
        {#if !(instance?.error_text && !balance)}
          <div class="bt-heroval" data-od-id={A("hero")}>
            <b class={`bt-bignum ${hero.cls}`.trim()} data-od-id={A("bignum")}>{hero.value}</b>
            <span class="bt-biglabel">{hero.label}</span>
            <span class="bt-bigcur">{hero.cur}</span>
          </div>
          {#if hero.showSub}
            <div class="bt-herosub" data-od-id={A("herosub")}>{hero.sub}</div>
          {/if}
        {/if}
      {/if}
      <div class="bt-actionsrow" role="group" aria-label={`${title} 操作`} data-od-id={A("actions")}>
        {#if variant === "error"}
          <button
            type="button"
            class="bt-btn primary sm"
            class:is-spinning={retrying}
            disabled={retrying}
            aria-busy={retrying}
            onclick={retry}
            data-od-id={A("retry")}
          ><Icon name="refresh" size={13} /><span>{retrying ? "重试中…" : "重试"}</span></button>
        {/if}
        <BillingLink to="credential" params={credParams()} class="bt-btn ghost sm" anchorId={A("act-cred")}>更新凭据</BillingLink>
        {#if kind === "claude" && accountCount > 1}
          <BillingLink to="merged" params={{ kind }} class="bt-btn ghost sm" anchorId="cl-act-merged">{accountCount} 个账号合并卡</BillingLink>
        {/if}
        <BillingLink to="instances" class="bt-btn ghost sm" anchorId={A("act-manage")}>管理来源</BillingLink>
        <BillingLink to={null} class="bt-btn ghost sm" anchorId={A("act-back")}>返回额度</BillingLink>
      </div>
    </section>

    {#if variant === "error"}
      <div
        class="bt-retrymsg"
        class:show={!!retryMessage}
        class:ok={retryKind === "ok"}
        class:warn={retryKind === "warn"}
        role="status"
        aria-live="polite"
        data-od-id={A("retrymsg")}
      >{retryMessage}</div>
      <section class="bt-card bt-sec" id="bt-errsec" aria-label="失败详情" data-od-id={A("errsec")} hidden={!errorView}>
        <div class="bt-sechead"><span class="bt-sectitle">查询失败</span><span class="bt-secnote">错误类型 {instance?.error_kind ?? "—"}</span></div>
        <div class="bt-kv" data-od-id={A("kv-1")}><span class="k">错误信息</span><span class="v">{instance?.error_text ?? "—"}</span></div>
        <div class="bt-kv" data-od-id={A("kv-2")}><span class="k">最近成功</span><span class="v muted">{lastSuccessText}</span></div>
        <div class="bt-kv" data-od-id={A("kv-3")}><span class="k">凭据字段</span><span class="v mono">{credentialField}</span></div>
        <p class="bt-note">
          {#if kind === "open-design"}
            Open Design 只认 Cookie：请粘贴 <b>__Secure-better-auth.session_token</b> 的值（Bearer 一律 401）。更新并保存凭据后会自动重新查询；失败期间不显示旧数据，也不补假 0。
          {:else}
            更新并保存凭据后会自动重新查询；失败期间不显示旧数据，也不补假 0。
          {/if}
        </p>
      </section>
      <section class="bt-card bt-sec" id="bt-oksec" aria-label="全部窗口" data-od-id={A("oksec")} hidden={errorView}>
        <div class="bt-sechead"><span class="bt-sectitle">全部窗口</span><span class="bt-secnote">{windows.length} 个 · 数值为剩余比例</span></div>
        {#each okWindows as w, index (w.id)}
          <div class="bt-wrow" data-level={w.level} data-od-id={index < 2 ? A(`wrow-${index + 1}`) : undefined}>
            <div class="bt-wtop"><span class="bt-wname">{w.title}</span><span class="bt-wval">{formatQuotaPercent(w.remaining)}</span></div>
            <div class="bt-wtrack">{#if w.remaining != null}<i style={`width:${barWidth(w.remaining)}`}></i>{/if}</div>
            <div class="bt-wsub"><span class="bt-wused"></span><span class="bt-wreset">{resetLine(w.resets_at_ms, nowMs)}</span></div>
          </div>
        {/each}
        <p class="bt-note">用量明细：该来源只提供额度百分比，没有用量明细。</p>
      </section>
    {:else if variant === "quota"}
      <section class="bt-card bt-sec" aria-label="全部窗口" data-od-id={A("windows-card")}>
        <div class="bt-sechead" data-od-id={A("windows-head")}><span class="bt-sectitle">全部窗口</span><span class="bt-secnote">{windows.length} 个 · 数值为剩余比例</span></div>
        {#if exhaustedError && badgeWindow}
          <div class="bt-errbox" data-od-id={A("errbox")}>
            <Icon name="warning" size={13} />
            <span class="txt"><b>{badgeWindow.title}额度已用尽，当前已限流。</b> 窗口在 {resetLine(badgeWindow.resets_at_ms, nowMs)}，重置后恢复可用。</span>
          </div>
        {/if}
        {#each windows as w, index (w.id)}
          {@const wp = paceForWindow(w, nowMs)}
          <div class="bt-wrow" data-level={w.level} data-od-id={wrowAnchor(index)}>
            <div class="bt-wtop">
              <span class="bt-wname" title={w.title}>{w.title}</span>
              {#if w.badge}<span class="bt-wbadge">{w.badge}</span>{/if}
              <span class="bt-wval">{formatQuotaPercent(w.remaining)}</span>
            </div>
            <div class="bt-wtrack">
              {#if w.remaining != null}<i style={`width:${barWidth(w.remaining)}`}></i>{/if}
              {#if wp}<span class="mark" style={`left:${(wp.expected_remaining * 100).toFixed(1)}%`} title={paceTitle(wp)}></span>{/if}
            </div>
            <div class="bt-wsub">
              <span class="bt-wused">{windowUsageText(w)}</span>
              <span class="bt-wreset">
                {#if wp && !w.badge && !windowUsageText(w)}<span class="bt-wpace" class:ahead={wp.state === "ahead"} title={paceTitle(wp)}>{paceLabel(wp)}</span> · {/if}{resetLine(w.resets_at_ms, nowMs)}
              </span>
            </div>
          </div>
        {:else}
          <p class="bt-note">暂无窗口数据。</p>
        {/each}
        {#if kind !== "cursor"}<div class="bt-legend" data-od-id={A("legend")}>{legend}</div>{/if}
        <p class="bt-note bt-usagenote" data-od-id={A("usagenote")}>用量明细：该来源只提供额度百分比，没有用量明细。</p>
      </section>
    {:else if variant === "balance"}
      <section class="bt-card bt-sec" aria-label="余额明细" data-od-id={A("kv-card")}>
        <div class="bt-sechead"><span class="bt-sectitle">余额明细</span><span class="bt-secnote">余额型 · 无周期窗口</span></div>
        <div class="bt-kv" data-od-id={A("kv-1")}><span class="k">账户余额</span><span class="v num">{formatAmount(balance?.purchased ?? balance?.included?.remaining ?? null, currency)}</span></div>
        <div class="bt-kv" data-od-id={A("kv-2")}><span class="k">币种</span><span class="v mono">{balance?.currency ?? "—"}</span></div>
        <div class="bt-kv" data-od-id={A("kv-3")}><span class="k">周期窗口</span><span class="v muted">无（余额型不提供）</span></div>
        <div class="bt-kv" data-od-id={A("kv-4")}><span class="k">用量明细</span><span class="v muted">该来源不提供用量明细</span></div>
        <div class="bt-kv" data-od-id={A("kv-5")}><span class="k">最近更新</span><span class="v mono">{updatedText}</span></div>
      </section>
      <section class="bt-card bt-sec" aria-label="余额型说明" data-od-id={A("info-card")}>
        <div class="bt-sechead"><span class="bt-sectitle">说明</span></div>
        <p class="bt-note" data-od-id={A("note")}>{balanceNote}</p>
      </section>
    {:else if variant === "key"}
      <section class="bt-card bt-sec" aria-label="额度明细" data-od-id={A("kv-card")}>
        <div class="bt-sechead"><span class="bt-sectitle">额度明细</span><span class="bt-secnote">Key 额度 · 无重置周期</span></div>
        <div class="bt-kv" data-od-id={A("kv-1")}><span class="k">Key 额度剩余</span><span class="v num">{formatQuotaPercent(keyWindow?.remaining)}</span></div>
        <div class="bt-kv" data-od-id={A("kv-2")}><span class="k">已用金额</span><span class="v num">{formatAmount(keyWindow?.used ?? null, currency)}</span></div>
        <div class="bt-kv" data-od-id={A("kv-3")}><span class="k">额度限额</span><span class="v num">{formatAmount(keyWindow?.limit ?? null, currency)}</span></div>
        <div class="bt-kv" data-od-id={A("kv-4")}><span class="k">币种</span><span class="v mono">{balance?.currency ?? "—"}</span></div>
        <div class="bt-kv" data-od-id={A("kv-5")}><span class="k">重置周期</span><span class="v muted">无（不随周期重置）</span></div>
        <div class="bt-kv" data-od-id={A("kv-6")}><span class="k">用量明细</span><span class="v muted">该来源不提供用量明细</span></div>
        <div class="bt-kv" data-od-id={A("kv-7")}><span class="k">最近更新</span><span class="v mono">{updatedText}</span></div>
      </section>
      <section class="bt-card bt-sec" aria-label="Key 额度说明" data-od-id={A("info-card")}>
        <div class="bt-sechead"><span class="bt-sectitle">说明</span></div>
        <p class="bt-note" data-od-id={A("note")}>{keyNote}</p>
      </section>
    {/if}
  </div>
  <BillingToast variant="billing" text={toastText} anchorId={A("toast")} />
</div>
