<script lang="ts">
  import type { ProcessDetail as ProcessDetailData, ProcessTreeNode } from "../types";
  import { href, navigate, route } from "../router.svelte";
  import DetailShell from "./DetailShell.svelte";
  import ProcessDetail from "./ProcessDetail.svelte";
  import { systemProcessDetail, systemProcessTree } from "./api";

  /// 独立进程详情页（原型 system/09-process-detail.html）：?tab=system&detail=process-detail[&pid=<pid>]；返回进程树。
  /// 三态（正常 / 读取中 / 已退出）由真实 system_process_detail 决定；原型里的状态切换演示件不进产品。
  /// 路由映射不带 pid 时从进程树取一个默认进程（优先 Google Chrome，其次首个非根子进程），保证深链有内容。
  function findDefaultPid(nodes: ProcessTreeNode[]): number | null {
    const flat: ProcessTreeNode[] = [];
    const walk = (list: ProcessTreeNode[]) => {
      for (const node of list) {
        flat.push(node);
        walk(node.children);
      }
    };
    walk(nodes);
    const chrome = flat.find((node) => node.name === "Google Chrome" || node.name.startsWith("Google Chrome Helper"));
    if (chrome) return chrome.pid;
    const child = flat.find((node) => node.ppid !== 0 && node.children.length > 0) ?? flat.find((node) => node.ppid !== 0) ?? flat[0];
    return child?.pid ?? null;
  }

  const pidParam = $derived(route.params.pid ?? "");
  const explicitPid = $derived(/^\d+$/.test(pidParam) ? Number(pidParam) : null);
  let fallbackPid = $state<number | null>(null);
  let resolving = $state(false);
  const target = $derived(explicitPid ?? fallbackPid);

  let detail = $state<ProcessDetailData | null>(null);
  let loading = $state(false);
  let exited = $state(false);
  let error = $state<string | null>(null);
  let seq = 0;

  $effect(() => {
    if (explicitPid !== null || fallbackPid !== null) return;
    let alive = true;
    resolving = true;
    systemProcessTree()
      .then((nodes) => {
        if (!alive) return;
        fallbackPid = findDefaultPid(nodes);
        resolving = false;
      })
      .catch(() => {
        if (alive) resolving = false;
      });
    return () => {
      alive = false;
    };
  });

  $effect(() => {
    const pid = target;
    const mine = ++seq;
    detail = null;
    error = null;
    exited = false;
    if (pid === null) {
      loading = false;
      return;
    }
    loading = true;
    systemProcessDetail(pid)
      .then((next) => {
        if (mine !== seq) return;
        if (next === null) exited = true;
        else detail = next;
      })
      .catch((err) => {
        if (mine !== seq) return;
        error = `进程详情读取失败：${err instanceof Error ? err.message : String(err)}`;
      })
      .finally(() => {
        if (mine === seq) loading = false;
      });
  });

  function back() {
    navigate("system", { detail: "process-tree" });
  }
</script>

<DetailShell title="进程详情" subtitle={target !== null ? `pid ${target}` : "—"} backLabel="进程树" backDetail="process-tree" dataView="system/process-detail" anchorPrefix="pd">
  <p class="sys-note" data-od-id="pd-note">入口：<b>压力详情 → 进程树 → 点击进程行</b>；在树卡片内显示，选中行高亮，点击 × 关闭。</p>
  <section class="sys-card" aria-label="进程详情" data-od-id="pd-card">
    {#if target === null && !resolving}
      <p class="sys-proc-empty">未选择进程 —</p>
    {:else}
      <ProcessDetail
        {detail}
        pid={target}
        loading={loading || resolving}
        {exited}
        {error}
        closeHref={href("system", { detail: "process-tree" })}
        onCloseNavigate={back}
        detailAnchors
      />
    {/if}
  </section>
</DetailShell>
