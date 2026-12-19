<script lang="ts">
  /// instances 页的一行：启用开关 + 名称/kind + 已配置状态 + 操作（重命名 / 凭据 / 清除 / 删除）。
  /// 改名与删除确认都是行内状态，不弹第二个层。
  import type { InstanceView } from "./types";
  import Icon from "./Icon.svelte";

  /// 默认实例 id 就是 kind，只有多实例（`kind::slug`）才需要把 slug 显示出来，否则会读成「claude · claude」。
  function instanceSlug(id: string): string {
    const at = id.indexOf("::");
    return at < 0 ? "" : ` · ${id.slice(at + 2)}`;
  }

  let {
    item,
    onenabled,
    onrename,
    oncredential,
    onclear,
    onremove,
  }: {
    item: InstanceView;
    onenabled: (id: string, enabled: boolean) => void;
    onrename: (id: string, title: string) => void;
    oncredential: (id: string) => void;
    onclear: (id: string) => void;
    onremove: (id: string) => void;
  } = $props();

  let renaming = $state(false);
  let renameValue = $state("");
  let confirming = $state(false);

  function startRename(): void {
    renameValue = item.title;
    renaming = true;
    confirming = false;
  }

  function commitRename(): void {
    const title = renameValue.trim();
    if (title) onrename(item.id, title);
    renaming = false;
  }

  const stateNote = $derived(
    item.state === "error" ? " · 查询失败" : item.state === "stale" ? " · 旧数据" : "",
  );
</script>

<div class="row" class:dim={!item.enabled} data-testid="instance-row" data-instance={item.id} data-configured={item.configured}>
  <button
    type="button"
    class="switch"
    class:on={item.enabled}
    role="switch"
    aria-checked={item.enabled}
    aria-label={`${item.title} ${item.enabled ? "已启用" : "已停用"}`}
    onclick={() => onenabled(item.id, !item.enabled)}
  ><i></i></button>
  <span class="sym"><Icon name={item.symbol} size={14} /></span>
  {#if renaming}
    <div class="rename">
      <input
        bind:value={renameValue}
        aria-label="实例名称"
        onkeydown={(event) => {
          if (event.key === "Enter") commitRename();
          if (event.key === "Escape") {
            event.stopPropagation();
            renaming = false;
          }
        }}
      />
      <button type="button" class="mini primary" onclick={commitRename}>保存</button>
      <button type="button" class="mini" onclick={() => (renaming = false)}>取消</button>
    </div>
  {:else}
    <div class="meta">
      <span class="title">{item.title}</span>
      <span class="sub">{item.kind}{instanceSlug(item.id)}{stateNote}</span>
    </div>
    <span class="status" class:on={item.configured}>{item.configured ? "已配置" : "未配置"}</span>
    <div class="ops">
      <button type="button" title="重命名" aria-label={`重命名 ${item.title}`} onclick={startRename}>
        <Icon name="pencil" size={13} />
      </button>
      <button
        type="button"
        title={item.configured ? "替换凭据" : "配置凭据"}
        aria-label={`${item.configured ? "替换" : "配置"} ${item.title} 凭据`}
        onclick={() => oncredential(item.id)}
        data-testid="credential-open"
      >
        <Icon name="key" size={13} />
      </button>
      {#if item.configured}
        <button type="button" title="清除凭据" aria-label={`清除 ${item.title} 凭据`} onclick={() => onclear(item.id)}>
          <Icon name="close" size={13} />
        </button>
      {/if}
      <button
        type="button"
        class="danger"
        title={item.id.includes("::") ? "删除实例" : "默认实例不可删除"}
        aria-label={`删除 ${item.title}`}
        disabled={!item.id.includes("::")}
        onclick={() => (confirming = true)}
      >
        <Icon name="trash" size={13} />
      </button>
    </div>
  {/if}
</div>

{#if confirming}
  <div class="confirm" data-testid="instance-delete-confirm">
    <span>删除「{item.title}」？凭据与提醒状态一并删除，不可撤销。</span>
    <button type="button" class="mini danger" onclick={() => { onremove(item.id); confirming = false; }}>删除</button>
    <button type="button" class="mini" onclick={() => (confirming = false)}>取消</button>
  </div>
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 40px;
    padding: 0 8px;
    border-radius: 10px;
    background: var(--card);
    border: 0.5px solid var(--hairline);
    min-width: 0;
  }

  .row.dim { opacity: 0.62; }

  .switch {
    appearance: none;
    width: 28px;
    height: 16px;
    border-radius: 8px;
    border: 0;
    padding: 0;
    background: color-mix(in srgb, var(--ink-3) 38%, transparent);
    position: relative;
    cursor: pointer;
    flex: 0 0 auto;
  }

  .switch i {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--on-accent);
    transition: transform var(--dur-fast) var(--ease);
  }

  .switch.on { background: var(--accent); }
  .switch.on i { transform: translateX(12px); }

  .switch:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 2px;
  }

  .sym { color: var(--ink-3); display: inline-flex; }

  .meta {
    display: flex;
    flex-direction: column;
    gap: 0;
    min-width: 0;
    flex: 1 1 auto;
  }

  .title {
    font-size: 12.5px;
    line-height: 1.3;
    font-weight: 600;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sub {
    font-size: 11px;
    line-height: 1.3;
    color: var(--ink-3);
    font-family: var(--font-mono);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status {
    font-size: 11px;
    line-height: 1.3;
    padding: 2px 6px;
    border-radius: 5px;
    background: var(--fill);
    color: var(--ink-3);
    white-space: nowrap;
  }

  .status.on {
    background: var(--success-tint);
    color: var(--success);
  }

  .ops {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .ops button {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    width: 24px;
    height: 24px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    cursor: pointer;
    padding: 0;
  }

  .ops button:hover { background: color-mix(in srgb, var(--ink) 6%, transparent); color: var(--ink-2); }
  .ops button.danger:hover { color: var(--red); }
  .ops button:disabled { opacity: 0.3; cursor: default; background: transparent; }

  .rename {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: 1 1 auto;
    min-width: 0;
  }

  .rename input {
    flex: 1 1 auto;
    min-width: 0;
    height: 26px;
    border: 0.5px solid var(--hairline);
    border-radius: 6px;
    background: var(--control);
    font: inherit;
    font-size: 12px;
    padding: 0 7px;
    color: var(--ink);
  }

  .mini {
    appearance: none;
    font: inherit;
    font-size: 11.5px;
    height: 24px;
    padding: 0 9px;
    border-radius: 6px;
    border: 0.5px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    cursor: pointer;
    white-space: nowrap;
  }

  .mini.primary {
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }

  .mini.danger {
    border: 0;
    background: var(--danger-fill);
    color: var(--on-accent);
    font-weight: 600;
  }

  .confirm {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 9px;
    border-radius: 8px;
    border: 0.5px solid color-mix(in srgb, var(--danger) 32%, var(--hairline));
    background: var(--danger-tint);
    font-size: 11.5px;
    line-height: 1.4;
    color: var(--danger);
  }

  .confirm span { flex: 1 1 auto; min-width: 0; }
</style>
