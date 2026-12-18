/** M16.4 贴纸校验 / 适配纯逻辑（与 core `render::MAX_STICKER_*` 同值）。 */

import type { Rect } from "./types.ts";

/** 原始文件字节上限：2 MiB。 */
export const MAX_STICKER_BYTES = 2 * 1024 * 1024;
/** 解码后单边尺寸上限（px）。 */
export const MAX_STICKER_SIDE = 4096;
/** 插入时最多占选区的比例。 */
export const STICKER_MAX_FRACTION = 0.6;
/** 插入时最小边长（pt）。 */
export const STICKER_MIN_SIDE = 24;

export interface StickerFileMeta {
  name: string;
  type: string;
  size: number;
}

/** 文件校验：合法返回 null，否则中文错误文案（格式 / 体积）。 */
export function stickerFileError(meta: StickerFileMeta): string | null {
  const type = (meta.type ?? "").toLowerCase();
  const extension = /\.(png|jpe?g)$/i.test(meta.name ?? "");
  const typeAllowed = type === "image/png" || type === "image/jpeg" || type === "image/jpg";
  const formatOk = type === "" ? extension : typeAllowed;
  if (!formatOk) return "贴纸仅支持 PNG / JPEG 图片";
  if (!Number.isFinite(meta.size) || meta.size <= 0) return "无法读取贴纸图片";
  if (meta.size > MAX_STICKER_BYTES) return "贴纸图片不能超过 2 MB";
  return null;
}

/** 解码后的尺寸校验：合法返回 null，否则中文错误文案。 */
export function stickerSizeError(width: number, height: number): string | null {
  if (!(Number.isFinite(width) && Number.isFinite(height) && width > 0 && height > 0)) {
    return "无法读取贴纸图片";
  }
  if (width > MAX_STICKER_SIDE || height > MAX_STICKER_SIDE) {
    return "贴纸图片尺寸不能超过 4096 px";
  }
  return null;
}

/** 选区内的等比居中矩形：最多占选区 60%，最小边 24pt（不超过上限）。 */
export function fitStickerRect(
  area: Rect,
  naturalWidth: number,
  naturalHeight: number,
  scale: number,
): Rect {
  const safeScale = Number.isFinite(scale) && scale > 0 ? scale : 1;
  const nw = Math.max(1, naturalWidth / safeScale);
  const nh = Math.max(1, naturalHeight / safeScale);
  const maxW = Math.max(1, area.w * STICKER_MAX_FRACTION);
  const maxH = Math.max(1, area.h * STICKER_MAX_FRACTION);
  let factor = Math.min(1, maxW / nw, maxH / nh);
  let w = nw * factor;
  let h = nh * factor;
  const minSide = Math.min(STICKER_MIN_SIDE, maxW, maxH);
  if (Math.min(w, h) < minSide) {
    const grow = minSide / Math.max(1e-6, Math.min(w, h));
    w *= grow;
    h *= grow;
    const shrink = Math.min(1, maxW / w, maxH / h);
    w *= shrink;
    h *= shrink;
  }
  return { x: area.x + (area.w - w) / 2, y: area.y + (area.h - h) / 2, w, h };
}
