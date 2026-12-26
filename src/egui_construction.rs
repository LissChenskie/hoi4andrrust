//! Open-source `egui` construction queue and building palette.

use crate::construction::{
    self, BuildingRules, BuildingType, ConstructionModifiers, ConstructionOrder,
    ConstructionQueues, CountryConstructionPolicy, EconomicLawPreset, ProjectRef,
};
use crate::construction_ui::{self, ConstructionView};
use crate::egui_common::{
    color, gold, icon, muted, progress, show_area, text_color, truncate, window_frame,
};
use crate::egui_theme;
use crate::game::GameDate;
use crate::hoi_ui;
use crate::ui_layout::Layout;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::*;

fn building_icon(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    building: BuildingType,
    r: egui::Rect,
    selected: bool,
) {
    let key = construction_ui::building_icon_key(building);
    if icon(ui, ctx, "construction", key, r) {
        return;
    }
    let accent = match building {
        BuildingType::CivilianFactory => egui::Color32::from_rgb(219, 143, 69),
        BuildingType::MilitaryFactory => egui::Color32::from_rgb(145, 178, 110),
        BuildingType::Dockyard => egui::Color32::from_rgb(135, 179, 196),
        BuildingType::Infrastructure => egui::Color32::from_rgb(186, 166, 110),
        BuildingType::SyntheticRefinery => egui::Color32::from_rgb(161, 133, 187),
        BuildingType::FuelSilo => egui::Color32::from_rgb(181, 160, 105),
        BuildingType::RocketSite => egui::Color32::from_rgb(179, 176, 168),
        BuildingType::NuclearReactor => egui::Color32::from_rgb(199, 179, 120),
    };
    ui.painter().rect_filled(r, 2.0, egui_theme::BASE);
    ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
    let glyph = match building {
        BuildingType::CivilianFactory => "🏭",
        BuildingType::MilitaryFactory => "⚙",
        BuildingType::Dockyard => "⚓",
        BuildingType::Infrastructure => "═",
        BuildingType::SyntheticRefinery => "⚗",
        BuildingType::FuelSilo => "◉",
        BuildingType::RocketSite => "▲",
        BuildingType::NuclearReactor => "☢",
    };
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional((r.height() * 0.7).max(10.0)),
        if selected { gold() } else { accent },
    );
}

fn stat(ui: &mut egui::Ui, r: egui::Rect, title: &str, value: &str) {
    ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
    ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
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
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &egui::Context,
    world: Option<&World>,
    tag: Option<&str>,
    queues: &mut ConstructionQueues,
    priority: &mut Vec<u32>,
    order: &mut ConstructionOrder,
    rules: &BuildingRules,
    policy: &mut CountryConstructionPolicy,
    law: &mut EconomicLawPreset,
    notice: &mut String,
    view: &mut ConstructionView,
    current_date: GameDate,
    modifiers: &ConstructionModifiers,
) {
    if !view.open {
        return;
    }
    egui_theme::style(ctx, Layout::current().compact);
    let narrow = Layout::current().compact;
    let area = construction_ui::bounds(view);
    let mut close = false;
    show_area(ctx, "egui:construction:frame", area, |ui| {
        window_frame(ui, area, "СТРОИТЕЛЬСТВО", &mut close);
        let o = ui.cursor().min;
        let r = egui::Rect::from_min_size(o + egui::vec2(area.w - 72.0, 9.0), egui::vec2(22.0, 22.0));
        icon(ui, ctx, "construction", "icon", r);
    });
    if close {
        view.close();
        return;
    }
    let Some(world) = world else {
        show_area(ctx, "egui:construction:body", area, |ui| {
            ui.add_space(52.0);
            ui.label(egui::RichText::new("Выберите страну и загрузите карту.").size(14.0).color(muted()));
        });
        return;
    };
    let Some(tag) = tag else {
        show_area(ctx, "egui:construction:body", area, |ui| {
            ui.add_space(52.0);
            ui.label(egui::RichText::new("Выберите страну и загрузите карту.").size(14.0).color(muted()));
        });
        return;
    };
    let capacity = construction::country_capacity(world, tag, *policy);
    let free = capacity.map_or(0, |stats| stats.available);
    let total = capacity.map_or(0, |stats| stats.total_civilian);
    let consumer = capacity.map_or(0, |stats| stats.consumer_goods);
    let trade = capacity.map_or(0, |stats| stats.trade);
    let active_lines: usize = queues
        .iter()
        .map(|(&id, q)| {
            q.iter()
                .filter(|p| construction::project_belongs(world, id, p, tag))
                .count()
        })
        .sum();

    let stat_rect = Rect::new(area.x + 10.0, area.y + 43.0, area.w - 20.0, 35.0);
    show_area(ctx, "egui:construction:stats", stat_rect, |ui| {
        let o = ui.cursor().min;
        let gap = 5.0;
        let w = (stat_rect.w - 3.0 * gap) / 4.0;
        let labels = [
            ("ФАБРИКИ", format!("{free}/{total}")),
            ("ТОВАРЫ", consumer.to_string()),
            ("ТОРГОВЛЯ", trade.to_string()),
            ("В ОЧЕРЕДИ", active_lines.to_string()),
        ];
        for (i, (label, value)) in labels.into_iter().enumerate() {
            let r = egui::Rect::from_min_size(o + egui::vec2(i as f32 * (w + gap), 0.0), egui::vec2(w, 35.0));
            stat(ui, r, label, &value);
        }
    });
    let law_rect = Rect::new(area.x + area.w - 155.0, area.y + 82.0, 145.0, 22.0);
    show_area(ctx, "egui:construction:law", law_rect, |ui| {
        if ui
            .add_sized([law_rect.w, 20.0], egui::Button::new(law.label()))
            .on_hover_text("Закон о потребительских товарах: нажмите для смены")
            .clicked()
        {
            *law = law.next();
            policy.consumer_goods_fraction = law.consumer_goods_fraction();
        }
    });

    let palette_rect = Rect::new(area.x + 10.0, area.y + 112.0, area.w - 20.0, 96.0);
    show_area(ctx, "egui:construction:palette", palette_rect, |ui| {
        ui.label(egui::RichText::new("ВЫБРАТЬ ПОСТРОЙКУ").size(12.0).color(gold()));
        let o = ui.cursor().min;
        let cols = 4;
        let gap = 4.0;
        let cell_w = (palette_rect.w - (cols as f32 - 1.0) * gap) / cols as f32;
        for (index, building) in BuildingType::ALL.into_iter().enumerate() {
            let col = index % cols;
            let row = index / cols;
            let r = egui::Rect::from_min_size(
                o + egui::vec2(col as f32 * (cell_w + gap), row as f32 * 45.0),
                egui::vec2(cell_w, 40.0),
            );
            let selected = building == view.selected_building;
            let hovered = ui.allocate_rect(r, egui::Sense::click()).hovered();
            ui.painter().rect_filled(
                r,
                2.0,
                if selected {
                    egui::Color32::from_rgb(97, 79, 51)
                } else if hovered {
                    egui_theme::ROW
                } else {
                    egui::Color32::from_rgb(48, 54, 51)
                },
            );
            ui.painter().rect_stroke(
                r,
                2.0,
                egui::Stroke::new(
                    if selected { 2.0_f32 } else { 1.0_f32 },
                    if selected { gold() } else { color(hoi_ui::EDGE) },
                ),
            );
            let icon_r = egui::Rect::from_min_size(
                r.min + egui::vec2(if narrow { 7.0 } else { (r.width() - 25.0) * 0.5 }, 5.0),
                egui::vec2(25.0, 25.0),
            );
            building_icon(ui, ctx, building, icon_r, selected);
            ui.painter().text(
                if narrow { r.min + egui::vec2(34.0, 25.0) } else { r.min + egui::vec2(6.0, 30.0) },
                egui::Align2::LEFT_TOP,
                building.short_label(),
                egui::FontId::proportional(if narrow { 10.0 } else { 11.0 }),
                if selected { gold() } else { text_color() },
            );
            if ui.allocate_rect(r, egui::Sense::click()).clicked() {
                view.selected_building = building;
                view.map_placement = true;
            }
        }
    });

    let detail_height = if view.focused_state.is_some() {
        if narrow { 62.0 } else { 84.0 }
    } else {
        0.0
    };
    let list_bottom = area.bottom() - if narrow { 31.0 } else { 50.0 } - detail_height;
    let list_rect = Rect::new(area.x + 10.0, area.y + 211.0, area.w - 20.0, (list_bottom - (area.y + 211.0)).max(10.0));

    order.sync(world, tag, queues);
    let allocations =
        construction::allocate_factories_by_order(world, tag, queues, order, rules, *policy);
    let row_height = if narrow { 83.0 } else { 79.0 };
    let visible_count = ((list_rect.h - 29.0) / row_height).floor().max(0.0) as usize;
    let project_count = order.lines.len();
    let max_first = project_count.saturating_sub(visible_count);
    view.first_visible_row = view.first_visible_row.min(max_first);
    let mut request: Option<(char, ProjectRef)> = None;
    let mut drag_drop: Option<(ProjectRef, usize)> = None;

    show_area(ctx, "egui:construction:queue", list_rect, |ui| {
        let o = ui.cursor().min;
        let full = egui::Rect::from_min_size(o, egui::vec2(list_rect.w, list_rect.h));
        ui.painter().rect_filled(full, 2.0, egui::Color32::from_rgb(26, 28, 28));
        ui.painter().rect_stroke(full, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
        let header = egui::Rect::from_min_size(o, egui::vec2(list_rect.w, 24.0));
        ui.painter().rect_filled(header, 0.0, egui::Color32::from_rgb(33, 36, 36));
        ui.painter().text(
            o + egui::vec2(8.0, 5.0),
            egui::Align2::LEFT_TOP,
            "ОЧЕРЕДЬ СТРОИТЕЛЬСТВА",
            egui::FontId::proportional(if narrow { 11.0 } else { 13.0 }),
            gold(),
        );
        if visible_count < project_count {
            let up = egui::Rect::from_min_size(o + egui::vec2(list_rect.w - 66.0, 2.0), egui::vec2(27.0, 21.0));
            let down = egui::Rect::from_min_size(o + egui::vec2(list_rect.w - 35.0, 2.0), egui::vec2(27.0, 21.0));
            if ui.allocate_rect(up, egui::Sense::click()).clicked() {
                view.first_visible_row = view.first_visible_row.saturating_sub(1);
            }
            ui.painter().text(up.center(), egui::Align2::CENTER_CENTER, "↑", egui::FontId::proportional(12.0), text_color());
            if ui.allocate_rect(down, egui::Sense::click()).clicked() {
                view.first_visible_row = (view.first_visible_row + 1).min(max_first);
            }
            ui.painter().text(down.center(), egui::Align2::CENTER_CENTER, "↓", egui::FontId::proportional(12.0), text_color());
        }
        if project_count == 0 {
            ui.painter().text(
                o + egui::vec2(9.0, 45.0),
                egui::Align2::LEFT_TOP,
                "Выберите постройку и нажмите на свой регион на карте.",
                egui::FontId::proportional(11.0),
                muted(),
            );
            return;
        }
        let inner_h = (list_rect.h - 26.0).max(8.0);
        egui::ScrollArea::vertical()
            .max_height(inner_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(list_rect.w - 6.0);
                let entries: Vec<_> = order
                    .lines
                    .iter()
                    .copied()
                    .skip(view.first_visible_row)
                    .take(visible_count.max(1))
                    .filter_map(|key| {
                        let state = world.states.get(&key.state_id)?;
                        let project = queues.get(&key.state_id)?.get(key.project_index)?.clone();
                        Some((
                            key,
                            project,
                            state
                                .name
                                .clone()
                                .unwrap_or_else(|| format!("State {}", key.state_id)),
                            state.economy.infrastructure,
                        ))
                    })
                    .collect();
                for (position, (key, project, name, infrastructure)) in entries.iter().enumerate() {
                    let o = ui.cursor().min;
                    let row = egui::Rect::from_min_size(o, egui::vec2(list_rect.w - 6.0, row_height - 3.0));
                    let focused = view.focused_state == Some(key.state_id);
                    ui.allocate_rect(row, egui::Sense::hover());
                    ui.painter().rect_filled(
                        row,
                        2.0,
                        if focused {
                            egui_theme::ROW
                        } else if position % 2 == 1 {
                            egui::Color32::from_rgb(33, 39, 41)
                        } else {
                            egui_theme::PANEL
                        },
                    );
                    let assigned = allocations
                        .iter()
                        .find(|line| line.state_id == key.state_id && line.project_index == key.project_index)
                        .map_or(0, |line| line.civilian_factories);
                    let daily = construction::daily_construction_points(
                        rules,
                        *policy,
                        modifiers,
                        key.state_id,
                        project.building,
                        *infrastructure,
                        assigned,
                    );
                    let days_left = construction::estimated_days_remaining(project, daily);
                    let completion = days_left
                        .and_then(|days| current_date.after_days(days))
                        .map_or_else(
                            || "Ожидание фабрик".to_owned(),
                            |date| format!("{}  ({} дн.)", date.display(), days_left.unwrap_or(0)),
                        );
                    let icon_r = egui::Rect::from_min_size(o + egui::vec2(7.0, 9.0), egui::vec2(39.0, 39.0));
                    let handle = egui::Rect::from_min_size(o + egui::vec2(7.0, 7.0), egui::vec2(42.0, 44.0));
                    let drag = ui.allocate_rect(handle, egui::Sense::click_and_drag());
                    building_icon(ui, ctx, project.building, icon_r, focused);
                    if view.dragging_project == Some(*key) || drag.dragged() {
                        ui.painter().rect_stroke(handle, 1.0, egui::Stroke::new(2.0_f32, gold()));
                        if drag.drag_started() {
                            view.dragging_project = Some(*key);
                        }
                        if drag.drag_stopped() {
                            if let Some(pos) = drag.interact_pointer_pos() {
                                let local = ((pos.y - (list_rect.y + 26.0)) / row_height)
                                    .floor()
                                    .max(0.0) as usize;
                                let target = (view.first_visible_row + local)
                                    .min(order.lines.len().saturating_sub(1));
                                drag_drop = Some((*key, target));
                            }
                            view.dragging_project = None;
                        }
                    }
                    let text_x = o.x + 53.0;
                    let text_space = (row.width() - 162.0).max(65.0);
                    let title = format!("{}  -  {}", project.building.label(), name);
                    let label_size = if narrow { 11.0 } else { 13.0 };
                    let title_resp = ui.allocate_rect(
                        egui::Rect::from_min_size(egui::pos2(text_x, o.y + 5.0), egui::vec2(text_space, 26.0)),
                        egui::Sense::click(),
                    );
                    if title_resp.clicked() {
                        view.focused_state = Some(key.state_id);
                    }
                    ui.painter().text(
                        egui::pos2(text_x, o.y + 19.0),
                        egui::Align2::LEFT_TOP,
                        truncate(&title, text_space, label_size),
                        egui::FontId::proportional(label_size),
                        text_color(),
                    );
                    ui.painter().text(
                        egui::pos2(text_x, o.y + 35.0),
                        egui::Align2::LEFT_TOP,
                        truncate(
                            &format!(
                                "{} / {} ПМ · Фабрики: {}",
                                project.progress.round() as u32,
                                project.cost.round() as u32,
                                assigned
                            ),
                            text_space,
                            11.0,
                        ),
                        egui::FontId::proportional(11.0),
                        muted(),
                    );
                    progress(
                        ui,
                        egui::Rect::from_min_size(egui::pos2(text_x, o.y + 43.0), egui::vec2(text_space, 9.0)),
                        project.progress_fraction(),
                        gold(),
                    );
                    let eta_label = if assigned == 0 {
                        "ОЖИДАНИЕ ФАБРИК".to_owned()
                    } else if narrow {
                        days_left.and_then(|days| current_date.after_days(days)).map_or_else(
                            || "СРОК НЕИЗВЕСТЕН".to_owned(),
                            |date| format!("ETA {}", date.display()),
                        )
                    } else {
                        format!("Готово: {}", completion)
                    };
                    ui.painter().text(
                        egui::pos2(text_x, o.y + 66.0),
                        egui::Align2::LEFT_TOP,
                        truncate(&eta_label, text_space, 10.0),
                        egui::FontId::proportional(10.0),
                        gold(),
                    );
                    let control_x = o.x + row.width() - 103.0;
                    let shift = ui.input(|i| i.modifiers.shift);
                    for (label, dx, cmd) in [
                        ("↑", 0.0, if shift { 't' } else { 'u' }),
                        ("↓", 35.0, if shift { 'b' } else { 'd' }),
                        ("X", 70.0, 'x'),
                    ] {
                        let w = if dx > 60.0 { 25.0 } else { 31.0 };
                        let r = egui::Rect::from_min_size(
                            egui::pos2(control_x + dx, o.y + 7.0),
                            egui::vec2(w, 27.0),
                        );
                        if ui.allocate_rect(r, egui::Sense::click()).clicked() {
                            request = Some((cmd, *key));
                        }
                        ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            label,
                            egui::FontId::proportional(12.0),
                            text_color(),
                        );
                    }
                    ui.painter().text(
                        egui::pos2(control_x, o.y + 56.0),
                        egui::Align2::LEFT_TOP,
                        format!(
                            "#{}  {:.0}%",
                            view.first_visible_row + position + 1,
                            project.progress_fraction() * 100.0
                        ),
                        egui::FontId::proportional(10.0),
                        muted(),
                    );
                    ui.add_space(4.0);
                }
            });
    });

    if let Some((key, target)) = drag_drop {
        if order.move_to(key, target) {
            *notice = "Приоритет строительства изменён перетаскиванием".to_owned();
        }
    }
    if let Some((command, key)) = request {
        match command {
            'u' if order.move_up(key) => *notice = "Приоритет строительства повышен".to_owned(),
            'd' if order.move_down(key) => *notice = "Приоритет строительства понижен".to_owned(),
            't' if order.move_to(key, 0) => {
                *notice = "Проект перемещён в начало очереди".to_owned()
            }
            'b' if order.move_to(key, order.lines.len().saturating_sub(1)) => {
                *notice = "Проект перемещён в конец очереди".to_owned();
            }
            'x' if order.cancel(queues, key) => {
                if !queues.contains_key(&key.state_id) {
                    priority.retain(|id| *id != key.state_id);
                }
                *notice = "Строительство отменено".to_owned();
            }
            _ => {}
        }
    }

    if let Some(state_id) = view.focused_state {
        if let Some(state) = world.states.get(&state_id) {
            let info = Rect::new(area.x + 10.0, list_bottom + 5.0, area.w - 20.0, (detail_height - 8.0).max(0.0));
            if info.h > 0.0 {
                show_area(ctx, "egui:construction:detail", info, |ui| {
                    let o = ui.cursor().min;
                    let r = egui::Rect::from_min_size(o, egui::vec2(info.w, info.h));
                    ui.painter().rect_filled(r, 2.0, egui_theme::BASE);
                    ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
                    let name = state.name.as_deref().unwrap_or("Неизвестный регион");
                    let total_slots =
                        construction::shared_slot_limit(world, state_id, rules).unwrap_or(0);
                    let occupied_slots = usize::from(state.economy.occupied_shared_slots());
                    let state_queue = queues.get(&state_id);
                    let reserved_slots = state_queue.map_or(0, |q| {
                        q.iter()
                            .filter(|p| {
                                rules.shares_slots(p.building)
                                    && construction::project_belongs(world, state_id, p, tag)
                            })
                            .count()
                    });
                    let state_queue_count = state_queue.map_or(0, |q| {
                        q.iter()
                            .filter(|p| construction::project_belongs(world, state_id, p, tag))
                            .count()
                    });
                    let built = view.selected_building.built_count(state.economy);
                    let pending = state_queue.map_or(0, |q| {
                        q.iter()
                            .filter(|p| {
                                p.building == view.selected_building
                                    && construction::project_belongs(world, state_id, p, tag)
                            })
                            .count()
                    });
                    let eligible = world.state_controller(state_id) == Some(tag);
                    ui.painter().text(
                        o + egui::vec2(8.0, 3.0),
                        egui::Align2::LEFT_TOP,
                        truncate(&format!("РЕГИОН: {}", name), info.w - 16.0, 12.0),
                        egui::FontId::proportional(12.0),
                        gold(),
                    );
                    ui.painter().text(
                        o + egui::vec2(8.0, 21.0),
                        egui::Align2::LEFT_TOP,
                        format!(
                            "Слоты: {}+{}/{}  |  Инфра: {}/5",
                            occupied_slots, reserved_slots, total_slots, state.economy.infrastructure
                        ),
                        egui::FontId::proportional(11.0),
                        text_color(),
                    );
                    ui.painter().text(
                        o + egui::vec2(8.0, 38.0),
                        egui::Align2::LEFT_TOP,
                        truncate(
                            &format!(
                                "{}: {}+{}  |  Строек: {}{}",
                                view.selected_building.short_label(),
                                built,
                                pending,
                                state_queue_count,
                                if eligible { "" } else { "  |  ЧУЖОЙ РЕГИОН" }
                            ),
                            info.w - 16.0,
                            11.0,
                        ),
                        egui::FontId::proportional(11.0),
                        muted(),
                    );
                    if !narrow {
                        ui.painter().text(
                            o + egui::vec2(8.0, 57.0),
                            egui::Align2::LEFT_TOP,
                            "Значок: перетащить. Shift+стрелка: начало/конец.",
                            egui::FontId::proportional(10.0),
                            muted(),
                        );
                    }
                });
            }
        }
    }

    let footer = Rect::new(area.x + 13.0, area.bottom() - 24.0, area.w - 26.0, 22.0);
    show_area(ctx, "egui:construction:footer", footer, |ui| {
        let tip = if notice.is_empty() {
            format!(
                "{} · Выберите постройку и нажмите на регион",
                crate::country_display_name(tag)
            )
        } else {
            notice.clone()
        };
        ui.label(
            egui::RichText::new(truncate(&tip, footer.w, 11.0))
                .size(11.0)
                .color(gold()),
        );
    });
}

/// Map-placement tooltip shown while choosing a construction province.
pub fn draw_placement_tooltip(
    ctx: &egui::Context,
    x: f32,
    y: f32,
    name: &str,
    details: &str,
    hint: &str,
) {
    let r = Rect::new(x, y, 228.0, 75.0);
    show_area(ctx, "egui:construction:tooltip", r, |ui| {
        let o = ui.cursor().min;
        let full = egui::Rect::from_min_size(o, egui::vec2(r.w, r.h));
        ui.painter().rect_filled(full, 3.0, egui_theme::PANEL);
        ui.painter().rect_stroke(full, 3.0, egui::Stroke::new(1.0_f32, gold()));
        ui.painter().text(
            o + egui::vec2(8.0, 7.0),
            egui::Align2::LEFT_TOP,
            truncate(name, r.w - 16.0, 14.0),
            egui::FontId::proportional(14.0),
            gold(),
        );
        ui.painter().text(
            o + egui::vec2(8.0, 31.0),
            egui::Align2::LEFT_TOP,
            truncate(details, r.w - 16.0, 11.0),
            egui::FontId::proportional(11.0),
            text_color(),
        );
        ui.painter().text(
            o + egui::vec2(8.0, 51.0),
            egui::Align2::LEFT_TOP,
            truncate(hint, r.w - 16.0, 11.0),
            egui::FontId::proportional(11.0),
            muted(),
        );
        ui.allocate_rect(full, egui::Sense::hover());
    });
}
