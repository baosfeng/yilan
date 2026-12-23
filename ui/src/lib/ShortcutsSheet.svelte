<script lang="ts">
  /// 快捷键速查浮层（原型 global/shortcuts-sheet.html）：面板内模态；打开时接管焦点，关闭后还回触发前元素。
  /// 键位数据由 shortcuts.ts 生成（纯函数、有单测）；这里只管焦点圈 / Esc / 遮罩与呈现。
  import { onMount } from "svelte";
  import { buildShortcutGroups, type ShortcutSettings } from "./shortcuts";
  import "../../../.open-design/redesign/src/domains/global.css";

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
    // 浮层打开期间按键不再冒泡到底下页面。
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

<div class="rd rd-panel rd-global g-host" data-testid="shortcuts-layer" data-view="global/shortcuts-sheet">
  <div class="g-layer">
    <div class="g-scrim" role="presentation" data-testid="shortcuts-scrim" onclick={onclose}></div>
    <div
      class="g-sheet"
      role="dialog"
      aria-modal="true"
      aria-labelledby="g-title"
      tabindex="-1"
      bind:this={dialogEl}
      data-testid="shortcuts-sheet"
      onkeydown={onDialogKeydown}
      onkeyup={(event) => event.stopPropagation()}
    >
      <div class="g-body" data-testid="shortcuts-body">
        <header class="g-head">
          <h2 id="g-title">快捷键速查</h2>
          <button type="button" class="g-close" aria-label="关闭快捷键速查" onclick={onclose}>✕</button>
        </header>
        {#each groups as group (group.id)}
          <section class="g-group" aria-labelledby={`shortcuts-group-${group.id}`} data-group={group.id}>
            <h3 id={`shortcuts-group-${group.id}`}>{group.title}{#if group.id === "global" && settings}<span>实时来自设置里的热键</span>{/if}</h3>
            <ul class="g-rows">
              {#each group.rows as row, index (`${group.id}-${index}`)}
                <li class="g-row">
                  <span class="g-keys">{#each row.keys as key, keyIndex (`${index}-${keyIndex}`)}<kbd>{key}</kbd>{/each}</span>
                  <span class="g-label">{row.label}</span>
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      </div>
      <footer class="g-foot">
        <span><kbd>Tab</kbd> 移动焦点</span>
        <span><kbd>Esc</kbd> 关闭</span>
      </footer>
    </div>
  </div>
</div>
