<script lang="ts">
  import type { BackupNotice } from "./types";

  /// 导出 / 导入的结果条：常驻显示路径，带「在访达中显示」（别让用户自己找路径）。

  let {
    notice,
    onreveal,
    ondismiss,
  }: { notice: BackupNotice; onreveal: () => void; ondismiss: () => void } = $props();
</script>

<div class="backupbar" class:failed={!notice.ok} data-testid="backup-bar">
  <span class="tag">{notice.kind === "export" ? "已导出" : "已导入"}</span>
  <span class="text" title={notice.text}>{notice.text}</span>
  {#if notice.path}
    <button type="button" class="reveal" onclick={onreveal} title={notice.path}>在访达中显示</button>
  {/if}
  <button type="button" class="dismiss" aria-label="关闭提示" onclick={ondismiss}>×</button>
</div>

<style>
  .backupbar {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 7px;
    min-height: 28px;
    margin: 0 12px 6px;
    padding: 0 10px;
    border: 1px solid color-mix(in srgb, var(--success) 24%, var(--hairline));
    border-radius: 8px;
    background: var(--success-tint);
    color: var(--ink-2);
    font-size: 11.5px;
  }

  .backupbar.failed {
    border-color: color-mix(in srgb, var(--danger) 30%, var(--hairline));
    background: var(--danger-tint);
  }

  .tag {
    flex: 0 0 auto;
    font-weight: 600;
    color: var(--success);
  }

  .failed .tag { color: var(--danger); }

  .text {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-3);
  }

  .reveal {
    flex: 0 0 auto;
    height: 22px;
    border: 1px solid color-mix(in srgb, var(--accent) 34%, var(--hairline));
    background: var(--control);
    color: var(--accent-ink);
    font: inherit;
    font-size: 11px;
    line-height: 20px;
    padding: 0 8px;
    border-radius: 999px;
    cursor: pointer;
  }

  .reveal:hover { border-color: color-mix(in srgb, var(--accent) 60%, var(--hairline)); }

  .dismiss {
    flex: 0 0 auto;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 14px;
    line-height: 1;
    padding: 0 2px;
    cursor: pointer;
  }

  .dismiss:hover { color: var(--ink); }
</style>
