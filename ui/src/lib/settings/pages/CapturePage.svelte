<script lang="ts">
  /// 截图与贴图：六个快捷键（core 存 accelerator 字符串）、输出与目录、标注默认、贴图默认、工具条、事件行。
  import Card from "../Card.svelte";
  import ColorField from "../controls/ColorField.svelte";
  import EventRow from "../controls/EventRow.svelte";
  import HotkeyRecorder from "../controls/HotkeyRecorder.svelte";
  import PathField from "../controls/PathField.svelte";
  import Select from "../controls/Select.svelte";
  import Slider from "../controls/Slider.svelte";
  import Stepper from "../controls/Stepper.svelte";
  import Switch from "../controls/Switch.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import StatePill from "../StatePill.svelte";
  import { eventById, eventPatch, resolveEvent } from "../events";
  import { formatChord, parseChord } from "../hotkey";
  import { pickDirectory } from "../api";
  import type { DeepPartial, Hotkey, NotifyEventConfig, SaveFormat, Settings, ToolbarPosition } from "../types";

  let { settings, patch }: { settings: Settings; patch: (value: DeepPartial<Settings>) => void } = $props();

  const HOTKEYS = [
    { field: "region", label: "区域截图" },
    { field: "window", label: "窗口截图" },
    { field: "fullScreen", label: "全屏截图" },
    { field: "scroll", label: "滚动截图" },
    { field: "ocr", label: "识别文字" },
    { field: "pin", label: "截图并贴图" },
  ] as const;

  const FORMATS = [
    { id: "png", title: "PNG（无损）" },
    { id: "jpeg", title: "JPEG（体积小）" },
  ];

  const POSITIONS = [
    { id: "top", title: "顶部" },
    { id: "bottom", title: "底部" },
    { id: "left", title: "左侧" },
    { id: "right", title: "右侧" },
  ];

  const meta = eventById("snipCaptured")!;
  const quality = $derived(settings.snip.saveFormat.toUpperCase() + " · 质量 " + settings.snip.jpegQuality.toFixed(2));

  function setHotkey(field: (typeof HOTKEYS)[number]["field"], hotkey: Hotkey) {
    patch({ snip: { hotkey: { [field]: formatChord(hotkey) } } });
  }

  async function chooseDirectory() {
    const path = await pickDirectory();
    if (path) patch({ snip: { quickSaveDirectoryPath: path } });
  }
</script>

<PageHeader title="截图与贴图" subtitle="截图、标注、贴图与截图完成通知的默认参数">
  {#snippet pill()}<StatePill tone="ok" text={quality} />{/snippet}
</PageHeader>

<div class="set-stack">
  <Card title="快捷键" meta="6 个">
    {#each HOTKEYS as item, index (item.field)}
      <Row title={item.label} anchor={index === 0 ? "snipHotkeys" : ""}>
        <HotkeyRecorder
          value={parseChord(settings.snip.hotkey[item.field])}
          onchange={(hotkey: Hotkey) => setHotkey(item.field, hotkey)}
        />
      </Row>
    {/each}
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
    <Row title="复制后自动保存" hint="截图进剪贴板的同时落盘一份">
      <Switch
        checked={settings.snip.autoSaveAfterCopy}
        label="复制后自动保存"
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
    <Row title="字体">
      <span class="set-rowvalue">{settings.snip.annotation.fontFamily || "—"}</span>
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
    <Row title="图片文件优先显示图像" hint="剪贴板里的图片文件直接按图片贴出">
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

  <Card title="通知">
    <EventRow
      meta={meta}
      config={resolveEvent(settings.notify, "snipCaptured")}
      onchange={(next: NotifyEventConfig) => patch(eventPatch("snipCaptured", next))}
    />
  </Card>

  <p class="set-note">
    六个快捷键在 core 里存 accelerator 字符串（如 ctrl+shift+s），录制控件做双向转换。
    截图完成事件的系统通知开关随 M6 收尾一起打开。
  </p>
</div>
