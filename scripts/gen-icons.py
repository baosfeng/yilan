#!/usr/bin/env python3
"""生成一览应用图标全套（方案 B「三流归一」）。

源：design/icon/render_icon.py。运行：python3 scripts/gen-icons.py
- 母版 icon.png：1024×1024 满幅不透明方形（四角 alpha=255），不预烘焙圆角——macOS 26+ 由系统
  squircle 遮罩 + 玻璃高光覆盖整块 Dock tile；macOS 26 以下系统会显示为满幅方形（本轮以本机 macOS 27 为准）。
- 16 / 32px 使用小尺寸特化渲染（加粗 / 简化），其余尺寸由母版 LANCZOS 下采样。
- icon.icns：iconutil 打包 10 个表示（16/16@2x/32/32@2x/128/128@2x/256/256@2x/512/512@2x）；
  icon.ico：16/32/48/64/128/256 六帧。同尺寸产物共用同一份渲染结果。
- 顺带写出 design/icon/logo.svg 与 ui/public/favicon.svg（同一份 SVG 字符串）。
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "design" / "icon"))
import render_icon as icons  # noqa: E402

OUT = ROOT / "apps" / "yilan-desktop" / "icons"
ICNS_LAYERS = (
    ("icon_16x16.png", 16), ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32), ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128), ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256), ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512), ("icon_512x512@2x.png", 1024),
)
ICO_SIZES = (16, 32, 48, 64, 128, 256)


def build_layers():
    master = icons.render_master()
    if master.size != (1024, 1024):
        raise RuntimeError(f"master must be 1024x1024, got {master.size}")
    layers = {16: icons.render_compact(16), 32: icons.render_compact(32)}
    for size in (48, 64, 128, 256, 512, 1024):
        layers[size] = master if size == 1024 else master.resize((size, size), Image.LANCZOS)
    return master, layers


def build_icns(layers, out):
    with tempfile.TemporaryDirectory(prefix="yilan-iconset-") as tmp:
        iconset = Path(tmp) / "icon.iconset"
        iconset.mkdir()
        for name, size in ICNS_LAYERS:
            layers[size].save(iconset / name, format="PNG")
        subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(out)], check=True)


def build_ico(layers, out):
    frames = [layers[size] for size in ICO_SIZES]
    frames[-1].save(out, format="ICO", sizes=[(s, s) for s in ICO_SIZES], append_images=frames[:-1])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    _, layers = build_layers()
    for size, name in ((1024, "icon.png"), (32, "32x32.png"), (128, "128x128.png"),
                       (256, "128x128@2x.png"), (512, "icon-512.png")):
        layers[size].save(OUT / name, format="PNG")
    build_icns(layers, OUT / "icon.icns")
    build_ico(layers, OUT / "icon.ico")
    svg = icons.logo_svg()
    (ROOT / "design" / "icon" / "logo.svg").write_text(svg, encoding="utf-8")
    (ROOT / "ui" / "public").mkdir(parents=True, exist_ok=True)
    (ROOT / "ui" / "public" / "favicon.svg").write_text(svg, encoding="utf-8")
    print("icons written:", sorted(p.name for p in OUT.iterdir()))
    print("logo + favicon written (svg)")


if __name__ == "__main__":
    main()