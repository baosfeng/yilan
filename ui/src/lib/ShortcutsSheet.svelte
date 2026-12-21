<script lang="ts">
  /// 快捷键速查浮层（契约 §3.1）：面板内模态；打开时接管焦点，关闭后还回触发前元素。
  /// 键位数据由 shortcuts.ts 生成（纯函数、有单测）；这里只管焦点圈 / Esc / 遮罩与呈现。
  import { onMount } from "svelte";
  import { buildShortcutGroups, type ShortcutSettings } from "./shortcuts";

  let { settings, onclose }: { settings: ShortcutSettings | null; onclose: () => void } = $props();

  const groups = $derived(buildShortcutGroups(settings));
  const FOCUSABLE =
    'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

  let dialogEl: HTMLDivElement | undefined = $state();

  function focusables(): HTMLElement[] {
    if (!dialogEl) return [];
    return Array.from(dialogEl.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
      (el) => el.getClientRects().length > 0,
    );
  }

  function cycleFocus(backwards: boolean): void {
    const list = focusables();
    if (list.length === 0) {
      dialogEl?.focus({ preventScroll: true });
      return;
    }
    const index = list.indexOf(document.activeElement as HTMLElement);
    let next: number;
    if (backwards) next = index <= 0 ? list.length - 1 : index - 1;
    else next = index < 0 || index === list.length - 1 ? 0 : index + 1;
    list[next]?.focus({ preventScroll: true });
  }

  function onDialogKeydown(event: KeyboardEvent): void {
    // 浮层打开期间按键不再冒泡到底下页面（ClipboardPage / SnipPage 的 window keydown）。
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
      return;
    }
    if (event.key === "Tab") {
      event.preventDefault();
      cycleFocus(event.shiftKey);
    }
  }

  onMount(() => {
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    dialogEl?.focus({ preventScroll: true });
    return () => {
      // 等 App 同一次更新（关闭浮层）刷完再还焦点；preventScroll 保证底下滚动位置不动。
      queueMicrotask(() => {
        if (previous && previous.isConnected) previous.focus({ preventScroll: true });
      });
    };
  });
</script>

<div class="shortcuts-layer" data-testid="shortcuts-layer">
  <div class="scrim" role="presentation" data-testid="shortcuts-scrim" onclick={onclose}></div>
  <div
    class="sheet"
    role="dialog"
    aria-modal="true"
    aria-labelledby="shortcuts-title"
    tabindex="-1"
    bind:this={dialogEl}
    data-testid="shortcuts-sheet"
    onkeydown={onDialogKeydown}
    onkeyup={(event) => event.stopPropagation()}
  >
    <div class="sheet-body" data-testid="shortcuts-body">
      <header class="sheet-head">
        <h2 id="shortcuts-title">快捷键速查</h2>
        <button type="button" class="close" aria-label="关闭快捷键速查" onclick={onclose}>✕</button>
      </header>
      {#each groups as group (group.id)}
        <section class="group" aria-labelledby={`shortcuts-group-${group.id}`} data-group={group.id}>
          <h3 id={`shortcuts-group-${group.id}`}>{group.title}</h3>
          <ul class="rows">
            {#each group.rows as row, index (`${group.id}-${index}`)}
              <li class="row">
                <span class="keys">{#each row.keys as key, keyIndex (`${index}-${keyIndex}`)}<kbd>{key}</kbd>{/each}</span>
                <span class="label">{row.label}</span>
              </li>
            {/each}
          </ul>
        </section>
      {/each}
    </div>
    <footer class="sheet-foot">
      <span><kbd>Tab</kbd> 移动焦点</span>
      <span><kbd>Esc</kbd> 关闭</span>
    </footer>
  </div>
</div>

<style>
  .shortcuts-layer {
    position: absolute;
    inset: 0;
    z-index: 40;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px 16px;
  }

  .scrim {
    position: absolute;
    inset: 0;
    background: var(--scrim);
  }

  .sheet {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(392px, 100%);
    max-height: calc(100% - 8px);
    border-radius: var(--r-card);
    border: 1px solid var(--hairline);
    background: linear-gradient(var(--raised), var(--raised)), var(--raised);
    color: var(--ink);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
    outline: none;
    animation: sheet-in var(--dur-quick) var(--ease);
  }

  @keyframes sheet-in {
    from { opacity: 0; transform: translateY(3px); }
    to { opacity: 1; transform: translateY(0); }
  }

  /* 关闭按钮与内容同在滚动容器里：焦点在关闭按钮上时方向键 / PageDown 也能滚动列表。 */
  .sheet-body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-bottom: 4px;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in srgb, var(--ink-3) 40%, transparent) transparent;
  }

  .sheet-head {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px 8px;
    border-bottom: 1px solid var(--hairline);
    background: linear-gradient(var(--raised), var(--raised)), var(--raised);
  }

  .sheet-head h2 {
    flex: 1 1 auto;
    margin: 0;
    font-size: 14px;
    font-weight: 700;
    letter-spacing: -0.005em;
    color: var(--ink);
  }

  .close {
    appearance: none;
    flex: 0 0 auto;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 1px solid var(--hairline);
    border-radius: 6px;
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 11px;
    line-height: 1;
    cursor: pointer;
  }

  .close:hover { color: var(--ink); border-color: var(--hairline-strong); }
  .close:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }

  .group { padding: 8px 12px 0; }
  .group + .group { margin-top: 4px; padding-top: 8px; border-top: 1px solid var(--hairline); }

  .group h3 {
    margin: 0 0 3px;
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--ink-3);
  }

  .rows { list-style: none; margin: 0; padding: 0; }

  .row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 3px 0;
  }

  .keys {
    flex: 0 0 auto;
    display: inline-flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 3px;
    max-width: 164px;
    padding-top: 1px;
  }

  .label {
    flex: 1 1 auto;
    min-width: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }

  kbd {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 500;
    line-height: 1.35;
    padding: 1px 5px;
    border-radius: 5px;
    border: 1px solid var(--hairline);
    background: var(--control);
    box-shadow: var(--control-highlight);
    color: var(--ink);
    white-space: nowrap;
  }

  .sheet-foot {
    flex: 0 0 auto;
    display: flex;
    justify-content: flex-end;
    gap: 12px;
    padding: 6px 12px 7px;
    border-top: 1px solid var(--hairline);
    background: var(--raised);
    font-size: 11px;
    color: var(--ink-3);
  }

  .sheet-foot span { display: inline-flex; align-items: center; gap: 4px; white-space: nowrap; }
  .sheet-foot kbd { padding: 0 4px; }
</style>
