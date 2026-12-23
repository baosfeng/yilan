<script lang="ts">
  /// instances 页的一行（原型 bt-row）：启用开关 + 图标/名称/kind + 已配置状态 + 操作（重命名 / 凭据 / 清除 / 删除）。
  /// 改名与删除确认都是行内状态，不弹第二个层。
  import type { InstanceView } from "./types";
  import Icon from "./Icon.svelte";

  /// 默认实例 id 就是 kind；只有多实例（`kind::slug`）才把 slug 显示出来。
  function instanceSlug(id: string): string {
    const at = id.indexOf("::");
    return at < 0 ? "" : ` · ${id.slice(at + 2)}`;
  }

  let {
    item,
    ondetail,
    onenabled,
    onrename,
    oncredential,
    onclear,
    onremove,
  }: {
    item: InstanceView;
    ondetail: (item: InstanceView) => void;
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

  function confirmRemove(): void {
    onremove(item.id);
    confirming = false;
  }

  const stateNote = $derived(
    item.error_text ? " · 查询失败" : item.state === "stale" ? " · 旧数据" : "",
  );
  const isMulti = $derived(item.id.includes("::"));
</script>

{#if renaming}
  <div class="bt-row renaming" data-id={item.id}>
    <button type="button" class="bt-switch" class:on={item.enabled} role="switch" aria-checked={item.enabled} aria-label={`${item.title} ${item.enabled ? "已启用" : "已停用"}`} onclick={() => onenabled(item.id, !item.enabled)}><i></i></button>
    <span class="bt-sym"><Icon name={item.symbol} size={14} /></span>
    <div class="bt-rename">
      <input
        class="bt-rinput"
        type="text"
        bind:value={renameValue}
        aria-label="实例名称"
        maxlength="24"
        autocomplete="off"
        onkeydown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            commitRename();
          }
          if (event.key === "Escape") {
            event.stopPropagation();
            renaming = false;
          }
        }}
      />
      <button type="button" class="bt-mini primary" onclick={commitRename}>保存</button>
      <button type="button" class="bt-mini" onclick={() => (renaming = false)}>取消</button>
    </div>
  </div>
{:else}
  <div class="bt-row" class:dim={!item.enabled} data-testid="instance-row" data-id={item.id} data-instance={item.id} data-configured={item.configured}>
    <button
      type="button"
      class="bt-switch"
      class:on={item.enabled}
      role="switch"
      aria-checked={item.enabled}
      aria-label={`${item.title} ${item.enabled ? "已启用" : "已停用"}`}
      onclick={() => onenabled(item.id, !item.enabled)}
    ><i></i></button>
    <span class="bt-sym"><Icon name={item.symbol} size={14} /></span>
    <button
      type="button"
      class="bt-metabtn"
      data-act="detail"
      title={`查看 ${item.title} 详情`}
      aria-label={`查看 ${item.title} 详情`}
      onclick={() => ondetail(item)}
    >
      <span class="bt-meta">
        <span class="bt-name">{item.title}</span>
        <span class="bt-sub">{item.kind}{instanceSlug(item.id)}{stateNote}</span>
      </span>
      <Icon name="chevron-right" size={12} class="bt-opchev" />
    </button>
    <span class="bt-status" class:on={item.configured}>{item.configured ? "已配置" : "未配置"}</span>
    <div class="bt-ops">
      <button type="button" title="重命名" aria-label={`重命名 ${item.title}`} onclick={startRename}><Icon name="pencil" size={14} /></button>
      <button
        type="button"
        title={item.configured ? "替换凭据" : "配置凭据"}
        aria-label={`${item.configured ? "替换" : "配置"} ${item.title} 凭据`}
        onclick={() => oncredential(item.id)}
        data-testid="credential-open"
      ><Icon name="key" size={14} /></button>
      {#if item.configured}
        <button type="button" title="清除凭据" aria-label={`清除 ${item.title} 凭据`} onclick={() => onclear(item.id)}><Icon name="close" size={14} /></button>
      {/if}
      <button
        type="button"
        class="danger"
        title={isMulti ? "删除实例" : "默认实例不可删除"}
        aria-label={`删除 ${item.title}`}
        disabled={!isMulti}
        onclick={() => (confirming = true)}
      ><Icon name="trash" size={14} /></button>
    </div>
  </div>
{/if}

{#if confirming}
  <div class="bt-confirm" data-testid="instance-delete-confirm">
    <span>删除「{item.title}」？凭据与提醒状态一并删除，不可撤销。</span>
    <button type="button" class="bt-mini danger" onclick={confirmRemove}>删除</button>
    <button type="button" class="bt-mini" onclick={() => (confirming = false)}>取消</button>
  </div>
{/if}
