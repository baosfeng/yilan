import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { isMockMode } from "./lib/mock";

// 纯浏览器 mock 预览：给 html 挂 is-mock，用模拟壁纸衬托半透明材质（真实 app 里 body 透明，透出系统毛玻璃）。
if (isMockMode) document.documentElement.classList.add("is-mock");

const app = mount(App, { target: document.getElementById("app")! });

export default app;
