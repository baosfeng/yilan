<script lang="ts">
  import { procIconSvg, procMeta } from "./processMeta";

  /// 进程 / 应用 logo：列表与树 20px；详情头 / 面包屑走 rd-appicon--lg / --crumb。
  let {
    name,
    large = false,
    crumb = false,
    class: className = "",
  }: { name: string; large?: boolean; crumb?: boolean; class?: string } = $props();

  const icon = $derived(procMeta(name).icon);
</script>

<span class="rd-appicon{className ? ` ${className}` : ""}{large ? " rd-appicon--lg" : ""}{crumb ? " rd-appicon--crumb" : ""}" aria-hidden="true">{@html procIconSvg(icon)}</span>
