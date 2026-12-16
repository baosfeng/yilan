//! macOS 实现：`VNRecognizeTextRequest`（accurate 级别、中英混合、本地识别不上传）。
//!
//! 与老仓 `VisionTextRecognizer.swift` 的口径一致：只要识别结果的前 1 个候选，
//! 连同置信度与归一化框一起交回；行归并、像素换算、隐私候选都在 `yilan-core::ocr`。

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::AllocAnyThread;
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
use objc2_vision::{
    VNImageOption, VNImageRequestHandler, VNRecognizeTextRequest, VNRequest,
    VNRequestTextRecognitionLevel,
};
use yilan_core::ocr::{NormRect, OcrError, OcrOutput, RawBlock};

/// 识别语言优先级：中文（简体）在前，英文兜底；Vision 会按图内文本自动选择。
const LANGUAGES: [&str; 2] = ["zh-Hans", "en-US"];

pub fn recognize_data(data: &[u8], width: u32, height: u32) -> Result<OcrOutput, OcrError> {
    let observations = run_request(data)?;

    let mut raw: Vec<RawBlock> = Vec::with_capacity(observations.len());
    for (text, confidence, bbox) in observations {
        raw.push(RawBlock {
            text,
            confidence,
            bbox,
        });
    }
    Ok(OcrOutput::assemble(width, height, raw))
}

/// 同步跑一次文字识别，返回 (文本, 置信度, 归一化框)。
fn run_request(data: &[u8]) -> Result<Vec<(String, f32, NormRect)>, OcrError> {
    // SAFETY: 全程在调用线程内同步执行；所有 Objective-C 对象都由 Retained 持有，
    // 传出去的引用只在本次调用栈内有效。
    unsafe {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        // 语言校对会纠正「l/1」「O/0」这类 OCR 常见混淆，中文下也生效。
        request.setUsesLanguageCorrection(true);
        // 默认下限是图高的 1/32，会把截图里的小字号整段丢掉。
        request.setMinimumTextHeight(0.0);

        let language_strings: Vec<Retained<NSString>> = LANGUAGES
            .iter()
            .map(|code| NSString::from_str(code))
            .collect();
        let language_refs: Vec<&NSString> = language_strings.iter().map(|item| &**item).collect();
        request.setRecognitionLanguages(&NSArray::from_slice(&language_refs));

        let image_data = NSData::with_bytes(data);
        let options = NSDictionary::<VNImageOption, AnyObject>::new();
        let handler = VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(),
            &image_data,
            &options,
        );
        let request_ref: &VNRequest = &request;
        handler
            .performRequests_error(&NSArray::from_slice(&[request_ref]))
            .map_err(|error| OcrError::Failed(error.localizedDescription().to_string()))?;

        let Some(observations) = request.results() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(observations.count());
        for index in 0..observations.count() {
            let observation = observations.objectAtIndex(index);
            let candidates = observation.topCandidates(1);
            if candidates.count() == 0 {
                continue;
            }
            let candidate = candidates.objectAtIndex(0);
            let bbox = observation.boundingBox();
            out.push((
                candidate.string().to_string(),
                candidate.confidence(),
                NormRect::new(
                    bbox.origin.x,
                    bbox.origin.y,
                    bbox.size.width,
                    bbox.size.height,
                ),
            ));
        }
        Ok(out)
    }
}
