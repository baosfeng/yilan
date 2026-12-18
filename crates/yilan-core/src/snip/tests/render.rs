//! `render` 单测：坐标换算（减原点 → 乘 scale）、Retina、非零原点、越界裁剪与各图元指令。

use super::*;
use crate::snip::annotation::{Annotation, AnnotationKind, ArrowStyle, Style};

fn view(scale: f64) -> ComposeView {
    ComposeView::new(Point::new(0.0, 0.0), scale, Size::new(800.0, 500.0))
}

fn view_at(origin: (f64, f64), scale: f64) -> ComposeView {
    ComposeView::new(
        Point::new(origin.0, origin.1),
        scale,
        Size::new(800.0, 500.0),
    )
}

fn region(kind: AnnotationKind, x1: f64, y1: f64, x2: f64, y2: f64) -> Annotation {
    Annotation::new(1, kind, Point::new(x1, y1), Point::new(x2, y2))
}

fn stroke(kind: AnnotationKind, points: &[(f64, f64)]) -> Annotation {
    Annotation::stroke(
        1,
        kind,
        points.iter().map(|(x, y)| Point::new(*x, *y)).collect(),
    )
}

fn close(left: f64, right: f64) -> bool {
    (left - right).abs() < 1e-9
}

#[test]
fn stroke_rect_subtracts_origin_then_scales() {
    let mut annotation = region(AnnotationKind::Rectangle, 30.0, 40.0, 130.0, 90.0);
    annotation.style.line_width = 3.0;
    let commands = plan_one(&annotation, view_at((10.0, 20.0), 2.0));
    assert_eq!(commands.len(), 1);
    let DrawCmd::StrokeRect {
        rect,
        color,
        width,
        dashed,
    } = &commands[0]
    else {
        panic!("矩形应出 StrokeRect，实际 {:?}", commands[0]);
    };
    assert_eq!(*rect, Rect::new(40.0, 40.0, 200.0, 100.0));
    assert!(close(*width, 6.0));
    assert_eq!(*color, Style::default().color);
    assert!(!dashed);
}

#[test]
fn filled_rect_keeps_alpha_for_highlight() {
    let mut annotation = region(AnnotationKind::Rectangle, 0.0, 0.0, 100.0, 50.0);
    annotation.style.filled = true;
    annotation.style.color = Rgba::new(255, 214, 10, 90);
    let commands = plan_one(&annotation, view(1.0));
    assert_eq!(
        commands,
        vec![DrawCmd::FillRect {
            rect: Rect::new(0.0, 0.0, 100.0, 50.0),
            color: Rgba::new(255, 214, 10, 90),
        }]
    );
}

#[test]
fn ellipse_is_region_kind_and_scales() {
    let mut annotation = region(AnnotationKind::Ellipse, 10.0, 20.0, 110.0, 70.0);
    annotation.style.filled = true;
    let commands = plan_one(&annotation, view_at((10.0, 20.0), 2.0));
    assert_eq!(
        commands,
        vec![DrawCmd::FillEllipse {
            rect: Rect::new(0.0, 0.0, 200.0, 100.0),
            color: Style::default().color,
        }]
    );
}

#[test]
fn line_width_scales_to_retina() {
    let mut annotation = Annotation::new(
        1,
        AnnotationKind::Line,
        Point::new(10.0, 10.0),
        Point::new(110.0, 10.0),
    );
    annotation.style.line_width = 3.0;
    let commands = plan_one(&annotation, view(2.0));
    let DrawCmd::StrokePath {
        points,
        width,
        dashed,
        closed,
        ..
    } = &commands[0]
    else {
        panic!("直线应出 StrokePath");
    };
    assert_eq!(
        points,
        &vec![Point::new(20.0, 20.0), Point::new(220.0, 20.0)]
    );
    assert!(close(*width, 6.0));
    assert!(!dashed);
    assert!(!closed);
}

#[test]
fn arrow_appends_two_wing_head() {
    let mut annotation = Annotation::new(
        1,
        AnnotationKind::Arrow,
        Point::new(0.0, 0.0),
        Point::new(100.0, 0.0),
    );
    annotation.style.line_width = 3.0;
    let commands = plan_one(&annotation, view(1.0));
    assert_eq!(commands.len(), 2);
    let DrawCmd::StrokePath { points, .. } = &commands[1] else {
        panic!("箭头第二段应是箭头两翼");
    };
    assert_eq!(points.len(), 3);
    assert_eq!(points[1], Point::new(100.0, 0.0));
    assert!(close(points[0].x, 88.0));
    assert!(close(points[0].y, 5.4));
    assert!(close(points[2].y, -5.4));
}

#[test]
fn arrow_double_and_filled_styles_emit_expected_commands() {
    let mut annotation = region(AnnotationKind::Arrow, 0.0, 0.0, 100.0, 0.0);
    annotation.style.arrow_style = ArrowStyle::Double;
    let commands = plan_one(&annotation, view(1.0));
    assert_eq!(commands.len(), 3);
    let DrawCmd::StrokePath { points, .. } = &commands[2] else {
        panic!("双箭头尾翼应为 StrokePath");
    };
    assert_eq!(points.len(), 3);
    assert_eq!(points[1], Point::new(0.0, 0.0));

    annotation.style.arrow_style = ArrowStyle::Filled;
    let commands = plan_one(&annotation, view(1.0));
    assert_eq!(commands.len(), 2);
    match &commands[1] {
        DrawCmd::FillPolygon { points, color } => {
            assert_eq!(points.len(), 3);
            assert_eq!(points[0], Point::new(100.0, 0.0));
            assert_eq!(*color, annotation.style.color);
        }
        other => panic!("实心箭头应为 FillPolygon：{other:?}"),
    }
}

#[test]
fn smooth_path_samples_curves_only_when_enabled() {
    let points = vec![
        Point::new(0.0, 0.0),
        Point::new(20.0, 40.0),
        Point::new(60.0, 10.0),
    ];
    let smoothed = smooth_path(&points, SMOOTH_STEPS);
    assert!(smoothed.len() > points.len());
    assert_eq!(smoothed.first(), points.first());
    assert_eq!(smoothed.last(), points.last());
    assert_eq!(
        smooth_path(&points[..2], SMOOTH_STEPS),
        points[..2].to_vec()
    );

    let mut annotation = stroke(
        AnnotationKind::Freehand,
        &[(10.0, 10.0), (20.0, 30.0), (40.0, 15.0)],
    );
    let commands = plan_one(&annotation, view_at((10.0, 10.0), 2.0));
    let DrawCmd::StrokePath {
        points: straight, ..
    } = &commands[0]
    else {
        panic!("默认关应为折线");
    };
    assert_eq!(straight.len(), 3);
    annotation.style.smooth = true;
    let commands = plan_one(&annotation, view_at((10.0, 10.0), 2.0));
    let DrawCmd::StrokePath { points: curved, .. } = &commands[0] else {
        panic!("平滑应为 StrokePath");
    };
    assert!(curved.len() > 3);
}

#[test]
fn freehand_path_keeps_all_points_in_pixel_space() {
    let annotation = stroke(
        AnnotationKind::Freehand,
        &[(10.0, 10.0), (20.0, 30.0), (40.0, 15.0)],
    );
    let commands = plan_one(&annotation, view_at((10.0, 10.0), 2.0));
    let DrawCmd::StrokePath { points, .. } = &commands[0] else {
        panic!("画笔应出 StrokePath");
    };
    assert_eq!(
        points,
        &vec![
            Point::new(0.0, 0.0),
            Point::new(20.0, 40.0),
            Point::new(60.0, 10.0),
        ]
    );
}

#[test]
fn polyline_keeps_dashed_flag() {
    let mut annotation = stroke(AnnotationKind::Polyline, &[(10.0, 10.0), (50.0, 50.0)]);
    annotation.style.dashed = true;
    let commands = plan_one(&annotation, view(1.0));
    assert!(matches!(
        &commands[0],
        DrawCmd::StrokePath { dashed: true, .. }
    ));
}

#[test]
fn text_default_font_size_scales_with_retina() {
    let annotation = Annotation::text_at(1, Point::new(100.0, 50.0), "hi");
    let commands = plan_one(&annotation, view_at((50.0, 25.0), 2.0));
    let DrawCmd::Text {
        origin,
        text,
        size,
        rotation,
        bold,
        ..
    } = &commands[0]
    else {
        panic!("文字应出 Text");
    };
    assert_eq!(*origin, Point::new(100.0, 50.0));
    assert_eq!(text, "hi");
    assert!(close(*size, 32.0));
    assert!(close(*rotation, 0.0));
    assert!(!bold);
}

#[test]
fn text_custom_size_bold_and_rotation_are_kept() {
    let mut annotation = Annotation::text_at(1, Point::new(0.0, 0.0), "A");
    annotation.style = Style::default().with_font_size(24.0);
    annotation.style.text.bold = true;
    annotation.rotation = 90.0;
    let commands = plan_one(&annotation, view(2.0));
    let DrawCmd::Text {
        size,
        bold,
        rotation,
        ..
    } = &commands[0]
    else {
        panic!("文字应出 Text");
    };
    assert!(close(*size, 48.0));
    assert!(bold);
    assert!(close(*rotation, 90.0));
    assert!(close(normalize_rotation(450.0), 90.0));
    assert!(close(normalize_rotation(-90.0), 270.0));
    assert!(close(normalize_rotation(44.0), 0.0));
    assert!(close(normalize_rotation(f64::NAN), 0.0));
}

#[test]
fn number_badge_centers_on_start_point() {
    let mut annotation = Annotation::text_at(1, Point::new(100.0, 100.0), "3");
    annotation.kind = AnnotationKind::Number;
    let commands = plan_one(&annotation, view_at((10.0, 20.0), 2.0));
    let DrawCmd::NumberBadge {
        center,
        radius,
        number,
        text_size,
        ..
    } = &commands[0]
    else {
        panic!("序号应出 NumberBadge");
    };
    assert_eq!(*center, Point::new(180.0, 160.0));
    assert!(close(*radius, 28.0));
    assert_eq!(*number, 3);
    assert!(close(*text_size, 30.8));
}

#[test]
fn mosaic_block_scales_with_retina() {
    let annotation = region(AnnotationKind::Mosaic, 10.0, 10.0, 50.0, 40.0);
    let commands = plan_one(&annotation, view_at((10.0, 10.0), 2.0));
    let DrawCmd::Mosaic { rect, block } = &commands[0] else {
        panic!("马赛克应出 Mosaic");
    };
    assert_eq!(*rect, Rect::new(0.0, 0.0, 80.0, 60.0));
    assert!(close(*block, 28.0));
}

#[test]
fn blur_radius_scales_with_retina() {
    let annotation = region(AnnotationKind::Blur, 0.0, 0.0, 100.0, 100.0);
    let DrawCmd::Blur { radius, .. } = &plan_one(&annotation, view(2.0))[0] else {
        panic!("模糊应出 Blur");
    };
    assert!(close(*radius, 28.0));
}

#[test]
fn region_fully_outside_viewport_is_dropped() {
    let outside_positive = region(AnnotationKind::Rectangle, 900.0, 600.0, 1000.0, 700.0);
    assert!(plan_one(&outside_positive, view(1.0)).is_empty());
    let outside_negative = region(AnnotationKind::Rectangle, -300.0, -300.0, -100.0, -100.0);
    assert!(plan_one(&outside_negative, view(1.0)).is_empty());
}

#[test]
fn partially_visible_region_is_clipped() {
    let annotation = region(AnnotationKind::Rectangle, -50.0, -50.0, 50.0, 50.0);
    let commands = plan_one(&annotation, view(1.0));
    let DrawCmd::StrokeRect { rect, .. } = &commands[0] else {
        panic!("矩形应出 StrokeRect");
    };
    assert_eq!(*rect, Rect::new(0.0, 0.0, 50.0, 50.0));
}

#[test]
fn stroke_path_outside_is_dropped_but_partial_is_kept() {
    let outside = stroke(AnnotationKind::Freehand, &[(900.0, 600.0), (1000.0, 700.0)]);
    assert!(plan_one(&outside, view(1.0)).is_empty());
    let partial = stroke(AnnotationKind::Freehand, &[(-100.0, 50.0), (100.0, 50.0)]);
    assert_eq!(plan_one(&partial, view(1.0)).len(), 1);
}

#[test]
fn text_anchor_outside_is_dropped() {
    let outside = Annotation::text_at(1, Point::new(900.0, 100.0), "x");
    assert!(plan_one(&outside, view(1.0)).is_empty());
    let inside = Annotation::text_at(1, Point::new(700.0, 400.0), "x");
    assert_eq!(plan_one(&inside, view(1.0)).len(), 1);
}

#[test]
fn plan_orders_by_z_and_skips_degenerate() {
    let mut top = region(AnnotationKind::Rectangle, 10.0, 10.0, 100.0, 100.0);
    top.z = 2;
    let mut bottom = region(AnnotationKind::Ellipse, 20.0, 20.0, 80.0, 80.0);
    bottom.z = 1;
    let degenerate = Annotation::text_at(3, Point::new(10.0, 10.0), "   ");
    let commands = plan(&[top, bottom, degenerate], view(1.0));
    assert_eq!(commands.len(), 2);
    assert!(matches!(commands[0], DrawCmd::StrokeEllipse { .. }));
    assert!(matches!(commands[1], DrawCmd::StrokeRect { .. }));
}

#[test]
fn invalid_scale_falls_back_to_one() {
    assert!(close(
        ComposeView::new(Point::default(), 0.0, Size::new(10.0, 10.0)).scale,
        1.0
    ));
    assert!(close(
        ComposeView::new(Point::default(), f64::NAN, Size::new(10.0, 10.0)).scale,
        1.0
    ));
    assert!(close(
        ComposeView::new(Point::default(), -2.0, Size::new(10.0, 10.0)).scale,
        1.0
    ));
}
#[test]
fn spotlight_alpha_is_clear_inside_and_saturates_outside() {
    let rect = Rect::new(100.0, 100.0, 200.0, 100.0);
    let inside = spotlight_alpha(rect, 20.0, Point::new(150.0, 140.0));
    assert_eq!(inside, 0.0);
    // 硬边：一出边界就全暗。
    assert_eq!(spotlight_alpha(rect, 0.0, Point::new(99.0, 140.0)), 1.0);
    // 羽化：距边界 10px / 羽化 20px = 0.5。
    let half = spotlight_alpha(rect, 20.0, Point::new(90.0, 140.0));
    assert!((half - 0.5).abs() < 1e-9, "实际 {half}");
    // 超过羽化距离后保持全暗。
    assert_eq!(spotlight_alpha(rect, 20.0, Point::new(10.0, 140.0)), 1.0);
    // 角落按距离算，不会超过 1。
    let corner = spotlight_alpha(rect, 20.0, Point::new(0.0, 0.0));
    assert_eq!(corner, 1.0);
}

#[test]
fn spotlight_plan_clips_to_viewport_and_scales_feather() {
    let mut annotation = region(AnnotationKind::Spotlight, 20.0, 20.0, 120.0, 90.0);
    annotation.style.feather = 10.0;
    let commands = plan_one(&annotation, view(2.0));
    assert_eq!(commands.len(), 1);
    match &commands[0] {
        DrawCmd::Spotlight { rect, feather, dim } => {
            assert_eq!(*rect, Rect::new(40.0, 40.0, 200.0, 140.0));
            assert_eq!(*feather, 20.0);
            assert_eq!(*dim, Rgba::new(0, 0, 0, SPOTLIGHT_DIM_ALPHA));
        }
        other => panic!("应为 Spotlight：{other:?}"),
    }
}

#[test]
fn watermark_plan_carries_anchor_and_opacity() {
    let mut annotation = Annotation::text_at(1, Point::new(0.0, 0.0), "Yilan");
    annotation.kind = AnnotationKind::Watermark;
    annotation.anchor = WatermarkAnchor::BottomRight;
    annotation.style.opacity = 0.5;
    annotation.style.text.size = Some(20.0);
    let commands = plan_one(&annotation, view(2.0));
    assert_eq!(commands.len(), 1);
    match &commands[0] {
        DrawCmd::Watermark {
            anchor,
            text,
            color,
            size,
            margin,
            ..
        } => {
            assert_eq!(*anchor, WatermarkAnchor::BottomRight);
            assert_eq!(text, "Yilan");
            assert_eq!(color.a, 128);
            assert_eq!(*size, 40.0);
            // 24pt × scale 2 = 48px 边距。
            assert_eq!(*margin, 48.0);
        }
        other => panic!("应为 Watermark：{other:?}"),
    }
}

#[test]
fn watermark_origin_follows_nine_grid() {
    let viewport = Rect::new(0.0, 0.0, 400.0, 300.0);
    let text = Size::new(100.0, 20.0);
    let at = |anchor| watermark_origin(anchor, viewport, text, 10.0);
    assert_eq!(at(WatermarkAnchor::TopLeft), Point::new(10.0, 10.0));
    assert_eq!(at(WatermarkAnchor::TopCenter), Point::new(150.0, 10.0));
    assert_eq!(at(WatermarkAnchor::TopRight), Point::new(290.0, 10.0));
    assert_eq!(at(WatermarkAnchor::MiddleLeft), Point::new(10.0, 140.0));
    assert_eq!(at(WatermarkAnchor::Center), Point::new(150.0, 140.0));
    assert_eq!(at(WatermarkAnchor::BottomRight), Point::new(290.0, 270.0));
    // 非零原点（多屏 / 裁剪后的局部坐标）也要成立。
    let offset = Rect::new(50.0, 60.0, 400.0, 300.0);
    assert_eq!(
        watermark_origin(WatermarkAnchor::BottomRight, offset, text, 10.0),
        Point::new(340.0, 330.0)
    );
    // 负边距 / NaN 归零，不产生 NaN 坐标。
    assert_eq!(
        watermark_origin(WatermarkAnchor::TopLeft, viewport, text, f64::NAN),
        Point::new(0.0, 0.0)
    );
    assert_eq!(
        watermark_origin(WatermarkAnchor::TopLeft, viewport, text, -5.0),
        Point::new(0.0, 0.0)
    );
}

#[test]
fn magnify_plan_uses_bubble_rect_and_half_size_source() {
    let mut annotation = region(AnnotationKind::Magnify, 30.0, 40.0, 130.0, 140.0);
    annotation.style.line_width = 3.0;
    annotation.style.color = Rgba::new(10, 132, 255, 255);
    let commands = plan_one(&annotation, view(2.0));
    assert_eq!(commands.len(), 1);
    match &commands[0] {
        DrawCmd::Magnify {
            rect,
            source,
            border,
            width,
        } => {
            // 气泡 (30,40)-(130,140)pt × scale 2 → 像素 (60,80) 200×200。
            assert_eq!(*rect, Rect::new(60.0, 80.0, 200.0, 200.0));
            // 同中心 2x：源 100×100 像素，中心 (160,180)。
            assert_eq!(*source, Rect::new(110.0, 130.0, 100.0, 100.0));
            assert_eq!(*border, Rgba::new(10, 132, 255, 255));
            assert_eq!(*width, 6.0);
        }
        other => panic!("应为 Magnify：{other:?}"),
    }
    // 退化（宽 < 2pt）与完全越界不画。
    assert!(plan_one(
        &region(AnnotationKind::Magnify, 0.0, 0.0, 1.0, 100.0),
        view(2.0)
    )
    .is_empty());
    assert!(plan_one(
        &region(AnnotationKind::Magnify, 900.0, 600.0, 1000.0, 700.0),
        view(2.0)
    )
    .is_empty());
    // 部分越界：保留未裁剪气泡（越界由光栅化裁剪），源按完整气泡中心算。
    let partial = plan_one(
        &region(AnnotationKind::Magnify, -20.0, 0.0, 80.0, 100.0),
        view(2.0),
    );
    match &partial[0] {
        DrawCmd::Magnify { rect, source, .. } => {
            assert_eq!(*rect, Rect::new(-40.0, 0.0, 200.0, 200.0));
            assert_eq!(*source, Rect::new(10.0, 50.0, 100.0, 100.0));
        }
        other => panic!("应为 Magnify：{other:?}"),
    }
}

#[test]
fn bubble_plan_emits_body_tail_and_text_metrics() {
    let mut annotation = region(AnnotationKind::SpeechBubble, 30.0, 40.0, 130.0, 90.0);
    annotation.text = "hi".to_string();
    annotation.style.line_width = 2.0;
    annotation.style.text.size = Some(20.0);
    annotation.style.text.bold = true;
    let commands = plan_one(&annotation, view_at((10.0, 20.0), 2.0));
    assert_eq!(commands.len(), 1);
    match &commands[0] {
        DrawCmd::SpeechBubble {
            rect,
            tail,
            radius,
            padding,
            fill,
            border,
            width,
            text,
            text_size,
            bold,
        } => {
            // (30,40)-(130,90)pt − 原点 (10,20) → 像素 (40,40) 200×100。
            assert_eq!(*rect, Rect::new(40.0, 40.0, 200.0, 100.0));
            assert!(close(*radius, 20.0));
            assert!(close(*padding, 20.0));
            assert_eq!(*fill, BUBBLE_FILL);
            assert_eq!(*border, annotation.style.color);
            assert!(close(*width, 4.0));
            assert_eq!(text, "hi");
            assert!(close(*text_size, 40.0));
            assert!(*bold);
            // 尾巴两底点在主体底边 y=140；half=clamp(200×0.08=16,4,10)=10，
            // baseX=40+200×0.22=84，drop=clamp(100×0.22=22,6,18)=18。
            let bottom = rect.max_y();
            assert_eq!(tail[0], Point::new(74.0, bottom));
            assert_eq!(tail[1], Point::new(62.0, bottom + 18.0));
            assert_eq!(tail[2], Point::new(94.0, bottom));
        }
        other => panic!("应为 SpeechBubble：{other:?}"),
    }
    // 空文字 / 退化 / 完全越界不画。
    assert!(plan_one(
        &region(AnnotationKind::SpeechBubble, 0.0, 0.0, 100.0, 50.0),
        view(1.0)
    )
    .is_empty());
    let mut outside = region(AnnotationKind::SpeechBubble, 900.0, 600.0, 1000.0, 700.0);
    outside.text = "x".to_string();
    assert!(plan_one(&outside, view(2.0)).is_empty());
}

#[test]
fn sticker_plan_passes_bytes_and_skips_without_image() {
    let mut annotation = region(AnnotationKind::Sticker, 10.0, 20.0, 110.0, 70.0);
    annotation.image = vec![0x89, b'P', b'N', b'G'];
    let commands = plan_one(&annotation, view_at((10.0, 20.0), 2.0));
    assert_eq!(commands.len(), 1);
    match &commands[0] {
        DrawCmd::Sticker { rect, data } => {
            assert_eq!(*rect, Rect::new(0.0, 0.0, 200.0, 100.0));
            assert_eq!(data, &vec![0x89, b'P', b'N', b'G']);
        }
        other => panic!("应为 Sticker：{other:?}"),
    }
    annotation.image.clear();
    assert!(
        plan_one(&annotation, view(2.0)).is_empty(),
        "无图片字节不出指令"
    );
    let mut outside = region(AnnotationKind::Sticker, 900.0, 600.0, 1000.0, 700.0);
    outside.image = vec![1];
    assert!(plan_one(&outside, view(2.0)).is_empty());
}

#[test]
fn eraser_plan_uses_sampled_color_and_min_width() {
    let mut annotation = stroke(AnnotationKind::Eraser, &[(10.0, 10.0), (60.0, 10.0)]);
    annotation.style.line_width = 2.0;
    annotation.style.color = Rgba::new(10, 20, 30, 255);
    annotation.style.dashed = true;
    annotation.style.smooth = true;
    let commands = plan_one(&annotation, view_at((10.0, 10.0), 2.0));
    match &commands[0] {
        DrawCmd::StrokePath {
            points,
            width,
            color,
            dashed,
            closed,
        } => {
            assert_eq!(points, &vec![Point::new(0.0, 0.0), Point::new(100.0, 0.0)]);
            // max(2 × 4, 12) × 2 = 24px。
            assert!(close(*width, 24.0));
            assert_eq!(*color, Rgba::new(10, 20, 30, 255));
            assert!(!*dashed, "擦除忽略虚线");
            assert!(!*closed);
        }
        other => panic!("擦除应出 StrokePath：{other:?}"),
    }
    // 粗线宽走 ×4：8 × 4 = 32pt。
    annotation.style.line_width = 8.0;
    let commands = plan_one(&annotation, view(1.0));
    let DrawCmd::StrokePath { width, .. } = &commands[0] else {
        panic!("擦除应出 StrokePath");
    };
    assert!(close(*width, 32.0));
}

#[test]
fn rounded_rect_and_bubble_tail_follow_contract() {
    let rect = Rect::new(10.0, 20.0, 100.0, 40.0);
    let tail = bubble_tail(rect);
    // half=clamp(8,4,10)=8，baseX=10+22=32，drop=clamp(8.8,6,18)=8.8。
    assert_eq!(tail[0], Point::new(24.0, 60.0));
    assert!(close(tail[1].x, 32.0 - 17.6));
    assert!(close(tail[1].y, 68.8));
    assert_eq!(tail[2], Point::new(40.0, 60.0));

    let points = rounded_rect_points(rect, 10.0);
    assert_eq!(points.len(), 4 * 7);
    assert!(points
        .iter()
        .all(|p| p.x >= 10.0 && p.x <= 110.0 && p.y >= 20.0 && p.y <= 60.0));
    // 半径 0 退化为四角；超大半径夹到短边一半（不越出矩形）。
    assert_eq!(rounded_rect_points(rect, 0.0).len(), 4);
    let large = rounded_rect_points(rect, 999.0);
    assert_eq!(large.len(), 28);
    assert!(large
        .iter()
        .all(|p| p.x >= 10.0 && p.x <= 110.0 && p.y >= 20.0 && p.y <= 60.0));
}
