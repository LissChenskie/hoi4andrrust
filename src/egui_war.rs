//! Open-source `egui` war status sheet using the campaign's real belligerents.
//! Cumulative land/air/naval losses are not persisted by the simulation, so
//! only verified surrender/VPC data is displayed.

use crate::campaign_ui::Hud;
use crate::egui_common::{
    backdrop, gold, green, muted, progress, section, show_area, text_color, truncate,
    window_frame,
};
use crate::egui_theme;
use crate::peace::PeaceSystem;
use crate::research::ResearchWorld;
use crate::war_overview_ui::{badge_bounds, modal_bounds};
use crate::warfare::Warfare;
use crate::world::World;
use crate::ui_layout::Layout;
use vulkan::egui as egui;
use vulkan::prelude::*;

pub fn draw(
    ctx: &egui::Context,
    hud: &mut Hud,
    world: &World,
    warfare: &Warfare,
    peace: &PeaceSystem,
    research: &ResearchWorld,
    player: Option<&str>,
) {
    egui_theme::style(ctx, Layout::current().compact);
    let Some(player) = player else {
        hud.war_panel_open = false;
        return;
    };
    let mut enemies = warfare
        .wars
        .iter()
        .filter_map(|(a, b)| {
            if a == player {
                Some(b.clone())
            } else if b == player {
                Some(a.clone())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    enemies.sort();
    enemies.dedup();
    if enemies.is_empty() {
        hud.war_panel_open = false;
        return;
    }
    let badge = badge_bounds();
    let mut badge_clicked = false;
    show_area(ctx, "egui:war:badge", badge, |ui| {
        let o = ui.cursor().min;
        let r = egui::Rect::from_min_size(o, egui::vec2(badge.w, badge.h));
        let resp = ui.allocate_rect(r, egui::Sense::click());
        ui.painter().rect_filled(
            r,
            3.0,
            if hud.war_panel_open {
                egui_theme::ROW
            } else {
                egui_theme::PANEL
            },
        );
        ui.painter().rect_stroke(
            r,
            3.0,
            egui::Stroke::new(1.0_f32, gold()),
        );
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            if hud.war_panel_open {
                "В ВОЙНЕ · ЗАКРЫТЬ"
            } else {
                "В ВОЙНЕ · СВОДКА"
            },
            egui::FontId::proportional(12.0),
            gold(),
        );
        badge_clicked = resp.clicked();
    });
    if badge_clicked {
        hud.war_panel_open = !hud.war_panel_open;
    }
    if !hud.war_panel_open {
        return;
    }
    let rect = modal_bounds();
    backdrop(ctx, "egui:war:backdrop", 145);
    let mut close = false;
    show_area(ctx, "egui:war:modal", rect, |ui| {
        window_frame(ui, rect, "ВОЕННАЯ СВОДКА", &mut close);
    });
    if close {
        hud.war_panel_open = false;
        return;
    }
    let own = peace.surrender_status(world, warfare, research, player);
    let own_info = own.map_or_else(
        || "Капитуляция: нет импортированных национальных VP".into(),
        |s| {
            format!(
                "Капитуляция {:.1}% / порог {:.1}% · контролируется {:.1}/{:.1} VP",
                s.progress * 100.,
                s.limit * 100.,
                s.controlled_vp,
                s.total_vp
            )
        },
    );
    let body = Rect::new(rect.x + 12.0, rect.y + 44.0, rect.w - 24.0, rect.h - 86.0);
    show_area(ctx, "egui:war:body", body, |ui| {
        ui.label(
            egui::RichText::new(format!("{player} · противников: {}", enemies.len()))
                .size(15.0)
                .color(gold()),
        );
        ui.label(egui::RichText::new(own_info).size(11.5).color(text_color()));
        if let Some(s) = own {
            let o = ui.cursor().min;
            let bar = egui::Rect::from_min_size(o, egui::vec2(body.w, 8.0));
            progress(ui, bar, s.progress as f32, green());
            ui.advance_cursor_after_rect(bar);
        }
        ui.add_space(8.0);
        section(ui, "ПРОТИВНИКИ И ИХ ОЧКИ ПОБЕДЫ", body.w);
        ui.add_space(3.0);
        let avail_h = (body.bottom() - ui.cursor().min.y - 26.0).max(0.0);
        egui::ScrollArea::vertical()
            .max_height(avail_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(body.w);
                for (i, opponent) in enemies.iter().enumerate() {
                    let o = ui.cursor().min;
                    let row = egui::Rect::from_min_size(o, egui::vec2(body.w, 62.0));
                    ui.allocate_rect(row, egui::Sense::hover());
                    ui.painter().rect_filled(
                        row,
                        2.0,
                        if i % 2 == 1 {
                            egui_theme::ROW
                        } else {
                            egui_theme::BASE
                        },
                    );
                    let status = peace.surrender_status(world, warfare, research, opponent);
                    let text = status.map_or_else(
                        || "Нет статуса: не импортированы cores/VP".into(),
                        |s| {
                            format!(
                                "Капитуляция {:.1}% / {:.1}% · VP {:.1}/{:.1}",
                                s.progress * 100.,
                                s.limit * 100.,
                                s.controlled_vp,
                                s.total_vp
                            )
                        },
                    );
                    ui.painter().text(
                        o + egui::vec2(8.0, 4.0),
                        egui::Align2::LEFT_TOP,
                        truncate(opponent, row.width() - 16.0, 14.0),
                        egui::FontId::proportional(14.0),
                        gold(),
                    );
                    ui.painter().text(
                        o + egui::vec2(8.0, 24.0),
                        egui::Align2::LEFT_TOP,
                        truncate(&text, row.width() - 16.0, 11.0),
                        egui::FontId::proportional(11.0),
                        text_color(),
                    );
                    if let Some(s) = status {
                        progress(
                            ui,
                            egui::Rect::from_min_size(
                                o + egui::vec2(8.0, 48.0),
                                egui::vec2(row.width() - 16.0, 6.0),
                            ),
                            s.progress as f32,
                            green(),
                        );
                    }
                    ui.add_space(4.0);
                }
            });
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(
                "Общие потери пока не агрегируются по войнам; сейчас нет достоверного счётчика.",
            )
            .size(10.5)
            .color(muted()),
        );
    });
}
