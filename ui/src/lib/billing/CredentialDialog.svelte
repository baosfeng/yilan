<script lang="ts">
  /// 凭据弹层（原型 billing--credential-dialog）：type=password、永不回显已有值；
  /// 空输入禁用 + 失焦提示、格式错误报错、保存成功反馈后由父级返回来源页。
  import { onMount, tick } from "svelte";
  import type { InstanceView } from "./types";
  import { providerMeta } from "./providers";
  import { credentialIssue } from "./view-model";
  import Icon from "./Icon.svelte";

  let {
    instance,
    onclose,
    onsave,
  }: {
    instance: InstanceView;
    onclose: (saved: boolean) => void;
    onsave: (credential: string) => Promise<{ ok: boolean; error?: string }>;
  } = $props();

  const meta = $derived(providerMeta(instance.kind));
  let value = $state("");
  let saving = $state(false);
  let saved = $state(false);
  let errorText = $state("");
  let showHint = $state(false);
  let inputEl = $state<HTMLInputElement | null>(null);
  let leaveTimer: ReturnType<typeof setTimeout> | undefined;

  function clearMessages(): void {
    errorText = "";
    showHint = false;
  }

  function onInput(): void {
    if (saving) return;
    clearMessages();
  }

  function onBlur(): void {
    if (!saving && !saved && value.trim().length === 0) showHint = true;
  }

  async function submit(): Promise<void> {
    if (saving || saved) return;
    const credential = value.trim();
    const issue = credentialIssue(instance.kind, credential);
    if (issue) {
      if (!credential) {
        errorText = "";
        showHint = true;
        inputEl?.focus();
        return;
      }
      showHint = false;
      errorText = issue;
      inputEl?.focus();
      return;
    }
    saving = true;
    clearMessages();
    const result = await onsave(credential);
    saving = false;
    if (!result.ok) {
      errorText = result.error ?? "保存失败，请稍后重试";
      inputEl?.focus();
      return;
    }
    saved = true;
    value = "";
    leaveTimer = setTimeout(() => onclose(true), 650);
  }

  function backdrop(event: MouseEvent): void {
    if (event.target === event.currentTarget) onclose(false);
  }

  onMount(() => {
    void tick().then(() => inputEl?.focus());
    return () => {
      if (leaveTimer) clearTimeout(leaveTimer);
    };
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
<div class="bt-scrim" role="presentation" data-od-id="cd-scrim" onclick={backdrop}>
  <div
    class="bt-dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="bt-dtitle"
    tabindex="-1"
    data-testid="credential-dialog"
    data-od-id="cd-dialog"
    onclick={(event) => event.stopPropagation()}
  >
    <header class="bt-dhead" data-od-id="cd-dhead">
      <h2 class="bt-dtitle" id="bt-dtitle" data-od-id="cd-title">{instance.title} 凭据</h2>
      <span class="bt-dchip" class:off={!instance.configured} data-od-id="cd-chip">
        {instance.configured ? "已配置 · 可替换" : "未配置"}
      </span>
      <button type="button" class="bt-close" aria-label="关闭" title="关闭（Esc）" onclick={() => onclose(false)} data-od-id="cd-close">
        <Icon name="close" size={14} />
      </button>
    </header>
    <p class="bt-note" data-od-id="cd-note">{meta.credentialNote}</p>
    <label class="bt-field" for="bt-input" data-od-id="cd-field">
      <span class="bt-flabel">{meta.credentialHint}</span>
      <input
        class="bt-input"
        class:err={!!errorText}
        id="bt-input"
        type="password"
        autocomplete="off"
        spellcheck="false"
        placeholder={instance.configured ? "粘贴新凭据以替换" : "粘贴凭据"}
        aria-describedby="bt-err bt-ok bt-hint"
        aria-invalid={!!errorText}
        disabled={saving || saved}
        bind:value
        bind:this={inputEl}
        oninput={onInput}
        onblur={onBlur}
        onkeydown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            void submit();
          }
          if (event.key === "Escape") {
            event.preventDefault();
            event.stopPropagation();
            onclose(false);
          }
        }}
        data-testid="credential-input"
        data-od-id="cd-input"
      />
    </label>
    <p class="bt-msg err" class:show={!!errorText} id="bt-err" role="alert" data-od-id="cd-err">
      <Icon name="alert-circle" size={13} /><span id="bt-errtext">{errorText}</span>
    </p>
    <p class="bt-hintmsg" class:show={showHint} id="bt-hint" data-od-id="cd-hint">请粘贴凭据后再保存</p>
    <p class="bt-msg ok" class:show={saved} id="bt-ok" role="status" data-od-id="cd-ok">
      <Icon name="check" size={13} /><span>已保存 · 凭据已加密写入本机，不回显</span>
    </p>
    <p class="bt-safe" data-od-id="cd-safe">
      <Icon name="shield" size={12} /><span>出于安全考虑，已保存的凭据不会回显；只写本机密文存储。</span>
    </p>
    <footer class="bt-actions" data-od-id="cd-actions">
      <span class="bt-ahint">Enter 保存 · Esc 关闭</span>
      <button type="button" class="bt-btn ghost" onclick={() => onclose(false)} data-od-id="cd-cancel">取消</button>
      <button
        type="button"
        class="bt-btn primary"
        disabled={saving || saved || value.trim().length === 0}
        onclick={submit}
        data-testid="credential-save"
        data-od-id="cd-save"
      >{saved ? "已保存" : saving ? "保存中…" : "保存"}</button>
    </footer>
  </div>
</div>
