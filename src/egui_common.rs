//! Shared `egui` drawing helpers for campaign windows.

pub(crate) use crate::egui_panel::{
    color, gold, green, muted, section, show_area, text_color,
};

use crate::egui_theme;
use crate::hoi_assets;
use vulkan::egui as egui;
use vulkan::prelude::*;

pub(crate) fn window_frame(ui: &mut egui::Ui, r: Rect, title: &str, close: &mut bool) {
    let o = ui.cursor().min;
    let full = egui::Rect::from_min_size(o, egui::vec2(r.w, r.h));
    ui.painter().rect_filled(full, 4.0, egui_theme::PANEL);
    ui.painter()
        .rect_stroke(full, 4.0, egui::Stroke::new(1.0_f32, egui_theme::ROW));
    let header = egui::Rect::from_min_size(o, egui::vec2(r.w, 36.0));
    ui.painter()
        .rect_filled(header, 4.0, egui::Color32::from_rgb(30, 36, 38));
    ui.painter().line_segment(
        [egui::pos2(o.x, o.y + 36.0), egui::pos2(o.x + r.w, o.y + 36.0)],
        egui::Stroke::new(1.0_f32, gold()),
    );
    ui.painter().text(
        egui::pos2(o.x + 10.0, o.y + 6.0),
        egui::Align2::LEFT_TOP,
        title,
        egui::FontId::proportional(17.0),
        text_color(),
    );
    let x = ui.allocate_rect(
        egui::Rect::from_min_size(
            o + egui::vec2(r.w - 35.0, 6.0),
            egui::vec2(27.0, 25.0),
        ),
        egui::Sense::click(),
    );
    if x.clicked() {
        *close = true;
    }
}

/// Full-screen translucent scrim that also swallows pointer input beneath it.
pub(crate) fn backdrop(ctx: &egui::Context, id: &'static str, alpha: u8) {
    let full = Rect::new(0.0, 0.0, screen_width(), screen_height());
    show_area(ctx, id, full, |ui| {
        let o = ui.cursor().min;
        let r = egui::Rect::from_min_size(o, egui::vec2(full.w, full.h));
        ui.allocate_rect(r, egui::Sense::click());
        ui.painter().rect_filled(
            r,
            0.0,
            egui::Color32::from_rgba_premultiplied(0, 4, 7, alpha),
        );
    });
}

pub(crate) fn progress(ui: &mut egui::Ui, rect: egui::Rect, fraction: f32, fill: egui::Color32) {
    ui.painter()
        .rect_filled(rect, 1.0, egui::Color32::from_rgb(22, 26, 27));
    let width = rect.width() * fraction.clamp(0.0, 1.0);
    if width > 0.0 {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, egui::vec2(width, rect.height())),
            1.0,
            fill,
        );
    }
}

pub(crate) fn truncate(s: &str, width: f32, size: f32) -> String {
    let approx = (width / (size * 0.56).max(1.0)).floor().max(2.0) as usize;
    let mut out = s.chars().take(approx).collect::<String>();
    if s.chars().count() > approx && approx > 1 {
        out.pop();
        out.push('…');
    }
    out
}

/// Paint an imported HOI4 icon if available; otherwise return false.
pub(crate) fn icon(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    kind: &str,
    key: &str,
    rect: egui::Rect,
) -> bool {
    let Some(tex) = hoi_assets::egui_texture(ctx, kind, key) else {
        return false;
    };
    ui.painter().image(
        tex,
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
    true
}
