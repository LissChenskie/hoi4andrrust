//! Open-source `egui` division counters, movement paths and battle markers
//! drawn over the campaign map, with native tooltips.

use crate::egui_common::{gold, icon, show_area};
use crate::egui_theme;
use crate::hoi_ui;
use crate::military_model::DivisionOrder;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::*;

fn ecolor(c: Color) -> egui::Color32 {
    egui::Color32::from_rgb(
        (c.r.clamp(0.0, 1.0) * 255.0) as u8,
        (c.g.clamp(0.0, 1.0) * 255.0) as u8,
        (c.b.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn erect(r: Rect, o: egui::Pos2) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(r.x - o.x, r.y - o.y),
        egui::vec2(r.w, r.h),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn draw_counters(
    ctx: &egui::Context,
    world: &World,
    w: &Warfare,
    tag: Option<&str>,
    view: &crate::army_ui::ArmyView,
    source: Rect,
    area: Rect,
    pointer_blocked: bool,
) {
    let project = |p| crate::army_controls::project(world, p, source, area);
    show_area(ctx, "egui:counters", area, |ui| {
        let o = ui.cursor().min;
        for d in w
            .divisions
            .values()
            .filter(|d| !d.destroyed && view.selected.contains(&d.id))
        {
            let mut path = match &d.order {
                DivisionOrder::Move { path, .. }
                | DivisionOrder::StrategicRedeployment { path, .. } => path.clone(),
                DivisionOrder::Attack { province } | DivisionOrder::SupportAttack { province } => {
                    vec![*province]
                }
                DivisionOrder::Retreat { destination, .. } => vec![*destination],
                _ => Vec::new(),
            };
            if let Some(o) = d.destination {
                if path.last() != Some(&o.province) {
                    path.push(o.province);
                }
            }
            path.extend(d.waypoints.iter().map(|o| o.province));
            let mut from = project(d.province);
            for province in path {
                let to = project(province);
                if let (Some(a), Some(b)) = (from, to) {
                    if area.contains(a) && area.contains(b) {
                        let a = egui::pos2(a.x - o.x, a.y - o.y);
                        let b = egui::pos2(b.x - o.x, b.y - o.y);
                        ui.painter()
                            .line_segment([a, b], egui::Stroke::new(2.0_f32, gold()));
                        ui.painter().circle_filled(b, 3.0, gold());
                    }
                }
                from = to;
            }
        }
        let counters = crate::army_controls::counters(world, w, source, area);
        let visible_counters = counters.iter().filter(|c| {
            c.rect.right() >= area.x
                && c.rect.x <= area.right()
                && c.rect.bottom() >= area.y
                && c.rect.y <= area.bottom()
        });
        for c in visible_counters {
            let selected = c.ids.iter().any(|id| view.selected.contains(id));
            let battle = c.ids.iter().any(|id| w.divisions[id].battle.is_some());
            let army_color = c
                .ids
                .iter()
                .find_map(|id| w.command.membership.get(id))
                .and_then(|id| w.command.armies.get(id))
                .map(|a| {
                    egui::Color32::from_rgba_unmultiplied(a.color[0], a.color[1], a.color[2], 255)
                });
            let color = if selected {
                gold()
            } else if Some(c.country.as_str()) == tag {
                army_color.unwrap_or_else(|| egui::Color32::from_rgb(89, 155, 75))
            } else if tag.is_some_and(|t| w.at_war(t, &c.country)) {
                egui::Color32::from_rgb(190, 66, 58)
            } else {
                egui::Color32::from_rgb(110, 130, 165)
            };
            let r = erect(c.rect, o);
            ui.painter().rect_filled(r, 1.0, egui_theme::BASE);
            ui.painter().rect_stroke(
                r,
                1.0,
                egui::Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, color),
            );
            let div_icon = c
                .ids
                .first()
                .and_then(|id| w.divisions.get(id))
                .and_then(|d| {
                    w.countries
                        .get(&d.country)
                        .and_then(|a| a.templates.get(&d.template))
                })
                .map_or("infantry", |t| t.icon.as_str());
            let glyph = egui::Rect::from_min_size(
                r.min + egui::vec2(4.0, 4.0),
                egui::vec2(16.0, 14.0),
            );
            if !icon(ui, ctx, "division_icons", div_icon, glyph) {
                match div_icon {
                    "armor" => {
                        ui.painter().rect_stroke(
                            egui::Rect::from_min_size(r.min + egui::vec2(5.0, 7.0), egui::vec2(12.0, 7.0)),
                            0.0,
                            egui::Stroke::new(1.3_f32, color),
                        );
                    }
                    "motorized" => {
                        ui.painter().rect_stroke(
                            egui::Rect::from_min_size(r.min + egui::vec2(5.0, 6.0), egui::vec2(12.0, 7.0)),
                            0.0,
                            egui::Stroke::new(1.3_f32, color),
                        );
                        ui.painter().circle_filled(r.min + egui::vec2(7.0, 15.0), 2.0, color);
                        ui.painter().circle_filled(r.min + egui::vec2(15.0, 15.0), 2.0, color);
                    }
                    "artillery" => {
                        ui.painter().circle_filled(r.min + egui::vec2(10.0, 10.0), 3.0, color);
                    }
                    _ => {
                        ui.painter().line_segment(
                            [r.min + egui::vec2(5.0, 6.0), r.min + egui::vec2(15.0, 15.0)],
                            egui::Stroke::new(1.3_f32, color),
                        );
                        ui.painter().line_segment(
                            [r.min + egui::vec2(15.0, 6.0), r.min + egui::vec2(5.0, 15.0)],
                            egui::Stroke::new(1.3_f32, color),
                        );
                    }
                }
            }
            ui.painter().text(
                r.min + egui::vec2(23.0, 5.0),
                egui::Align2::LEFT_TOP,
                c.ids.len().to_string(),
                egui::FontId::proportional(13.0),
                color,
            );
            let hp = c.ids.iter().map(|id| w.divisions[id].strength()).sum::<f64>()
                / c.ids.len() as f64;
            let org = c
                .ids
                .iter()
                .map(|id| {
                    let d = &w.divisions[id];
                    d.organization / d.derived.stats.organization.max(1.0)
                })
                .sum::<f64>()
                / c.ids.len() as f64;
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    r.min + egui::vec2(2.0, 20.0),
                    egui::vec2(((r.width() - 4.0) * hp as f32).max(0.0), 2.0),
                ),
                0.0,
                ecolor(hoi_ui::GREEN),
            );
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    r.min + egui::vec2(2.0, 23.0),
                    egui::vec2(((r.width() - 4.0) * org as f32).max(0.0), 2.0),
                ),
                0.0,
                ecolor(SKYBLUE),
            );
            if battle {
                ui.painter()
                    .circle_filled(egui::pos2(r.max.x, r.min.y), 4.0, ecolor(RED));
            }
            if !pointer_blocked {
                let selected_id = c
                    .ids
                    .iter()
                    .find(|id| view.selected.contains(id))
                    .unwrap_or(&c.ids[0]);
                let title = format!(
                    "{} [{}] · Дивизий: {}",
                    w.divisions[selected_id].name,
                    c.country,
                    c.ids.len()
                );
                ui.allocate_rect(r, egui::Sense::hover()).on_hover_text(format!(
                    "{title}\nЛКМ: выбрать дивизию. Ctrl + ЛКМ: выбрать весь стек. ПКМ: движение или атака."
                ));
            }
        }
        if let Some(tag) = tag {
            for marker in crate::army_controls::battle_markers(world, w, tag, source, area) {
                let r = erect(marker.rect, o);
                let center = r.center();
                ui.painter()
                    .circle_filled(center, r.width() / 2.0, egui_theme::BASE);
                ui.painter().circle_stroke(
                    center,
                    r.width() / 2.0,
                    egui::Stroke::new(2.0_f32, gold()),
                );
                ui.painter().text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    "⚔",
                    egui::FontId::proportional(16.0),
                    gold(),
                );
                if !pointer_blocked {
                    ui.allocate_rect(r, egui::Sense::hover()).on_hover_text(
                        "Сражение\nНажмите для просмотра участников, организации, резервов, тактик и потерь",
                    );
                }
            }
        }
    });
}
