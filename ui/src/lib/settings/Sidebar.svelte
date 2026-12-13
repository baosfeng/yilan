<script lang="ts">
  /// 侧栏：168pt，三段分组（常规 / 功能 / 系统），选中项左侧 2pt 强调条（契约 §1）。
  /// 分组与顺序的唯一真源是 catalog.ts；hidden 的项不进侧栏但仍可 ?tab= 直达。
  import { GROUPS, visibleSections } from "./catalog";
  import SectionIcon from "./SectionIcon.svelte";
  import type { SectionId } from "./types";

  let { current, onselect }: { current: SectionId; onselect: (id: SectionId) => void } = $props();

  const sections = visibleSections();
</script>

<aside class="sidebar">
  <div class="brand">
    <span class="mark">Y</span>
    <span class="name">设置</span>
  </div>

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
          <span class="bar"></span>
          <SectionIcon section={section.id} />
          <span class="label">{section.label}</span>
          {#if section.phase !== "P0"}<span class="phase">{section.phase}</span>{/if}
        </button>
      {/each}
    {/each}
  </nav>

  <div class="foot">v0.1.0 · M8</div>
</aside>

<style>
  .sidebar {
    flex: 0 0 168px;
    width: 168px;
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--set-sidebar);
    border-right: 1px solid var(--set-row-line);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    padding: 0 14px;
  }

  .mark {
    width: 18px;
    height: 18px;
    border-radius: 5px;
    background: var(--blue);
    color: var(--on-accent);
    font-size: 11px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .brand .name { font-size: 12.5px; font-weight: 600; color: var(--ink); }

  nav { flex: 1 1 auto; overflow-y: auto; padding-bottom: 8px; }
  nav::-webkit-scrollbar { width: 0; }

  .group {
    margin: 8px 0 2px;
    padding: 0 14px;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.04em;
    color: var(--ink-3);
  }

  .item {
    appearance: none;
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 30px;
    padding: 0 12px 0 14px;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }

  .item:hover { background: color-mix(in srgb, var(--ink-3) 7%, transparent); }
  .item.active { background: var(--set-selected); color: var(--blue); font-weight: 600; }

  .bar {
    position: absolute;
    left: 0;
    top: 50%;
    transform: translateY(-50%) scaleY(0);
    width: 2px;
    height: 14px;
    border-radius: 1px;
    background: var(--blue);
    transition: transform 0.12s ease;
  }

  .item.active .bar { transform: translateY(-50%) scaleY(1); }
  .label { flex: 1 1 auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .phase {
    font-size: 9px;
    font-weight: 600;
    color: var(--ink-3);
    border: 1px solid var(--set-card-border);
    border-radius: 4px;
    padding: 0 3px;
    line-height: 13px;
  }

  .item.active .phase { color: var(--blue); border-color: color-mix(in srgb, var(--blue) 35%, transparent); }

  .item:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: -2px; }

  .foot {
    flex: 0 0 auto;
    padding: 8px 14px 12px;
    font-size: 10px;
    color: var(--ink-3);
  }
</style>
