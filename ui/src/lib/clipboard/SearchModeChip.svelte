<script lang="ts">
  import type { SearchMode } from "./types";

  let { mode, onchange }: { mode: SearchMode; onchange: (next: SearchMode) => void } = $props();

  /// 顺序与后端循环一致：混合 → 精确 → 模糊 → 正则。
  const MODES: { id: SearchMode; label: string; hint: string }[] = [
    { id: "mixed", label: "混合", hint: "模糊 + 正则（默认）" },
    { id: "exact", label: "精确", hint: "大小写不敏感全等" },
    { id: "fuzzy", label: "模糊", hint: "前缀 / 子串 / 顺序子序列" },
    { id: "regex", label: "正则", hint: "大小写不敏感正则，如 ^https?://" },
  ];

  const current = $derived(MODES.find((item) => item.id === mode) ?? MODES[0]);

  function cycle(): void {
    const index = MODES.findIndex((item) => item.id === mode);
    onchange(MODES[(index + 1) % MODES.length].id);
  }
</script>

<!-- 搜索框右侧的模式 chip：点击循环，快捷键 ⌘⇧M；沿用 FilterChips 的胶囊样式。 -->
<button
  type="button"
  class="mode"
  data-testid="search-mode"
  title={`搜索模式：${current.label} · ${current.hint}（⌘⇧M 切换）`}
  aria-label={`搜索模式：${current.label}，点击切换`}
  onclick={cycle}
>{current.label}</button>

<style>
  .mode {
    flex: 0 0 auto;
    appearance: none;
    height: 22px;
    border: 1px solid color-mix(in srgb, var(--accent) 26%, var(--hairline));
    background: var(--accent-tint);
    color: var(--accent-ink);
    font: inherit;
    font-size: 11px;
    line-height: 20px;
    padding: 0 8px;
    border-radius: var(--r-pill);
    cursor: pointer;
    white-space: nowrap;
  }

  .mode:hover { border-color: color-mix(in srgb, var(--accent) 48%, var(--hairline)); }

  .mode:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }
</style>
