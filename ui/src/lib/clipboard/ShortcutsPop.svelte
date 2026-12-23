<script lang="ts">
  let { onClose }: { onClose: () => void } = $props();
</script>

<div class="clip-pop clip-pop--shortcuts" role="dialog" aria-label="快捷键速查">
  <div class="clip-pop-head">
    <div><h2 class="clip-pop-title">快捷键速查</h2><p class="clip-pop-sub">条内固定口径 · 焦点在搜索框时字符与空格输入优先</p></div>
    <button type="button" class="clip-pop-close" aria-label="关闭快捷键速查" onclick={onClose}>×</button>
  </div>
  <div class="clip-pop-body"><div class="clip-keys-grid">
    <div class="clip-keys-group"><h3>选择与导航</h3>
      <div class="clip-krow"><span class="keys"><kbd>←</kbd><kbd>→</kbd></span><span class="desc">选择上一张 / 下一张</span></div>
      <div class="clip-krow"><span class="keys"><kbd>↑</kbd><kbd>↓</kbd></span><span class="desc">同 ← / →</span></div>
      <div class="clip-krow"><span class="keys"><kbd>Home</kbd><kbd>End</kbd></span><span class="desc">首张 / 末张</span></div>
      <div class="clip-krow"><span class="keys"><kbd>滚轮/触摸板</kbd></span><span class="desc">移动选中 · 40px 步进 · 90ms 冷却</span></div>
      <div class="clip-krow"><span class="keys"><kbd>Tab</kbd></span><span class="desc">切换搜索框 / 卡片区</span></div>
      <div class="clip-krow"><span class="keys"><kbd>⌘</kbd><kbd>←/→</kbd></span><span class="desc">切换集合</span></div>
    </div>
    <div class="clip-keys-group"><h3>粘贴与快贴</h3>
      <div class="clip-krow"><span class="keys"><kbd>↵</kbd></span><span class="desc">粘贴到前台光标</span></div>
      <div class="clip-krow"><span class="keys"><kbd>⌥</kbd><kbd>↵</kbd></span><span class="desc">纯文本粘贴</span></div>
      <div class="clip-krow"><span class="keys"><kbd>⌘</kbd><kbd>↵</kbd></span><span class="desc">仅复制并关闭</span></div>
      <div class="clip-krow"><span class="keys"><kbd>⌘</kbd><kbd>1–9</kbd></span><span class="desc">快贴第 N 张</span></div>
      <div class="clip-krow"><span class="keys"><kbd>⌥</kbd><kbd>⌘</kbd><kbd>1–9</kbd></span><span class="desc">纯文本快贴第 N 张</span></div>
    </div>
    <div class="clip-keys-group"><h3>预览与管理</h3>
      <div class="clip-krow"><span class="keys"><kbd>空格</kbd></span><span class="desc">打开 / 关闭预览</span></div>
      <div class="clip-krow"><span class="keys"><kbd>⌘D</kbd></span><span class="desc">收藏 toggle · 不重排</span></div>
      <div class="clip-krow"><span class="keys"><kbd>⌘E</kbd><kbd>⌘R</kbd></span><span class="desc">编辑文本 / 重命名</span></div>
      <div class="clip-krow"><span class="keys"><kbd>⌘S</kbd></span><span class="desc">把选中文本存为片段</span></div>
      <div class="clip-krow"><span class="keys"><kbd>Delete</kbd></span><span class="desc">移入最近删除</span></div>
      <div class="clip-krow"><span class="keys"><kbd>⌘T</kbd></span><span class="desc">暂停 / 恢复监听</span></div>
      <div class="clip-krow"><span class="keys"><kbd>⌘Z</kbd></span><span class="desc">撤销最近一次删除</span></div>
      <div class="clip-krow"><span class="keys"><kbd>Esc</kbd></span><span class="desc">预览 → 清搜索 → 清筛选 → 关闭</span></div>
    </div>
  </div></div>
</div>
