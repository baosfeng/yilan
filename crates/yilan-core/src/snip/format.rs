//! 截图格式与 JPEG 质量钳制。
//!
//! PNG 默认（无损、保留 alpha）；JPEG 质量 0.3–1.0、默认 0.9；扩展名固定小写。

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SnipFormat {
    #[default]
    Png,
    Jpeg,
}

impl SnipFormat {
    pub const ALL: [Self; 2] = [Self::Png, Self::Jpeg];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
        }
    }

    /// 空串、未知扩展名一律回落 PNG。
    pub fn from_extension(text: &str) -> Self {
        let ext = text.trim().trim_start_matches('.').to_ascii_lowercase();
        match ext.as_str() {
            "jpg" | "jpeg" => Self::Jpeg,
            _ => Self::Png,
        }
    }

    pub fn from_path(path: &str) -> Self {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        match name.rsplit_once('.') {
            Some((_, ext)) => Self::from_extension(ext),
            None => Self::Png,
        }
    }
}

pub const JPEG_QUALITY_MIN: f64 = 0.3;
pub const JPEG_QUALITY_MAX: f64 = 1.0;
pub const JPEG_QUALITY_DEFAULT: f64 = 0.9;

/// 质量钳制：非有限值回落默认 0.9，其余夹到 0.3–1.0。
pub fn clamp_jpeg_quality(quality: f64) -> f64 {
    if !quality.is_finite() {
        return JPEG_QUALITY_DEFAULT;
    }
    quality.clamp(JPEG_QUALITY_MIN, JPEG_QUALITY_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_follows_format_and_is_lowercase() {
        assert_eq!(SnipFormat::Png.extension(), "png");
        assert_eq!(SnipFormat::Jpeg.extension(), "jpg");
        assert_eq!(SnipFormat::default(), SnipFormat::Png);
        assert_eq!(SnipFormat::ALL.len(), 2);
    }

    #[test]
    fn unknown_or_empty_extension_falls_back_to_png() {
        assert_eq!(SnipFormat::from_extension(""), SnipFormat::Png);
        assert_eq!(SnipFormat::from_extension(".PNG"), SnipFormat::Png);
        assert_eq!(SnipFormat::from_extension("heic"), SnipFormat::Png);
        assert_eq!(SnipFormat::from_extension(" jpg "), SnipFormat::Jpeg);
        assert_eq!(SnipFormat::from_extension("JPEG"), SnipFormat::Jpeg);
        assert_eq!(SnipFormat::from_path("/tmp/a/b.JPG"), SnipFormat::Jpeg);
        assert_eq!(SnipFormat::from_path("/tmp/a/b"), SnipFormat::Png);
    }

    #[test]
    fn jpeg_quality_is_clamped() {
        assert!((clamp_jpeg_quality(0.0) - JPEG_QUALITY_MIN).abs() < 1e-12);
        assert!((clamp_jpeg_quality(0.9) - 0.9).abs() < 1e-12);
        assert!((clamp_jpeg_quality(2.0) - JPEG_QUALITY_MAX).abs() < 1e-12);
        assert!((clamp_jpeg_quality(f64::NAN) - JPEG_QUALITY_DEFAULT).abs() < 1e-12);
        assert!((clamp_jpeg_quality(f64::INFINITY) - JPEG_QUALITY_DEFAULT).abs() < 1e-12);
    }
}
