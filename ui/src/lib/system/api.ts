/// 系统页按需命令边界：页面只调这一层；DEV（无 Tauri 宿主）下给内存 mock。
import { invoke } from "@tauri-apps/api/core";
import { isMockMode } from "../mock";
import type { DiskSmart, ProcessDetail, ProcessTreeNode } from "../types";

/// 浏览器里预览用的假进程树（结构与真数据一致，用于布局自检）。
function mockTree(): ProcessTreeNode[] {
  const node = (pid: number, ppid: number, name: string, cpu: number, mem: number, children: ProcessTreeNode[] = []): ProcessTreeNode => ({
    pid, ppid, name, cpu, mem, children,
  });
  return [
    node(1, 0, "launchd", 0.01, 12_000_000, [
      node(420, 1, "WindowServer", 0.08, 320_000_000, [
        node(421, 420, "Google Chrome", 0.12, 1_240_000_000, [
          node(422, 421, "Google Chrome Helper (Renderer)", 0.05, 420_000_000),
          node(423, 421, "Google Chrome Helper (GPU)", 0.02, 180_000_000),
        ]),
      ]),
      node(610, 1, "node", 0.04, 260_000_000, [node(611, 610, "worker", 0.03, 90_000_000)]),
      node(700, 1, "com.apple.WebKit.Networking", 0.01, 80_000_000),
    ]),
  ];
}

function mockDetail(pid: number): ProcessDetail {
  return {
    pid,
    ppid: 1,
    name: "Google Chrome",
    cpu: 0.12,
    mem: 1_240_000_000,
    threads: 32,
    open_files: 148,
    start_ms: Date.now() - 3_600_000,
    exe: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    cmd: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome --no-startup-window",
  };
}

/// 全机进程树（已排序、已截断）。
export async function systemProcessTree(): Promise<ProcessTreeNode[]> {
  if (isMockMode) return mockTree();
  return invoke<ProcessTreeNode[]>("system_process_tree");
}

/// 单进程详情；进程已退出返回 null。
export async function systemProcessDetail(pid: number): Promise<ProcessDetail | null> {
  if (isMockMode) return mockDetail(pid);
  return invoke<ProcessDetail | null>("system_process_detail", { pid });
}

/// 整盘 SMART；不可得时 status 为 unknown。
export async function systemDiskSmart(): Promise<DiskSmart> {
  if (isMockMode) return { status: "verified", device: "disk3" };
  return invoke<DiskSmart>("system_disk_smart");
}