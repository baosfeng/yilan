<script lang="ts">
  /// 弹窗内速查浮层：只展示「历史剪贴板弹窗」这一界面组，数据与全局速查同源（shortcuts.ts）。
  import { popupShortcutGroup, type ShortcutRow } from "../shortcuts";

  let { onClose }: { onClose: () => void } = $props();

  const group = popupShortcutGroup();
  const sections = group.rows.reduce<{ title: string; rows: ShortcutRow[] }[]>((out, row) => {
    const title = row.section ?? "";
    const last = out[out.length - 1];
    if (last && last.title === title) last.rows.push(row);
    else out.push({ title, rows: [row] });
    return out;
  }, []);
</script>

<div class="clip-pop clip-pop--shortcuts" role="dialog" aria-label="快捷键速查（历史剪贴板弹窗）" tabindex="-1">
  <div class="clip-pop-head">
    <div><h2 class="clip-pop-title">快捷键速查</h2><p class="clip-pop-sub">仅「历史剪贴板弹窗」· 焦点在搜索框时字符与 ←→ / Home / End / ⇧←→ 属于文本输入（↑↓ 仍选条目，? 不抢字符）</p></div>
    <button type="button" class="clip-pop-close" aria-label="关闭快捷键速查" onclick={onClose}>×</button>
  </div>
  <div class="clip-pop-body"><div class="clip-keys-grid">
    {#each sections as section (section.title)}
      <div class="clip-keys-group"><h3>{section.title}</h3>
        {#each section.rows as row (`${row.keys.join("+")}-${row.label}`)}
          <div class="clip-krow"><span class="keys">{#each row.keys as item (`${row.label}-${item}`)}<kbd>{item}</kbd>{/each}</span><span class="desc">{row.label}</span></div>
        {/each}
      </div>
    {/each}
    <div class="clip-keys-group"><h3>其它界面</h3>
      <div class="clip-krow"><span class="keys"><kbd>其它界面</kbd></span><span class="desc">截图覆盖层 / 贴图窗口 / 截图历史 / OCR / 设置见主面板「快捷键速查」</span></div>
    </div>
  </div></div>
</div>
