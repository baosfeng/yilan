/** 从已抓取的底图采样光标处像素（放大镜 / 取色共用；不实时截屏）。 */

import { toPixelPoint } from "./magnifier";
import type { Point } from "./types";

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

let surface: HTMLCanvasElement | null = null;

/** 底图像素坐标 = 本地点 × scale，floor 后取该像素；越界返回 null。 */
export function sampleBackdropColor(
  image: HTMLImageElement | null,
  point: Point,
  scale: number,
): Rgb | null {
  if (!image || image.naturalWidth === 0) return null;
  const pixel = toPixelPoint(point, scale);
  const x = Math.floor(pixel.x);
  const y = Math.floor(pixel.y);
  if (x < 0 || y < 0 || x >= image.naturalWidth || y >= image.naturalHeight) return null;
  if (!surface) surface = document.createElement("canvas");
  surface.width = 1;
  surface.height = 1;
  const ctx = surface.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  ctx.clearRect(0, 0, 1, 1);
  ctx.drawImage(image, x, y, 1, 1, 0, 0, 1, 1);
  const data = ctx.getImageData(0, 0, 1, 1).data;
  return { r: data[0], g: data[1], b: data[2] };
}
