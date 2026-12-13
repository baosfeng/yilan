
from PIL import Image, ImageDraw

# 菜单栏模板图标：透明底 + 纯黑形状，macOS 会按明暗模式重新着色。
def draw(size):
    s = size
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    unit = s / 18.0
    bar_w = max(1, round(2.5 * unit))
    gap = round(3.0 * unit)
    base_y = round(15.0 * unit)
    total = bar_w * 3 + gap * 2
    x = (s - total) / 2
    heights = [5, 8.5, 11.5]
    for h in heights:
        top = base_y - h * unit
        d.rounded_rectangle([x, top, x + bar_w, base_y], radius=bar_w / 2, fill=(0, 0, 0, 255))
        x += bar_w + gap
    return img

draw(18).save("/Users/bsfeng/IdeaProjects/look/apps/yilan-desktop/icons/tray.png")
draw(36).save("/Users/bsfeng/IdeaProjects/look/apps/yilan-desktop/icons/tray@2x.png")
print("tray icons written")
