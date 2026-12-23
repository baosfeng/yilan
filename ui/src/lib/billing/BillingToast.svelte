<script lang="ts">
  /// 额度域轻提示：面板视图用 ph-b-toast（hidden 切换），二级视图用 bt-toast（.show 过渡）。
  let {
    variant = "billing",
    text = null,
    anchorId = undefined,
  }: { variant?: "panel" | "billing"; text?: string | null; anchorId?: string } = $props();
</script>

{#if variant === "panel"}
  <div class="ph-b-toast" role="status" aria-live="polite" hidden={!text} data-od-id={anchorId}>{text ?? ""}</div>
{:else}
  <div class="bt-toast" class:show={!!text} role="status" aria-live="polite" data-od-id={anchorId}>{text ?? ""}</div>
{/if}
