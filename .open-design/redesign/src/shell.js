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

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", syncChrome);
  else syncChrome();
})();
