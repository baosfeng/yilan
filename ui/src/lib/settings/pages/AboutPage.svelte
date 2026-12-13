<script lang="ts">
  /// 关于：版本 / 构建号 / 项目地址、检查更新与自动安装（core 的 update 段）、迁移状态与备份恢复、退出。
  import Card from "../Card.svelte";
  import PageHeader from "../PageHeader.svelte";
  import Row from "../Row.svelte";
  import Switch from "../controls/Switch.svelte";
  import type { AboutInfo, DeepPartial, Settings } from "../types";

  let {
    settings,
    patch,
    about,
    migration,
    onCheckUpdate,
    onRestore,
    onQuit,
  }: {
    settings: Settings;
    patch: (value: DeepPartial<Settings>) => void;
    about: AboutInfo | null;
    migration: { version: number; report: unknown; error?: string | null } | null;
    onCheckUpdate: () => Promise<string>;
    onRestore: () => Promise<void>;
    onQuit: () => Promise<void>;
  } = $props();

  let updateState = $state("");

  const lastCheck = $derived(
    settings.update.lastCheckAt
      ? new Date(settings.update.lastCheckAt).toLocaleString("zh-CN", { hour12: false })
      : "从未检查",
  );

  async function check() {
    updateState = "检查中…";
    updateState = await onCheckUpdate();
  }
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
    <Row title="上次检查"><span class="set-rowvalue">{lastCheck}</span></Row>
    <Row title="检查更新" hint={updateState || "手动检查一次，不自动下载"}>
      <button type="button" class="plain" onclick={check} disabled={updateState === "检查中…"}>检查更新</button>
    </Row>
    <Row title="自动安装" hint="下载完成后静默安装，下次启动生效">
      <Switch
        checked={settings.update.autoInstall}
        label="自动安装更新"
        onchange={(value) => patch({ update: { autoInstall: value } })}
      />
    </Row>
  </Card>

  <Card title="迁移">
    <Row title="老版本偏好迁移">
      <span class="set-rowvalue">{settings.migration.legacyPreferences === "1" ? "已完成" : "未执行"}</span>
    </Row>
    <Row title="SQLite 设置表"><span class="set-rowvalue">{settings.migration.fromSqlite ? "已迁入" : "未迁入"}</span></Row>
    {#if migration?.error}
      <Row title="最近一次错误" hint={migration.error}><span class="set-rowvalue error">查看日志</span></Row>
    {/if}
    <Row title="从备份恢复" hint="读 settings.json.bak 上一版，失败不改内存">
      <button type="button" class="plain" onclick={onRestore}>恢复备份</button>
    </Row>
  </Card>

  <Card title="退出" tone="danger">
    <Row title="退出一览" hint="托盘与采样一并停止">
      <button type="button" class="danger" onclick={onQuit}>退出应用</button>
    </Row>
  </Card>

  <p class="set-note">
    迁移失败不阻断启动：只记一条可复制的错误串，设置页在此展示。项目按功能与契约重写，不复用 Swift 代码。
  </p>
</div>

<style>
  .link { font-size: 11.5px; color: var(--blue); text-decoration: none; }
  .link:hover { text-decoration: underline; }
  .plain,
  .danger {
    appearance: none;
    height: 22px;
    padding: 0 9px;
    border-radius: 6px;
    border: 1px solid var(--set-card-border);
    background: var(--set-card);
    font: inherit;
    font-size: 11px;
    color: var(--ink-2);
    cursor: pointer;
  }

  .plain:hover { color: var(--ink); }
  .plain:disabled { opacity: 0.45; cursor: default; }
  .danger { color: var(--red); border-color: color-mix(in srgb, var(--red) 32%, transparent); }
  .error { color: var(--red); }
</style>
