<script lang="ts">
  /** 贴图管理浮层（原型 16-pin-manager）：模板/类名沿用 .rd-snip 原型域。 */
  import { onMount } from "svelte";
  import { closeSnipSheet, type PinContent, type PinView } from "./api";
  import * as backend from "./page_api";
  import { pinTypeLabel } from "./page";
  import { beginSnip } from "./api";
  import { isMockMode } from "../mock";
  import { mockDesktopImage } from "./devmock";

  interface Props {
    demo?: boolean;
  }
  let { demo = false }: Props = $props();
  /** 原型 16-pin-manager 锚点（仅 dev demo 输出）。 */
  const A = $derived(
    demo
      ? { root: "pmg-root", desk: "pmg-desk", veil: "pmg-veil", win: "pmg-win", head: "pmg-head", body: "pmg-body", foot: "pmg-foot", reopen: "pmg-reopen", toast: "pmg-toast" }
      : null,
  );

  let pins = $state<PinView[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let toast = $state("");
  let toastTimer: ReturnType<typeof setTimeout> | undefined;

  function notify(message: string) {
    toast = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = ""), 3000);
  }

  const hiddenCount = $derived(pins.filter((pin) => pin.hidden).length);
  const visibleCount = $derived(pins.length - hiddenCount);

  async function refresh() {
    try {
      pins = await backend.fetchPins();
    } catch (cause) {
      notify(`刷新贴图失败：${String(cause)}`);
    }
  }

  async function load() {
    loading = true;
    error = null;
    try {
      pins = await backend.fetchPins();
    } catch (cause) {
      error = String(cause);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
    return () => {
      if (toastTimer) clearTimeout(toastTimer);
    };
  });

  function contentKind(content?: PinContent): string {
    return content?.kind ?? "image";
  }

  function glyph(kind: string): string {
    if (kind === "color") return "M12 4.5a7.5 7.5 0 1 0 0 15 7.5 7.5 0 0 0 0-15z";
    if (kind === "text") return "M5 6h14M12 6v12M8.5 18h7";
    if (kind === "file") return "M7 3h7l4 4v14H7zM14 3v4h4";
    return "M3 5h18v14H3zM4 16l5-5 3.6 3.4 3-3.2L20 15";
  }

  function alphaText(alpha: number): string {
    return `${Math.round(alpha * 100)}%`;
  }

  function kindName(content?: PinContent): string {
    return pinTypeLabel(content ?? { kind: "image" });
  }

  async function act(pin: PinView, action: string) {
    if (busy) return;
    busy = true;
    try {
      const ok = await backend.pinAction(pin.id, action);
      await refresh();
      const message = action === "focus" ? `已恢复显示贴图 #${pin.id}` : action === "clickThrough" ? (pin.clickThrough ? `已关闭贴图 #${pin.id} 的点击穿透` : `已开启贴图 #${pin.id} 的点击穿透`) : `已关闭贴图 #${pin.id}`;
      notify(ok ? message : "贴图操作失败（可能已关闭）");
    } catch (cause) {
      notify(`贴图操作失败：${String(cause)}`);
    } finally {
      busy = false;
    }
  }

  async function allPins(hide: boolean) {
    if (busy) return;
    busy = true;
    try {
      if (hide) await backend.hideAllPins();
      else await backend.restorePins();
      await refresh();
      notify(hide ? "已隐藏全部贴图，可点「恢复显示」找回" : "已恢复显示全部贴图");
    } catch (cause) {
      notify(`操作失败：${String(cause)}`);
    } finally {
      busy = false;
    }
  }

  async function closeSheet() {
    if (demo) return;
    try {
      await closeSnipSheet("pin-manager");
    } catch (cause) {
      console.warn("关闭贴图管理浮层失败", cause);
    }
  }

  async function captureNew() {
    if (isMockMode) {
      notify("按 ⌃⇧S 开始框选区域，截图后可点工具条「贴纸」或 OCR「贴图结果」");
      return;
    }
    try {
      await beginSnip(0, "region");
    } catch (cause) {
      notify(`截取区域启动失败：${String(cause)}`);
    }
  }
</script>

<svelte:window onkeydown={(event) => { if (event.key === "Escape") void closeSheet(); }} />

<div class={`rd rd-snip snip-free ${demo ? "" : "snip-sheet-live"}`} data-od-id={A?.root}>
  {#if demo}
    <div class="snip-desk" data-od-id={A?.desk} aria-hidden="true">
      <img class="snip-backdrop" src={mockDesktopImage()} alt="" />
    </div>
    <div class="sheet-veil" data-veil data-od-id={A?.veil}></div>
  {/if}
  <div class="pm-win" role="dialog" aria-label="贴图管理" data-od-id={A?.win}>
    <header class="sheet-head" data-od-id={A?.head}>
      <div class="sheet-title">
        <h2>贴图管理</h2>
        <span class="sheet-sub">{hiddenCount} 张已隐藏 · {pins.length} 张总计</span>
      </div>
      <span class="sheet-pill accent">{visibleCount} / {pins.length} 张在屏</span>
      <span class="sheet-spring"></span>
      <div class="pm-head-actions">
        <button type="button" class="btn" disabled={busy || pins.length === 0} onclick={() => void allPins(true)}>全部隐藏</button>
        <button type="button" class="btn" disabled={busy || pins.length === 0} onclick={() => void allPins(false)}>恢复显示</button>
      </div>
      <button type="button" class="sheet-close" aria-label="关闭贴图管理" onclick={() => void closeSheet()}>×</button>
    </header>
    <div class="pm-body" data-od-id={A?.body}>
      {#if loading}
        <div class="pm-empty"><div class="et">正在读取贴图…</div></div>
      {:else if error}
        <div class="pm-empty">
          <div class="et">贴图读取失败</div>
          <p class="ec">{error}</p>
          <button type="button" class="btn soft" onclick={() => void load()}>重试</button>
        </div>
      {:else if pins.length === 0}
        <div class="pm-empty">
          <span class="ei">
            <svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="2.5" /><path d="m4 16 5-5 3.6 3.4 3-3.2L20 15" /></svg>
          </span>
          <div class="et">没有贴图</div>
          <p class="ec">截图后点工具条的「贴图」，或在剪贴板弹出条点「贴到屏幕」（文本 / 图片 / 文件 / 颜色），贴图会悬浮在屏幕上，这里可统一显隐与关闭。</p>
          <button type="button" class="btn soft" onclick={() => void captureNew()}>去截一张（⌃⇧S）</button>
        </div>
      {:else}
        <ul class="pm-list">
          {#each pins as pin (pin.id)}
            {@const kind = contentKind(pin.content)}
            <li class={`pm-rowm${pin.hidden ? " is-hidden" : ""}`}>
              <span class="pm-id">#{pin.id}</span>
              <span class={`pm-glyph ${kind === "image" ? "" : kind}`} style={kind === "color" ? "background:#0a84ff;border-color:transparent;color:#fff" : ""}>
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d={glyph(kind)} />
                  {#if kind === "image"}
                    <circle cx="8.4" cy="9.4" r="1.4" />
                  {:else if kind === "color"}
                    <circle cx="12" cy="10" r="2.4" fill="currentColor" stroke="none" />
                  {/if}
                </svg>
              </span>
              <div class="pm-main">
                <div class="pm-top">
                  <span class="pm-name">{kindName(pin.content)}</span>
                  {#if pin.group}<span class="tag">{pin.group}</span>{/if}
                  {#if pin.clickThrough}<span class="tag anno">点击穿透</span>{/if}
                  {#if pin.hidden}<span class="tag warn">已隐藏</span>{/if}
                </div>
                <div class="pm-sub">
                  <span class="mono">{Math.round(pin.w)} × {Math.round(pin.h)} pt</span>
                  <span>x {Math.round(pin.x)} · y {Math.round(pin.y)}</span>
                  <span>透明度 {alphaText(pin.alpha)}</span>
                </div>
              </div>
              <span class="pm-actions">
                <button type="button" class="btn" disabled={busy} onclick={() => void act(pin, "focus")}>显示</button>
                <button type="button" class="btn" aria-pressed={pin.clickThrough} disabled={busy} onclick={() => void act(pin, "clickThrough")}>穿透</button>
                <button type="button" class="btn quiet" disabled={busy} onclick={() => void act(pin, "close")}>关闭</button>
              </span>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
    <footer class="sheet-foot" data-od-id={A?.foot}>
      <span><code>右键贴图</code> 点击穿透 · <code>⌃⇧V</code> 找回穿透贴图</span>
      <span>入口：截图历史浮层 · 托盘菜单</span>
    </footer>
  </div>
  {#if A?.reopen}
    <button type="button" class="snip-chip" hidden data-od-id={A.reopen} style="position:absolute;z-index:62;left:50%;top:50%;transform:translate(-50%,-50%);border:0">从截图历史浮层重新打开「贴图管理」</button>
  {/if}
  <div class="snip-toast top" class:show={toast !== ""} role="status" aria-live="polite" data-od-id={A?.toast}>{toast}</div>
</div>
