//! Shape geometry and hit testing, one case per preset.

use notecraft_core::{InkColor, Shape, ShapeKind, Vec2};

use super::*;

fn shape(kind: ShapeKind) -> Shape {
    Shape {
        id: "sh1".into(),
        kind,
        x: 100.0,
        y: 200.0,
        w: 120.0,
        h: 80.0,
        rot: 0.0,
        stroke: InkColor::BLACK,
        width: 2.0,
        fill: None,
    }
}

fn line(kind: ShapeKind) -> Shape {
    Shape {
        w: 100.0,
        h: 0.0,
        ..shape(kind)
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.0e-3
}

fn extent(shape: &Shape) -> Aabb {
    let mut points = paths(shape).into_iter().flat_map(|p| p.points);
    let first = points.next().expect("a point");
    points.fold(Aabb::from_point(first), Aabb::include)
}

#[test]
fn every_preset_draws_something_inside_its_box() {
    for kind in ShapeKind::ALL {
        let s = if kind.is_line() {
            line(kind)
        } else {
            shape(kind)
        };
        let drawn = paths(&s);
        assert!(!drawn.is_empty(), "{kind:?}");
        for path in &drawn {
            assert!(path.points.len() >= 2, "{kind:?}");
            assert!(path.points.iter().all(|p| p.is_finite()), "{kind:?}");
        }
        let b = extent(&s);
        let slack = 0.01;
        assert!(
            b.min.x >= s.x - slack && b.max.x <= s.x + s.w + slack,
            "{kind:?} x"
        );
        if !kind.is_line() {
            assert!(
                b.min.y >= s.y - slack && b.max.y <= s.y + s.h + slack,
                "{kind:?} y"
            );
        }
    }
}

#[test]
fn the_filled_presets_touch_all_four_sides_of_the_box() {
    for kind in [
        ShapeKind::Rectangle,
        ShapeKind::RoundedRectangle,
        ShapeKind::Ellipse,
        ShapeKind::Triangle,
        ShapeKind::RightTriangle,
        ShapeKind::Diamond,
        ShapeKind::Pentagon,
        ShapeKind::Hexagon,
        ShapeKind::Parallelogram,
        ShapeKind::Trapezoid,
        ShapeKind::Star,
    ] {
        let s = shape(kind);
        let b = extent(&s);
        assert!(near(b.min.x, s.x), "{kind:?} left {}", b.min.x);
        assert!(near(b.max.x, s.x + s.w), "{kind:?} right {}", b.max.x);
        assert!(near(b.min.y, s.y), "{kind:?} top {}", b.min.y);
        assert!(near(b.max.y, s.y + s.h), "{kind:?} bottom {}", b.max.y);
    }
}

#[test]
fn polygon_presets_have_their_corner_counts() {
    let corners = |kind| {
        let s = shape(kind);
        local_paths(&s).first().map_or(0, |p| p.points.len())
    };
    assert_eq!(corners(ShapeKind::Rectangle), 4);
    assert_eq!(corners(ShapeKind::Triangle), 3);
    assert_eq!(corners(ShapeKind::RightTriangle), 3);
    assert_eq!(corners(ShapeKind::Diamond), 4);
    assert_eq!(corners(ShapeKind::Pentagon), 5);
    assert_eq!(corners(ShapeKind::Hexagon), 6);
    assert_eq!(corners(ShapeKind::Parallelogram), 4);
    assert_eq!(corners(ShapeKind::Trapezoid), 4);
    assert_eq!(corners(ShapeKind::Star), 10);
    assert!(corners(ShapeKind::Ellipse) >= 32);
    assert!(corners(ShapeKind::RoundedRectangle) >= 16);
    assert!(corners(ShapeKind::Cloud) >= 32);
}

#[test]
fn lines_run_between_their_corners_and_arrows_have_heads() {
    let l = Shape {
        x: 10.0,
        y: 10.0,
        w: -40.0,
        h: 30.0,
        ..shape(ShapeKind::Line)
    };
    let p = paths(&l);
    assert_eq!(p.len(), 1);
    assert!(near(p[0].points[0].x, 10.0) && near(p[0].points[0].y, 10.0));
    assert!(near(p[0].points[1].x, -30.0) && near(p[0].points[1].y, 40.0));
    let heads = |kind| paths(&line(kind)).iter().filter(|p| p.head).count();
    assert_eq!(heads(ShapeKind::Line), 0);
    assert_eq!(heads(ShapeKind::Arrow), 1);
    assert_eq!(heads(ShapeKind::DoubleArrow), 2);
    // The head's tip is the line's end point.
    let arrow = paths(&line(ShapeKind::Arrow));
    let head = arrow.iter().find(|p| p.head).expect("a head");
    assert!(near(head.points[0].x, 200.0) && near(head.points[0].y, 200.0));
}

#[test]
fn the_axes_have_two_heads_and_an_l_shaped_shaft() {
    let s = shape(ShapeKind::Axes);
    let drawn = paths(&s);
    assert_eq!(drawn.iter().filter(|p| p.head).count(), 2);
    let shaft = drawn.iter().find(|p| !p.head).expect("a shaft");
    assert_eq!(shaft.points.len(), 3);
    // The corner of the L is near the bottom left of the box.
    assert!(shaft.points[1].x > 100.0 && shaft.points[1].x < 115.0);
    assert!(shaft.points[1].y < 280.0 && shaft.points[1].y > 265.0);
}

#[test]
fn a_turned_shape_moves_its_points_about_the_center() {
    let mut s = shape(ShapeKind::Rectangle);
    s.rot = 90.0;
    let b = extent(&s);
    // 120 by 80 turned a quarter is 80 by 120 about the same center (160, 240).
    assert!(near(b.min.x, 120.0) && near(b.max.x, 200.0));
    assert!(near(b.min.y, 180.0) && near(b.max.y, 300.0));
    let back = to_local(&s, to_page(&s, Vec2::new(30.0, -10.0)));
    assert!(near(back.x, 30.0) && near(back.y, -10.0));
}

#[test]
fn an_outline_shape_is_hit_on_its_edge_and_not_inside() {
    for kind in ShapeKind::ALL {
        if kind.is_line() {
            continue;
        }
        let s = shape(kind);
        // Every drawn outline point is on the shape.
        for path in paths(&s) {
            for p in &path.points {
                assert!(hit_test(&s, *p, 0.0), "{kind:?} at {p:?}");
            }
        }
        assert!(!hit_test(&s, Vec2::new(1000.0, 1000.0), 3.0), "{kind:?}");
    }
    // The empty inside of an outline-only shape is not a hit.
    let rect = shape(ShapeKind::Rectangle);
    assert!(!hit_test(&rect, Vec2::new(160.0, 240.0), 3.0));
    assert!(hit_test(&rect, Vec2::new(101.0, 240.0), 0.0));
    assert!(hit_test(&rect, Vec2::new(96.0, 240.0), 3.0));
    assert!(!hit_test(&rect, Vec2::new(90.0, 240.0), 3.0));
}

#[test]
fn a_filled_shape_is_hit_inside_for_every_closed_preset() {
    for kind in ShapeKind::ALL {
        if !kind.is_closed() {
            continue;
        }
        let mut s = shape(kind);
        s.fill = Some(InkColor([200, 100, 50, 255]));
        // The center of the box is inside every one of them (the star, the cloud, the
        // triangles included).
        let center = s.center();
        let inside = match kind {
            ShapeKind::RightTriangle => Vec2::new(s.x + 25.0, s.y + 55.0),
            ShapeKind::Triangle => Vec2::new(center.x, center.y + 10.0),
            _ => center,
        };
        assert!(hit_test(&s, inside, 0.0), "{kind:?}");
        assert!(
            !hit_test(&s, Vec2::new(s.x - 50.0, s.y - 50.0), 0.0),
            "{kind:?}"
        );
    }
    // A fully transparent fill does not catch clicks.
    let mut clear = shape(ShapeKind::Ellipse);
    clear.fill = Some(InkColor([0, 0, 0, 0]));
    assert!(!hit_test(&clear, clear.center(), 0.0));
}

#[test]
fn the_corner_of_a_triangle_box_is_not_inside_the_triangle() {
    let mut tri = shape(ShapeKind::Triangle);
    tri.fill = Some(InkColor::BLACK);
    assert!(!hit_test(&tri, Vec2::new(tri.x + 2.0, tri.y + 2.0), 0.0));
    assert!(hit_test(
        &tri,
        Vec2::new(tri.x + tri.w / 2.0, tri.y + 30.0),
        0.0
    ));
}

#[test]
fn a_turned_shape_is_hit_where_it_is_drawn() {
    let mut s = shape(ShapeKind::Rectangle);
    s.rot = 90.0;
    // The unturned left edge was x = 100; turned a quarter, the box is 80 wide at 120..200.
    assert!(hit_test(&s, Vec2::new(120.0, 240.0), 0.0));
    assert!(!hit_test(&s, Vec2::new(100.0, 240.0), 0.0));
}

#[test]
fn a_line_is_hit_near_its_stroke_and_an_arrow_head_is_hit_inside() {
    let l = line(ShapeKind::Line);
    assert!(hit_test(&l, Vec2::new(150.0, 200.0), 0.0));
    assert!(hit_test(&l, Vec2::new(150.0, 204.0), 4.0));
    assert!(!hit_test(&l, Vec2::new(150.0, 215.0), 4.0));
    assert!(!hit_test(&l, Vec2::new(250.0, 200.0), 4.0));
    let arrow = Shape {
        width: 6.0,
        ..line(ShapeKind::Arrow)
    };
    // Inside the head, off the shaft's own width.
    assert!(hit_test(&arrow, Vec2::new(194.0, 203.5), 0.0));
}

#[test]
fn hostile_input_to_hit_testing_gives_no_hit() {
    let s = shape(ShapeKind::Star);
    assert!(!hit_test(&s, Vec2::new(f32::NAN, 0.0), 3.0));
    assert!(!hit_test(&s, Vec2::new(f32::INFINITY, f32::NAN), f32::NAN));
}

#[test]
fn ear_clipping_covers_the_area_of_a_concave_polygon() {
    let area = |poly: &[Vec2], tris: &[[u32; 3]]| -> f32 {
        tris.iter()
            .map(|t| {
                let a = poly[t[0] as usize];
                let b = poly[t[1] as usize];
                let c = poly[t[2] as usize];
                cross(a, b, c).abs() / 2.0
            })
            .sum()
    };
    let poly_area = |poly: &[Vec2]| -> f32 {
        poly.iter()
            .zip(poly.iter().cycle().skip(1))
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum::<f32>()
            .abs()
            / 2.0
    };
    for kind in ShapeKind::ALL {
        let mut s = shape(kind);
        s.fill = Some(InkColor::BLACK);
        let Some(poly) = local_fill_area(&s) else {
            continue;
        };
        let tris = triangulate(&poly);
        assert_eq!(tris.len(), poly.len() - 2, "{kind:?}");
        let (covered, whole) = (area(&poly, &tris), poly_area(&poly));
        assert!(
            (covered - whole).abs() < whole * 0.001,
            "{kind:?}: {covered} vs {whole}"
        );
    }
}

#[test]
fn triangulating_junk_never_panics() {
    assert!(triangulate(&[]).is_empty());
    assert!(triangulate(&[Vec2::ZERO, Vec2::new(1.0, 0.0)]).is_empty());
    let twisted = [
        Vec2::new(0.0, 0.0),
        Vec2::new(10.0, 10.0),
        Vec2::new(10.0, 0.0),
        Vec2::new(0.0, 10.0),
    ];
    let _ = triangulate(&twisted);
    let same = vec![Vec2::new(3.0, 3.0); 50];
    let _ = triangulate(&same);
    let nan = [Vec2::new(f32::NAN, 0.0), Vec2::ZERO, Vec2::new(1.0, 1.0)];
    let _ = triangulate(&nan);
}

#[test]
fn a_box_has_eight_resize_handles_and_a_rotate_knob() {
    let s = shape(ShapeKind::Rectangle);
    let hs = handles(&s, 24.0);
    assert_eq!(hs.len(), 9);
    assert_eq!(
        hs.iter()
            .filter(|(h, _)| matches!(h, Handle::Resize { .. }))
            .count(),
        8
    );
    let knob = hs
        .iter()
        .find(|(h, _)| *h == Handle::Rotate)
        .expect("knob")
        .1;
    assert!(near(knob.x, 160.0) && near(knob.y, 200.0 - 24.0));
    let corner = hs
        .iter()
        .find(|(h, _)| *h == Handle::Resize { sx: 1, sy: 1 })
        .expect("corner")
        .1;
    assert!(near(corner.x, 220.0) && near(corner.y, 280.0));
}

#[test]
fn a_line_has_two_endpoint_handles_and_a_knob_off_to_the_side() {
    let hs = handles(&line(ShapeKind::Arrow), 20.0);
    assert_eq!(hs.len(), 3);
    assert_eq!(hs[0].0, Handle::Endpoint(0));
    let knob = hs[2].1;
    // The line is flat, so the knob sits above its middle.
    assert!(near(knob.x, 150.0) && near(knob.y, 180.0));
}

#[test]
fn dragging_a_corner_keeps_the_opposite_corner_in_place() {
    let s = shape(ShapeKind::Rectangle);
    let r = resized(
        &s,
        Handle::Resize { sx: 1, sy: 1 },
        Vec2::new(260.0, 330.0),
        false,
    );
    assert!(near(r.x, 100.0) && near(r.y, 200.0));
    assert!(near(r.w, 160.0) && near(r.h, 130.0));
    let r = resized(
        &s,
        Handle::Resize { sx: -1, sy: -1 },
        Vec2::new(60.0, 150.0),
        false,
    );
    assert!(near(r.x, 60.0) && near(r.y, 150.0));
    assert!(near(r.x + r.w, 220.0) && near(r.y + r.h, 280.0));
}

#[test]
fn dragging_an_edge_changes_one_side_only() {
    let s = shape(ShapeKind::Ellipse);
    let r = resized(
        &s,
        Handle::Resize { sx: 1, sy: 0 },
        Vec2::new(300.0, 999.0),
        false,
    );
    assert!(near(r.x, 100.0) && near(r.w, 200.0));
    assert!(near(r.y, 200.0) && near(r.h, 80.0));
    let r = resized(
        &s,
        Handle::Resize { sx: 0, sy: -1 },
        Vec2::new(0.0, 160.0),
        false,
    );
    assert!(near(r.y, 160.0) && near(r.h, 120.0));
    assert!(near(r.x, 100.0) && near(r.w, 120.0));
}

#[test]
fn dragging_past_the_opposite_side_flips_the_box() {
    let s = shape(ShapeKind::Rectangle);
    let r = resized(
        &s,
        Handle::Resize { sx: 1, sy: 1 },
        Vec2::new(40.0, 150.0),
        false,
    );
    assert!(near(r.x, 40.0) && near(r.w, 60.0));
    assert!(near(r.y, 150.0) && near(r.h, 50.0));
}

#[test]
fn shift_keeps_the_proportions_of_a_corner_drag() {
    let s = shape(ShapeKind::Rectangle);
    // 120 by 80; drag the corner out 60 across and 0 down: width 180 means height 120.
    let r = resized(
        &s,
        Handle::Resize { sx: 1, sy: 1 },
        Vec2::new(280.0, 280.0),
        true,
    );
    assert!(near(r.w / r.h, 1.5), "{} by {}", r.w, r.h);
    assert!(near(r.x, 100.0) && near(r.y, 200.0));
    assert!(near(r.w, 180.0));
}

#[test]
fn a_resize_of_a_turned_shape_keeps_the_far_corner_fixed_on_the_page() {
    let mut s = shape(ShapeKind::Rectangle);
    s.rot = 30.0;
    let anchor = to_page(&s, Vec2::new(-60.0, -40.0));
    // Drag the bottom right corner a little further along the shape's own axes.
    let target = to_page(&s, Vec2::new(90.0, 40.0));
    let r = resized(&s, Handle::Resize { sx: 1, sy: 1 }, target, false);
    assert!(near(r.rot, 30.0));
    assert!(near(r.w, 150.0) && near(r.h, 80.0));
    let new_anchor = to_page(&r, Vec2::new(-r.w / 2.0, -r.h / 2.0));
    assert!(near(new_anchor.x, anchor.x) && near(new_anchor.y, anchor.y));
}

#[test]
fn a_resize_never_goes_below_the_smallest_side() {
    let s = shape(ShapeKind::Rectangle);
    let r = resized(
        &s,
        Handle::Resize { sx: 1, sy: 1 },
        Vec2::new(100.0, 200.0),
        false,
    );
    assert!(r.w >= notecraft_core::shape::MIN_SHAPE_SIDE);
    assert!(r.h >= notecraft_core::shape::MIN_SHAPE_SIDE);
    let same = resized(
        &s,
        Handle::Resize { sx: 1, sy: 1 },
        Vec2::new(f32::NAN, 0.0),
        false,
    );
    assert_eq!(same, s);
}

#[test]
fn dragging_an_end_point_moves_only_that_end() {
    let l = line(ShapeKind::Arrow);
    let r = resized(&l, Handle::Endpoint(1), Vec2::new(220.0, 260.0), false);
    assert!(near(r.x, 100.0) && near(r.y, 200.0));
    assert!(near(r.w, 120.0) && near(r.h, 60.0));
    let r = resized(&l, Handle::Endpoint(0), Vec2::new(40.0, 150.0), false);
    let (a, b) = endpoints(&r);
    assert!(near(a.x, 40.0) && near(a.y, 150.0));
    assert!(near(b.x, 200.0) && near(b.y, 200.0));
}

#[test]
fn shift_snaps_a_line_to_45_degrees() {
    let l = line(ShapeKind::Line);
    let r = resized(&l, Handle::Endpoint(1), Vec2::new(300.0, 230.0), true);
    // From (100, 200) toward (300, 230): about 8.5 degrees, so it snaps to flat.
    assert!(near(r.h, 0.0), "{}", r.h);
    let r = resized(&l, Handle::Endpoint(1), Vec2::new(300.0, 380.0), true);
    assert!(near(r.w, r.h), "{} {}", r.w, r.h);
}

#[test]
fn constraining_a_drag_makes_squares_circles_and_45_degree_lines() {
    let a = Vec2::new(50.0, 50.0);
    let c = constrained_corner(ShapeKind::Ellipse, a, Vec2::new(150.0, 80.0));
    assert_eq!(c, Vec2::new(150.0, 150.0));
    let c = constrained_corner(ShapeKind::Rectangle, a, Vec2::new(20.0, 90.0));
    assert_eq!(c, Vec2::new(10.0, 90.0));
    let c = constrained_corner(ShapeKind::Arrow, a, Vec2::new(150.0, 60.0));
    assert!(near(c.y, 50.0) && c.x > 149.0 && c.x < 152.0, "{c:?}");
    let c = constrained_corner(ShapeKind::Line, a, Vec2::new(130.0, 120.0));
    assert!(near(c.x - a.x, c.y - a.y));
}

#[test]
fn the_rotate_handle_turns_the_shape_by_the_angle_the_pointer_sweeps() {
    let s = shape(ShapeKind::Rectangle);
    let c = s.center();
    // From straight above the center to straight right of it: a quarter turn clockwise.
    let delta = rotation_for(
        &s,
        c + Vec2::new(0.0, -50.0),
        c + Vec2::new(50.0, 0.0),
        false,
    );
    assert!(near(delta, 90.0), "{delta}");
    let delta = rotation_for(
        &s,
        c + Vec2::new(0.0, -50.0),
        c + Vec2::new(-50.0, 0.0),
        false,
    );
    assert!(near(delta, -90.0), "{delta}");
    assert_eq!(rotation_for(&s, c, c + Vec2::new(5.0, 0.0), false), 0.0);
    assert_eq!(rotation_for(&s, Vec2::new(f32::NAN, 0.0), c, false), 0.0);
}

#[test]
fn shift_rotates_to_multiples_of_15_degrees() {
    let mut s = shape(ShapeKind::Rectangle);
    s.rot = 7.0;
    let c = s.center();
    let up = c + Vec2::new(0.0, -50.0);
    let to = c + Vec2::new(
        50.0 * 20.0_f32.to_radians().sin(),
        -50.0 * 20.0_f32.to_radians().cos(),
    );
    let delta = rotation_for(&s, up, to, true);
    // 7 + 20 = 27, nearest multiple of 15 is 30.
    assert!(near(7.0 + delta, 30.0), "{delta}");
}

#[test]
fn rotating_a_box_changes_rot_and_rotating_a_line_turns_its_end_points() {
    let s = rotate_shape(&shape(ShapeKind::Star), 45.0);
    assert!(near(s.rot, 45.0));
    assert!(near(s.x, 100.0) && near(s.w, 120.0));
    let l = rotate_shape(&line(ShapeKind::Line), 90.0);
    assert!(near(l.rot, 0.0));
    assert!(near(l.w, 0.0) && near(l.h, 100.0));
    assert!(near(l.center().x, 150.0) && near(l.center().y, 200.0));
}

#[test]
fn the_layer_orders_finds_and_numbers_shapes() {
    let mut layer = ShapeLayer::new();
    assert_eq!(layer.next_id(), "sh1");
    let a = Shape {
        id: "sh1".into(),
        fill: Some(InkColor::BLACK),
        ..shape(ShapeKind::Rectangle)
    };
    let b = Shape {
        id: "sh7".into(),
        fill: Some(InkColor::BLACK),
        ..shape(ShapeKind::Rectangle)
    };
    assert!(layer.add(a.clone()));
    assert!(layer.add(b));
    assert!(!layer.add(a.clone()), "ids are unique");
    assert_eq!(layer.next_id(), "sh8");
    // Both cover the same spot; the one added last is on top.
    assert_eq!(
        layer
            .topmost_at(Vec2::new(150.0, 240.0), 0.0)
            .map(|s| s.id.as_str()),
        Some("sh7")
    );
    assert!(layer.insert(
        0,
        Shape {
            id: "back".into(),
            ..a.clone()
        }
    ));
    assert_eq!(layer.position("back"), Some(0));
    assert_eq!(layer.remove("sh7").map(|s| s.id), Some("sh7".to_owned()));
    assert!(layer.remove("sh7").is_none());
    assert!(layer.replace(
        1,
        Shape {
            x: 5.0,
            ..a.clone()
        }
    ));
    assert!(!layer.replace(
        1,
        Shape {
            id: "other".into(),
            ..a
        }
    ));
    assert_eq!(layer.get("sh1").map(|s| s.x), Some(5.0));
}

#[test]
fn the_layer_stops_at_the_page_limit() {
    let many = (0..notecraft_core::shape::MAX_SHAPES + 5).map(|i| Shape {
        id: format!("sh{i}"),
        ..shape(ShapeKind::Line)
    });
    let layer = ShapeLayer::from_shapes(many);
    assert_eq!(layer.len(), notecraft_core::shape::MAX_SHAPES);
}

#[test]
fn shapes_in_returns_only_the_shapes_on_screen() {
    let layer = ShapeLayer::from_shapes([
        Shape {
            id: "a".into(),
            ..shape(ShapeKind::Rectangle)
        },
        Shape {
            id: "b".into(),
            x: 5000.0,
            ..shape(ShapeKind::Rectangle)
        },
    ]);
    let area = Aabb::new(Vec2::new(0.0, 0.0), Vec2::new(800.0, 600.0));
    let ids: Vec<&str> = layer.shapes_in(area).map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["a"]);
}
