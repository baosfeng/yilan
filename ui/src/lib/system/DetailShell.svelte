<script lang="ts">
  import type { Snippet } from "svelte";
  import "./detail-compact.css";

  let {
    title,
    subtitle = "",
    onBack,
    children,
  }: {
    title: string;
    subtitle?: string;
    onBack: () => void;
    children: Snippet;
  } = $props();
</script>

<div class="detail" data-testid="detail-page">
  <header class="dhead">
    <button class="back" type="button" aria-label="返回系统页" title="返回" onclick={onBack} data-testid="back">
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M9.5 3.5 5 8l4.5 4.5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </button>
    <h1>{title}</h1>
    {#if subtitle}<span class="sub">{subtitle}</span>{/if}
  </header>
  {@render children()}
</div>

<style>
  .dhead {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 6px;
  }

  .back {
    width: 24px;
    height: 24px;
    flex: 0 0 auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    color: var(--ink-2);
    cursor: pointer;
    transition:
      background var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease),
      border-color var(--dur-fast) var(--ease);
  }

  .back:hover {
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 30%, var(--hairline));
  }

  .back:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .back svg {
    width: 13px;
    height: 13px;
    display: block;
  }

  .dhead h1 {
    font-size: 14.5px;
    margin: 0;
    font-weight: 700;
    letter-spacing: -0.01em;
    line-height: 1.2;
  }

  .sub {
    margin-left: auto;
    color: var(--ink-3);
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
