/// 深浅色：`appearance.theme` 取值是 core 的 THEMES（apple/graphite/cream/system/light/dark）。
/// M8 只消费 system/light/dark；三个旧主题值按浅色渲染（兼容旧存档，不丢设置）。
import type { Theme } from "./types";

const media = () => (typeof window === "undefined" ? null : window.matchMedia("(prefers-color-scheme: dark)"));

export function resolveScheme(theme: Theme | string): "light" | "dark" {
  if (theme === "dark") return "dark";
  if (theme === "light") return "light";
  if (theme === "system") return media()?.matches ? "dark" : "light";
  /// apple / graphite / cream：M8 不做三套主题，按浅色渲染。
  return "light";
}

export function applyColorScheme(theme: Theme | string) {
  if (typeof document === "undefined") return;
  document.documentElement.dataset.theme = resolveScheme(theme);
}

export function watchSystemScheme(onChange: () => void): () => void {
  const query = media();
  if (!query) return () => {};
  query.addEventListener("change", onChange);
  return () => query.removeEventListener("change", onChange);
}
