use std::f32::consts::{PI, TAU};

use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2,
};

use crate::input::State;
use crate::shapes;
use crate::theme::{ACCENT, ACCENT_DARK, BG};

const INK: Color32 = Color32::from_rgb(0xE6, 0xE6, 0xE6);
const FAINT: Color32 = Color32::from_rgb(0x8A, 0x8A, 0x8A);

pub const LS: (f32, f32) = (205.0, 226.0);
pub const RS: (f32, f32) = (612.0, 378.0);
const DPAD: (f32, f32) = (348.0, 377.0);
const DPAD_ARM: (f32, f32) = (29.0, 84.0);
const FACE: [(&str, f32, f32); 4] = [
    ("Y", 757.0, 157.0),
    ("X", 688.0, 226.0),
    ("B", 826.0, 226.0),
    ("A", 757.0, 294.0),
];
const FACE_R: f32 = 33.0;
const SMALL: [(&str, f32, f32, f32); 4] = [
    ("Select", 355.0, 141.0, 23.0),
    ("Home", 480.0, 141.0, 30.0),
    ("Start", 606.0, 141.0, 23.0),
    ("Star", 546.0, 212.0, 23.0),
];
const STICK_R: f32 = 67.0;
const CAP_R: f32 = 47.0;
const WELL_R: f32 = 75.0;
pub const RING_R: f32 = 88.0;
type Part = (f32, f32, f32, f32, f32);

pub const GRIPS: [(f32, f32); 2] = [(125.0, 590.0), (835.0, 590.0)];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
}

#[derive(Clone, Copy)]
pub struct Pad {
    origin: Pos2,
    k: f32,
    size: Vec2,
}

impl Pad {
    fn fit_size(area: Rect, size: Vec2) -> Self {
        let k = (area.width() / size.x)
            .min(area.height() / size.y)
            .max(0.05);
        Pad {
            origin: area.center() - size * k / 2.0,
            k,
            size,
        }
    }

    pub fn fit(area: Rect) -> Self {
        Self::fit_size(area, vec2(960.0, 740.0))
    }

    pub fn fit_top(area: Rect) -> Self {
        Self::fit_size(area, vec2(960.0, 560.0))
    }

    pub fn p(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.k
    }

    pub fn s(&self, v: f32) -> f32 {
        v * self.k
    }

    pub fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(self.p(x0, y0), self.p(x1, y1))
    }

    pub fn bounds(&self) -> Rect {
        Rect::from_min_size(self.origin, self.size * self.k)
    }

    fn line(&self) -> Stroke {
        Stroke::new(self.s(2.4).clamp(1.2, 2.2), INK)
    }

    fn thin(&self) -> Stroke {
        Stroke::new(self.s(1.6).clamp(0.8, 1.4), FAINT)
    }

    fn font(&self, size: f32, min: f32) -> FontId {
        FontId::proportional(self.s(size).max(min))
    }
}

#[derive(Clone, Copy)]
pub enum Shape2 {
    Round,
    Rect(f32),
}

pub struct Spot {
    pub button: &'static str,
    pub rect: Rect,
    pub shape: Shape2,
}

fn round_spot(pad: &Pad, button: &'static str, x: f32, y: f32, r: f32) -> Spot {
    Spot {
        button,
        rect: Rect::from_center_size(pad.p(x, y), Vec2::splat(pad.s(r * 2.0))),
        shape: Shape2::Round,
    }
}

fn rect_spot(pad: &Pad, button: &'static str, (x0, y0, x1, y1, r): Part) -> Spot {
    Spot {
        button,
        rect: pad.rect(x0, y0, x1, y1),
        shape: Shape2::Rect(pad.s(r)),
    }
}

fn dpad_arms() -> [(&'static str, Part); 4] {
    let (cx, cy) = DPAD;
    let (a, l) = DPAD_ARM;
    [
        ("Up", (cx - a, cy - l, cx + a, cy - a, 6.0)),
        ("Down", (cx - a, cy + a, cx + a, cy + l, 6.0)),
        ("Left", (cx - l, cy - a, cx - a, cy + a, 6.0)),
        ("Right", (cx + a, cy - a, cx + l, cy + a, 6.0)),
    ]
}

const FRONT_BUMPERS: [(&str, Part); 2] = [
    ("LB", (104.0, 44.0, 300.0, 98.0, 24.0)),
    ("RB", (660.0, 44.0, 856.0, 98.0, 24.0)),
];

pub fn front_spots(pad: &Pad) -> Vec<Spot> {
    let mut spots: Vec<Spot> = FACE
        .iter()
        .map(|&(b, x, y)| round_spot(pad, b, x, y, FACE_R))
        .collect();
    spots.push(round_spot(pad, "L3", LS.0, LS.1, STICK_R));
    spots.push(round_spot(pad, "R3", RS.0, RS.1, STICK_R));
    spots.extend(dpad_arms().into_iter().map(|(b, r)| rect_spot(pad, b, r)));
    spots.extend(
        SMALL
            .iter()
            .map(|&(b, x, y, r)| round_spot(pad, b, x, y, r)),
    );
    spots.extend(FRONT_BUMPERS.into_iter().map(|(b, r)| rect_spot(pad, b, r)));
    spots
}

const BACK_PARTS: [(&str, Part); 8] = [
    ("RT", (95.0, 52.0, 232.0, 142.0, 34.0)),
    ("LT", (728.0, 52.0, 865.0, 142.0, 34.0)),
    ("RB", (104.0, 20.0, 232.0, 50.0, 14.0)),
    ("LB", (728.0, 20.0, 856.0, 50.0, 14.0)),
    ("P4", (236.0, 44.0, 302.0, 80.0, 12.0)),
    ("P3", (658.0, 44.0, 724.0, 80.0, 12.0)),
    ("P1", (210.0, 303.0, 322.0, 447.0, 34.0)),
    ("P2", (638.0, 303.0, 750.0, 447.0, 34.0)),
];

pub fn back_spots(pad: &Pad) -> Vec<Spot> {
    BACK_PARTS
        .into_iter()
        .map(|(b, r)| rect_spot(pad, b, r))
        .collect()
}

const TOP_PARTS: [(&str, &str, Part); 6] = [
    ("LT", "LT", (80.0, 95.0, 213.0, 236.0, 30.0)),
    ("RT", "RT", (747.0, 95.0, 880.0, 236.0, 30.0)),
    ("LB", "LB", (78.0, 236.0, 297.0, 333.0, 22.0)),
    ("RB", "RB", (663.0, 236.0, 882.0, 333.0, 22.0)),
    ("P3", "L4", (213.0, 207.0, 297.0, 266.0, 10.0)),
    ("P4", "R4", (663.0, 207.0, 747.0, 266.0, 10.0)),
];

pub fn top_spots(pad: &Pad) -> Vec<Spot> {
    TOP_PARTS
        .into_iter()
        .map(|(b, _, r)| rect_spot(pad, b, r))
        .collect()
}

fn outline(painter: &Painter, pad: &Pad, points: &[(f32, f32)]) {
    let pts: Vec<Pos2> = points.iter().map(|&(x, y)| pad.p(x, y)).collect();
    painter.add(Shape::closed_line(pts, pad.line()));
}

fn curve(painter: &Painter, pad: &Pad, points: &[(f32, f32)], stroke: Stroke) {
    let n = points.len();
    let at = |i: usize| vec2(points[i.min(n - 1)].0, points[i.min(n - 1)].1);
    let mut out = Vec::new();
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (at(i.saturating_sub(1)), at(i), at(i + 1), at(i + 2));
        for step in 0..10 {
            let t = step as f32 / 10.0;
            let (t2, t3) = (t * t, t * t * t);
            let v = 0.5
                * (2.0 * p1
                    + (p2 - p0) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3);
            out.push(pad.p(v.x, v.y));
        }
    }
    let last = at(n - 1);
    out.push(pad.p(last.x, last.y));
    painter.add(Shape::line(out, stroke));
}

fn part(
    painter: &Painter,
    pad: &Pad,
    (x0, y0, x1, y1, r): Part,
    stroke: Stroke,
    fill: Option<Color32>,
) {
    let rect = pad.rect(x0, y0, x1, y1);
    if let Some(fill) = fill {
        painter.rect_filled(rect, pad.s(r), fill);
    }
    painter.rect_stroke(rect, pad.s(r), stroke, StrokeKind::Middle);
}

fn lit(live: Option<&State>, button: &str) -> bool {
    live.is_some_and(|s| s.down(button))
}

pub fn led_ring(
    painter: &Painter,
    center: Pos2,
    r: f32,
    width: f32,
    colors: &[Color32],
    selected: Option<usize>,
) {
    let n = colors.len().max(1);
    let seg = TAU / n as f32;
    let gap = if n > 1 { 0.05 } else { 0.0 };
    let arc = |i: usize| -> Vec<Pos2> {
        let a0 = -PI / 2.0 + i as f32 * seg + gap;
        let a1 = a0 + seg - 2.0 * gap;
        (0..=10)
            .map(|j| {
                let a = a0 + (a1 - a0) * j as f32 / 10.0;
                center + vec2(a.cos(), a.sin()) * r
            })
            .collect()
    };
    for (i, color) in colors.iter().enumerate() {
        if selected == Some(i) {
            painter.add(Shape::line(
                arc(i),
                Stroke::new(width + 6.0, Color32::WHITE),
            ));
        }
        painter.add(Shape::line(arc(i), Stroke::new(width, *color)));
    }
}

pub fn ring_hit(pad: &Pad, pos: Pos2, per_ring: usize) -> Option<usize> {
    for (ring, (x, y)) in [LS, RS].into_iter().enumerate() {
        let d = pos - pad.p(x, y);
        if (d.length() - pad.s(RING_R)).abs() <= pad.s(16.0) {
            let seg = TAU / per_ring as f32;
            let i = ((d.y.atan2(d.x) + PI / 2.0).rem_euclid(TAU) / seg) as usize;
            return Some(ring * per_ring + i.min(per_ring - 1));
        }
    }
    None
}

fn stick(
    painter: &Painter,
    pad: &Pad,
    (x, y): (f32, f32),
    tilt: [f32; 2],
    pressed: bool,
    ring: Option<(&[Color32], Option<usize>)>,
) {
    let c = pad.p(x, y);
    match ring {
        Some((colors, selected)) => {
            led_ring(painter, c, pad.s(RING_R), pad.s(10.0), colors, selected)
        }
        None => {
            painter.circle_stroke(c, pad.s(WELL_R), pad.thin());
        }
    }
    painter.circle_stroke(c, pad.s(STICK_R), pad.line());
    let cap = c + vec2(tilt[0], tilt[1]) * pad.s(STICK_R - CAP_R);
    if pressed {
        painter.circle_filled(cap, pad.s(CAP_R), ACCENT);
    }
    painter.circle_stroke(
        cap,
        pad.s(CAP_R),
        if pressed {
            Stroke::new(pad.line().width, ACCENT)
        } else {
            pad.line()
        },
    );
    painter.circle_stroke(cap, pad.s(CAP_R - 12.0), pad.thin());
}

pub struct Rings<'a> {
    pub left: &'a [Color32],
    pub right: &'a [Color32],
    pub selected: Option<usize>,
}

pub fn front(painter: &Painter, pad: &Pad, rings: Option<&Rings>, live: Option<&State>) {
    outline(painter, pad, &shapes::FRONT);
    for (button, r) in FRONT_BUMPERS {
        let on = lit(live, button);
        let (x0, x1) = (r.0, r.2);
        let pts = if x0 < 480.0 {
            [(100.0, 104.0), (140.0, 80.0), (210.0, 62.0), (305.0, 52.0)]
        } else {
            [(860.0, 104.0), (820.0, 80.0), (750.0, 62.0), (655.0, 52.0)]
        };
        curve(
            painter,
            pad,
            &pts,
            if on {
                Stroke::new(pad.s(5.0).max(2.0), ACCENT)
            } else {
                pad.thin()
            },
        );
        if on {
            painter.text(
                pad.p((x0 + x1) / 2.0, 66.0),
                Align2::CENTER_CENTER,
                button,
                pad.font(22.0, 9.0),
                ACCENT,
            );
        }
    }

    let per = rings.map_or(0, |r| r.left.len());
    let pick = |base: usize| {
        rings
            .and_then(|r| r.selected)
            .and_then(|s| s.checked_sub(base))
            .filter(|s| *s < per)
    };
    let sticks = live.map_or([[0.0; 2]; 2], |s| s.sticks);
    stick(
        painter,
        pad,
        LS,
        sticks[0],
        lit(live, "L3"),
        rings.map(|r| (r.left, pick(0))),
    );
    stick(
        painter,
        pad,
        RS,
        sticks[1],
        lit(live, "R3"),
        rings.map(|r| (r.right, pick(per))),
    );

    painter.circle_stroke(pad.p(DPAD.0, DPAD.1), pad.s(92.0), pad.thin());
    for (button, r) in dpad_arms() {
        if lit(live, button) {
            painter.rect_filled(pad.rect(r.0, r.1, r.2, r.3), pad.s(4.0), ACCENT);
        }
    }
    let (a, l) = DPAD_ARM;
    let cross = [
        (-a, -l),
        (a, -l),
        (a, -a),
        (l, -a),
        (l, a),
        (a, a),
        (a, l),
        (-a, l),
        (-a, a),
        (-l, a),
        (-l, -a),
        (-a, -a),
    ];
    let pts: Vec<Pos2> = cross
        .iter()
        .map(|&(x, y)| pad.p(DPAD.0 + x, DPAD.1 + y))
        .collect();
    painter.add(Shape::closed_line(pts, pad.line()));
    painter.circle_stroke(pad.p(DPAD.0, DPAD.1), pad.s(17.0), pad.thin());
    for (button, ox, oy, rot) in [
        ("Up", 0.0, -58.0, 0.0),
        ("Down", 0.0, 58.0, PI),
        ("Left", -58.0, 0.0, -PI / 2.0),
        ("Right", 58.0, 0.0, PI / 2.0),
    ] {
        let c = pad.p(DPAD.0 + ox, DPAD.1 + oy);
        let (s, co) = f32::sin_cos(rot);
        let tri: Vec<Pos2> = [(0.0f32, -9.0f32), (8.0, 6.0), (-8.0, 6.0)]
            .iter()
            .map(|&(x, y)| c + vec2(x * co - y * s, x * s + y * co) * pad.k)
            .collect();
        painter.add(Shape::convex_polygon(
            tri,
            if lit(live, button) { BG } else { FAINT },
            Stroke::NONE,
        ));
    }

    for (label, x, y) in FACE {
        let c = pad.p(x, y);
        let on = lit(live, label);
        if on {
            painter.circle_filled(c, pad.s(FACE_R), ACCENT);
        }
        painter.circle_stroke(
            c,
            pad.s(FACE_R),
            if on {
                Stroke::new(pad.line().width, ACCENT)
            } else {
                pad.line()
            },
        );
        painter.text(
            c,
            Align2::CENTER_CENTER,
            label,
            pad.font(30.0, 9.0),
            if on { BG } else { INK },
        );
    }

    for (button, x, y, r) in SMALL {
        let c = pad.p(x, y);
        let on = lit(live, button);
        if on {
            painter.circle_filled(c, pad.s(r), ACCENT);
        }
        painter.circle_stroke(
            c,
            pad.s(r),
            if on {
                Stroke::new(pad.line().width, ACCENT)
            } else {
                pad.line()
            },
        );
        let ink = if on { BG } else { FAINT };
        let glyph = Stroke::new(pad.s(3.0).max(1.0), ink);
        match button {
            "Select" => {
                painter.line_segment([pad.p(x - 9.0, y), pad.p(x + 9.0, y)], glyph);
            }
            "Start" => {
                painter.line_segment([pad.p(x - 9.0, y), pad.p(x + 9.0, y)], glyph);
                painter.line_segment([pad.p(x, y - 9.0), pad.p(x, y + 9.0)], glyph);
            }
            "Home" => {
                painter.circle_stroke(c, pad.s(14.0), glyph);
            }
            _ => {
                painter.text(c, Align2::CENTER_CENTER, "☆", pad.font(26.0, 8.0), ink);
            }
        }
    }
    let shot = pad.p(416.0, 212.0);
    painter.circle_stroke(shot, pad.s(23.0), pad.line());
    painter.rect_stroke(
        Rect::from_center_size(shot, Vec2::splat(pad.s(16.0))),
        pad.s(3.0),
        Stroke::new(pad.s(2.5).max(1.0), FAINT),
        StrokeKind::Middle,
    );
    painter.circle_filled(pad.p(481.0, 213.0), pad.s(4.0).max(1.0), FAINT);
    painter.rect_stroke(
        Rect::from_center_size(pad.p(480.0, 295.0), vec2(pad.s(46.0), pad.s(26.0))),
        pad.s(13.0),
        pad.line(),
        StrokeKind::Middle,
    );
    for y in [357.0, 377.0, 396.0] {
        painter.circle_filled(pad.p(481.0, y), pad.s(4.0).max(1.0), FAINT);
    }
}

pub fn back(painter: &Painter, pad: &Pad, live: Option<&State>) {
    outline(painter, pad, &shapes::BACK);
    curve(
        painter,
        pad,
        &[(100.0, 104.0), (140.0, 70.0), (210.0, 52.0), (300.0, 46.0)],
        pad.thin(),
    );
    curve(
        painter,
        pad,
        &[(860.0, 104.0), (820.0, 70.0), (750.0, 52.0), (660.0, 46.0)],
        pad.thin(),
    );
    for (button, r) in BACK_PARTS {
        let on = lit(live, button);
        let stroke = if on {
            Stroke::new(pad.line().width, ACCENT)
        } else {
            pad.line()
        };
        part(
            painter,
            pad,
            r,
            stroke,
            on.then_some(ACCENT.gamma_multiply(0.5)),
        );
        let label = crate::widgets::physical(button);
        painter.text(
            pad.p((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0),
            Align2::CENTER_CENTER,
            label,
            pad.font(22.0, 8.0),
            FAINT,
        );
    }
    for (x0, x1, knob) in [(304.0, 366.0, 318.0), (594.0, 656.0, 642.0)] {
        part(painter, pad, (x0, 148.0, x1, 173.0, 12.5), pad.thin(), None);
        painter.circle_stroke(pad.p(knob, 160.5), pad.s(11.0), pad.thin());
    }
    part(
        painter,
        pad,
        (362.0, 210.0, 598.0, 306.0, 4.0),
        pad.thin(),
        None,
    );
    part(
        painter,
        pad,
        (455.0, 357.0, 505.0, 378.0, 10.0),
        pad.thin(),
        None,
    );
    painter.circle_stroke(pad.p(470.0, 367.5), pad.s(8.0), pad.thin());
    painter.text(
        pad.p(436.0, 367.0),
        Align2::CENTER_CENTER,
        "BT",
        pad.font(14.0, 7.0),
        FAINT,
    );
    painter.text(
        pad.p(526.0, 367.0),
        Align2::CENTER_CENTER,
        "2.4G",
        pad.font(14.0, 7.0),
        FAINT,
    );
    for x in [442.0, 480.0, 517.0] {
        painter.circle_stroke(pad.p(x, 408.0), pad.s(7.0), pad.thin());
    }
}

pub fn top(painter: &Painter, pad: &Pad, live: Option<&State>) {
    outline(painter, pad, &shapes::TOP);
    let triggers = live.map_or([0.0; 2], |s| s.triggers);
    for (button, label, r) in TOP_PARTS {
        let fill = match button {
            "LT" | "RT" => {
                let t = triggers[usize::from(button == "RT")];
                (t > 0.01).then_some(ACCENT.gamma_multiply(0.15 + 0.6 * t))
            }
            _ => lit(live, button).then_some(ACCENT.gamma_multiply(0.7)),
        };
        let on = fill.is_some();
        part(
            painter,
            pad,
            r,
            if on {
                Stroke::new(pad.line().width, ACCENT)
            } else {
                pad.line()
            },
            fill,
        );
        let size = if label.ends_with('4') { 18.0 } else { 30.0 };
        painter.text(
            pad.p((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0),
            Align2::CENTER_CENTER,
            label,
            pad.font(size, 8.0),
            if on { INK } else { FAINT },
        );
    }
    part(
        painter,
        pad,
        (297.0, 152.0, 663.0, 300.0, 4.0),
        pad.thin(),
        None,
    );
    part(
        painter,
        pad,
        (450.0, 255.0, 514.0, 277.0, 11.0),
        pad.line(),
        None,
    );
    painter.circle_stroke(pad.p(412.0, 265.0), pad.s(12.0), pad.thin());
    painter.circle_filled(pad.p(549.0, 266.0), pad.s(5.0).max(1.0), FAINT);
    for x in [375.0, 593.0] {
        part(
            painter,
            pad,
            (x - 10.0, 262.0, x + 10.0, 270.0, 4.0),
            pad.thin(),
            None,
        );
    }
    for x in [196.0, 610.0] {
        part(
            painter,
            pad,
            (x - 26.0, 385.0, x + 26.0, 420.0, 4.0),
            pad.thin(),
            None,
        );
        part(
            painter,
            pad,
            (x - 56.0, 418.0, x + 56.0, 442.0, 12.0),
            pad.line(),
            None,
        );
    }
}

pub fn highlight(painter: &Painter, spot: &Spot, color: Color32) {
    let r = spot.rect.expand(4.0);
    let radius = match spot.shape {
        Shape2::Round => r.height().min(r.width()) / 2.0,
        Shape2::Rect(radius) => radius + 4.0,
    };
    painter.rect_filled(r, radius, color.gamma_multiply(0.12));
    painter.rect_stroke(r, radius, Stroke::new(2.0, color), StrokeKind::Outside);
}

pub fn badge(painter: &Painter, spot: &Spot, text: &str) {
    let galley =
        painter.layout_no_wrap(text.to_string(), FontId::proportional(12.5), Color32::WHITE);
    let size = galley.size() + vec2(12.0, 6.0);
    let at = pos2(
        spot.rect.right() - size.x * 0.3,
        spot.rect.top() - size.y * 0.6,
    );
    let r = Rect::from_min_size(at, size);
    painter.rect_filled(r, size.y / 2.0, ACCENT_DARK);
    painter.rect_stroke(
        r,
        size.y / 2.0,
        Stroke::new(1.0, ACCENT),
        StrokeKind::Inside,
    );
    painter.galley(r.min + vec2(6.0, 3.0), galley, Color32::WHITE);
}

pub fn rumble(painter: &Painter, pad: &Pad, levels: [f32; 2]) {
    for ((x, y), level) in GRIPS.into_iter().zip(levels) {
        let level = level.clamp(0.0, 1.0);
        let c = pad.p(x, y);
        painter.circle_filled(c, pad.s(24.0), ACCENT.gamma_multiply(0.15 + 0.5 * level));
        painter.circle_stroke(c, pad.s(24.0), Stroke::new(pad.s(4.0), ACCENT));
        for i in 0..(level * 5.0).ceil() as usize {
            painter.circle_stroke(
                c,
                pad.s(40.0 + 16.0 * i as f32),
                Stroke::new(pad.s(2.5), ACCENT.gamma_multiply(0.8 - i as f32 * 0.14)),
            );
        }
    }
}
