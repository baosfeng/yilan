/** M16.2 剪贴板条目 → 贴图命令目标（纯逻辑，可单测）。 */
import type { ClipItem } from "./types";

export type PinTarget =
  | { kind: "text"; text: string }
  | { kind: "color"; hex: string }
  | { kind: "file"; path: string };

type PinSource = Pick<ClipItem, "kind" | "text" | "preview" | "image_path" | "text_kind">;

/**
 * 文本 → 文本贴图（text_kind=color 时贴色块）；图片 → 存储的图片文件（后端按
 * pinDisplayImageFiles 决定原图 / 图标）；文件 → 每行路径各贴一张。空内容不产生目标。
 */
export function clipPinTargets(item: PinSource): PinTarget[] {
  if (item.kind === "text") {
    const body = item.text ?? item.preview ?? "";
    if (!body.trim()) return [];
    if (item.text_kind === "color") return [{ kind: "color", hex: body.trim() }];
    return [{ kind: "text", text: body }];
  }
  if (item.kind === "image") {
    const path = item.image_path?.trim();
    return path ? [{ kind: "file", path }] : [];
  }
  return (item.text ?? "")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
    .map((path) => ({ kind: "file" as const, path }));
}
