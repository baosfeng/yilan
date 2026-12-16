/// Token 命令边界：页面只调这一层；DEV 走 mock，Tauri 里走 invoke。
/// 后端并行开发中：invoke 失败（命令缺失 / 数据源不可用）自动回落 mock，页面不崩。
import { invoke } from "@tauri-apps/api/core";
import { isMockMode } from "../mock";
import type {
  TokenDetail,
  TokenDetailKind,
  TokenDimension,
  TokenRange,
  TokenSnapshot,
  TokenStatus,
} from "./types";

let fallbackNoticeShown = false;

async function withMock<T>(call: () => Promise<T>, fallback: () => Promise<T>): Promise<T> {
  if (isMockMode) return fallback();
  try {
    return await call();
  } catch (error) {
    if (!fallbackNoticeShown) {
      fallbackNoticeShown = true;
      console.warn("[token] 命令不可用，回落 mock：", error);
    }
    return fallback();
  }
}

function mock() {
  return import("./mock");
}

export function tokenSnapshot(
  range: TokenRange,
  dimension: TokenDimension,
  source: string = "all",
): Promise<TokenSnapshot> {
  return withMock(
    /// dimension / source 是补充参数：快照只带当前筛选的 Top 8 与来源汇总。
    () => invoke<TokenSnapshot>("token_snapshot", { range, dimension, source }),
    async () => (await mock()).mockSnapshot(range, dimension, source),
  );
}

/// bucket = 桶起始 epoch ms（契约），缺省 0 时后端回落到第一桶。
export function tokenDetail(
  kind: TokenDetailKind,
  range: TokenRange,
  bucket = 0,
  source: string = "all",
): Promise<TokenDetail> {
  return withMock(
    () => invoke<TokenDetail>("token_detail", { kind, range, bucket, source }),
    async () => (await mock()).mockDetail(kind, range, bucket, source),
  );
}

export function tokenStatus(): Promise<TokenStatus> {
  return withMock(
    () => invoke<TokenStatus>("token_status"),
    async () => (await mock()).mockTokenStatus,
  );
}

export function tokenRefresh(): Promise<TokenStatus> {
  return withMock(
    () => invoke<TokenStatus>("token_refresh"),
    async () => (await mock()).mockTokenStatus,
  );
}