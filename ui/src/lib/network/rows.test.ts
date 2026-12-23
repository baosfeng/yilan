import assert from "node:assert/strict";
import test from "node:test";

import { appRows, processRows, rowMatches, rowParams, rowTitle } from "./rows.ts";

const history: any = {
  apps: [
    { name: "Google Chrome Helper", rx_bytes: 100, tx_bytes: 50, rx_bps: 600, tx_bps: 200, process_count: 2, last_ts_ms: 1 },
    { name: "Google Chrome", rx_bytes: 300, tx_bytes: 100, rx_bps: 800, tx_bps: 100, process_count: 1, last_ts_ms: 1 },
  ],
  processes: [
    { pid: 5312, name: "Google Chrome Helper", bundle: null, rx_bytes: 60, tx_bytes: 30, rx_bps: 300, tx_bps: 100, last_ts_ms: 1 },
    { pid: 5377, name: "Google Chrome Helper", bundle: null, rx_bytes: 40, tx_bytes: 20, rx_bps: 300, tx_bps: 100, last_ts_ms: 1 },
    { pid: 4280, name: "Google Chrome", bundle: null, rx_bytes: 300, tx_bytes: 100, rx_bps: 800, tx_bps: 100, last_ts_ms: 1 },
  ],
};

test("按应用聚合按实时速率降序，并反查同名合并的全部 PID", () => {
  const rows = appRows(history, []);
  assert.deepEqual(rows.map((row) => row.name), ["Google Chrome", "Google Chrome Helper"]);
  assert.deepEqual(rows[1].pids.sort(), [5312, 5377]);
  assert.equal(rows[1].processCount, 2);
});

test("历史尚未落库时回退实时 Top 列表，累计量保持 null（UI「—」）", () => {
  const rows = appRows(null, [
    { pid: 1, name: "node", rx: 50, tx: 10 },
    { pid: 2, name: "Safari", rx: 100, tx: 20 },
  ]);
  assert.equal(rows[0].name, "Safari");
  assert.equal(rows[0].rx_bytes, null);
  assert.equal(rows[0].tx_bytes, null);
  assert.equal(rows[0].pids[0], 2);
});

test("按进程按实时速率排序，搜索匹配中文名 / 英文名 / 别名 / PID", () => {
  const rows = processRows(history);
  assert.equal(rows[0].pid, 4280);
  assert.ok(rowMatches(rows[0], "chrome"));
  assert.ok(rowMatches(rows[0], "谷歌"));
  assert.ok(rowMatches(rows[0], "浏览器"));
  assert.ok(rowMatches(rows[0], "4280"));
  assert.ok(!rowMatches(rows[0], "safari"));
  const apps = appRows(history, []);
  assert.ok(rowMatches(apps[1], "5312"), "按应用也命中同名进程的 PID");
  assert.ok(rowMatches(apps[0], ""), "空查询匹配全部");
});

test("点击行生成稳定路由参数：应用带 app，进程另带 mode/pid", () => {
  const app = appRows(history, [])[1];
  assert.deepEqual(rowParams(app), { app: "Google Chrome Helper" });
  const proc = processRows(history)[0];
  assert.deepEqual(rowParams(proc), { app: "Google Chrome", mode: "process", pid: "4280" });
  assert.match(rowTitle(app), /谷歌浏览器 · 辅助进程.*同名合并 2 个进程/);
});
