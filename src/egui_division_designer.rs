//! Open-source `egui` division designer. Draft edits are pure; Save is an XP
//! transaction and assignment/reinforcement operate on real campaign inventories.

use crate::division_designer_ui::{unique_name, DesignerView};
use crate::egui_common::{color, gold, icon, muted, show_area, text_color, truncate};
use crate::egui_theme;
use crate::hoi_ui;
use crate::military_model::{BattalionSlot, DivisionTemplate, SupportSlot};
use crate::production::ProductionState;
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::*;
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
enum Act {
    SetDraft(DivisionTemplate),
    SetName(String),
    CloseName,
    New,
    Copy,
    Revert,
    CycleIcon,
    SelectTemplate(usize),
    Tab(usize),
    OpenSlot { col: usize, row: usize, support: bool, regimental: bool },
    ClosePicker,
    SetPreference(String, String),
    Save,
    Apply,
    Queue,
}

fn section(ui: &mut egui::Ui, r: egui::Rect, title: &str) {
    ui.painter().text(
        r.min,
        egui::Align2::LEFT_TOP,
        title,
        egui::FontId::proportional(12.5),
        gold(),
    );
    ui.painter().line_segment(
        [egui::pos2(r.min.x, r.max.y - 2.0), egui::pos2(r.max.x, r.max.y - 2.0)],
        egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)),
    );
}

fn button(
    ui: &mut egui::Ui,
    r: egui::Rect,
    label: &str,
    active: bool,
    disabled: Option<&str>,
    hint: &str,
) -> bool {
    let size = if r.width() < 80.0 { 11.0 } else { 13.0 };
    ui.painter().rect_filled(
        r,
        2.0,
        if disabled.is_some() {
            egui_theme::BASE
        } else if active {
            egui::Color32::from_rgb(97, 79, 51)
        } else {
            egui_theme::ROW
        },
    );
    ui.painter().rect_stroke(
        r,
        2.0,
        egui::Stroke::new(
            if active { 2.0_f32 } else { 1.0_f32 },
            if active { gold() } else { color(hoi_ui::EDGE) },
        ),
    );
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        truncate(label, r.width() - 4.0, size),
        egui::FontId::proportional(size),
        if disabled.is_some() {
            muted()
        } else if active {
            gold()
        } else {
            text_color()
        },
    );
    let resp = ui.allocate_rect(r, egui::Sense::click());
    let text = disabled.map_or(hint.to_owned(), |d| format!("{hint}\n{d}"));
    resp.on_hover_text(text).clicked() && disabled.is_none()
}

fn line(ui: &mut egui::Ui, r: egui::Rect, label: &str, value: &str, alternating: bool) {
    ui.painter().rect_filled(
        r,
        0.0,
        if alternating {
            egui_theme::BASE
        } else {
            egui_theme::PANEL
        },
    );
    ui.painter().text(
        r.min + egui::vec2(4.0, 2.0),
        egui::Align2::LEFT_TOP,
        truncate(label, r.width() * 0.68, 11.5),
        egui::FontId::proportional(11.5),
        text_color(),
    );
    ui.painter().text(
        egui::pos2(r.max.x - 4.0, r.min.y + 2.0),
        egui::Align2::RIGHT_TOP,
        value,
        egui::FontId::proportional(11.5),
        gold(),
    );
}

fn unit_icon(ui: &mut egui::Ui, ctx: &egui::Context, unit: &str, group: &str, r: egui::Rect) {
    if icon(ui, ctx, "division_icons", unit, r)
        || icon(ui, ctx, "division_icons", &format!("group_{group}"), r)
    {
        return;
    }
    ui.painter().rect_filled(r, 2.0, egui_theme::BASE);
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        if group == "support" { "П" } else { "Б" },
        egui::FontId::proportional(13.0),
        muted(),
    );
}

fn template_icon(ui: &mut egui::Ui, ctx: &egui::Context, key: &str, r: egui::Rect) {
    if icon(ui, ctx, "division_icons", &format!("division_{key}"), r)
        || icon(ui, ctx, "division_icons", key, r)
    {
        return;
    }
    ui.painter().rect_filled(r, 2.0, egui_theme::BASE);
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        "Д",
        egui::FontId::proportional(13.0),
        gold(),
    );
}

fn slot_cell(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    w: &Warfare,
    draft: &DivisionTemplate,
    v: &DesignerView,
    position: (usize, usize),
    support: bool,
    regimental: bool,
    cell: egui::Rect,
    enabled: bool,
    acts: &mut Vec<Act>,
) {
    let unit = if support {
        draft
            .support
            .iter()
            .find(|s| s.regiment == regimental.then_some(position.0) && s.row == position.1)
            .map(|s| s.unit.as_str())
    } else {
        draft
            .line
            .iter()
            .find(|s| s.column == position.0 && s.row == position.1)
            .map(|s| s.unit.as_str())
    };
    let selected = v.slot == position && v.support == support && v.regimental == regimental && v.picker;
    if !enabled {
        button(ui, cell, "—", false, Some("Слот не открыт"), "Слот не открыт текущим количеством батальонов или правилами игры");
        return;
    }
    let hint = unit.map_or("Нажмите для выбора изученного подразделения".to_owned(), |id| {
        format!("{} · Нажмите для изменения", w.catalogue.label(id))
    });
    if button(ui, cell, if unit.is_none() { "+" } else { "" }, selected, None, &hint) {
        acts.push(Act::OpenSlot {
            col: position.0,
            row: position.1,
            support,
            regimental,
        });
    }
    if let Some(id) = unit {
        let group = w
            .catalogue
            .units
            .get(id)
            .map_or("infantry", |u| u.group.as_str());
        let image = egui::Rect::from_min_size(
            cell.min + egui::vec2(cell.width() * 0.14, 3.0),
            egui::vec2((cell.width() * 0.72).max(1.0), (cell.height() - 8.0).max(1.0)),
        );
        unit_icon(ui, ctx, id, group, image);
    }
}

fn picker(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    w: &Warfare,
    draft: &DivisionTemplate,
    modifiers: &crate::military_model::MilitaryModifiers,
    v: &DesignerView,
    area: egui::Rect,
    acts: &mut Vec<Act>,
) {
    section(ui, egui::Rect::from_min_size(area.min, egui::vec2(area.width(), 25.0)), "ВЫБОР ПОДРАЗДЕЛЕНИЯ");
    if button(
        ui,
        egui::Rect::from_min_size(
            area.min + egui::vec2((area.width() - 79.0).max(0.0), 0.0),
            egui::vec2(77.0, 22.0),
        ),
        "НАЗАД",
        false,
        None,
        "Вернуться к редактору",
    ) {
        acts.push(Act::ClosePicker);
        return;
    }
    let mut candidates = w
        .catalogue
        .units
        .values()
        .filter(|u| {
            if v.support {
                u.group == "support"
                    && if v.regimental { u.regimental } else { u.divisional }
            } else {
                u.group != "support"
            }
        })
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| a.group.cmp(&b.group).then_with(|| a.id.cmp(&b.id)));
    let row_h = 38.0;
    let total = candidates.len() + 1;
    egui::ScrollArea::vertical()
        .id_source("egui:designer:picker")
        .max_height((area.height() - 31.0).max(1.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(area.width() - 14.0);
            let o = ui.cursor().min;
            ui.allocate_rect(
                egui::Rect::from_min_size(o, egui::vec2((area.width() - 14.0).max(1.0), total as f32 * row_h)),
                egui::Sense::hover(),
            );
            for index in 0..total {
                let row = egui::Rect::from_min_size(
                    egui::pos2(area.min.x + 2.0, o.y + index as f32 * row_h),
                    egui::vec2((area.width() - 16.0).max(1.0), row_h - 3.0),
                );
                let mut changed = draft.clone();
                if v.support {
                    let regiment = v.regimental.then_some(v.slot.0);
                    changed
                        .support
                        .retain(|s| !(s.regiment == regiment && s.row == v.slot.1));
                    if index > 0 {
                        changed.support.push(SupportSlot {
                            unit: candidates[index - 1].id.clone(),
                            regiment,
                            row: v.slot.1,
                        });
                    }
                } else {
                    changed
                        .line
                        .retain(|s| !(s.column == v.slot.0 && s.row == v.slot.1));
                    if index > 0 {
                        changed.line.push(BattalionSlot {
                            unit: candidates[index - 1].id.clone(),
                            column: v.slot.0,
                            row: v.slot.1,
                        });
                    }
                }
                let label = if index == 0 {
                    "Удалить из слота".to_owned()
                } else {
                    w.catalogue.label(&candidates[index - 1].id).to_owned()
                };
                let allowed = w.catalogue.validate_template(&changed, modifiers, true);
                let reason = allowed.as_ref().err().cloned();
                if button(
                    ui,
                    row,
                    "",
                    false,
                    reason.as_deref(),
                    "Доступно по исследованиям, типу полка и ограничениям поддержки",
                ) {
                    acts.push(Act::SetDraft(changed));
                }
                if index > 0 {
                    let u = candidates[index - 1];
                    unit_icon(
                        ui,
                        ctx,
                        &u.id,
                        &u.group,
                        egui::Rect::from_min_size(row.min + egui::vec2(4.0, 2.0), egui::vec2(30.0, row_h - 6.0)),
                    );
                }
                ui.painter().text(
                    row.min + egui::vec2(40.0, 6.0),
                    egui::Align2::LEFT_TOP,
                    truncate(&label, (row.width() - 47.0).max(1.0), 11.0),
                    egui::FontId::proportional(11.0),
                    if reason.is_some() { muted() } else { text_color() },
                );
            }
        });
}

fn draw_preview(ui: &mut egui::Ui, area: egui::Rect, preview: &Result<crate::military_model::DerivedTemplate, String>) {
    section(ui, area, "ХАРАКТЕРИСТИКИ ДИВИЗИИ");
    let o = area.min;
    match preview {
        Err(message) => {
            ui.allocate_ui_at_rect(
                egui::Rect::from_min_size(o + egui::vec2(6.0, 30.0), egui::vec2((area.width() - 12.0).max(1.0), 120.0)),
                |ui| ui.label(egui::RichText::new(message).size(12.0).color(gold())),
            );
        }
        Ok(d) => {
            let stats = &d.stats;
            let fields = [
                ("Организация", stats.organization),
                ("Боевой фронт", stats.width),
                ("Скорость", stats.speed),
                ("HP", stats.hp),
                ("Защита", stats.defense),
                ("Прорыв", stats.breakthrough),
                ("Мягкая атака", stats.soft_attack),
                ("Твёрдая атака", stats.hard_attack),
                ("Броня", stats.armor),
                ("Пробитие", stats.piercing),
                ("Твёрдость %", stats.hardness * 100.0),
                ("Снабжение", stats.supply),
                ("Топливо", stats.fuel),
                ("Людские ресурсы", stats.manpower),
                ("Производство IC", d.equipment_cost),
            ];
            for (index, (name, value)) in fields.iter().enumerate() {
                let row = egui::Rect::from_min_size(
                    o + egui::vec2(2.0, 28.0 + index as f32 * 22.0),
                    egui::vec2((area.width() - 4.0).max(1.0), 21.0),
                );
                line(
                    ui,
                    row,
                    name,
                    &format!("{value:.1}"),
                    index % 2 == 1,
                );
            }
        }
    }
}

fn composition(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    w: &Warfare,
    draft: &DivisionTemplate,
    modifiers: &crate::military_model::MilitaryModifiers,
    preview: &Result<crate::military_model::DerivedTemplate, String>,
    v: &DesignerView,
    area: egui::Rect,
    acts: &mut Vec<Act>,
) {
    let wide = area.width() >= 615.0;
    let left_w = if wide { area.width() * 0.61 } else { area.width() };
    let left = egui::Rect::from_min_size(area.min, egui::vec2(left_w - 3.0, area.height()));
    let sidebar = if wide {
        egui::Rect::from_min_size(
            area.min + egui::vec2(left_w + 5.0, 0.0),
            egui::vec2((area.width() - left_w - 5.0).max(1.0), area.height()),
        )
    } else {
        area
    };
    if v.picker && !wide {
        picker(ui, ctx, w, draft, modifiers, v, area, acts);
        return;
    }
    let has_reg = w.catalogue.units.values().any(|u| u.regimental);
    let gap = 5.0;
    let side_width = if wide { 79.0 } else { 5.0 };
    let cell = ((left.width() - side_width - 4.0 * gap - 10.0) / 5.0).clamp(25.0, 72.0);
    let step = cell + gap;
    let columns = w.catalogue.rules.regiment_columns.min(5);
    let rows = w.catalogue.rules.regiment_rows.min(5);
    section(
        ui,
        egui::Rect::from_min_size(left.min, egui::vec2(left.width(), 25.0)),
        "БОЕВЫЕ БАТАЛЬОНЫ",
    );
    for col in 0..5 {
        for row in 0..5 {
            let rect = egui::Rect::from_min_size(
                left.min + egui::vec2(col as f32 * step, 28.0 + row as f32 * step),
                egui::vec2(cell, cell),
            );
            slot_cell(
                ui, ctx, w, draft, v, (col, row), false, false, rect,
                col < columns && row < rows, acts,
            );
        }
    }
    // Five divisional support companies live next to combat battalions in the
    // full-width editor, and beneath them on a phone-size screen.
    let (sx, sy) = if wide {
        (left.min.x + 5.0 * step + 3.0, left.min.y + 28.0)
    } else {
        (left.min.x, left.min.y + 28.0 + 5.0 * step + 33.0)
    };
    let support_w = if wide {
        (left.max.x - sx).max(26.0)
    } else {
        left.width()
    };
    section(
        ui,
        egui::Rect::from_min_size(egui::pos2(sx, sy - 25.0), egui::vec2(support_w, 25.0)),
        "ПОДДЕРЖКА",
    );
    for row in 0..5 {
        let r = if wide {
            egui::Rect::from_min_size(
                egui::pos2(sx, sy + row as f32 * step),
                egui::vec2((left.max.x - sx - 2.0).min(84.0).max(24.0), cell),
            )
        } else {
            egui::Rect::from_min_size(
                egui::pos2(sx + row as f32 * step, sy),
                egui::vec2(cell, cell),
            )
        };
        slot_cell(
            ui, ctx, w, draft, v, (0, row), true, false, r,
            row < w.catalogue.rules.support_slots, acts,
        );
    }
    let reg_y = if wide {
        left.min.y + 28.0 + 5.0 * step + 37.0
    } else {
        sy + step + 47.0
    };
    if has_reg {
        section(
            ui,
            egui::Rect::from_min_size(egui::pos2(left.min.x, reg_y - 27.0), egui::vec2(left.width(), 25.0)),
            "ПОЛКОВАЯ ПОДДЕРЖКА",
        );
        for col in 0..5 {
            let count = draft.line.iter().filter(|s| s.column == col).count();
            let active = count >= 3;
            let r = egui::Rect::from_min_size(
                egui::pos2(left.min.x + col as f32 * step, reg_y),
                egui::vec2(cell, cell),
            );
            slot_cell(
                ui, ctx, w, draft, v, (col, 0), true, true, r,
                col < columns && (active || draft.support.iter().any(|s| s.regiment == Some(col))),
                acts,
            );
            ui.allocate_rect(r, egui::Sense::hover())
                .on_hover_text(format!("Полк {}: {count}/3 батальона", col + 1));
        }
    } else if !wide && draft.support.is_empty() {
        ui.painter().text(
            egui::pos2(left.min.x, reg_y + 3.0),
            egui::Align2::LEFT_TOP,
            "Роты поддержки открываются технологиями",
            egui::FontId::proportional(12.0),
            muted(),
        );
    }
    if wide {
        if v.picker {
            picker(ui, ctx, w, draft, modifiers, v, sidebar, acts);
        } else {
            draw_preview(ui, sidebar, preview);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &egui::Context,
    world: &World,
    tag: &str,
    w: &mut Warfare,
    production: &mut ProductionState,
    province: Option<u32>,
    selected: &BTreeSet<u64>,
    v: &mut DesignerView,
    notice: &mut String,
    r: Rect,
) {
    egui_theme::style(ctx, Layout::current().compact);
    let Some(army) = w.countries.get(tag) else {
        return;
    };
    let names: Vec<_> = army.templates.keys().cloned().collect();
    let modifiers = army.modifiers.clone();
    let xp = army.army_xp;
    if v.draft.is_none() {
        if !names.is_empty() {
            v.template_index = v.template_index.min(names.len() - 1);
            v.editing = Some(names[v.template_index].clone());
            v.draft = Some(army.templates[&names[v.template_index]].clone());
            v.new_draft = false;
        } else {
            v.new_draft = true;
            v.editing = None;
            v.draft = Some(DivisionTemplate {
                name: "Новый шаблон".into(),
                icon: "infantry".into(),
                ..Default::default()
            });
        }
    }
    let draft = v.draft.clone().unwrap();
    let preview = w.catalogue.aggregate(&draft, &modifiers, None);
    let mut acts: Vec<Act> = Vec::new();
    let mut name = draft.name.clone();
    show_area(ctx, "egui:designer:frame", r, |ui| {
        let o = ui.cursor().min;
        let full = egui::Rect::from_min_size(o, egui::vec2(r.w, r.h));
        ui.painter().rect_filled(full, 4.0, egui_theme::PANEL);
        ui.painter()
            .rect_stroke(full, 4.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
        let x = o.x;
        let width = r.w;
        let third = (width - 12.0) / 4.0;
        let btn = |i: usize| {
            egui::Rect::from_min_size(
                egui::pos2(x + i as f32 * (third + 4.0), o.y),
                egui::vec2(third, 26.0),
            )
        };
        if button(ui, btn(0), "НОВЫЙ", false, None, "Создать чистый черновик") {
            acts.push(Act::New);
        }
        if button(
            ui,
            btn(1),
            "КОПИЯ",
            false,
            v.editing.is_none().then_some("Сначала сохраните первый шаблон"),
            "Скопировать сохранённый шаблон без затрат XP",
        ) {
            acts.push(Act::Copy);
        }
        if button(ui, btn(2), "ОТКАТ", false, None, "Отменить несохранённые изменения") {
            acts.push(Act::Revert);
        }
        if button(ui, btn(3), "ЗНАЧОК", false, None, "Сменить символ шаблона") {
            acts.push(Act::CycleIcon);
        }
        let mut y = o.y + 32.0;
        if !v.new_draft && !names.is_empty() {
            if button(
                ui,
                egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(25.0, 27.0)),
                "◀",
                false,
                None,
                "Предыдущий шаблон",
            ) {
                acts.push(Act::SelectTemplate((v.template_index + names.len() - 1) % names.len()));
            }
            if button(
                ui,
                egui::Rect::from_min_size(egui::pos2(x + width - 25.0, y), egui::vec2(25.0, 27.0)),
                "▶",
                false,
                None,
                "Следующий шаблон",
            ) {
                acts.push(Act::SelectTemplate((v.template_index + 1) % names.len()));
            }
        }
        template_icon(
            ui,
            ctx,
            &draft.icon,
            egui::Rect::from_min_size(egui::pos2(x + 2.0, y + 3.0), egui::vec2(23.0, 23.0)),
        );
        let name_rect = egui::Rect::from_min_size(
            egui::pos2(x + 30.0, y),
            egui::vec2((width - 60.0).max(1.0), 27.0),
        );
        if v.name_active {
            let resp = ui.allocate_ui_at_rect(name_rect, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .font(egui::FontId::proportional(15.0))
                        .desired_width((name_rect.width() - 4.0).max(1.0)),
                )
            });
            if resp.inner.lost_focus() {
                acts.push(Act::CloseName);
            }
        } else if button(ui, name_rect, &draft.name, false, None, "Нажмите, чтобы переименовать") {
            acts.push(Act::SetName(draft.name.clone()));
        }
        y += 34.0;
        let titles = ["СОСТАВ", "ПАРАМЕТРЫ", "ТЕХНИКА", "МЕСТНОСТЬ"];
        let tab = width / 4.0;
        for (i, title) in titles.iter().enumerate() {
            if button(
                ui,
                egui::Rect::from_min_size(
                    egui::pos2(x + i as f32 * tab, y),
                    egui::vec2(tab - 3.0, 26.0),
                ),
                title,
                v.page == i,
                None,
                "Раздел конструктора",
            ) {
                acts.push(Act::Tab(i));
            }
        }
        y += 32.0;
        let body = egui::Rect::from_min_size(
            egui::pos2(x, y),
            egui::vec2(width, (o.y + r.h - y - 70.0).max(1.0)),
        );
        let total = if v.page == 0 { 580.0 } else { 650.0 };
        egui::ScrollArea::vertical()
            .id_source("egui:designer:body")
            .max_height(body.height())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(body.width());
                let o = ui.cursor().min;
                let content_h = if v.page == 0 && v.picker && body.width() < 615.0 {
                    (w.catalogue.units.len() + 2) as f32 * 38.0 + 35.0
                } else {
                    total
                };
                let content = egui::Rect::from_min_size(
                    o,
                    egui::vec2(body.width(), content_h.max(body.height())),
                );
                ui.allocate_rect(content, egui::Sense::hover());
                if v.page == 0 {
                    composition(ui, ctx, w, &draft, &modifiers, &preview, v, content, &mut acts);
                } else {
                    match &preview {
                        Err(error) => {
                            ui.allocate_ui_at_rect(
                                egui::Rect::from_min_size(content.min, egui::vec2(width, 100.0)),
                                |ui| ui.label(egui::RichText::new(error).size(13.0).color(gold())),
                            );
                        }
                        Ok(d) => {
                            if v.page == 1 {
                                let s = &d.stats;
                                let values = [
                                    ("Организация", s.organization),
                                    ("HP", s.hp),
                                    ("Восстановление / ч", s.recovery),
                                    ("Soft Attack", s.soft_attack),
                                    ("Hard Attack", s.hard_attack),
                                    ("Защита", s.defense),
                                    ("Прорыв", s.breakthrough),
                                    ("Броня", s.armor),
                                    ("Пробитие", s.piercing),
                                    ("Hardness, %", s.hardness * 100.0),
                                    ("Ширина боя", s.width),
                                    ("Инициатива", s.initiative),
                                    ("Разведка", s.recon),
                                    ("Окапывание", s.entrenchment),
                                    ("Скорость, км/ч", s.speed),
                                    ("Снабжение", s.supply),
                                    ("Топливо", s.fuel),
                                    ("Надёжность, %", s.reliability * 100.0),
                                    ("Людские ресурсы", s.manpower),
                                    ("Стоимость IC", d.equipment_cost),
                                    ("Обучение, дней", s.training),
                                    ("Вес", s.weight),
                                    ("ПВО", s.air_attack),
                                ];
                                for (i, (label, value)) in values.iter().enumerate() {
                                    let row = egui::Rect::from_min_size(
                                        content.min + egui::vec2(0.0, i as f32 * 23.0),
                                        egui::vec2(width, 22.0),
                                    );
                                    line(ui, row, label, &format!("{value:.2}"), i % 2 == 1);
                                }
                            } else if v.page == 2 {
                                let mut yy = content.min.y;
                                for (archetype, quantity) in &d.equipment {
                                    let models: Vec<_> = w
                                        .catalogue
                                        .equipment
                                        .values()
                                        .filter(|e| {
                                            e.archetype == *archetype
                                                && w.catalogue.equipment_available(&e.id, &modifiers)
                                        })
                                        .collect();
                                    let preferred = draft
                                        .equipment_preferences
                                        .get(archetype)
                                        .cloned()
                                        .or_else(|| {
                                            w.catalogue
                                                .best_equipment(archetype, &modifiers)
                                                .map(|e| e.id.clone())
                                        });
                                    let label = format!("{}: {:.0}", w.catalogue.label(archetype), quantity);
                                    ui.painter().text(
                                        egui::pos2(content.min.x, yy),
                                        egui::Align2::LEFT_TOP,
                                        truncate(&label, width, 12.0),
                                        egui::FontId::proportional(12.0),
                                        text_color(),
                                    );
                                    yy += 23.0;
                                    let title = preferred
                                        .as_ref()
                                        .map_or("Нет доступной модели", |id| w.catalogue.label(id));
                                    let row = egui::Rect::from_min_size(
                                        egui::pos2(content.min.x, yy),
                                        egui::vec2(width, 28.0),
                                    );
                                    if button(
                                        ui,
                                        row,
                                        title,
                                        false,
                                        models.is_empty().then_some("Нет доступных моделей"),
                                        "Сменить модель техники",
                                    ) && !models.is_empty()
                                    {
                                        let at = preferred
                                            .as_ref()
                                            .and_then(|id| models.iter().position(|e| e.id == *id))
                                            .unwrap_or(0);
                                        acts.push(Act::SetPreference(
                                            archetype.clone(),
                                            models[(at + 1) % models.len()].id.clone(),
                                        ));
                                    }
                                    yy += 36.0;
                                }
                            } else {
                                for (i, (terrain, bonus)) in d.terrain.iter().enumerate() {
                                    let yy = content.min.y + i as f32 * 49.0;
                                    ui.painter().text(
                                        egui::pos2(content.min.x, yy),
                                        egui::Align2::LEFT_TOP,
                                        terrain,
                                        egui::FontId::proportional(13.0),
                                        gold(),
                                    );
                                    ui.painter().text(
                                        egui::pos2(content.min.x, yy + 22.0),
                                        egui::Align2::LEFT_TOP,
                                        format!(
                                            "А {:+.0}%  З {:+.0}%  скорость {:+.0}%  потери {:+.0}%",
                                            bonus.attack * 100.0,
                                            bonus.defense * 100.0,
                                            bonus.movement * 100.0,
                                            bonus.attrition * 100.0
                                        ),
                                        egui::FontId::proportional(11.0),
                                        text_color(),
                                    );
                                }
                            }
                        }
                    }
                }
            });
        let current = v.draft.as_ref().unwrap().clone();
        let saved_and_unchanged = !v.new_draft
            && v.editing.as_deref() == Some(current.name.as_str())
            && w.countries[tag].templates.get(&current.name) == Some(&current);
        let cost = w.template_edit_cost(tag, v.editing.as_deref(), &current);
        let footer = o.y + r.h - 64.0;
        let half = (width - 5.0) / 2.0;
        let title = format!(
            "Сохранить · {} XP",
            cost.as_ref().map_or("?".into(), |c| format!("{c:.0}"))
        );
        let reason = cost.as_ref().err().cloned().or_else(|| {
            cost.as_ref()
                .ok()
                .filter(|c| **c > xp + 1e-9)
                .map(|c| format!("Нужно {c:.0} XP, доступно {xp:.1}"))
        });
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(x, footer), egui::vec2(half, 28.0)),
            &title,
            false,
            reason.as_deref(),
            "Сохранить черновик за армейский опыт",
        ) {
            acts.push(Act::Save);
        }
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(x + half + 5.0, footer), egui::vec2(half, 28.0)),
            "Применить к выбранным",
            false,
            if selected.is_empty() {
                Some("Сначала выделите дивизии")
            } else if !saved_and_unchanged {
                Some("Сначала сохраните изменения шаблона за армейский опыт")
            } else {
                None
            },
            "Назначить сохранённый шаблон выделенным дивизиям",
        ) {
            acts.push(Act::Apply);
        }
        if button(
            ui,
            egui::Rect::from_min_size(egui::pos2(x, footer + 34.0), egui::vec2(width, 27.0)),
            "В очередь подготовки",
            false,
            (!saved_and_unchanged).then_some("Сначала сохраните черновик шаблона"),
            "Добавить новую дивизию в очередь подготовки",
        ) {
            acts.push(Act::Queue);
        }
    });
    if name != draft.name {
        v.draft.as_mut().unwrap().name = name.clone();
    }
    for act in acts {
        match act {
            Act::SetDraft(d) => {
                v.draft = Some(d);
                v.picker = false;
            }
            Act::SetName(n) => {
                v.name_active = true;
                vulkan::platform::show_keyboard(true);
                if let Some(d) = v.draft.as_mut() {
                    d.name = n;
                }
            }
            Act::CloseName => v.name_active = false,
            Act::New => {
                v.draft = Some(DivisionTemplate {
                    name: unique_name(w, tag, "Новый шаблон"),
                    icon: "infantry".into(),
                    ..Default::default()
                });
                v.new_draft = true;
                v.editing = None;
                v.picker = false;
            }
            Act::Copy => {
                if let Some(old) = v.editing.clone() {
                    let name = unique_name(w, tag, &format!("{old} (копия)"));
                    match w.copy_template(tag, &old, &name) {
                        Ok(()) => {
                            v.draft = Some(w.countries[tag].templates[&name].clone());
                            v.editing = Some(name);
                            v.new_draft = false;
                            *notice = "Копия создана без затрат XP".into();
                        }
                        Err(e) => *notice = e,
                    }
                }
            }
            Act::Revert => {
                if let Some(saved) = v
                    .editing
                    .as_ref()
                    .and_then(|id| w.countries[tag].templates.get(id))
                {
                    v.draft = Some(saved.clone());
                    *notice = "Несохранённые изменения отменены".into();
                } else {
                    v.draft = Some(DivisionTemplate {
                        name: v.draft.as_ref().map_or("Новый шаблон".into(), |d| d.name.clone()),
                        icon: "infantry".into(),
                        ..Default::default()
                    });
                    *notice = "Черновик очищен".into();
                }
                v.picker = false;
            }
            Act::CycleIcon => {
                let t = v.draft.as_mut().unwrap();
                t.icon = match t.icon.as_str() {
                    "infantry" => "armor",
                    "armor" => "motorized",
                    "motorized" => "artillery",
                    _ => "infantry",
                }
                .into();
            }
            Act::SelectTemplate(index) => {
                v.template_index = index;
                v.draft = None;
                v.editing = None;
                v.picker = false;
            }
            Act::Tab(page) => {
                v.page = page;
                v.picker = false;
            }
            Act::OpenSlot { col, row, support, regimental } => {
                v.slot = (col, row);
                v.support = support;
                v.regimental = regimental;
                v.picker = true;
            }
            Act::ClosePicker => {
                v.picker = false;
            }
            Act::SetPreference(archetype, id) => {
                v.draft.as_mut().unwrap().equipment_preferences.insert(archetype, id);
            }
            Act::Save => {
                let current = v.draft.as_ref().unwrap().clone();
                match w.save_template(tag, v.editing.as_deref(), current.clone()) {
                    Ok(()) => {
                        let ids: Vec<_> = w
                            .divisions
                            .values()
                            .filter(|d| d.country == tag && d.template == current.name && !d.destroyed)
                            .map(|d| d.id)
                            .collect();
                        for id in ids {
                            w.return_surplus(id, production);
                        }
                        v.editing = Some(current.name.clone());
                        v.new_draft = false;
                        v.template_index = w.countries[tag]
                            .templates
                            .keys()
                            .position(|n| *n == current.name)
                            .unwrap_or(0);
                        *notice = "Шаблон сохранён; оснащение пополняется из запасов страны".into();
                    }
                    Err(e) => *notice = e,
                }
            }
            Act::Apply => {
                let current = v.draft.as_ref().unwrap().clone();
                let ids: Vec<_> = selected.iter().copied().collect();
                *notice = w
                    .apply_template(tag, &ids, &current.name, production)
                    .map_or_else(|e| e, |_| "Шаблон назначен; пополнение со склада".into());
            }
            Act::Queue => {
                let current = v.draft.as_ref().unwrap().clone();
                *notice = province
                    .ok_or_else(|| "Выберите свою провинцию".into())
                    .and_then(|p| w.queue_recruitment(tag, &current.name, p, world, production))
                    .map_or_else(|e| e, |_| "Набор добавлен в очередь подготовки".into());
            }
        }
    }
    // On Android, egui's TextEdit keeps the virtual keyboard alive while active.
    if !v.name_active {
        vulkan::platform::show_keyboard(false);
    }
}
