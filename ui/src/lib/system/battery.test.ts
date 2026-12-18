// 电池展示纯逻辑（node --test）：状态回退、ETA 文案、0/缺失不显示 0 分钟。
import { test } from "node:test";
import assert from "node:assert/strict";

import { batteryEtaText, batteryPowerText, batteryState, formatMinutes } from "./battery.ts";
import type { BatteryHealth, BatteryStats } from "../types";

function battery(patch: Partial<BatteryStats> = {}): BatteryStats {
  return { percent: 60, charging: false, on_ac: false, ...patch };
}

function health(patch: Partial<BatteryHealth> = {}): BatteryHealth {
  return {
    design_capacity_mah: null,
    max_capacity_mah: null,
    cycle_count: null,
    health_percent: null,
    voltage_mv: null,
    amperage_ma: null,
    power_w: null,
    time_remaining_min: null,
    ...patch,
  };
}

test("state uses backend value and falls back to fields for old payloads", () => {
  assert.equal(batteryState(null), null);
  assert.equal(batteryState(battery({ state: "charging", charging: false })), "charging");
  assert.equal(batteryState(battery({ charging: true })), "charging");
  assert.equal(batteryState(battery({ on_ac: true, percent: 100 })), "full");
  assert.equal(batteryState(battery({ on_ac: true, percent: 80 })), "discharging");
  assert.equal(batteryState(battery({ charging: false, on_ac: false })), "discharging");
});

test("eta text follows charging / discharging / full", () => {
  assert.equal(
    batteryEtaText(battery({ state: "charging", time_to_full_min: 125 }), health()),
    "充满还需 2 小时 5 分",
  );
  assert.equal(
    batteryEtaText(battery({ state: "charging", time_to_full_min: null }), health()),
    "充满还需 —",
  );
  assert.equal(
    batteryEtaText(battery({ state: "discharging" }), health({ time_remaining_min: 312 })),
    "剩余 5 小时 12 分",
  );
  assert.equal(batteryEtaText(battery({ state: "discharging" }), health()), "剩余 —");
  assert.equal(batteryEtaText(battery({ state: "full" }), health({ time_remaining_min: 30 })), "已充满");
  assert.equal(batteryEtaText(null, health()), "—");
});

test("minutes format hides sentinel 0 and missing values", () => {
  assert.equal(formatMinutes(0), "—");
  assert.equal(formatMinutes(null), "—");
  assert.equal(formatMinutes(undefined), "—");
  assert.equal(formatMinutes(45), "45 分钟");
  assert.equal(formatMinutes(60), "1 小时");
  assert.equal(formatMinutes(125), "2 小时 5 分");
});

test("power text is absolute watts and dash when missing", () => {
  assert.equal(batteryPowerText(health({ power_w: -10.3 })), "10.3 W");
  assert.equal(batteryPowerText(health({ power_w: 20.4 })), "20.4 W");
  assert.equal(batteryPowerText(health({ power_w: 0 })), "0.0 W");
  assert.equal(batteryPowerText(health()), "—");
  assert.equal(batteryPowerText(null), "—");
});
