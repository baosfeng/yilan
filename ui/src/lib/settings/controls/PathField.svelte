<script lang="ts">
  /// 路径行：可编辑输入 + 浏览…（目录选择由桌面端对话框提供）。
  let {
    value,
    onchange,
    onpick,
    placeholder = "未设置",
    disabled = false,
  }: {
    value: string | null;
    onchange: (value: string | null) => void;
    onpick: () => void;
    placeholder?: string;
    disabled?: boolean;
  } = $props();
</script>

<div class="path">
  <input
    type="text"
    spellcheck="false"
    {placeholder}
    {disabled}
    value={value ?? ""}
    onchange={(event) => {
      const next = (event.currentTarget as HTMLInputElement).value.trim();
      onchange(next ? next : null);
    }}
  />
  <button type="button" {disabled} onclick={onpick}>浏览…</button>
</div>

<style>
  .path { display: inline-flex; align-items: center; gap: 6px; width: 100%; justify-content: flex-end; }

  input {
    flex: 0 1 240px;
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

  input::placeholder { color: var(--ink-3); }
  input:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }

  button {
    appearance: none;
    height: 28px;
    padding: 0 11px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    box-shadow: var(--control-highlight);
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
    white-space: nowrap;
  }

  button:hover:not(:disabled) { color: var(--ink); border-color: var(--hairline-strong); }
  button:disabled, input:disabled { opacity: 0.45; cursor: default; }
</style>
