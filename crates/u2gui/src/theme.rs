use eframe::egui::{self, Color32, Context, CornerRadius, FontId, Stroke, TextStyle, vec2};

pub const BG: Color32 = Color32::from_rgb(0x17, 0x17, 0x17);
pub const FOOT: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
pub const CARD: Color32 = Color32::from_rgb(0x23, 0x23, 0x23);
pub const RAISED: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x2E);
pub const LINE: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
pub const TRACK: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x3A);
pub const TEXT: Color32 = Color32::from_rgb(0xBB, 0xBB, 0xBB);
pub const MUTED: Color32 = Color32::from_rgb(0x9A, 0x9A, 0x9A);
pub const DIM: Color32 = Color32::from_rgb(0x93, 0x93, 0x93);
pub const WHITE: Color32 = Color32::WHITE;
pub const ACCENT: Color32 = Color32::from_rgb(0x80, 0xD5, 0xFF);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0x29, 0x67, 0x85);
pub const WARN: Color32 = Color32::from_rgb(0xDB, 0x9B, 0x34);
pub const GOOD: Color32 = Color32::from_rgb(0x5A, 0xC8, 0x78);
pub const BAD: Color32 = Color32::from_rgb(0xEB, 0x5A, 0x50);

pub fn apply(ctx: &Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.extreme_bg_color = Color32::from_rgb(0x10, 0x10, 0x10);
        v.faint_bg_color = RAISED;
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT_DARK;
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);

        let w = &mut v.widgets;
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        w.noninteractive.bg_fill = CARD;
        for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            state.corner_radius = CornerRadius::same(6);
        }
        w.inactive.bg_fill = RAISED;
        w.inactive.weak_bg_fill = RAISED;
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.bg_stroke = Stroke::NONE;
        w.hovered.bg_fill = Color32::from_rgb(0x38, 0x38, 0x38);
        w.hovered.weak_bg_fill = Color32::from_rgb(0x38, 0x38, 0x38);
        w.hovered.fg_stroke = Stroke::new(1.0, WHITE);
        w.hovered.bg_stroke = Stroke::new(1.0, ACCENT_DARK);
        w.active.bg_fill = ACCENT_DARK;
        w.active.weak_bg_fill = ACCENT_DARK;
        w.active.fg_stroke = Stroke::new(1.0, WHITE);
        w.active.bg_stroke = Stroke::new(1.0, ACCENT);
        w.open.bg_fill = RAISED;
        w.open.weak_bg_fill = RAISED;
        w.open.fg_stroke = Stroke::new(1.0, WHITE);

        style.spacing.item_spacing = vec2(10.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(22.0));
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(15.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(12.5));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(14.0));
    });
}
