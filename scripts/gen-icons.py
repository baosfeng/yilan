
#!/usr/bin/env python3
"""生成应用图标：1024 画布，macOS 规范圆角（824pt 内容区），三条读数条。"""
import os, subprocess, shutil
from PIL import Image, ImageDraw

OUT = os.path.join(os.path.dirname(__file__), "..", "apps", "yilan-desktop", "icons")
os.makedirs(OUT, exist_ok=True)

S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)

# macOS 图标内容区：824x824，居中，圆角 185
pad = (S - 824) // 2
r = 185
d.rounded_rectangle([pad, pad, pad + 824, pad + 824], radius=r, fill=(17, 19, 24, 255))

# 内层描边，模拟玻璃高光
d.rounded_rectangle([pad + 3, pad + 3, pad + 821, pad + 821], radius=r - 3, outline=(255, 255, 255, 38), width=3)

# 三条读数条：蓝 / 青 / 绿，底部对齐，高度递增
bars = [(0.34, (59, 130, 246, 255)), (0.52, (34, 211, 238, 255)), (0.72, (52, 211, 153, 255))]
base_y = pad + 824 - 210
bar_w = 96
gap = 62
total_w = len(bars) * bar_w + (len(bars) - 1) * gap
x = pad + (824 - total_w) // 2
for h_ratio, color in bars:
    h = int(300 * h_ratio)
    d.rounded_rectangle([x, base_y - h, x + bar_w, base_y], radius=bar_w // 2, fill=color)
    x += bar_w + gap

# 基线
d.rounded_rectangle([pad + 180, base_y + 46, pad + 824 - 180, base_y + 58], radius=6, fill=(255, 255, 255, 90))

img.save(os.path.join(OUT, "icon.png"))
for size, name in [(32, "32x32.png"), (128, "128x128.png"), (256, "128x128@2x.png"), (512, "icon-512.png")]:
    img.resize((size, size), Image.LANCZOS).save(os.path.join(OUT, name))

# .ico（Windows）
img.resize((256, 256), Image.LANCZOS).save(os.path.join(OUT, "icon.ico"), sizes=[(16,16),(32,32),(48,48),(64,64),(128,128),(256,256)])

# .icns（macOS）—— iconutil 需要 iconset 目录
iconset = os.path.join(OUT, "icon.iconset")
shutil.rmtree(iconset, ignore_errors=True)
os.makedirs(iconset)
for s in (16, 32, 128, 256, 512):
    img.resize((s, s), Image.LANCZOS).save(os.path.join(iconset, f"icon_{s}x{s}.png"))
    img.resize((s * 2, s * 2), Image.LANCZOS).save(os.path.join(iconset, f"icon_{s}x{s}@2x.png"))
subprocess.run(["iconutil", "-c", "icns", iconset, "-o", os.path.join(OUT, "icon.icns")], check=True)
shutil.rmtree(iconset)
print("icons written:", sorted(os.listdir(OUT)))
