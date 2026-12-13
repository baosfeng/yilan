//! 合成样张：800×500 测试底图 + 矩形/箭头/文字/马赛克四个标注。
//!
//! 运行：`cargo run -p yilan-platform --example compose_proof`
//! 产物：`/tmp/m6-compose-proof.png`（RGBA8 PNG，sRGB）。

use std::path::PathBuf;

use yilan_core::snip::annotation::{Annotation, AnnotationKind, Rgba};
use yilan_core::snip::geometry::{Point, Rect};
use yilan_core::snip::render::DrawCmd;
use yilan_platform::snip::compose::{self, Bitmap};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 500;
const OUTPUT: &str = "/tmp/m6-compose-proof.png";

fn fill(bitmap: &mut Bitmap, x: f64, y: f64, w: f64, h: f64, color: Rgba) {
    bitmap.apply(&[DrawCmd::FillRect {
        rect: Rect::new(x, y, w, h),
        color,
    }]);
}

/// 竖直渐变 + 50px 网格 + 马赛克区域下的棋盘格。
fn background() -> Bitmap {
    let mut bitmap = Bitmap::new(WIDTH, HEIGHT, Rgba::new(27, 58, 92, 255));
    for y in 0..HEIGHT {
        let t = y as f64 / HEIGHT as f64;
        let color = Rgba::new(
            (27.0 + (232.0 - 27.0) * t) as u8,
            (58.0 + (241.0 - 58.0) * t) as u8,
            (92.0 + (248.0 - 92.0) * t) as u8,
            255,
        );
        fill(&mut bitmap, 0.0, y as f64, WIDTH as f64, 1.0, color);
    }
    let grid = Rgba::new(255, 255, 255, 40);
    let mut x = 0;
    while x <= WIDTH {
        fill(&mut bitmap, x as f64, 0.0, 1.0, HEIGHT as f64, grid);
        x += 50;
    }
    let mut y = 0;
    while y <= HEIGHT {
        fill(&mut bitmap, 0.0, y as f64, WIDTH as f64, 1.0, grid);
        y += 50;
    }
    // 马赛克底下放棋盘格，块化后才有肉眼可见的差异。
    let mut cell_y = 280;
    while cell_y < 430 {
        let mut cell_x = 500;
        while cell_x < 700 {
            let dark = ((cell_x - 500) / 10 + (cell_y - 280) / 10) % 2 == 0;
            let color = if dark {
                Rgba::new(40, 44, 52, 255)
            } else {
                Rgba::new(240, 200, 120, 255)
            };
            fill(&mut bitmap, cell_x as f64, cell_y as f64, 10.0, 10.0, color);
            cell_x += 10;
        }
        cell_y += 10;
    }
    bitmap
}

fn annotations() -> Vec<Annotation> {
    let mut rectangle = Annotation::new(
        1,
        AnnotationKind::Rectangle,
        Point::new(60.0, 70.0),
        Point::new(380.0, 230.0),
    );
    rectangle.style.color = Rgba::new(255, 59, 48, 255);
    rectangle.style.line_width = 4.0;
    rectangle.z = 1;

    let mut arrow = Annotation::new(
        2,
        AnnotationKind::Arrow,
        Point::new(520.0, 90.0),
        Point::new(720.0, 200.0),
    );
    arrow.style.color = Rgba::new(255, 149, 0, 255);
    arrow.style.line_width = 6.0;
    arrow.z = 2;

    let mut label = Annotation::text_at(3, Point::new(70.0, 300.0), "YILAN M6 COMPOSE");
    label.style.color = Rgba::new(29, 29, 31, 255);
    label.style.text.size = Some(28.0);
    label.style.text.bold = true;
    label.z = 3;

    let mut mosaic = Annotation::new(
        4,
        AnnotationKind::Mosaic,
        Point::new(500.0, 280.0),
        Point::new(700.0, 430.0),
    );
    mosaic.style.effect.block = 14.0;
    mosaic.z = 4;

    vec![rectangle, arrow, label, mosaic]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = background();
    let composed = compose::compose(&base, Point::default(), 1.0, &annotations());
    let png = composed.to_png()?;
    let path = PathBuf::from(OUTPUT);
    std::fs::write(&path, &png)?;
    println!(
        "写出 {}：{}x{}，{} 字节",
        path.display(),
        composed.width(),
        composed.height(),
        png.len()
    );
    Ok(())
}
