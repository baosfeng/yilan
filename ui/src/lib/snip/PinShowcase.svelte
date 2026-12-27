<script lang="ts">
  /** dev mock 原型预览：贴图窗口（13-pin-window）/ 右键菜单（14-pin-menu）。
   *  真机贴图窗是原生 NSPanel + NSImageView（apps/yilan-desktop/src/snip/pin_window.rs），不走 WebView；
   *  本组件仅用于浏览器 mock 下逐视图对照原型（带原型 data-od-id 锚点），不参与生产路径。 */
  import { mockDesktopImage } from "./devmock";
  interface Props { view?: "window" | "menu" }
  let { view = "window" }: Props = $props();
  const menu = $derived(view === "menu");
</script>

<div class="rd rd-snip snip-free" data-od-id={menu ? "pmenu-root" : "pwin-root"}>
  <div class="snip-desk" data-od-id={menu ? "pmenu-desk" : "pwin-desk"} aria-hidden="true">
    <img class="snip-backdrop" src={mockDesktopImage()} alt="" />
  </div>
  {#if menu}
    <div class="pin-win is-focus" data-pin data-id="1" data-kind="image" data-od-id="pmenu-pin" style="left:210px;top:150px;width:420px;height:280px">
      <div class="pin-surface" data-od-id="pmenu-pin-surface"><div class="pin-shot">
        <div class="ps-t"><b>系统</b><span>采样 1s · 486 进程</span></div>
        <div class="ps-v"><b>38.2%</b><span>CPU · 24h</span></div>
        <svg viewBox="0 0 380 84" preserveAspectRatio="none" aria-hidden="true"><path d="M0 64 L30 54 L60 60 L90 40 L120 48 L150 30 L180 42 L210 24 L240 36 L270 18 L300 30 L330 16 L360 26 L380 20" fill="none" stroke="var(--accent)" stroke-width="2.2" stroke-linejoin="round" stroke-linecap="round" /></svg>
        <div class="ps-foot"><span>GPU 24%</span><span>内存 82%</span><span>负载 2.14</span></div>
      </div></div>
      <span class="pin-hd nw"></span><span class="pin-hd ne"></span><span class="pin-hd se"></span><span class="pin-hd sw"></span>
      <span class="pin-tag">#1 图片贴图 · 设计参考</span>
    </div>
  {:else}
    <div class="pin-win" data-pin data-id="1" data-kind="image" data-group="设计参考" data-od-id="pwin-image" style="left:64px;top:92px;width:390px;height:252px">
      <div class="pin-surface" data-od-id="pwin-image-surface"><div class="pin-shot">
        <div class="ps-t"><b>系统</b><span>采样 1s · 486 进程</span></div>
        <div class="ps-v"><b>38.2%</b><span>CPU · 24h</span></div>
        <svg viewBox="0 0 360 80" preserveAspectRatio="none" aria-hidden="true"><path d="M0 62 L30 54 L60 58 L90 40 L120 46 L150 30 L180 40 L210 24 L240 34 L270 18 L300 28 L330 16 L360 24" fill="none" stroke="var(--accent)" stroke-width="2.2" stroke-linejoin="round" stroke-linecap="round" /></svg>
        <div class="ps-foot"><span>GPU 24%</span><span>内存 82%</span><span>负载 2.14</span></div>
      </div></div>
      <span class="pin-hd nw"></span><span class="pin-hd ne"></span><span class="pin-hd se"></span><span class="pin-hd sw"></span>
      <span class="pin-tag">#1 图片贴图 · 设计参考</span>
    </div>
    <div class="pin-win" data-pin data-id="2" data-kind="color" data-through="1" data-od-id="pwin-color" style="left:748px;top:108px;width:220px;height:148px">
      <div class="pin-surface"><div class="pin-colorpin"><b>颜色贴图 #2</b><span>#0A84FF</span><small>已复制 · 可直接粘贴</small></div></div>
      <span class="pin-hd nw"></span><span class="pin-hd ne"></span><span class="pin-hd se"></span><span class="pin-hd sw"></span>
      <span class="pin-tag">#2 颜色贴图</span>
      <span class="pin-through" data-od-id="pwin-through-tag">点击穿透中 · 右键找回</span>
    </div>
    <div class="pin-win" data-pin data-id="3" data-kind="text" data-group="设计参考" data-od-id="pwin-text" style="left:560px;top:452px;width:300px;height:176px">
      <div class="pin-surface"><div class="pin-textpin"><b>文本贴图 #3</b><p>验收记录：截图完成后按空格再标注，贴图会浮在最上层，方便对照修改。</p><span class="src">来自剪贴板 · 文本</span></div></div>
      <span class="pin-hd nw"></span><span class="pin-hd ne"></span><span class="pin-hd se"></span><span class="pin-hd sw"></span>
      <span class="pin-tag">#3 文本贴图 · 设计参考</span>
    </div>
    <div class="pin-win" data-pin data-id="4" data-kind="file" data-od-id="pwin-file" style="left:866px;top:420px;width:330px;height:132px">
      <div class="pin-surface"><div class="pin-filepin">
        <span class="fi"><svg viewBox="0 0 24 24"><path d="M6 3h8l4 4v14H6zM14 3v4h4" /><path d="M9 13h6M9 17h4" /></svg></span>
        <div class="fm"><b>Snipaste_2026-12-23_21-36-12.png</b><span>1.2 MB · 1280 × 800 px</span></div>
      </div></div>
      <span class="pin-hd nw"></span><span class="pin-hd ne"></span><span class="pin-hd se"></span><span class="pin-hd sw"></span>
      <span class="pin-tag">#4 文件贴图</span>
    </div>
    <div class="pin-ctx" hidden role="menu" aria-label="贴图右键菜单" data-od-id="pwin-ctx">
      <div class="pm-head" data-od-id="pwin-ctx-head">图片贴图 #1</div>
      <button type="button" class="pm-item" data-od-id="pwin-item-copy"><span class="k">复制来源文本</span><span class="kbd">⌘⇧C</span></button>
      <a class="pm-item" href="?overlay=demo&display=0&scale=1&demo=pin-edit&pinEdit=1" data-od-id="pwin-item-reannotate" style="text-decoration:none;color:inherit"><span class="k">贴图再标注</span><span class="kbd">空格</span></a>
      <div class="pm-sep" data-od-id="pwin-sep"></div>
    </div>
  {/if}
  {#if menu}
    <div class="pin-ctx" role="menu" aria-label="贴图右键菜单" data-od-id="pmenu-ctx" style="left:648px;top:118px">
      <div class="pm-head" data-od-id="pmenu-ctx-head">图片贴图 #1 · 420 × 280 pt · 分组 设计参考</div>
      <button type="button" class="pm-item" data-od-id="pmenu-item-copyimage"><span class="k">复制图像</span><span class="kbd">⌘C</span></button>
      <button type="button" class="pm-item" data-od-id="pmenu-item-save"><span class="k">保存…</span><span class="kbd">⌘S</span></button>
      <button type="button" class="pm-item" data-od-id="pmenu-item-copy"><span class="k">复制来源文本</span><span class="kbd">⌘⇧C</span></button>
      <a class="pm-item" href="?overlay=demo&display=0&scale=1&demo=pin-edit&pinEdit=1" data-od-id="pmenu-item-reannotate" style="text-decoration:none;color:inherit"><span class="k">贴图再标注</span><span class="kbd">空格</span></a>
      <button type="button" class="pm-item" data-od-id="pmenu-item-through"><span class="k">点击穿透</span><span class="kbd">右键切换</span></button>
      <div class="pm-sep"></div>
      <div class="pm-group" data-od-id="pmenu-group-1">缩放与透明度</div>
      <button type="button" class="pm-item" data-od-id="pmenu-item-zoomin"><span class="k">放大</span><span class="kbd">+</span></button>
      <button type="button" class="pm-item" data-od-id="pmenu-item-zoomout"><span class="k">缩小</span><span class="kbd">−</span></button>
      <button type="button" class="pm-item" data-od-id="pmenu-item-opless"><span class="k">透明度 −0.1</span><span class="kbd">⌃ + −</span></button>
      <button type="button" class="pm-item" data-od-id="pmenu-item-opmore"><span class="k">透明度 +0.1</span><span class="kbd">⌃ + +</span></button>
      <button type="button" class="pm-item" data-od-id="pmenu-item-reset"><span class="k">重置缩放与透明度</span><span class="kbd">中键</span></button>
      <div class="pm-sep"></div>
      <div class="pm-group">变换与滤镜</div>
      <div class="pm-row" data-od-id="pmenu-row-1">
        <button type="button" class="pm-item"><span class="k">旋转 90° 顺时针</span><span class="kbd">1</span></button>
        <button type="button" class="pm-item"><span class="k">逆时针</span><span class="kbd">2</span></button>
      </div>
      <div class="pm-row">
        <button type="button" class="pm-item"><span class="k">镜像 · 水平</span><span class="kbd">3</span></button>
        <button type="button" class="pm-item"><span class="k">垂直</span><span class="kbd">4</span></button>
      </div>
      <div class="pm-row">
        <button type="button" class="pm-item"><span class="k">滤镜 · 灰度</span><span class="kbd">5</span></button>
        <button type="button" class="pm-item"><span class="k">反色</span><span class="kbd">6</span></button>
      </div>
      <div class="pm-sep"></div>
      <div class="pm-group">分组 · 设计参考</div>
      <button type="button" class="pm-item" data-od-id="pmenu-item-grouphide"><span class="k">隐藏分组</span><span class="kbd">同组一起</span></button>
      <button type="button" class="pm-item" data-od-id="pmenu-item-closegroup"><span class="k">关闭分组内全部贴图</span></button>
      <button type="button" class="pm-item danger" data-od-id="pmenu-item-closepin"><span class="k">关闭贴图（恢复池）</span><span class="kbd">⌘W / Esc</span></button>
      <button type="button" class="pm-item danger"><span class="k">销毁贴图（不进恢复池）</span><span class="kbd">⇧Esc</span></button>
      <div class="pm-sep"></div>
      <button type="button" class="pm-item" data-od-id="pmenu-item-restore" disabled title="当前没有已关闭的贴图"><span class="k">恢复已关闭贴图</span><span class="kbd">⌃⇧V</span></button>
    </div>
    <div class="pin-help" data-od-id="pmenu-help" style="bottom:14px"><span>⌘C 复制图像 · ⌘S 保存 · ⌘W/Esc 关闭 · ⇧Esc 销毁 · 空格 再标注 · ± 缩放 · ⌃± 透明度 · 1–6 变换 · ⌃⇧V 找回穿透</span></div>
  {:else}
    <div class="pin-help"><span>滚轮 缩放 · ⌃+滚轮 透明度 · 空格 再标注 · 右键 菜单</span><button type="button" class="ph-x" aria-label="收起快捷键提示">×</button></div>
  {/if}
  {#if menu}
    <button type="button" class="snip-chip" hidden data-od-id="pmenu-restore" style="position:absolute;z-index:62;left:50%;bottom:56px;transform:translateX(-50%);border:0">恢复贴图 #1（⌃⇧V）</button>
    <button type="button" class="snip-chip" hidden data-od-id="pmenu-reopen" style="position:absolute;z-index:62;left:50%;bottom:56px;transform:translateX(-50%);border:0">右键贴图重新打开菜单</button>
  {/if}
  <div class="snip-toast top" role="status" aria-live="polite" data-od-id={menu ? "pmenu-toast" : "pwin-toast"}></div>
</div>
