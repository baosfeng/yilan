<script lang="ts">
  /// 列表增删（忽略的应用 / 自定义音效）：回车即添加，重复项静默去重。
  let {
    items,
    onchange,
    placeholder = "添加一项",
    empty = "暂无条目",
    addLabel = "添加",
    validate,
    invalidHint = "格式不正确",
  }: {
    items: string[];
    onchange: (items: string[]) => void;
    placeholder?: string;
    empty?: string;
    addLabel?: string;
    validate?: (value: string) => boolean;
    invalidHint?: string;
  } = $props();

  let draft = $state("");
  let error = $state("");

  function add() {
    const value = draft.trim();
    if (!value) return;
    if (validate && !validate(value)) {
      error = invalidHint;
      return;
    }
    error = "";
    draft = "";
    if (items.includes(value)) return;
    onchange([...items, value]);
  }

  function remove(index: number) {
    onchange(items.filter((_, i) => i !== index));
  }
</script>

<div class="list">
  {#if items.length === 0}
    <p class="empty">{empty}</p>
  {:else}
    <ul>
      {#each items as item, index (item)}
        <li>
          <span class="text" title={item}>{item}</span>
          <button type="button" class="del" aria-label="删除 {item}" onclick={() => remove(index)}>移除</button>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="add">
    <input
      type="text"
      bind:value={draft}
      {placeholder}
      spellcheck="false"
      onkeydown={(event) => { if (event.key === "Enter") add(); }}
    />
    <button type="button" onclick={add} disabled={!draft.trim()}>{addLabel}</button>
  </div>
  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  .list { display: flex; flex-direction: column; gap: 8px; width: 100%; padding: 4px 0 2px; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }

  li {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    padding: 0 8px;
    border-radius: 6px;
    background: var(--fill);
  }

  .text { flex: 1 1 auto; min-width: 0; font-size: 11.5px; font-family: var(--font-mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .del {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font: inherit;
    font-size: 11.5px;
    cursor: pointer;
    padding: 3px 5px;
    border-radius: 5px;
  }

  .del:hover { color: var(--danger); background: var(--danger-tint); }

  .add { display: flex; gap: 6px; }

  .add input {
    flex: 1 1 auto;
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
  }

  .add input::placeholder { color: var(--ink-3); }
  .add input:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }

  .add button {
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
  }

  .add button:hover:not(:disabled) { color: var(--ink); }
  .add button:disabled { opacity: 0.4; cursor: default; }
  .empty { margin: 0; font-size: 11.5px; color: var(--ink-3); }
  .error { margin: 0; font-size: 11.5px; color: var(--danger); }
</style>
