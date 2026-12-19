<script lang="ts">
  /// 空态：未实现的页不能空白——给图标 / 标题 / 说明 / 计划项 / 落地时机。
  let {
    title,
    description,
    items = [],
    note = "",
  }: { title: string; description: string; items?: string[]; note?: string } = $props();
</script>

<div class="empty">
  <div class="badge" aria-hidden="true">
    <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round">
      <path d="M12 3.6 20 8v8l-8 4.4L4 16V8z" />
      <path d="M12 8.4v4.2" />
      <circle cx="12" cy="15.8" r="0.9" fill="currentColor" stroke="none" />
    </svg>
  </div>
  <h2>{title}</h2>
  <p class="desc">{description}</p>

  {#if items.length > 0}
    <ul class="planned">
      {#each items as item (item)}
        <li>{item}</li>
      {/each}
    </ul>
  {/if}

  {#if note}<p class="note">{note}</p>{/if}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    padding: 36px 28px 32px;
    border: 1px dashed var(--hairline-strong);
    border-radius: var(--r-card);
    background: color-mix(in srgb, var(--card) 70%, transparent);
  }

  .badge {
    width: 48px;
    height: 48px;
    border-radius: 12px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: var(--accent-tint);
    color: var(--accent-ink);
    margin-bottom: 14px;
  }

  h2 { margin: 0; font-size: 14px; font-weight: 600; color: var(--ink); }
  .desc { margin: 8px 0 0; font-size: 12px; color: var(--ink-2); line-height: 1.55; max-width: 380px; }

  .planned {
    list-style: none;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
    margin: 16px 0 0;
    padding: 0;
    max-width: 420px;
  }

  .planned li {
    font-size: 11.5px;
    color: var(--ink-2);
    padding: 4px 9px;
    border-radius: 6px;
    background: var(--fill);
    border: 1px solid var(--hairline);
  }

  .note { margin: 16px 0 0; font-size: 11.5px; color: var(--ink-3); line-height: 1.5; }
</style>
