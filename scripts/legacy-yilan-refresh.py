#!/usr/bin/env python3
"""旧版「一览」（com.bsfeng.yilan）配置 → 新版一览（Rust/Tauri）的一次性刷新。

做的事：
- 设置：只迁语义等价的键（菜单栏指标、面板页签顺序、通知开关、剪贴板/截图热键）；
  没有等价语义的键写进报告 skipped。
- 额度：旧版 billing.instances / billing.enabled.* / billing.credential.*。
  密文用旧密钥（~/Library/Application Support/macMonitor/credentials.key）解开，
  再用新密钥（~/Library/Application Support/yilan/credentials.key）重加密后写新库。
- 不覆盖新应用已有凭据（例如 deepseek）。

默认只打印计划；--apply 才写。写前必须给 --backup-dir。
"""
from __future__ import annotations

import argparse
import base64
import copy
import json
import os
import plistlib
import shutil
import sqlite3
import subprocess
import time
import uuid
from pathlib import Path

from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.kdf.hkdf import HKDF

HOME = Path.home()
APP_DIR = HOME / 'Library/Application Support/yilan'
OLD_PREFS = HOME / 'Library/Preferences/com.bsfeng.yilan.plist'
OLD_KEY = HOME / 'Library/Application Support/macMonitor/credentials.key'
NEW_KEY = APP_DIR / 'credentials.key'
SETTINGS = APP_DIR / 'settings.json'
DB = APP_DIR / 'clipboard.db'
REPORT = APP_DIR / 'legacy/refresh-report.json'

SALT = b'com.example.NetworkMonitor.credentials'
INFO = b'billing-credential-v1'
PREFIX = 'enc:v1:'

NEW_METRICS = [
    'downlink', 'uplink', 'todayTotal', 'weekTotal', 'cpu', 'gpu', 'memory', 'pressure',
    'disk', 'temp', 'power', 'wifi', 'battery', 'load', 'tokenToday', 'token7d', 'cacheHitRate',
]
METRIC_MAP = {
    'downSpeed': 'downlink', 'upSpeed': 'uplink',
    'todayTraffic': 'todayTotal', 'weekTraffic': 'weekTotal',
    'memoryPressure': 'pressure', 'diskFree': 'disk', 'thermal': 'temp',
    'tokenCacheHit': 'cacheHitRate', 'tokenWeek': 'token7d',
    # 'diskIO' 在新版没有对应指标 → 丢弃
}
VALID_TABS = ['network', 'billing', 'token', 'system']
PANEL_MAP = {'credits': 'billing'}
# Carbon 修饰键位 → 新版命名；顺序按新版规范 Ctrl ⌥ ⇧ ⌘（与 hotkey.rs Modifier::order 一致）
MODIFIER_BITS = [(4096, 'ctrl'), (2048, 'alt'), (512, 'shift'), (256, 'meta')]
KEYCODE_CHARS = {0: 'a', 9: 'v'}


def split_list(raw):
    return [item.strip() for item in str(raw).split(',') if item.strip()]


def get_path(doc, path):
    cur = doc
    for seg in path.split('.'):
        if not isinstance(cur, dict) or seg not in cur:
            return None
        cur = cur[seg]
    return cur


def set_path(doc, path, value):
    parts = path.split('.')
    cur = doc
    for seg in parts[:-1]:
        nxt = cur.get(seg)
        if not isinstance(nxt, dict):
            nxt = {}
            cur[seg] = nxt
        cur = nxt
    cur[parts[-1]] = value


def machine_seed():
    out = subprocess.check_output(['ioreg', '-rd1', '-c', 'IOPlatformExpertDevice'], text=True)
    for line in out.splitlines():
        if 'IOPlatformUUID' in line:
            return uuid.UUID(line.split('"')[-2]).bytes
    return b''


def derive(machine, file_seed):
    return HKDF(algorithm=hashes.SHA256(), length=32, salt=SALT, info=INFO).derive(machine + file_seed)


def decrypt(stored, key):
    raw = base64.b64decode(stored[len(PREFIX):])
    return AESGCM(key).decrypt(raw[:12], raw[12:], None).decode('utf-8')


def encrypt(plain, key):
    nonce = os.urandom(12)
    sealed = AESGCM(key).encrypt(nonce, plain.encode('utf-8'), None)
    return PREFIX + base64.b64encode(nonce + sealed).decode()


def hotkey_string(key_code, modifiers):
    key = KEYCODE_CHARS.get(int(key_code))
    if key is None:
        return None
    parts = [name for bit, name in MODIFIER_BITS if int(modifiers) & bit]
    return '+'.join(parts + [key])


def map_metric_list(raw):
    out = []
    for item in split_list(raw):
        mapped = METRIC_MAP.get(item, item)
        if mapped in NEW_METRICS and mapped not in out:
            out.append(mapped)
    return out


def load_old_prefs():
    with OLD_PREFS.open('rb') as fh:
        return plistlib.load(fh)


def build_setting_plan(old, new):
    changes = []
    skipped = []

    def change(path, value, source):
        before = get_path(new, path)
        if before != value:
            changes.append({'path': path, 'before': before, 'after': value, 'from': source})
            set_path(new, path, value)

    # 菜单栏指标（旧版枚举名 → 新版 id）
    metrics = map_metric_list(old.get('menuBar.metrics', ''))
    if metrics:
        change('menuBar.metrics', metrics, 'menuBar.metrics')
    ordered = map_metric_list(old.get('settings.order.menuBar.metrics', ''))
    if ordered:
        change('settings.order.menuBar.metrics', ordered, 'settings.order.menuBar.metrics')

    # 面板页签顺序：旧版 orderedVisibleTabs = tabOrder.filter(visible)（PanelTabPreferences.swift:82）
    visible = set(split_list(old.get('settings.order.panelTabs.visible', '')))
    tab_order = split_list(old.get('settings.order.panelTabs', ''))
    tabs = []
    for tab in tab_order or list(visible):
        if visible and tab not in visible:
            continue
        mapped = PANEL_MAP.get(tab, tab)
        if mapped in VALID_TABS and mapped not in tabs:
            tabs.append(mapped)
    for tab in VALID_TABS:
        if tab not in tabs:
            tabs.append(tab)
    change('settings.order.panelTabs', tabs, 'settings.order.panelTabs ∩ visible')

    # 通知开关（旧版只存了 enabled / haptic / sound）
    for event in ('clipboardAction', 'panelToggle', 'snipCaptured'):
        raw = old.get('notify.%s.enabled' % event)
        if isinstance(raw, bool):
            change('notify.%s.enabled' % event, raw, 'notify.%s.enabled' % event)
            skipped.append({'key': 'notify.%s.sound' % event, 'outcome': 'skipped', 'reason': '旧值 default 与新枚举 builtin 不等价'})

    # 剪贴板热键：旧版 keyCode + 修饰位 → 新版 modifiers/key
    key_code = old.get('clipboard.hotkey.keyCode')
    modifiers = old.get('clipboard.hotkey.modifiers')
    if key_code is not None and modifiers is not None:
        key = KEYCODE_CHARS.get(int(key_code))
        if key:
            mods = [name for bit, name in MODIFIER_BITS if int(modifiers) & bit]
            change('clipboard.hotkey', {'modifiers': mods, 'key': key},
                   'clipboard.hotkey.keyCode+modifiers')
            skipped.append({'key': 'clipboard.soundEffectsEnabled', 'outcome': 'skipped', 'reason': '新版没有对应键'})
        else:
            skipped.append({'key': 'clipboard.hotkey.keyCode', 'outcome': 'skipped', 'reason': 'keyCode %s 未映射' % key_code})

    # 截图热键：旧版 screenshot → 新版 region；旧版 pin → 新版 pin
    for old_name, new_name in (('snip.hotKey.screenshot', 'region'), ('snip.hotKey.pin', 'pin')):
        key_code = old.get(old_name + '.keyCode')
        modifiers = old.get(old_name + '.modifiers')
        if key_code is None or modifiers is None:
            continue
        text = hotkey_string(key_code, modifiers)
        if text is None:
            skipped.append({'key': old_name, 'outcome': 'skipped', 'reason': 'keyCode %s 未映射' % key_code})
            continue
        change('snip.hotkey.%s' % new_name, text, old_name)

    # 其余简单布尔 / 字符串（同名同义）
    for path in ('menuBar.labelStyle', 'menuBar.layout', 'menuBar.unitStyle',
                 'snip.autoSaveAfterCopy', 'snip.saveFormat', 'snip.scrollAdjustEnabled',
                 'transfer.autoAccept.enabled', 'transfer.autoAccept.sizeThresholdMB'):
        if path in old:
            change(path, old[path], path)

    # 旧版 snip.annotation.*（blurRadius/mosaicBlock）与新键同名。
    # 注意：mosaicBlock 在 Rust 是 i64 —— 旧 plist 给的是 float 14.0，直接写 float 会让整份
    # SettingsV2 反序列化失败、启动时被回写默认（2026-12-20 实测过一次），必须转 int。
    if 'snip.annotation.blurRadius' in old:
        change('snip.annotation.blurRadius', float(old['snip.annotation.blurRadius']), 'snip.annotation.blurRadius')
    if 'snip.annotation.mosaicBlock' in old:
        change('snip.annotation.mosaicBlock', int(old['snip.annotation.mosaicBlock']), 'snip.annotation.mosaicBlock')

    # 旧版颜色 / 线宽 / 字号字段名不同，但语义可一一对应；数值量纲不同 → 不迁，只记录
    for name in ('annotationColor', 'annotationLineWidth', 'annotationDashed',
                 'annotation.textFontSize', 'annotation.textBold', 'annotation.textFamily'):
        if 'snip.' + name in old:
            skipped.append({'key': 'snip.' + name, 'outcome': 'skipped', 'reason': '字段名不同或量纲可能不同，需人工确认'})

    # token.selectedSource: dsh 在合法白名单内 → 采用
    if old.get('token.selectedSource') in ('all', 'dsh', 'claude-code', 'codex', 'opencode', 'gemini', 'copilot', 'openclaw'):
        change('token.selectedSource', old['token.selectedSource'], 'token.selectedSource')

    # 明确不迁（无等价语义）
    for path, reason in (
        ('display.numberUnitStyle', '旧值 chinese 在新版枚举 automatic/short/full 里没有对应'),
        ('menuBar.template', '契约规定不迁'),
        ('clipboard.panelHeight', '旧版 264 与新窗尺寸量纲不同'),
        ('clipboard.panelHeightLayout', '旧版 int 枚举，无可靠对应'),
    ):
        if path in old:
            skipped.append({'key': path, 'outcome': 'skipped', 'reason': reason})

    return changes, skipped


def build_billing_plan(old, db, machine, new_key, old_key):
    instances = json.loads(old['billing.instances'] if isinstance(old['billing.instances'], str)
                           else old['billing.instances'].decode('utf-8'))
    existing = {row[0] for row in db.execute('SELECT instance_id FROM billing_instance')}
    credential_ids = {row[0] for row in db.execute('SELECT instance_id FROM billing_credential')}
    enabled_keys = {k: v for k, v in old.items() if k.startswith('billing.enabled.')}

    add_instances = [inst for inst in instances if inst['id'] not in existing]
    enable_updates = []
    for k, v in enabled_keys.items():
        iid = k[len('billing.enabled.'):]
        if iid in existing or any(inst['id'] == iid for inst in add_instances):
            enable_updates.append((iid, bool(v)))

    credential_plan = []
    for k, stored in old.items():
        if not k.startswith('billing.credential.'):
            continue
        iid = k[len('billing.credential.'):]
        if iid in credential_ids:
            continue  # 不覆盖新应用已有凭据
        if not isinstance(stored, str) or not stored.startswith(PREFIX):
            continue
        plain = decrypt(stored, old_key)
        if not plain:
            continue
        credential_plan.append((iid, plain))
    return instances, add_instances, enable_updates, credential_plan


def main():
    parser = argparse.ArgumentParser(description='旧版一览配置刷新到新版一览')
    parser.add_argument('--apply', action='store_true', help='真正写入（默认只打印计划）')
    parser.add_argument('--backup-dir', default='', help='--apply 时必填：写入前备份目录')
    args = parser.parse_args()

    old = load_old_prefs()
    new = json.loads(SETTINGS.read_text('utf-8'))
    machine = machine_seed()
    old_key = derive(machine, OLD_KEY.read_bytes())
    new_key = derive(machine, NEW_KEY.read_bytes())

    changes, skipped = build_setting_plan(old, copy.deepcopy(new))
    db = sqlite3.connect(str(DB))
    db.row_factory = sqlite3.Row
    instances, add_instances, enable_updates, credentials = build_billing_plan(old, db, machine, new_key, old_key)
    db.close()

    print('== settings 变更 %d 项 ==' % len(changes))
    for ch in changes:
        print('  %-42s %s → %s' % (ch['path'], json.dumps(ch['before'], ensure_ascii=False), json.dumps(ch['after'], ensure_ascii=False)))
    print('== settings 跳过 %d 项 ==' % len(skipped))
    for item in skipped:
        print('  %-42s %s' % (item['key'], item['reason']))
    print('== 额度 ==')
    print('  旧版实例 %d 个；新增 %d 个: %s' % (len(instances), len(add_instances), [i['id'] for i in add_instances]))
    print('  启用开关更新 %d 个: %s' % (len(enable_updates), enable_updates))
    print('  凭据待重加密 %d 个: %s' % (len(credentials), [c[0] for c in credentials]))

    if not args.apply:
        print('\n[dry-run] 未写入。加 --apply --backup-dir <dir> 执行。')
        return 0
    if not args.backup_dir:
        print('--apply 需要 --backup-dir', file=os.sys.stderr)
        return 2

    backup = Path(args.backup_dir).expanduser()
    backup.mkdir(parents=True, exist_ok=True)
    shutil.copy2(SETTINGS, backup / 'settings.before.json')
    shutil.copy2(NEW_KEY, backup / 'credentials.before.key')
    with sqlite3.connect(str(backup / 'clipboard.before.db')) as dst:
        db = sqlite3.connect(str(DB))
        db.backup(dst)
        db.close()
    print('备份 →', backup)

    # 1) settings：原子写
    changes_applied, skipped_final = build_setting_plan(old, new)
    tmp = SETTINGS.with_name('settings.json.import.tmp')
    tmp.write_text(json.dumps(new, ensure_ascii=False, indent=2) + '\n', 'utf-8')
    os.replace(tmp, SETTINGS)

    # 2) 额度：单事务
    now_ms = int(time.time() * 1000)
    db = sqlite3.connect(str(DB))
    with db:
        for inst in instances:
            iid = inst['id']
            kind = inst.get('kindID', inst.get('kindId', iid))
            db.execute(
                'INSERT INTO billing_instance(instance_id, kind_id, title, enabled, sort_order, created_at)'
                ' VALUES(?,?,?,?,?,?) ON CONFLICT(instance_id) DO UPDATE SET title=excluded.title, kind_id=excluded.kind_id',
                (iid, kind, inst['title'], 0, 0, now_ms),
            )
            db.execute('UPDATE billing_instance SET sort_order=? WHERE instance_id=?',
                       ([i['id'] for i in instances].index(iid), iid))
        # 其余实例排到后面，保持相对顺序
        rest = [r[0] for r in db.execute('SELECT instance_id FROM billing_instance WHERE instance_id NOT IN (%s) ORDER BY sort_order' % ','.join('?' * len(instances)), [i['id'] for i in instances])]
        for offset, iid in enumerate(rest):
            db.execute('UPDATE billing_instance SET sort_order=? WHERE instance_id=?', (len(instances) + offset, iid))
        for iid, enabled in enable_updates:
            db.execute('UPDATE billing_instance SET enabled=? WHERE instance_id=?', (1 if enabled else 0, iid))
        for iid, plain in credentials:
            db.execute(
                'INSERT INTO billing_credential(instance_id, ciphertext, updated_at) VALUES(?,?,?)'
                ' ON CONFLICT(instance_id) DO UPDATE SET ciphertext=excluded.ciphertext, updated_at=excluded.updated_at',
                (iid, encrypt(plain, new_key), now_ms),
            )
        # 凭据重加密成功 → 旧缓存失效（下次启动自动重取）
        for iid, _ in credentials:
            db.execute('DELETE FROM billing_cache WHERE instance_id=?', (iid,))
    db.close()

    report = {
        'at': time.strftime('%Y-%m-%dT%H:%M:%S%z'),
        'settingsChanged': changes_applied,
        'settingsSkipped': skipped_final,
        'billing': {
            'instances': [i['id'] for i in instances],
            'addedInstances': [i['id'] for i in add_instances],
            'enabled': enable_updates,
            'credentialsMigrated': [c[0] for c in credentials],
        },
    }
    REPORT.parent.mkdir(parents=True, exist_ok=True)
    REPORT.write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n', 'utf-8')
    print('已写入；报告', REPORT)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
