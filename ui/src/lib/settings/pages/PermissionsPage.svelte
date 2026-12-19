<script lang="ts">
  /// 系统权限页（M14.1）：五类授权来自 `permissions_snapshot`（平台权限 + 通知插件 + 自启登记态）。
  /// 拿不到的显示「—」；每行按后端给的深链打开系统设置。
  import Card from "../Card.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import StatePill from "../StatePill.svelte";
  import { permissionsOpenSettings } from "../api";
  import type { PermissionState } from "../types";

  let {
    permissions,
    onRefresh,
  }: {
    permissions: PermissionState[];
    onRefresh: () => Promise<void>;
  } = $props();

  const ORDER = ["screen_recording", "accessibility", "notifications", "clipboard", "autostart"] as const;
  const META: Record<string, { title: string; hint: string; granted: string; denied: string }> = {
    screen_recording: {
      title: "屏幕录制",
      hint: "截图、滚动截图与 OCR 取屏需要；授权后可能需重启应用",
      granted: "已授权",
      denied: "未授权",
    },
    accessibility: {
      title: "辅助功能",
      hint: "模拟粘贴与窗口内容读取需要",
      granted: "已授权",
      denied: "未授权",
    },
    notifications: {
      title: "通知",
      hint: "额度提醒与系统告警横幅；未授权时只记日志",
      granted: "已允许",
      denied: "未允许",
    },
    clipboard: {
      title: "剪贴板",
      hint: "读取剪贴板不需要系统授权；自动粘贴由「辅助功能」控制",
      granted: "无需授权",
      denied: "无需授权",
    },
    autostart: {
      title: "开机自启",
      hint: "系统登录项登记态；开关在「通用」页（LaunchAgent）",
      granted: "已开启",
      denied: "未开启",
    },
  };

  let refreshing = $state(false);
  let message = $state("");

  const rows = $derived(
    ORDER.map((kind) => permissions.find((item) => item.kind === kind) ?? null),
  );
  const pending = $derived(
    rows.filter(
      (row) =>
        row &&
        row.kind !== "clipboard" &&
        row.kind !== "autostart" &&
        row.state !== "granted",
    ).length,
  );

  function stateText(row: PermissionState | null): string {
    const meta = row ? META[row.kind] : undefined;
    if (!row || !meta) return "—";
    if (row.kind === "clipboard") return row.state === "not_applicable" ? "无需授权" : "—";
    if (row.state === "granted") return meta.granted;
    if (row.state === "denied") return meta.denied;
    return "—";
  }

  function stateClass(row: PermissionState | null): string {
    if (!row) return "na";
    if (row.kind === "clipboard") return "na";
    if (row.state === "granted") return "ok";
    if (row.state === "denied") return "bad";
    return "na";
  }

  async function refresh(): Promise<void> {
    if (refreshing) return;
    refreshing = true;
    message = "";
    try {
      await onRefresh();
    } catch (reason) {
      message = `刷新失败：${String(reason)}`;
    } finally {
      refreshing = false;
    }
  }

  async function open(kind: string): Promise<void> {
    message = "";
    try {
      const ok = await permissionsOpenSettings(kind);
      if (!ok) message = `无法打开「${META[kind]?.title ?? kind}」的系统设置`;
    } catch (reason) {
      message = `打开系统设置失败：${String(reason)}`;
    }
  }
</script>

<PageHeader title="系统权限" subtitle="五类授权集中一处">
  {#snippet pill()}
    {#if pending === 0}
      <StatePill tone="ok" text="无待处理权限" />
    {:else}
      <StatePill tone="warn" text={`${pending} 项待处理`} />
    {/if}
  {/snippet}
</PageHeader>

<div class="set-stack">
  <Card title="授权状态" meta={refreshing ? "刷新中…" : `${rows.filter((row) => row?.state === "granted").length} / 5 已就绪`}>
    {#each ORDER as kind, index (kind)}
      {@const row = rows[index]}
      {@const meta = META[kind]}
      <Row
        title={meta.title}
        hint={row?.detail ?? meta.hint}
        anchor={`permission-${kind}`}
      >
        <span class="state {stateClass(row)}" data-testid={`permission-state-${kind}`}>{stateText(row)}</span>
        {#if row?.actionable && row.deepLink}
          <button type="button" class="plain" onclick={() => open(kind)}>打开系统设置</button>
        {:else if kind === "clipboard"}
          <span class="hint-inline">读取无需授权</span>
        {/if}
      </Row>
    {/each}
    <Row title="刷新状态" hint="重新读取 TCC / 通知插件 / 登录项登记态">
      <button type="button" class="plain" onclick={refresh} disabled={refreshing}>刷新快照</button>
    </Row>
    {#if message}<p class="set-note card-note" role="status">{message}</p>{/if}
  </Card>

  <p class="set-note">
    状态来源：屏幕录制 / 辅助功能来自系统 TCC 查询，通知来自通知插件授权态，
    开机自启来自 LaunchAgent 登记态；读不到的值一律显示「—」，不猜。
    重签名或更换构建后 macOS 可能要求重新授权（TCC 按签名身份记录）。
  </p>
</div>

<style>
  .card-note { margin: 0; padding: 4px 12px 10px; }
  .state { font-size: 12px; font-variant-numeric: tabular-nums; color: var(--ink-2); min-width: 46px; text-align: right; }
  .state.ok { color: var(--success); }
  .state.bad { color: var(--danger); }
  .state.na { color: var(--ink-3); }
  .hint-inline { font-size: 11.5px; color: var(--ink-3); }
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
    white-space: nowrap;
  }
  .plain:hover:not(:disabled) { color: var(--ink); border-color: var(--hairline-strong); }
  .plain:disabled { opacity: 0.45; cursor: default; }
</style>
