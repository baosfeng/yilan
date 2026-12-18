//! 非 macOS：没有本地 OCR 实现，返回明确的「不支持」错误。

use yilan_core::ocr::{EffectiveOcrOptions, OcrError, OcrOutput};

/// 始终返回 [`OcrError::Unsupported`]；不 panic、不伪造空结果。
pub fn recognize_data(
    _data: &[u8],
    _width: u32,
    _height: u32,
    _options: &EffectiveOcrOptions,
) -> Result<OcrOutput, OcrError> {
    Err(OcrError::Unsupported)
}
