<script lang="ts">
  import type { Snippet } from "svelte";
  import type { TokenNavState } from "../routes";
  import { followToken, tokenHref } from "../links";

  /// 面板内二级页外壳（原型 tk-view 的 tk-bar + tk-jumps）。
  let {
    view,
    title,
    ctx,
    back,
    backTitle = "返回 Token（Esc）",
    jumps,
    nav,
    children,
  }: {
    view: string;
    title: string;
    ctx: string;
    back: TokenNavState;
    backTitle?: string;
    jumps?: Snippet;
    nav?: Snippet;
    children: Snippet;
  } = $props();

  const backAria = $derived(backTitle.replace("（Esc）", ""));
  /// 原型模板锚点前缀（anchors 任务加在原型上的 data-od-id）：cache→tkc / bucket→tkb / hourly→tkh / trend→tkt。
  const prefix = $derived(
    view.endsWith("cache") ? "tkc" : view.endsWith("bucket") ? "tkb" : view.endsWith("hourly") ? "tkh" : "tkt",
  );
</script>

<div class="rd rd-token" data-view={view} data-testid="token-detail" data-od-id={`${prefix}-root`}>
  <div class="tk-view" data-od-id={`${prefix}-view`}>
    <header class="tk-bar" data-od-id={`${prefix}-bar`}>
      <a
        class="tk-back"
        href={tokenHref(back)}
        onclick={(event) => followToken(event, back)}
        data-rd-keep-theme
        data-nav="back"
        data-testid="token-back"
        data-od-id={`${prefix}-back`}
        title={backTitle}
        aria-label={backAria}
      ><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M9.8 3.4 5.2 8l4.6 4.6"/></svg></a>
      <span class="tk-crumb" data-od-id={`${prefix}-crumb`}>Token</span><span class="tk-sep" aria-hidden="true">›</span>
      <h1 class="tk-h1" data-od-id={`${prefix}-title`}>{title}</h1>
      <span class="tk-sub" data-ctx data-od-id={`${prefix}-sub`}>{ctx}</span>
      {#if nav}{@render nav()}{/if}
    </header>
    {#if jumps}
      <div class="tk-jumps" data-od-id={`${prefix}-jumps`}>{@render jumps()}</div>
    {/if}
    {@render children()}
  </div>
</div>
