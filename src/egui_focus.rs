//! Open-source `egui` national focus tree. Uses the cached imported graph from
//! `focus_ui::prepare` and the player's locally imported HOI4 focus icons.

use crate::campaign_ui::{Hud, Panel};
use crate::egui_theme;
use crate::focus_ui::{self, zoom_at, Node, Request, View};
use crate::hoi_assets;
use crate::hoi_ui;
use crate::ui_layout::Layout;
use vulkan::egui as egui;
use vulkan::prelude::*;

fn color(c: Color) -> egui::Color32 {
    egui::Color32::from_rgb(
        (c.r.clamp(0.0, 1.0) * 255.0) as u8,
        (c.g.clamp(0.0, 1.0) * 255.0) as u8,
        (c.b.clamp(0.0, 1.0) * 255.0) as u8,
    )
}
fn r2e(r: Rect) -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(r.x, r.y), egui::vec2(r.w, r.h))
}
fn e2v(v: egui::Vec2) -> Vec2 {
    vec2(v.x, v.y)
}
fn show_area(ctx: &egui::Context, id: &'static str, r: Rect, f: impl FnOnce(&mut egui::Ui)) {
    egui::Area::new(id.into())
        .fixed_pos(egui::pos2(r.x, r.y))
        .constrain_to(r2e(r))
        .show(ctx, f);
}

fn gold() -> egui::Color32 {
    color(hoi_ui::GOLD)
}
fn muted() -> egui::Color32 {
    color(hoi_ui::MUTED)
}
fn text() -> egui::Color32 {
    color(hoi_ui::TEXT)
}
fn green() -> egui::Color32 {
    color(hoi_ui::GREEN)
}

fn node_color(n: &Node) -> egui::Color32 {
    if n.done {
        green()
    } else if n.active || n.reason.is_none() {
        gold()
    } else {
        muted()
    }
}

/// Draw the graph portion (links + nodes) in screen coordinates, offset into
/// this egui Area's local space. Returns the click selection, if any.
fn draw_graph(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    view: &mut View,
    screen: Rect,
    origin_offset: egui::Vec2,
) -> Option<String> {
    let local = egui::Rect::from_min_size(
        egui::pos2(origin_offset.x, origin_offset.y),
        egui::vec2(screen.w, screen.h),
    );
    let graph_bg = ui.allocate_rect(local, egui::Sense::click_and_drag());
    ui.painter().rect_filled(local, 0.0, egui::Color32::from_rgb(19, 23, 24));
    if graph_bg.drag_delta() != egui::Vec2::ZERO {
        view.pan += e2v(graph_bg.drag_delta());
    }
    thread_local! {
        static PINCH: std::cell::RefCell<Option<(egui::Pos2, f32)>> =
            const { std::cell::RefCell::new(None) };
    }
    let touches = vulkan::ui::touch_points();
    if touches.len() >= 2 {
        let (a, b) = (touches[0].1, touches[1].1);
        let center = egui::pos2((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
        let dist = (a - b).length().max(1.0);
        if r2e(screen).contains(center) {
            PINCH.with(|cell| {
                let mut last = cell.borrow_mut();
                if let Some((prev_center, prev_dist)) = *last {
                    view.pan += e2v(center - prev_center);
                    zoom_at(view, screen, vec2(center.x, center.y), dist / prev_dist);
                }
                *last = Some((center, dist));
            });
        }
    } else {
        PINCH.with(|cell| *cell.borrow_mut() = None);
        let wheel = ctx.input(|i| i.raw_scroll_delta.y);
        if wheel != 0.0 && graph_bg.hovered() {
            if let Some(ptr) = ctx.input(|i| i.pointer.interact_pos()) {
                zoom_at(view, screen, vec2(ptr.x, ptr.y), (wheel * 0.0025).exp());
            }
        }
    }
    let saved_clip = ui.clip_rect();
    ui.set_clip_rect(local);
    let mut selected = None;
    for link in &view.links {
        let from = focus_ui::node_rect(&view.nodes[link.from], screen, view);
        let to = focus_ui::node_rect(&view.nodes[link.to], screen, view);
        let line_color = if link.exclusive {
            egui::Color32::from_rgb(184, 74, 64)
        } else if view.nodes[link.from].done {
            green()
        } else {
            muted()
        };
        let stroke = egui::Stroke::new(1.5 * view.zoom.max(0.4), line_color);
        let a = egui::pos2(
            from.x + from.w * 0.5 - origin_offset.x,
            from.bottom() - origin_offset.y,
        );
        let b = egui::pos2(to.x + to.w * 0.5 - origin_offset.x, to.y - origin_offset.y);
        let shift = |p: egui::Pos2, dx: f32, dy: f32| egui::pos2(p.x + dx, p.y + dy);
        if link.exclusive {
            ui.painter().line_segment(
                [
                    shift(a, 0.0, -45.0 * view.zoom),
                    shift(b, 0.0, 30.0 * view.zoom),
                ],
                stroke,
            );
        } else {
            let mid = (a.y + b.y) * 0.5;
            ui.painter()
                .line_segment([a, egui::pos2(a.x, mid)], stroke);
            ui.painter()
                .line_segment([egui::pos2(a.x, mid), egui::pos2(b.x, mid)], stroke);
            ui.painter()
                .line_segment([egui::pos2(b.x, mid), b], stroke);
            if link.alternative {
                ui.painter().text(
                    egui::pos2(b.x, mid - 8.0 * view.zoom),
                    egui::Align2::CENTER_CENTER,
                    "ИЛИ",
                    egui::FontId::proportional((9.0 * view.zoom).max(7.0)),
                    gold(),
                );
            }
        }
    }
    for n in &view.nodes {
        let r = focus_ui::node_rect(n, screen, view);
        if !r.overlaps(&screen) {
            continue;
        }
        let accent = node_color(n);
        let icon_size = 54.0 * view.zoom;
        let mut ir = Rect::new(r.x + r.w * 0.5 - icon_size * 0.5, r.y, icon_size, icon_size);
        ir.x -= origin_offset.x;
        ir.y -= origin_offset.y;
        let frame = r2e(Rect::new(ir.x - 3.0, ir.y - 3.0, ir.w + 6.0, ir.h + 6.0));
        let is_selected = view.selected.as_deref() == Some(&n.id);
        ui.painter().rect_filled(frame, 2.0, egui::Color32::from_rgb(41, 46, 46));
        ui.painter().rect_stroke(
            frame,
            2.0,
            egui::Stroke::new(if is_selected { 3.0_f32 } else { 1.0_f32 }, accent),
        );
        let key = n.icon.strip_prefix("GFX_").unwrap_or(&n.icon);
        if let Some(id) = hoi_assets::egui_texture(ctx, "focus", key) {
            ui.painter().image(
                id,
                r2e(ir),
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            ui.painter()
                .rect_filled(r2e(ir), 2.0, egui::Color32::from_rgb(55, 60, 60));
            ui.painter().text(
                r2e(ir).center(),
                egui::Align2::CENTER_CENTER,
                "✦",
                egui::FontId::proportional((24.0 * view.zoom).max(10.0)),
                accent,
            );
        }
        let name_r = Rect::new(r.x - origin_offset.x, ir.bottom() + 5.0, r.w, 33.0 * view.zoom);
        ui.painter().text(
            egui::pos2(name_r.x, name_r.y),
            egui::Align2::LEFT_TOP,
            &n.name,
            egui::FontId::proportional((11.0 * view.zoom).max(7.0)),
            accent,
        );
        let hit = r2e(Rect::new(r.x - origin_offset.x, r.y - origin_offset.y, r.w, r.h));
        if ui.allocate_rect(hit, egui::Sense::click()).clicked() {
            selected = Some(n.id.clone());
        }
        let tooltip = if n.description.is_empty() {
            n.name.clone()
        } else {
            format!("{}\n\n{}", n.name, n.description)
        };
        ui.allocate_rect(hit, egui::Sense::hover())
            .on_hover_text(tooltip);
    }
    ui.set_clip_rect(saved_clip);
    selected
}

fn detail(
    ui: &mut egui::Ui,
    view: &mut View,
    rect: Rect,
) -> Option<Request> {
    let id = view.selected.clone()?;
    let n = view.nodes.iter().find(|n| n.id == id)?;
    let local = egui::Rect::from_min_size(
        egui::pos2(rect.x, rect.y),
        egui::vec2(rect.w, rect.h),
    );
    ui.painter()
        .rect_filled(local, 3.0, egui::Color32::from_rgb(36, 41, 41));
    ui.painter()
        .rect_stroke(local, 3.0, egui::Stroke::new(1.0_f32, egui_theme::ROW));
    let mut request = None;
    let name = n.name.clone();
    let description = n.description.clone();
    let reward = n.reward.clone();
    let reason = n.reason.clone();
    let duration = n.duration.clone();
    let done = n.done;
    let active = n.active;
    let bypassed = n.bypassed;
    let status = if bypassed {
        "Обойдён".to_string()
    } else if done {
        "Завершён".to_string()
    } else if active {
        if reason.is_some() {
            "Приостановлен".to_string()
        } else {
            "Выполняется".to_string()
        }
    } else {
        duration
    };
    ui.vertical(|ui| {
        ui.set_width(rect.w - 16.0);
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&name).size(15.0).color(gold()));
            if ui.button("×").clicked() {
                view.selected = None;
            }
        });
        ui.label(egui::RichText::new(&status).size(12.0).color(text()));
        ui.horizontal(|ui| {
            let half = (rect.w - 22.0) * 0.5;
            if ui
                .add_sized(
                    [half, 24.0],
                    egui::Button::new("ОПИСАНИЕ").selected(!view.reward_tab),
                )
                .clicked()
            {
                view.reward_tab = false;
            }
            if ui
                .add_sized(
                    [half, 24.0],
                    egui::Button::new("РЕЗУЛЬТАТ").selected(view.reward_tab),
                )
                .clicked()
            {
                view.reward_tab = true;
            }
        });
        let body = if view.reward_tab {
            reward
        } else {
            match &reason {
                Some(r) if !done => format!(
                    "{}\n\n{}: {r}",
                    description,
                    if active { "Приостановлен" } else { "Недоступно" }
                ),
                _ => description,
            }
        };
        let body_h = (rect.h - 128.0).max(40.0);
        egui::ScrollArea::vertical()
            .max_height(body_h)
            .show(ui, |ui| {
                ui.set_width(rect.w - 22.0);
                ui.label(egui::RichText::new(body).size(12.0).color(text()));
            });
        if reason.is_none() && !active && !done {
            if ui
                .add_sized([rect.w - 16.0, 29.0], egui::Button::new("НАЧАТЬ ФОКУС"))
                .clicked()
            {
                request = Some(Request::Begin(id.clone()));
            }
        } else {
            let title = if done {
                "ЗАВЕРШЁН"
            } else if active {
                "ВЫПОЛНЯЕТСЯ"
            } else {
                "НЕДОСТУПНО"
            };
            ui.add_enabled(
                false,
                egui::Button::new(title).min_size(egui::vec2(rect.w - 16.0, 29.0)),
            )
            .on_hover_text(reason.as_deref().unwrap_or(&status));
        }
    });
    request
}

pub fn draw(ctx: &egui::Context, hud: &mut Hud) {
    if hud.active != Some(Panel::Focus) {
        return;
    }
    egui_theme::style(ctx, Layout::current().compact);
    let l = Layout::current().wide();
    let area = Rect::new(l.x + 12.0, l.y + 86.0, l.w - 24.0, (l.h - 100.0).max(1.0));
    let view = &mut hud.focus_view;
    if let Some(e) = &view.error {
        show_area(ctx, "egui:focus:error", area, |ui| {
            ui.label(egui::RichText::new(e).size(14.0).color(muted()));
        });
        return;
    }
    let offset = egui::vec2(area.x, area.y);
    let header = Rect::new(area.x, area.y - 32.0, area.w, 30.0);
    show_area(ctx, "egui:focus:header", header, |ui| {
        ui.label(egui::RichText::new(&view.active_label).size(13.0).color(gold()));
    });
    let mut request = None;
    show_area(
        ctx,
        "egui:focus:cancel",
        Rect::new(area.right() - 102.0, header.y, 98.0, 25.0),
        |ui| {
            if ui.add_sized([98.0, 25.0], egui::Button::new("ОТМЕНА")).clicked()
                && view.cancelable
            {
                request = Some(Request::Cancel);
            }
        },
    );
    show_area(
        ctx,
        "egui:focus:progress",
        Rect::new(area.x, area.y - 7.0, area.w, 4.0),
        |ui| {
            let r = ui.available_rect_before_wrap();
            ui.painter()
                .rect_filled(r, 0.0, egui::Color32::from_rgb(26, 31, 31));
            let fill = r.width() * view.progress.clamp(0.0, 1.0);
            if fill > 0.0 {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(r.min, egui::vec2(fill, r.height())),
                    0.0,
                    green(),
                );
            }
        },
    );
    let has_detail = view
        .selected
        .as_ref()
        .is_some_and(|id| view.nodes.iter().any(|n| &n.id == id));
    let side = has_detail && area.w > 760.0;
    let detail_h = if area.h < 400.0 { area.h * 0.48 } else { 210.0 };
    let graph = if side {
        Rect::new(area.x, area.y, area.w - 290.0, area.h)
    } else if has_detail {
        Rect::new(area.x, area.y, area.w, (area.h - detail_h - 5.0).max(50.0))
    } else {
        area
    };
    let mut clicked: Option<String> = None;
    show_area(ctx, "egui:focus:graph", graph, |ui| {
        clicked = draw_graph(ui, ctx, view, graph, offset);
    });
    if let Some(id) = clicked {
        if view.selected.as_deref() != Some(&id) {
            view.reward_tab = false;
        }
        view.selected = Some(id);
    }
    if view.selected.is_some() {
        let detail_rect = if side {
            Rect::new(graph.right() + 8.0, area.y, 282.0, area.h)
        } else {
            Rect::new(
                area.x,
                graph.bottom() + 5.0,
                area.w,
                area.bottom() - graph.bottom() - 5.0,
            )
        };
        show_area(ctx, "egui:focus:detail", detail_rect, |ui| {
            if let Some(req) = detail(ui, view, detail_rect) {
                request = Some(req);
            }
        });
    }
    show_area(
        ctx,
        "egui:focus:hint",
        Rect::new(graph.x + 6.0, graph.bottom() - 17.0, graph.w - 12.0, 16.0),
        |ui| {
            ui.label(
                egui::RichText::new("Перемещение: потяните дерево · Масштаб: колесо / два пальца")
                    .size(10.0)
                    .color(muted()),
            );
        },
    );
    if request.is_some() {
        hud.focus_request = request;
    }
}
