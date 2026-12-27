<script lang="ts">
  /** 原型 17-snip-spec（唯一规格页，data-demo-only，不进产品）：仅 dev mock 直达 ?demo=spec。 */
  const tools = ["选择", "矩形", "椭圆", "箭头", "直线", "画笔", "文字", "序号", "马赛克", "模糊", "高亮", "聚光", "水印", "放大", "气泡", "擦除", "裁剪", "取色"];
</script>

<div class="rd rd-snip snip-free" data-od-id="sspec-root">
  <div class="spec-wrap">
    <div class="spec-head">
      <h2>截图 · 交互规格速查</h2>
      <span class="spec-badge">data-demo-only · 不进产品</span>
      <span class="spec-badge warn">唯一规格页</span>
      <span class="sp"></span>
      <p>口径：ui/src/lib/snip/Overlay.svelte · Toolbar.svelte · OcrPanel.svelte · SnipPage.svelte · tools.ts · keys.ts · ocr.ts</p>
    </div>
    <div class="spec-grid">
      <section class="spec-card">
        <div class="spec-h"><span class="dot"></span>热键默认值<span class="num">6 + 2</span></div>
        <div class="spec-kv">
          <div class="spec-line"><span class="k"><kbd>⌃⇧S</kbd></span><span class="v">区域截图（拖拽框选 / 单击窗口）</span></div>
          <div class="spec-line"><span class="k"><kbd>⌃⇧W</kbd></span><span class="v">窗口截图（窗口 / 控件吸附）</span></div>
          <div class="spec-line"><span class="k"><kbd>⌃⇧F</kbd></span><span class="v">全屏截图（整屏立即完成）</span></div>
          <div class="spec-line"><span class="k"><kbd>⌃⇧L</kbd></span><span class="v">滚动长截图（自动 / 手动 / 向上）</span></div>
          <div class="spec-line"><span class="k"><kbd>⌃⇧O</kbd></span><span class="v">OCR 识别（本地 Vision）</span></div>
          <div class="spec-line"><span class="k"><kbd>⌃⇧P</kbd></span><span class="v">贴图：截图 / 剪贴板内容钉在屏幕上</span></div>
          <div class="spec-line"><span class="k"><kbd>⌃⇧V</kbd></span><span class="v">找回穿透贴图 · 恢复最近关闭的 1 张</span></div>
        </div>
        <div class="spec-note"><b>热键可改</b>：在设置 →「截图与贴图」按 6 个动作逐项配置；贴图窗 ⌃⇧V 找回穿透固定。</div>
      </section>
      <section class="spec-card">
        <div class="spec-h"><span class="dot"></span>覆盖层键位<span class="num">keys.ts</span></div>
        <div class="spec-kv">
          <div class="spec-line"><span class="k"><kbd>Enter</kbd></span><span class="v">完成（保存并复制）；<kbd>⌘S</kbd> 保存 · <kbd>⌘C</kbd> 复制图像 · <kbd>⌘⇧C</kbd> 仅复制不保存</span></div>
          <div class="spec-line"><span class="k"><kbd>Esc</kbd></span><span class="v">取消截图 / 关闭 OCR 面板 / 关闭菜单；倒计时与滚动进行中 Esc 取消</span></div>
          <div class="spec-line"><span class="k"><kbd>F1</kbd></span><span class="v">切换键位提示层（默认显示）</span></div>
          <div class="spec-line"><span class="k"><kbd>Tab</kbd></span><span class="v">窗口层 ↔ 控件层；<kbd>⇧Tab</kbd> 上一个窗口（循环窗口）</span></div>
          <div class="spec-line"><span class="k"><kbd>⌘Z</kbd> <kbd>⌘Y</kbd></span><span class="v">撤销 / 重做（<kbd>⌘⇧Z</kbd> 亦为重做）；清空标注：按钮确认或 <kbd>⌘⌫</kbd></span></div>
          <div class="spec-line"><span class="k"><kbd>⌘O</kbd> / <kbd>空格</kbd></span><span class="v">OCR 当前选区或整屏；回移动模式 / 贴图再标注</span></div>
          <div class="spec-line"><span class="k"><kbd>Delete</kbd> <kbd>⌘D</kbd></span><span class="v">删除选中对象 / 复制对象；<kbd>⌘]</kbd> <kbd>⌘[</kbd> 层级</span></div>
        </div>
        <div class="spec-note"><b>Shift+点击</b> 多选区域（编号 1/2/3，已选再点移除）· Enter 拼合 · Esc 清空。</div>
      </section>
      <section class="spec-card">
        <div class="spec-h"><span class="dot"></span>工具条 · 18 工具<span class="num">Toolbar.svelte</span></div>
        <div class="spec-tools">
          {#each tools as tool, index (tool)}<span class="spec-tag" class:on={index === 0}>{tool}</span>{/each}
        </div>
        <div class="spec-kv">
          <div class="spec-line"><span class="k">颜色</span><span class="v">红 #FF3B30 · 橙 #FF9500 · 黄 #FFD60A · 绿 #34C759 · 蓝 #0A84FF · 紫 #BF5AF2 · 白 #FFFFFF · 墨 #1C1C1E</span></div>
          <div class="spec-line"><span class="k">线宽 / 字号</span><span class="v">2 / 4 / 8 pt · 14 / 18 / 24 px</span></div>
          <div class="spec-line"><span class="k">Aa 提示档</span><span class="v">0 图标+文字 → 1 仅图标+悬停 → 2 仅图标（Aa 循环）</span></div>
          <div class="spec-line"><span class="k">快捷动作</span><span class="v">贴纸⌘I 长截⌘L 识别⌘O 上传⌘U ｜ 撤销⌘Z 重做⌘Y</span></div>
          <div class="spec-line"><span class="k">底栏</span><span class="v">取消 · 仅复制 · 完成（pinEdit 隐藏长截图等）</span></div>
        </div>
        <div class="spec-note"><b>上下文选项行</b>：箭头三式 · 羽化 0/16/40 · 水印 / 九宫格 · 对象复制与层级 · 裁剪提示 · 平滑。</div>
      </section>
      <section class="spec-card">
        <div class="spec-h"><span class="dot"></span>放大镜 · 微调与新键位<span class="num">Magnifier · M24</span></div>
        <div class="spec-kv">
          <div class="spec-line"><span class="k">尺寸</span><span class="v">120 pt 镜头 · 8× 倍率 · 15 × 15 像素格（每格 8 px）</span></div>
          <div class="spec-line"><span class="k">读数</span><span class="v">坐标 X / Y · 色值 HEX 或 RGB · 当前色块 · 格式提示</span></div>
          <div class="spec-line"><span class="k">交互</span><span class="v">坐标与色值跟随光标；按住 <kbd>Shift</kbd> 在 HEX / RGB 间切换</span></div>
          <div class="spec-line"><span class="k">位置</span><span class="v">默认光标右下 26 pt，靠右 / 靠下自动翻到左上</span></div>
          <div class="spec-line"><span class="k"><kbd>←</kbd><kbd>↑</kbd><kbd>→</kbd><kbd>↓</kbd> / <kbd>⇧方向</kbd></span><span class="v">微调选区 / 选中标注 1px；Shift+方向 10px（夹在屏幕 / 选区内）；无选区无选中忽略</span></div>
          <div class="spec-line"><span class="k"><kbd>⌘L</kbd> <kbd>⌘I</kbd> <kbd>⌘U</kbd></span><span class="v">长截图 / 贴纸 / 上传；工具条按钮带 <code>tb-key</code> 徽标，title 同步</span></div>
          <div class="spec-line"><span class="k"><kbd>⌘⇧S</kbd></span><span class="v">另存为（打开保存对话框，不受快速保存路径设置限制）</span></div>
          <div class="spec-line"><span class="k">滚动中 <kbd>Enter</kbd> <kbd>Esc</kbd></span><span class="v">滚动截图进行中：Enter 手动完成 · Esc 取消</span></div>
          <div class="spec-line"><span class="k">裸字母</span><span class="v">V 选择 · R 矩形 · O 椭圆 · A 箭头 · L 直线 · F 画笔 · T 文字 · N 序号 · M 马赛克 · B 模糊 · H 高亮 · S 聚光 · W 水印 · G 放大 · P 气泡 · E 擦除 · X 裁剪 · C 取色</span></div>
        </div>
        <div class="spec-note"><b>取色</b>：C 进入取色工具，Alt 取色；已复制 #0A84FF 到剪贴板后可在快速动作卡看到提示。</div>
      </section>
      <section class="spec-card">
        <div class="spec-h"><span class="dot"></span>尺寸与交互口径<span class="num">design tokens</span></div>
        <div class="spec-kv">
          <div class="spec-line"><span class="k">画布 / HUD</span><span class="v">1280×800 桌面 · 全屏冻结覆盖层 · 深色 chrome（rgba(20,20,24,.94)）· 圆角 14–16</span></div>
          <div class="spec-line"><span class="k">强调色</span><span class="v">一个 #0A84FF 给选中 / 主操作；控件层高亮绿 #30D158</span></div>
          <div class="spec-line"><span class="k">字号 / 命中区</span><span class="v">最小 11px（正文 12–13）· 可点区 ≥28（关键 32）· 工具栏 44</span></div>
          <div class="spec-line"><span class="k">OCR 面板</span><span class="v">右浮层 372 px（生产 340）· 摘要 / 单行 / 1x·2x / 连续识别 / 全部马赛克二次确认 · <kbd>⌘C</kbd> 复制（选中时仅正文）/ <kbd>⌘A</kbd> 全选 / <kbd>Enter</kbd> 确认 / <kbd>Esc</kbd> 只关面板</span></div>
          <div class="spec-line"><span class="k">贴图窗口</span><span class="v">创建即 key window · <kbd>⌘C</kbd> 复制图像 · <kbd>⌘S</kbd> 保存 · <kbd>⌘W</kbd>/<kbd>Esc</kbd> 关闭 · <kbd>⇧Esc</kbd> 销毁 · 空格 再标注 · ± 缩放 · ⌃± 透明度 · 中键重置 · 1–6 变换 · ⌃⇧V 找回 · 右键菜单独立项：放大（+）/ 缩小（−）/ 重置（中键）/ 恢复（⌃⇧V），含禁用态</span></div>
        </div>
        <div class="spec-note"><b>快速动作卡</b>：默认 showQuickActions=true（截后出现）· 打开后焦点在主按钮 · 1–9 触发对应动作（每个动作显示数字角标）· Esc 关闭 · 不会重复保存或复制。</div>
      </section>
      <section class="spec-card">
        <div class="spec-h"><span class="dot"></span>演示隔离说明<span class="num">demo-only</span></div>
        <div class="spec-kv">
          <div class="spec-line"><span class="k">标记</span><span class="v wrap"><code>data-demo-only="true"</code> · <code>data-od-id="demo-only:*"</code> · <code>data-rd-chrome="demo-only"</code></span></div>
          <div class="spec-line"><span class="k">演示控件</span><span class="v">状态切换（识别中 / 结果 / 连续识别 / 失败；进行中 / 已完成；有历史 / 空态；贴图再标注 / 历史重新标注）· 取色提示关闭 · 恢复分组显示 · 重新演示按钮</span></div>
          <div class="spec-line"><span class="k">隔离方式</span><span class="v">实现时按标记机械排除；演示状态不写入真实设置 / 剪贴板 / 磁盘</span></div>
          <div class="spec-line"><span class="k">跨视图</span><span class="v"><code>snip--*.html</code> 相对链接 + <code>data-rd-keep-theme</code> 保留深浅主题</span></div>
          <div class="spec-line"><span class="k">已作废</span><span class="v">panel--snip 旧截图页 · pin-manager / history-edit 432×560 详情页 · toolbar / magnifier / ocr-panel 规格页 → 已归档 .trash/2026-12-23-snip-old</span></div>
        </div>
        <div class="spec-note"><b>本页是唯一规格页</b>：不进产品界面；其余 17 个视图（含新增 overlay-hints 键位提示层）均为屏幕上的真实覆盖层 / 贴图 / 浮层形态，不出现右侧规格说明栏或卡片矩阵。</div>
      </section>
    </div>
    <div class="spec-foot">
      <span>所有视图：group=snip · kind=free · canvas=1280×800 · tab=none · domain=snip · 每张视图 light + dark 各一张截图</span>
      <span>源：<code>.open-design/redesign/src/views/snip/</code></span>
    </div>
  </div>
</div>
