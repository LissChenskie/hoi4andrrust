//! Open-source `egui` visual language for the campaign HUD.
//! Palette and spacing echo grand-strategy layouts without copying HOI4 art:
//! flat slate panels, brass highlights, generous touch-friendly spacing.

use vulkan::egui as egui;

pub const BASE: egui::Color32 = egui::Color32::from_rgb(28, 34, 37);
pub const PANEL: egui::Color32 = egui::Color32::from_rgb(38, 45, 48);
pub const ROW: egui::Color32 = egui::Color32::from_rgb(51, 59, 62);
pub const TEXT: egui::Color32 = egui::Color32::from_rgb(232, 235, 229);

pub fn style(ctx: &egui::Context, compact: bool) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.faint_bg_color = ROW;
    visuals.extreme_bg_color = BASE;
    visuals.window_fill = PANEL;
    visuals.window_rounding = egui::Rounding::same(4.0);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(6.0, if compact { 6.0 } else { 4.0 });
    style.spacing.button_padding = egui::vec2(8.0, 6.0);
    ctx.set_style(style);
}
