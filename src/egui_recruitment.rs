//! Open-source `egui` recruitment and deployment selection.

use crate::army_ui::ArmyView;
use crate::egui_common::{gold, muted, progress, show_area, text_color, truncate};
use crate::egui_theme;
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::*;

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &egui::Context,
    world: &World,
    tag: &str,
    w: &mut Warfare,
    production: &mut crate::production::ProductionState,
    province: Option<u32>,
    view: &mut ArmyView,
    r: Rect,
) {
    egui_theme::style(ctx, Layout::current().compact);
    show_area(ctx, "egui:army:recruitment", r, |ui| {
        let o = ui.cursor().min;
        let x = o.x;
        let width = r.w;
        let selected = province.filter(|p| world.controller_of_province(*p) == Some(tag));
        if let Some(p) = selected {
            view.deployment_province = Some(p);
        }
        let location = view
            .deployment_province
            .filter(|p| world.controller_of_province(*p) == Some(tag));
        let hint = location
            .map_or_else(|| "Нажмите свою провинцию на карте".to_owned(), |p| {
                format!("Развёртывание: провинция {p}")
            });
        ui.painter().text(
            o + egui::vec2(x, 0.0),
            egui::Align2::LEFT_TOP,
            truncate(&hint, width, 13.0),
            egui::FontId::proportional(13.0),
            gold(),
        );
        let row = egui::Rect::from_min_size(o, egui::vec2(width, 24.0));
        let resp = ui.allocate_rect(row, egui::Sense::click());
        if resp.on_hover_text("Место развёртывания\nНажмите строку, затем свою провинцию на карте").clicked() {
            view.deployment_pick = true;
            view.open = false;
            view.selected.clear();
            view.notice = "Выберите свою провинцию на карте для развёртывания".into();
            return;
        }
        crate::egui_panel::section(ui, "ШАБЛОНЫ · ПОДГОТОВИТЬ НОВУЮ ДИВИЗИЯ", width);
        let names: Vec<_> = w
            .countries
            .get(tag)
            .map(|a| a.templates.keys().cloned().collect())
            .unwrap_or_default();
        if names.is_empty() {
            ui.painter().text(
                o + egui::vec2(x, 26.0),
                egui::Align2::LEFT_TOP,
                "Нет импортированных шаблонов",
                egui::FontId::proportional(12.0),
                muted(),
            );
            return;
        }
        view.recruit_template = view.recruit_template.min(names.len() - 1);
        let y = o.y + 28.0;
        for (i, label) in ["◀", "▶"].into_iter().enumerate() {
            let r = egui::Rect::from_min_size(
                if i == 0 {
                    egui::pos2(x, y)
                } else {
                    egui::pos2(x + width - 30.0, y)
                },
                egui::vec2(30.0, 28.0),
            );
            if ui
                .allocate_rect(r, egui::Sense::click())
                .on_hover_text(if i == 0 { "Предыдущий шаблон" } else { "Следующий шаблон" })
                .clicked()
            {
                view.recruit_template = if i == 0 {
                    (view.recruit_template + names.len() - 1) % names.len()
                } else {
                    (view.recruit_template + 1) % names.len()
                };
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
        let name = &names[view.recruit_template];
        ui.painter().text(
            egui::pos2(x + 35.0, y + 3.0),
            egui::Align2::LEFT_TOP,
            truncate(name, (width - 70.0).max(10.0), 14.0),
            egui::FontId::proportional(14.0),
            text_color(),
        );
        let stats = w
            .catalogue
            .aggregate(&w.countries[tag].templates[name], &w.countries[tag].modifiers, None);
        if let Ok(t) = stats {
            ui.painter().text(
                egui::pos2(x, y + 32.0),
                egui::Align2::LEFT_TOP,
                truncate(
                    &format!("{:.0} чел. · {:.0} дней · ширина {:.0}", t.stats.manpower, t.stats.training, t.stats.width),
                    width,
                    12.0,
                ),
                egui::FontId::proportional(12.0),
                text_color(),
            );
        }
        let btn_y = y + 34.0;
        let half = (width - 6.0) / 2.0;
        let prepare = egui::Rect::from_min_size(egui::pos2(x, btn_y), egui::vec2(half, 30.0));
        if ui
            .allocate_rect(prepare, egui::Sense::click())
            .on_hover_text("Добавить +1 подготовки")
            .clicked()
        {
            view.notice = location
                .ok_or_else(|| "Сначала выберите свою провинцию на карте".to_owned())
                .and_then(|p| w.queue_recruitment(tag, name, p, world, production))
                .map_or_else(
                    |e| e,
                    |_| "Набор добавлен: люди зарезервированы, техника поступает со склада".into(),
                );
        }
        ui.painter().rect_filled(prepare, 2.0, egui_theme::ROW);
        ui.painter().text(
            prepare.center(),
            egui::Align2::CENTER_CENTER,
            "Подготовить +1",
            egui::FontId::proportional(if Layout::current().compact { 11.0 } else { 12.0 }),
            gold(),
        );
        let change = egui::Rect::from_min_size(
            egui::pos2(x + half + 6.0, btn_y),
            egui::vec2(half, 30.0),
        );
        if ui.allocate_rect(change, egui::Sense::click()).clicked() {
            view.show_template(view.recruit_template);
            return;
        }
        ui.painter().rect_filled(change, 2.0, egui_theme::ROW);
        ui.painter().text(
            change.center(),
            egui::Align2::CENTER_CENTER,
            "Изменить шаблон",
            egui::FontId::proportional(if Layout::current().compact { 11.0 } else { 12.0 }),
            text_color(),
        );
        crate::egui_panel::section(ui, "ОЧЕРЕДЬ ПОДГОТОВКИ", width);
        let list_y = btn_y + 46.0;
        let list_h = (r.bottom() - list_y).max(0.0);
        let jobs: Vec<_> = w
            .recruitment
            .values()
            .filter(|j| j.country == tag)
            .map(|j| j.id)
            .collect();
        if jobs.is_empty() {
            ui.painter().text(
                egui::pos2(x, list_y),
                egui::Align2::LEFT_TOP,
                "Выберите шаблон и нажмите «Подготовить +1». Подготовка идёт по игровым часам после получения оснащения. Готовая дивизия появится в выбранной провинции.",
                egui::FontId::proportional(12.0),
                muted(),
            );
            return;
        }
        let rows = (list_h / 88.0).floor().max(1.0) as usize;
        let max = jobs.len().saturating_sub(rows.max(1));
        view.recruit_scroll = view.recruit_scroll.min(max);
        egui::ScrollArea::vertical()
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(width - 4.0);
                for (slot, id) in jobs.iter().skip(view.recruit_scroll).take(rows).enumerate() {
                    let job = w.recruitment[id].clone();
                    let supply = w.recruitment_equipment_fraction(&job);
                    let ro = ui.cursor().min;
                    let row = egui::Rect::from_min_size(
                        ro,
                        egui::vec2(width - 4.0, 83.0),
                    );
                    ui.painter().rect_filled(
                        row,
                        2.0,
                        if slot % 2 == 1 {
                            egui::Color32::from_rgb(33, 39, 41)
                        } else {
                            egui_theme::BASE
                        },
                    );
                    ui.painter().text(
                        ro + egui::vec2(5.0, 4.0),
                        egui::Align2::LEFT_TOP,
                        truncate(&format!("{} · P{}", job.template.name, job.province), row.width() - 40.0, 13.0),
                        egui::FontId::proportional(13.0),
                        text_color(),
                    );
                    let cancel = egui::Rect::from_min_size(
                        ro + egui::vec2(row.width() - 29.0, 4.0),
                        egui::vec2(25.0, 23.0),
                    );
                    if ui.allocate_rect(cancel, egui::Sense::click()).clicked() {
                        view.notice = w
                            .cancel_recruitment(tag, *id, production)
                            .map_or_else(|e| e, |_| "Набор отменён, люди и техника возвращены".into());
                    }
                    progress(
                        ui,
                        egui::Rect::from_min_size(
                            ro + egui::vec2(5.0, 32.0),
                            egui::vec2(row.width() - 10.0, 7.0),
                        ),
                        (job.training_hours / job.required_hours) as f32,
                        gold(),
                    );
                    ui.painter().text(
                        ro + egui::vec2(5.0, 43.0),
                        egui::Align2::LEFT_TOP,
                        truncate(
                            &format!("Подготовка {:.0}% · Техника {:.0}%", job.training_hours / job.required_hours * 100.0, supply * 100.0),
                            row.width() - 10.0,
                            11.0,
                        ),
                        egui::FontId::proportional(11.0),
                        gold(),
                    );
                    let state = if world.controller_of_province(job.province) != Some(tag) {
                        "Провинция потеряна · выберите другую"
                    } else if supply < 1.0 {
                        "Ожидает оснащение · производство → склад"
                    } else {
                        "Обучение · развёртывание автоматически"
                    };
                    let early_ready = job.training_hours / job.required_hours >= 0.2 && supply >= 0.2;
                    ui.painter().text(
                        ro + egui::vec2(5.0, 63.0),
                        egui::Align2::LEFT_TOP,
                        truncate(&state, row.width() - if early_ready { 70.0 } else { 10.0 }, 10.0),
                        egui::FontId::proportional(10.0),
                        muted(),
                    );
                    if early_ready {
                        let early = egui::Rect::from_min_size(
                            ro + egui::vec2(row.width() - 58.0, 60.0),
                            egui::vec2(53.0, 20.0),
                        );
                        if ui.allocate_rect(early, egui::Sense::click()).clicked() {
                            view.notice = w
                                .deploy_recruitment_early(tag, *id, world)
                                .map_or_else(|err| err, |_| "Дивизия досрочно развёрнута".into());
                        }
                        ui.painter().rect_filled(early, 2.0, egui_theme::ROW);
                        ui.painter().text(
                            early.center(),
                            egui::Align2::CENTER_CENTER,
                            "Рано",
                            egui::FontId::proportional(11.0),
                            gold(),
                        );
                    }
                    if let Some(p) = location.filter(|p| *p != job.province) {
                        let change = egui::Rect::from_min_size(
                            ro + egui::vec2(0.0, row.height() - 6.0),
                            egui::vec2(row.width(), 6.0),
                        );
                        let resp = ui.allocate_rect(change, egui::Sense::click());
                        let clicked = resp.clicked();
                        let _ = resp.clone().on_hover_text(format!("Изменить место развёртывания · провинция {p}"));
                        if clicked {
                            view.notice = w
                                .change_deployment(tag, *id, p, world)
                                .map_or_else(|e| e, |_| "Место развёртывания изменено".into());
                        }
                    }
                    ui.add_space(4.0);
                }
            });
    });
}
