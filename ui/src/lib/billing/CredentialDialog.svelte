<script lang="ts">
  /// 凭据弹层：type=password、永不回显已有值、只显示「已配置 · 可替换」。
  /// 明文只在提交瞬间存在于组件内，保存后立刻清空。
  import type { InstanceView } from "./types";
  import { providerMeta } from "./providers";
  import Icon from "./Icon.svelte";

  let {
    instance,
    onclose,
    onsave,
  }: {
    instance: InstanceView;
    onclose: () => void;
    onsave: (credential: string) => Promise<void> | void;
  } = $props();

  const meta = $derived(providerMeta(instance.kind));
  let value = $state("");
  let saving = $state(false);

  async function submit(): Promise<void> {
    const credential = value.trim();
    if (!credential || saving) return;
    saving = true;
    try {
      await onsave(credential);
      value = "";
    } finally {
      saving = false;
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events a11y_no_noninteractive_element_interactions -->
<div class="overlay" role="presentation" onclick={onclose}>
  <div
    class="dialog"
    role="dialog"
    tabindex="-1"
    aria-modal="true"
    aria-label={`配置 ${instance.title} 凭据`}
    data-testid="credential-dialog"
    onclick={(event) => event.stopPropagation()}
  >
    <header class="dhead">
      <h2>{instance.title} 凭据</h2>
      {#if instance.configured}
        <span class="chip">已配置 · 可替换</span>
      {:else}
        <span class="chip off">未配置</span>
      {/if}
      <button type="button" class="close" aria-label="关闭" onclick={onclose}>
        <Icon name="close" size={14} />
      </button>
    </header>
    <p class="note">{meta.credentialNote}</p>
    <label class="field">
      <span class="flabel">{meta.credentialHint}</span>
      <input
        bind:value
        type="password"
        autocomplete="off"
        spellcheck="false"
        placeholder={instance.configured ? "粘贴新凭据以替换" : "粘贴凭据"}
        data-testid="credential-input"
        onkeydown={(event) => {
          if (event.key === "Enter") void submit();
          if (event.key === "Escape") {
            event.stopPropagation();
            onclose();
          }
        }}
      />
    </label>
    <p class="safe"><Icon name="shield" size={12} /> 出于安全考虑，已保存的凭据不会回显；只写本机密文存储。</p>
    <footer class="actions">
      <button type="button" class="ghostbtn" onclick={onclose}>取消</button>
      <button
        type="button"
        class="primary"
        disabled={saving || value.trim().length === 0}
        onclick={submit}
        data-testid="credential-save"
      >{saving ? "保存中…" : "保存"}</button>
    </footer>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: var(--scrim);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
    z-index: 20;
  }

  .dialog {
    width: 100%;
    max-width: 400px;
    background: var(--raised);
    border-radius: var(--r-card);
    border: 0.5px solid var(--hairline-strong);
    box-shadow: var(--shadow-pop);
    padding: 12px 14px 11px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .dhead {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  h2 {
    margin: 0;
    font-size: 13.5px;
    font-weight: 650;
    color: var(--ink);
  }

  .chip {
    font-size: 11px;
    line-height: 1.4;
    padding: 2px 7px;
    border-radius: 5px;
    background: var(--success-tint);
    color: var(--success);
    white-space: nowrap;
  }

  .chip.off {
    background: var(--fill);
    color: var(--ink-3);
  }

  .close {
    margin-left: auto;
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    padding: 4px;
    width: 26px;
    height: 26px;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    cursor: pointer;
    display: inline-flex;
  }
  .close:hover { background: color-mix(in srgb, var(--ink) 6%, transparent); color: var(--ink-2); }

  .note {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.5;
    color: var(--ink-3);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .flabel {
    font-size: 11.5px;
    color: var(--ink-2);
  }

  input {
    height: 30px;
    border: 0.5px solid var(--hairline);
    border-radius: 7px;
    background: var(--control);
    padding: 0 9px;
    font: inherit;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--ink);
    width: 100%;
  }

  input:focus {
    outline: 0;
    border-color: color-mix(in srgb, var(--accent) 60%, var(--hairline));
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 16%, transparent);
  }

  .safe {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    line-height: 1.4;
    color: var(--ink-3);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 2px;
  }

  .ghostbtn, .primary {
    font: inherit;
    font-size: 12px;
    height: 28px;
    padding: 0 14px;
    border-radius: var(--r-control);
    cursor: pointer;
  }

  .ghostbtn {
    border: 0.5px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
  }

  .primary {
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }

  .primary:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
