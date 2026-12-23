<script lang="ts">
  import type { Snippet } from "svelte";
  import { href, navigate } from "../router.svelte";

  /// 系统二级页返回条（原型 system/*.html 的 .sys-head）：返回保留来源参数（路由），Esc 同样返回。
  let {
    title,
    subtitle = "",
    backLabel = "系统",
    backDetail = null as string | null,
    onBack = undefined,
    dataView = "",
    /// 原型锚点前缀（cpu / gpu / mem / disk / prs / sen / pt / he / pd）→ <prefix>-root/head/back/title。
    anchorPrefix = "",
    children,
  }: {
    title: string;
    subtitle?: string;
    backLabel?: string;
    /// 返回目标 detail；null = 系统总览。
    backDetail?: string | null;
    onBack?: () => void;
    dataView?: string;
    anchorPrefix?: string;
    children: Snippet;
  } = $props();

  const backTitle = $derived(backLabel === "系统" ? "返回系统总览" : `返回${backLabel}`);

  function goBack() {
    if (onBack) onBack();
    else navigate("system", { detail: backDetail });
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    const target = event.target;
    if (target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName))) return;
    event.preventDefault();
    goBack();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="rd rd-system" data-view={dataView || undefined} data-testid="detail-page" data-od-id={anchorPrefix ? `${anchorPrefix}-root` : undefined}>
  <header class="sys-head" data-od-id={anchorPrefix ? `${anchorPrefix}-head` : undefined}>
    <a
      class="sys-back"
      data-od-id={anchorPrefix ? `${anchorPrefix}-back` : undefined}
      href={href("system", { detail: backDetail })}
      aria-label={backTitle}
      title={backTitle}
      data-testid="back"
      onclick={(event) => {
        event.preventDefault();
        goBack();
      }}
    >
      <svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="m10 3.6-4.4 4.4L10 12.4" /></svg><span>{backLabel}</span>
    </a>
    <span class="sys-sep" aria-hidden="true">/</span>
    <h1 class="sys-title" data-od-id={anchorPrefix ? `${anchorPrefix}-title` : undefined}>{title}</h1>
    {#if subtitle}<span class="sys-sub">{subtitle}</span>{/if}
  </header>
  {@render children()}
</div>
