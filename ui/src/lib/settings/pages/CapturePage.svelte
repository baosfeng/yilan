<script lang="ts">
  /// 截图与贴图：六个快捷键（core 存 accelerator 字符串）、输出与目录、标注默认、贴图默认、工具条、事件行。
  /// 热键注册状态由后端回传（ok / invalid / duplicate / occupied / unsupported）：被占用或非法**不静默**。
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Card from "../Card.svelte";
  import ColorField from "../controls/ColorField.svelte";
  import EventRow from "../controls/EventRow.svelte";
  import HotkeyRecorder from "../controls/HotkeyRecorder.svelte";
  import OrderedMetrics from "../controls/OrderedMetrics.svelte";
  import PathField from "../controls/PathField.svelte";
  import Segmented from "../controls/Segmented.svelte";
  import Select from "../controls/Select.svelte";
  import Slider from "../controls/Slider.svelte";
  import Stepper from "../controls/Stepper.svelte";
  import Switch from "../controls/Switch.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import StatePill from "../StatePill.svelte";
  import { eventById, eventPatch, resolveEvent } from "../events";
  import { formatChord, hotkeyConflictMatrix, parseChord, sameHotkey, snipHotkeySummary, validateHotkeyChoice, type HotkeySlot, type SnipHotkeyLoad } from "../hotkey";
  import { defaultSettings } from "../defaults";
  import { pickDirectory, snipHotkeysStatus, snipHotkeysSync } from "../api";
  import { isMockMode } from "../../mock";
  import { TOOLS } from "../../snip/tools";
  import { resolveToolbarTools, toolbarFromOrdered } from "../../snip/prefs";
  import type { AfterCaptureAction, DeepPartial, Hotkey, NotifyEventConfig, OutputPreset, SaveFormat, ScrollMode, Settings, SnipHotkeyStatus, ToolbarPosition } from "../types";

  const OUTPUT_PRESETS: { id: OutputPreset; title: string }[] = [
    { id: "none", title: "无（保持原图）" },
    { id: "padding", title: "背景留白" },
    { id: "rounded", title: "圆角留白" },
    { id: "shadow", title: "阴影留白" },
    { id: "card", title: "圆角阴影卡片" },
  ];
  const SCROLL_MODES: { id: ScrollMode; title: string }[] = [
    { id: "auto", title: "自动滚动" },
    { id: "manual", title: "手动滚动" },
    { id: "up", title: "向上滚动" },
  ];

  let { settings, patch }: { settings: Settings; patch: (value: DeepPartial<Settings>) => Promise<boolean> | void } = $props();

  /// 默认截图热键（「恢复默认」用；与 core SnipHotkeys::default 同口径）。
  const DEFAULT_SNIP_HOTKEYS = defaultSettings().snip.hotkey;
  const DEFAULT_CLIPBOARD_HOTKEY = defaultSettings().clipboard.hotkey;
  /// 跨组冲突提示（INT-03）：与剪贴板呼出撞键时不保存、红字说明，改对后清除。
  let hotkeyConflict = $state("");
  /// 全量冲突矩阵（M24 · D4）：保留键 / 组内重复 / 跨组重复，实时由当前设置推导。
  const hotkeyMatrix = $derived(hotkeyConflictMatrix(settings.clipboard.hotkey, settings.snip.hotkey));

  const HOTKEYS = [
    { field: "region", label: "区域截图" },
    { field: "window", label: "窗口截图" },
    { field: "fullScreen", label: "全屏截图" },
    { field: "scroll", label: "滚动截图" },
    { field: "ocr", label: "识别文字" },
    { field: "pin", label: "截图并贴图" },
  ] as const;
  const HOTKEY_FIELDS: readonly string[] = HOTKEYS.map((item) => item.field);

  const FORMATS = [
    { id: "png", title: "PNG（无损）" },
    { id: "jpeg", title: "JPEG（体积小）" },
  ];

  const AFTER_CAPTURE_ACTIONS: { id: AfterCaptureAction; label: string }[] = [
    { id: "saveAndCopy", label: "保存并复制" },
    { id: "copyOnly", label: "仅复制" },
    { id: "saveOnly", label: "仅保存" },
  ];

  const POSITIONS = [
    { id: "top", title: "顶部" },
    { id: "bottom", title: "底部" },
    { id: "left", title: "左侧" },
    { id: "right", title: "右侧" },
  ];

  const meta = eventById("snipCaptured")!;
  const quality = $derived(settings.snip.saveFormat.toUpperCase() + " · 质量 " + settings.snip.jpegQuality.toFixed(2));
  /// 工具条可见动作（actions / order / hidden 合并后的有序列表），编辑器用现有 OrderedMetrics。
  const toolOptions = TOOLS.map((tool) => ({ id: tool.kind, label: tool.label }));
  const toolbarOrder = $derived(resolveToolbarTools(settings.snip.toolbar, TOOLS).map((tool) => tool.kind));

  function applyToolbarOrder(next: string[]) {
    patch({ snip: { toolbar: toolbarFromOrdered(next) } });
  }

  /// 注册状态三态（loading / ok / error）：未加载、读取失败、重注册失败或回包不全都是「— / 状态未知」，
  /// 只有六个动作都拿到 ok 才显示「6 个 · 已注册」。汇总逻辑在 hotkey.ts（有单测）。
  let statuses = $state<Record<string, SnipHotkeyStatus>>({});
  let hotkeyLoad = $state<SnipHotkeyLoad>("loading");
  let hotkeySeq = 0;
  const hotkeySummary = $derived(snipHotkeySummary(hotkeyLoad, statuses, HOTKEY_FIELDS));
  /// 未生效的键（被占用 / 非法 / 重复 / 不支持）：一行汇总 + 每行 hint。
  const brokenHotkeys = $derived(
    hotkeySummary.broken.map((status) => ({
      item: HOTKEYS.find((entry) => entry.field === status.action) ?? { field: status.action, label: status.label },
      status,
    })),
  );
  const hotkeyMeta = $derived(hotkeySummary.meta);

  function hintOf(field: (typeof HOTKEYS)[number]["field"]): string {
    const status = statuses[field];
    if (status && status.state !== "ok") {
      // detail 由后端区分「被其他应用占用」与「与应用内热键冲突」（D4），这里不再套统一前缀。
      const fallback = status.state === "occupied" ? "被其他应用占用，未注册"
        : status.state === "duplicate" ? "与应用内热键冲突，未注册"
        : status.state === "invalid" ? "键位无效，未注册"
        : status.state === "unsupported" ? "该按键不受支持，未注册"
        : "未注册";
      return status.detail ?? fallback;
    }
    if (!status) return "";
    // 已注册后的实现状态只听后端：note 写清当前行为，implemented=false 才提示占位。
    if (status.note) return status.note;
    if (!status.implemented) return "快捷键已注册；该动作尚未实现，按下时给提示";
    return "";
  }

  function applyStatuses(list: SnipHotkeyStatus[]) {
    const next = Object.fromEntries(list.map((item) => [item.action, item])) as Record<string, SnipHotkeyStatus>;
    const complete = HOTKEY_FIELDS.length > 0 && HOTKEY_FIELDS.every((field) => !!next[field]?.state);
    statuses = complete ? next : {};
    hotkeyLoad = complete ? "ready" : "error";
  }

  /// 初始读取（只读运行态）：失败或回包不全 → 状态未知 + 重试。
  async function refreshHotkeys() {
    const mine = ++hotkeySeq;
    hotkeyLoad = "loading";
    try {
      const list = await snipHotkeysStatus();
      if (mine === hotkeySeq) applyStatuses(list);
    } catch (error) {
      if (mine === hotkeySeq) {
        statuses = {};
        hotkeyLoad = "error";
      }
      console.warn("[settings] 读取截图热键状态失败", error);
    }
  }

  /// 重试 / 改键后让后端按当前配置重注册并回读最新状态（幂等；不再用 320ms 定时器猜）。
  async function resyncHotkeys() {
    const mine = ++hotkeySeq;
    hotkeyLoad = "loading";
    try {
      const list = await snipHotkeysSync();
      if (mine === hotkeySeq) applyStatuses(list);
    } catch (error) {
      if (mine === hotkeySeq) {
        statuses = {};
        hotkeyLoad = "error";
      }
      console.warn("[settings] 重注册截图热键失败", error);
    }
  }

  async function setHotkey(field: (typeof HOTKEYS)[number]["field"], hotkey: Hotkey) {
    // 系统保留键 / 与应用内其它热键重复（含剪贴板呼出）：不 patch，保留旧键并显示卡片内提示。
    const issue = validateHotkeyChoice(hotkey, "snip", hotkeySlotsExcept(field));
    if (issue) {
      hotkeyConflict = `未保存：${issue}（或先在对应设置里修改冲突的热键）。`;
      return;
    }
    hotkeyConflict = "";
    const saved = await patch({ snip: { hotkey: { [field]: formatChord(hotkey) } } });
    if (saved === false) return;
    // 保存落盘后再重注册 + 回读真实状态（patch 成功前不猜状态）。
    await resyncHotkeys();
  }

  /// 录制时查重 / 校验用的其它已配置热键槽位：剪贴板呼出 + 除当前字段外的截图 5 键。
  function hotkeySlotsExcept(field: (typeof HOTKEYS)[number]["field"]): HotkeySlot[] {
    const slots: HotkeySlot[] = [
      { id: "clipboard", label: "剪贴板呼出", group: "clipboard", hotkey: settings.clipboard.hotkey },
    ];
    for (const entry of HOTKEYS) {
      if (entry.field === field) continue;
      const raw = (settings.snip.hotkey[entry.field] ?? "").trim();
      slots.push({
        id: entry.field,
        label: entry.label,
        group: "snip",
        hotkey: parseChord(raw || DEFAULT_SNIP_HOTKEYS[entry.field]),
      });
    }
    return slots;
  }

  /// 一键恢复默认修复（D4）：剪贴板呼出 + 截图 6 键全部恢复默认并重注册。
  async function restoreDefaultHotkeys() {
    hotkeyConflict = "";
    const saved = await patch({
      clipboard: { hotkey: DEFAULT_CLIPBOARD_HOTKEY },
      snip: { hotkey: DEFAULT_SNIP_HOTKEYS },
    });
    if (saved === false) return;
    await resyncHotkeys();
  }

  onMount(() => {
    void refreshHotkeys();
    let unlisten: (() => void) | undefined;
    if (!isMockMode) {
      try {
        listen<SnipHotkeyStatus[]>("yilan://snip-hotkeys", (event) => {
          hotkeySeq += 1;
          applyStatuses(event.payload ?? []);
        })
          .then((off) => (unlisten = off))
          .catch(() => {});
      } catch {
        // 非 Tauri 预览没有事件总线：只靠 snip_hotkeys_status / snip_hotkeys_sync 两条命令。
      }
    }
    return () => unlisten?.();
  });

  let pickError = $state("");
  let pickErrorTimer: ReturnType<typeof setTimeout> | undefined;

  function showPickError(message: string) {
    pickError = message;
    if (pickErrorTimer) clearTimeout(pickErrorTimer);
    pickErrorTimer = setTimeout(() => (pickError = ""), 5000);
  }

  async function chooseDirectory() {
    try {
      const path = await pickDirectory();
      if (path) {
        pickError = "";
        patch({ snip: { quickSaveDirectoryPath: path } });
      }
    } catch (error) {
      // 真实目录对话框失败（主线程调度 / 超时 / 权限）：显式提示，不静默当作取消。
      showPickError(`选择目录失败：${error instanceof Error ? error.message : String(error)}`);
    }
  }
</script>

<PageHeader title="截图与贴图" subtitle="截图、标注、贴图与截图完成通知的默认参数">
  {#snippet pill()}<StatePill tone="ok" text={quality} />{/snippet}
</PageHeader>

<div class="set-stack">
  <Card title="快捷键" meta={hotkeyMeta} tone={brokenHotkeys.length > 0 || hotkeyMatrix.length > 0 ? "danger" : ""}>
    {#each HOTKEYS as item, index (item.field)}
      <Row title={item.label} hint={hintOf(item.field)} anchor={index === 0 ? "snipHotkeys" : ""}>
        <HotkeyRecorder
          value={parseChord(settings.snip.hotkey[item.field])}
          target="snip"
          others={hotkeySlotsExcept(item.field)}
          onchange={(hotkey: Hotkey) => void setHotkey(item.field, hotkey)}
        />
        <button
          type="button"
          class="plain"
          data-testid={`snip-hotkey-reset-${item.field}`}
          disabled={sameHotkey(parseChord(settings.snip.hotkey[item.field]), parseChord(DEFAULT_SNIP_HOTKEYS[item.field]))}
          onclick={() => void setHotkey(item.field, parseChord(DEFAULT_SNIP_HOTKEYS[item.field]))}
        >恢复默认</button>
      </Row>
    {/each}
    {#if hotkeyConflict}
      <p class="hotkey-warn" role="alert" data-testid="snip-hotkey-conflict">{hotkeyConflict}</p>
    {/if}
    {#if hotkeyMatrix.length > 0}
      <div class="hotkey-matrix" role="alert" data-testid="snip-hotkey-matrix">
        <p class="hotkey-matrix-title">热键预检发现 {hotkeyMatrix.length} 项冲突：</p>
        <ul>
          {#each hotkeyMatrix as item (`${item.kind}-${item.id}`)}
            <li data-kind={item.kind} data-id={item.id}>
              <strong>{item.label}</strong>（{item.display}）：{item.reason}
            </li>
          {/each}
        </ul>
        <button type="button" class="plain" data-testid="snip-hotkey-restore-defaults" onclick={() => void restoreDefaultHotkeys()}>一键恢复默认</button>
      </div>
    {/if}
    {#if hotkeySummary.state === "error"}
      <p class="set-note hotkey-warn hotkey-unknown" role="status" data-testid="snip-hotkey-unknown">
        截图热键状态未知（未读取到注册结果）。
        <button type="button" class="plain" data-testid="snip-hotkey-retry" onclick={() => void resyncHotkeys()}>重试</button>
      </p>
    {:else if hotkeySummary.state === "loading"}
      <p class="set-note" role="status" data-testid="snip-hotkey-loading">快捷键状态读取中…</p>
    {/if}
    {#if brokenHotkeys.length > 0}
      <p class="set-note hotkey-warn">
        {brokenHotkeys
          .map((entry) => `${entry.item.label}：${entry.status?.detail ?? "未注册"}`)
          .join(" · ")}
      </p>
    {/if}
  </Card>

  <Card title="输出">
    <Row title="输出格式" anchor="saveFormat">
      <Select
        label="输出格式"
        width={128}
        options={FORMATS}
        value={settings.snip.saveFormat}
        onchange={(value) => patch({ snip: { saveFormat: value as SaveFormat } })}
      />
    </Row>
    <Row title="JPEG 质量" hint={settings.snip.saveFormat === "jpeg" ? "0.3–1.0" : "仅 JPEG 生效"} anchor="jpegQuality">
      <Slider
        label="JPEG 质量"
        min={0.3}
        max={1}
        step={0.01}
        value={settings.snip.jpegQuality}
        format={(value) => value.toFixed(2)}
        disabled={settings.snip.saveFormat !== "jpeg"}
        onchange={(value) => patch({ snip: { jpegQuality: value } })}
      />
    </Row>
    <Row title="仅复制时同时保存" hint="关闭（默认）：按「仅复制」（⌘⇧C）只写剪贴板，不落盘、不写历史；开启：仅复制时也保存文件并写入历史。Enter /「完成」的动作由下方「默认确认动作」决定。">
      <Switch
        checked={settings.snip.autoSaveAfterCopy}
        label="仅复制时同时保存"
        onchange={(value) => patch({ snip: { autoSaveAfterCopy: value } })}
      />
    </Row>
    <Row title="快速保存目录" anchor="quickSaveDir">
      <PathField
        value={settings.snip.quickSaveDirectoryPath}
        placeholder="~/Pictures/Yilan"
        onpick={chooseDirectory}
        onchange={(value) => patch({ snip: { quickSaveDirectoryPath: value ?? "" } })}
      />
    </Row>
    {#if pickError}
      <div class="pick-error" role="alert">{pickError}</div>
    {/if}
  </Card>

  <Card title="提交后">
    <Row title="默认确认动作" hint="Enter /「完成」/ ⌘F 的默认行为：保存并复制 / 仅保存 / 仅复制；⌘⇧C 始终仅复制。" anchor="afterCaptureAction">
      <Segmented
        label="默认确认动作"
        options={AFTER_CAPTURE_ACTIONS}
        value={settings.snip.afterCapture.action}
        onchange={(id) => patch({ snip: { afterCapture: { action: id as AfterCaptureAction } } })}
      />
    </Row>
    <Row title="提交后停留显示快速动作条" hint="开启：保存成功后覆盖层不自动关闭，显示「打开文件 / 在 Finder 显示 / 复制路径 / 用配置 App 打开」；Esc 或「关闭」退出。默认关闭＝提交后自动关窗。" anchor="showQuickActions">
      <Switch
        checked={settings.snip.afterCapture.showQuickActions}
        label="提交后停留显示快速动作条"
        onchange={(value) => patch({ snip: { afterCapture: { showQuickActions: value } } })}
      />
    </Row>
    <Row title="用配置 App 打开" hint="App 名称或 bundle id（如 Preview / com.apple.Preview）；留空不显示该按钮。" anchor="openWith">
      <input
        class="text-input"
        aria-label="用配置 App 打开"
        placeholder="com.apple.Preview"
        value={settings.snip.afterCapture.openWith}
        onchange={(event) => patch({ snip: { afterCapture: { openWith: (event.currentTarget as HTMLInputElement).value } } })}
      />
    </Row>
  </Card>

  <Card title="输出增强与历史">
    <Row title="输出增强预设" hint="保存 / 导出时合成到成品；默认「无」保持原图" anchor="outputPreset">
      <Select
        label="输出增强预设"
        width={150}
        options={OUTPUT_PRESETS}
        value={settings.snip.outputPreset}
        onchange={(value) => patch({ snip: { outputPreset: value as OutputPreset } })}
      />
    </Row>
    <Row title="输出背景色" hint="留白 / 圆角 / 阴影预设的底色" anchor="outputBackground">
      <ColorField
        label="输出背景色"
        value={settings.snip.outputBackground}
        onchange={(value) => patch({ snip: { outputBackground: value } })}
      />
    </Row>
    <Row title="命名模板" hint={"{date} {time} {datetime} {timestamp} {seq}；非法字符自动清洗"} anchor="namingTemplate">
      <input
        class="text-input"
        aria-label="命名模板"
        value={settings.snip.namingTemplate}
        onchange={(event) => patch({ snip: { namingTemplate: (event.currentTarget as HTMLInputElement).value } })}
      />
    </Row>
    <Row title="最近截图历史" hint="最多 20 条；可在面板「截图」页重新打开" anchor="historyLimit">
      <Stepper
        label="最近截图历史条数"
        value={settings.snip.historyLimit}
        min={1}
        max={20}
        suffix="条"
        onchange={(value) => patch({ snip: { historyLimit: Math.round(value) } })}
      />
    </Row>
  </Card>

  <Card title="标注默认">
    <Row title="默认颜色" anchor="annotation">
      <ColorField
        label="标注默认颜色"
        value={settings.snip.annotation.color}
        onchange={(value) => patch({ snip: { annotation: { color: value } } })}
      />
    </Row>
    <Row title="线宽">
      <Stepper
        label="线宽"
        value={settings.snip.annotation.lineWidth}
        min={1}
        max={12}
        suffix="px"
        onchange={(value) => patch({ snip: { annotation: { lineWidth: value } } })}
      />
    </Row>
    <Row title="字号">
      <Stepper
        label="字号"
        value={settings.snip.annotation.fontSize}
        min={8}
        max={48}
        suffix="pt"
        onchange={(value) => patch({ snip: { annotation: { fontSize: value } } })}
      />
    </Row>
    <Row title="虚线">
      <Switch
        checked={settings.snip.annotation.dashed}
        label="虚线"
        onchange={(value) => patch({ snip: { annotation: { dashed: value } } })}
      />
    </Row>
    <Row title="加粗">
      <Switch
        checked={settings.snip.annotation.bold}
        label="加粗"
        onchange={(value) => patch({ snip: { annotation: { bold: value } } })}
      />
    </Row>
    <Row title="字体" hint="system = 系统默认栈；其它族名按 CSS font-family 传给画布">
      <input
        class="text-input"
        aria-label="标注默认字体"
        value={settings.snip.annotation.fontFamily}
        onchange={(event) => patch({ snip: { annotation: { fontFamily: (event.currentTarget as HTMLInputElement).value } } })}
      />
    </Row>
    <Row title="马赛克块大小">
      <Stepper
        label="马赛克块大小"
        value={settings.snip.annotation.mosaicBlock}
        min={2}
        max={64}
        suffix="px"
        onchange={(value) => patch({ snip: { annotation: { mosaicBlock: Math.round(value) } } })}
      />
    </Row>
    <Row title="模糊半径">
      <Stepper
        label="模糊半径"
        value={settings.snip.annotation.blurRadius}
        min={0}
        max={64}
        suffix="px"
        onchange={(value) => patch({ snip: { annotation: { blurRadius: value } } })}
      />
    </Row>
  </Card>

  <Card title="贴图">
    <Row title="默认透明度" anchor="pinAlpha">
      <Slider
        label="默认透明度"
        min={0}
        max={1}
        step={0.05}
        value={settings.snip.pinDefaultAlpha}
        format={(value) => Math.round(value * 100) + "%"}
        onchange={(value) => patch({ snip: { pinDefaultAlpha: value } })}
      />
    </Row>
    <Row title="可恢复贴图数" anchor="pinRecoverable">
      <Stepper
        label="可恢复贴图数"
        value={settings.snip.pinRecoverableCount}
        min={1}
        max={10}
        suffix="张"
        onchange={(value) => patch({ snip: { pinRecoverableCount: value } })}
      />
    </Row>
    <Row title="图片文件优先显示图像" hint="开启：剪贴板里的图片文件贴到屏幕时显示原图；关闭：显示文件图标（非图片文件始终显示文件图标）">
      <Switch
        checked={settings.snip.pinDisplayImageFiles}
        label="图片文件优先显示图像"
        onchange={(value) => patch({ snip: { pinDisplayImageFiles: value } })}
      />
    </Row>
    <Row title="识别后贴图" hint="OCR 结果直接贴成文本贴图">
      <Switch
        checked={settings.snip.ocrPinResult}
        label="识别后贴图"
        onchange={(value) => patch({ snip: { ocrPinResult: value } })}
      />
    </Row>
    <Row title="滚轮调数值" hint="标注选中后滚轮改线宽 / 字号">
      <Switch
        checked={settings.snip.scrollAdjustEnabled}
        label="滚轮调数值"
        onchange={(value) => patch({ snip: { scrollAdjustEnabled: value } })}
      />
    </Row>
    <Row title="长截图模式" hint="自动：逐段发滚轮并拼接；手动：自己滚动页面，Enter 完成 / Esc 停止；向上：自动向上滚到顶。">
      <Select
        label="长截图模式"
        width={96}
        options={SCROLL_MODES}
        value={settings.snip.scrollMode}
        onchange={(value) => patch({ snip: { scrollMode: value as ScrollMode } })}
      />
    </Row>
    <Row title="长截图最大高度" hint="像素，32768–400000；超界自动夹紧。分段拼接总字节上限 512 MiB。">
      <Stepper
        label="长截图最大高度"
        value={settings.snip.scrollMaxHeight}
        min={32768}
        max={400000}
        step={4096}
        suffix="px"
        width={62}
        onchange={(value) => patch({ snip: { scrollMaxHeight: value } })}
      />
    </Row>
  </Card>

  <Card title="工具条">
    <Row title="显示提示">
      <Switch
        checked={settings.snip.toolbar.showHints}
        label="工具条提示"
        onchange={(value) => patch({ snip: { toolbar: { showHints: value } } })}
      />
    </Row>
    <Row title="常驻显示">
      <Switch
        checked={settings.snip.toolbar.pinned}
        label="工具条常驻"
        onchange={(value) => patch({ snip: { toolbar: { pinned: value } } })}
      />
    </Row>
    <Row title="位置">
      <Select
        label="工具条位置"
        width={86}
        options={POSITIONS}
        value={settings.snip.toolbar.position}
        onchange={(value) => patch({ snip: { toolbar: { position: value as ToolbarPosition } } })}
      />
    </Row>
  </Card>

  <Card title="工具条动作与顺序" meta={`${toolbarOrder.length} / ${TOOLS.length}`}>
    <OrderedMetrics options={toolOptions} value={toolbarOrder} onchange={applyToolbarOrder} />
    <p class="set-note card-note">
      勾选启用的工具，用 ↑↓ 调整顺序；未勾选的工具会从工具条隐藏。
    </p>
  </Card>

  <Card title="通知">
    <EventRow
      meta={meta}
      config={resolveEvent(settings.notify, "snipCaptured")}
      onchange={(next: NotifyEventConfig) => patch(eventPatch("snipCaptured", next))}
    />
  </Card>

  <p class="set-note">
    快捷键改完立即生效，旧键随即失效，无需重启。被占用或非法的键会在上方标红且不注册。
  </p>
</div>

<style>
  .hotkey-warn {
    margin: 0;
    padding: 6px 12px 10px;
    color: var(--danger);
    line-height: 1.55;
  }

  .hotkey-unknown { display: flex; align-items: center; gap: 8px; justify-content: space-between; }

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
  .plain:disabled { opacity: 0.5; cursor: default; }

  .card-note { margin: 0; padding: 4px 12px 10px; }

  .text-input {
    width: 220px;
    height: 28px;
    padding: 0 9px;
    font: inherit;
    font-size: 12px;
    color: var(--ink);
    background: var(--control);
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    box-shadow: var(--control-highlight);
    outline: none;
  }

  .text-input::placeholder { color: var(--ink-3); }
  .text-input:focus-visible { border-color: var(--accent); outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }

  .pick-error {
    position: fixed;
    left: 50%;
    bottom: 14px;
    transform: translateX(-50%);
    max-width: 420px;
    padding: 8px 14px;
    border-radius: 9px;
    background: var(--raised);
    border: 1px solid var(--hairline);
    color: var(--ink);
    font-size: 12px;
    line-height: 1.5;
    box-shadow: var(--shadow-pop);
    z-index: 30;
  }
</style>
