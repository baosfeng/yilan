<script lang="ts">
  /// Token 用量设置页（M14.1）：真实会话目录、索引线程状态、重建索引与内嵌解压探针。
  /// 数据全部来自 `token_settings_overview`（包裹现有 token 索引线程）与 `token_rebuild` 命令。
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Card from "../Card.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import StatePill from "../StatePill.svelte";
  import { tokenRebuildIndex, tokenSettingsOverview } from "../api";
  import { isMockMode } from "../../mock";
  import type { TokenSettingsOverview } from "../types";

  let overview = $state<TokenSettingsOverview | null>(null);
  let rebuilding = $state(false);
  let notice = $state("");
  let failure = $state("");
  let disposed = false;
  let pollTimer: ReturnType<typeof setTimeout> | undefined;
  let eventTimer: ReturnType<typeof setTimeout> | undefined;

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
  const events = $derived(overview ? overview.eventCount.toLocaleString("zh-CN") : "—");
  const files = $derived(overview ? `${overview.indexedFiles} / ${overview.totalFiles}` : "—");
  const presentSources = $derived(overview ? overview.sources.filter((source) => source.present).length : 0);

  async function refreshOverview(): Promise<void> {
    if (disposed) return;
    try {
      const next = await tokenSettingsOverview();
      if (disposed) return;
      overview = next;
      failure = "";
    } catch (reason) {
      if (disposed) return;
      failure = `读取 Token 状态失败：${String(reason)}`;
    }
    clearTimeout(pollTimer);
    if (!disposed && overview?.indexing) {
      pollTimer = setTimeout(() => void refreshOverview(), 700);
    }
  }

  /// 索引线程每个批次都会 emit `yilan://token-updated`：250ms 合并一次，避免 IPC 风暴。
  function scheduleRefresh(): void {
    clearTimeout(eventTimer);
    eventTimer = setTimeout(() => void refreshOverview(), 250);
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

  onMount(() => {
    void refreshOverview();
    let unlisten: (() => void) | undefined;
    if (!isMockMode) {
      listen("yilan://token-updated", scheduleRefresh)
        .then((off) => (disposed ? off() : (unlisten = off)))
        .catch(() => {});
    }
    return () => {
      disposed = true;
      clearTimeout(pollTimer);
      clearTimeout(eventTimer);
      unlisten?.();
    };
  });
</script>

<PageHeader title="Token 用量" subtitle="四类会话目录、索引状态与解压工具">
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
  <Card title="会话目录" meta={overview ? `${presentSources} / ${overview.sources.length} 来源已发现` : "读取中"}>
    {#if overview}
      {#each overview.sources as source (source.id)}
        <Row
          title={source.label}
          hint={source.dir}
          anchor={source.id === "dsh" ? "sessionsDir" : `session-${source.id}`}
        >
          <span
            class="set-rowvalue"
            class:absent={!source.present}
            data-testid={`token-source-${source.id}`}
          >{source.present ? "已发现" : "未发现"}</span>
        </Row>
      {/each}
    {:else}
      <Row title="DSH 会话目录" anchor="sessionsDir"><span class="set-rowvalue">—</span></Row>
    {/if}
    {#if failure}
      <Row title="状态读取" hint={failure}><span class="set-rowvalue error">—</span></Row>
    {/if}
  </Card>

  <Card title="索引状态" meta={overview ? `${events} 事件` : "读取中"}>
    <Row title="状态" anchor="tokenIndex" hint="后台索引线程固定 60s 增量扫描；重建会清空索引后重扫">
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
  .error { color: var(--red); }
  .plain {
    appearance: none;
    height: 22px;
    padding: 0 9px;
    border-radius: 6px;
    border: 1px solid var(--set-card-border);
    background: var(--set-card);
    font: inherit;
    font-size: 11px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .plain:hover { color: var(--ink); }
  .plain:disabled { opacity: 0.45; cursor: default; }
  .set-note[role="status"] { color: var(--ink-2); }
</style>
