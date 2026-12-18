//! macOS 实现：`VNRecognizeTextRequest`（accurate 级别、中英混合、本地识别不上传）
//! + `VNDetectBarcodesRequest`（条码 / 二维码，只回 payloadStringValue 非空的结果）。
//!
//! 文本口径与老仓 `VisionTextRecognizer.swift` 一致：只要识别结果的前 1 个候选，
//! 连同置信度与归一化框一起交回；行归并、像素换算、隐私候选都在 `yilan-core::ocr`。

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::AllocAnyThread;
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
use objc2_vision::{
    VNDetectBarcodesRequest, VNImageOption, VNImageRequestHandler, VNRecognizeTextRequest,
    VNRequest, VNRequestTextRecognitionLevel,
};
use yilan_core::ocr::{Barcode, EffectiveOcrOptions, NormRect, OcrError, OcrOutput, RawBlock};

pub fn recognize_data(
    data: &[u8],
    width: u32,
    height: u32,
    options: &EffectiveOcrOptions,
) -> Result<OcrOutput, OcrError> {
    let (observations, barcodes) = run_requests(data, &options.languages)?;
    let raw: Vec<RawBlock> = observations
        .into_iter()
        .map(|(text, confidence, bbox)| RawBlock {
            text,
            confidence,
            bbox,
        })
        .collect();
    Ok(OcrOutput::assemble(width, height, raw).with_barcodes(barcodes))
}

type TextObservation = (String, f32, NormRect);

/// 同步跑一次文字 + 条码识别（同一个 handler）。
fn run_requests(
    data: &[u8],
    languages: &[String],
) -> Result<(Vec<TextObservation>, Vec<Barcode>), OcrError> {
    // SAFETY: 全程在调用线程内同步执行；所有 Objective-C 对象都由 Retained 持有，
    // 传出去的引用只在本次调用栈内有效。
    unsafe {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        // 语言校对会纠正「l/1」「O/0」这类 OCR 常见混淆，中文下也生效。
        request.setUsesLanguageCorrection(true);
        // 默认下限是图高的 1/32，会把截图里的小字号整段丢掉。
        request.setMinimumTextHeight(0.0);

        let language_strings: Vec<Retained<NSString>> = languages
            .iter()
            .map(|code| NSString::from_str(code))
            .collect();
        let language_refs: Vec<&NSString> = language_strings.iter().map(|item| &**item).collect();
        request.setRecognitionLanguages(&NSArray::from_slice(&language_refs));

        // 默认 symbologies = 系统支持的全部条码类型（QR / Code128 / EAN 等）。
        let barcode_request = VNDetectBarcodesRequest::new();

        let image_data = NSData::with_bytes(data);
        let options = NSDictionary::<VNImageOption, AnyObject>::new();
        let handler = VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(),
            &image_data,
            &options,
        );
        let request_ref: &VNRequest = &request;
        let barcode_ref: &VNRequest = &barcode_request;
        handler
            .performRequests_error(&NSArray::from_slice(&[request_ref, barcode_ref]))
            .map_err(|error| OcrError::Failed(error.localizedDescription().to_string()))?;

        Ok((collect_blocks(&request), collect_barcodes(&barcode_request)))
    }
}

/// 文字请求结果 → (文本, 置信度, 归一化框)；没有候选的观察值跳过。
fn collect_blocks(request: &VNRecognizeTextRequest) -> Vec<TextObservation> {
    // SAFETY: 在 run_requests 的同步调用栈内调用，request 已完成。
    unsafe {
        let Some(observations) = request.results() else {
            return Vec::new();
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
        out
    }
}

/// 条码请求结果 → payload + symbology + 归一化框；无字符串载荷 / 空串的丢弃。
fn collect_barcodes(request: &VNDetectBarcodesRequest) -> Vec<Barcode> {
    // SAFETY: 同 collect_blocks；只在同步调用栈内读取已完成的结果。
    unsafe {
        let Some(observations) = request.results() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for index in 0..observations.count() {
            let observation = observations.objectAtIndex(index);
            let Some(payload) = observation.payloadStringValue() else {
                continue;
            };
            let payload = payload.to_string();
            if payload.trim().is_empty() {
                continue;
            }
            let bbox = observation.boundingBox();
            out.push(Barcode {
                payload,
                symbology: observation.symbology().to_string(),
                bbox: NormRect::new(
                    bbox.origin.x,
                    bbox.origin.y,
                    bbox.size.width,
                    bbox.size.height,
                ),
            });
        }
        out
    }
}
