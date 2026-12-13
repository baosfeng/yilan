<script lang="ts">
  /// 快捷键录制：点一下进入录制，按键即生效，Esc 取消，失焦回退。
  /// 只产出 Hotkey，格式化与校验在 hotkey.ts（有单测）。
  import type { Hotkey } from "../types";
  import { formatHotkey, hotkeyFromEvent } from "../hotkey";

  let {
    value,
    onchange,
    disabled = false,
  }: { value: Hotkey; onchange: (value: Hotkey) => void; disabled?: boolean } = $props();

  let recording = $state(false);
  let message = $state("");

  function start() {
    if (disabled) return;
    recording = true;
    message = "按下新快捷键 · Esc 取消";
  }

  function stop(reset = true) {
    recording = false;
    if (reset) message = "";
  }

  function onKeydown(event: KeyboardEvent) {
    if (!recording) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") return stop();
    if (["Meta", "Control", "Alt", "Shift"].includes(event.key)) {
      message = "继续按主键（至少配一个修饰键）";
      return;
    }
    const next = hotkeyFromEvent(event);
    if (!next) {
      message = "需要修饰键：⌘ ⌥ ⌃ ⇧ 之一";
      return;
    }
    stop();
    onchange(next);
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="recorder">
  <button
    type="button"
    class="key"
    class:recording
    {disabled}
    onclick={start}
    onblur={() => stop()}
    aria-label="录制快捷键，当前 {formatHotkey(value)}"
  >
    {#if recording}<span class="wait">录制中…</span>{:else}<span class="keys">{formatHotkey(value)}</span>{/if}
  </button>
  {#if message}<span class="msg">{message}</span>{/if}
</div>

<style>
  .recorder { display: inline-flex; align-items: center; gap: 8px; }

  .key {
    appearance: none;
    height: 22px;
    min-width: 64px;
    padding: 0 8px;
    border: 1px solid var(--set-card-border);
    border-radius: 6px;
    background: var(--set-card);
    color: var(--ink);
    font: inherit;
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }

  .key:hover:not(:disabled) { border-color: color-mix(in srgb, var(--blue) 45%, transparent); }
  .key.recording { border-color: var(--blue); box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 16%, transparent); }
  .wait { color: var(--blue); font-size: 11px; }
  .msg { font-size: 10.5px; color: var(--ink-3); max-width: 200px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .key:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: 1px; }
  .key:disabled { opacity: 0.45; cursor: default; }
</style>
