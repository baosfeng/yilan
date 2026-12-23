<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  /// 样式只落一份：直接复用原型域 CSS（壳层与 tokens 由 App.svelte 导入）。
  import "../../../../.open-design/redesign/src/domains/panel.css";
  import "../../../../.open-design/redesign/src/domains/panel-token.css";
  import "../../../../.open-design/redesign/src/domains/token.css";
  import { route } from "../router.svelte";
  import type {
    TokenBucketDetail,
    TokenCacheDetail,
    TokenDimension,
    TokenRange,
    TokenSnapshot,
    TokenStatus,
  } from "./types";
  import * as api from "./api";
  import { isMockMode } from "../mock";
  import { tokenSettingsGet, tokenSettingsPatch } from "../settings/token_api";
  import { normalizeSourceFilter } from "./sourceFilter";
  import {
    backNav,
    normalizeDimension,
    normalizeRange,
    parseBucketIndex,
    parseFrom,
    resolveView,
  } from "./routes";
  import { navigateToken } from "./links";
  import { statusModel } from "./viewModel";
  import OverviewScreen from "./OverviewScreen.svelte";
  import DistroScreen from "./DistroScreen.svelte";
  import CacheDetail from "./detail/CacheDetail.svelte";
  import BucketDetail from "./detail/BucketDetail.svelte";
  import HourlyDetail from "./detail/HourlyDetail.svelte";
  import TrendDetail from "./detail/TrendDetail.svelte";

  /// 视图状态由统一路由驱动（docs/46 §2）：?tab=token&detail=cache|bucket|hourly|trend|distro。
  const view = $derived(resolveView(route.detail, route.params.screen));
  const range = $derived(normalizeRange(route.params.range));
  const dimension = $derived(normalizeDimension(route.params.dim));
  const from = $derived(parseFrom(route.params.from));
  const rawSource = $derived(route.params.source);

  /// 来源筛选：URL 显式 ?source= 优先（非法回 all）；缺省时用 settings.token.selectedSource。
  let persistedSource = $state<string | null>(null);
  let settingsTried = $state(false);
  const source = $derived(rawSource != null ? normalizeSourceFilter(rawSource) : (persistedSource ?? "all"));
  const sourceReady = $derived(rawSource != null || settingsTried);

  let snapshot = $state<TokenSnapshot | null>(null);
  let status = $state<TokenStatus | null>(null);
  let failure = $state<string | null>(null);
  let statusFailure = $state<string | null>(null);
  let settingsWarning = $state<string | null>(null);
  let loading = $state(true);
  let refreshing = $state(false);
  let refreshed = $state(false);
  let cacheDetail = $state<TokenCacheDetail | null>(null);
  let cacheError = $state<string | null>(null);
  let bucketDetail = $state<TokenBucketDetail | null>(null);
  let bucketError = $state<string | null>(null);

  let loadSeq = 0;
  let cacheSeq = 0;
  let bucketSeq = 0;
  let lastSnapshotKey = "";
  let lastCacheKey = "";
  let lastBucketKey = "";
  let flashTimer: ReturnType<typeof setTimeout> | undefined;

  const series = $derived(snapshot?.series ?? []);
  /// 桶 / 天索引（0-based）：今日默认 15 时，其它范围默认最新一桶（原型默认）。
  const bucketIndex = $derived(parseBucketIndex(route.params.bucket, series.length, range));
  const dayIndex = $derived(parseBucketIndex(route.params.day, series.length, range));
  const statusView = $derived(statusModel(status, statusFailure));

  function errorText(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
  }

  async function loadSnapshot(r: TokenRange, d: TokenDimension, s: string): Promise<void> {
    const seq = ++loadSeq;
    loading = true;
    try {
      const snap = await api.tokenSnapshot(r, d, s);
      if (seq !== loadSeq) return;
      snapshot = snap;
      failure = null;
    } catch (error) {
      if (seq !== loadSeq) return;
      snapshot = null;
      failure = errorText(error);
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  async function loadStatus(): Promise<void> {
    try {
      status = await api.tokenStatus();
      statusFailure = null;
    } catch (error) {
      status = null;
      statusFailure = errorText(error);
    }
  }

  async function loadCache(r: TokenRange, s: string, key: string): Promise<void> {
    const seq = ++cacheSeq;
    cacheError = null;
    cacheDetail = null;
    try {
      const detail = await api.tokenDetail("cache", r, 0, s);
      if (seq !== cacheSeq) return;
      if (detail.kind === "cache") cacheDetail = detail;
      else cacheError = "明细类型不匹配";
    } catch (error) {
      if (seq !== cacheSeq) return;
      cacheDetail = null;
      cacheError = errorText(error);
    }
    void key;
  }

  async function loadBucket(r: TokenRange, startMs: number, s: string, key: string): Promise<void> {
    const seq = ++bucketSeq;
    bucketError = null;
    bucketDetail = null;
    try {
      const detail = await api.tokenDetail("bucket", r, startMs, s);
      if (seq !== bucketSeq) return;
      if (detail.kind === "bucket") bucketDetail = detail;
      else bucketError = "明细类型不匹配";
    } catch (error) {
      if (seq !== bucketSeq) return;
      bucketDetail = null;
      bucketError = errorText(error);
    }
    void key;
  }

  /// 快照：按 URL 的 range / dimension / source 加载（来源缩放由真实后端按 source 过滤）。
  $effect(() => {
    if (!sourceReady) return;
    const key = `${range}|${dimension}|${source}`;
    if (key === lastSnapshotKey) return;
    lastSnapshotKey = key;
    void loadSnapshot(range, dimension, source);
  });

  /// 二级页详情：cache / bucket 走 token_detail；hourly / trend 由快照的真实桶序列派生。
  $effect(() => {
    if (view !== "cache" && view !== "bucket") {
      cacheSeq += 1;
      bucketSeq += 1;
      cacheDetail = null;
      cacheError = null;
      bucketDetail = null;
      bucketError = null;
      lastCacheKey = "";
      lastBucketKey = "";
      return;
    }
    if (view === "cache") {
      const key = `${range}|${source}`;
      if (key === lastCacheKey) return;
      lastCacheKey = key;
      void loadCache(range, source, key);
      return;
    }
    if (snapshot == null) {
      bucketSeq += 1;
      bucketDetail = null;
      bucketError = null;
      lastBucketKey = "";
      return;
    }
    const startMs = series[bucketIndex]?.start_ms ?? 0;
    const key = `${range}|${source}|${startMs}|${snapshot.generated_ms}`;
    if (key === lastBucketKey) return;
    lastBucketKey = key;
    void loadBucket(range, startMs, source, key);
  });

  async function initSettings(): Promise<void> {
    try {
      const settings = await tokenSettingsGet();
      persistedSource = normalizeSourceFilter(settings.token?.selectedSource);
      settingsWarning = null;
    } catch (error) {
      console.warn("读取 Token 来源筛选设置失败", error);
      settingsWarning = `读取来源筛选设置失败：${errorText(error)}`;
    } finally {
      settingsTried = true;
    }
  }

  async function persistSource(next: string): Promise<void> {
    try {
      await tokenSettingsPatch({ token: { selectedSource: next } });
      settingsWarning = null;
    } catch (error) {
      console.warn("保存 Token 来源筛选设置失败", error);
      settingsWarning = `来源筛选保存失败：${errorText(error)}`;
    }
  }

  async function refresh(): Promise<void> {
    if (refreshing) return;
    refreshing = true;
    refreshed = false;
    try {
      status = await api.tokenRefresh();
      statusFailure = null;
    } catch (error) {
      statusFailure = errorText(error);
    }
    await loadSnapshot(range, dimension, source);
    if (view === "cache") {
      lastCacheKey = `${range}|${source}`;
      await loadCache(range, source, lastCacheKey);
    }
    refreshing = false;
    if (failure == null) {
      refreshed = true;
      if (flashTimer) clearTimeout(flashTimer);
      flashTimer = setTimeout(() => {
        refreshed = false;
        flashTimer = undefined;
      }, 1800);
    }
  }

  function setRange(next: TokenRange): void {
    const value = normalizeRange(next);
    if (value === range) return;
    navigateToken({ view, range: value, source, dim: view === "distro" ? dimension : undefined });
  }

  function setSource(next: string): void {
    const normalized = normalizeSourceFilter(next);
    persistedSource = normalized;
    navigateToken({ view, range, source: normalized, dim: view === "distro" ? dimension : undefined });
    void persistSource(normalized);
  }

  function setDimension(next: TokenDimension): void {
    navigateToken({ view: "distro", range, source, dim: next });
  }

  function retry(): void {
    if (snapshot == null) {
      lastSnapshotKey = "";
      void loadSnapshot(range, dimension, source);
    }
    if (view === "cache" && cacheError != null) {
      lastCacheKey = `${range}|${source}`;
      void loadCache(range, source, lastCacheKey);
    }
    if (view === "bucket" && snapshot != null && bucketError != null) {
      const startMs = series[bucketIndex]?.start_ms ?? 0;
      lastBucketKey = `${range}|${source}|${startMs}|${snapshot.generated_ms}`;
      void loadBucket(range, startMs, source, lastBucketKey);
    }
  }

  function isEditableTarget(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false;
    if (target.isContentEditable) return true;
    const tag = target.tagName;
    return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
  }

  /// 主屏再按 Esc 收起面板（DEV 浏览器退化为失焦）；与旧生产口径一致。
  async function closePanel(): Promise<void> {
    if (isMockMode) {
      (document.activeElement as HTMLElement | null)?.blur();
      return;
    }
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().hide();
  }

  function currentIndex(): number {
    if (view === "trend") return dayIndex;
    if (view === "bucket" || view === "hourly") return bucketIndex;
    return 0;
  }

  function stepDetail(dir: number): void {
    if (!series.length) return;
    if (view === "trend") {
      const next = (dayIndex + dir + series.length) % series.length;
      navigateToken({ view: "trend", range, source, day: next });
    } else if (view === "hourly" || view === "bucket") {
      const next = (bucketIndex + dir + series.length) % series.length;
      navigateToken({ view, range, source, bucket: next, from: view === "bucket" ? from : undefined });
    }
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.defaultPrevented || isEditableTarget(event.target)) return;
    if (event.key === "Escape") {
      if (view === "overview") {
        void closePanel();
        return;
      }
      event.preventDefault();
      navigateToken(backNav({ view, range, source, from }, currentIndex()));
      return;
    }
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      if (view !== "bucket" && view !== "hourly" && view !== "trend") return;
      event.preventDefault();
      stepDetail(event.key === "ArrowLeft" ? -1 : 1);
    }
  }

  onMount(() => {
    void initSettings();
    void loadStatus();
    if (isMockMode) {
      return () => {
        if (flashTimer) clearTimeout(flashTimer);
      };
    }
    let disposed = false;
    let stop: (() => void) | undefined;
    listen<TokenStatus>("yilan://token-updated", (event) => {
      status = event.payload;
      statusFailure = null;
      void loadSnapshot(range, dimension, source);
      if (view === "cache") {
        lastCacheKey = `${range}|${source}`;
        void loadCache(range, source, lastCacheKey);
      }
    })
      .then((unlisten) => (disposed ? unlisten() : (stop = unlisten)))
      .catch((reason) => console.warn("订阅 Token 更新失败：", reason));
    return () => {
      disposed = true;
      stop?.();
      if (flashTimer) clearTimeout(flashTimer);
    };
  });

  const cacheShownError = $derived(cacheError);
  const cacheShownLoading = $derived(cacheDetail == null && cacheError == null);
  const bucketShownError = $derived(bucketError ?? (snapshot == null ? failure : null));
  const bucketShownLoading = $derived(bucketDetail == null && bucketShownError == null);
  const seriesError = $derived(snapshot == null ? failure : null);
  const seriesLoading = $derived(snapshot == null && failure == null);
</script>

<svelte:window onkeydown={onKeydown} />

{#if view === "overview"}
  <OverviewScreen
    {snapshot}
    {range}
    {source}
    {loading}
    {failure}
    {refreshing}
    {refreshed}
    status={statusView}
    warning={settingsWarning}
    onRefresh={() => void refresh()}
    onRetry={retry}
    onRange={setRange}
    onSource={setSource}
  />
{:else if view === "distro"}
  <DistroScreen
    {snapshot}
    {range}
    {source}
    {dimension}
    {loading}
    {failure}
    {refreshing}
    {refreshed}
    status={statusView}
    warning={settingsWarning}
    onRefresh={() => void refresh()}
    onRetry={retry}
    onRange={setRange}
    onSource={setSource}
    onDimension={setDimension}
  />
{:else if view === "cache"}
  <CacheDetail
    detail={cacheDetail}
    loading={cacheShownLoading}
    error={cacheShownError}
    {range}
    {source}
    onRetry={retry}
  />
{:else if view === "bucket"}
  <BucketDetail
    detail={bucketDetail}
    loading={bucketShownLoading}
    error={bucketShownError}
    {range}
    {source}
    index={bucketIndex}
    count={series.length}
    {from}
    onRetry={retry}
  />
{:else if view === "hourly"}
  <HourlyDetail
    {snapshot}
    loading={seriesLoading}
    error={seriesError}
    {range}
    {source}
    index={bucketIndex}
    onRetry={retry}
  />
{:else}
  <TrendDetail
    {snapshot}
    loading={seriesLoading}
    error={seriesError}
    {range}
    {source}
    index={dayIndex}
    onRetry={retry}
  />
{/if}
