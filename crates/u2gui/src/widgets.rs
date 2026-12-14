use eframe::egui::{
    self, Align, Button, Color32, DragValue, Frame, Layout, Margin, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};
use serde_json::Value;

use crate::theme::{ACCENT, ACCENT_DARK, CARD, DIM, LINE, MUTED, RAISED, TEXT, TRACK, WHITE};

static NULL: Value = Value::Null;

pub fn get<'a>(doc: &'a Value, p: &str) -> &'a Value {
    doc.pointer(p).unwrap_or(&NULL)
}

pub fn set(doc: &mut Value, p: &str, v: Value) {
    if let Some(slot) = doc.pointer_mut(p) {
        *slot = v;
    }
}

pub fn text(doc: &Value, p: &str) -> String {
    get(doc, p).as_str().unwrap_or_default().to_string()
}

pub fn physical(button: &str) -> &str {
    match button {
        "P1" => "PR",
        "P2" => "PL",
        "P3" => "L4",
        "P4" => "R4",
        other => other,
    }
}

pub fn key_label(name: &str) -> String {
    if let Some((stick, dir)) = name.split_once('_') {
        let stick = match stick {
            "LS" => "L stick",
            "RS" => "R stick",
            _ => return name.to_string(),
        };
        return format!("{stick} {}", dir.to_lowercase());
    }
    match name {
        "None" => "Disabled".into(),
        "Up" => "D-pad up".into(),
        "Down" => "D-pad down".into(),
        "Left" => "D-pad left".into(),
        "Right" => "D-pad right".into(),
        "TurboSingle" => "Turbo".into(),
        "TurboAuto" => "Auto turbo".into(),
        "P1" | "P2" | "P3" | "P4" => physical(name).into(),
        other => other.into(),
    }
}

pub fn button_label(name: &str) -> String {
    match name {
        "Up" | "Down" | "Left" | "Right" => key_label(name),
        "L3" => "L3 (left stick press)".into(),
        "R3" => "R3 (right stick press)".into(),
        "Star" => "Star".into(),
        "P1" => "PR (back paddle)".into(),
        "P2" => "PL (back paddle)".into(),
        "P3" => "L4".into(),
        "P4" => "R4".into(),
        other => other.into(),
    }
}

pub fn short_key(name: &str) -> String {
    if let Some((stick, dir)) = name.split_once('_') {
        return format!("{stick} {}", dir.to_lowercase());
    }
    match name {
        "None" => "Off".into(),
        "TurboSingle" => "Turbo".into(),
        "TurboAuto" => "Auto".into(),
        "Screenshot" => "Shot".into(),
        other => physical(other).into(),
    }
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(CARD)
        .corner_radius(8)
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(18.0).color(WHITE));
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(13.0).color(MUTED));
}

pub fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        ui.label(RichText::new(label).size(15.0).color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
}

pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(54.0, 28.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let p = ui.painter();
    let radius = rect.height() / 2.0;
    p.rect_filled(rect, radius, if *on { ACCENT_DARK } else { RAISED });
    let edge = if resp.hovered() || *on { ACCENT } else { LINE };
    p.rect_stroke(rect, radius, Stroke::new(1.5, edge), StrokeKind::Inside);
    let x = egui::lerp(rect.left() + radius..=rect.right() - radius, t);
    p.circle_filled(
        pos2(x, rect.center().y),
        radius - 5.0,
        if *on { WHITE } else { DIM },
    );
    resp
}

pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) {
    Frame::new()
        .fill(RAISED)
        .corner_radius(18)
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (v, label) in options {
                    let sel = *value == *v;
                    let text =
                        RichText::new(*label)
                            .size(15.0)
                            .color(if sel { WHITE } else { DIM });
                    let fill = if sel {
                        ACCENT_DARK
                    } else {
                        Color32::TRANSPARENT
                    };
                    if ui
                        .add(
                            Button::new(text)
                                .fill(fill)
                                .corner_radius(15)
                                .min_size(vec2(96.0, 30.0)),
                        )
                        .clicked()
                    {
                        *value = *v;
                    }
                }
            });
        });
}

fn track(ui: &mut Ui) -> (Rect, Rect) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 50.0), Sense::hover());
    let bar = Rect::from_min_max(
        pos2(rect.left() + 12.0, rect.bottom() - 18.0),
        pos2(rect.right() - 12.0, rect.bottom() - 10.0),
    );
    (rect, bar)
}

fn handle(ui: &mut Ui, id: egui::Id, at: egui::Pos2, bar: Rect, max: f32) -> Option<f32> {
    let resp = ui.interact(
        Rect::from_center_size(at, vec2(24.0, 28.0)),
        id,
        Sense::drag(),
    );
    let hot = resp.hovered() || resp.dragged();
    ui.painter()
        .circle_filled(at, if hot { 10.0 } else { 9.0 }, WHITE);
    ui.painter()
        .circle_stroke(at, if hot { 10.0 } else { 9.0 }, Stroke::new(2.0, ACCENT));
    if resp.dragged() {
        resp.interact_pointer_pos()
            .map(|p| ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0) * max)
    } else {
        None
    }
}

pub fn range_bar(ui: &mut Ui, id: &str, lo: &mut u8, hi: &mut u8, max: u8) -> bool {
    let (rect, bar) = track(ui);
    let x_of = |v: u8| egui::lerp(bar.left()..=bar.right(), f32::from(v) / f32::from(max));
    let p = ui.painter().clone();
    p.rect_filled(bar, 4.0, TRACK);
    p.rect_filled(
        Rect::from_min_max(pos2(x_of(*lo), bar.top()), pos2(x_of(*hi), bar.bottom())),
        4.0,
        ACCENT,
    );
    let base = ui.scope_id().with(id);
    let mut changed = false;
    let cy = bar.center().y;
    if let Some(v) = handle(ui, base.with(0), pos2(x_of(*lo), cy), bar, f32::from(max)) {
        let v = (v.round() as u8).min(*hi);
        changed |= v != *lo;
        *lo = v;
    }
    if let Some(v) = handle(ui, base.with(1), pos2(x_of(*hi), cy), bar, f32::from(max)) {
        let v = (v.round() as u8).max(*lo);
        changed |= v != *hi;
        *hi = v;
    }
    for (v, align) in [
        (*lo, egui::Align2::CENTER_BOTTOM),
        (*hi, egui::Align2::CENTER_BOTTOM),
    ] {
        p.text(
            pos2(x_of(v), rect.top() + 18.0),
            align,
            v.to_string(),
            egui::FontId::proportional(13.0),
            TEXT,
        );
    }
    changed
}

pub fn level_bar(ui: &mut Ui, id: &str, value: &mut f32) -> bool {
    let (rect, bar) = track(ui);
    let x = egui::lerp(bar.left()..=bar.right(), value.clamp(0.0, 1.0));
    let p = ui.painter().clone();
    p.rect_filled(bar, 4.0, TRACK);
    p.rect_filled(
        Rect::from_min_max(bar.left_top(), pos2(x, bar.bottom())),
        4.0,
        ACCENT,
    );
    let mut changed = false;
    if let Some(v) = handle(
        ui,
        ui.scope_id().with(id),
        pos2(x, bar.center().y),
        bar,
        100.0,
    ) {
        let v = v.round() / 100.0;
        changed = (v - *value).abs() > f32::EPSILON;
        *value = v;
    }
    p.text(
        pos2(x, rect.top() + 18.0),
        egui::Align2::CENTER_BOTTOM,
        format!("{:.0}%", *value * 100.0),
        egui::FontId::proportional(13.0),
        TEXT,
    );
    changed
}

pub fn doc_range(ui: &mut Ui, doc: &mut Value, base: &str, side: &str, max: u8) {
    let (lp, hp) = (format!("{base}/{side}_start"), format!("{base}/{side}_end"));
    let (Some(lo), Some(hi)) = (get(doc, &lp).as_u64(), get(doc, &hp).as_u64()) else {
        hint(ui, "Not set");
        return;
    };
    let (mut lo, mut hi) = (lo.min(u64::from(max)) as u8, hi.min(u64::from(max)) as u8);
    if lo > hi {
        std::mem::swap(&mut lo, &mut hi);
    }
    if range_bar(ui, &lp, &mut lo, &mut hi, max) {
        set(doc, &lp, Value::from(lo));
        set(doc, &hp, Value::from(hi));
    }
}

pub fn doc_level(ui: &mut Ui, doc: &mut Value, p: &str) {
    match get(doc, p).as_f64() {
        Some(v) => {
            let mut x = v as f32;
            if level_bar(ui, p, &mut x) {
                set(doc, p, Value::from((f64::from(x) * 100.0).round() / 100.0));
            }
        }
        None => {
            if ui.button("Not set: use 100%").clicked() {
                set(doc, p, Value::from(1.0));
            }
        }
    }
}

pub fn feature_toggle(ui: &mut Ui, doc: &mut Value, p: &str, name: &str) {
    let cur = get(doc, p).clone();
    let items = cur.as_array().cloned().unwrap_or_default();
    let mut on = items.iter().any(|x| x == name);
    if toggle(ui, &mut on).changed() {
        let mut next: Vec<Value> = items.into_iter().filter(|x| x != name).collect();
        if on {
            next.push(Value::from(name));
        }
        set(doc, p, Value::Array(next));
    }
}

pub fn rgb(doc: &Value, p: &str) -> Color32 {
    let v = u32::from_str_radix(text(doc, p).trim_start_matches('#'), 16).unwrap_or(0);
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn set_rgb(doc: &mut Value, p: &str, c: Color32) {
    let old = u32::from_str_radix(text(doc, p).trim_start_matches('#'), 16).unwrap_or(0);
    let n = (old & 0xFF00_0000) | u32::from(c.r()) << 16 | u32::from(c.g()) << 8 | u32::from(c.b());
    set(doc, p, Value::from(format!("#{n:06x}")));
}

pub fn color(ui: &mut Ui, doc: &mut Value, p: &str) {
    let c = rgb(doc, p);
    let mut srgb = [c.r(), c.g(), c.b()];
    if ui.color_edit_button_srgb(&mut srgb).changed() {
        set_rgb(doc, p, Color32::from_rgb(srgb[0], srgb[1], srgb[2]));
    }
}

pub fn swatch(ui: &mut Ui, c: Color32, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    ui.painter().circle_filled(rect.center(), 12.0, c);
    if selected || resp.hovered() {
        ui.painter()
            .circle_stroke(rect.center(), 13.5, Stroke::new(2.0, WHITE));
    }
    resp
}

pub fn byte_drag(ui: &mut Ui, doc: &mut Value, p: &str) {
    match get(doc, p).as_u64() {
        Some(v) => {
            let mut x = v.min(255) as u8;
            if ui.add(DragValue::new(&mut x).range(0..=255)).changed() {
                set(doc, p, Value::from(x));
            }
        }
        None => {
            ui.label("not set");
        }
    }
}

pub fn name_edit(ui: &mut Ui, doc: &mut Value, p: &str) {
    let mut name = text(doc, p);
    if ui
        .add(
            TextEdit::singleline(&mut name)
                .char_limit(16)
                .desired_width(220.0),
        )
        .changed()
    {
        set(doc, p, Value::from(name));
    }
}
