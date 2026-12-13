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
        <Icon name="close" size={12} />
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
    <p class="safe"><Icon name="shield" size={11} /> 出于安全考虑，已保存的凭据不会回显；只写本机密文存储。</p>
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
    background: color-mix(in srgb, var(--ink) 32%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
    z-index: 20;
  }

  .dialog {
    width: 100%;
    max-width: 380px;
    background: var(--card);
    border-radius: 12px;
    border: 1px solid var(--line);
    box-shadow: 0 18px 48px color-mix(in srgb, var(--ink) 26%, transparent);
    padding: 12px 13px 11px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .dhead {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  h2 {
    margin: 0;
    font-size: 12px;
    font-weight: 650;
    color: var(--ink);
  }

  .chip {
    font-size: 8.5px;
    padding: 1px 6px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--green) 12%, transparent);
    color: color-mix(in srgb, var(--green) 72%, var(--ink));
    white-space: nowrap;
  }

  .chip.off {
    background: color-mix(in srgb, var(--ink-3) 14%, transparent);
    color: var(--ink-3);
  }

  .close {
    margin-left: auto;
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    padding: 2px;
    cursor: pointer;
    display: inline-flex;
  }

  .note {
    margin: 0;
    font-size: 9.5px;
    line-height: 1.45;
    color: var(--ink-3);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .flabel {
    font-size: 9px;
    color: var(--ink-2);
  }

  input {
    height: 28px;
    border: 1px solid var(--line);
    border-radius: 7px;
    background: color-mix(in srgb, var(--bg) 70%, var(--card));
    padding: 0 8px;
    font: inherit;
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 10px;
    color: var(--ink);
    width: 100%;
  }

  input:focus {
    outline: 0;
    border-color: color-mix(in srgb, var(--blue) 60%, var(--line));
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--blue) 16%, transparent);
  }

  .safe {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 8.5px;
    color: var(--ink-3);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
    margin-top: 2px;
  }

  .ghostbtn, .primary {
    font: inherit;
    font-size: 10px;
    height: 26px;
    padding: 0 12px;
    border-radius: 6px;
    cursor: pointer;
  }

  .ghostbtn {
    border: 1px solid var(--line);
    background: var(--card);
    color: var(--ink-2);
  }

  .primary {
    border: 0;
    background: var(--blue);
    color: var(--on-accent);
    font-weight: 600;
  }

  .primary:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
