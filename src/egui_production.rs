//! Open-source `egui` production management window.
//! All values and controls are backed by the real daily simulation in
//! production.rs; imported HOI4 equipment art is used when present.

use crate::egui_common::{
    color, gold, green, icon, muted, progress, section, show_area, text_color, truncate,
    window_frame,
};
use crate::hoi_ui;
use crate::egui_theme;
use crate::production::{Equipment, ProductionRules, ProductionState};
use crate::production_ui::{self, ProductionView};
use crate::resource_economy::ResourceEconomy;
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::*;

enum Action {
    Up(u64),
    Down(u64),
    AddFactories(u64, i32),
    Remove(u64),
    Select(u64),
    Create(Equipment),
    Switch(u64, Equipment),
    CreateModel(Equipment, String),
    SwitchModel(u64, Equipment, String),
    Reorder(u64, usize),
}

fn category_icon(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    equipment: Equipment,
    model: Option<&str>,
    rect: egui::Rect,
    active: bool,
) {
    if let Some(id) = model {
        if icon(ui, ctx, "equipment", id, rect) {
            return;
        }
    }
    ui.painter().rect_filled(rect, 2.0, egui_theme::BASE);
    ui.painter().rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(
            if active { 2.0_f32 } else { 1.0_f32 },
            if active { gold() } else { color(hoi_ui::EDGE) },
        ),
    );
    let symbol = match equipment {
        Equipment::InfantryKit => "🛡",
        Equipment::SupportKit => "✚",
        Equipment::Truck => "▤",
        Equipment::FieldEquipment => "◎",
        Equipment::Aircraft => "✈",
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        symbol,
        egui::FontId::proportional((rect.height() * 0.55).max(10.0)),
        if active { gold() } else { muted() },
    );
}

fn stat(ui: &mut egui::Ui, r: egui::Rect, title: &str, value: &str, hover: Option<&str>) {
    ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
    ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
    let resp = ui.allocate_rect(r, egui::Sense::hover());
    ui.painter().text(
        r.min + egui::vec2(6.0, 4.0),
        egui::Align2::LEFT_TOP,
        title,
        egui::FontId::proportional(9.0),
        muted(),
    );
    ui.painter().text(
        r.min + egui::vec2(6.0, 17.0),
        egui::Align2::LEFT_TOP,
        truncate(value, r.width() - 10.0, 12.0),
        egui::FontId::proportional(12.0),
        gold(),
    );
    if let Some(h) = hover {
        resp.on_hover_text(h);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &egui::Context,
    world: Option<&World>,
    tag: Option<&str>,
    state: &mut ProductionState,
    view: &mut ProductionView,
    rules: &ProductionRules,
    military: &Warfare,
    resources: &ResourceEconomy,
) {
    if !view.open {
        return;
    }
    egui_theme::style(ctx, Layout::current().compact);
    let area = production_ui::bounds();
    let compact = Layout::current().compact;
    let mut close = false;
    show_area(ctx, "egui:production:frame", area, |ui| {
        window_frame(ui, area, "ПРОИЗВОДСТВО", &mut close);
        let o = ui.cursor().min;
        let r = egui::Rect::from_min_size(
            o + egui::vec2(area.w - 70.0, 9.0),
            egui::vec2(22.0, 22.0),
        );
        icon(ui, ctx, "production", "civ_factory", r);
    });
    if close {
        view.close();
        return;
    }
    let Some(world) = world else {
        show_area(ctx, "egui:production:body", area, |ui| {
            ui.add_space(52.0);
            ui.label(egui::RichText::new("Загрузите карту и выберите страну.").size(13.0).color(muted()));
        });
        return;
    };
    let Some(tag) = tag else {
        show_area(ctx, "egui:production:body", area, |ui| {
            ui.add_space(52.0);
            ui.label(egui::RichText::new("Загрузите карту и выберите страну.").size(13.0).color(muted()));
        });
        return;
    };
    let Some(economy) = world.country_economy(tag) else {
        show_area(ctx, "egui:production:body", area, |ui| {
            ui.add_space(52.0);
            ui.label(
                egui::RichText::new("Экономика выбранной страны не загружена.")
                    .size(13.0)
                    .color(muted()),
            );
        });
        return;
    };
    let snapshot = state.country(tag).cloned().unwrap_or_default();
    if view
        .selected_line
        .is_some_and(|id| !snapshot.lines.iter().any(|line| line.id == id))
    {
        view.selected_line = None;
    }
    let allocations = snapshot.allocations(economy.military_factories, rules);
    let assigned: u32 = allocations.iter().map(|a| a.assigned).sum();
    let free = economy.military_factories.saturating_sub(assigned);
    let mut action: Option<Action> = None;

    let strip_x = area.x + 9.0;
    let strip_w = area.w - 18.0;
    let resource_keys = [
        ("НЕФТЬ", "oil"),
        ("АЛЮМ.", "aluminium"),
        ("РЕЗИНА", "rubber"),
        ("СТАЛЬ", "steel"),
        ("ВОЛЬФ.", "tungsten"),
        ("ХРОМ", "chromium"),
    ];
    let settlement = resources.last.get(tag);
    let resources_rect = Rect::new(strip_x, area.y + 43.0, strip_w, 27.0);
    show_area(ctx, "egui:production:resources", resources_rect, |ui| {
        let o = ui.cursor().min;
        let cell_w = strip_w / resource_keys.len() as f32;
        for (i, &(label, id)) in resource_keys.iter().enumerate() {
            let r = egui::Rect::from_min_size(
                o + egui::vec2(i as f32 * cell_w, 0.0),
                egui::vec2(cell_w - 2.0, 27.0),
            );
            ui.painter().rect_filled(r, 2.0, egui_theme::BASE);
            ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
            let amount = settlement.and_then(|s| {
                s.available.get(id).or_else(|| {
                    if id == "aluminium" {
                        s.available.get("aluminum")
                    } else {
                        None
                    }
                })
            });
            let amount_text = amount.map(|v| v.to_string()).unwrap_or_else(|| "—".into());
            let detail = settlement
                .map(|s| {
                    format!(
                        "Добыча: {} · импорт: {} · экспортный резерв: {} · доступно: {}",
                        s.extracted.get(id).copied().unwrap_or(0),
                        s.imported.get(id).copied().unwrap_or(0),
                        s.export_reserved.get(id).copied().unwrap_or(0),
                        amount.copied().unwrap_or(0),
                    )
                })
                .unwrap_or_else(|| "Данные о ресурсах ещё не рассчитаны".to_owned());
            let resp = ui.allocate_rect(r, egui::Sense::hover()).on_hover_text(detail);
            ui.painter().text(
                r.min + egui::vec2(4.0, 2.0),
                egui::Align2::LEFT_TOP,
                label,
                egui::FontId::proportional(if compact { 8.0 } else { 9.0 }),
                muted(),
            );
            ui.painter().text(
                r.max - egui::vec2(4.0, 2.0),
                egui::Align2::RIGHT_BOTTOM,
                amount_text,
                egui::FontId::proportional(11.0),
                gold(),
            );
            let _ = resp;
        }
    });

    let industry_rect = Rect::new(strip_x, area.y + 74.0, strip_w, 35.0);
    show_area(ctx, "egui:production:industry", industry_rect, |ui| {
        let o = ui.cursor().min;
        let half_w = (strip_w - 4.0) * 0.5;
        let r1 = egui::Rect::from_min_size(o, egui::vec2(half_w, 35.0));
        let r2 = egui::Rect::from_min_size(o + egui::vec2(half_w + 4.0, 0.0), egui::vec2(half_w, 35.0));
        stat(
            ui,
            r1,
            "ВОЕННЫЕ ЗАВОДЫ",
            &format!("{assigned}/{}  (+{free} свободно)", economy.military_factories),
            None,
        );
        stat(
            ui,
            r2,
            "ВЕРФИ",
            &format!("{} верфей · корабли — вкладка «Флот»", economy.dockyards),
            Some("Верфи считаются в экономике страны. Заказы и задачи флота ведутся в панели ВМФ (кнопка Флот / F2)."),
        );
    });

    let button_w = if compact { (strip_w - 8.0) / 2.0 } else { 138.0 };
    let tools_rect = Rect::new(strip_x, area.y + 113.0, strip_w, 29.0);
    show_area(ctx, "egui:production:tools", tools_rect, |ui| {
        let o = ui.cursor().min;
        if ui
            .allocate_rect(
                egui::Rect::from_min_size(o, egui::vec2(button_w, 29.0)),
                egui::Sense::click(),
            )
            .on_hover_text("Создать новую производственную линию из каталога моделей")
            .clicked()
        {
            view.catalogue_open = true;
            view.switch_target = None;
            view.catalogue_scroll = 0;
        }
        ui.painter().rect_filled(
            egui::Rect::from_min_size(o, egui::vec2(button_w, 29.0)),
            3.0,
            egui_theme::ROW,
        );
        ui.painter().text(
            o + egui::vec2(button_w * 0.5, 14.5),
            egui::Align2::CENTER_CENTER,
            "+ НОВАЯ ЛИНИЯ",
            egui::FontId::proportional(12.0),
            gold(),
        );
        let r2 = egui::Rect::from_min_size(o + egui::vec2(button_w + 7.0, 0.0), egui::vec2(button_w, 29.0));
        if ui
            .allocate_rect(r2, egui::Sense::click())
            .on_hover_text("Заменить модель на выбранной производственной линии")
            .clicked()
        {
            if let Some(id) = view.selected_line {
                view.catalogue_open = true;
                view.switch_target = Some(id);
                view.catalogue_scroll = 0;
            } else {
                view.notice = "Выберите производственную линию для замены".into();
            }
        }
        ui.painter().rect_filled(r2, 3.0, egui_theme::ROW);
        ui.painter().text(
            r2.center(),
            egui::Align2::CENTER_CENTER,
            "СМЕНИТЬ МОДЕЛЬ",
            egui::FontId::proportional(12.0),
            gold(),
        );
        if !compact {
            ui.painter().text(
                o + egui::vec2(button_w * 2.0 + 22.0, 19.0),
                egui::Align2::LEFT_TOP,
                "Приоритет: сверху вниз · перетаскивайте номер линии",
                egui::FontId::proportional(10.5),
                muted(),
            );
        }
    });

    let content_y = area.y + 147.0;
    let content_h = (area.bottom() - content_y - 31.0).max(36.0);
    let sidebar_w = if compact { 0.0 } else { (area.w * 0.38).clamp(220.0, 340.0) };
    let list_rect = Rect::new(
        area.x + 8.0,
        content_y,
        (area.w - sidebar_w - if compact { 16.0 } else { 23.0 }).max(180.0),
        content_h,
    );
    let catalogue_rect = if compact {
        Rect::new(area.x + 8.0, content_y, area.w - 16.0, content_h)
    } else {
        Rect::new(list_rect.right() + 7.0, content_y, sidebar_w, content_h)
    };

    if !(compact && view.catalogue_open) {
        show_area(ctx, "egui:production:lines", list_rect, |ui| {
            let o = ui.cursor().min;
            let full = egui::Rect::from_min_size(o, egui::vec2(list_rect.w, list_rect.h));
            ui.painter().rect_filled(full, 3.0, egui_theme::BASE);
            ui.painter().rect_stroke(full, 3.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
            section(ui, &format!("ЛИНИИ ПРОИЗВОДСТВА ({})", snapshot.lines.len()), list_rect.w);
            ui.add_space(3.0);
            let inner_h = (list_rect.h - 30.0).max(8.0);
            let row_h = 89.0;
            let visible = ((inner_h / row_h).floor() as usize).max(1);
            let max_first = snapshot.lines.len().saturating_sub(visible);
            view.scroll = view.scroll.min(max_first);
            if snapshot.lines.is_empty() {
                ui.label(
                    egui::RichText::new(
                        "Нет производственных линий. Выберите изученную модель справа и создайте линию.",
                    )
                    .size(12.0)
                    .color(muted()),
                );
                return;
            }
            egui::ScrollArea::vertical()
                .max_height(inner_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(list_rect.w - 12.0);
                    for (index, line) in snapshot.lines.iter().enumerate() {
                        let o = ui.cursor().min;
                        let row = egui::Rect::from_min_size(o, egui::vec2(list_rect.w - 12.0, row_h - 3.0));
                        let selected = view.selected_line == Some(line.id);
                        let row_resp = ui.allocate_rect(row, egui::Sense::click());
                        ui.painter().rect_filled(
                            row,
                            2.0,
                            if selected {
                                egui_theme::ROW
                            } else if index % 2 != 0 {
                                egui::Color32::from_rgb(33, 39, 41)
                            } else {
                                egui_theme::PANEL
                            },
                        );
                        if selected {
                            ui.painter().rect_stroke(row, 2.0, egui::Stroke::new(1.0_f32, gold()));
                        }
                        if row_resp.clicked() {
                            action = Some(Action::Select(line.id));
                        }
                        let rank = egui::Rect::from_min_size(o + egui::vec2(3.0, 3.0), egui::vec2(24.0, 23.0));
                        let rank_resp = ui.allocate_rect(rank, egui::Sense::click_and_drag());
                        ui.painter().rect_filled(rank, 2.0, egui_theme::BASE);
                        ui.painter().text(
                            rank.center(),
                            egui::Align2::CENTER_CENTER,
                            (index + 1).to_string(),
                            egui::FontId::proportional(11.0),
                            gold(),
                        );
                        if rank_resp.clicked() {
                            view.drag_source = Some(line.id);
                            action = Some(Action::Select(line.id));
                        }
                        if view.drag_source == Some(line.id) && rank_resp.drag_stopped() {
                            let local = ((rank_resp.interact_pointer_pos().map_or(rank.center().y, |p| p.y) - o.y) / row_h)
                                .floor()
                                .max(0.0) as usize;
                            let target = (view.scroll + local).min(snapshot.lines.len() - 1);
                            action = Some(Action::Reorder(line.id, target));
                            view.drag_source = None;
                        }
                        let picture = egui::Rect::from_min_size(o + egui::vec2(29.0, 5.0), egui::vec2(46.0, 46.0));
                        category_icon(
                            ui,
                            ctx,
                            line.equipment,
                            line.model.as_deref(),
                            picture,
                            selected,
                        );
                        let right_x = o.x + row.width() - 136.0;
                        let text_x = picture.right() + 6.0;
                        let text_w = (right_x - text_x - 5.0).max(20.0);
                        let model_name = line
                            .starting
                            .as_ref()
                            .and_then(|s| s.variant.as_deref())
                            .or(line.model.as_deref())
                            .or_else(|| line.starting.as_ref().map(|s| s.equipment.as_str()))
                            .unwrap_or(line.equipment.label());
                        ui.painter().text(
                            egui::pos2(text_x, o.y + 17.0),
                            egui::Align2::LEFT_TOP,
                            truncate(model_name, text_w, 12.0),
                            egui::FontId::proportional(12.0),
                            text_color(),
                        );
                        let assigned_here = allocations[index].assigned;
                        let amount = line
                            .model
                            .as_deref()
                            .and_then(|id| snapshot.model_stockpile.get(id).copied())
                            .unwrap_or_else(|| {
                                snapshot
                                    .stockpile
                                    .get(&line.equipment)
                                    .copied()
                                    .unwrap_or(0)
                            });
                        ui.painter().text(
                            egui::pos2(text_x, o.y + 34.0),
                            egui::Align2::LEFT_TOP,
                            truncate(&format!("Склад: {amount}  ·  +{}/сут", line.last_day_units), text_w, 10.0),
                            egui::FontId::proportional(10.0),
                            green(),
                        );
                        progress(
                            ui,
                            egui::Rect::from_min_size(
                                egui::pos2(text_x, o.y + 50.0),
                                egui::vec2(text_w, 8.0),
                            ),
                            (line.efficiency / rules.efficiency_cap.max(0.01)) as f32,
                            gold(),
                        );
                        ui.painter().text(
                            egui::pos2(text_x, o.y + 68.0),
                            egui::Align2::LEFT_TOP,
                            truncate(&format!("Эффективность {:.1}%", line.efficiency * 100.0), text_w, 10.0),
                            egui::FontId::proportional(10.0),
                            gold(),
                        );
                        let pip_y = o.y + 39.0;
                        for n in 0..15u32 {
                            let pip = egui::Rect::from_min_size(
                                egui::pos2(right_x + 2.0 + n as f32 * 8.2, pip_y),
                                egui::vec2(7.2, 7.0),
                            );
                            ui.painter().rect_filled(
                                pip,
                                0.0,
                                if n < assigned_here {
                                    green()
                                } else if n < line.requested_factories {
                                    gold()
                                } else {
                                    egui_theme::BASE
                                },
                            );
                            ui.painter().rect_stroke(pip, 0.0, egui::Stroke::new(0.7_f32, color(hoi_ui::EDGE)));
                        }
                        if let Some(reason) = &line.blocked_reason {
                            ui.painter().text(
                                o + egui::vec2(6.0, 72.0),
                                egui::Align2::LEFT_TOP,
                                "ПРОИЗВОДСТВО ЗАБЛОКИРОВАНО",
                                egui::FontId::proportional(9.0),
                                gold(),
                            );
                            row_resp.on_hover_text(format!("Линия не работает: {reason}"));
                        } else {
                            let factor = snapshot
                                .last_day_resource_factors
                                .get(&line.id)
                                .copied()
                                .unwrap_or(1.0);
                            ui.painter().text(
                                o + egui::vec2(6.0, 72.0),
                                egui::Align2::LEFT_TOP,
                                truncate(
                                    &format!(
                                        "Заводы {assigned_here}/{} · ресурсы {:.0}%",
                                        line.requested_factories,
                                        factor * 100.0
                                    ),
                                    row.width() - 12.0,
                                    10.0,
                                ),
                                egui::FontId::proportional(10.0),
                                muted(),
                            );
                            if let Some(requirements) = line
                                .model
                                .as_deref()
                                .and_then(|id| military.catalogue.equipment_resources.get(id))
                            {
                                let parts = requirements
                                    .iter()
                                    .filter(|(_, n)| **n > 0)
                                    .map(|(id, n)| format!("{id}: {n}"))
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                row_resp.on_hover_text(format!(
                                    "Материалы на завод за сутки: {parts}\nShift +/- меняет сразу 5 заводов"
                                ));
                            }
                        }
                        for (control, (label, offset)) in [
                            ("↑", 0.0),
                            ("↓", 27.0),
                            ("-", 54.0),
                            ("+", 81.0),
                            ("X", 108.0),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let r = egui::Rect::from_min_size(
                                o + egui::vec2(right_x - o.x + offset, 6.0),
                                egui::vec2(25.0, 27.0),
                            );
                            let resp = ui.allocate_rect(r, egui::Sense::click());
                            ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
                            ui.painter().text(
                                r.center(),
                                egui::Align2::CENTER_CENTER,
                                label,
                                egui::FontId::proportional(12.0),
                                text_color(),
                            );
                            if resp.clicked() {
                                let shift = ui.input(|i| i.modifiers.shift);
                                action = Some(match control {
                                    0 => Action::Up(line.id),
                                    1 => Action::Down(line.id),
                                    2 => Action::AddFactories(line.id, if shift { -5 } else { -1 }),
                                    3 => Action::AddFactories(line.id, if shift { 5 } else { 1 }),
                                    _ => Action::Remove(line.id),
                                });
                            }
                        }
                        ui.add_space(4.0);
                    }
                });
        });
    }

    if !compact || view.catalogue_open {
        show_area(ctx, "egui:production:catalogue", catalogue_rect, |ui| {
            let o = ui.cursor().min;
            let full = egui::Rect::from_min_size(o, egui::vec2(catalogue_rect.w, catalogue_rect.h));
            ui.painter().rect_filled(full, 3.0, egui_theme::PANEL);
            ui.painter().rect_stroke(full, 3.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
            let top = section(
                ui,
                if view.switch_target.is_some() {
                    "ЗАМЕНА МОДЕЛИ"
                } else {
                    "НОВАЯ ЛИНИЯ"
                },
                catalogue_rect.w,
            );
            if compact && ui.small_button("НАЗАД").clicked() {
                view.catalogue_open = false;
            }
            if view.switch_target.is_some() && ui.small_button("+ НОВАЯ").clicked() {
                view.switch_target = None;
            }
            let chips_y = top.rect.bottom() + 3.0;
            let chip_w = (catalogue_rect.w - 12.0) / Equipment::ALL.len() as f32;
            let o = ui.cursor().min;
            for (i, equipment) in Equipment::ALL.iter().copied().enumerate() {
                let r = egui::Rect::from_min_size(
                    egui::pos2(o.x + 4.0 + i as f32 * chip_w, chips_y.max(o.y)),
                    egui::vec2(chip_w - 2.0, 28.0),
                );
                let selected = view.selected_equipment.unwrap_or(Equipment::InfantryKit) == equipment;
                let resp = ui.allocate_rect(r, egui::Sense::click());
                ui.painter().rect_filled(r, 2.0, if selected { egui_theme::ROW } else { egui_theme::BASE });
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    equipment.short_label(),
                    egui::FontId::proportional(10.0),
                    if selected { gold() } else { muted() },
                );
                if resp.clicked() {
                    view.selected_equipment = Some(equipment);
                    view.catalogue_scroll = 0;
                }
            }
            let choice = view.selected_equipment.unwrap_or(Equipment::InfantryKit);
            ui.add_space(34.0);
            ui.label(egui::RichText::new(choice.label()).size(12.0).color(gold()));
            let army = military.countries.get(tag);
            let mut models = military
                .catalogue
                .equipment
                .values()
                .filter(|e| production_ui::belongs(e, choice))
                .filter(|e| e.cost.is_finite() && e.cost > 0.0)
                .collect::<Vec<_>>();
            models.sort_by(|a, b| a.year.cmp(&b.year).then_with(|| a.id.cmp(&b.id)));
            let cat_h = 54.0;
            let avail_h = (catalogue_rect.bottom() - ui.cursor().min.y - 38.0).max(20.0);
            let visible_models = ((avail_h / cat_h).floor() as usize).max(1);
            let max_cat = models.len().saturating_sub(visible_models);
            view.catalogue_scroll = view.catalogue_scroll.min(max_cat);
            if models.is_empty() {
                ui.label(
                    egui::RichText::new(
                        "Нет импортированных моделей этого типа. Проверьте экспорт данных HOI4.",
                    )
                    .size(11.0)
                    .color(muted()),
                );
            }
            egui::ScrollArea::vertical()
                .max_height(avail_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(catalogue_rect.w - 14.0);
                    for (index, model) in models
                        .iter()
                        .enumerate()
                        .skip(view.catalogue_scroll)
                        .take(visible_models)
                    {
                        let o = ui.cursor().min;
                        let row = egui::Rect::from_min_size(
                            o,
                            egui::vec2(catalogue_rect.w - 14.0, cat_h - 3.0),
                        );
                        let available = army.is_some_and(|army| {
                            military
                                .catalogue
                                .equipment_available(&model.id, &army.modifiers)
                        });
                        let resp = ui.allocate_rect(row, egui::Sense::click());
                        ui.painter().rect_filled(
                            row,
                            2.0,
                            if index % 2 != 0 {
                                egui_theme::ROW
                            } else {
                                egui_theme::BASE
                            },
                        );
                        let pic = egui::Rect::from_min_size(o + egui::vec2(4.0, 5.0), egui::vec2(42.0, 40.0));
                        if !icon(ui, ctx, "equipment", &model.id, pic) {
                            category_icon(ui, ctx, choice, None, pic, false);
                        }
                        ui.painter().text(
                            o + egui::vec2(52.0, 14.0),
                            egui::Align2::LEFT_TOP,
                            truncate(&model.id, row.width() - 56.0, 11.0),
                            egui::FontId::proportional(11.0),
                            if available { text_color() } else { muted() },
                        );
                        ui.painter().text(
                            o + egui::vec2(52.0, 34.0),
                            egui::Align2::LEFT_TOP,
                            format!(
                                "{} · {:.2} ПМ {}",
                                model.year,
                                model.cost,
                                if available { "+" } else { "ЗАКРЫТО" }
                            ),
                            egui::FontId::proportional(10.0),
                            if available { green() } else { gold() },
                        );
                        let detail = military
                            .catalogue
                            .equipment_resources
                            .get(&model.id)
                            .map(|r| {
                                r.iter()
                                    .map(|(k, n)| format!("{k} {n}"))
                                    .collect::<Vec<_>>()
                                    .join(" · ")
                            })
                            .unwrap_or_default();
                        let hint = if available {
                            format!("Начать производство\nМатериалы: {detail}")
                        } else {
                            "Требуется исследование или поддержка модульной модели".into()
                        };
                        if resp.on_hover_text(hint).clicked() && available {
                            action = Some(match view.switch_target {
                                Some(id) => Action::SwitchModel(id, choice, model.id.clone()),
                                None => Action::CreateModel(choice, model.id.clone()),
                            });
                            view.catalogue_open = false;
                            view.switch_target = None;
                        }
                        ui.add_space(3.0);
                    }
                });
            if military.catalogue.equipment.is_empty()
                && ui.add_sized([catalogue_rect.w - 12.0, 28.0], egui::Button::new("+ ПРОТОТИП")).clicked()
            {
                action = Some(match view.switch_target {
                    Some(id) => Action::Switch(id, choice),
                    None => Action::Create(choice),
                });
            }
        });
    }

    let footer = Rect::new(area.x + 7.0, area.bottom() - 27.0, area.w - 14.0, 24.0);
    show_area(ctx, "egui:production:footer", footer, |ui| {
        let selected_stock = view
            .selected_line
            .and_then(|id| snapshot.lines.iter().find(|l| l.id == id))
            .map(|line| {
                let count = line
                    .model
                    .as_deref()
                    .and_then(|m| snapshot.model_stockpile.get(m).copied())
                    .unwrap_or_else(|| {
                        snapshot
                            .stockpile
                            .get(&line.equipment)
                            .copied()
                            .unwrap_or(0)
                    });
                format!(
                    "Выбрано: {} · склад: {count}",
                    line.model.as_deref().unwrap_or(line.equipment.label())
                )
            })
            .unwrap_or_else(|| {
                format!(
                    "Военных заводов: {} · свободно: {free}",
                    economy.military_factories
                )
            });
        let message = if view.notice.is_empty() {
            &selected_stock
        } else {
            &view.notice
        };
        ui.label(
            egui::RichText::new(truncate(message, footer.w - 10.0, 11.0))
                .size(11.0)
                .color(gold()),
        );
    });

    if let Some(command) = action {
        let country = state.country_mut(tag);
        match command {
            Action::Reorder(id, target) => {
                if let Some(mut pos) = country.lines.iter().position(|line| line.id == id) {
                    let last = country.lines.len().saturating_sub(1);
                    let target = target.min(last);
                    while pos > target {
                        if !country.move_up(id) {
                            break;
                        }
                        pos -= 1;
                    }
                    while pos < target {
                        if !country.move_down(id) {
                            break;
                        }
                        pos += 1;
                    }
                    view.notice = "Приоритет производственной линии изменён".into();
                }
            }
            Action::Up(id) => {
                if country.move_up(id) {
                    view.notice = "Приоритет линии повышен".to_owned();
                }
            }
            Action::Down(id) => {
                if country.move_down(id) {
                    view.notice = "Приоритет линии понижен".to_owned();
                }
            }
            Action::AddFactories(id, amount) => {
                if country.change_requested(id, amount, rules) {
                    view.notice = "Распределение заводов изменено".to_owned();
                }
            }
            Action::Remove(id) => {
                if country.remove(id) {
                    if view.selected_line == Some(id) {
                        view.selected_line = None;
                    }
                    view.notice = "Производственная линия удалена".to_owned();
                }
            }
            Action::Select(id) => {
                view.selected_line = Some(id);
            }
            Action::CreateModel(equipment, model) => {
                let permitted = military.countries.get(tag).is_some_and(|army| {
                    military
                        .catalogue
                        .equipment_available(&model, &army.modifiers)
                });
                if permitted && country.lines.len() < 128 {
                    view.selected_line = Some(country.create_model(&model, equipment, 1, rules));
                    view.notice = format!("Начато производство {model}. Заводы: + / Shift +");
                } else {
                    view.notice = "Модель не изучена или достигнут лимит линий".into();
                }
            }
            Action::SwitchModel(id, equipment, model) => {
                let permitted = military.countries.get(tag).is_some_and(|army| {
                    military
                        .catalogue
                        .equipment_available(&model, &army.modifiers)
                });
                if permitted
                    && country.switch_model_with(id, &model, equipment, rules, |a, b| {
                        crate::production::model_retention(rules, &military.catalogue, a, b)
                    })
                {
                    view.notice = format!("Линия переведена на {model}");
                } else {
                    view.notice = "Недоступная модель или линия".into();
                }
            }
            Action::Create(equipment) => {
                if country.lines.len() < 128 {
                    if let Some(model) = production_ui::default_model(military, tag, equipment) {
                        let id = country.create_model(&model, equipment, 1, rules);
                        view.selected_line = Some(id);
                        view.notice = format!(
                            "Линия {model} создана. Точные модели доступны в разделе «Войска → Техника»."
                        );
                    } else if military.catalogue.equipment.is_empty() {
                        let id = country.create(equipment, 1, rules);
                        view.selected_line = Some(id);
                        view.notice =
                            "Производственная линия прототипа: определения моделей не загружены"
                                .into();
                    } else {
                        view.notice = "В этой категории нет доступных моделей".into();
                    }
                } else {
                    view.notice = "Достигнут лимит: 128 производственных линий".to_owned();
                }
            }
            Action::Switch(id, equipment) => {
                let changed = if let Some(model) = production_ui::default_model(military, tag, equipment) {
                    country.switch_model_with(id, &model, equipment, rules, |a, b| {
                        crate::production::model_retention(rules, &military.catalogue, a, b)
                    })
                } else if military.catalogue.equipment.is_empty() {
                    country.switch_equipment(id, equipment, rules)
                } else {
                    false
                };
                if changed {
                    view.notice = "Снаряжение заменено с сохранением части эффективности".to_owned();
                }
            }
        }
    }
}
