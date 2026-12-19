<script lang="ts">
  /// 侧栏（M17）：macOS 设置窗口观感——原生 sidebar 材质上的分组导航，
  /// 每项是 22pt 圆角图标块 + 13px 标签；顶部留出透明标题栏的红黄绿按钮区。
  /// 分组与顺序的唯一真源仍是 catalog.ts；hidden 的项不进侧栏但仍可 ?tab= 直达。
  import { GROUPS, visibleSections } from "./catalog";
  import SectionIcon from "./SectionIcon.svelte";
  import type { SectionId } from "./types";
  import { APP_VERSION } from "../version";

  let { current, onselect }: { current: SectionId; onselect: (id: SectionId) => void } = $props();

  const sections = visibleSections();
</script>

<aside class="sidebar">
  <div class="drag-space" data-tauri-drag-region aria-hidden="true"></div>

  <nav aria-label="设置分类">
    {#each GROUPS as group (group)}
      <p class="group">{group}</p>
      {#each sections.filter((section) => section.group === group) as section (section.id)}
        <button
          type="button"
          class="item"
          class:active={current === section.id}
          aria-current={current === section.id ? "page" : undefined}
          onclick={() => onselect(section.id)}
        >
          <span class="tile" data-id={section.id}><SectionIcon section={section.id} size={13} /></span>
          <span class="label">{section.label}</span>
          {#if section.phase !== "P0"}<span class="phase">{section.phase}</span>{/if}
        </button>
      {/each}
    {/each}
  </nav>

  <div class="foot">v{APP_VERSION}</div>
</aside>

<style>
  .sidebar {
    flex: 0 0 190px;
    width: 190px;
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--sidebar);
    border-right: 0.5px solid var(--hairline);
  }

  /* 透明标题栏：给红黄绿三色按钮留位（traffic lights），同时是窗口拖动区。 */
  .drag-space { flex: 0 0 38px; }

  nav { flex: 1 1 auto; overflow-y: auto; padding: 0 8px 10px; scrollbar-width: none; }
  nav::-webkit-scrollbar { width: 0; }

  .group {
    margin: 10px 0 4px;
    padding: 0 8px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--ink-3);
  }

  .item {
    appearance: none;
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    height: 32px;
    padding: 0 8px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: default;
    transition: background var(--dur-fast) var(--ease);
  }

  .item:hover { background: color-mix(in srgb, var(--ink) 6%, transparent); }
  .item.active { background: var(--accent-solid); color: #fff; font-weight: 600; }
  .item.active:hover { background: var(--accent-solid-hover); }
  .item.active .phase { color: #fff; border-color: rgba(255, 255, 255, 0.45); }

  /* macOS 设置的彩色圆角图标块：白描边图标 + 渐变底。 */
  .tile {
    flex: 0 0 auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border-radius: 6px;
    color: #fff;
    background: linear-gradient(180deg, #9a9aa0, #7c7c82);
    box-shadow: inset 0 0.5px 0 rgba(255, 255, 255, 0.30), 0 0.5px 1px rgba(0, 0, 0, 0.12);
  }
  .tile[data-id="appearance"] { background: linear-gradient(180deg, #4da3ff, #0a6fe0); }
  .tile[data-id="providers"] { background: linear-gradient(180deg, #ffb340, #f08c00); }
  .tile[data-id="clipboard"] { background: linear-gradient(180deg, #4fd0f0, #1a9fd0); }
  .tile[data-id="capture"] { background: linear-gradient(180deg, #c07af0, #9a45d6); }
  .tile[data-id="notifications"] { background: linear-gradient(180deg, #ff7269, #e5342a); }
  .tile[data-id="token"] { background: linear-gradient(180deg, #4fd977, #27a34a); }
  .tile[data-id="system"] { background: linear-gradient(180deg, #7fa6ff, #4c6fe0); }
  .tile[data-id="permissions"] { background: linear-gradient(180deg, #93a2b8, #64748b); }
  .tile[data-id="about"] { background: linear-gradient(180deg, #b0b0b8, #8a8a93); }

  .label { flex: 1 1 auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .phase {
    font-size: 11px;
    font-weight: 600;
    color: var(--ink-3);
    border: 1px solid var(--hairline);
    border-radius: 4px;
    padding: 0 4px;
    line-height: 15px;
  }

  .foot {
    flex: 0 0 auto;
    padding: 8px 16px 12px;
    font-size: 11px;
    color: var(--ink-3);
  }
</style>
