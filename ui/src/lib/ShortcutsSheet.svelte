<script lang="ts">
  /// 快捷键速查浮层（原型 global/shortcuts-sheet.html）：面板内模态；打开时接管焦点，关闭后还回触发前元素。
  /// 键位数据由 shortcuts.ts 生成（纯函数、有单测）；这里只管焦点圈 / Esc / 遮罩与呈现。
  import { onMount } from "svelte";
  import { buildShortcutGroups, type ShortcutSettings } from "./shortcuts";
  import "../../../.open-design/redesign/src/domains/global.css";

  let { settings, onclose }: { settings: ShortcutSettings | null; onclose: () => void } = $props();

  const groups = $derived(buildShortcutGroups(settings));

  /// 速查表锚点（odops parity）：只有原型里存在的几行/分组带 data-od-id。
  function rowsAnchor(id: string): string | undefined {
    if (id === "global") return "sc-rows-global";
    if (id === "panel") return "sc-rows-panel";
    if (id === "tray") return "sc-rows-tray";
    if (id === "clipboardPage") return "sc-rows-clipboardPage";
    return undefined;
  }
  function rowAnchor(id: string, index: number): string | undefined {
    if (id === "global") return index === 0 ? "sc-row-0" : index === 1 ? "sc-row-1" : undefined;
    if (id === "panel") return index === 0 ? "sc-panel-row-0" : undefined;
    if (id === "tray") return index === 0 ? "sc-tray-row-0" : undefined;
    if (id === "clipboardPage") return `sc-clipboardPage-row-${index}`;
    return undefined;
  }
  function groupHint(id: string): string {
    if (id === "global" && settings) return "实时来自设置里的热键";
    if (id === "panel") return "⌘1–4 顺序跟随页签栏；有浮层打开时不触发";
    if (id === "tray") return "菜单项文案带当前键位；热键设置变更后重建";
    if (id === "clipboardPage") return "仅独立页面；页面内 ? 速查与全局速查同源（18 条）";
    return "";
  }
  const FOCUSABLE =
    'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

  let dialogEl: HTMLDivElement | undefined = $state();
  let layerRoot: HTMLDivElement | undefined = $state();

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

  /// 速查浮层是独立视图（原型 global--shortcuts-sheet 仍保留页签栏/底带壳锚点，只有内容区底图无锚点）：
  /// 打开期间只摘掉 #panel-content 里底层页的 data-od-id（对表属性，不影响视觉 / 交互 / 可访问性），
  /// 卸载时恢复；壳层（shell-tab-key-* / shell-band-hint / shell-settings）锚点保持。
  onMount(() => {
    const root = layerRoot;
    if (!root) return;
    const saved = new Map<Element, string>();
    const isolateAnchors = () => {
      for (const el of document.querySelectorAll<HTMLElement>("#panel-content [data-od-id]")) {
        if (root.contains(el)) continue;
        const id = el.getAttribute("data-od-id");
        if (id === null) continue;
        saved.set(el, id);
        el.removeAttribute("data-od-id");
      }
    };
    isolateAnchors();
    const observer = new MutationObserver(isolateAnchors);
    observer.observe(document.body, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ["data-od-id"],
    });
    return () => {
      observer.disconnect();
      for (const [el, id] of saved) if (el.isConnected) el.setAttribute("data-od-id", id);
    };
  });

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

<div
  class="rd rd-panel rd-global g-host"
  style="inset: auto; left: 50%; top: 50%; width: var(--rd-w, 432px); height: var(--rd-h, 560px); transform: translate(-50%, -50%);"
  data-testid="shortcuts-layer"
  data-view="global/shortcuts-sheet"
  data-od-id="sc-root"
  bind:this={layerRoot}
>
  <!-- 原型 sc-under 是静态演示底图；生产 scrim 下是真实当前页面，这里保留同名非可视槽位用于锚点对表。 -->
  <div class="g-under" aria-hidden="true" data-od-id="sc-under"></div>
  <div class="g-layer" data-od-id="sc-layer">
    <div class="g-scrim" role="presentation" data-testid="shortcuts-scrim" data-od-id="sc-scrim" onclick={onclose}></div>
    <div
      class="g-sheet"
      data-od-id="sc-sheet"
      role="dialog"
      aria-modal="true"
      aria-labelledby="g-title"
      tabindex="-1"
      bind:this={dialogEl}
      data-testid="shortcuts-sheet"
      onkeydown={onDialogKeydown}
      onkeyup={(event) => event.stopPropagation()}
    >
      <div class="g-body" data-testid="shortcuts-body" data-od-id="sc-body">
        <header class="g-head" data-od-id="sc-head">
          <h2 id="g-title" data-od-id="sc-title">快捷键速查</h2>
          <button type="button" class="g-close" data-od-id="sc-close" aria-label="关闭快捷键速查" onclick={onclose}>✕</button>
        </header>
        {#each groups as group (group.id)}
          <section class="g-group" aria-labelledby={`shortcuts-group-${group.id}`} data-group={group.id} data-od-id={`sc-group-${group.id}`}>
            <h3 id={`shortcuts-group-${group.id}`}>{group.title}{#if groupHint(group.id)}<span>{groupHint(group.id)}</span>{/if}</h3>
            <ul class="g-rows" data-od-id={rowsAnchor(group.id)}>
              {#each group.rows as row, index (`${group.id}-${index}`)}
                <li class="g-row" data-od-id={rowAnchor(group.id, index)}>
                  <span class="g-keys">{#each row.keys as key, keyIndex (`${index}-${keyIndex}`)}<kbd>{key}</kbd>{/each}</span>
                  <span class="g-label">{row.label}</span>
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      </div>
      <footer class="g-foot" data-od-id="sc-foot">
        <span><kbd>Tab</kbd> 移动焦点</span>
        <span><kbd>Esc</kbd> 关闭</span>
      </footer>
    </div>
  </div>
</div>
