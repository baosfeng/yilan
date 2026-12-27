<script lang="ts">
  /// 剪贴板：呼出热键、面板位置与高度、采集范围、忽略应用、存储与权限。字段全部对 core ClipboardSettings。
  import Card from "../Card.svelte";
  import HotkeyRecorder from "../controls/HotkeyRecorder.svelte";
  import ListEditor from "../controls/ListEditor.svelte";
  import Segmented from "../controls/Segmented.svelte";
  import Select from "../controls/Select.svelte";
  import Stepper from "../controls/Stepper.svelte";
  import Switch from "../controls/Switch.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import StatePill from "../StatePill.svelte";
  import { onMount } from "svelte";
  import { formatBytesShort } from "../../format";
  import { hotkeyConflictMatrix, hotkeyStateEcho, parseChord, sameHotkey, SNIP_HOTKEY_FIELDS, SNIP_HOTKEY_LABELS, validateHotkeyChoice, type HotkeySlot } from "../hotkey";
  import { defaultSettings } from "../defaults";
  import { clipboardStorage } from "../api";
  import * as clipApi from "../../clipboard/api";
  import type { ClipLockStatus, ClipSortMode } from "../../clipboard/types";
  import type { CaptureMode, ClipStorage, DeepPartial, Hotkey, PanelHeightLayout, PanelPosition, Settings } from "../types";

  let {
    settings,
    patch,
    storage,
    onClear,
  }: {
    settings: Settings;
    patch: (value: DeepPartial<Settings>) => Promise<boolean> | void;
    storage: ClipStorage | null;
    onClear: () => Promise<void>;
  } = $props();

  const POSITIONS = [
    { id: "cursorScreen", title: "鼠标所在屏" },
    { id: "mainScreen", title: "主屏" },
    { id: "activeWindow", title: "活动窗口" },
    { id: "lastPosition", title: "上次位置" },
  ];

  /// 置顶项（收藏）位置（M16.4 · G13）：top 旧行为 / bottom 排最后。
  const PIN_TO_OPTIONS = [
    { id: "top", label: "置顶" },
    { id: "bottom", label: "置底" },
  ];

  const HEIGHTS = [
    { id: "standard", title: "标准" },
    { id: "compact", title: "紧凑" },
    { id: "tall", title: "加高" },
  ];

  const MODES = [
    { id: "polling", title: "轮询（实时）" },
    { id: "on_demand", title: "按需（打开面板时）" },
  ];

  /// 与面板下拉同一组顺序（M16.2 · G3）。
  const SORTS = [
    { id: "lastCopiedAt", title: "最近复制" },
    { id: "firstCopiedAt", title: "首次复制" },
    { id: "numberOfCopies", title: "复制次数" },
  ];

  /// 高度档 = 相对基准 panelHeight 的偏移（与 core effective_panel_height 同口径）。
  const HEIGHT_DELTAS: Record<PanelHeightLayout, number> = { compact: -100, standard: 0, tall: 100 };

  let confirming = $state(false);
  /// 跨组冲突提示（INT-03）：呼出热键与截图六键撞键时不保存，指出撞到的截图动作。
  let hotkeyConflict = $state("");
  const DEFAULT_CLIPBOARD_HOTKEY = defaultSettings().clipboard.hotkey;
  const DEFAULT_SNIP_HOTKEYS = defaultSettings().snip.hotkey;
  /// 全量冲突矩阵（M24 · D4）：保留键 / 组内重复 / 跨组重复，实时由当前设置推导。
  const hotkeyMatrix = $derived(hotkeyConflictMatrix(settings.clipboard.hotkey, settings.snip.hotkey));
  /// M24 D7：`clipboard.pasteKeepOpen` 由 impl-system 登记到 core / Settings 类型与 defaults；缺键按 false。
  function pasteKeepOpen(current: Settings): boolean {
    return (current.clipboard as unknown as { pasteKeepOpen?: boolean }).pasteKeepOpen === true;
  }
  function setPasteKeepOpen(value: boolean): void {
    patch({ clipboard: { pasteKeepOpen: value } } as unknown as DeepPartial<Settings>);
  }
  /// 后端 ClipStatus 的 hotkey_available / hotkey_state / hotkey_reason 回显（改键后重新回读）。
  let hotkeyStatus = $state<ClipStorage | null>(null);
  let hotkeyLoad = $state<"loading" | "ready" | "error">("loading");
  let hotkeyError = $state("");
  let hotkeySeq = 0;
  const hotkeyEcho = $derived(hotkeyStatus ? hotkeyStateEcho(hotkeyStatus.hotkeyState, hotkeyStatus.hotkeyReason) : null);

  async function refreshHotkeyStatus(): Promise<void> {
    const mine = ++hotkeySeq;
    hotkeyLoad = "loading";
    try {
      const next = await clipboardStorage();
      if (mine !== hotkeySeq) return;
      hotkeyStatus = next;
      hotkeyLoad = "ready";
      hotkeyError = "";
    } catch (error) {
      if (mine !== hotkeySeq) return;
      hotkeyStatus = null;
      hotkeyLoad = "error";
      hotkeyError = error instanceof Error ? error.message : String(error);
    }
  }

  async function setClipboardHotkey(hotkey: Hotkey): Promise<void> {
    // 系统保留键 / 与截图六键重复：不保存，红字说明，改对后清除。
    const issue = validateHotkeyChoice(hotkey, "clipboard", clipboardOtherSlots());
    if (issue) {
      hotkeyConflict = `未保存：${issue}（或先在截图设置里修改冲突的热键）。`;
      return;
    }
    hotkeyConflict = "";
    const saved = await patch({ clipboard: { hotkey } });
    if (saved === false) return;
    // 保存成功后回读真实注册状态（后端在 settings:changed 重注册并广播 clipboard:status）。
    await refreshHotkeyStatus();
  }

  /// 录制时查重 / 校验用的截图六键槽位。
  function clipboardOtherSlots(): HotkeySlot[] {
    return SNIP_HOTKEY_FIELDS.map((field) => {
      const raw = (settings.snip.hotkey[field] ?? "").trim();
      return {
        id: field,
        label: SNIP_HOTKEY_LABELS[field],
        group: "snip" as const,
        hotkey: parseChord(raw || DEFAULT_SNIP_HOTKEYS[field]),
      };
    });
  }

  /// 一键恢复默认修复（D4）：剪贴板呼出 + 截图 6 键全部恢复默认并重注册。
  async function restoreDefaultHotkeys(): Promise<void> {
    hotkeyConflict = "";
    const saved = await patch({
      clipboard: { hotkey: DEFAULT_CLIPBOARD_HOTKEY },
      snip: { hotkey: DEFAULT_SNIP_HOTKEYS },
    });
    if (saved === false) return;
    await refreshHotkeyStatus();
  }

  const accessTone = $derived(storage?.clipboardAccess === "ok" ? "ok" : "warn");
  const accessText = $derived(
    storage === null ? "状态未就绪" : (storage.clipboardAccess === "ok" ? "已授权" : "未授权") + " · " + storage.itemCount + " 条",
  );
  const effectiveHeight = $derived(
    Math.min(900, Math.max(420, settings.clipboard.panelHeight + HEIGHT_DELTAS[settings.clipboard.panelHeightLayout])),
  );

  // ---- M16.4 · G9 阶段 A：口令锁屏 ----
  let lockStatus = $state<ClipLockStatus | null>(null);
  let passFormOpen = $state(false);
  let clearing = $state(false);
  let currentPass = $state("");
  let newPass = $state("");
  let confirmPass = $state("");
  let passError = $state<string | null>(null);
  let passNotice = $state<string | null>(null);
  let passBusy = $state(false);

  async function loadLockStatus(): Promise<void> {
    try {
      lockStatus = await clipApi.clipboardLockStatus();
    } catch {
      lockStatus = null;
    }
  }

  onMount(() => {
    void loadLockStatus();
    void refreshHotkeyStatus();
  });

  function closePassForm(): void {
    passFormOpen = false;
    clearing = false;
    currentPass = "";
    newPass = "";
    confirmPass = "";
    passError = null;
  }

  async function savePasscode(): Promise<void> {
    if (passBusy) return;
    passError = null;
    passNotice = null;
    if (newPass.length < 4) {
      passError = "口令至少 4 个字符";
      return;
    }
    if (newPass !== confirmPass) {
      passError = "两次输入的新口令不一致";
      return;
    }
    passBusy = true;
    try {
      const result = await clipApi.clipboardLockSetPasscode(lockStatus?.has_passcode ? currentPass : "", newPass);
      if (result.ok) {
        if (!settings.clipboard.lockEnabled) patch({ clipboard: { lockEnabled: true } });
        closePassForm();
        await loadLockStatus();
        passNotice = result.message || "口令已设置，口令锁屏已启用";
      } else {
        passError = result.message || "设置口令失败";
      }
    } catch {
      passError = "设置口令失败";
    }
    passBusy = false;
  }

  async function clearPasscode(): Promise<void> {
    if (passBusy) return;
    passError = null;
    passNotice = null;
    passBusy = true;
    try {
      const result = await clipApi.clipboardLockClearPasscode(currentPass);
      if (result.ok) {
        if (settings.clipboard.lockEnabled) patch({ clipboard: { lockEnabled: false } });
        closePassForm();
        await loadLockStatus();
        passNotice = result.message || "口令已清除，口令锁屏已关闭";
      } else {
        passError = result.message || "口令错误";
      }
    } catch {
      passError = "清除口令失败";
    }
    passBusy = false;
  }
</script>

<PageHeader title="剪贴板" subtitle="面板唤起、采集范围、操作通知与权限">
  {#snippet pill()}<StatePill tone={accessTone} text={accessText} />{/snippet}
</PageHeader>

<div class="set-stack">
  <Card title="面板">
    <Row title="呼出面板快捷键" hint="全局热键：字母 / 数字 + 至少一个修饰键（不支持 F 键）" anchor="clipHotkey">
      <HotkeyRecorder value={settings.clipboard.hotkey} target="clipboard" others={clipboardOtherSlots()} onchange={(hotkey: Hotkey) => void setClipboardHotkey(hotkey)} />
      <button
        type="button"
        class="plain"
        data-testid="clip-hotkey-reset"
        disabled={sameHotkey(settings.clipboard.hotkey, DEFAULT_CLIPBOARD_HOTKEY)}
        onclick={() => void setClipboardHotkey(DEFAULT_CLIPBOARD_HOTKEY)}
      >恢复默认</button>
    </Row>
    {#if hotkeyConflict}
      <p class="pass-error" role="alert" data-testid="clip-hotkey-conflict">{hotkeyConflict}</p>
    {/if}
    {#if hotkeyLoad === "loading"}
      <p class="hotkey-status" role="status" data-testid="clip-hotkey-status" data-state="loading">快捷键注册状态读取中…</p>
    {:else if hotkeyLoad === "error"}
      <p class="hotkey-status bad" role="alert" data-testid="clip-hotkey-status" data-state="error">
        快捷键状态未知：{hotkeyError || "读取剪贴板状态失败"}
        <button type="button" class="plain" data-testid="clip-hotkey-retry" onclick={() => void refreshHotkeyStatus()}>重试</button>
      </p>
    {:else if hotkeyEcho}
      <p class={hotkeyEcho.tone === "ok" ? "hotkey-status" : "hotkey-status bad"} role={hotkeyEcho.tone === "ok" ? "status" : "alert"} data-testid="clip-hotkey-status" data-state={hotkeyEcho.code}>
        快捷键{hotkeyEcho.label}{#if hotkeyEcho.detail}：{hotkeyEcho.detail}{/if}
      </p>
    {/if}
    {#if hotkeyMatrix.length > 0}
      <div class="hotkey-matrix" role="alert" data-testid="clip-hotkey-matrix">
        <p class="hotkey-matrix-title">热键预检发现 {hotkeyMatrix.length} 项冲突：</p>
        <ul>
          {#each hotkeyMatrix as item (`${item.kind}-${item.id}`)}
            <li data-kind={item.kind} data-id={item.id}>
              <strong>{item.label}</strong>（{item.display}）：{item.reason}
            </li>
          {/each}
        </ul>
        <button type="button" class="plain" data-testid="clip-hotkey-restore-defaults" onclick={() => void restoreDefaultHotkeys()}>一键恢复默认</button>
      </div>
    {/if}
    <Row title="面板位置" hint="主面板与剪贴板弹窗：鼠标所在屏 / 主屏 / 前台窗口所在屏 / 上次拖动位置" anchor="clipPanelPosition">
      <Select
        label="面板位置"
        width={122}
        options={POSITIONS}
        value={settings.clipboard.panelPosition}
        onchange={(value) => patch({ clipboard: { panelPosition: value as PanelPosition } })}
      />
    </Row>
    <Row title="面板最后位置" hint={`拖动面板顶部页签栏后记录：${settings.panel.lastPosition}（面板中心相对所在屏 x,y）`} anchor="clipLastPosition">
      <button type="button" class="plain" onclick={() => patch({ panel: { lastPosition: "0.5,0.5" } })}>重置位置</button>
    </Row>
    <Row title="置顶项位置" hint="收藏（置顶）项在面板与弹窗列表中排在列表最前还是最后；搜索时仍按相关度" anchor="clipPinTo">
      <Segmented
        label="置顶项位置"
        options={PIN_TO_OPTIONS}
        value={settings.clipboard.pinTo}
        onchange={(value) => patch({ clipboard: { pinTo: value as "top" | "bottom" } })}
      />
    </Row>
    <Row title="面板高度档" hint={`紧凑 −100 / 标准 0 / 加高 +100；生效 ${effectiveHeight} pt`} anchor="clipPanelHeightLayout">
      <Select
        label="面板高度档"
        width={96}
        options={HEIGHTS}
        value={settings.clipboard.panelHeightLayout}
        onchange={(value) => patch({ clipboard: { panelHeightLayout: value as PanelHeightLayout } })}
      />
    </Row>
    <Row title="面板高度" hint="基准高度（pt）420–900；实际 = 基准 + 档位偏移" anchor="clipPanelHeight">
      <Stepper
        label="面板高度"
        value={settings.clipboard.panelHeight}
        min={420}
        max={900}
        step={20}
        suffix="pt"
        onchange={(value) => patch({ clipboard: { panelHeight: value } })}
      />
    </Row>
    <Row title="默认排序" hint="面板列表的默认排序；搜索时仍按相关度" anchor="clipSortMode">
      <Select
        label="默认排序"
        width={96}
        options={SORTS}
        value={settings.clipboard.sortMode}
        onchange={(value) => patch({ clipboard: { sortMode: value as ClipSortMode } })}
      />
    </Row>
    <Row title="⌘1–⌘9 快速粘贴" hint="数字键直接粘贴第 N 条">
      <Switch
        checked={settings.clipboard.quickPasteEnabled}
        label="快速粘贴"
        onchange={(value) => patch({ clipboard: { quickPasteEnabled: value } })}
      />
    </Row>
    <Row
      title="粘贴后保持打开"
      hint="开启后弹窗内 Enter / ⇧Enter 粘贴不收起，保持当前选中与搜索，可连续粘贴；粘贴栈逻辑不变"
    >
      <Switch
        checked={pasteKeepOpen(settings)}
        label="粘贴后保持打开"
        onchange={(value) => setPasteKeepOpen(value)}
      />
    </Row>
    <Row title="Quick Mode" hint="面板聚焦时按住热键修饰键、重复按主键逐项下移，松开修饰键粘贴当前项并关面板；Esc 取消">
      <Switch
        checked={settings.clipboard.quickModeEnabled}
        label="Quick Mode"
        onchange={(value) => patch({ clipboard: { quickModeEnabled: value } })}
      />
    </Row>
    <Row title="预览显示特殊符号" hint="换行 ↵ / 制表 ⇥ / 首尾空格 ␣；只影响卡片显示，不改存储与复制内容">
      <Switch
        checked={settings.clipboard.showSpecialSymbols}
        label="显示特殊符号"
        onchange={(value) => patch({ clipboard: { showSpecialSymbols: value } })}
      />
    </Row>
  </Card>

  <Card title="采集">
    <Row title="采集模式" anchor="captureMode">
      <Select
        label="采集模式"
        width={146}
        options={MODES}
        value={settings.clipboard.captureMode}
        onchange={(value) => patch({ clipboard: { captureMode: value as CaptureMode } })}
      />
    </Row>
    <Row title="暂停采集" hint="暂停期间不写入新条目，恢复后继续">
      <Switch
        checked={settings.clipboard.paused}
        label="暂停采集"
        onchange={(value) => patch({ clipboard: { paused: value } })}
      />
    </Row>
    <Row title="最大条数" anchor="maxItems">
      <Stepper
        label="最大条数"
        value={settings.clipboard.maxItems}
        min={50}
        max={10000}
        step={50}
        suffix="条"
        onchange={(value) => patch({ clipboard: { maxItems: value } })}
      />
    </Row>
    <Row title="保留天数" anchor="retentionDays">
      <Stepper
        label="保留天数"
        value={settings.clipboard.retentionDays}
        min={1}
        max={3650}
        suffix="天"
        onchange={(value) => patch({ clipboard: { retentionDays: value } })}
      />
    </Row>
    <Row title="存储上限">
      <Stepper
        label="存储上限"
        value={Math.round(settings.clipboard.maxBytes / 1024 / 1024)}
        min={0}
        max={4096}
        step={10}
        suffix="MB"
        onchange={(value) => patch({ clipboard: { maxBytes: value * 1024 * 1024 } })}
      />
    </Row>
    <Row title="图片文字识别" hint="本地 Vision 识别图片中的文字并入库，可直接搜索；关闭后新复制的图片不识别，已有文字仍可搜索">
      <Switch
        checked={settings.clipboard.imageOCREnabled}
        label="图片文字识别"
        onchange={(value) => patch({ clipboard: { imageOCREnabled: value } })}
      />
    </Row>
  </Card>

  <Card title="链接预览">
    <Row title="链接视觉预览" hint="文本 URL 在详情区显示站点 / 标题 / favicon / 可选分享图；仅抓公开 http/https，2s 超时、限 256KB、缓存 7 天；站内与 file 地址不抓" anchor="linkPreview">
      <Switch
        checked={settings.clipboard.linkPreviewEnabled}
        label="链接视觉预览"
        onchange={(value) => patch({ clipboard: { linkPreviewEnabled: value } })}
      />
    </Row>
  </Card>

  <Card title="口令锁屏" meta={lockStatus?.encrypted ? "静态加密已启用" : lockStatus?.has_passcode ? "已设置口令" : "未设置口令"}>
    <Row title="口令" hint="口令只以不可逆哈希保存在本机，并用于派生加密密钥；忘记口令将无法解密，可用启用前的明文备份恢复。" anchor="clipLock">
      {#if lockStatus?.has_passcode}
        <button type="button" class="plain" onclick={() => { passNotice = null; passError = null; clearing = false; passFormOpen = !passFormOpen; }}>修改口令…</button>
        <button type="button" class="danger" onclick={() => { passNotice = null; passError = null; passFormOpen = false; clearing = !clearing; }}>清除口令…</button>
      {:else}
        <button type="button" class="plain" onclick={() => { passNotice = null; passError = null; clearing = false; passFormOpen = !passFormOpen; }}>设置口令…</button>
      {/if}
    </Row>
    {#if passFormOpen}
      <div class="pass-form">
        {#if lockStatus?.has_passcode}
          <input type="password" bind:value={currentPass} placeholder="当前口令" aria-label="当前口令" autocomplete="off" />
        {/if}
        <input type="password" bind:value={newPass} placeholder="新口令（至少 4 个字符）" aria-label="新口令" autocomplete="off" />
        <input type="password" bind:value={confirmPass} placeholder="再次输入新口令" aria-label="确认新口令" autocomplete="off" />
        <div class="pass-actions">
          <button type="button" class="primary" disabled={passBusy} onclick={() => void savePasscode()}>{passBusy ? "保存中…" : "保存口令"}</button>
          <button type="button" class="plain" onclick={closePassForm}>取消</button>
        </div>
      </div>
    {/if}
    {#if clearing}
      <div class="pass-form">
        <input type="password" bind:value={currentPass} placeholder="当前口令" aria-label="当前口令" autocomplete="off" />
        <div class="pass-actions">
          <button type="button" class="danger" disabled={passBusy} onclick={() => void clearPasscode()}>确认清除</button>
          <button type="button" class="plain" onclick={closePassForm}>取消</button>
        </div>
      </div>
    {/if}
    {#if lockStatus?.encrypted}
      <p class="pass-note" role="status">静态加密已启用：剪贴板数据库与图片均以密文保存；锁定或退出后不保留密钥，锁定时暂停采集。</p>
      {#if lockStatus?.backup_path}
        <p class="pass-note">启用前的明文库备份：<code>{lockStatus.backup_path}</code>（确认数据无误后可自行删除）</p>
      {/if}
    {/if}
    {#if passError}<p class="pass-error" role="alert">{passError}</p>{/if}
    {#if passNotice}<p class="pass-notice" role="status">{passNotice}</p>{/if}
    <Row title="启用口令锁屏" hint={lockStatus?.encrypted ? "已加密：关闭口令锁屏会解除加密，请用下方「清除口令…」（校验当前口令后解密为明文）" : lockStatus?.has_passcode ? "打开后：重启即锁、空闲超时自动锁；锁定时只显示解锁输入并暂停采集，解锁后恢复" : "先设置口令才能启用"}>
      <Switch
        checked={settings.clipboard.lockEnabled || (lockStatus?.encrypted ?? false)}
        label="启用口令锁屏"
        disabled={!lockStatus?.has_passcode || (lockStatus?.encrypted ?? false)}
        onchange={(value) => patch({ clipboard: { lockEnabled: value } })}
      />
    </Row>
    <Row title="空闲自动锁定" hint="无操作超过该秒数自动锁屏（30–3600 秒，默认 300）" anchor="lockTimeout">
      <Stepper
        label="空闲自动锁定"
        value={settings.clipboard.lockTimeoutSecs}
        min={30}
        max={3600}
        step={30}
        suffix="秒"
        onchange={(value) => patch({ clipboard: { lockTimeoutSecs: value } })}
      />
    </Row>
  </Card>

  <Card title="忽略的应用" meta={`${settings.clipboard.ignoredBundleIDs.length} 个`}>
    <div class="row set-pad" id="row-ignoredApps">
      <ListEditor
        items={settings.clipboard.ignoredBundleIDs}
        placeholder="com.apple.Safari"
        empty="尚未忽略任何应用——填 Bundle ID 后回车添加"
        addLabel="添加"
        validate={(value) => value.includes(".")}
        invalidHint="Bundle ID 形如 com.apple.Safari"
        onchange={(items) => patch({ clipboard: { ignoredBundleIDs: items } })}
      />
    </div>
  </Card>

  <Card title="忽略的内容正则" meta={`${settings.clipboard.ignoredPatterns.length} 个`}>
    <div class="set-pad">
      <ListEditor
        items={settings.clipboard.ignoredPatterns}
        placeholder="例如 ^[0-9]{4}(-[0-9]{4}){3}$"
        empty="尚未忽略任何内容——输入正则回车添加（区分大小写，可用 (?i) 前缀）"
        addLabel="添加"
        validate={(value) => {
          try {
            new RegExp(value);
            return true;
          } catch {
            return false;
          }
        }}
        invalidHint="正则表达式无效，例如未闭合的 ( — 请修正后再添加"
        onchange={(items) => patch({ clipboard: { ignoredPatterns: items } })}
      />
    </div>
  </Card>

  <Card title="存储" meta={storage ? formatBytesShort(storage.usedBytes) : "—"}>
    <Row title="已用 / 上限" anchor="clipStorage">
      <span class="set-rowvalue">
        {storage
          ? formatBytesShort(storage.usedBytes) + " / " + formatBytesShort(storage.capacityBytes)
          : "—"}
      </span>
    </Row>
    <Row title="图片目录占用">
      <span class="set-rowvalue">{storage ? formatBytesShort(storage.imageDirBytes) : "—"}</span>
    </Row>
    <Row title="清空历史" hint="只清条目，不改设置">
      {#if confirming}
        <button type="button" class="danger" onclick={async () => { await onClear(); confirming = false; }}>确认清空</button>
        <button type="button" class="plain" onclick={() => (confirming = false)}>取消</button>
      {:else}
        <button type="button" class="plain" onclick={() => (confirming = true)}>清空…</button>
      {/if}
    </Row>
  </Card>

  <Card title="权限">
    <Row title="剪贴板访问">
      <span class="set-rowvalue">{storage?.clipboardAccess === "ok" ? "允许" : storage ? "未允许" : "—"}</span>
    </Row>
    <Row title="辅助功能" hint="快速粘贴需要它来注入按键">
      <span class="set-rowvalue">{storage ? (storage.accessibility ? "已授权" : "未授权") : "—"}</span>
    </Row>
  </Card>

  <p class="set-note">
    面板位置与高度在下次打开面板时生效；高度只作用于剪贴板页，其它页保持 620pt。
    生效高度 = 基准高度 + 档位偏移（紧凑 −100 / 标准 0 / 加高 +100），范围 420–900。
  </p>
</div>

<style>
  .pass-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px 12px 10px;
  }

  .pass-form input {
    height: 28px;
    box-sizing: border-box;
    padding: 0 9px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    box-shadow: var(--control-highlight);
    color: var(--ink);
    font: inherit;
    font-size: 12px;
  }

  .pass-form input:focus {
    outline: 0;
    border-color: var(--accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 16%, transparent);
  }

  .pass-actions {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
  }

  .primary {
    appearance: none;
    height: 26px;
    padding: 0 12px;
    border-radius: var(--r-control);
    border: 1px solid transparent;
    background: var(--accent);
    box-shadow: var(--shadow-control);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    color: var(--on-accent);
    cursor: pointer;
  }

  .primary:hover:not(:disabled) { background: var(--accent-hover); }
  .primary:disabled { opacity: 0.5; cursor: default; }

  .pass-error { margin: 0 12px 8px; font-size: 11.5px; line-height: 1.5; color: var(--danger); }
  .hotkey-status { display: flex; align-items: center; gap: 8px; margin: 0 12px 8px; font-size: 11.5px; line-height: 1.5; color: var(--ink-3); }
  .hotkey-status.bad { color: var(--danger); }

  .hotkey-matrix {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0 12px 10px;
    padding: 8px 10px;
    border: 1px solid color-mix(in srgb, var(--danger) 35%, transparent);
    border-radius: var(--r-control);
    background: var(--danger-tint);
    color: var(--ink-2);
    font-size: 11.5px;
    line-height: 1.5;
  }

  .hotkey-matrix-title { margin: 0; color: var(--danger); font-weight: 500; }

  .hotkey-matrix ul { margin: 0; padding-left: 16px; display: flex; flex-direction: column; gap: 2px; }

  .hotkey-matrix li strong { color: var(--ink); font-weight: 500; }

  .hotkey-matrix .plain { align-self: flex-start; }
  .row.set-pad { scroll-margin: 80px; }

  .pass-notice { margin: 0 12px 8px; font-size: 11.5px; color: var(--accent-ink); }

  .pass-note { margin: 0 12px 8px; font-size: 11.5px; line-height: 1.5; color: var(--ink-3); word-break: break-all; }

  .pass-note code { font-family: var(--font-mono); font-size: 11px; color: var(--ink-2); }

  .plain,
  .danger {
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

  .plain:hover { color: var(--ink); border-color: var(--hairline-strong); }
  .danger { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 35%, transparent); }
  .danger:hover { background: var(--danger-tint); }
</style>
