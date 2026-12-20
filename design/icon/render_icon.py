#!/usr/bin/env python3
"""一览 · M19 图标渲染源（方案 B「三流归一」）。

唯一源：scripts/gen-icons.py 与 scripts/gen-tray-icon.py 都从这里取渲染函数。
- 应用图标母版 1024×1024 满幅不透明（四角 alpha=255），不预烘焙圆角：
  macOS 26+ 由系统 squircle 遮罩 + 玻璃高光铺满整块 Dock tile；macOS 26 以下系统会显示为满幅方形
  （本轮以本机 macOS 27 为准，旧系统兼容只做说明、不另出预烘焙圆角版）。
- 16 / 32px 小尺寸特化：Y 加粗到 3.3/16 宽、去掉细环 / 阴影 / 玻璃边，只保留品牌渐变与节点光珠。
- 托盘模板 18 / 36px：透明底 + 纯黑 alpha 的 Y（1.6pt 圆头线、≈2pt 内边距），由 macOS 按明暗模式重着色。
- 仅依赖 Pillow（仓库既有脚本依赖），不引入 numpy 等新依赖；几何以 1024 母版坐标为基准。
"""
from __future__ import annotations

import math
from PIL import Image, ImageChops, ImageDraw, ImageFilter

WHITE = (255, 255, 255)
BLUE = (59, 130, 246)
CYAN = (34, 211, 238)
GREEN = (52, 211, 153)


def mix(a, b, t):
    return tuple(int(round(a[i] + (b[i] - a[i]) * t)) for i in range(3))


MASTER = 1024
S = 1.10  # 相对原型 824 内容区的几何放大：满幅后 Y 在系统遮罩内仍占约 58% 宽度
JX, JY = 512.0, 486.0
SW = 112.0 * S
LEFT_TIP = (JX - 216.0 * S, JY - 186.0 * S)
RIGHT_TIP = (JX + 216.0 * S, JY - 186.0 * S)
BOTTOM = (JX, JY + 262.0 * S)
NODE_R = 80.0 * S
RING_OUTER = 292.0 * S
RING_FILL = 238.0 * S

BG_STOPS = [(0.0, (24, 34, 60)), (0.5, (11, 17, 32)), (1.0, (5, 9, 18))]
ARM_LEFT_STOPS = [(0.0, mix(BLUE, WHITE, 0.30)), (0.5, BLUE), (1.0, mix(BLUE, CYAN, 0.30))]
ARM_RIGHT_STOPS = [(0.0, mix(CYAN, WHITE, 0.34)), (0.5, CYAN), (1.0, mix(CYAN, GREEN, 0.16))]
STEM_STOPS = [(0.0, CYAN), (0.45, mix(CYAN, GREEN, 0.35)), (1.0, GREEN)]

# 16 单位网格的小尺寸规则：(线宽, 节点半径, 高光半径)。母版线宽缩到 16px 只有 1.8px、缩到 32px 只有 3.9px。
COMPACT_RULES = {16: (3.3, 1.50, 0.42), 32: (2.9, 1.42, 0.40)}
COMPACT_LEFT = (4.05, 4.15)
COMPACT_RIGHT = (11.95, 4.15)
COMPACT_JOINT = (8.0, 8.0)
COMPACT_BOTTOM = (8.0, 12.55)

TRAY_SW = 1.6  # 18 单位网格：1.6pt 圆头线
TRAY_LEFT = (2.95, 3.15)
TRAY_RIGHT = (15.05, 3.15)
TRAY_JOINT = (9.0, 8.65)
TRAY_BOTTOM = (9.0, 15.05)


def _clamp01(v):
    return max(0.0, min(1.0, v))


def smoothstep(e0, e1, x):
    t = _clamp01((x - e0) / (e1 - e0))
    return t * t * (3.0 - 2.0 * t)


def field_map(size, fn, grid=None):
    """在 size×size 上按 fn(x, y)→0..1 生成 L 场；低频场先在小网格算再双三次放大。"""
    grid = grid or (256 if size > 256 else size)
    step = size / float(grid)
    data = []
    for j in range(grid):
        y = (j + 0.5) * step
        for i in range(grid):
            data.append(int(round(_clamp01(fn((i + 0.5) * step, y)) * 255.0)))
    im = Image.new("L", (grid, grid))
    im.putdata(data)
    return im if size == grid else im.resize((size, size), Image.BICUBIC)


def projection(size, p0, p1, grid=None):
    """沿 p0→p1 的线性投影 t∈[0,1]（L 图）。"""
    dx, dy = p1[0] - p0[0], p1[1] - p0[1]
    denom = dx * dx + dy * dy
    return field_map(size, lambda x, y: ((x - p0[0]) * dx + (y - p0[1]) * dy) / denom, grid)


def glow_map(size, cx, cy, rx, ry, power=2.0, grid=None):
    def fn(x, y):
        d = math.hypot((x - cx) / rx, (y - cy) / ry)
        return max(0.0, 1.0 - d) ** power
    return field_map(size, fn, grid)


def _luts(stops):
    luts = [[0] * 256 for _ in range(3)]
    for v in range(256):
        t = v / 255.0
        lo, hi = stops[0], stops[-1]
        for a, b in zip(stops, stops[1:]):
            if a[0] <= t <= b[0]:
                lo, hi = a, b
                break
        span = hi[0] - lo[0]
        f = 0.0 if span == 0 else (t - lo[0]) / span
        for c in range(3):
            luts[c][v] = int(round(lo[1][c] + (hi[1][c] - lo[1][c]) * f))
    return luts


def apply_stops(t_img, stops):
    luts = _luts(stops)
    return Image.merge("RGB", [t_img.point(luts[c]) for c in range(3)])


def scale_l(mask, k):
    return mask.point([min(255, int(round(v * k))) for v in range(256)])


def blur_l(mask, radius):
    return mask.filter(ImageFilter.GaussianBlur(radius)) if radius > 0 else mask


def over(bg, fg, mask):
    layer = fg if isinstance(fg, Image.Image) else Image.new("RGB", bg.size, fg)
    return Image.composite(layer, bg, mask)


def add_light(bg, color, mask):
    light = Image.merge("RGB", [scale_l(mask, c / 255.0) for c in color])
    return ImageChops.add(bg, light)


def _shape_mask(size, draw_fn, ss=4):
    big = size * ss
    im = Image.new("L", (big, big), 0)
    draw_fn(ImageDraw.Draw(im), float(ss))
    return im.resize((size, size), Image.LANCZOS)


def _stroke_mask(size, p0, p1, width, ss=4):
    def draw(d, k):
        w = max(1, int(round(width * k)))
        r = width / 2.0 * k
        d.line([(p0[0] * k, p0[1] * k), (p1[0] * k, p1[1] * k)], fill=255, width=w)
        for px, py in (p0, p1):
            d.ellipse([px * k - r, py * k - r, px * k + r, py * k + r], fill=255)
    return _shape_mask(size, draw, ss)


def _ring_mask(size, cx, cy, radius, width, ss=4):
    def draw(d, k):
        d.ellipse([(cx - radius) * k, (cy - radius) * k, (cx + radius) * k, (cy + radius) * k],
                  outline=255, width=max(1, int(round(width * k))))
    return _shape_mask(size, draw, ss)


def _disc_mask(size, cx, cy, radius, ss=2):
    def draw(d, k):
        d.ellipse([(cx - radius) * k, (cy - radius) * k, (cx + radius) * k, (cy + radius) * k], fill=255)
    return _shape_mask(size, draw, ss)


def _shift(mask, dx, dy):
    return ImageChops.offset(mask, int(round(dx)), int(round(dy)))


def _node_color(node_t, size, edge):
    """节点颜色：中心白 → 边缘 edge（沿 node_t 0..1 插值）。"""
    luts = [[int(round(255 - (255 - edge[c]) * v / 255.0)) for v in range(256)] for c in range(3)]
    return Image.merge("RGB", [node_t.point(luts[0]), node_t.point(luts[1]), Image.new("L", (size, size), 255)])


def render_master():
    """1024×1024 满幅不透明母版（RGBA，alpha 全 255）。"""
    size = MASTER
    bg = apply_stops(projection(size, (0, 0), (size, size)), BG_STOPS)
    for color, cx, cy, rx, ry, power, strength in (
        (BLUE, 260, 230, 540, 480, 1.8, 0.32),
        (CYAN, 790, 220, 470, 430, 1.9, 0.22),
        (GREEN, 560, 880, 540, 420, 1.9, 0.26),
    ):
        bg = add_light(bg, color, scale_l(glow_map(size, cx, cy, rx, ry, power), strength))
    # 全览之环：极细的环 + 极淡的盘面泛光，只做纵深不抢主体
    ring_outer = _ring_mask(size, JX, JY, RING_OUTER, 2.0 * S)
    ring_fill = _disc_mask(size, JX, JY, RING_FILL)
    bg = add_light(bg, (170, 210, 255), scale_l(blur_l(ring_outer, 1.0 * S), 0.20))
    bg = add_light(bg, (120, 180, 255), scale_l(blur_l(ring_fill, 60.0 * S), 0.045))
    # 三股光流：蓝臂 / 青臂 / 绿茎
    m_left = _stroke_mask(size, LEFT_TIP, (JX, JY), SW)
    m_right = _stroke_mask(size, RIGHT_TIP, (JX, JY), SW)
    m_stem = _stroke_mask(size, (JX, JY), BOTTOM, SW)
    all_y = ImageChops.lighter(ImageChops.lighter(m_left, m_right), m_stem)
    shadow = _shift(blur_l(all_y, 24.0 * S), 0, 18.0 * S)
    dark_lut = [max(0, min(255, int(round(255.0 * (1.0 - 0.55 * min(1.0, 1.2 * v / 255.0)))))) for v in range(256)]
    bg = ImageChops.multiply(bg, Image.merge("RGB", [shadow.point(dark_lut)] * 3))
    bg = add_light(bg, BLUE, scale_l(blur_l(m_left, 42.0 * S), 0.30))
    bg = add_light(bg, CYAN, scale_l(blur_l(m_right, 42.0 * S), 0.24))
    bg = add_light(bg, GREEN, scale_l(blur_l(m_stem, 44.0 * S), 0.32))
    bg = over(bg, apply_stops(projection(size, (JX, JY), BOTTOM), STEM_STOPS), m_stem)
    bg = over(bg, apply_stops(projection(size, LEFT_TIP, (JX, JY)), ARM_LEFT_STOPS), m_left)
    bg = over(bg, apply_stops(projection(size, RIGHT_TIP, (JX, JY)), ARM_RIGHT_STOPS), m_right)
    # 玻璃管高光：左上内缘一条亮边
    white = Image.new("RGB", (size, size), WHITE)
    for mask, strength in ((m_left, 0.36), (m_right, 0.30), (m_stem, 0.24)):
        rim = blur_l(ImageChops.subtract(mask, _shift(mask, 7.0 * S, 8.0 * S)), 0.8 * S)
        bg = Image.composite(white, bg, scale_l(ImageChops.multiply(rim, mask), strength))
    # 汇流节点：柔和光晕 + 白→浅青玻璃光珠 + 左上高光点
    def dist(x, y):
        return math.hypot(x - JX, y - JY) / NODE_R
    halo = field_map(size, lambda x, y: max(0.0, 1.0 - dist(x, y)) ** 2.2)
    bg = add_light(bg, (150, 235, 255), scale_l(halo, 0.42))
    node_a = field_map(size, lambda x, y: smoothstep(0.86, 0.72, dist(x, y)))
    node_t = field_map(size, lambda x, y: smoothstep(0.15, 0.85, dist(x, y)))
    bg = Image.composite(_node_color(node_t, size, (166, 240, 255)), bg, scale_l(node_a, 0.97))
    gx, gy = JX - 24.0 * S, JY - 26.0 * S
    glint = field_map(size, lambda x, y: max(0.0, 1.0 - math.hypot(x - gx, y - gy) / (22.0 * S)) ** 1.5)
    bg = Image.composite(white, bg, scale_l(glint, 0.95))
    out = bg.convert("RGBA")
    _assert_opaque(out)
    return out


def render_compact(size):
    """16 / 32px 特化：同一 Y 构图加粗到 3.3/16，去掉细环、投影与玻璃边，保留三色渐变与节点光珠。"""
    if size not in (16, 32):
        raise ValueError(f"compact rendering supports 16 or 32, got {size}")
    big = size * 8  # 8× 超采样画布，最终 LANCZOS 下采样
    u = big / 16.0
    sw, node_r, glint_r = COMPACT_RULES[size]
    bg = apply_stops(projection(big, (0, 0), (big, big), grid=64), BG_STOPS)
    for color, nx, ny, nrx, nry, power, strength in (
        (BLUE, 260 / 1024.0, 230 / 1024.0, 540 / 1024.0, 480 / 1024.0, 1.8, 0.32),
        (CYAN, 790 / 1024.0, 220 / 1024.0, 470 / 1024.0, 430 / 1024.0, 1.9, 0.22),
        (GREEN, 560 / 1024.0, 880 / 1024.0, 540 / 1024.0, 420 / 1024.0, 1.9, 0.26),
    ):
        bg = add_light(bg, color, scale_l(glow_map(big, nx * big, ny * big, nrx * big, nry * big, power, grid=64), strength))

    def line(p0, p1):
        im = Image.new("L", (big, big), 0)
        d = ImageDraw.Draw(im)
        w = max(1, int(round(sw * u)))
        r = sw / 2.0 * u
        d.line([(p0[0] * u, p0[1] * u), (p1[0] * u, p1[1] * u)], fill=255, width=w)
        for px, py in (p0, p1):
            d.ellipse([px * u - r, py * u - r, px * u + r, py * u + r], fill=255)
        return im

    def px(p):
        return (p[0] * u, p[1] * u)

    m_left = line(COMPACT_LEFT, COMPACT_JOINT)
    m_right = line(COMPACT_RIGHT, COMPACT_JOINT)
    m_stem = line(COMPACT_JOINT, COMPACT_BOTTOM)
    bg = over(bg, apply_stops(projection(big, px(COMPACT_JOINT), px(COMPACT_BOTTOM), grid=48), STEM_STOPS), m_stem)
    bg = over(bg, apply_stops(projection(big, px(COMPACT_LEFT), px(COMPACT_JOINT), grid=48), ARM_LEFT_STOPS), m_left)
    bg = over(bg, apply_stops(projection(big, px(COMPACT_RIGHT), px(COMPACT_JOINT), grid=48), ARM_RIGHT_STOPS), m_right)
    jx, jy = px(COMPACT_JOINT)
    R = node_r * u

    def dist(x, y):
        return math.hypot(x - jx, y - jy) / R

    halo = field_map(big, lambda x, y: max(0.0, 1.0 - dist(x, y) / 1.9) ** 2.2, grid=96)
    bg = add_light(bg, (150, 235, 255), scale_l(halo, 0.36))
    node_a = field_map(big, lambda x, y: smoothstep(0.98, 0.74, dist(x, y)), grid=96)
    node_t = field_map(big, lambda x, y: smoothstep(0.10, 0.85, dist(x, y)), grid=96)
    bg = Image.composite(_node_color(node_t, big, (166, 240, 255)), bg, scale_l(node_a, 0.98))
    white = Image.new("RGB", (big, big), WHITE)
    gx, gy = jx - glint_r * u, jy - (glint_r + 0.03) * u
    glint = field_map(big, lambda x, y: max(0.0, 1.0 - math.hypot(x - gx, y - gy) / (glint_r * u)) ** 1.5, grid=96)
    bg = Image.composite(white, bg, scale_l(glint, 0.9))
    out = bg.resize((size, size), Image.LANCZOS).convert("RGBA")
    _assert_opaque(out)
    return out


def render_tray(size):
    """菜单栏模板：18 / 36px，透明底 + 纯黑 alpha；圆头 Y（1.6pt 线宽、≈2pt 内边距）。"""
    if size not in (18, 36):
        raise ValueError(f"tray template supports 18 or 36, got {size}")
    big = size * 16
    k = big / 18.0
    im = Image.new("L", (big, big), 0)
    d = ImageDraw.Draw(im)
    w = max(1, int(round(TRAY_SW * k)))
    r = TRAY_SW / 2.0 * k
    pairs = ((TRAY_LEFT, TRAY_JOINT), (TRAY_RIGHT, TRAY_JOINT), (TRAY_JOINT, TRAY_BOTTOM))
    for p0, p1 in pairs:
        d.line([(p0[0] * k, p0[1] * k), (p1[0] * k, p1[1] * k)], fill=255, width=w)
        for px_, py_ in (p0, p1):
            d.ellipse([px_ * k - r, py_ * k - r, px_ * k + r, py_ * k + r], fill=255)
    alpha = im.resize((size, size), Image.LANCZOS).point([0 if v < 6 else v for v in range(256)])
    black = Image.new("L", (size, size), 0)
    return Image.merge("RGBA", (black, black, black, alpha))


def _assert_opaque(img):
    w, h = img.size
    lo, hi = img.getchannel("A").getextrema()
    if lo != 255 or hi != 255 or any(img.getpixel(p)[3] != 255 for p in ((0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1))):
        raise AssertionError(f"app icon must be fully opaque (alpha {lo}..{hi})")


def logo_svg():
    """圆角深底 + Y（64 网格，母版 / 16）：README logo 与 favicon 共用这一份。"""
    return "\n".join([
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64" role="img" aria-label="一览 Yilan">',
        "  <defs>",
        '    <linearGradient id="yl-bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#18223c"/><stop offset=".5" stop-color="#0b1120"/><stop offset="1" stop-color="#050912"/></linearGradient>',
        '    <radialGradient id="yl-blue" cx=".254" cy=".225" r=".55"><stop offset="0" stop-color="#3b82f6" stop-opacity=".34"/><stop offset="1" stop-color="#3b82f6" stop-opacity="0"/></radialGradient>',
        '    <radialGradient id="yl-cyan" cx=".771" cy=".215" r=".48"><stop offset="0" stop-color="#22d3ee" stop-opacity=".24"/><stop offset="1" stop-color="#22d3ee" stop-opacity="0"/></radialGradient>',
        '    <radialGradient id="yl-green" cx=".547" cy=".859" r=".52"><stop offset="0" stop-color="#34d399" stop-opacity=".3"/><stop offset="1" stop-color="#34d399" stop-opacity="0"/></radialGradient>',
        '    <linearGradient id="yl-arm-l" gradientUnits="userSpaceOnUse" x1="17.15" y1="17.59" x2="32" y2="30.375"><stop offset="0" stop-color="#76a8f9"/><stop offset=".5" stop-color="#3b82f6"/><stop offset="1" stop-color="#349af4"/></linearGradient>',
        '    <linearGradient id="yl-arm-r" gradientUnits="userSpaceOnUse" x1="46.85" y1="17.59" x2="32" y2="30.375"><stop offset="0" stop-color="#6de2f4"/><stop offset=".5" stop-color="#22d3ee"/><stop offset="1" stop-color="#25d3e0"/></linearGradient>',
        '    <linearGradient id="yl-stem" gradientUnits="userSpaceOnUse" x1="32" y1="30.375" x2="32" y2="48.39"><stop offset="0" stop-color="#22d3ee"/><stop offset=".45" stop-color="#28d3d0"/><stop offset="1" stop-color="#34d399"/></linearGradient>',
        '    <radialGradient id="yl-node" cx=".38" cy=".36" r=".7"><stop offset="0" stop-color="#ffffff"/><stop offset=".62" stop-color="#e8fcff"/><stop offset="1" stop-color="#a6f0ff"/></radialGradient>',
        "  </defs>",
        '  <rect width="64" height="64" rx="14.3" fill="url(#yl-bg)"/>',
        '  <rect width="64" height="64" rx="14.3" fill="url(#yl-blue)"/>',
        '  <rect width="64" height="64" rx="14.3" fill="url(#yl-cyan)"/>',
        '  <rect width="64" height="64" rx="14.3" fill="url(#yl-green)"/>',
        '  <circle cx="32" cy="30.38" r="12.9" fill="none" stroke="#aad2ff" stroke-opacity=".2" stroke-width=".16"/>',
        '  <g fill="none" stroke-width="7.8" stroke-linecap="round" stroke-linejoin="round">',
        '    <path d="M17.15 17.59 32 30.375" stroke="url(#yl-arm-l)"/>',
        '    <path d="M46.85 17.59 32 30.375" stroke="url(#yl-arm-r)"/>',
        '    <path d="M32 30.375v18.015" stroke="url(#yl-stem)"/>',
        "  </g>",
        '  <circle cx="32" cy="30.38" r="5.5" fill="url(#yl-node)"/>',
        '  <circle cx="30.55" cy="28.92" r="1.25" fill="#fff" fill-opacity=".92"/>',
        "</svg>",
    ]) + "\n"


if __name__ == "__main__":
    for name, render in (("icon.png", render_master), ("icon-16.png", lambda: render_compact(16)), ("icon-32.png", lambda: render_compact(32)), ("tray.png", lambda: render_tray(18))):
        print("preview only:", name, render().size)