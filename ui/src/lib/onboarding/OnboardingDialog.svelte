<script lang="ts">
  /// 首次使用引导（D5 · 原型 global--onboarding）：权限自检 → 热键自检 → 完成。
  /// 权限走现有 permissionsSnapshot / permissionsOpenSettings 命令；热键只读展示 + 每项恢复默认（settings_patch）。
  import { onMount } from "svelte";
  import "../../../../.open-design/redesign/src/domains/global.css";
  import { isMockMode } from "../mock";
  import { clipboardStatus } from "../clipboard/api";
  import {
    permissionsOpenSettings,
    permissionsSnapshot,
    snipHotkeysStatus,
  } from "../settings/api";
  import { defaultSettings } from "../settings/defaults";
  import {
    formatChord,
    formatHotkey,
    hotkeyStateEcho,
    parseChord,
    sameHotkey,
    SNIP_HOTKEY_FIELDS,
    type HotkeyStateEcho,
    type SnipHotkeyField,
  } from "../settings/hotkey";
  import type {
    DeepPartial,
    PermissionKind,
    PermissionState,
    Settings,
    SnipHotkeyStatus,
  } from "../settings/types";

  let {
    settings,
    onskip,
    ondone,
    onpatch,
  }: {
    settings: Settings | null;
    onskip: () => void;
    ondone: () => void;
    onpatch: (value: DeepPartial<Settings>) => Promise<boolean>;
  } = $props();

  const STEPS = ["权限自检", "热键自检", "完成"];
  const DEFAULT_SNIP_HOTKEYS = defaultSettings().snip.hotkey;
  const DEFAULT_CLIPBOARD_HOTKEY = defaultSettings().clipboard.hotkey;

  const PERMS: { kind: PermissionKind; anchor: string; name: string; desc: string }[] = [
    { kind: "screen_recording", anchor: "screen", name: "屏幕录制", desc: "截图、OCR 与贴图需要" },
    { kind: "accessibility", anchor: "accessibility", name: "辅助功能", desc: "直接粘贴到前台 App 需要" },
    { kind: "notifications", anchor: "notify", name: "通知", desc: "额度提醒与截图结果" },
    { kind: "clipboard", anchor: "clipboard", name: "剪贴板监听", desc: "记录复制的文本、图片与文件" },
  ];

  const HOTKEY_META: Record<SnipHotkeyField, { anchor: string; label: string }> = {
    region: { anchor: "region", label: "区域截图" },
    window: { anchor: "window", label: "窗口截图" },
    fullScreen: { anchor: "full", label: "全屏截图" },
    scroll: { anchor: "scroll", label: "滚动截图" },
    ocr: { anchor: "ocr", label: "OCR 识别" },
    pin: { anchor: "pin", label: "截图并贴图" },
  };

  interface HotkeyRow {
    id: string;
    anchor: string;
    label: string;
    display: string;
    isDefault: boolean;
    state: HotkeyStateEcho;
  }

  let current = $state(0);
  let permissions = $state<PermissionState[]>([]);
  let snipStatus = $state<Record<string, SnipHotkeyStatus>>({});
  let clipboardEcho = $state<HotkeyStateEcho | null>(null);
  let statusesReady = $state(false);
  let toastText = $state("");
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let resetFlash = $state("");
  let resetTimer: ReturnType<typeof setTimeout> | undefined;
  let resetting = $state("");
  let sheetEl: HTMLDivElement | undefined = $state();
  let bodyEl: HTMLDivElement | undefined = $state();

  const FOCUSABLE =
    'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

  function toast(text: string): void {
    toastText = text;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastText = "";
      toastTimer = undefined;
    }, 1900);
  }

  function permissionState(kind: PermissionKind): "granted" | "denied" | "unknown" {
    const row = permissions.find((item) => item.kind === kind);
    if (!row) return "unknown";
    if (row.state === "granted") return "granted";
    if (row.state === "denied") return "denied";
    return "unknown";
  }

  function permissionText(kind: PermissionKind): string {
    const state = permissionState(kind);
    if (state === "granted") return "已授权";
    if (state === "denied") return "未授权";
    return "—";
  }

  function permissionTone(kind: PermissionKind): "ok" | "warn" | "muted" {
    const state = permissionState(kind);
    if (state === "granted") return "ok";
    if (state === "denied") return "warn";
    return "muted";
  }

  const permissionCounts = $derived.by(() => {
    let denied = 0;
    let unknown = 0;
    for (const item of PERMS) {
      const state = permissionState(item.kind);
      if (state === "denied") denied += 1;
      else if (state === "unknown") unknown += 1;
    }
    return { denied, unknown };
  });

  const hotkeyRows = $derived.by((): HotkeyRow[] => {
    const rows: HotkeyRow[] = [];
    for (const field of SNIP_HOTKEY_FIELDS) {
      const currentChord = settings?.snip.hotkey[field] ?? DEFAULT_SNIP_HOTKEYS[field];
      const parsed = parseChord(currentChord);
      const def = parseChord(DEFAULT_SNIP_HOTKEYS[field]);
      const status = snipStatus[field];
      rows.push({
        id: field,
        anchor: HOTKEY_META[field].anchor,
        label: HOTKEY_META[field].label,
        display: settings ? formatHotkey(parsed) : "—",
        isDefault: sameHotkey(parsed, def),
        state: status
          ? hotkeyStateEcho(status.state, status.detail ?? status.note ?? null)
          : { tone: "warn", code: "unknown", label: "状态未知", detail: "尚未读取到注册结果" },
      });
    }
    const clip = settings?.clipboard.hotkey ?? DEFAULT_CLIPBOARD_HOTKEY;
    rows.push({
      id: "clipboard",
      anchor: "clipboard",
      label: "剪贴板",
      display: settings ? formatHotkey(clip) : "—",
      isDefault: sameHotkey(clip, DEFAULT_CLIPBOARD_HOTKEY),
      state:
        clipboardEcho ??
        { tone: "warn", code: "unknown", label: "状态未知", detail: "尚未读取到注册结果" },
    });
    return rows;
  });

  const hotkeySummary = $derived.by(() => {
    const total = hotkeyRows.length;
    if (!statusesReady) return `${total} 个 · 状态读取中`;
    const broken = hotkeyRows.filter((row) => row.state.code !== "ok").length;
    return broken === 0 ? `${total} 个 · 已全部注册` : `${total} 个 · ${broken} 个未生效`;
  });

  /// 冲突检测：7 个可配置热键归一后两两比较（跨组 + 组内重复）；系统保留键由录制器拒绝保存。
  const conflicts = $derived.by((): string[] => {
    if (!settings) return [];
    const entries: { label: string; chord: string; display: string }[] = [
      {
        label: "剪贴板",
        chord: formatChord(settings.clipboard.hotkey),
        display: formatHotkey(settings.clipboard.hotkey),
      },
      ...SNIP_HOTKEY_FIELDS.map((field) => {
        const parsed = parseChord(settings.snip.hotkey[field] ?? "");
        return {
          label: HOTKEY_META[field].label,
          chord: parsed.key ? formatChord(parsed) : "",
          display: formatHotkey(parsed),
        };
      }),
    ];
    const seen = new Map<string, string>();
    const out: string[] = [];
    for (const entry of entries) {
      if (!entry.chord) continue;
      const previous = seen.get(entry.chord);
      if (previous) out.push(`${entry.display} 在「${previous}」与「${entry.label}」重复`);
      else seen.set(entry.chord, entry.label);
    }
    return out;
  });

  async function loadPermissions(): Promise<void> {
    try {
      permissions = await permissionsSnapshot();
    } catch {
      permissions = [];
    }
  }

  async function loadStatuses(): Promise<void> {
    try {
      const list = await snipHotkeysStatus();
      snipStatus = Object.fromEntries(list.map((item) => [item.action, item]));
    } catch {
      snipStatus = {};
    }
    try {
      if (isMockMode) {
        clipboardEcho = { tone: "ok", code: "ok", label: "已注册", detail: "" };
      } else {
        const status = await clipboardStatus();
        clipboardEcho = hotkeyStateEcho(status.hotkey_state, status.hotkey_reason);
      }
    } catch {
      clipboardEcho = null;
    }
    statusesReady = true;
  }

  async function openPermission(kind: PermissionKind): Promise<void> {
    try {
      const ok = await permissionsOpenSettings(kind);
      if (!ok) toast("无法打开系统设置");
    } catch {
      toast("打开系统设置失败");
    }
  }

  async function resetHotkey(row: HotkeyRow): Promise<void> {
    if (!settings || resetting) return;
    resetting = row.id;
    try {
      const patch: DeepPartial<Settings> =
        row.id === "clipboard"
          ? { clipboard: { hotkey: { ...DEFAULT_CLIPBOARD_HOTKEY } } }
          : { snip: { hotkey: { [row.id]: DEFAULT_SNIP_HOTKEYS[row.id as SnipHotkeyField] } } };
      const ok = await onpatch(patch);
      if (!ok) {
        toast(`恢复默认失败：${row.label}`);
        return;
      }
      const def =
        row.id === "clipboard"
          ? DEFAULT_CLIPBOARD_HOTKEY
          : parseChord(DEFAULT_SNIP_HOTKEYS[row.id as SnipHotkeyField]);
      toast(`已恢复默认：${row.label} ${formatHotkey(def)}`);
      resetFlash = row.id;
      if (resetTimer) clearTimeout(resetTimer);
      resetTimer = setTimeout(() => {
        resetFlash = "";
        resetTimer = undefined;
      }, 700);
      setTimeout(() => void loadStatuses(), 600);
    } finally {
      resetting = "";
    }
  }

  function goTo(step: number): void {
    if (step < 0 || step > 2) return;
    current = step;
    if (bodyEl) bodyEl.scrollTop = 0;
    sheetEl?.focus({ preventScroll: true });
  }

  function next(): void {
    if (current >= 2) {
      ondone();
      return;
    }
    goTo(current + 1);
  }

  function previous(): void {
    if (current <= 0) return;
    goTo(current - 1);
  }

  function rerun(): void {
    goTo(0);
    toast("已重新运行引导 · 从第 1 步开始");
  }

  function focusables(): HTMLElement[] {
    if (!sheetEl) return [];
    return Array.from(sheetEl.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
      (el) => el.getClientRects().length > 0,
    );
  }

  function cycleFocus(backwards: boolean): void {
    const list = focusables();
    if (list.length === 0) {
      sheetEl?.focus({ preventScroll: true });
      return;
    }
    const index = list.indexOf(document.activeElement as HTMLElement);
    const target = backwards
      ? index <= 0 ? list.length - 1 : index - 1
      : index < 0 || index === list.length - 1 ? 0 : index + 1;
    list[target]?.focus({ preventScroll: true });
  }

  /// 弹层键位（与原型一致）：Esc 跳过；⌘/Ctrl+Enter 下一步/开始使用；←/→ 切步骤；Tab 焦点循环。
  function onDialogKeydown(event: KeyboardEvent): void {
    event.stopPropagation();
    if (event.isComposing || event.keyCode === 229) return;
    if (event.key === "Escape") {
      event.preventDefault();
      onskip();
      return;
    }
    const mod = event.metaKey || event.ctrlKey;
    if (mod && !event.altKey && !event.shiftKey && event.key === "Enter") {
      event.preventDefault();
      next();
      return;
    }
    if (!mod && !event.altKey && event.key === "ArrowRight") {
      event.preventDefault();
      next();
      return;
    }
    if (!mod && !event.altKey && event.key === "ArrowLeft") {
      event.preventDefault();
      previous();
      return;
    }
    if (event.key === "Tab") {
      event.preventDefault();
      cycleFocus(event.shiftKey);
    }
  }

  onMount(() => {
    const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    sheetEl?.focus({ preventScroll: true });
    void loadPermissions();
    void loadStatuses();
    const onFocus = () => void loadPermissions();
    const onVisibility = () => {
      if (document.visibilityState === "visible") void loadPermissions();
    };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVisibility);
      if (toastTimer) clearTimeout(toastTimer);
      if (resetTimer) clearTimeout(resetTimer);
      queueMicrotask(() => {
        if (previousFocus && previousFocus.isConnected) previousFocus.focus({ preventScroll: true });
      });
    };
  });
</script>

<div
  class="rd rd-panel rd-global g-host"
  style="inset: auto; left: 50%; top: 50%; width: var(--rd-w, 432px); height: var(--rd-h, 560px); transform: translate(-50%, -50%);"
  data-testid="onboarding-layer"
  data-view="global/onboarding"
  data-od-id="onb-root"
>
  <div class="g-under" aria-hidden="true" data-od-id="onb-under"></div>
  <div class="g-layer onb-layer" data-od-id="onb-layer">
    <div class="g-scrim" role="presentation" data-testid="onboarding-scrim" data-od-id="onb-scrim" onclick={onskip}></div>
    <div
      class="g-sheet onb-sheet"
      role="dialog"
      aria-modal="true"
      aria-labelledby="onb-title"
      tabindex="-1"
      bind:this={sheetEl}
      data-testid="onboarding-sheet"
      data-od-id="onb-sheet"
      onkeydown={onDialogKeydown}
      onkeyup={(event) => event.stopPropagation()}
    >
      <header class="onb-head" data-od-id="onb-head">
        <div class="onb-head-text">
          <span class="onb-kicker">首次使用引导</span>
          <h2 id="onb-title" data-od-id="onb-title">欢迎使用一览</h2>
        </div>
        <button type="button" class="onb-skip" data-testid="onboarding-skip" data-od-id="onb-skip" onclick={onskip}>跳过</button>
      </header>
      <nav class="onb-steps" aria-label="引导步骤" data-od-id="onb-steps">
        {#each STEPS as label, index (label)}
          {#if index > 0}<span class="onb-step-line" aria-hidden="true"></span>{/if}
          <button
            type="button"
            class="onb-step"
            class:is-current={current === index}
            class:is-done={index < current}
            aria-current={current === index ? "step" : undefined}
            data-step-go={index}
            data-od-id={`onb-step-${index}`}
            onclick={() => goTo(index)}
          ><span class="onb-dot">{index + 1}</span><span>{label}</span></button>
        {/each}
      </nav>
      <div class="onb-body" data-od-id="onb-body" bind:this={bodyEl}>
        <section class="onb-pane" hidden={current !== 0} data-od-id="onb-pane-perms">
          <p class="onb-lead">先花 30 秒确认权限。之后 ⌃⇧S 截图、⌥⌘V 呼出剪贴板都靠它们。</p>
          <div class="onb-sec-head">
            <h3>权限自检</h3>
            <span class="onb-count">{PERMS.length} 项 · {permissionCounts.denied} 项未授权 · {permissionCounts.unknown} 项未知</span>
          </div>
          <ul class="onb-perms" role="list">
            {#each PERMS as perm (perm.kind)}
              <li class="onb-perm" data-od-id={`onb-perm-${perm.anchor}`}>
                <span class="onb-perm-ico">
                  {#if perm.kind === "screen_recording"}
                    <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><rect x="2" y="3" width="12" height="8.4" rx="1.6"/><path d="M5.4 13.6h5.2M8 11.4v2.2"/></svg>
                  {:else if perm.kind === "accessibility"}
                    <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="3.2" r="1.4"/><path d="M2.8 6.4h10.4M8 6.4v3.2M8 9.6 5.4 13.6M8 9.6l2.6 4"/></svg>
                  {:else if perm.kind === "notifications"}
                    <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M4 10.6V7.2a4 4 0 0 1 8 0v3.4l1.2 1.4H2.8L4 10.6z"/><path d="M6.4 13.6a1.8 1.8 0 0 0 3.2 0"/></svg>
                  {:else}
                    <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><rect x="3.4" y="2.8" width="9.2" height="10.6" rx="1.8"/><path d="M6 2.8V5h4V2.8"/><path d="M5.8 8.6h4.4M5.8 11h3"/></svg>
                  {/if}
                </span>
                <span class="onb-perm-main">
                  <span class="onb-perm-name">{perm.name}</span>
                  <span class="onb-perm-desc">{perm.desc}</span>
                </span>
                <span
                  class={`onb-chip ${permissionTone(perm.kind)}`}
                  data-od-id={`onb-perm-${perm.anchor}-state`}
                >{permissionText(perm.kind)}</span>
                <button
                  type="button"
                  class="onb-mini"
                  class:is-attn={permissionState(perm.kind) === "denied"}
                  data-open-settings={perm.name}
                  data-od-id={`onb-perm-${perm.anchor}-open`}
                  onclick={() => void openPermission(perm.kind)}
                >打开系统设置</button>
              </li>
            {/each}
          </ul>
          <p class="onb-note">状态未知显示「—」，不当作已授权。可随时在「设置 › 系统权限」复查。</p>
        </section>
        <section class="onb-pane" hidden={current !== 1} data-od-id="onb-pane-hotkeys">
          <p class="onb-lead">7 个全局热键当前值（只读）。冲突或想换回默认时点「恢复默认」。</p>
          <div class="onb-sec-head">
            <h3>当前热键</h3>
            <span class="onb-count">{hotkeySummary}</span>
          </div>
          <ul class="onb-hotkeys" role="list" data-od-id="onb-hotkeys">
            {#each hotkeyRows as row (row.id)}
              <li class="onb-hk" class:is-reset={resetFlash === row.id} data-hk-row data-od-id={`onb-hk-${row.anchor}`}>
                <span class="onb-hk-name">{row.label}</span>
                <span class="onb-hk-keys"><kbd>{row.display}</kbd></span>
                <span class={`onb-chip ${row.state.tone === "ok" ? "ok" : "warn"}`}>{row.state.label}</span>
                <button
                  type="button"
                  class="onb-mini"
                  data-reset={row.label}
                  data-keys={row.display}
                  disabled={!settings || resetting === row.id}
                  onclick={() => void resetHotkey(row)}
                >恢复默认</button>
              </li>
            {/each}
          </ul>
          <div class="onb-warn" role="note" data-od-id="onb-conflict">
            <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.4 14.2 13H1.8L8 2.4z"/><path d="M8 6.2v3.2M8 11.3v.2"/></svg>
            {#if conflicts.length > 0}
              <span><b>发现冲突</b>：{conflicts.join("；")}。点对应行的「恢复默认」可一键修复。</span>
            {:else}
              <span><b>保留键提示</b>：⌘Space（Spotlight）、⌘⇧3/4/5（系统截图）等系统保留键录制时直接拒绝并提示原因，不会保存。</span>
            {/if}
          </div>
        </section>
        <section class="onb-pane" hidden={current !== 2} data-od-id="onb-pane-done">
          <p class="onb-lead">一切就绪。记住这三个最常用的快捷键：</p>
          <ul class="onb-keys" role="list">
            <li class="onb-key-card" data-od-id="onb-key-capture">
              <kbd>{settings ? formatHotkey(parseChord(settings.snip.hotkey.region ?? DEFAULT_SNIP_HOTKEYS.region)) : "⌃⇧S"}</kbd>
              <span><b>区域截图</b><small>框选后标注、OCR 或贴图</small></span>
            </li>
            <li class="onb-key-card" data-od-id="onb-key-clipboard">
              <kbd>{settings ? formatHotkey(settings.clipboard.hotkey) : "⌥⌘V"}</kbd>
              <span><b>剪贴板</b><small>搜索历史并粘贴到前台 App</small></span>
            </li>
            <li class="onb-key-card" data-od-id="onb-key-settings">
              <kbd>⌘,</kbd>
              <span><b>设置</b><small>改热键、通知与权限</small></span>
            </li>
          </ul>
          <p class="onb-note" data-od-id="onb-rerun-note">之后可在「设置 › 系统权限」里点「重新运行引导」再次打开这个向导。</p>
          <button type="button" class="onb-btn" data-onb-rerun data-od-id="onb-rerun" onclick={rerun}>重新运行引导</button>
        </section>
      </div>
      <footer class="onb-foot" data-od-id="onb-foot">
        <span class="onb-step-label" data-onb-step-label>第 {current + 1} 步 / 共 3 步 · {STEPS[current]}</span>
        <span class="onb-foot-actions">
          <button type="button" class="onb-btn" hidden={current === 0} data-testid="onboarding-prev" data-od-id="onb-prev" onclick={previous}>上一步</button>
          <button type="button" class="onb-btn primary" data-testid="onboarding-next" data-od-id="onb-next" onclick={next}>{current === 2 ? "开始使用" : "下一步"}</button>
        </span>
      </footer>
      <div class="onb-toast" role="status" aria-live="polite" hidden={toastText === ""} data-testid="onboarding-toast" data-od-id="onb-toast">{toastText}</div>
    </div>
  </div>
  <!-- 隐藏锚点（原型同款）：引导关闭后的「重新运行引导」入口生产由设置页承载；保留 DOM 以对齐原型锚点。 -->
  <button type="button" class="g-reopen" data-onb-reopen hidden data-testid="onboarding-reopen" data-od-id="onb-reopen" onclick={rerun}>重新运行引导</button>
</div>
