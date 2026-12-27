<script lang="ts">
  /// 系统权限页（M18）：顶部总览 + 一键授权，逐项触发 macOS 原生申请。
  /// 「授权」只负责让系统弹出提示并把「一览」登记进对应列表；确认仍由用户在系统弹窗 / 系统设置里完成。
  import { onMount } from "svelte";
  import { emitTo } from "@tauri-apps/api/event";
  import Card from "../Card.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import StatePill from "../StatePill.svelte";
  import { permissionsOpenSettings, systemPermissionRequest } from "../api";
  import { isMockMode } from "../../mock";
  import type { PermissionKind, PermissionRequestResult, PermissionState } from "../types";

  type AuthKind = "screen_recording" | "accessibility" | "notifications";

  let {
    permissions,
    onRefresh,
  }: {
    permissions: PermissionState[];
    onRefresh: () => Promise<void>;
  } = $props();

  /// 权限行顺序 + 搜索锚点（catalog key → row-<anchor>，INT-04）。
  const ORDER: { kind: PermissionKind; anchor: string }[] = [
    { kind: "screen_recording", anchor: "permission-screen_recording" },
    { kind: "accessibility", anchor: "permission-accessibility" },
    { kind: "notifications", anchor: "permission-notifications" },
    { kind: "clipboard", anchor: "permission-clipboard" },
    { kind: "autostart", anchor: "permission-autostart" },
  ];
  const AUTH_KINDS: AuthKind[] = ["screen_recording", "accessibility", "notifications"];

  const META: Record<PermissionKind, { title: string; hint: string; denied: string }> = {
    screen_recording: {
      title: "屏幕录制",
      hint: "截图与 OCR 取屏需要；授权后可能需重启应用",
      denied: "未授权",
    },
    accessibility: {
      title: "辅助功能",
      hint: "模拟粘贴与窗口内容读取需要",
      denied: "未授权",
    },
    notifications: {
      title: "通知",
      hint: "额度提醒与系统告警横幅；未授权时只记日志",
      denied: "未允许",
    },
    clipboard: {
      title: "剪贴板",
      hint: "读取无需授权；自动粘贴由「辅助功能」控制",
      denied: "无需授权",
    },
    autostart: {
      title: "开机自启",
      hint: "系统登录项登记状态；开关在「通用」页",
      denied: "未开启",
    },
    full_disk: {
      title: "完全磁盘访问",
      hint: "读取受保护文件需要；没有应用内申请入口，请在系统设置中开启",
      denied: "未授权",
    },
  };

  const RING_RADIUS = 16.5;
  const RING_CIRCUMFERENCE = 2 * Math.PI * RING_RADIUS;
  const POLL_INTERVAL_MS = 1500;
  const POLL_WINDOW_MS = 30_000;

  let refreshing = $state(false);
  let busyKind = $state<AuthKind | null>(null);
  let batch = $state<{ index: number; total: number; kind: AuthKind } | null>(null);
  let message = $state("");
  let messageTone = $state<"info" | "ok" | "error">("info");

  let refreshInFlight: Promise<void> | null = null;
  let pollTimer: ReturnType<typeof setInterval> | undefined;
  let pollTargets: AuthKind[] = [];
  let pollGeneration = 0;

  const rows = $derived(
    ORDER.map((entry) => permissions.find((item) => item.kind === entry.kind) ?? null),
  );
  const grantedCount = $derived(
    AUTH_KINDS.filter((kind) => permissions.find((item) => item.kind === kind)?.state === "granted").length,
  );
  const pendingCount = $derived(AUTH_KINDS.length - grantedCount);
  const progress = $derived(grantedCount / AUTH_KINDS.length);
  const busy = $derived(busyKind !== null || batch !== null);
  const statusLine = $derived(
    batch
      ? `正在请求 ${batch.index} / ${batch.total}：${META[batch.kind].title}…`
      : busyKind
        ? `正在请求「${META[busyKind].title}」…`
        : message,
  );

  function isAuthKind(kind: PermissionKind): kind is AuthKind {
    return (AUTH_KINDS as PermissionKind[]).includes(kind);
  }

  function rowOf(kind: PermissionKind): PermissionState | null {
    return permissions.find((item) => item.kind === kind) ?? null;
  }

  function canRequest(row: PermissionState | null): boolean {
    if (!row || !isAuthKind(row.kind)) return false;
    return row.state === "denied" || row.state === "unknown";
  }

  function statusText(row: PermissionState | null): string {
    if (!row) return "—";
    if (row.kind === "clipboard") return row.state === "not_applicable" ? "无需授权" : "—";
    if (row.kind === "autostart") {
      if (row.state === "granted") return "已开启";
      if (row.state === "denied") return "未开启";
      return "—";
    }
    if (row.state === "granted") return "已就绪";
    if (row.state === "denied") return META[row.kind].denied;
    return "—";
  }

  function statusTone(row: PermissionState | null): "ok" | "warn" | "ghost" {
    if (!row || row.kind === "clipboard") return "ghost";
    if (row.state === "granted") return "ok";
    if (row.state === "denied") return "warn";
    return "ghost";
  }

  /// 共用同一个在途刷新：焦点事件、轮询与请求完成同时触发时只发一次命令。
  function pull(): Promise<void> {
    if (!refreshInFlight) {
      refreshInFlight = onRefresh().finally(() => {
        refreshInFlight = null;
      });
    }
    return refreshInFlight;
  }

  async function quietRefresh(): Promise<boolean> {
    const hadPending = pendingCount > 0;
    refreshing = true;
    try {
      await pull();
      if (hadPending && pendingCount === 0) {
        message = "全部权限已就绪。";
        messageTone = "ok";
      }
      return true;
    } catch (reason) {
      message = `刷新失败：${String(reason)}`;
      messageTone = "error";
      return false;
    } finally {
      refreshing = false;
    }
  }

  async function refresh(): Promise<void> {
    if (refreshing) return;
    message = "";
    messageTone = "info";
    refreshing = true;
    try {
      await pull();
      if (pendingCount === 0) {
        message = "全部权限已就绪。";
        messageTone = "ok";
      }
    } catch (reason) {
      message = `刷新失败：${String(reason)}`;
      messageTone = "error";
    } finally {
      refreshing = false;
    }
  }

  function stopPoll(): void {
    pollGeneration += 1;
    if (pollTimer !== undefined) {
      clearInterval(pollTimer);
      pollTimer = undefined;
    }
  }

  /// 请求后短时轮询：在系统提示 / 系统设置里确认后无需手动刷新，最多 30 秒。
  function schedulePoll(targets: AuthKind[]): void {
    stopPoll();
    pollTargets = targets;
    const mine = pollGeneration;
    const deadline = Date.now() + POLL_WINDOW_MS;
    pollTimer = setInterval(() => {
      if (mine !== pollGeneration) return;
      if (Date.now() > deadline) {
        stopPoll();
        return;
      }
      void quietRefresh().then(() => {
        if (mine !== pollGeneration) return;
        if (pollTargets.every((kind) => rowOf(kind)?.state === "granted")) {
          stopPoll();
          if (messageTone !== "error") {
            message =
              pendingCount === 0
                ? "全部权限已就绪。"
                : `${pollTargets.map((kind) => `「${META[kind].title}」`).join("、")}已就绪。`;
            messageTone = "ok";
          }
        }
      });
    }, POLL_INTERVAL_MS);
  }

  async function authorize(kind: PermissionKind): Promise<void> {
    if (busy || !isAuthKind(kind)) return;
    const row = rowOf(kind);
    if (!row || row.state === "granted") return;
    stopPoll();
    busyKind = kind;
    message = "";
    messageTone = "info";
    try {
      const result: PermissionRequestResult = await systemPermissionRequest(kind);
      const refreshed = await quietRefresh();
      const state = refreshed ? (rowOf(kind)?.state ?? result.state) : result.state;
      if (state === "granted") {
        message = pendingCount === 0 ? "全部权限已就绪。" : `「${META[kind].title}」已就绪。`;
        messageTone = "ok";
      } else if (result.requested) {
        message = `已向系统请求「${META[kind].title}」授权，请在弹窗或系统设置中确认。`;
        schedulePoll([kind]);
      } else {
        message = `「${META[kind].title}」仍需授权，请打开系统设置手动开启。`;
      }
    } catch (reason) {
      message = `申请「${META[kind].title}」失败：${String(reason)}`;
      messageTone = "error";
    } finally {
      busyKind = null;
    }
  }

  /// 一键授权：严格按 屏幕录制 → 辅助功能 → 通知 串行发起，每次等系统调用返回后再继续。
  async function authorizeAll(): Promise<void> {
    if (busy) return;
    const queue = AUTH_KINDS.filter((kind) => rowOf(kind)?.state !== "granted");
    if (queue.length === 0) return;
    stopPoll();
    message = "";
    messageTone = "info";
    let failed = "";
    for (const [index, kind] of queue.entries()) {
      batch = { index: index + 1, total: queue.length, kind };
      try {
        await systemPermissionRequest(kind);
        const refreshed = await quietRefresh();
        if (!refreshed) {
          failed = "已发起申请，但刷新权限状态失败；请稍后手动刷新。";
          break;
        }
      } catch (reason) {
        failed = `申请「${META[kind].title}」失败：${String(reason)}`;
        break;
      }
    }
    batch = null;
    if (failed) {
      message = failed;
      messageTone = "error";
      return;
    }
    if (pendingCount === 0) {
      message = "全部权限已就绪。";
      messageTone = "ok";
    } else {
      message = "已依次向系统发起申请；请在弹窗或系统设置中确认，返回本页后状态会自动刷新。";
      messageTone = "info";
      schedulePoll(queue);
    }
  }

  async function open(kind: PermissionKind): Promise<void> {
    if (busy) return;
    message = "";
    messageTone = "info";
    try {
      const ok = await permissionsOpenSettings(kind);
      if (!ok) {
        message = `无法打开「${META[kind].title}」的系统设置。`;
        messageTone = "error";
        return;
      }
      message = `已打开「${META[kind].title}」的系统设置；切回本页会自动刷新。`;
      if (isAuthKind(kind)) schedulePoll([kind]);
    } catch (reason) {
      message = `打开系统设置失败：${String(reason)}`;
      messageTone = "error";
    }
  }

  /// 重新运行引导（D5）：通知主面板打开 onboarding 向导（已打开则保持）。
  async function rerunOnboarding(): Promise<void> {
    message = "";
    messageTone = "info";
    try {
      if (isMockMode) {
        window.dispatchEvent(new Event("onboarding:open"));
      } else {
        await emitTo("panel", "onboarding:open", null);
      }
      message = "已重新运行引导：请切到主面板查看向导。";
      messageTone = "ok";
    } catch (reason) {
      message = `无法打开引导：${String(reason)}`;
      messageTone = "error";
    }
  }

  onMount(() => {
    const onFocus = () => {
      void quietRefresh();
    };
    const onVisibility = () => {
      if (document.visibilityState === "visible") void quietRefresh();
    };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVisibility);
      stopPoll();
    };
  });
</script>

{#snippet kindIcon(kind: PermissionKind)}
  {#if kind === "screen_recording"}
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
      <rect x="2" y="3" width="12" height="8" rx="1.5" />
      <path d="M5.5 13.5h5M8 11v2.5" />
    </svg>
  {:else if kind === "accessibility"}
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
      <circle cx="8" cy="3.2" r="1.3" />
      <path d="M3 6h10M8 6v4M8 10l-2.5 3.5M8 10l2.5 3.5" />
    </svg>
  {:else if kind === "notifications"}
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
      <path d="M4 11V7a4 4 0 0 1 8 0v4l1 1.5H3L4 11z" />
      <path d="M6.5 13.5a1.5 1.5 0 0 0 3 0" />
    </svg>
  {:else if kind === "clipboard"}
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
      <rect x="3.5" y="3" width="9" height="10.5" rx="1.5" />
      <path d="M6 3v2.5h4V3M6 8h4M6 10.5h3" />
    </svg>
  {:else}
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
      <path d="M8 2v6" />
      <path d="M4.5 4.5a5 5 0 1 0 7 0" />
    </svg>
  {/if}
{/snippet}

<PageHeader title="系统权限" subtitle="屏幕录制、辅助功能与通知由 macOS 管理">
  {#snippet pill()}
    {#if pendingCount === 0}
      <StatePill tone="ok" text="全部已授权" />
    {:else}
      <StatePill tone="warn" text={`${pendingCount} 项待授权`} />
    {/if}
  {/snippet}
</PageHeader>

<div class="set-stack perm-stack">
  <Card>
    <div class="overview">
      <div class="overview-top">
        <div class="ring-wrap" aria-hidden="true">
          <svg class="ring" viewBox="0 0 40 40">
            <circle class="ring-track" cx="20" cy="20" r={RING_RADIUS} />
            <circle
              class="ring-fill"
              class:complete={pendingCount === 0}
              cx="20"
              cy="20"
              r={RING_RADIUS}
              stroke-dasharray={RING_CIRCUMFERENCE}
              stroke-dashoffset={RING_CIRCUMFERENCE * (1 - progress)}
              transform="rotate(-90 20 20)"
            />
          </svg>
          <span class="ring-label">{grantedCount}/{AUTH_KINDS.length}</span>
        </div>
        <div class="overview-copy">
          <span class="overview-title">已授权 {grantedCount} / {AUTH_KINDS.length}</span>
          <span class="overview-sub">
            {pendingCount === 0 ? "三项系统权限均已就绪。" : "点击「授权」会弹出系统提示，请在弹窗中确认。"}
          </span>
        </div>
        <div class="overview-actions">
          <button
            type="button"
            class="primary big"
            data-testid="permission-authorize-all"
            onclick={() => void authorizeAll()}
            disabled={pendingCount === 0 || busy}
            aria-busy={batch !== null}
          >
            {batch
              ? `请求中 ${batch.index}/${batch.total}…`
              : pendingCount === 0
                ? "全部已授权"
                : busyKind
                  ? "请求中…"
                  : "一键授权"}
          </button>
          <button
            type="button"
            class="ghost refresh"
            id="row-permissionRefresh"
            data-testid="permission-refresh"
            onclick={() => void refresh()}
            disabled={refreshing || busy}
            aria-label="刷新权限状态"
            title="刷新权限状态"
          >
            <svg class="refresh-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M12.5 8a4.5 4.5 0 1 1-1.3-3.2" />
              <path d="M12.5 2.5V5h-2.5" />
            </svg>
            <span>{refreshing ? "刷新中…" : "刷新"}</span>
          </button>
        </div>
      </div>
      <div
        class="progress"
        role="progressbar"
        aria-label="权限授权进度"
        aria-valuemin={0}
        aria-valuemax={AUTH_KINDS.length}
        aria-valuenow={grantedCount}
      >
        <div class="progress-fill" class:complete={pendingCount === 0} style={`width: ${progress * 100}%`}></div>
      </div>
      {#if statusLine}
        <p
          class="status-line"
          class:ok={!busy && messageTone === "ok"}
          class:error={!busy && messageTone === "error"}
          role="status"
          aria-live="polite"
        >{statusLine}</p>
      {/if}
    </div>
  </Card>

  <Card title="权限项目" meta={pendingCount === 0 ? "全部就绪" : `${pendingCount} 项待授权`}>
    {#each ORDER as entry, index (entry.kind)}
      {@const kind = entry.kind}
      {@const row = rows[index]}
      <div class="row perm-row" id={`row-${entry.anchor}`}>
        <span
          class="perm-icon"
          class:ok={row?.state === "granted"}
          class:na={kind === "clipboard"}
          aria-hidden="true"
        >
          {@render kindIcon(kind)}
        </span>
        <div class="label">
          <span class="name">{META[kind].title}</span>
          <span class="row-hint">{row?.detail ?? META[kind].hint}</span>
        </div>
        <div class="ctl">
          <span data-testid={`permission-state-${kind}`}>
            <StatePill tone={statusTone(row)} text={statusText(row)} />
          </span>
          {#if canRequest(row)}
            <button
              type="button"
              class="primary"
              data-testid={`permission-request-${kind}`}
              onclick={() => void authorize(kind)}
              disabled={busy}
              aria-busy={busyKind === kind || batch?.kind === kind}
            >
              {busyKind === kind || batch?.kind === kind ? "请求中…" : "授权"}
            </button>
          {/if}
          {#if row?.actionable && row.deepLink}
            <button
              type="button"
              class="ghost"
              data-testid={`permission-open-${kind}`}
              onclick={() => void open(kind)}
              disabled={busy}
            >
              <svg class="ext" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d="M4.5 2.5h5v5" />
                <path d="M9.5 2.5 2.5 9.5" />
              </svg>
              <span>打开系统设置</span>
            </button>
          {/if}
        </div>
      </div>
    {/each}
  </Card>

  <Card title="首次使用引导">
    <Row title="重新运行引导" hint="再次打开「权限自检 → 热键自检 → 完成」向导">
      <button type="button" class="ghost" data-testid="onboarding-rerun" onclick={() => void rerunOnboarding()}>重新运行引导</button>
    </Row>
  </Card>

  <p class="set-note perm-note">
    macOS 不允许应用代替授权：请在弹窗或系统设置中确认；屏幕录制授权后可能需重启。
  </p>
</div>

<style>
  .perm-stack { gap: 8px; }
  .overview { display: flex; flex-direction: column; gap: 6px; padding: 10px 14px 9px; }
  .overview-top { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .ring-wrap { position: relative; flex: 0 0 40px; width: 40px; height: 40px; }
  .ring { display: block; width: 40px; height: 40px; }
  .ring-track { fill: none; stroke: var(--fill-2); stroke-width: 3.5; }
  .ring-fill { fill: none; stroke: var(--accent-solid); stroke-width: 3.5; stroke-linecap: round; transition: stroke-dashoffset var(--dur-fast) ease; }
  .ring-fill.complete { stroke: var(--success-fill); }
  .ring-label { position: absolute; inset: 0; display: grid; place-items: center; font-size: 11px; font-weight: 600; font-variant-numeric: tabular-nums; color: var(--ink); }
  .overview-copy { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .overview-title { font-size: 15px; font-weight: 600; line-height: 1.3; letter-spacing: -0.01em; color: var(--ink); }
  .overview-sub { font-size: 11px; line-height: 1.45; color: var(--ink-3); }
  .overview-actions { flex: 0 0 auto; display: flex; align-items: center; gap: 4px; }
  .progress { height: 4px; border-radius: var(--r-pill); background: var(--fill); overflow: hidden; }
  .progress-fill { height: 100%; border-radius: inherit; background: var(--accent-solid); transition: width var(--dur-fast) ease; }
  .progress-fill.complete { background: var(--success-fill); }
  .status-line { margin: 0; font-size: 11px; line-height: 1.45; color: var(--ink-2); overflow-wrap: anywhere; }
  .status-line.ok { color: var(--success); }
  .status-line.error { color: var(--danger); }

  .perm-row { display: flex; align-items: center; gap: 10px; min-height: 47px; padding: 6px 12px; scroll-margin: 80px; }
  .perm-row + .perm-row { box-shadow: inset 0 1px 0 var(--hairline); }
  .perm-row:hover { background: color-mix(in srgb, var(--ink) 4%, transparent); }
  .perm-icon { flex: 0 0 28px; width: 28px; height: 28px; display: grid; place-items: center; border-radius: 7px; background: var(--fill); color: var(--ink-2); }
  .perm-icon.ok { background: var(--success-tint); color: var(--success); }
  .perm-icon.na { color: var(--ink-3); }
  .perm-icon svg { width: 16px; height: 16px; }
  .label { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .name { font-size: 12.5px; font-weight: 500; line-height: 1.35; color: var(--ink); }
  .row-hint { font-size: 11px; line-height: 1.45; color: var(--ink-3); overflow-wrap: anywhere; white-space: normal; }
  .ctl { flex: 0 0 auto; display: flex; align-items: center; justify-content: flex-end; gap: 6px; }

  .primary, .ghost {
    appearance: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    height: 28px;
    padding: 0 11px;
    border-radius: var(--r-control);
    border: 1px solid transparent;
    font: inherit;
    font-size: 12px;
    line-height: 1;
    cursor: pointer;
    white-space: nowrap;
    transition: background var(--dur-fast) ease, color var(--dur-fast) ease, border-color var(--dur-fast) ease;
  }
  .primary { background: var(--accent-solid); color: #fff; font-weight: 600; box-shadow: var(--shadow-control); }
  .primary:hover:not(:disabled) { background: var(--accent-solid-hover); }
  .primary.big { height: 30px; padding: 0 14px; }
  .primary:disabled { opacity: 0.45; cursor: default; }
  .ghost { padding: 0 8px; background: transparent; color: var(--ink-2); }
  .ghost:hover:not(:disabled) { background: var(--fill); color: var(--ink); }
  .ghost:disabled { opacity: 0.45; cursor: default; }
  .refresh-icon { width: 12px; height: 12px; flex: 0 0 auto; }
  .ext { width: 11px; height: 11px; flex: 0 0 auto; }
  .perm-note { margin: 0 2px; line-height: 1.55; }
</style>
