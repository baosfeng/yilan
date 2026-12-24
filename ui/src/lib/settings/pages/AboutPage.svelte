<script lang="ts">
  /// 关于：版本 / 构建号 / 项目地址、更新检查（GitHub Releases，只检查并引导下载）、迁移状态与备份恢复、退出。
  import Card from "../Card.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import { checkUpdate } from "../api";
  import { formatRelativeTime } from "../../format";
  import type { AboutInfo, Settings, UpdateCheckResult } from "../types";

  let {
    settings,
    about,
    migration,
    onRestore,
    onQuit,
    onChecked,
  }: {
    settings: Settings;
    about: AboutInfo | null;
    migration: { version: number; report: unknown; error?: string | null } | null;
    onRestore: () => Promise<void>;
    onQuit: () => Promise<void>;
    /// 真实检查成功后通知壳层写入 settings.update.lastCheckAt。
    onChecked: () => void;
  } = $props();

  let checking = $state(false);
  let checked = $state<UpdateCheckResult | null>(null);
  let checkError = $state("");

  async function check() {
    if (checking) return;
    checking = true;
    checkError = "";
    try {
      checked = await checkUpdate();
      onChecked();
    } catch (reason) {
      checkError = reason instanceof Error ? reason.message : String(reason);
    } finally {
      checking = false;
    }
  }

  function publishedAgo(iso: string): string {
    const ms = Date.parse(iso);
    return Number.isFinite(ms) ? `${formatRelativeTime(Math.floor(ms / 1000))}发布` : "—";
  }

  const notesPreview = $derived.by(() => {
    const notes = checked?.latest?.notes ?? "";
    const chars = Array.from(notes);
    const limit = 240;
    return chars.length > limit ? `${chars.slice(0, limit).join("")}…` : notes;
  });

  const checkHint = $derived.by(() => {
    if (checkError) return `检查失败：${checkError}`;
    if (checking) return "正在从 GitHub Releases 检查…";
    if (checked) {
      if (!checked.latest) return "更新源暂无已发布版本";
      if (checked.available) return `当前 v${checked.current} · 最新 v${checked.latest.version}`;
      return `当前 v${checked.current} 已是最新版本`;
    }
    const last = settings.update.lastCheckAt;
    return last > 0
      ? `从 GitHub Releases 检查最新版本 · 上次检查 ${formatRelativeTime(Math.floor(last / 1000))}`
      : "从 GitHub Releases 检查最新版本";
  });
</script>

<PageHeader title="关于" subtitle="版本信息与项目地址" />

<div class="set-stack">
  <Card title="应用">
    <Row title="版本"><span class="set-rowvalue">{about?.version ?? "—"}</span></Row>
    <Row title="构建号"><span class="set-rowvalue">{about?.build ?? "—"}</span></Row>
    <Row title="项目地址">
      {#if about?.repo}
        <a class="link" href={about.repo} target="_blank" rel="noreferrer">{about.repo.replace("https://github.com/", "github.com/")}</a>
      {:else}
        <span class="set-rowvalue">—</span>
      {/if}
    </Row>
    <Row title="设置文件版本"><span class="set-rowvalue">v{migration?.version ?? settings.version}</span></Row>
  </Card>

  <Card title="更新">
    {#if checked?.available && checked.latest}
      <Row title="发现新版本" hint={checkHint}>
        <a class="link" href={checked.latest.url} target="_blank" rel="noreferrer">前往下载</a>
        <button type="button" class="plain" disabled={checking} onclick={check}>
          {checking ? "检查中…" : "重新检查"}
        </button>
      </Row>
      {#if notesPreview}
        <Row title="更新说明" hint={notesPreview}>
          <span class="set-rowvalue">{publishedAgo(checked.latest.publishedAt)}</span>
        </Row>
      {/if}
    {:else}
      <Row title="检查更新" hint={checkHint}>
        {#if checked}
          <span class="set-rowvalue">{!checked.latest ? "暂无发布" : "已是最新"}</span>
        {/if}
        <button type="button" class="plain" disabled={checking} onclick={check}>
          {checking ? "检查中…" : checked || checkError ? "重新检查" : "检查更新"}
        </button>
      </Row>
    {/if}
  </Card>

  <Card title="迁移">
    <Row title="老版本偏好迁移">
      <span class="set-rowvalue">{settings.migration.legacyPreferences === "1" ? "已完成" : "未执行"}</span>
    </Row>
    <Row title="SQLite 设置表"><span class="set-rowvalue">{settings.migration.fromSqlite ? "已迁入" : "未迁入"}</span></Row>
    {#if migration?.error}
      <Row title="最近一次错误" hint={migration.error}><span class="set-rowvalue error">查看日志</span></Row>
    {/if}
    <Row title="从备份恢复" hint="读取上一版设置备份；失败时保持当前设置不变">
      <button type="button" class="plain" onclick={onRestore}>恢复备份</button>
    </Row>
  </Card>

  <Card title="退出" tone="danger">
    <Row title="退出一览" hint="托盘与采样一并停止">
      <button type="button" class="danger" onclick={onQuit}>退出应用</button>
    </Row>
  </Card>

  <p class="set-note">
    迁移失败不会阻止启动，错误信息会显示在上方。
  </p>
</div>

<style>
  .link { font-size: 12px; color: var(--accent-ink); text-decoration: none; }
  .link:hover { text-decoration: underline; }
  .plain,
  .danger {
    appearance: none;
    height: 26px;
    padding: 0 11px;
    border-radius: var(--r-control);
    border: 1px solid var(--hairline);
    background: var(--control);
    box-shadow: var(--control-highlight);
    font: inherit;
    font-size: 12px;
    color: var(--ink-2);
    cursor: pointer;
  }

  .plain:hover { color: var(--ink); border-color: var(--hairline-strong); }
  .plain:disabled { opacity: 0.45; cursor: default; }
  .danger { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 32%, transparent); }
  .error { color: var(--danger); }
</style>
