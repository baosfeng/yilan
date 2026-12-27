import { mount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import "./app.css";
import App from "./App.svelte";
import { isMockMode } from "./lib/mock";

// 纯浏览器 mock 预览：给 html 挂 is-mock，用模拟壁纸衬托半透明材质（真实 app 里 body 透明，透出系统毛玻璃）。
if (isMockMode) document.documentElement.classList.add("is-mock");

const app = mount(App, { target: document.getElementById("app")! });

// 真机诊断：JS 未捕获异常与 console.error 写进进程日志（mock 预览不调用 invoke）。
if (!isMockMode) {
  const report = (message: string) => {
    try {
      void invoke("frontend_log", { message }).catch(() => undefined);
    } catch {
      // 非 Tauri 环境忽略
    }
  };
  window.addEventListener("error", (event) => {
    report(`error: ${event.message} @ ${event.filename}:${event.lineno}`);
  });
  window.addEventListener("unhandledrejection", (event) => {
    report(`unhandledrejection: ${String(event.reason)}`);
  });
  const originalError = console.error.bind(console);
  console.error = (...args: unknown[]) => {
    originalError(...args);
    report(`console.error: ${args.map((item) => (item instanceof Error ? `${item.message}\n${item.stack ?? ""}` : String(item))).join(" ")}`);
  };
}

export default app;
