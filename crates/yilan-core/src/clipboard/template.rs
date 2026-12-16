//! 片段占位符模板（M12.6）：纯函数，时区偏移由调用方传入（core 不读系统时钟）。

use time::{OffsetDateTime, UtcOffset, Weekday};

/// 渲染时间上下文：Unix 秒 + 本地时区相对 UTC 的偏移秒数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemplateContext {
    pub epoch_secs: i64,
    pub offset_secs: i32,
}

impl TemplateContext {
    pub fn new(epoch_secs: i64, offset_secs: i32) -> Self {
        Self {
            epoch_secs,
            offset_secs,
        }
    }

    fn local(self) -> OffsetDateTime {
        let offset = UtcOffset::from_whole_seconds(self.offset_secs).unwrap_or(UtcOffset::UTC);
        OffsetDateTime::from_unix_timestamp(self.epoch_secs)
            .unwrap_or(OffsetDateTime::UNIX_EPOCH)
            .to_offset(offset)
    }
}

fn weekday_cn(day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => "周一",
        Weekday::Tuesday => "周二",
        Weekday::Wednesday => "周三",
        Weekday::Thursday => "周四",
        Weekday::Friday => "周五",
        Weekday::Saturday => "周六",
        Weekday::Sunday => "周日",
    }
}

fn replacement(token: &str, ctx: TemplateContext) -> Option<String> {
    let local = ctx.local();
    let date = format!(
        "{:04}-{:02}-{:02}",
        local.year(),
        u8::from(local.month()),
        local.day()
    );
    let time = format!("{:02}:{:02}", local.hour(), local.minute());
    match token.trim().to_ascii_lowercase().as_str() {
        "date" => Some(date),
        "time" => Some(time),
        "datetime" => Some(format!("{date} {time}")),
        "timestamp" => Some(ctx.epoch_secs.to_string()),
        "weekday" => Some(weekday_cn(local.weekday()).to_string()),
        _ => None,
    }
}

/// 渲染片段正文：`{{date}}` 等占位符大小写不敏感、内部首尾空白忽略；
/// 未知占位符与不完整 `{{` 原样保留。
pub fn render_template(body: &str, ctx: TemplateContext) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let token = &after[..end];
                let raw = &rest[start..start + 2 + end + 2];
                match replacement(token, ctx) {
                    Some(value) => out.push_str(&value),
                    None => out.push_str(raw),
                }
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// 当前时刻的渲染快捷方式（调用方用平台 clock 取本地偏移）。
pub fn render_now(body: &str, epoch_secs: i64, offset_secs: i32) -> String {
    render_template(body, TemplateContext::new(epoch_secs, offset_secs))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2024-01-02 03:04:05 +08:00（周二）。
    const EPOCH: i64 = 1_704_135_845;
    const CST: i32 = 8 * 3600;

    #[test]
    fn all_documented_placeholders_render_in_local_time() {
        let body = "{{date}} {{time}} {{datetime}} {{timestamp}} {{weekday}}";
        let out = render_template(body, TemplateContext::new(EPOCH, CST));
        assert_eq!(out, "2024-01-02 03:04 2024-01-02 03:04 1704135845 周二");
    }

    #[test]
    fn offset_changes_calendar_day_and_weekday() {
        let body = "{{date}} {{time}} {{weekday}}";
        assert_eq!(
            render_template(body, TemplateContext::new(EPOCH, 0)),
            "2024-01-01 19:04 周一"
        );
    }

    #[test]
    fn placeholders_are_case_insensitive_and_tolerate_inner_spaces() {
        let body = "[{{ DATE }}|{{Time }}|{{  DateTime}}|{{ WeekDay }}]";
        assert_eq!(
            render_template(body, TemplateContext::new(EPOCH, CST)),
            "[2024-01-02|03:04|2024-01-02 03:04|周二]"
        );
    }

    #[test]
    fn unknown_and_incomplete_tokens_are_left_verbatim() {
        let body = "a {{unknown}} b {{ {{date}} c {{date";
        assert_eq!(
            render_template(body, TemplateContext::new(EPOCH, CST)),
            "a {{unknown}} b {{ {{date}} c {{date"
        );
        assert_eq!(
            render_template("plain", TemplateContext::new(EPOCH, CST)),
            "plain"
        );
        assert_eq!(render_template("", TemplateContext::new(EPOCH, CST)), "");
    }

    #[test]
    fn render_now_delegates_with_offset() {
        assert_eq!(render_now("{{datetime}}", EPOCH, CST), "2024-01-02 03:04");
    }
}
