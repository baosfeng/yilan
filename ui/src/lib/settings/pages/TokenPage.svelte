<script lang="ts">
  /// Token 用量设置页（M14.1 + M15 gap）：真实会话目录、自动索引设置、每来源启用/根目录、索引状态、重建索引与解压探针。
  /// 运行态来自 `token_settings_overview`；设置读写走本页专用 `token_api.ts`（失败直接报错，不静默回落 mock）。
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Card from "../Card.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import StatePill from "../StatePill.svelte";
  import Stepper from "../controls/Stepper.svelte";
  import Switch from "../controls/Switch.svelte";
  import {
    harnessRootPath,
    tokenIntervalMs,
    tokenIntervalSeconds,
    tokenPricingRefresh,
    tokenPricingStatus,
    tokenRebuildIndex,
    tokenSettingsGet,
    tokenSettingsOverview,
    tokenSettingsPatch,
    tokenSourceEnabled,
    tokenSourceRootPath,
  } from "../token_api";
  import { isMockMode } from "../../mock";
  import { formatPricingDay, formatPricingTime, pricingSourceLabel } from "../../token/pricing";
  import type { TokenPricingStatus } from "../../token/types";
  import type { DeepPartial, Settings, TokenSettingsOverview, TokenSourceDir } from "../types";

  let overview = $state<TokenSettingsOverview | null>(null);
  let settings = $state<Settings | null>(null);
  let rebuilding = $state(false);
  let saving = $state(false);
  let notice = $state("");
  let overviewError = $state("");
  let settingsError = $state("");
  let disposed = false;
  let pollTimer: ReturnType<typeof setTimeout> | undefined;
  let eventTimer: ReturnType<typeof setTimeout> | undefined;
  let settingsTimer: ReturnType<typeof setTimeout> | undefined;
  let pricing = $state<TokenPricingStatus | null>(null);
  let pricingLoading = $state(false);
  let pricingNotice = $state("");
  let pricingStatusError = $state("");
  let pricingPoll: ReturnType<typeof setTimeout> | undefined;
  let pricingStatusSeq = 0;

  const autoEnabled = $derived(settings?.token.autoIndex.enabled ?? false);
  const intervalSeconds = $derived(settings ? tokenIntervalSeconds(settings.token.autoIndex.interval) : 60);
  const enabledCount = $derived.by(() => {
    if (!overview || !settings) return 0;
    const current = settings;
    return overview.sources.filter((source) => tokenSourceEnabled(current, source.id)).length;
  });
  const lastScan = $derived(
    overview?.lastScanMs
      ? new Date(overview.lastScanMs).toLocaleString("zh-CN", { hour12: false })
      : "—",
  );
  const indexState = $derived(
    !overview
      ? "—"
      : !overview.available
        ? `数据源不可用${overview.error ? ` · ${overview.error}` : ""}`
        : overview.indexing
          ? `索引中 · ${overview.indexedFiles} / ${overview.totalFiles} 文件`
          : "已索引",
  );
  const indexHint = $derived(
    autoEnabled
      ? `后台每 ${intervalSeconds} 秒增量重扫；重建会清空索引后重扫`
      : "自动索引已关闭：仅启动时扫描一次，可手动重建；重建会清空索引后重扫",
  );
  const events = $derived(overview ? overview.eventCount.toLocaleString("zh-CN") : "—");
  const files = $derived(overview ? `${overview.indexedFiles} / ${overview.totalFiles}` : "—");
  const failure = $derived(overviewError || settingsError);
  const presentSources = $derived.by(() => {
    if (!overview || !settings) return 0;
    const current = settings;
    return overview.sources.filter((source) => tokenSourceEnabled(current, source.id) && source.present).length;
  });
  const pricingRefreshing = $derived(pricingLoading || (pricing?.refreshing ?? false));
  const pricingNote = $derived.by((): { text: string; error: boolean } | null => {
    if (pricingLoading || pricing?.refreshing) return { text: "正在刷新定价快照…", error: false };
    if (pricing?.error) return { text: pricing.error, error: true };
    if (pricing?.overrideError) return { text: `用户覆盖未生效：${pricing.overrideError}`, error: true };
    if (pricing?.snapshotError) return { text: `定价快照无效已回落内嵌：${pricing.snapshotError}`, error: true };
    return pricingNotice ? { text: pricingNotice, error: false } : null;
  });

  function rootValue(id: string): string {
    return settings ? tokenSourceRootPath(settings, id) : "";
  }

  function sourceHint(source: TokenSourceDir): string {
    if (!settings) return source.dir;
    const custom = tokenSourceRootPath(settings, source.id);
    if (custom) return custom;
    if (source.id === "dsh") {
      const harness = harnessRootPath(settings);
      if (harness) return harness;
    }
    return source.dir;
  }

  async function refreshOverview(): Promise<void> {
    if (disposed) return;
    try {
      const next = await tokenSettingsOverview();
      if (disposed) return;
      overview = next;
      overviewError = "";
    } catch (reason) {
      if (disposed) return;
      overviewError = `读取 Token 状态失败：${String(reason)}`;
    }
    clearTimeout(pollTimer);
    if (!disposed && overview?.indexing) {
      pollTimer = setTimeout(() => void refreshOverview(), 700);
    }
  }

  async function refreshSettings(): Promise<void> {
    if (disposed) return;
    try {
      const next = await tokenSettingsGet();
      if (disposed) return;
      settings = next;
      settingsError = "";
    } catch (reason) {
      if (disposed) return;
      settingsError = `读取 Token 设置失败：${String(reason)}`;
    }
  }

  async function retry(): Promise<void> {
    await Promise.all([refreshOverview(), refreshSettings()]);
  }

  /// 索引线程每个批次都会 emit `yilan://token-updated`：250ms 合并一次，避免 IPC 风暴。
  function scheduleRefresh(): void {
    clearTimeout(eventTimer);
    eventTimer = setTimeout(() => {
      void refreshOverview();
      void refreshPricingStatus();
    }, 250);
  }

  function scheduleSettingsRefresh(): void {
    clearTimeout(settingsTimer);
    settingsTimer = setTimeout(() => {
      void refreshSettings();
      void refreshOverview();
    }, 150);
  }

  async function save(patch: DeepPartial<Settings>, okText: string): Promise<void> {
    saving = true;
    notice = "";
    try {
      const next = await tokenSettingsPatch(patch);
      if (disposed) return;
      settings = next;
      notice = okText;
      await refreshOverview();
    } catch (reason) {
      notice = `保存失败：${String(reason)}`;
    } finally {
      saving = false;
    }
  }

  async function toggleAuto(value: boolean): Promise<void> {
    const message = value
      ? `自动索引已开启：每 ${intervalSeconds} 秒增量扫描`
      : "自动索引已关闭：仅保留启动时的一次性扫描";
    await save({ token: { autoIndex: { enabled: value } } }, message);
  }

  async function saveInterval(seconds: number): Promise<void> {
    const ms = tokenIntervalMs(seconds);
    await save({ token: { autoIndex: { interval: ms } } }, `监控间隔已设为 ${tokenIntervalSeconds(ms)} 秒（${ms} ms）`);
  }

  async function toggleSource(id: string, label: string, value: boolean): Promise<void> {
    const patch = { token: { source: { [id]: { enabled: value } } } } as DeepPartial<Settings>;
    await save(patch, value ? `${label} 已启用，后台索引会扫描该来源` : `${label} 已停用，不再扫描/写入该来源`);
  }

  async function saveRoot(id: string, label: string, raw: string): Promise<void> {
    const rootPath = raw.trim();
    const patch = { token: { source: { [id]: { rootPath } } } } as DeepPartial<Settings>;
    await save(patch, rootPath ? `${label} 根目录已设为 ${rootPath}` : `${label} 根目录已恢复默认`);
  }

  async function saveHarnessRoot(raw: string): Promise<void> {
    const sessionsRootPath = raw.trim();
    await save(
      { harness: { sessionsRootPath } },
      sessionsRootPath ? `harness.sessionsRootPath 已设为 ${sessionsRootPath}` : "harness.sessionsRootPath 已清空",
    );
  }

  async function rebuild(): Promise<void> {
    if (rebuilding) return;
    rebuilding = true;
    notice = "";
    try {
      await tokenRebuildIndex();
      notice = "已发起重建索引，正在重新扫描会话目录…";
      await refreshOverview();
    } catch (reason) {
      notice = `重建索引失败：${String(reason)}`;
    } finally {
      rebuilding = false;
    }
  }

  /// 只读定价快照状态；若有刷新在进行（启动后台或他处触发），600ms 后轮询直到结束。
  async function refreshPricingStatus(): Promise<void> {
    const seq = ++pricingStatusSeq;
    clearTimeout(pricingPoll);
    // 手动刷新进行中：中间态由刷新命令的返回值统一落地，不在这里覆盖。
    if (pricingLoading) return;
    try {
      const next = await tokenPricingStatus();
      if (disposed || seq !== pricingStatusSeq || pricingLoading) return;
      pricing = next;
      pricingStatusError = "";
    } catch (reason) {
      if (disposed || seq !== pricingStatusSeq || pricingLoading) return;
      pricingStatusError = `读取定价状态失败：${String(reason)}`;
    }
    if (!disposed && seq === pricingStatusSeq && !pricingLoading && pricing?.refreshing) {
      pricingPoll = setTimeout(() => void refreshPricingStatus(), 600);
    }
  }

  /// 立即刷新：后端失败以 `status.error` 返回中文原因（旧缓存 / 内嵌仍生效），IPC 错误单独提示。
  async function refreshPricing(): Promise<void> {
    if (pricingRefreshing) return;
    pricingStatusSeq += 1;
    clearTimeout(pricingPoll);
    pricingLoading = true;
    pricingNotice = "";
    pricingStatusError = "";
    try {
      const next = await tokenPricingRefresh();
      if (disposed) return;
      pricing = next;
      if (!next.error) {
        pricingNotice = `定价快照已更新 · ${formatPricingTime(next.updatedAt)} · ${next.snapshotModels.toLocaleString("zh-CN")} 模型`;
      }
    } catch (reason) {
      if (disposed) return;
      pricingStatusError = `刷新定价快照失败：${String(reason)}`;
    } finally {
      if (!disposed) {
        pricingLoading = false;
        if (pricing?.refreshing) pricingPoll = setTimeout(() => void refreshPricingStatus(), 600);
      }
    }
  }

  onMount(() => {
    void refreshOverview();
    void refreshSettings();
    void refreshPricingStatus();
    let unlistenToken: (() => void) | undefined;
    let unlistenSettings: (() => void) | undefined;
    if (!isMockMode) {
      listen("yilan://token-updated", scheduleRefresh)
        .then((off) => (disposed ? off() : (unlistenToken = off)))
        .catch((reason) => console.warn("订阅 Token 更新失败：", reason));
      listen("settings:changed", scheduleSettingsRefresh)
        .then((off) => (disposed ? off() : (unlistenSettings = off)))
        .catch((reason) => console.warn("订阅设置更新失败：", reason));
    }
    return () => {
      disposed = true;
      clearTimeout(pollTimer);
      clearTimeout(eventTimer);
      clearTimeout(settingsTimer);
      clearTimeout(pricingPoll);
      unlistenToken?.();
      unlistenSettings?.();
    };
  });
</script>

<PageHeader title="Token 用量" subtitle="四类会话目录、自动索引设置与解压工具">
  {#snippet pill()}
    {#if !overview}
      <StatePill tone="ghost" text="读取中" />
    {:else if !overview.available}
      <StatePill tone="warn" text="数据源不可用" />
    {:else if overview.indexing}
      <StatePill tone="warn" text="索引中" />
    {:else}
      <StatePill tone="ok" text="已索引" />
    {/if}
  {/snippet}
</PageHeader>

<div class="set-stack">
  <Card
    title="自动索引"
    meta={settings ? (autoEnabled ? `每 ${intervalSeconds} 秒` : "已关闭") : "读取中"}
  >
    {#if settings}
      <Row
        title="后台自动监控"
        hint="关闭：仅启动时扫描一次，不周期重扫；开启：按间隔增量重扫"
        anchor="tokenAutoIndex"
      >
        <Switch
          checked={autoEnabled}
          label="后台自动监控"
          disabled={saving}
          onchange={(value) => void toggleAuto(value)}
        />
      </Row>
      <Row
        title="监控间隔"
        hint={`60–3600 秒；写回毫秒（当前 ${settings.token.autoIndex.interval} ms）`}
        anchor="tokenAutoIndexInterval"
      >
        <Stepper
          value={intervalSeconds}
          min={60}
          max={3600}
          step={60}
          suffix="秒"
          label="监控间隔（秒）"
          width={44}
          disabled={saving}
          onchange={(value) => void saveInterval(value)}
        />
      </Row>
      <p class="set-note card-note">
        键 <code>token.autoIndex.enabled</code>（默认 true）与 <code>token.autoIndex.interval</code>（毫秒，真实范围 60_000–3_600_000，默认 60_000 = 既有 60 秒行为）。
        开启后索引线程按间隔增量扫描；改设置即时唤醒线程重新计时，不忙轮询。
      </p>
    {:else}
      <Row title="后台自动监控" anchor="tokenAutoIndex"><span class="set-rowvalue">—</span></Row>
    {/if}
  </Card>

  <Card
    title="数据源"
    meta={overview && settings ? `${enabledCount} / ${overview.sources.length} 启用 · ${presentSources} 已发现` : "读取中"}
  >
    {#if overview && settings}
      {#each overview.sources as source (source.id)}
        {@const enabled = tokenSourceEnabled(settings, source.id)}
        <Row
          title={source.label}
          hint={sourceHint(source)}
          anchor={source.id === "dsh" ? "sessionsDir" : `session-${source.id}`}
        >
          <span
            class="set-rowvalue"
            class:absent={!enabled || !source.present}
            data-testid={`token-source-${source.id}`}
          >{enabled ? (source.present ? "已发现" : "未发现") : "未启用"}</span>
          <input
            class="text-input"
            type="text"
            spellcheck="false"
            aria-label={`${source.label} 根目录`}
            placeholder={source.dir}
            title={sourceHint(source)}
            value={rootValue(source.id)}
            disabled={saving}
            onchange={(event) =>
              void saveRoot(source.id, source.label, (event.currentTarget as HTMLInputElement).value)}
          />
          <Switch
            checked={enabled}
            label={`${source.label} 启用`}
            disabled={saving}
            onchange={(value) => void toggleSource(source.id, source.label, value)}
          />
        </Row>
      {/each}
      <Row
        title="DSH 兼容根目录"
        hint="顶层键 harness.sessionsRootPath；dsh.rootPath 非空时优先"
        anchor="harnessSessionsRoot"
      >
        <input
          class="text-input wide"
          type="text"
          spellcheck="false"
          aria-label="DSH 兼容根目录（harness.sessionsRootPath）"
          placeholder={overview.sources.find((source) => source.id === "dsh")?.dir ?? "~/.dsh/sessions"}
          value={harnessRootPath(settings)}
          disabled={saving}
          onchange={(event) => void saveHarnessRoot((event.currentTarget as HTMLInputElement).value)}
        />
      </Row>
      <p class="set-note card-note">
        来源默认：DSH / Claude Code / Codex / OpenCode 四类均开启（缺失条目按开启，取既有行为）；关闭的来源不发现、不扫描、不入库。
        根目录留空用默认目录；非空时替换默认根（OpenCode 填 storage 根，其下为 message/ 与 session/）。
        DSH 优先级：<code>token.source.dsh.rootPath</code> → <code>harness.sessionsRootPath</code> → <code>~/.dsh/sessions</code>。
      </p>
    {:else}
      <Row title="DSH 会话目录" anchor="sessionsDir"><span class="set-rowvalue">—</span></Row>
    {/if}
    {#if failure}
      <Row title="状态读取" hint={failure}>
        <span class="set-rowvalue error">—</span>
        <button type="button" class="plain" onclick={() => void retry()}>重试</button>
      </Row>
    {/if}
  </Card>

  <Card title="索引状态" meta={overview ? `${events} 事件` : "读取中"}>
    <Row title="状态" anchor="tokenIndex" hint={indexHint}>
      <span class="set-rowvalue" data-testid="token-index-state">{indexState}</span>
    </Row>
    <Row title="事件数">
      <span class="set-rowvalue" data-testid="token-event-count">{events}</span>
    </Row>
    <Row title="已索引文件">
      <span class="set-rowvalue">{files}</span>
    </Row>
    <Row title="最近扫描">
      <span class="set-rowvalue">{lastScan}</span>
    </Row>
    <Row title="重建索引" hint="清空已入库的 Token 事件后从会话目录重新扫描；原始会话文件不动" anchor="tokenRebuild">
      <button type="button" class="plain" data-testid="token-rebuild" onclick={rebuild} disabled={rebuilding || !overview || overview.indexing}>
        {rebuilding ? "重建中…" : "重建索引"}
      </button>
    </Row>
    {#if notice}<p class="set-note" role="status">{notice}</p>{/if}
  </Card>

  <Card title="定价快照" meta={pricing ? pricingSourceLabel(pricing.source) : "读取中"}>
    <Row
      title="定价来源"
      hint="查表优先级：用户覆盖 > 本机钉值 > 显式未定价 > 联网缓存 / 内嵌快照"
      anchor="tokenPricingSource"
    >
      <span class="set-rowvalue" data-testid="token-pricing-source">{pricingSourceLabel(pricing?.source)}</span>
    </Row>
    <Row title="快照更新时间" hint="联网缓存取缓存文件时间；内嵌快照取内嵌抓取时间">
      <span class="set-rowvalue" data-testid="token-pricing-updated">{formatPricingTime(pricing?.updatedAt)}</span>
    </Row>
    <Row title="快照模型数" hint="生效快照可定价的模型数（不含本机钉值与用户覆盖）">
      <span class="set-rowvalue" data-testid="token-pricing-models">
        {pricing ? pricing.snapshotModels.toLocaleString("zh-CN") : "—"}
      </span>
    </Row>
    <Row title="内嵌快照日期" hint="当前生效来源为联网缓存时，内嵌快照仍作为刷新失败的回落">
      <span class="set-rowvalue" data-testid="token-pricing-embedded">{formatPricingDay(pricing?.embeddedCapturedAt)}</span>
    </Row>
    <Row title="本机钉值 / 用户覆盖" hint="钉值优先于快照；用户覆盖可改写钉值或为未定价模型定价">
      <span class="set-rowvalue" data-testid="token-pricing-pins">
        {pricing ? `钉值 ${pricing.pinnedCount} · 覆盖 ${pricing.overrideCount}` : "—"}
      </span>
    </Row>
    <Row title="缓存文件" hint="联网刷新成功后原子写入；失败保留旧文件">
      <span class="pricing-path" title={pricing?.cachePath ?? ""} data-testid="token-pricing-cache">
        {pricing?.cachePath ?? "—"}
      </span>
    </Row>
    <Row
      title="立即刷新"
      hint="忽略 24h TTL，立即联网拉取 LiteLLM 价目快照；失败保留现有缓存 / 内嵌并给出原因"
      anchor="tokenPricing"
    >
      <button
        type="button"
        class="plain"
        data-testid="token-pricing-refresh"
        onclick={refreshPricing}
        disabled={pricingRefreshing}
      >
        {pricingRefreshing ? "刷新中…" : "立即刷新"}
      </button>
    </Row>
    {#if pricingNote}
      <p
        class="set-note card-note pricing-note"
        class:error={pricingNote.error}
        role="status"
        data-testid="token-pricing-note"
      >{pricingNote.text}</p>
    {/if}
    {#if pricingStatusError}
      <Row title="定价状态" hint={pricingStatusError}>
        <span class="set-rowvalue error">—</span>
        <button type="button" class="plain" onclick={() => void refreshPricingStatus()}>重试</button>
      </Row>
    {/if}
  </Card>

  <Card title="解压工具" meta={overview?.decompressor.available ? "就绪" : "—"}>
    <Row
      title={overview?.decompressor.name ?? "解压工具"}
      hint={overview?.decompressor.detail ?? "状态读取中"}
      anchor="decompressor"
    >
      <span class="set-rowvalue" class:error={overview && !overview.decompressor.available} data-testid="token-decompressor">
        {overview ? (overview.decompressor.available ? "就绪" : "—") : "—"}
      </span>
    </Row>
  </Card>

  <p class="set-note">
    Token 索引读取本机四类 agent 会话目录（DSH / Claude Code / Codex / OpenCode）；解码器内嵌在应用里，不需要另装 zstd / tar。
    事件数与最近扫描来自后台索引线程；重建只重算索引，不会删除会话文件。
  </p>
</div>

<style>
  .absent { color: var(--ink-3); }
  .error { color: var(--danger); }
  .card-note { margin: 0; padding: 4px 12px 10px; }
  .plain {
    appearance: none;
    height: 26px;
    padding: 0 11px;
    border-radius: var(--r-control);
    border: 1px solid var(--hairline);
    background: var(--control);
    box-shadow: var(--control-highlight);
    font: inherit;
    font-size: 12px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .plain:hover:not(:disabled) { color: var(--ink); border-color: var(--hairline-strong); }
  .plain:disabled { opacity: 0.45; cursor: default; }
  .set-note[role="status"] { color: var(--ink-2); }
  .set-note.pricing-note { margin: 0; padding: 4px 12px 10px; }
  .set-note.pricing-note.error { color: var(--danger); }
  .pricing-path {
    max-width: 260px;
    font-size: 11px;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--ink-2);
    text-align: right;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
  .text-input {
    width: 126px;
    min-width: 0;
    height: 28px;
    padding: 0 9px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    box-shadow: var(--control-highlight);
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    text-align: left;
    text-overflow: ellipsis;
  }
  .text-input.wide { width: 200px; }
  .text-input::placeholder { color: var(--ink-3); }
  .text-input:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }
  .text-input:disabled { opacity: 0.45; }
</style>
