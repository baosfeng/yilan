<script lang="ts">
  /// 额度域内部链接：href 来自统一 router（docs/46 §2），点击拦截整页加载。
  import type { Snippet } from "svelte";
  import { href, navigate } from "../router.svelte";

  let {
    to = null,
    params = {},
    class: cls = "",
    title = undefined,
    ariaLabel = undefined,
    anchorId = undefined,
    children,
  }: {
    to?: string | null;
    params?: Record<string, string | undefined>;
    class?: string;
    title?: string;
    ariaLabel?: string;
    anchorId?: string;
    children?: Snippet;
  } = $props();

  const target = $derived(href("billing", { detail: to, params }));

  function onClick(event: MouseEvent): void {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
    event.preventDefault();
    navigate("billing", { detail: to, params });
  }
</script>

<a href={target} class={cls} {title} aria-label={ariaLabel} data-od-id={anchorId} onclick={onClick}>{@render children?.()}</a>
