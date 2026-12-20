#!/usr/bin/env python3
"""生成菜单栏模板图标 tray.png（18×18）与 tray@2x.png（36×36）。

源：design/icon/render_icon.py::render_tray。透明底 + 纯黑 / alpha 的 Y 形（方案 B 同源），
由 macOS 按明暗菜单栏自动重着色；不做反白渐变。运行：python3 scripts/gen-tray-icon.py
"""
from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "design" / "icon"))
import render_icon as icons  # noqa: E402

OUT = ROOT / "apps" / "yilan-desktop" / "icons"


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    icons.render_tray(18).save(OUT / "tray.png")
    icons.render_tray(36).save(OUT / "tray@2x.png")
    print("tray icons written:", OUT / "tray.png", OUT / "tray@2x.png")


if __name__ == "__main__":
    main()