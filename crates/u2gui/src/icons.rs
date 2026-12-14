use std::f32::consts::TAU;

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Mapping,
    Macro,
    Stick,
    Trigger,
    Vibration,
    Light,
    Motion,
    Plus,
    Folder,
}

pub fn draw(p: &Painter, icon: Icon, r: Rect, c: Color32) {
    let s = r.width();
    let o = r.center();
    let at = |x: f32, y: f32| o + vec2(x, y) * s;
    let st = Stroke::new(s * 0.07, c);
    match icon {
        Icon::Mapping => {
            for (x, y) in [(0.0, -0.28), (0.0, 0.28), (-0.28, 0.0), (0.28, 0.0)] {
                p.circle_filled(at(x, y), s * 0.12, c);
            }
        }
        Icon::Macro => {
            let pts = [
                at(-0.28, 0.32),
                at(-0.28, -0.32),
                at(0.28, 0.32),
                at(0.28, -0.32),
            ];
            p.add(Shape::line(pts.to_vec(), st));
            for q in pts {
                p.circle_filled(q, s * 0.1, c);
            }
        }
        Icon::Stick => {
            p.circle_filled(at(0.0, -0.16), s * 0.22, c);
            p.line_segment([at(0.0, 0.0), at(0.0, 0.24)], Stroke::new(s * 0.12, c));
            p.rect_filled(
                Rect::from_center_size(at(0.0, 0.32), vec2(s * 0.62, s * 0.12)),
                s * 0.06,
                c,
            );
        }
        Icon::Trigger => {
            let pts = vec![
                at(-0.12, -0.38),
                at(0.08, -0.36),
                at(0.22, -0.1),
                at(0.26, 0.22),
                at(-0.18, 0.22),
                at(-0.24, -0.2),
            ];
            p.add(Shape::closed_line(pts, st));
            p.add(Shape::line(
                vec![at(-0.3, 0.38), at(0.0, 0.42), at(0.36, 0.3)],
                st,
            ));
        }
        Icon::Vibration => {
            p.rect_stroke(
                Rect::from_center_size(o, vec2(s * 0.3, s * 0.62)),
                s * 0.05,
                st,
                StrokeKind::Middle,
            );
            for side in [-1.0f32, 1.0] {
                let zig: Vec<Pos2> = (0..7)
                    .map(|i| {
                        at(
                            side * (0.32 + if i % 2 == 0 { 0.0 } else { 0.08 }),
                            -0.3 + i as f32 * 0.1,
                        )
                    })
                    .collect();
                p.add(Shape::line(zig, st));
            }
        }
        Icon::Light => {
            p.circle_stroke(o, s * 0.17, st);
            for i in 0..8 {
                let a = i as f32 * TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([o + d * s * 0.28, o + d * s * 0.42], st);
            }
        }
        Icon::Plus => {
            p.line_segment([at(0.0, -0.32), at(0.0, 0.32)], st);
            p.line_segment([at(-0.32, 0.0), at(0.32, 0.0)], st);
        }
        Icon::Folder => {
            let pts = vec![
                at(-0.4, -0.28),
                at(-0.1, -0.28),
                at(0.0, -0.18),
                at(0.4, -0.18),
                at(0.4, 0.3),
                at(-0.4, 0.3),
            ];
            p.add(Shape::closed_line(pts, st));
            p.line_segment([at(-0.4, -0.08), at(0.4, -0.08)], st);
        }
        Icon::Motion => {
            p.circle_filled(o, s * 0.09, c);
            for tilt in [-0.45f32, 0.45] {
                let (sn, cs) = tilt.sin_cos();
                let pts: Vec<Pos2> = (0..40)
                    .map(|i| {
                        let t = i as f32 / 40.0 * TAU;
                        let (x, y) = (0.4 * t.cos(), 0.15 * t.sin());
                        at(x * cs - y * sn, x * sn + y * cs)
                    })
                    .collect();
                p.add(Shape::closed_line(pts, st));
            }
        }
    }
}
