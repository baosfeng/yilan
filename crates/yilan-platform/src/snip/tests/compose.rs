//! `compose` 单测：每种图元落到像素、alpha 混合、马赛克/模糊/文字、编解码与越界。

use super::*;
use yilan_core::snip::annotation::{Annotation, AnnotationKind, Rgba};
use yilan_core::snip::geometry::Rect;
use yilan_core::snip::render::DrawCmd;

fn white(width: u32, height: u32) -> Bitmap {
    Bitmap::new(width, height, Rgba::new(255, 255, 255, 255))
}

fn pixel(bitmap: &Bitmap, x: u32, y: u32) -> Rgba {
    bitmap.pixel(x, y).expect("坐标在图内")
}

fn region(kind: AnnotationKind, x1: f64, y1: f64, x2: f64, y2: f64) -> Annotation {
    Annotation::new(1, kind, Point::new(x1, y1), Point::new(x2, y2))
}

#[test]
fn fill_rect_blends_alpha_over_background() {
    let mut bitmap = white(40, 40);
    bitmap.apply(&[DrawCmd::FillRect {
        rect: Rect::new(10.0, 10.0, 20.0, 20.0),
        color: Rgba::new(255, 0, 0, 128),
    }]);
    assert_eq!(pixel(&bitmap, 20, 20), Rgba::new(255, 127, 127, 255));
    assert_eq!(pixel(&bitmap, 5, 5), Rgba::new(255, 255, 255, 255));
}

#[test]
fn fill_polygon_fills_triangle_interior_only() {
    let mut bitmap = white(40, 40);
    bitmap.apply(&[DrawCmd::FillPolygon {
        points: vec![
            Point::new(20.0, 10.0),
            Point::new(10.0, 30.0),
            Point::new(30.0, 30.0),
        ],
        color: Rgba::new(255, 0, 0, 255),
    }]);
    assert_eq!(pixel(&bitmap, 20, 25), Rgba::new(255, 0, 0, 255));
    assert_eq!(pixel(&bitmap, 15, 15), Rgba::new(255, 255, 255, 255));
    assert_eq!(pixel(&bitmap, 5, 5), Rgba::new(255, 255, 255, 255));
}

#[test]
fn magnify_blows_up_original_background_inside_ellipse() {
    // 底图左半红、右半蓝（x=60 分界）；放大镜气泡 40..80 x 20..60 → 源 50..70 x 30..50。
    let mut background = Bitmap::new(100, 80, Rgba::new(255, 255, 255, 255));
    background.apply(&[DrawCmd::FillRect {
        rect: Rect::new(0.0, 0.0, 60.0, 80.0),
        color: Rgba::new(255, 0, 0, 255),
    }]);
    background.apply(&[DrawCmd::FillRect {
        rect: Rect::new(60.0, 0.0, 40.0, 80.0),
        color: Rgba::new(0, 0, 255, 255),
    }]);
    // 先画一块盖住源区域的绿矩形：放大镜必须取原始底图，而不是已叠加的标注。
    let mut cover = region(AnnotationKind::Rectangle, 50.0, 30.0, 70.0, 50.0);
    cover.z = 0;
    cover.style.filled = true;
    cover.style.color = Rgba::new(0, 255, 0, 255);
    let mut lens = region(AnnotationKind::Magnify, 40.0, 20.0, 80.0, 60.0);
    lens.z = 1;
    lens.style.color = Rgba::new(0, 255, 0, 255);
    lens.style.line_width = 2.0;
    let out = compose(&background, Point::new(0.0, 0.0), 1.0, &[cover, lens]);
    // 气泡左半映射到源左侧（红），右半映射到源右侧（蓝）——不是绿。
    assert_eq!(pixel(&out, 50, 40), Rgba::new(255, 0, 0, 255));
    assert_eq!(pixel(&out, 70, 40), Rgba::new(0, 0, 255, 255));
    // 椭圆外底图不受影响。
    assert_eq!(pixel(&out, 30, 40), Rgba::new(255, 0, 0, 255));
    assert_eq!(pixel(&out, 85, 40), Rgba::new(0, 0, 255, 255));
    // 气泡左缘描边为样式色（绿）。
    assert!(
        pixel(&out, 40, 40).g > 128,
        "应描边：{:?}",
        pixel(&out, 40, 40)
    );
}

#[test]
fn stroke_path_draws_thick_line() {
    let mut bitmap = white(100, 100);
    bitmap.apply(&[DrawCmd::StrokePath {
        points: vec![Point::new(10.0, 10.0), Point::new(90.0, 10.0)],
        color: Rgba::new(255, 0, 0, 255),
        width: 4.0,
        dashed: false,
        closed: false,
    }]);
    assert_eq!(pixel(&bitmap, 50, 10), Rgba::new(255, 0, 0, 255));
    assert_eq!(pixel(&bitmap, 50, 40), Rgba::new(255, 255, 255, 255));
}

#[test]
fn fill_circle_colors_center_only() {
    let mut bitmap = white(100, 100);
    bitmap.apply(&[DrawCmd::FillCircle {
        center: Point::new(50.0, 50.0),
        radius: 20.0,
        color: Rgba::new(0, 128, 0, 255),
    }]);
    assert_eq!(pixel(&bitmap, 50, 50), Rgba::new(0, 128, 0, 255));
    assert_eq!(pixel(&bitmap, 10, 10), Rgba::new(255, 255, 255, 255));
    assert_eq!(pixel(&bitmap, 50, 75), Rgba::new(255, 255, 255, 255));
}

#[test]
fn stroke_ellipse_draws_ring_but_not_center() {
    let mut bitmap = white(120, 80);
    bitmap.apply(&[DrawCmd::StrokeEllipse {
        rect: Rect::new(20.0, 20.0, 80.0, 40.0),
        color: Rgba::new(0, 0, 255, 255),
        width: 3.0,
        dashed: false,
    }]);
    assert_eq!(pixel(&bitmap, 60, 40), Rgba::new(255, 255, 255, 255));
    let ring = pixel(&bitmap, 20, 40);
    assert!(ring.b > 0, "椭圆左缘应被描边，实际 {ring:?}");
}

#[test]
fn mosaic_makes_block_uniform() {
    let mut bitmap = white(40, 40);
    for y in 0..40 {
        for x in 0..40 {
            if (x / 2 + y / 2) % 2 == 0 {
                bitmap.apply(&[DrawCmd::FillRect {
                    rect: Rect::new(x as f64, y as f64, 1.0, 1.0),
                    color: Rgba::new(0, 0, 0, 255),
                }]);
            }
        }
    }
    let before = bitmap.pixel(0, 0).unwrap();
    bitmap.apply(&[DrawCmd::Mosaic {
        rect: Rect::new(0.0, 0.0, 20.0, 20.0),
        block: 10.0,
    }]);
    let after = bitmap.pixel(0, 0).unwrap();
    assert_eq!(after, pixel(&bitmap, 9, 9));
    assert_ne!(before, after, "块化后应变成均值色");
}

#[test]
fn blur_softens_hard_edge() {
    let mut bitmap = white(40, 40);
    bitmap.apply(&[DrawCmd::FillRect {
        rect: Rect::new(0.0, 0.0, 20.0, 40.0),
        color: Rgba::new(0, 0, 0, 255),
    }]);
    bitmap.apply(&[DrawCmd::Blur {
        rect: Rect::new(0.0, 0.0, 40.0, 40.0),
        radius: 4.0,
    }]);
    let edge = pixel(&bitmap, 20, 20);
    assert!(
        edge.r > 0 && edge.r < 255,
        "边界应被模糊成灰，实际 {edge:?}"
    );
}

#[test]
fn text_draws_ink_inside_box_only() {
    let mut bitmap = white(120, 60);
    bitmap.apply(&[DrawCmd::Text {
        origin: Point::new(10.0, 10.0),
        text: "A".to_string(),
        color: Rgba::new(0, 0, 0, 255),
        size: 28.0,
        bold: false,
        rotation: 0.0,
    }]);
    let inked = (10..45)
        .flat_map(|x| (10..45).map(move |y| (x, y)))
        .filter(|(x, y)| pixel(&bitmap, *x, *y).r < 128)
        .count();
    assert!(inked > 10, "字形应有点阵墨迹，实际 {inked} 像素");
    assert_eq!(pixel(&bitmap, 100, 50), Rgba::new(255, 255, 255, 255));
}

#[test]
fn png_roundtrip_and_jpeg_signature() {
    let bitmap = Bitmap::new(32, 24, Rgba::new(10, 20, 30, 255));
    let png = bitmap.to_png().expect("编码 PNG");
    let decoded = Bitmap::from_png(&png).expect("解码 PNG");
    assert_eq!((decoded.width(), decoded.height()), (32, 24));
    assert_eq!(pixel(&decoded, 5, 5), Rgba::new(10, 20, 30, 255));
    let jpeg = bitmap.to_jpeg(JPEG_QUALITY).expect("编码 JPEG");
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
}

#[test]
fn compose_applies_rect_arrow_and_text() {
    let background = white(200, 120);
    let mut outline = region(AnnotationKind::Rectangle, 10.0, 10.0, 60.0, 50.0);
    outline.style.line_width = 3.0;
    let mut arrow = Annotation::new(
        2,
        AnnotationKind::Arrow,
        Point::new(100.0, 10.0),
        Point::new(150.0, 50.0),
    );
    arrow.style.line_width = 3.0;
    let label = Annotation::text_at(3, Point::new(20.0, 70.0), "OK");
    let composed = compose(&background, Point::default(), 1.0, &[outline, arrow, label]);
    assert_eq!(pixel(&composed, 10, 30).r, 255);
    assert_eq!(pixel(&composed, 10, 30).g, 59);
    let shaft = pixel(&composed, 125, 30);
    assert!(shaft.r > 200 && shaft.g < 160, "箭杆应上色，实际 {shaft:?}");
    let label_ink = (20..80)
        .flat_map(|x| (68..110).map(move |y| (x, y)))
        .filter(|(x, y)| pixel(&composed, *x, *y).g < 200)
        .count();
    assert!(label_ink > 5, "文字应有墨迹，实际 {label_ink}");
}

#[test]
fn retina_scale_and_nonzero_origin_shift_pixels() {
    let background = white(100, 100);
    let mut outline = region(AnnotationKind::Rectangle, 10.0, 10.0, 40.0, 40.0);
    outline.style.line_width = 2.0;
    let composed = compose(&background, Point::new(5.0, 5.0), 2.0, &[outline]);
    // (10-5)*2=10 … 边缘在像素 10；缩放后线宽 4
    let edge = pixel(&composed, 10, 40);
    assert!(
        edge.r > 200 && edge.g < 160,
        "左边缘应在 x=10，实际 {edge:?}"
    );
    assert_eq!(pixel(&composed, 5, 40), Rgba::new(255, 255, 255, 255));
}

#[test]
fn out_of_bounds_commands_are_clipped_not_panicking() {
    let mut bitmap = white(20, 20);
    bitmap.apply(&[
        DrawCmd::FillRect {
            rect: Rect::new(-100.0, -100.0, 50.0, 50.0),
            color: Rgba::new(0, 0, 0, 255),
        },
        DrawCmd::FillCircle {
            center: Point::new(500.0, 500.0),
            radius: 10.0,
            color: Rgba::new(0, 0, 0, 255),
        },
        DrawCmd::Blur {
            rect: Rect::new(-50.0, -50.0, 10.0, 10.0),
            radius: 4.0,
        },
    ]);
    assert_eq!(pixel(&bitmap, 10, 10), Rgba::new(255, 255, 255, 255));
    bitmap.apply(&[DrawCmd::FillRect {
        rect: Rect::new(0.0, 0.0, 1000.0, 1000.0),
        color: Rgba::new(0, 0, 0, 255),
    }]);
    assert_eq!(pixel(&bitmap, 19, 19), Rgba::new(0, 0, 0, 255));
}

#[test]
fn resize_scales_down_and_guards_zero() {
    let bitmap = Bitmap::new(100, 50, Rgba::new(1, 2, 3, 255));
    assert_eq!(
        (
            bitmap.resized_by(0.5).width(),
            bitmap.resized_by(0.5).height()
        ),
        (50, 25)
    );
    assert_eq!(
        (
            bitmap.resized_by(0.0).width(),
            bitmap.resized_by(0.0).height()
        ),
        (100, 50)
    );
    let tiny = bitmap.resized(0, 0);
    assert_eq!((tiny.width(), tiny.height()), (1, 1));
}

#[test]
fn base64_matches_known_vectors() {
    assert_eq!(base64_encode(b""), "");
    assert_eq!(base64_encode(b"f"), "Zg==");
    assert_eq!(base64_encode(b"fo"), "Zm8=");
    assert_eq!(base64_encode(b"foo"), "Zm9v");
    assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
    assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
    assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
}

#[test]
fn from_rgba_validates_length_and_dimensions() {
    assert_eq!(Bitmap::from_rgba(vec![0; 4], 1, 1).unwrap().width(), 1);
    assert!(matches!(
        Bitmap::from_rgba(vec![0; 3], 1, 1),
        Err(ComposeError::SizeMismatch { .. })
    ));
    assert!(matches!(
        Bitmap::from_rgba(Vec::new(), 0, 0),
        Err(ComposeError::Empty)
    ));
}
#[test]
fn spotlight_keeps_inside_and_dims_outside() {
    let mut bitmap = white(120, 120);
    bitmap.apply(&[DrawCmd::Spotlight {
        rect: Rect::new(30.0, 30.0, 60.0, 60.0),
        feather: 0.0,
        dim: Rgba::new(0, 0, 0, 140),
    }]);
    // 区域外：白底叠 140/255 黑 → 255 × (1 − 140/255) ≈ 115。
    let outside = pixel(&bitmap, 5, 5);
    assert!(outside.r < 130 && outside.r > 100, "实际 {outside:?}");
    assert_eq!(pixel(&bitmap, 60, 60), Rgba::new(255, 255, 255, 255));
    // 靠边但仍在区内（像素中心 30.5 起）保持原色。
    assert_eq!(pixel(&bitmap, 31, 31), Rgba::new(255, 255, 255, 255));
}

#[test]
fn spotlight_feather_smoothly_darkens_toward_far_side() {
    let mut bitmap = white(120, 120);
    bitmap.apply(&[DrawCmd::Spotlight {
        rect: Rect::new(40.0, 40.0, 40.0, 40.0),
        feather: 20.0,
        dim: Rgba::new(0, 0, 0, 255),
    }]);
    // 距左边界 10px 的像素：覆盖率 0.5 → 约 127；距 19px 处：约 0.95 → 接近全黑。
    let near = pixel(&bitmap, 30, 60).r;
    let far = pixel(&bitmap, 1, 60).r;
    assert!(near > far, "近处应比远处亮：{near} vs {far}");
    assert!((100..=160).contains(&near), "近处应在半暗附近：{near}");
    assert!(far < 30, "远处应接近全暗：{far}");
    assert_eq!(pixel(&bitmap, 60, 60), Rgba::new(255, 255, 255, 255));
}

#[test]
fn watermark_burns_text_at_bottom_right() {
    let mut bitmap = white(200, 100);
    // 先用光栅化层的文字度量校准期望原点：size 14 → 高 14、宽 72；边距 24。
    bitmap.apply(&[DrawCmd::Watermark {
        anchor: yilan_core::snip::annotation::WatermarkAnchor::BottomRight,
        text: "Yilan".to_string(),
        color: Rgba::new(0, 0, 0, 128),
        size: 14.0,
        bold: false,
        rotation: 0.0,
        margin: 24.0,
    }]);
    let changed = (0..100)
        .flat_map(|y| (0..200).map(move |x| (x, y)))
        .filter(|(x, y)| pixel(&bitmap, *x, *y) != Rgba::new(255, 255, 255, 255))
        .collect::<Vec<_>>();
    assert!(!changed.is_empty(), "水印应画上像素");
    assert!(
        changed
            .iter()
            .all(|(x, y)| (104..=175).contains(x) && (62..=75).contains(y)),
        "水印应落在右下角九宫格内：{:?}..{:?}",
        changed.iter().min(),
        changed.iter().max()
    );
    // 半透明：白底上的黑字 alpha 128 → 127 左右的灰。
    let sample = changed
        .iter()
        .map(|(x, y)| pixel(&bitmap, *x, *y).r)
        .min()
        .unwrap();
    assert!((120..=135).contains(&sample), "半透明应为中灰：{sample}");
}

#[test]
fn speech_bubble_fills_white_strokes_style_color_and_draws_tail() {
    let background = Bitmap::new(160, 120, Rgba::new(0, 0, 0, 255));
    let mut bubble = region(AnnotationKind::SpeechBubble, 20.0, 20.0, 120.0, 80.0);
    bubble.text = "hi".to_string();
    bubble.style.color = Rgba::new(255, 0, 0, 255);
    bubble.style.line_width = 2.0;
    let out = compose(&background, Point::new(0.0, 0.0), 1.0, &[bubble]);
    // 主体内部为纯白填充。
    assert_eq!(pixel(&out, 50, 40), Rgba::new(255, 255, 255, 255));
    // 左缘描边为样式色（红）。
    let edge = pixel(&out, 20, 50);
    assert!(edge.r > 200 && edge.g < 80, "应描红边：{edge:?}");
    // 尾巴：主体底边 y=80 以下、尖端朝左下；x=35,y=85 在三角内 → 白色。
    assert_eq!(pixel(&out, 35, 85), Rgba::new(255, 255, 255, 255));
    // 主体 / 尾巴之外保持底图。
    assert_eq!(pixel(&out, 5, 5), Rgba::new(0, 0, 0, 255));
    assert_eq!(pixel(&out, 150, 110), Rgba::new(0, 0, 0, 255));
}

#[test]
fn sticker_scales_source_image_into_target_rect() {
    // 2×2 源图：左上红、右上蓝、左下蓝、右下红。
    let source = Bitmap::from_rgba(
        vec![
            255, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 255, 255, 0, 0, 255,
        ],
        2,
        2,
    )
    .expect("2×2 位图");
    let png = source.to_png().expect("编码 PNG");
    let mut sticker = region(AnnotationKind::Sticker, 0.0, 0.0, 40.0, 40.0);
    sticker.image = png;
    let out = compose(
        &Bitmap::new(40, 40, Rgba::new(255, 255, 255, 255)),
        Point::new(0.0, 0.0),
        1.0,
        &[sticker],
    );
    assert_eq!(pixel(&out, 10, 10), Rgba::new(255, 0, 0, 255));
    assert_eq!(pixel(&out, 30, 10), Rgba::new(0, 0, 255, 255));
    assert_eq!(pixel(&out, 10, 30), Rgba::new(0, 0, 255, 255));
    assert_eq!(pixel(&out, 30, 30), Rgba::new(255, 0, 0, 255));
}

#[test]
fn sticker_with_invalid_or_empty_bytes_is_skipped_without_panic() {
    let background = white(20, 20);
    let mut sticker = region(AnnotationKind::Sticker, 2.0, 2.0, 18.0, 18.0);
    sticker.image = b"not-an-image".to_vec();
    let out = compose(&background, Point::new(0.0, 0.0), 1.0, &[sticker.clone()]);
    assert_eq!(pixel(&out, 10, 10), Rgba::new(255, 255, 255, 255));
    sticker.image.clear();
    let out = compose(&background, Point::new(0.0, 0.0), 1.0, &[sticker]);
    assert_eq!(pixel(&out, 10, 10), Rgba::new(255, 255, 255, 255));
}

#[test]
fn eraser_paints_sampled_color_over_background() {
    // 底图左半红、右半蓝；擦除标注的 style.color 是落笔时采到的红。
    let mut background = Bitmap::new(100, 60, Rgba::new(0, 0, 255, 255));
    background.apply(&[DrawCmd::FillRect {
        rect: Rect::new(0.0, 0.0, 50.0, 60.0),
        color: Rgba::new(255, 0, 0, 255),
    }]);
    let mut eraser = Annotation::stroke(
        1,
        AnnotationKind::Eraser,
        vec![Point::new(10.0, 30.0), Point::new(90.0, 30.0)],
    );
    eraser.style.color = Rgba::new(255, 0, 0, 255);
    eraser.style.line_width = 2.0;
    let out = compose(&background, Point::new(0.0, 0.0), 1.0, &[eraser]);
    assert_eq!(
        pixel(&out, 70, 30),
        Rgba::new(255, 0, 0, 255),
        "右半蓝底被采样红覆盖"
    );
    // 笔刷宽度 max(2×4,12)=12 → 半径 6：y=30 上下 6px 内覆盖，远处保持蓝。
    assert_eq!(pixel(&out, 70, 37), Rgba::new(0, 0, 255, 255));
    assert_eq!(pixel(&out, 70, 10), Rgba::new(0, 0, 255, 255));
}
