/// 系统告警规则的展示元数据（纯逻辑，可被 node --test 直接导入）。
/// 阈值 / 开关 / 持续 / 回差的真值在 settings.notify.systemAlertRules（core 的 SystemAlertRules）。
/// 12 条指标 id 与 core 的 AlertMetric::ALL 顺序一致；新增指标时这里与 defaults / types 同步。
import type { SystemAlertRules } from "./types";

export type AlertRuleId = Exclude<keyof SystemAlertRules, "cooldown">;

export const ALERT_GROUPS = ["基础指标", "扩展指标（默认关闭）", "网络与磁盘健康（默认关闭）"] as const;
export type AlertGroup = (typeof ALERT_GROUPS)[number];

export interface AlertRuleMeta {
  id: AlertRuleId;
  title: string;
  hint: string;
  unit: string;
  min: number;
  max: number;
  recoverMax: number;
  group: AlertGroup;
  /// 布尔指标（0 / 1）：不渲染阈值滑杆与回差，改用 fixedHint 说明判定条件。
  binary?: boolean;
  fixedHint?: string;
}

export const ALERT_RULES: AlertRuleMeta[] = [
  { id: "cpu", title: "CPU 占用", hint: "连续高于阈值触发", unit: "%", min: 10, max: 100, recoverMax: 100, group: "基础指标" },
  { id: "memory", title: "内存占用", hint: "连续高于阈值触发", unit: "%", min: 10, max: 100, recoverMax: 100, group: "基础指标" },
  { id: "diskFree", title: "磁盘剩余", hint: "连续低于阈值触发", unit: "%", min: 1, max: 100, recoverMax: 100, group: "基础指标" },
  { id: "thermal", title: "SoC 温度", hint: "连续高于阈值触发；拿不到传感器时跳过", unit: "℃", min: 30, max: 120, recoverMax: 90, group: "基础指标" },
  { id: "swap", title: "交换空间", hint: "swap 使用率连续高于阈值；无 swap 或读不到时跳过", unit: "%", min: 10, max: 100, recoverMax: 100, group: "扩展指标（默认关闭）" },
  { id: "battery", title: "电池电量", hint: "电量连续低于阈值；无电池时跳过", unit: "%", min: 0, max: 100, recoverMax: 100, group: "扩展指标（默认关闭）" },
  { id: "gpuTemp", title: "GPU 温度", hint: "GPU 温度传感器最大值连续高于阈值；无传感器时跳过", unit: "℃", min: 30, max: 120, recoverMax: 90, group: "扩展指标（默认关闭）" },
  { id: "fanRpm", title: "风扇转速", hint: "任一风扇转速连续低于阈值（停转告警）；无风扇时跳过", unit: "RPM", min: 0, max: 10_000, recoverMax: 10_000, group: "扩展指标（默认关闭）" },
  { id: "gpuUsage", title: "GPU 使用率", hint: "GPU 利用率连续高于阈值；无 GPU 读数时跳过", unit: "%", min: 10, max: 100, recoverMax: 100, group: "扩展指标（默认关闭）" },
  { id: "memoryPressure", title: "内存压力", hint: "内存压力百分比连续高于阈值；读不到时跳过", unit: "%", min: 10, max: 100, recoverMax: 100, group: "扩展指标（默认关闭）" },
  { id: "networkDown", title: "网络断开", hint: "无默认路由持续超过阈值时长；无法探测时跳过", unit: "", min: 0, max: 1, recoverMax: 1, group: "网络与磁盘健康（默认关闭）", binary: true, fixedHint: "无默认路由时触发" },
  { id: "smartStatus", title: "SMART 磁盘健康", hint: "SMART 状态为 Failing 时触发；Unknown / 不支持时跳过", unit: "", min: 0, max: 1, recoverMax: 1, group: "网络与磁盘健康（默认关闭）", binary: true, fixedHint: "状态为 Failing 时触发" },
];

/// 每个分组下的规则（保持 ALERT_RULES 顺序）。
export function alertRulesInGroup(group: AlertGroup): AlertRuleMeta[] {
  return ALERT_RULES.filter((rule) => rule.group === group);
}
