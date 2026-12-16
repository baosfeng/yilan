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
    height: 24px;
    padding: 0 14px;
    border-top: 1px solid color-mix(in srgb, var(--green) 24%, var(--line));
    background: color-mix(in srgb, var(--green) 7%, transparent);
    color: var(--ink-2);
    font-size: 10px;
  }

  .backupbar.failed {
    border-top-color: color-mix(in srgb, var(--red) 30%, var(--line));
    background: color-mix(in srgb, var(--red) 7%, transparent);
  }

  .tag {
    flex: 0 0 auto;
    font-weight: 600;
    color: color-mix(in srgb, var(--green) 72%, var(--ink));
  }

  .failed .tag { color: color-mix(in srgb, var(--red) 78%, var(--ink)); }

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
    border: 1px solid color-mix(in srgb, var(--blue) 34%, var(--line));
    background: color-mix(in srgb, var(--blue) 6%, var(--card));
    color: color-mix(in srgb, var(--blue) 84%, var(--ink));
    font: inherit;
    font-size: 10px;
    line-height: 15px;
    padding: 0 8px;
    border-radius: 999px;
    cursor: pointer;
  }

  .reveal:hover { border-color: color-mix(in srgb, var(--blue) 60%, var(--line)); }

  .dismiss {
    flex: 0 0 auto;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 13px;
    line-height: 1;
    padding: 0 2px;
    cursor: pointer;
  }

  .dismiss:hover { color: var(--ink); }
</style>
