<script lang="ts">
  let {
    formOpen,
    passcode = $bindable(""),
    message = "",
    error = false,
    busy = false,
    cooldown = 0,
    onUnlockClick,
    onCancel,
    onSubmit,
    aid = () => undefined,
  }: {
    formOpen: boolean;
    passcode?: string;
    message?: string;
    error?: boolean;
    busy?: boolean;
    cooldown?: number;
    onUnlockClick: () => void;
    onCancel: () => void;
    onSubmit: (passcode: string) => void;
    aid?: (name: string) => string | undefined;
  } = $props();

  let inputEl = $state<HTMLInputElement | undefined>();
  $effect(() => {
    if (formOpen && inputEl) inputEl.focus();
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!busy && cooldown <= 0) onSubmit(passcode);
  }
</script>

<div class="clip-s-lockzone" role="dialog" aria-label="一览已锁定" data-od-id={aid("lockzone")}>
  {#if !formOpen}
    <div class="clip-s-lock-idle">
      <svg class="clip-s-lock-ico" viewBox="0 0 24 24" aria-hidden="true"><rect x="5" y="10.5" width="14" height="10" rx="2.4"/><path d="M8.4 10.5V8a3.6 3.6 0 0 1 7.2 0v2.5"/><circle cx="12" cy="15.4" r="1.3" fill="currentColor" stroke="none"/></svg>
      <h2>一览已锁定</h2>
      <p class="clip-s-lock-sub">内容已隐藏 · 解锁后可继续搜索、收藏与使用片段</p>
      <button type="button" class="clip-btn clip-btn--primary clip-s-unlockbtn" onclick={onUnlockClick}>解锁</button>
    </div>
  {:else}
    <form class="clip-s-lock-form" autocomplete="off" onsubmit={submit}>
      <div class="clip-s-lock-title"><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="5" y="10.5" width="14" height="10" rx="2.4"/><path d="M8.4 10.5V8a3.6 3.6 0 0 1 7.2 0v2.5"/></svg>一览已锁定</div>
      <div class="clip-s-lockrow">
        <input class="clip-input" type="password" placeholder="输入口令" aria-label="解锁口令" maxlength="32" autocomplete="off" spellcheck="false" bind:value={passcode} bind:this={inputEl} disabled={busy || cooldown > 0} />
        <button type="submit" class="clip-btn clip-btn--primary" disabled={busy || cooldown > 0}>解锁</button>
        <button type="button" class="clip-btn" disabled={busy} onclick={onCancel}>取消</button>
      </div>
      <p class="clip-s-lock-msg" class:is-error={error} role="status">{message}</p>
      <p class="clip-s-lock-msg">口令与主面板「安全与锁定」一致</p>
    </form>
  {/if}
  <p class="clip-s-lock-pause"><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="4" y="3.4" width="2.8" height="9.2" rx=".8" fill="currentColor" stroke="none"/><rect x="9.2" y="3.4" width="2.8" height="9.2" rx=".8" fill="currentColor" stroke="none"/></svg>锁定期间暂停采集：不会记录新的复制内容，解锁后自动恢复</p>
</div>
