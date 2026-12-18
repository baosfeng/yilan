<script lang="ts">
  /// 剪贴板：呼出热键、面板位置与高度、采集范围、忽略应用、存储与权限。字段全部对 core ClipboardSettings。
  import Card from "../Card.svelte";
  import HotkeyRecorder from "../controls/HotkeyRecorder.svelte";
  import ListEditor from "../controls/ListEditor.svelte";
  import Select from "../controls/Select.svelte";
  import Stepper from "../controls/Stepper.svelte";
  import Switch from "../controls/Switch.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import StatePill from "../StatePill.svelte";
  import { formatBytesShort } from "../../format";
  import type { ClipSortMode } from "../../clipboard/types";
  import type { CaptureMode, ClipStorage, DeepPartial, Hotkey, PanelHeightLayout, PanelPosition, Settings } from "../types";

  let {
    settings,
    patch,
    storage,
    onClear,
  }: {
    settings: Settings;
    patch: (value: DeepPartial<Settings>) => void;
    storage: ClipStorage | null;
    onClear: () => Promise<void>;
  } = $props();

  const POSITIONS = [
    { id: "cursorScreen", title: "鼠标所在屏" },
    { id: "mainScreen", title: "主屏" },
    { id: "activeWindow", title: "活动窗口" },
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

  const accessTone = $derived(storage?.clipboardAccess === "ok" ? "ok" : "warn");
  const accessText = $derived(
    storage === null ? "状态未就绪" : (storage.clipboardAccess === "ok" ? "已授权" : "未授权") + " · " + storage.itemCount + " 条",
  );
  const effectiveHeight = $derived(
    Math.min(900, Math.max(420, settings.clipboard.panelHeight + HEIGHT_DELTAS[settings.clipboard.panelHeightLayout])),
  );
</script>

<PageHeader title="剪贴板" subtitle="面板唤起、采集范围、操作通知与权限">
  {#snippet pill()}<StatePill tone={accessTone} text={accessText} />{/snippet}
</PageHeader>

<div class="set-stack">
  <Card title="面板">
    <Row title="呼出面板快捷键" hint="全局热键，至少配一个修饰键" anchor="clipHotkey">
      <HotkeyRecorder value={settings.clipboard.hotkey} onchange={(hotkey: Hotkey) => patch({ clipboard: { hotkey } })} />
    </Row>
    <Row title="面板位置" hint="鼠标所在屏 / 主屏 / 前台窗口所在屏" anchor="clipPanelPosition">
      <Select
        label="面板位置"
        width={122}
        options={POSITIONS}
        value={settings.clipboard.panelPosition}
        onchange={(value) => patch({ clipboard: { panelPosition: value as PanelPosition } })}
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

  <Card title="忽略的应用" meta={`${settings.clipboard.ignoredBundleIDs.length} 个`}>
    <div class="set-pad">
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
    <Row title="已用 / 上限">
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
    暂停到期时间（pausedUntil）是运行态，不进设置文件；剪贴板动作事件行在「通知与音效」页统一维护。
    面板位置与高度在下次打开面板时生效；高度只作用于剪贴板页，其它页保持 620pt。
    生效高度 = 基准 panelHeight + 档位偏移（紧凑 −100 / 标准 0 / 加高 +100），夹紧到 420–900；默认 620 → 620 / 520 / 720。
  </p>
</div>

<style>
  .plain,
  .danger {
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
  .danger { color: var(--red); border-color: color-mix(in srgb, var(--red) 35%, transparent); }
  .danger:hover { background: color-mix(in srgb, var(--red) 9%, transparent); }
</style>
