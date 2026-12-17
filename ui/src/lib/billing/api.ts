/// 额度命令边界（契约「Tauri 命令」11 条 + yilan://billing-updated 事件）。
/// 页面只调这一层：DEV 浏览器走 mock，Tauri 里走 invoke；非 mock 模式失败一律抛出（只记一次日志），
/// 由页面显式报错并提供重试，不回落 mock。
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isMockMode } from "../mock";
import type { AlertPrefs, BillingSnapshot } from "./types";

type Maybe<T> = T | Promise<T>;

/// mock 实现是同步/异步混合的（读快照同步、写命令异步），这里统一按可等待处理。
type Snapshot = {
  billing_snapshot: () => Maybe<BillingSnapshot>;
  billing_refresh: (force?: boolean) => Maybe<BillingSnapshot>;
  billing_set_enabled: (instanceId: string, enabled: boolean) => Maybe<BillingSnapshot>;
  billing_save_credential: (instanceId: string, credential: string) => Maybe<BillingSnapshot>;
  billing_clear_credential: (instanceId: string) => Maybe<BillingSnapshot>;
  billing_set_range: (instanceId: string, range: string) => Maybe<BillingSnapshot>;
  billing_add_instance: (kindId: string, slug: string, title?: string) => Maybe<BillingSnapshot>;
  billing_remove_instance: (instanceId: string) => Maybe<BillingSnapshot>;
  billing_rename_instance: (instanceId: string, title: string) => Maybe<BillingSnapshot>;
  billing_alert_prefs: () => Maybe<AlertPrefs>;
  billing_set_alert_prefs: (patch: Partial<AlertPrefs>) => Maybe<AlertPrefs>;
};

let failureLogged = false;

async function withMock<T>(call: () => Promise<T>, fallback: () => Promise<T>): Promise<T> {
  if (isMockMode) return fallback();
  try {
    return await call();
  } catch (error) {
    if (!failureLogged) {
      failureLogged = true;
      console.error("[billing] 命令失败：", error);
    }
    throw error;
  }
}

async function mock(): Promise<Snapshot> {
  return (await import("./mock")).mockBilling;
}

export function billingSnapshot(): Promise<BillingSnapshot> {
  return withMock(
    () => invoke<BillingSnapshot>("billing_snapshot"),
    async () => (await mock()).billing_snapshot(),
  );
}

export function billingRefresh(force = true): Promise<BillingSnapshot> {
  return withMock(
    () => invoke<BillingSnapshot>("billing_refresh", { force }),
    async () => (await mock()).billing_refresh(force),
  );
}

export function billingSetEnabled(instanceId: string, enabled: boolean): Promise<BillingSnapshot> {
  return withMock(
    () => invoke<BillingSnapshot>("billing_set_enabled", { instanceId, enabled }),
    async () => (await mock()).billing_set_enabled(instanceId, enabled),
  );
}

/// 凭据只在提交瞬间经过内存，不写日志、不回显、不进快照。
export function billingSaveCredential(instanceId: string, credential: string): Promise<BillingSnapshot> {
  return withMock(
    () => invoke<BillingSnapshot>("billing_save_credential", { instanceId, credential }),
    async () => (await mock()).billing_save_credential(instanceId, credential),
  );
}

export function billingClearCredential(instanceId: string): Promise<BillingSnapshot> {
  return withMock(
    () => invoke<BillingSnapshot>("billing_clear_credential", { instanceId }),
    async () => (await mock()).billing_clear_credential(instanceId),
  );
}

export function billingSetRange(instanceId: string, range: string): Promise<BillingSnapshot> {
  return withMock(
    () => invoke<BillingSnapshot>("billing_set_range", { instanceId, range }),
    async () => (await mock()).billing_set_range(instanceId, range),
  );
}

export function billingAddInstance(kindId: string, slug: string, title?: string): Promise<BillingSnapshot> {
  return withMock(
    () => invoke<BillingSnapshot>("billing_add_instance", { kindId, slug, title }),
    async () => (await mock()).billing_add_instance(kindId, slug, title),
  );
}

export function billingRemoveInstance(instanceId: string): Promise<BillingSnapshot> {
  return withMock(
    () => invoke<BillingSnapshot>("billing_remove_instance", { instanceId }),
    async () => (await mock()).billing_remove_instance(instanceId),
  );
}

export function billingRenameInstance(instanceId: string, title: string): Promise<BillingSnapshot> {
  return withMock(
    () => invoke<BillingSnapshot>("billing_rename_instance", { instanceId, title }),
    async () => (await mock()).billing_rename_instance(instanceId, title),
  );
}

export function billingAlertPrefs(): Promise<AlertPrefs> {
  return withMock(
    () => invoke<AlertPrefs>("billing_alert_prefs"),
    async () => (await mock()).billing_alert_prefs(),
  );
}

export function billingSetAlertPrefs(patch: Partial<AlertPrefs>): Promise<AlertPrefs> {
  return withMock(
    () => invoke<AlertPrefs>("billing_set_alert_prefs", { patch }),
    async () => (await mock()).billing_set_alert_prefs(patch),
  );
}

/// 订阅推送快照；mock 模式没有后端事件，返回空注销函数。
export async function subscribeBilling(onSnapshot: (snap: BillingSnapshot) => void): Promise<() => void> {
  if (isMockMode) return () => {};
  try {
    return await listen<BillingSnapshot>("yilan://billing-updated", (event) => onSnapshot(event.payload));
  } catch (error) {
    /// 推送订阅失败不阻断页面（仍可手动刷新），但不能静默吞掉。
    console.warn("[billing] 订阅额度更新失败：", error);
    return () => {};
  }
}
