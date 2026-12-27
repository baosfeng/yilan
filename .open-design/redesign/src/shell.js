/* 一览 · 重设计原型底座脚本（core 维护）
   - 默认浅色；?theme=dark 或 dock 主题按钮切换
   - 页签 / ? 按钮 / 返回索引链接保留 ?theme=dark
   - 仅处理底座壳层，不触碰片段内部状态 */
(function () {
  var root = document.documentElement;

  function currentTheme() {
    return root.getAttribute("data-theme") === "dark" ? "dark" : "light";
  }

  function readQueryTheme() {
    try {
      var q = new URLSearchParams(location.search).get("theme");
      return q === "dark" ? "dark" : q === "light" ? "light" : null;
    } catch (e) { return null; }
  }

  function syncUrl(theme) {
    try {
      var url = new URL(location.href);
      if (theme === "dark") url.searchParams.set("theme", "dark");
      else url.searchParams.delete("theme");
      history.replaceState(null, "", url.pathname + url.search + url.hash);
    } catch (e) { /* file:// 环境忽略 */ }
  }

  function syncChrome() {
    var dark = currentTheme() === "dark";
    var label = dark ? "当前深色，点击切换到浅色" : "当前浅色，点击切换到深色";
    document.querySelectorAll("[data-rd-theme-toggle]").forEach(function (btn) {
      btn.setAttribute("aria-pressed", dark ? "true" : "false");
      btn.setAttribute("title", label);
      btn.setAttribute("aria-label", label);
    });
    document.querySelectorAll("a[data-rd-keep-theme]").forEach(function (a) {
      if (!a.dataset.rdBaseHref) a.dataset.rdBaseHref = a.getAttribute("href") || "";
      var base = a.dataset.rdBaseHref;
      var hashAt = base.indexOf("#");
      var hash = hashAt >= 0 ? base.slice(hashAt) : "";
      var pathPart = hashAt >= 0 ? base.slice(0, hashAt) : base;
      var qAt = pathPart.indexOf("?");
      var pathOnly = qAt >= 0 ? pathPart.slice(0, qAt) : pathPart;
      a.setAttribute("href", dark ? pathOnly + "?theme=dark" + hash : pathOnly + hash);
    });
  }

  function applyTheme(theme, writeUrl) {
    root.setAttribute("data-theme", theme === "dark" ? "dark" : "light");
    if (writeUrl) syncUrl(theme);
    syncChrome();
  }

  var qt = readQueryTheme();
  if (qt) root.setAttribute("data-theme", qt);
  else if (!root.getAttribute("data-theme")) root.setAttribute("data-theme", "light");

  document.addEventListener("click", function (e) {
    var btn = e.target && e.target.closest ? e.target.closest("[data-rd-theme-toggle]") : null;
    if (!btn) return;
    applyTheme(currentTheme() === "dark" ? "light" : "dark", true);
  });

  document.addEventListener("keydown", function (e) {
    if (e.key !== "?" || e.ctrlKey || e.metaKey || e.altKey) return;
    var t = e.target;
    if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable)) return;
    var link = document.querySelector("a.rd-q[href]");
    if (link) { e.preventDefault(); window.location.href = link.getAttribute("href"); }
  });

  // ---------- M24：主面板快捷键（⌘1–4 切页签 · ⌘R 刷新 · Esc 收起 · ⚙ 设置入口）原型演示 ----------
  var toastTimer = 0;
  function showToast(win, text) {
    if (!win) return;
    var el = win.querySelector(".rd-toast");
    if (!el) {
      el = document.createElement("div");
      el.className = "rd-toast";
      el.setAttribute("role", "status");
      el.setAttribute("aria-live", "polite");
      el.setAttribute("data-rd-chrome", "demo-only");
      win.appendChild(el);
    }
    el.textContent = text;
    el.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { el.hidden = true; }, 2000);
  }

  function overlayOpen(win) {
    return !!win.querySelector(".g-layer:not([hidden]), .onb-layer:not([hidden])");
  }

  function collapsedHost(win) {
    var el = win.querySelector(".rd-collapsed");
    if (el) return el;
    el = document.createElement("div");
    el.className = "rd-collapsed";
    el.hidden = true;
    el.setAttribute("data-rd-chrome", "demo-only");
    el.innerHTML = '<svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><rect x="1.8" y="2.6" width="12.4" height="8.4" rx="1.8"/><path d="M5.2 13.4h5.6M8 11v2.4"/></svg>'
      + '<h2>面板已收起</h2>'
      + '<p>Esc 逐层关闭：浮层 → 详情返回 → 主屏收起面板。实际应用由 App 层隐藏窗口；再次唤起用托盘或全局热键（原型演示）。</p>'
      + '<button type="button" data-rd-restore>恢复面板</button>';
    win.appendChild(el);
    el.querySelector("[data-rd-restore]").addEventListener("click", function () { restore(win); });
    return el;
  }

  function collapse(win) {
    var el = collapsedHost(win);
    el.hidden = false;
    win.classList.add("rd-win-collapsed");
    var btn = el.querySelector("[data-rd-restore]");
    if (btn) btn.focus({ preventScroll: true });
  }

  function restore(win) {
    var el = win.querySelector(".rd-collapsed");
    if (el) el.hidden = true;
    win.classList.remove("rd-win-collapsed");
    var tab = win.querySelector('.rd-tab[aria-selected="true"]:not([aria-disabled="true"])');
    if (tab) tab.focus({ preventScroll: true });
  }

  document.addEventListener("click", function (e) {
    var btn = e.target && e.target.closest ? e.target.closest("[data-rd-settings]") : null;
    if (!btn) return;
    var win = btn.closest(".rd-win");
    if (!win) return;
    showToast(win, "打开设置（⌘, · 原型演示：设置窗由 M17 设置原型承载）");
  });

  document.addEventListener("keydown", function (e) {
    if (e.defaultPrevented) return;
    if (e.isComposing || e.keyCode === 229) return;
    var win = document.querySelector(".rd-win");
    if (!win) return;
    var mod = e.metaKey || e.ctrlKey;
    if (e.key === "Escape" && !mod && !e.altKey) {
      if (overlayOpen(win)) return;
      e.preventDefault();
      if (win.classList.contains("rd-win-collapsed")) restore(win);
      else collapse(win);
      return;
    }
    if (mod && !e.shiftKey && !e.altKey && /^[1-4]$/.test(e.key)) {
      if (overlayOpen(win)) return;
      var tab = win.querySelectorAll(".rd-tab")[parseInt(e.key, 10) - 1];
      if (!tab) return;
      e.preventDefault();
      var href = tab.getAttribute("href");
      if (tab.tagName === "A" && href) window.location.href = href;
      else showToast(win, "该页签当前不可用（原型演示）");
      return;
    }
    if (mod && !e.shiftKey && !e.altKey && (e.key === "r" || e.key === "R")) {
      if (overlayOpen(win)) return;
      e.preventDefault();
      var rf = win.querySelector("[data-refresh]");
      if (rf) rf.click();
      else showToast(win, "已刷新当前页（⌘R · 原型演示）");
      return;
    }
    if (mod && !e.shiftKey && !e.altKey && e.key === ",") {
      e.preventDefault();
      showToast(win, "打开设置（⌘, · 原型演示：设置窗由 M17 设置原型承载）");
    }
  });

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", syncChrome);
  else syncChrome();
})();
