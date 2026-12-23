<script lang="ts">
  let {
    mode,
    sub = "",
    value = $bindable(""),
    error = "",
    busy = false,
    onSave,
    onCancel,
  }: {
    mode: "edit" | "rename";
    sub?: string;
    value?: string;
    error?: string;
    busy?: boolean;
    onSave: () => void;
    onCancel: () => void;
  } = $props();

  let field = $state<HTMLTextAreaElement | HTMLInputElement | undefined>();

  $effect(() => {
    const el = field;
    if (!el) return;
    el.focus();
    if (mode === "rename") el.select();
    else if (el instanceof HTMLTextAreaElement) el.setSelectionRange(el.value.length, el.value.length);
  });

  function onKeydown(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
      event.preventDefault();
      if (!busy) onSave();
    }
  }
</script>

{#if mode === "edit"}
  <div class="clip-pop clip-pop--edit" role="dialog" aria-label="编辑文本" onkeydown={onKeydown}>
    <div class="clip-pop-head">
      <div><h2 class="clip-pop-title">编辑文本</h2><p class="clip-pop-sub">{sub}</p></div>
      <button type="button" class="clip-pop-close" aria-label="关闭编辑" onclick={onCancel}>×</button>
    </div>
    <div class="clip-pop-body">
      <textarea class="clip-textarea" rows="7" aria-label="编辑条目正文" spellcheck="false" bind:value={value} bind:this={field}></textarea>
      {#if error}<p class="clip-notice clip-notice--error" role="alert">{error}</p>{/if}
    </div>
    <div class="clip-pop-foot">
      <span class="clip-pop-sub">保存即替换正文</span><span class="clip-spring"></span>
      <button type="button" class="clip-btn" onclick={onCancel}>取消</button>
      <button type="button" class="clip-btn clip-btn--primary" disabled={busy} onclick={onSave}>保存（⌘↵）</button>
    </div>
  </div>
{:else}
  <div class="clip-pop clip-pop--edit" role="dialog" aria-label="重命名条目" onkeydown={onKeydown}>
    <div class="clip-pop-head">
      <div><h2 class="clip-pop-title">重命名条目</h2><p class="clip-pop-sub">{sub}</p></div>
      <button type="button" class="clip-pop-close" aria-label="关闭重命名" onclick={onCancel}>×</button>
    </div>
    <div class="clip-pop-body">
      <input class="clip-input" type="text" maxlength="40" placeholder="给这一条起个名字（最多 40 字）" spellcheck="false" aria-label="条目名称" bind:value={value} bind:this={field} />
      {#if error}<p class="clip-notice clip-notice--error" role="alert">{error}</p>{/if}
    </div>
    <div class="clip-pop-foot">
      <span class="clip-pop-sub">名称显示在卡片摘要上方，便于搜索</span><span class="clip-spring"></span>
      <button type="button" class="clip-btn" onclick={onCancel}>取消</button>
      <button type="button" class="clip-btn clip-btn--primary" disabled={busy} onclick={onSave}>保存名称</button>
    </div>
  </div>
{/if}
