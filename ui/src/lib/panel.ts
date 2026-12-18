/// 面板窗口能力（M16.4 · G13）：把顶部页签栏空白处交给原生拖动。
/// 拖动结束由桌面侧 `panel_start_drag` 返回并持久化 `panel.lastPosition`。
import { invoke } from "@tauri-apps/api/core";
import { isMockMode } from "./mock";

export async function panelStartDrag(): Promise<boolean> {
  if (isMockMode) return false;
  try {
    return await invoke<boolean>("panel_start_drag");
  } catch {
    return false;
  }
}
