import assert from "node:assert/strict";
import test from "node:test";
import { ALERT_GROUPS, ALERT_RULES, alertRulesInGroup } from "./alertRules.ts";
import { defaultSettings } from "./defaults.ts";

test("告警规则清单与 core 的 12 条指标键一一对应", () => {
  const rules = defaultSettings().notify.systemAlertRules;
  const ids = Object.keys(rules).filter((key) => key !== "cooldown").sort();
  assert.equal(ALERT_RULES.length, 12);
  assert.deepEqual(ALERT_RULES.map((rule) => rule.id).sort(), ids);
  assert.equal(new Set(ALERT_RULES.map((rule) => rule.id)).size, 12);
});

test("新增 4 条默认关闭且默认值与契约一致", () => {
  const rules = defaultSettings().notify.systemAlertRules;
  for (const id of ["gpuUsage", "memoryPressure", "networkDown", "smartStatus"] as const) {
    assert.equal(rules[id].enabled, false, `${id} 默认关`);
    assert.equal(rules[id].sustain, 10_000);
    assert.equal(rules[id].cooldown, 0);
  }
  assert.deepEqual(rules.gpuUsage, { threshold: 90, sustain: 10_000, enabled: false, recover: 5, cooldown: 0 });
  assert.deepEqual(rules.memoryPressure, { threshold: 80, sustain: 10_000, enabled: false, recover: 5, cooldown: 0 });
  assert.deepEqual(rules.networkDown, { threshold: 1, sustain: 10_000, enabled: false, recover: 0, cooldown: 0 });
  assert.deepEqual(rules.smartStatus, { threshold: 1, sustain: 10_000, enabled: false, recover: 0, cooldown: 0 });
});

test("分组互斥且覆盖全部规则；仅布尔指标不暴露阈值滑杆", () => {
  const grouped = ALERT_GROUPS.flatMap((group) => alertRulesInGroup(group));
  assert.equal(grouped.length, ALERT_RULES.length);
  assert.equal(new Set(grouped.map((rule) => rule.id)).size, ALERT_RULES.length);
  assert.deepEqual(ALERT_GROUPS, ["基础指标", "扩展指标（默认关闭）", "网络与磁盘健康（默认关闭）"]);
  const binary = ALERT_RULES.filter((rule) => rule.binary).map((rule) => rule.id).sort();
  assert.deepEqual(binary, ["networkDown", "smartStatus"]);
  for (const rule of ALERT_RULES.filter((item) => item.binary)) {
    assert.equal(rule.min, 0);
    assert.equal(rule.max, 1);
    assert.ok(rule.fixedHint, `${rule.id} 需要判定说明`);
  }
});
