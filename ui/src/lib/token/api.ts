/// Token 命令边界：页面只调这一层；DEV 走 mock，Tauri 里走 invoke。
/// 非 mock 模式 invoke 失败一律抛出（只记一次日志），由页面显式报错并提供重试，不回落 mock。
import { invoke } from "@tauri-apps/api/core";
import { isMockMode } from "../mock";
import type {
  TokenDetail,
  TokenDetailKind,
  TokenDimension,
  TokenPricingStatus,
  TokenRange,
  TokenSnapshot,
  TokenStatus,
} from "./types";

let failureLogged = false;

async function withMock<T>(call: () => Promise<T>, fallback: () => Promise<T>): Promise<T> {
  if (isMockMode) return fallback();
  try {
    return await call();
  } catch (error) {
    if (!failureLogged) {
      failureLogged = true;
      console.error("[token] 命令失败：", error);
    }
    throw error;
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

/// 定价快照来源 / 更新时间 / 模型数（只读，不发网络）。
export function tokenPricingStatus(): Promise<TokenPricingStatus> {
  return withMock(
    () => invoke<TokenPricingStatus>("token_pricing_status"),
    async () => (await mock()).mockPricingStatus(),
  );
}

/// 立即联网刷新定价快照：网络 / 校验 / 写盘失败由后端放进 `status.error`（中文），IPC 错误原样抛出。
export function tokenPricingRefresh(): Promise<TokenPricingStatus> {
  return withMock(
    () => invoke<TokenPricingStatus>("token_pricing_refresh"),
    async () => (await mock()).mockPricingRefresh(),
  );
}
