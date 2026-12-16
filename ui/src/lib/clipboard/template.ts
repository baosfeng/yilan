/// 片段占位符渲染（M12.6）：UI mock 用的 JS 镜像，口径与 core `template.rs` 一致。
function pad(value: number): string {
  return String(value).padStart(2, "0");
}

const WEEKDAYS = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];

/// 渲染 `{{date}}` / `{{time}}` / `{{datetime}}` / `{{timestamp}}` / `{{weekday}}`；
/// 大小写不敏感、内部空白忽略；未知占位符与不完整 `{{` 原样保留。
export function renderTemplate(body: string, now: Date = new Date()): string {
  const date = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
  const time = `${pad(now.getHours())}:${pad(now.getMinutes())}`;
  function value(token: string): string | null {
    switch (token.trim().toLowerCase()) {
      case "date": return date;
      case "time": return time;
      case "datetime": return `${date} ${time}`;
      case "timestamp": return String(Math.floor(now.getTime() / 1000));
      case "weekday": return WEEKDAYS[now.getDay()];
      default: return null;
    }
  }
  let out = "";
  let rest = body;
  for (;;) {
    const start = rest.indexOf("{{");
    if (start < 0) {
      out += rest;
      break;
    }
    out += rest.slice(0, start);
    const after = rest.slice(start + 2);
    const end = after.indexOf("}}");
    if (end < 0) {
      out += rest.slice(start);
      break;
    }
    const raw = rest.slice(start, start + 2 + end + 2);
    out += value(after.slice(0, end)) ?? raw;
    rest = after.slice(end + 2);
  }
  return out;
}
