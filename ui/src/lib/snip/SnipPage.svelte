<script lang="ts">
  /** 截图历史/贴图管理已改为屏幕级浮层窗口（M21 原型 15/16）。
   *  面板内 `?tab=snip` 旧深链只保留入口兜底：打开对应浮层窗口。 */
  import { openSnipSheet } from "./api";

  let error = $state<string | null>(null);
  let busy = $state<"history" | "pin-manager" | null>(null);

  async function open(kind: "history" | "pin-manager") {
    error = null;
    busy = kind;
    try {
      await openSnipSheet(kind);
    } catch (cause) {
      error = String(cause);
    } finally {
      busy = null;
    }
  }
</script>

<div style="display:flex;flex-direction:column;gap:10px;padding:16px;">
  <div style="font-size:13px;font-weight:600;color:var(--ink);">截图</div>
  <div style="font-size:11.5px;line-height:1.6;color:var(--ink-3);">截图是屏幕级浮层：按热键在屏幕上框选、标注、OCR 或贴图。截图历史与贴图管理已改为独立浮层窗口。</div>
  <div style="display:flex;gap:8px;flex-wrap:wrap;">
    <button type="button" class="btn primary" disabled={busy !== null} onclick={() => void open("history")}>{busy === "history" ? "打开中…" : "打开截图历史"}</button>
    <button type="button" class="btn" disabled={busy !== null} onclick={() => void open("pin-manager")}>{busy === "pin-manager" ? "打开中…" : "打开贴图管理"}</button>
  </div>
  {#if error}<div role="alert" style="font-size:11.5px;color:var(--danger);">打开失败：{error}</div>{/if}
</div>
