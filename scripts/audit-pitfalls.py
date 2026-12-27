#!/usr/bin/env python3
"""防复发静态审计：拦住已经踩过的同类问题。"""
import re, sys, pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
problems = []

def rel(p):
    return str(p.relative_to(ROOT))

# 1) Svelte 5 不代理原生 Set/Map：$state(new Set/Map) 后直接 .add/.delete/.set/.clear 不触发更新。
for p in list((ROOT / 'ui/src').rglob('*.svelte')) + list((ROOT / 'ui/src').rglob('*.ts')):
    if p.name.endswith('.test.ts'):
        continue
    text = p.read_text(encoding='utf-8')
    for m in re.finditer(r'\blet\s+(\w+)\s*=\s*\$state(?:<[^=]*?>)?\(\s*new\s+(?:Set|Map)\b', text):
        name = m.group(1)
        for line_no, line in enumerate(text.splitlines(), 1):
            if re.search(r'\b' + re.escape(name) + r'\.(add|delete|set|clear)\s*\(', line):
                problems.append(f'{rel(p)}:{line_no}: $state 容器 {name} 原地修改 .add/.delete/.set/.clear 不会触发 Svelte 更新，请整体替换（如 {name} = new Set([...{name}, x])）')

# 2) 真机窗口取键：WebviewWindow show 后必须把 WKWebView 设为第一响应者（focus_webview / show_and_focus / focus_popup_window / makeKeyWindow）。
allowed_focus = re.compile(r'focus_webview|show_and_focus|focus_popup_window|makeKeyWindow')
for p in (ROOT / 'apps/yilan-desktop/src').rglob('*.rs'):
    text = p.read_text(encoding='utf-8')
    if '.show()' in text and re.search(r'WebviewWindow|get_webview_window', text):
        if not allowed_focus.search(text):
            problems.append(f'{rel(p)}: 窗口 show() 后缺少 webview 第一响应者处理（请走 crate::window_focus::show_and_focus / focus_webview）')

# 3) 前端异常可见：main.ts 必须挂 unhandledrejection 上报（真机问题不再静默）。
main_ts = (ROOT / 'ui/src/main.ts').read_text(encoding='utf-8')
if 'unhandledrejection' not in main_ts or 'frontend_log' not in main_ts:
    problems.append('ui/src/main.ts: 缺少 unhandledrejection + frontend_log 上报桥')

# 4) 截图键位提示层不得拦截鼠标。
snip_css = (ROOT / '.open-design/redesign/src/domains/snip.css').read_text(encoding='utf-8')
if not re.search(r'\.ov-hints\s*\{[^}]*pointer-events:\s*none', snip_css):
    problems.append('.open-design/redesign/src/domains/snip.css: .ov-hints 需 pointer-events: none，提示层显示时不能挡框选')

# 5) 工具条不再常驻键位字母徽标。
toolbar = (ROOT / 'ui/src/lib/snip/Toolbar.svelte').read_text(encoding='utf-8')
if 'class="tb-key"' in toolbar or '<kbd class="tb-key"' in toolbar:
    problems.append('ui/src/lib/snip/Toolbar.svelte: 主工具条不应再常驻键位字母徽标（收进 title / F1 键位层）')

if problems:
    print('防复发审计失败：')
    for item in problems:
        print('  ✗ ' + item)
    sys.exit(1)
print('防复发审计通过：$state 容器 / 窗口取键 / 前端异常桥 / 提示层点击穿透 / 工具条徽标 均符合规则')
