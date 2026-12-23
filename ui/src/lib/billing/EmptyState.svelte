<script lang="ts">
  /// 额度空态 / 未配置 / 已停用（原型 panel--billing-empty）：文案按真实快照推导。
  import type { BillingSnapshot } from "./types";
  import { emptyPresentation } from "./view-model";
  import BillingLink from "./BillingLink.svelte";

  let { snapshot }: { snapshot: BillingSnapshot | null } = $props();
  const copy = $derived(emptyPresentation(snapshot));
</script>

<div class="ph-b-band" style="cursor:default" data-od-id="be-band">
  <span class="line"><span data-empty-band>{copy.band}</span></span>
</div>
<section class="ph-b-emptywrap" aria-live="polite" data-od-id="be-emptywrap">
  <div class="ph-b-emptycard" data-od-id="be-emptycard">
    <span class="ph-b-emptyico" aria-hidden="true" data-od-id="be-emptyico">
      <svg viewBox="0 0 16 16"><path d="M8 1.8 13 3.6v4c0 3.1-2 5.6-5 6.6-3-1-5-3.5-5-6.6v-4z"/><path d="m5.8 8 1.6 1.6 2.8-3"/></svg>
    </span>
    <p class="ph-b-emptytitle" data-empty-title data-od-id="be-emptytitle">{copy.title}</p>
    <p class="ph-b-emptyhint" data-empty-hint data-od-id="be-emptyhint">{copy.hint}</p>
    <BillingLink to="instances" class="ph-btn primary ph-b-emptybtn" anchorId="be-emptybtn">{copy.button}</BillingLink>
  </div>
</section>
<p class="ph-b-emptyfoot" data-od-id="be-emptyfoot">凭据只存本机：额度凭据以 <code>enc:v1</code>（AES-256-GCM）加密保存在 SQLite；拿不到的数据显示「—」，不隐藏整块也不塞假 0。</p>
