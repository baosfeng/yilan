use super::*;

fn display(id: u32, x: f64, y: f64, w: f64, h: f64, scale: f64) -> DisplayGeometry {
    DisplayGeometry::new(id, Rect::new(x, y, w, h), Size::new(w * scale, h * scale))
}
#[test]
fn drag_normalizes_any_direction_and_keeps_min_side() {
    let a = Rect::drag(Point::new(120.0, 80.0), Point::new(20.0, 30.0));
    assert_eq!(a, Rect::new(20.0, 30.0, 100.0, 50.0));
    let tiny = Rect::drag(Point::new(10.0, 10.0), Point::new(10.0, 10.0));
    assert_eq!(tiny, Rect::new(10.0, 10.0, 1.0, 1.0));
    let tiny2 = Rect::drag(Point::new(10.0, 10.0), Point::new(10.4, 9.7));
    assert_eq!(tiny2, Rect::new(10.0, 9.7, 1.0, 1.0));
}
#[test]
fn appkit_cg_flip_round_trips() {
    let primary_h = 1117.0;
    let rect = Rect::new(100.0, 200.0, 300.0, 150.0);
    let cg = rect.appkit_to_cg(primary_h);
    assert_eq!(cg.y, primary_h - 200.0 - 150.0);
    assert_eq!(cg.cg_to_appkit(primary_h), rect);
    // 副屏负坐标同样往返一致
    let secondary = Rect::new(-1512.0, -300.0, 800.0, 600.0);
    assert_eq!(
        secondary.appkit_to_cg(primary_h).cg_to_appkit(primary_h),
        secondary
    );
    assert_eq!(appkit_to_cg_y(0.0, 100.0, 1117.0), 1017.0);
    assert_eq!(cg_to_appkit_y(1017.0, 100.0, 1117.0), 0.0);
}
#[test]
fn scale_is_pixels_over_points() {
    let hd = display(1, 0.0, 0.0, 1512.0, 982.0, 2.0);
    assert_eq!(hd.scale(), 2.0);
    assert_eq!(hd.scale_y(), 2.0);
    assert_eq!(display(2, 0.0, 0.0, 1920.0, 1080.0, 1.0).scale(), 1.0);
    // 缩放比只能按实际捕获图推
    assert_eq!(hd.image_scale(Size::new(3024.0, 1964.0)), (2.0, 2.0));
    assert_eq!(hd.image_scale(Size::new(1512.0, 982.0)), (1.0, 1.0));
    let broken = DisplayGeometry {
        point_size: Size::new(0.0, 0.0),
        pixel_size: Size::new(0.0, 0.0),
        ..hd
    };
    assert_eq!(broken.scale(), 1.0);
}
#[test]
fn to_pixel_on_retina_doubles() {
    let d = display(1, 0.0, 0.0, 1512.0, 982.0, 2.0);
    let image = Size::new(3024.0, 1964.0);
    let p = to_pixel(Rect::new(100.0, 50.0, 100.0, 50.0), &d, image).unwrap();
    assert_eq!(
        p,
        PixelRect {
            x: 200,
            y: 100,
            w: 200,
            h: 100
        }
    );
}
#[test]
fn to_pixel_on_secondary_with_negative_origin() {
    let d = display(2, -1512.0, 0.0, 1512.0, 982.0, 1.0);
    let image = Size::new(1512.0, 982.0);
    let p = to_pixel(Rect::new(-1512.0, 0.0, 100.0, 50.0), &d, image).unwrap();
    assert_eq!(
        p,
        PixelRect {
            x: 0,
            y: 0,
            w: 100,
            h: 50
        }
    );
}
#[test]
fn to_pixel_clips_cross_screen_selection() {
    let d = display(1, 0.0, 0.0, 100.0, 100.0, 1.0);
    let image = Size::new(100.0, 100.0);
    let p = to_pixel(Rect::new(80.0, 0.0, 40.0, 20.0), &d, image).unwrap();
    assert_eq!(
        p,
        PixelRect {
            x: 80,
            y: 0,
            w: 20,
            h: 20
        }
    );
}
#[test]
fn integral_rounds_outward_and_can_be_zero() {
    let r = Rect::new(10.4, 20.6, 30.2, 40.1).integral();
    assert_eq!(r, Rect::new(10.0, 20.0, 31.0, 41.0));
    let zero = Rect::new(10.0, 10.0, 0.0, 0.0).integral();
    assert_eq!(zero.w, 0.0);
    let d = display(1, 0.0, 0.0, 10.0, 10.0, 1.0);
    assert_eq!(to_pixel(zero, &d, Size::new(10.0, 10.0)), None);
}
#[test]
fn one_point_selection_maps_to_one_pixel_at_1x() {
    let d = display(1, 0.0, 0.0, 100.0, 100.0, 1.0);
    let p = to_pixel(Rect::new(10.0, 10.0, 1.0, 1.0), &d, Size::new(100.0, 100.0)).unwrap();
    assert_eq!(
        p,
        PixelRect {
            x: 10,
            y: 10,
            w: 1,
            h: 1
        }
    );
}
#[test]
fn to_pixel_rejects_outside_and_empty() {
    let d = display(1, 0.0, 0.0, 100.0, 100.0, 1.0);
    let image = Size::new(100.0, 100.0);
    assert_eq!(to_pixel(Rect::new(200.0, 0.0, 10.0, 10.0), &d, image), None);
    assert_eq!(to_pixel(Rect::new(0.0, 0.0, 0.0, 0.0), &d, image), None);
    assert_eq!(
        to_pixel(Rect::new(0.0, 0.0, 10.0, 10.0), &d, Size::new(0.0, 0.0)),
        None
    );
}
#[test]
fn primary_display_picks_largest_overlap() {
    let displays = [
        display(1, 0.0, 0.0, 100.0, 100.0, 1.0),
        display(2, 100.0, 0.0, 100.0, 100.0, 1.0),
    ];
    let a = primary_display(&displays, Rect::new(40.0, 0.0, 100.0, 100.0)).unwrap();
    assert_eq!(a.display_id, 1);
    assert_eq!(a.local, Rect::new(40.0, 0.0, 100.0, 100.0));
    assert!((a.coverage - 0.6).abs() < 1e-9);
    let b = primary_display(&displays, Rect::new(120.0, 0.0, 50.0, 50.0)).unwrap();
    assert_eq!(b.display_id, 2);
    assert_eq!(b.local, Rect::new(20.0, 0.0, 50.0, 50.0));
    assert_eq!(
        primary_display(&displays, Rect::new(500.0, 0.0, 10.0, 10.0)),
        None
    );
}
#[test]
fn assign_single_rejects_cross_display() {
    let displays = [
        display(1, 0.0, 0.0, 100.0, 100.0, 1.0),
        display(2, 100.0, 0.0, 100.0, 100.0, 1.0),
    ];
    let ok = assign_single(&displays, Rect::new(10.0, 10.0, 60.0, 60.0)).unwrap();
    assert_eq!(ok.display_id, 1);
    let err = assign_single(&displays, Rect::new(40.0, 0.0, 100.0, 100.0)).unwrap_err();
    assert!(matches!(
        err,
        AssignError::CrossDisplay { display_id: 1, .. }
    ));
    assert!(err.message().contains("跨屏"));
    assert_eq!(
        assign_single(&[], Rect::new(0.0, 0.0, 1.0, 1.0)),
        Err(AssignError::NoDisplays)
    );
    assert_eq!(
        assign_single(&displays, Rect::new(0.0, 0.0, 0.0, 0.0)),
        Err(AssignError::EmptySelection)
    );
}
#[test]
fn compose_maps_local_points_into_image_pixels() {
    let origin = Point::new(100.0, 50.0);
    assert_eq!(
        compose_point(Point::new(150.0, 70.0), origin, 2.0),
        Point::new(100.0, 40.0)
    );
}
#[test]
fn point_pixel_conversion_round_trips() {
    let p = Point::new(123.5, 67.25);
    assert_eq!(pixel_to_point(point_to_pixel(p, 2.0), 2.0), p);
    assert_eq!(
        pixel_to_point(Point::new(10.0, 10.0), 0.0),
        Point::new(0.0, 0.0)
    );
}
#[test]
fn localize_round_trips() {
    let d = display(2, -1512.0, -200.0, 1512.0, 982.0, 2.0);
    let global = Rect::new(-1400.0, -150.0, 100.0, 50.0);
    let local = d.localize(global);
    assert_eq!(local, Rect::new(112.0, 50.0, 100.0, 50.0));
    assert_eq!(d.to_global(local), global);
    assert!(d.contains_point(Point::new(-1500.0, 0.0)));
    assert!(!d.contains_point(Point::new(1.0, 0.0)));
}
#[test]
fn union_and_intersection_handle_empty() {
    let a = Rect::new(0.0, 0.0, 10.0, 10.0);
    let b = Rect::new(20.0, 20.0, 10.0, 10.0);
    assert_eq!(a.intersection(b), None);
    assert_eq!(a.union(b), Rect::new(0.0, 0.0, 30.0, 30.0));
    assert_eq!(Rect::default().union(a), a);
    assert_eq!(a.union(Rect::default()), a);
    assert_eq!(
        a.intersection(Rect::new(5.0, 5.0, 10.0, 10.0)),
        Some(Rect::new(5.0, 5.0, 5.0, 5.0))
    );
}
