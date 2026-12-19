<script lang="ts">
  /// instances 二级页：多实例增删改 + 每家凭据配置/替换/清除 + 提醒开关。
  /// 覆盖同一舞台（面板不跳高），顶部「‹ 额度」返回，Esc 由页面统一处理。
  import type { AlertPrefs, BillingSnapshot } from "./types";
  import { PROVIDERS, isValidSlug } from "./providers";
  import Icon from "./Icon.svelte";
  import InstanceRow from "./InstanceRow.svelte";

  let {
    snapshot,
    prefs,
    prefsError,
    onback,
    onenabled,
    onrename,
    oncredential,
    onclear,
    onremove,
    onadd,
    onprefs,
    onretryprefs,
    onrefresh,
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
    onrefresh: () => void;
  } = $props();

  const instances = $derived(snapshot?.instances ?? []);
  const configuredCount = $derived(instances.filter((item) => item.configured).length);

  let adding = $state(false);
  let addKind = $state("ollama");
  let addSlug = $state("");
  let addTitle = $state("");

  const slugError = $derived.by(() => {
    const slug = addSlug.trim();
    if (!adding) return "";
    if (!slug) return "要一个 slug 才能与同 provider 的默认实例区分";
    if (!isValidSlug(slug)) return "slug 只能用小写字母 / 数字 / 连字符，最长 24 位";
    if (instances.some((item) => item.id === `${addKind}::${slug}`)) return "这个 slug 已经存在";
    return "";
  });

  function submitAdd(): void {
    if (slugError) return;
    onadd(addKind, addSlug.trim(), addTitle.trim());
    adding = false;
    addSlug = "";
    addTitle = "";
  }
</script>

<div class="page" data-testid="instances-screen">
  <header class="head">
    <button type="button" class="back" onclick={onback} data-testid="instances-back">
      <Icon name="chevron-left" size={13} /><span>额度</span>
    </button>
    <h2>额度来源</h2>
    <span class="count">{configuredCount} / {instances.length} 已配置</span>
    <button type="button" class="refresh" aria-label="刷新额度" title="刷新额度" onclick={onrefresh}>
      <Icon name="refresh" size={13} />
    </button>
  </header>

  <div class="body">
    <section class="group">
      <div class="ghead"><span class="gtitle">数据源</span><span class="gsub">提醒开关 · 同一额度同周期只提醒一次</span></div>
      {#if prefs}
        <div class="prefs">
          <button type="button" class="chip" class:on={prefs.exhausted} aria-pressed={prefs.exhausted} onclick={() => onprefs({ exhausted: !prefs.exhausted })} data-testid="pref-exhausted">用尽 / 偏低</button>
          <button type="button" class="chip" class:on={prefs.recovered} aria-pressed={prefs.recovered} onclick={() => onprefs({ recovered: !prefs.recovered })} data-testid="pref-recovered">恢复</button>
          <button type="button" class="chip" class:on={prefs.recovery} aria-pressed={prefs.recovery} onclick={() => onprefs({ recovery: !prefs.recovery })} data-testid="pref-recovery">回升</button>
          <label class="thr" class:off={!prefs.recovery}>
            回升 ≥
            <input
              type="number"
              min="1"
              max="50"
              value={prefs.recovery_min_percent}
              aria-label="回升提醒阈值（百分点）"
              onchange={(event) => {
                const raw = Number((event.currentTarget as HTMLInputElement).value);
                const clamped = Math.min(50, Math.max(1, Number.isFinite(raw) ? raw : 10));
                onprefs({ recovery_min_percent: clamped });
              }}
            />
            个百分点
          </label>
        </div>
      {:else if prefsError}
        <div class="prefs-error" role="alert">
          <span>提醒偏好读取失败：{prefsError}</span>
          <button type="button" class="mini" onclick={onretryprefs}>重试</button>
        </div>
      {:else}
        <div class="prefs-loading">读取提醒偏好…</div>
      {/if}
    </section>

    <section class="group list">
      <div class="ghead"><span class="gtitle">实例</span><span class="gsub">未配置只在「已启用」后才会出现在额度页</span></div>
      {#each instances as item (item.id)}
        <InstanceRow
          {item}
          {onenabled}
          {onrename}
          {oncredential}
          {onclear}
          {onremove}
        />
      {/each}

      {#if adding}
        <div class="addform">
          <div class="addrow">
            <select bind:value={addKind} aria-label="provider">
              {#each PROVIDERS as provider (provider.kind)}
                <option value={provider.kind}>{provider.name}</option>
              {/each}
            </select>
            <input bind:value={addSlug} placeholder="slug（如 work）" aria-label="实例 slug" />
            <input bind:value={addTitle} placeholder="标题（可选）" aria-label="实例标题" />
          </div>
          {#if slugError}<div class="adderr">{slugError}</div>{/if}
          <div class="addactions">
            <button type="button" class="mini primary" disabled={!!slugError} onclick={submitAdd} data-testid="instance-add-submit">添加</button>
            <button type="button" class="mini" onclick={() => (adding = false)}>取消</button>
          </div>
        </div>
      {:else}
        <button type="button" class="addbtn" onclick={() => { adding = true; addSlug = ""; addTitle = ""; }} data-testid="instance-add">
          <Icon name="plus" size={13} />添加实例
        </button>
      {/if}
    </section>
  </div>
</div>

<style>
  .page {
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .head {
    flex: 0 0 32px;
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .back {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    height: 24px;
    padding: 0 6px 0 2px;
    border-radius: 6px;
    cursor: pointer;
  }

  .back:hover { color: var(--accent-ink); }

  .head h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
    letter-spacing: -0.01em;
  }

  .count {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .refresh {
    margin-left: auto;
    width: 26px;
    height: 26px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0.5px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    color: var(--ink-2);
    box-shadow: var(--control-highlight);
    cursor: pointer;
    padding: 0;
  }

  .body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-bottom: 4px;
  }

  .body::-webkit-scrollbar { width: 0; }

  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .ghead {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }

  .gtitle {
    font-size: 12.5px;
    font-weight: 650;
    color: var(--ink);
    white-space: nowrap;
  }

  .gsub {
    font-size: 11px;
    color: var(--ink-3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .prefs {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
  }

  .prefs-loading { font-size: 11.5px; color: var(--ink-3); }

  .prefs-error {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--danger);
  }

  .chip {
    appearance: none;
    font: inherit;
    font-size: 11.5px;
    height: 24px;
    padding: 0 9px;
    border-radius: var(--r-control);
    border: 0.5px solid var(--hairline);
    background: var(--control);
    color: var(--ink-3);
    cursor: pointer;
  }

  .chip.on {
    border-color: color-mix(in srgb, var(--accent) 42%, var(--hairline));
    background: var(--accent-tint);
    color: var(--accent-ink);
    font-weight: 600;
  }

  .thr {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--ink-2);
    margin-left: 4px;
  }

  .thr.off { opacity: 0.55; }

  .thr input {
    width: 40px;
    height: 24px;
    border: 0.5px solid var(--hairline);
    border-radius: 6px;
    background: var(--control);
    font: inherit;
    font-size: 11.5px;
    text-align: center;
    color: var(--ink-2);
    padding: 0 2px;
  }

  .addbtn {
    appearance: none;
    font: inherit;
    font-size: 12px;
    height: 34px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    border: 1px dashed var(--hairline-strong);
    border-radius: 10px;
    background: transparent;
    color: var(--ink-2);
    cursor: pointer;
  }

  .addbtn:hover { color: var(--accent-ink); border-color: color-mix(in srgb, var(--accent) 40%, var(--hairline)); }

  .addform {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border: 0.5px solid var(--hairline);
    border-radius: 10px;
    background: var(--card);
  }

  .addrow {
    display: flex;
    gap: 5px;
  }

  .addrow select,
  .addrow input {
    height: 26px;
    font: inherit;
    font-size: 11.5px;
    border: 0.5px solid var(--hairline);
    border-radius: 6px;
    background: var(--control);
    color: var(--ink);
    padding: 0 6px;
    min-width: 0;
  }

  .addrow select { width: 116px; flex: 0 0 auto; }
  .addrow input { flex: 1 1 auto; }

  .adderr {
    font-size: 11px;
    color: var(--danger);
  }

  .addactions {
    display: flex;
    gap: 5px;
    justify-content: flex-end;
  }

  .mini {
    appearance: none;
    font: inherit;
    font-size: 11.5px;
    height: 24px;
    padding: 0 10px;
    border-radius: 6px;
    border: 0.5px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    cursor: pointer;
    white-space: nowrap;
  }

  .mini.primary {
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }

  .mini:disabled { opacity: 0.5; cursor: default; }
</style>
