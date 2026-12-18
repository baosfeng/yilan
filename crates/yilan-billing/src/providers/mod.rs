//! 16 家 provider 的解码入口。

pub mod amp;
pub mod claude;
pub mod codex;
pub mod copilot;
pub mod cursor;
pub mod deepseek;
pub mod deepseek_platform;
pub mod devin;
pub mod gemini;
pub mod grok;
pub mod moonshot;
pub mod muse;
pub mod ollama;
pub mod open_design;
pub mod opencode_go;
pub mod openrouter;
pub mod zai;

use crate::decode::Decoded;
use crate::error::DecodeError;

/// 按 kind 分发到纯函数解码器（Moonshot 的币种由调用方用 `moonshot::decode_for` 指定）。
pub fn decode(kind: &str, body: &str) -> Result<Decoded, DecodeError> {
    match kind {
        "amp" => amp::decode(body),
        "claude" => claude::decode(body),
        "codex" => codex::decode(body),
        "cursor" => cursor::decode(body),
        "deepseek" => deepseek::decode(body),
        "devin" => devin::decode(body),
        "moonshot" => moonshot::decode(body),
        "muse" => muse::decode(body),
        "openrouter" => openrouter::decode(body),
        "ollama" => ollama::decode_balance(body),
        "open-design" => open_design::decode(body),
        "opencode-go" => opencode_go::decode(body),
        "copilot" => copilot::decode(body),
        "gemini" => gemini::decode(body),
        "zai" => zai::decode(body),
        "grok" => grok::decode(body),
        other => Err(DecodeError::invalid(format!("未知的 provider: {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_kind_is_invalid() {
        let error = decode("nope", "{}").unwrap_err();
        assert_eq!(error.kind_str(), "invalid");
    }

    #[test]
    fn every_kind_has_a_decoder_that_rejects_empty_body() {
        // 空对象对每家都是「缺字段」而不是「0 额度」；
        // Open Design 例外：缺 eligible 按「未开通」处理（forbidden），同样是明确失败。
        for kind in crate::kinds::KINDS.iter().map(|kind| kind.kind_id) {
            let error = decode(kind, "{}").unwrap_err();
            let expected = if kind == "open-design" {
                "forbidden"
            } else {
                "invalid"
            };
            assert_eq!(error.kind_str(), expected, "{kind} 对空响应应明确失败");
        }
    }
}
