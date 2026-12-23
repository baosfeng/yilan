<script lang="ts">
  import DetailShell from "./DetailShell.svelte";
  import ProcessTree from "./ProcessTree.svelte";

  /// 独立进程树页（原型 system/07-process-tree.html）：?tab=system&detail=process-tree；返回压力详情。
  let total = $state<number | null>(null);

  /// 独立进程树页的原型锚点（原型 07 的 pt-*）。
  const TREE_ANCHORS = {
    toolbar: "pt-toolbar",
    search: "pt-search",
    refresh: "pt-refresh",
    error: "pt-error",
    loading: "pt-loading",
    tree: "pt-tree",
    empty: "pt-empty",
    detail: "pt-pd",
  };
</script>

<DetailShell title="进程树" subtitle={total !== null ? `${total} 节点` : "—"} backLabel="压力详情" backDetail="pressure" dataView="system/process-tree" anchorPrefix="pt">
  <p class="sys-note" data-od-id="pt-note">入口：<b>系统 → 压力 → 进程树</b>（压力详情内嵌卡片）。默认折叠，点箭头展开子进程，点进程行看详情；搜索时自动展开命中分支。</p>
  <section class="sys-card" aria-label="进程树" data-od-id="pt-card">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot blue"></i>进程树</span>
      <span class="sys-meta">默认折叠 · 点进程看详情</span>
    </div>
    <ProcessTree showCount={false} autoSelect anchors={TREE_ANCHORS} onTotal={(count) => (total = count)} />
  </section>
  <p class="sys-note" data-od-id="pt-foot-note">搜索支持<b>中文名</b>、<b>英文名</b>、<b>别名</b>与 <b>PID</b>；命中分支自动展开，不存在时显示空态；点进程行查看详情，点名称打开完整详情页。</p>
</DetailShell>
