//! Open-source `egui` battle summary sidebar.

use crate::army_ui::ArmyView;
use crate::egui_common::{gold, green, muted, progress, section, show_area, text_color, truncate};
use crate::egui_theme;
use crate::land_combat::BattleOutcome;
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use vulkan::egui as egui;
use vulkan::prelude::*;

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &egui::Context,
    tag: &str,
    w: &mut Warfare,
    view: &mut ArmyView,
    r: Rect,
) {
    egui_theme::style(ctx, Layout::current().compact);
    show_area(ctx, "egui:army:battle", r, |ui| {
        let o = ui.cursor().min;
        let ids: Vec<_> = w
            .battles
            .iter()
            .filter(|(_, b)| {
                b.origins
                    .keys()
                    .chain(&b.defenders.active)
                    .chain(&b.defenders.reserves)
                    .any(|id| w.divisions.get(id).is_some_and(|d| d.country == tag))
            })
            .map(|(id, _)| *id)
            .collect();
        if ids.is_empty() {
            ui.painter().text(
                o,
                egui::Align2::LEFT_TOP,
                "Сражений пока нет. Во время атаки нажмите круглый значок боя рядом с дивизиями на карте.",
                egui::FontId::proportional(14.0),
                muted(),
            );
            return;
        }
        let id = view.battle_id.filter(|i| ids.contains(i)).unwrap_or(ids[0]);
        let at = ids.iter().position(|b| *b == id).unwrap_or(0);
        for (label, dx) in [("<", -29.0), (">", 0.0)] {
            let r_click = egui::Rect::from_min_size(
                o + egui::vec2(r.w + dx, 0.0),
                egui::vec2(29.0, 27.0),
            );
            if ui
                .allocate_rect(r_click, egui::Sense::click())
                .on_hover_text(if label == "<" { "Предыдущий бой" } else { "Следующий бой" })
                .clicked()
            {
                view.battle_id = Some(ids[(at + if label == "<" { ids.len() - 1 } else { 1 }) % ids.len()]);
                view.battle_scroll = 0;
            }
            ui.painter().rect_filled(r_click, 2.0, egui_theme::ROW);
            ui.painter().text(
                r_click.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(12.0),
                text_color(),
            );
        }
        let b = w.battles.get_mut(&id).unwrap();
        b.trace_enabled = true;
        let b = &w.battles[&id];
        ui.painter().text(
            o + egui::vec2(35.0, 4.0),
            egui::Align2::LEFT_TOP,
            truncate(
                &format!("Провинция {} · {} ч", b.province, b.elapsed_hours),
                (r.w - 70.0).max(20.0),
                14.0,
            ),
            egui::FontId::proportional(14.0),
            gold(),
        );
        let outcome = match b.outcome {
            None => "Сражение продолжается",
            Some(BattleOutcome::AttackerWon) => "Победа атакующих",
            Some(BattleOutcome::DefenderWon) => "Победа обороняющихся",
            Some(BattleOutcome::Draw) => "Бой окончен",
        };
        ui.painter().text(
            o,
            egui::Align2::LEFT_TOP,
            outcome,
            egui::FontId::proportional(14.0),
            text_color(),
        );
        let half = (r.w - 8.0) / 2.0;
        let y = o.y + 36.0;
        for (i, (title, side)) in [
            ("АТАКУЮЩИЕ", &b.attackers),
            ("ОБОРОНЯЮЩИЕСЯ", &b.defenders),
        ]
        .into_iter()
        .enumerate()
        {
            let x = o.x + i as f32 * (half + 8.0);
            section(ui, title, half as f32);
            let units: Vec<_> = side
                .active
                .iter()
                .chain(&side.reserves)
                .filter_map(|id| w.divisions.get(id))
                .collect();
            ui.painter().text(
                o + egui::vec2(x, y - 4.0),
                egui::Align2::LEFT_TOP,
                format!("{} в бою · {} резерв", side.active.len(), side.reserves.len()),
                egui::FontId::proportional(12.0),
                text_color(),
            );
            let org = units
                .iter()
                .map(|d| d.organization / d.derived.stats.organization.max(1.0))
                .sum::<f64>()
                / units.len().max(1) as f64;
            progress(
                ui,
                egui::Rect::from_min_size(o + egui::vec2(x, y + 28.0), egui::vec2(half - 4.0, 8.0)),
                org as f32,
                gold(),
            );
        }
        let mut cy = o.y + 74.0;
        if let Some(h) = b.history.back() {
            ui.painter().text(
                o,
                egui::Align2::LEFT_TOP,
                truncate(
                    &format!("Ширина {:.0} · занято {:.0} / {:.0}", h.width, h.attacker_width, h.defender_width),
                    r.w - 4.0,
                    12.0,
                ),
                egui::FontId::proportional(12.0),
                gold(),
            );
            cy += 24.0;
            let tactics = |id: &str| {
                if id.is_empty() || id == "neutral/unavailable" {
                    "—".to_owned()
                } else {
                    w.catalogue.localisation.get(id).cloned().unwrap_or_else(|| id.into())
                }
            };
            ui.painter().text(
                o + egui::vec2(0.0, cy),
                egui::Align2::LEFT_TOP,
                format!("Тактики: {} / {}", tactics(&h.attacker_tactic), tactics(&h.defender_tactic)),
                egui::FontId::proportional(11.0),
                text_color(),
            );
            cy += 21.0;
            ui.painter().text(
                o + egui::vec2(0.0, cy),
                egui::Align2::LEFT_TOP,
                format!("За час: {} чел. · {} ед. техники", h.manpower_losses, h.equipment_losses),
                egui::FontId::proportional(12.0),
                muted(),
            );
        }
        let y = o.y + 124.0;
        let more = egui::Rect::from_min_size(o + egui::vec2(0.0, y), egui::vec2(r.w, 28.0));
        if ui
            .allocate_rect(more, egui::Sense::click())
            .on_hover_text("Показать почасовой журнал боя")
            .clicked()
        {
            view.show_battle_log(id, w);
        }
        let list_y = y + 32.0;
        let troops: Vec<_> = [("Атака", &b.attackers), ("Оборона", &b.defenders)]
            .into_iter()
            .flat_map(|(side, s)| {
                s.active
                    .iter()
                    .map(move |id| (side, *id, false))
                    .chain(s.reserves.iter().map(move |id| (side, *id, true)))
            })
            .collect();
        let rows = ((r.h - (list_y - o.y) - 8.0) / 48.0).max(0.0) as usize;
        let max = troops.len().saturating_sub(rows.max(1));
        view.battle_scroll = view.battle_scroll.min(max);
        egui::ScrollArea::vertical()
            .max_height((r.h - (list_y - o.y)).max(0.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(r.w);
                let list: Vec<_> = troops
                    .iter()
                    .skip(view.battle_scroll)
                    .take(rows.max(1))
                    .map(|t| (t.0, t.1, t.2))
                    .collect();
                for (side, id, reserve) in list {
                    let Some(d) = w.divisions.get(&id) else {
                        continue;
                    };
                    let ro = ui.cursor().min;
                    let row = egui::Rect::from_min_size(ro, egui::vec2(r.w - 12.0, 45.0));
                    let hw = (row.width() - 15.0) / 2.0;
                    progress(
                        ui,
                        egui::Rect::from_min_size(ro + egui::vec2(5.0, 29.0), egui::vec2(hw, 6.0)),
                        d.strength() as f32,
                        green(),
                    );
                    progress(
                        ui,
                        egui::Rect::from_min_size(ro + egui::vec2(10.0 + hw, 29.0), egui::vec2(hw, 6.0)),
                        (d.organization / d.derived.stats.organization.max(1.0)) as f32,
                        gold(),
                    );
                    ui.painter().text(
                        ro + egui::vec2(4.0, 3.0),
                        egui::Align2::LEFT_TOP,
                        truncate(&format!("{} · {}{}", side, d.name, if reserve { " · резерв" } else { "" }), row.width() - 8.0, 12.0),
                        egui::FontId::proportional(12.0),
                        text_color(),
                    );
                    let tip = format!(
                        "{}\n{} · HP {:.1}/{:.1} · Организация {:.1}/{:.1} · снабжение {:.0}% · топливо {:.0}%\n{}",
                        d.name,
                        d.country,
                        d.hp,
                        d.derived.stats.hp,
                        d.organization,
                        d.derived.stats.organization,
                        d.supply_fraction * 100.0,
                        d.fuel_fraction * 100.0,
                        w.logistics
                            .divisions
                            .get(&id)
                            .map_or(String::new(), |s| {
                                format!("{} · запас {:.2} · износ {} ед.", s.reason, s.supply, s.equipment_lost)
                            })
                    );
                    let resp = ui.allocate_rect(row, egui::Sense::hover());
                    let _ = resp.on_hover_text(tip);
                    ui.add_space(4.0);
                }
            });
    });
}
