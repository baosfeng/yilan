#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""一览 M20 接线对账（只用 Python 标准库）。

检查两件事，任一失败退出码 1：
  1. UI 字面 invoke("name") / invoke<T>("name")（排除 *.test.ts）必须已在
     apps/yilan-desktop/src/lib.rs 的 generate_handler![...] 注册；注册但未被字面调用的命令只列 info。
  2. ui/src/lib/settings/catalog.ts 的 RAW 三项组里带 key 的项，其 key 必须在
     ui/src/lib/settings/pages/*.svelte 里有等价 anchor（Row.svelte 会渲染成 DOM id="row-<anchor>"）：
       - anchor="key" / anchor={"key"} / anchor={'key'}
       - anchor={expr}：取条件/三元表达式的字符串结果，以及模板前缀 `systemAlert-${...}`
       - anchor: "key"（对象表，如 PANEL_ITEMS / NOTIFY_EVENTS / 权限行表）
       - id="row-key" / id={"row-key"} / id={`row-key`}
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIB_RS = ROOT / "apps" / "yilan-desktop" / "src" / "lib.rs"
UI_SRC = ROOT / "ui" / "src"
CATALOG = UI_SRC / "lib" / "settings" / "catalog.ts"
PAGES_DIR = UI_SRC / "lib" / "settings" / "pages"


class AuditError(Exception):
    pass


def read_balanced(text, start, opener="{", closer="}"):
    """返回 text[start] 处 opener 与其配对 closer 之间的内容；跳过字符串字面量。"""
    depth = 0
    quote = None
    i = start
    while i < len(text):
        ch = text[i]
        if quote:
            if ch == "\\":
                i += 2
                continue
            if ch == quote:
                quote = None
        elif ch in "\"\x27`":
            quote = ch
        elif ch == opener:
            depth += 1
        elif ch == closer:
            depth -= 1
            if depth == 0:
                return text[start + 1 : i]
        i += 1
    return ""


def strip_js_comments(text):
    """剥离 JS/TS 的 // 与 /* */ 注释，保留字符串、换行（行号不变）。"""
    out = []
    i, n = 0, len(text)
    state = None
    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""
        if state is None:
            if ch == "/" and nxt == "/":
                state = "//"
                i += 2
                continue
            if ch == "/" and nxt == "*":
                state = "/*"
                i += 2
                continue
            if ch in "\"\x27`":
                state = ch
            out.append(ch)
            i += 1
            continue
        if state == "//":
            if ch == "\n":
                state = None
                out.append(ch)
            i += 1
            continue
        if state == "/*":
            if ch == "*" and nxt == "/":
                state = None
                i += 2
                continue
            if ch == "\n":
                out.append(ch)
            i += 1
            continue
        out.append(ch)
        if ch == "\\" and i + 1 < n:
            out.append(text[i + 1])
            i += 2
            continue
        if ch == state:
            state = None
        i += 1
    return "".join(out)


def parse_registered_handlers():
    if not LIB_RS.is_file():
        raise AuditError("找不到 " + str(LIB_RS.relative_to(ROOT)))
    raw = LIB_RS.read_text(encoding="utf-8")
    m = re.search(r"generate_handler!\s*\[", raw)
    if not m:
        raise AuditError("lib.rs 中找不到 generate_handler![...]")
    open_index = raw.index("[", m.start())
    body = read_balanced(raw, open_index, "[", "]")
    body = re.sub(r"//[^\n]*", "", body)
    body = re.sub(r"/\*.*?\*/", "", body, flags=re.S)
    names = []
    for part in body.split(","):
        item = part.strip()
        if not item:
            continue
        name = item.split("::")[-1].strip()
        if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", name):
            names.append(name)
        else:
            raise AuditError("generate_handler 中无法解析的条目：" + item)
    if not names:
        raise AuditError("generate_handler 中解析到 0 个命令")
    return names


INVOKE_RE = re.compile(r"(?<![A-Za-z0-9_$.])invoke\b")


def scan_invoke_calls(text):
    """找字面 invoke / invoke<T>("name")，返回 [(命令名, 行号)]。"""
    found = []
    n = len(text)
    for m in INVOKE_RE.finditer(text):
        i = m.end()
        while i < n and text[i].isspace():
            i += 1
        if i < n and text[i] == "<":
            depth = 0
            j = i
            while j < n:
                if text[j] == "<":
                    depth += 1
                elif text[j] == ">":
                    depth -= 1
                    if depth == 0:
                        break
                j += 1
            if j >= n:
                continue
            i = j + 1
            while i < n and text[i].isspace():
                i += 1
        if i >= n or text[i] != "(":
            continue
        i += 1
        while i < n and text[i].isspace():
            i += 1
        if i >= n or text[i] not in "\"\x27":
            continue
        quote = text[i]
        j = i + 1
        while j < n and text[j] != quote and text[j] != "\n":
            j += 1
        if j >= n or text[j] != quote:
            continue
        name = text[i + 1 : j]
        if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_:-]*", name):
            continue
        found.append((name, text.count("\n", 0, m.start()) + 1))
    return found


def scan_invocations():
    calls = []
    scanned = 0
    for path in sorted(UI_SRC.rglob("*")):
        if not path.is_file() or path.suffix not in (".ts", ".svelte"):
            continue
        if path.name.endswith(".test.ts"):
            continue
        raw = path.read_text(encoding="utf-8")
        scanned += 1
        rel = path.relative_to(ROOT).as_posix()
        for name, line in scan_invoke_calls(strip_js_comments(raw)):
            calls.append((name, rel, line))
    return calls, scanned


def parse_catalog():
    if not CATALOG.is_file():
        raise AuditError("找不到 " + str(CATALOG.relative_to(ROOT)))
    raw = CATALOG.read_text(encoding="utf-8")
    text = strip_js_comments(raw)
    m = re.search(r"const\s+RAW\b[^=]*=\s*\[", text)
    if not m:
        raise AuditError("catalog.ts 中找不到 RAW 数组")
    open_index = m.end() - 1
    body = read_balanced(text, open_index, "[", "]")
    base_line = text.count("\n", 0, open_index) + 1
    pat = re.compile(r"\[\s*\"([^\"]+)\"\s*,\s*\"([^\"]+)\"(?:\s*,\s*\"([^\"]*)\")?\s*\]")
    items = []
    for mm in pat.finditer(body):
        section = mm.group(1)
        label = mm.group(2)
        key = mm.group(3)
        line = base_line + body.count("\n", 0, mm.start())
        items.append({"section": section, "label": label, "key": key, "line": line})
    if not items:
        raise AuditError("catalog.ts 的 RAW 数组解析到 0 条（格式变化？）")
    return items


def expression_candidates(expr):
    """anchor={expr} 的结果候选：条件里的比较值（=== "cpu"）不是 anchor 结果，先剔除。"""
    out = []
    cleaned = re.sub(r"[!=]==?\s*(?:\"[^\"]*\"|\x27[^\x27]*\x27)", "", expr)
    for mm in re.finditer(r"\"([^\"\\]*)\"|\x27([^\x27\\]*)\x27", cleaned):
        value = mm.group(1) if mm.group(1) is not None else mm.group(2)
        if value:
            out.append(("literal", value))
    for mm in re.finditer(r"`([^`]*)`", cleaned):
        body = mm.group(1)
        if "${" in body:
            pre = body.split("${", 1)[0]
            if pre:
                out.append(("prefix", pre))
        elif body:
            out.append(("literal", body))
    return out


def collect_page_anchors():
    literal = {}
    prefix = {}
    for page in sorted(PAGES_DIR.glob("*.svelte")):
        raw = page.read_text(encoding="utf-8")
        text = re.sub(r"<!--.*?-->", "", raw, flags=re.S)

        def add_lit(value):
            value = value.strip()
            if value:
                literal.setdefault(value, []).append(page.name)

        def add_prefix(value):
            if value:
                prefix.setdefault(value, []).append(page.name)

        for mm in re.finditer(r"\banchor\s*=\s*(?:\"([^\"]*)\"|\x27([^\x27]*)\x27)", text):
            add_lit(mm.group(1) if mm.group(1) is not None else mm.group(2))
        for mm in re.finditer(r"\banchor\s*=\s*\{", text):
            expr = read_balanced(text, mm.end() - 1, "{", "}")
            for kind, value in expression_candidates(expr):
                (add_lit if kind == "literal" else add_prefix)(value)
        for mm in re.finditer(r"\banchor\s*:\s*(?:\"([^\"]+)\"|\x27([^\x27]+)\x27)", text):
            add_lit(mm.group(1) if mm.group(1) is not None else mm.group(2))
        id_pat = r"\bid\s*=\s*(?:\"row-([^\"]+)\"|\x27row-([^\x27]+)\x27|\{\s*[\"\x27]row-([^\"\x27]+)[\"\x27]\s*\}|\{\s*`row-([^`$]+)`\s*\})"
        for mm in re.finditer(id_pat, text):
            for group in mm.groups():
                if group:
                    add_lit(group)
    return literal, prefix


def anchor_hits(key, literal, prefix):
    return bool(literal.get(key)) or any(key.startswith(p) and len(key) > len(p) for p in prefix)


def run():
    print("== 一览 M20 接线对账 ==")
    failures = 0

    print()
    print("[1/2] UI 字面 invoke ↔ lib.rs generate_handler 注册表")
    registered = parse_registered_handlers()
    registered_set = set(registered)
    calls, scanned = scan_invocations()
    invoked_set = {name for name, _, _ in calls}
    missing_invokes = [(n, f, l) for n, f, l in calls if n not in registered_set]
    print("  注册命令 %d 个；扫描 %d 个 .ts/.svelte（排除 *.test.ts），字面 invoke %d 处、去重 %d 个命令" % (len(registered_set), scanned, len(calls), len(invoked_set)))
    if missing_invokes:
        failures += len(missing_invokes)
        print("  ✗ 调用了未注册命令（%d 处）：" % len(missing_invokes))
        for name, rel, line in missing_invokes:
            print("    - %s  %s:%d" % (name, rel, line))
    else:
        print("  ✓ 全部字面 invoke 均已注册")
    unused = sorted(registered_set - invoked_set)
    print("  ℹ 注册但 UI 未字面调用（%d 个，仅提示；可能经非字面包装调用）：" % len(unused))
    for name in unused:
        print("    - %s" % name)
    duplicates = sorted({name for name in registered if registered.count(name) > 1})
    if duplicates:
        print("  ℹ 注册表里有重复登记：%s" % "、".join(duplicates))

    print()
    print("[2/2] catalog 搜索 key ↔ 设置页 anchor")
    items = parse_catalog()
    keyed = [item for item in items if item["key"]]
    literal, prefix = collect_page_anchors()
    missing_anchors = [item for item in keyed if not anchor_hits(item["key"], literal, prefix)]
    print("  RAW 条目 %d 个，其中带 key 的 %d 个；页面 anchor 字面量 %d 个、动态模板前缀 %d 个" % (len(items), len(keyed), len(literal), len(prefix)))
    if missing_anchors:
        failures += len(missing_anchors)
        print("  ✗ 缺失 anchor（%d 个）—— 搜索命中后只会跳到页首（INT-04）：" % len(missing_anchors))
        for item in missing_anchors:
            print("    - %s / %s  「%s」  (catalog.ts:%d)" % (item["section"], item["key"], item["label"], item["line"]))
    else:
        print("  ✓ 全部带 key 的 catalog 条目都能命中页面 anchor")

    print()
    print("统计：注册命令 %d｜UI 字面调用去重 %d｜注册未用 %d｜未注册调用 %d｜catalog 条目 %d｜带 key %d｜缺失 anchor %d" % (
        len(registered_set), len(invoked_set), len(unused), len(missing_invokes), len(items), len(keyed), len(missing_anchors)))
    if failures:
        print("结果：不通过（%d 项问题）" % failures)
        return 1
    print("结果：通过")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(run())
    except AuditError as error:
        print("接线对账无法完成：%s" % error)
        sys.exit(1)
