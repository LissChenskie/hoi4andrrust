//! Open-source `egui` overview minimap with camera jump on click or drag.

use crate::egui_common::show_area;
use crate::egui_theme;
use crate::hoi_ui;
use crate::ui_layout::Layout;
use crate::ProvinceMap;
use vulkan::egui as egui;
use vulkan::prelude::*;

fn minimap_texture(ctx: &egui::Context, m: &ProvinceMap) -> egui::TextureId {
    use std::cell::RefCell;
    thread_local! {
        static CACHE: RefCell<(u64, Option<egui::TextureId>)> = const { RefCell::new((u64::MAX, None)) };
    }
    CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.0 == m.control_revision {
            if let Some(id) = cache.1 {
                return id;
            }
        }
        let step = (m.width / 640).max(1);
        let w = (m.width / step).max(1);
        let h = (m.height / step).max(1);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let px = (x * step).min(m.width - 1);
                let py = (y * step).min(m.height - 1);
                let i = ((py * m.width + px) * 3) as usize;
                let rgb = [m.rgb_pixels[i], m.rgb_pixels[i + 1], m.rgb_pixels[i + 2]];
                let color = m
                    .color_palette
                    .colors_by_rgb
                    .get(&rgb)
                    .map(|c| c.political)
                    .unwrap_or([92, 96, 101]);
                rgba.extend_from_slice(&[color[0], color[1], color[2], 255]);
            }
        }
        let id = vulkan::ui::load_rgba(
            ctx,
            &format!("map:minimap:{}", m.control_revision),
            w,
            h,
            &rgba,
        );
        *cache = (m.control_revision, Some(id));
        id
    })
}

pub fn draw(ctx: &egui::Context, m: &mut ProvinceMap, r: Rect, view_rect: Rect) {
    egui_theme::style(ctx, Layout::current().compact);
    show_area(ctx, "egui:minimap", r, |ui| {
        let o = ui.cursor().min;
        let full = egui::Rect::from_min_size(o, egui::vec2(r.w, r.h));
        ui.painter().rect_filled(full, 3.0, egui_theme::PANEL);
        ui.painter()
            .rect_stroke(full, 3.0, egui::Stroke::new(1.0_f32, crate::egui_common::gold()));
        let inner = egui::Rect::from_min_size(
            o + egui::vec2(4.0, 4.0),
            egui::vec2((r.w - 8.0).max(1.0), (r.h - 8.0).max(1.0)),
        );
        let tex = minimap_texture(ctx, m);
        ui.painter().image(
            tex,
            inner,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        let source = m.source_rect();
        let view = egui::Rect::from_min_size(
            inner.min + egui::vec2(
                source.x / m.width as f32 * inner.width(),
                source.y / m.height as f32 * inner.height(),
            ),
            egui::vec2(
                source.w / m.width as f32 * inner.width(),
                source.h / m.height as f32 * inner.height(),
            ),
        );
        ui.painter().rect_stroke(
            view,
            0.0,
            egui::Stroke::new(1.0_f32, crate::egui_common::color(hoi_ui::TEXT)),
        );
        let resp = ui.allocate_rect(inner, egui::Sense::click_and_drag());
        let pointer = resp.interact_pointer_pos();
        let active = (resp.clicked() || resp.dragged()) && pointer.is_some();
        let _ = resp.clone().on_hover_text("Обзорная карта\nНажмите, чтобы переместить камеру.");
        if active {
            if let Some(p) = pointer {
                let point = vec2(
                    (p.x - inner.min.x) / inner.width() * m.width as f32,
                    (p.y - inner.min.y) / inner.height() * m.height as f32,
                );
                m.pan = crate::map_camera::anchor_for_view(
                    m.width as f32,
                    m.height as f32,
                    m.zoom,
                    point,
                    view_rect.center(),
                    view_rect,
                );
                m.zoom_anchor = None;
            }
        }
    });
}
