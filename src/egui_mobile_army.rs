//! Open-source `egui` mobile army inspector and selection command strip.
//! Mirrors the HOI4 army sections (army, armies, commanders, logistics, roster)
//! with touch-friendly rows and imported HOI4 portraits/icons.

use crate::army_projection;
use crate::army_ui::ArmyView;
use crate::egui_common::{gold, icon, muted, progress, show_area, text_color, truncate};
use crate::egui_theme;
use crate::mobile_army_ui::{army_model, MobilePage, MobileView};
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::*;

type Act = Box<dyn FnOnce(&World, &str, &mut Warfare, &mut ArmyView, &mut MobileView)>;

fn nav(page: MobilePage) -> Act {
    Box::new(move |_, _, _, _, m| {
        m.page = page;
        m.scroll = 0.;
    })
}

fn notice(text: impl Into<String>) -> Act {
    let text = text.into();
    Box::new(move |_, _, _, view, _| view.notice = text.clone())
}

fn result(r: Result<(), String>, ok: &'static str) -> Act {
    Box::new(move |_, _, _, view, _| {
        view.notice = match r {
            Ok(()) => ok.into(),
            Err(e) => e,
        };
    })
}

fn row_bg(ui: &mut egui::Ui, r: egui::Rect, active: bool) {
    ui.painter().rect_filled(
        r,
        2.0,
        if active {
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
            if active { gold() } else { egui::Color32::from_rgb(84, 95, 98) },
        ),
    );
}

fn paragraph(ui: &mut egui::Ui, r: egui::Rect, text: &str, size: f32, color: egui::Color32) {
    ui.allocate_ui_at_rect(r, |ui| {
        ui.label(egui::RichText::new(text).size(size).color(color));
    });
}

fn single_line(
    ui: &mut egui::Ui,
    r: egui::Rect,
    text: &str,
    size: f32,
    color: egui::Color32,
) {
    ui.painter().text(
        r.min,
        egui::Align2::LEFT_TOP,
        truncate(text, r.width(), size),
        egui::FontId::proportional(size),
        color,
    );
}

fn portrait_box(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    id: Option<&str>,
    r: egui::Rect,
    color: egui::Color32,
) {
    if id.is_some_and(|id| icon(ui, ctx, "portraits", id, r)) {
        return;
    }
    ui.painter().rect_filled(r, 2.0, egui_theme::BASE);
    ui.painter().rect_stroke(
        r,
        2.0,
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(84, 95, 98)),
    );
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        "ОФ",
        egui::FontId::proportional(14.0),
        color,
    );
}

struct Rows<'a> {
    ui: &'a mut egui::Ui,
    ctx: &'a egui::Context,
    width: f32,
    y: f32,
}

impl Rows<'_> {
    fn rect(&mut self, h: f32) -> egui::Rect {
        let r = egui::Rect::from_min_size(
            egui::pos2(self.ui.cursor().min.x, self.y),
            egui::vec2(self.width, h),
        );
        self.y += h + 6.0;
        r
    }

    fn button(&mut self, text: &str, active: bool, hint: &str) -> bool {
        let r = self.rect(56.0);
        row_bg(self.ui, r, active);
        paragraph(
            self.ui,
            egui::Rect::from_min_size(
                r.min + egui::vec2(9.0, 7.0),
                egui::vec2((r.width() - 18.0).max(1.0), (r.height() - 10.0).max(1.0)),
            ),
            text,
            if r.width() < 95.0 { 13.0 } else { 15.0 },
            if active { gold() } else { text_color() },
        );
        self.ui
            .allocate_rect(r, egui::Sense::click())
            .on_hover_text(hint)
            .clicked()
    }

    fn text(&mut self, text: &str, height: f32, color: egui::Color32) {
        let r = self.rect(height);
        paragraph(self.ui, r, text, 15.0, color);
    }

    fn ratio(&mut self, title: &str, ratio: Option<f64>) {
        let r = self.rect(48.0);
        single_line(
            self.ui,
            egui::Rect::from_min_size(
                r.min + egui::vec2(6.0, 3.0),
                egui::vec2((r.width() - 12.0).max(1.0), 22.0),
            ),
            &format!(
                "{title}: {}",
                ratio.map_or("—".into(), |v| format!("{:.0}%", v * 100.0))
            ),
            14.0,
            text_color(),
        );
        progress(
            self.ui,
            egui::Rect::from_min_size(
                r.min + egui::vec2(6.0, 31.0),
                egui::vec2((r.width() - 12.0).max(1.0), 8.0),
            ),
            ratio.unwrap_or(0.0).clamp(0.0, 1.0) as f32,
            gold(),
        );
    }

    fn header(&mut self, text: &str) {
        self.text(text, 48.0, gold());
    }
}

fn command_picker(view: &mut ArmyView, w: &mut Warfare, tag: &str, id: Option<&str>, marshal: bool) {
    let r = view.selected_army.ok_or_else(|| "Сначала выберите армию".to_owned()).and_then(|army| {
        if marshal {
            w.command
                .own_army(tag, army)?
                .group
                .ok_or_else(|| "Сначала создайте группу армий".to_owned())
                .and_then(|g| w.command.set_marshal(tag, g, id))
        } else {
            w.command.set_general(tag, army, id)
        }
    });
    view.notice = match r {
        Ok(()) => "Командующий назначен".into(),
        Err(e) => e,
    };
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &egui::Context,
    world: &World,
    tag: &str,
    w: &mut Warfare,
    view: &mut ArmyView,
    panel: Rect,
) {
    egui_theme::style(ctx, Layout::current().compact);
    let mut m = std::mem::take(&mut view.mobile);
    if let Some(marshal) = view.commander_picker.take() {
        m.page = MobilePage::Picker(marshal);
        m.scroll = 0.;
    }
    let mut acts: Vec<Act> = Vec::new();
    let page = m.page.clone();
    show_area(ctx, "egui:mobile:frame", panel, |ui| {
        let o = ui.cursor().min;
        let full = egui::Rect::from_min_size(o, egui::vec2(panel.w, panel.h));
        ui.painter().rect_filled(full, 4.0, egui_theme::PANEL);
        ui.painter()
            .rect_stroke(full, 4.0, egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(84, 95, 98)));

        let title = if m.page == MobilePage::Logistics {
            "ТЫЛ И АВИАЦИЯ"
        } else {
            "АРМИЯ И КОМАНДОВАНИЕ"
        };
        single_line(
            ui,
            egui::Rect::from_min_size(o + egui::vec2(12.0, 16.0), egui::vec2((panel.w - 74.0).max(1.0), 30.0)),
            title,
            17.0,
            gold(),
        );
        let close = egui::Rect::from_min_size(o + egui::vec2(panel.w - 54.0, 5.0), egui::vec2(48.0, 48.0));
        row_bg(ui, close, false);
        if ui.allocate_rect(close, egui::Sense::click()).clicked() {
            acts.push(Box::new(|_, _, _, view, _| view.open = false));
        }
        single_line(ui, close, "×", 20.0, text_color());
        paragraph(
            ui,
            egui::Rect::from_min_size(o + egui::vec2(8.0, 51.0), egui::vec2((panel.w - 16.0).max(1.0), 30.0)),
            &view.notice,
            12.0,
            gold(),
        );
        // HOI4 keeps the main sections as a single tab strip above the content.
        let tabs = [
            ("Армия", MobilePage::Army),
            ("Армии", MobilePage::Armies),
            ("Кадры", MobilePage::Picker(false)),
            ("Тыл", MobilePage::Logistics),
            ("Сводка", MobilePage::Roster),
        ];
        let tab_w = (panel.w - 16.0) / tabs.len() as f32;
        for (i, (label, target)) in tabs.iter().enumerate() {
            let r = egui::Rect::from_min_size(
                o + egui::vec2(8.0 + i as f32 * tab_w, 84.0),
                egui::vec2((tab_w - 3.0).max(1.0), 34.0),
            );
            let active = m.page.tab() == i;
            row_bg(ui, r, active);
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                truncate(label, r.width() - 4.0, 13.0),
                egui::FontId::proportional(13.0),
                if active { gold() } else { text_color() },
            );
            if ui.allocate_rect(r, egui::Sense::click()).clicked() {
                acts.push(nav(target.clone()));
            }
        }

        let body = egui::Rect::from_min_size(
            o + egui::vec2(8.0, 122.0),
            egui::vec2((panel.w - 16.0).max(1.0), (panel.h - 184.0).max(1.0)),
        );
        let army = view
            .selected_army
            .filter(|id| w.command.armies.get(id).is_some_and(|a| a.country == tag));
        ui.allocate_ui_at_rect(body, |ui| {
            egui::ScrollArea::vertical()
                .id_source("egui:mobile:body")
                .max_height(body.height())
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(body.width());
                    let mut rows = Rows {
                        ui,
                        ctx,
                        width: body.width(),
                        y: body.min.y,
                    };
                    match &page {
                        MobilePage::Logistics => {
                            use crate::air_warfare::AirMission;
                            let c = w.logistics.countries.get(tag).cloned().unwrap_or_default();
                            rows.text(
                                &format!(
                                    "Топливо {:.0} / {:.0}\nРасход за час {:.1} · конвои {} · грузовики {}",
                                    c.fuel,
                                    c.fuel_capacity,
                                    c.fuel_used_last_hour,
                                    c.convoys,
                                    c.truck_count()
                                ),
                                78.0,
                                text_color(),
                            );
                            rows.text("Снабжение: столица → железная дорога / порт → хаб → дивизия. При разрыве пути расходуются переносимые запасы.", 84.0, muted());
                            if let Some(id) = army {
                                if let Ok(vm) = army_projection::army(w, tag, id, "russian") {
                                    rows.text(
                                        &format!(
                                            "Запас армии: {}\n{}",
                                            vm.supply
                                                .reserve_days
                                                .map_or("—".into(), |d| format!("{d:.1} суток")),
                                            vm.supply.bottleneck_reason.unwrap_or_default()
                                        ),
                                        62.0,
                                        gold(),
                                    );
                                }
                            }
                            let hubs: Vec<_> = w
                                .conditions
                                .iter()
                                .filter(|(p, c)| {
                                    c.supply_node && world.controller_of_province(**p) == Some(tag)
                                })
                                .map(|(&p, _)| p)
                                .collect();
                            for hub in hubs {
                                let motor = w.logistics.motorized_hubs.contains(&hub);
                                if rows.button(
                                    &format!(
                                        "Хаб {hub}: {}",
                                        if motor { "грузовики" } else { "пешая доставка" }
                                    ),
                                    motor,
                                    "Переключить доставку грузовиками для этого хаба",
                                ) {
                                    acts.push(Box::new(move |_, _, w, view, _| {
                                        if motor {
                                            w.logistics.motorized_hubs.remove(&hub);
                                        } else {
                                            w.logistics.motorized_hubs.insert(hub);
                                        }
                                        w.logistics.network_key = None;
                                        view.notice =
                                            "Грузовики резервируются из запаса страны при ходе времени".into();
                                    }));
                                }
                            }
                            let regions: Vec<_> = w.air.regions.keys().copied().collect();
                            let target = m
                                .air_region
                                .filter(|r| regions.contains(r))
                                .or_else(|| {
                                    view.selected.iter().find_map(|id| {
                                        w.divisions
                                            .get(id)
                                            .and_then(|d| w.air.region_at(d.province))
                                    })
                                })
                                .or_else(|| regions.first().copied());
                            m.air_region = target;
                            if rows.button(
                                &format!(
                                    "Регион миссии: {} · следующий",
                                    target.map_or("нет данных".into(), |r| r.to_string())
                                ),
                                false,
                                "Выбрать следующий авиационный регион",
                            ) {
                                if !regions.is_empty() {
                                    let at = target
                                        .and_then(|r| regions.iter().position(|x| *x == r))
                                        .unwrap_or(0);
                                    let next = regions[(at + 1) % regions.len()];
                                    acts.push(Box::new(move |_, _, _, _, m| m.air_region = Some(next)));
                                }
                            }
                            let bases: Vec<_> = w
                                .air
                                .bases
                                .keys()
                                .copied()
                                .filter(|&p| world.controller_of_province(p) == Some(tag))
                                .collect();
                            let base = m
                                .air_base
                                .filter(|p| bases.contains(p))
                                .or_else(|| bases.first().copied());
                            m.air_base = base;
                            if rows.button(
                                &format!(
                                    "Авиабаза: {} · следующая",
                                    base.map_or("нет данных".into(), |p| p.to_string())
                                ),
                                false,
                                "Выбрать следующую авиабазу",
                            ) {
                                if !bases.is_empty() {
                                    let at = base
                                        .and_then(|p| bases.iter().position(|x| *x == p))
                                        .unwrap_or(0);
                                    let next = bases[(at + 1) % bases.len()];
                                    acts.push(Box::new(move |_, _, _, _, m| m.air_base = Some(next)));
                                }
                            }
                            if let Some(p) = base {
                                let models: Vec<_> = w
                                    .catalogue
                                    .equipment
                                    .values()
                                    .filter(|e| {
                                        e.buildable
                                            && !e.modular
                                            && crate::air_warfare::is_aircraft(e)
                                            && w.countries.get(tag).is_some_and(|a| {
                                                w.catalogue.equipment_available(&e.id, &a.modifiers)
                                            })
                                    })
                                    .map(|e| e.id.clone())
                                    .collect();
                                rows.text("Новые авиагруппы получают самолёты из национального запаса при ходе времени. Самолёты не создаются кнопкой.", 78.0, muted());
                                for model in models {
                                    let title = format!("Создать авиагруппу: {model}");
                                    if rows.button(&title, false, "Создать авиагруппу на выбранной базе") {
                                        acts.push(Box::new(move |world, tag, w, view, _| {
                                            let r = w
                                                .air
                                                .create_wing(tag, &model, p, world, &w.catalogue)
                                                .map(|_| ());
                                            view.notice = match r {
                                                Ok(()) => "Авиагруппа создана: ожидает самолёты из запаса".into(),
                                                Err(e) => e,
                                            };
                                        }));
                                    }
                                }
                            }
                            let wings: Vec<_> = w
                                .air
                                .wings
                                .values()
                                .filter(|a| a.country == tag)
                                .cloned()
                                .collect();
                            if wings.is_empty() {
                                rows.text("Авиагрупп нет. Нужны известные модели самолётов, авиабаза и техника в запасе страны.", 90.0, muted());
                            }
                            for a in wings {
                                rows.text(
                                    &format!(
                                        "{} · {} самолётов\nБаза {} · регион {}\nВылетов {} · потери {}",
                                        a.name,
                                        a.planes,
                                        a.base,
                                        a.region.map_or("—".into(), |r| r.to_string()),
                                        a.sorties,
                                        a.losses
                                    ),
                                    82.0,
                                    text_color(),
                                );
                                let mission_label = format!("{} · сменить миссию", a.mission.label());
                                if rows.button(
                                    &mission_label,
                                    a.mission != AirMission::Standby,
                                    "Сменить миссию авиагруппы",
                                ) {
                                    let next = match a.mission {
                                        AirMission::Standby => AirMission::Superiority,
                                        AirMission::Superiority => AirMission::Interception,
                                        AirMission::Interception => AirMission::CloseAirSupport,
                                        AirMission::CloseAirSupport => AirMission::Standby,
                                    };
                                    acts.push(Box::new(move |world, tag, w, view, _| {
                                        let r = w.air.rebase_and_assign(
                                            tag,
                                            a.id,
                                            a.base,
                                            next,
                                            target,
                                            world,
                                            &w.catalogue,
                                        );
                                        view.notice = match r {
                                            Ok(()) => "Миссия назначена".into(),
                                            Err(e) => e,
                                        };
                                    }));
                                }
                                if rows.button(
                                    "Назначить выбранные регион и базу",
                                    false,
                                    "Назначить текущие регион и базу для авиагруппы",
                                ) {
                                    acts.push(Box::new(move |world, tag, w, view, _| {
                                        let r = base
                                            .ok_or_else(|| "Выберите доступную авиабазу".to_owned())
                                            .and_then(|base| {
                                                w.air.rebase_and_assign(
                                                    tag,
                                                    a.id,
                                                    base,
                                                    a.mission,
                                                    target,
                                                    world,
                                                    &w.catalogue,
                                                )
                                            });
                                        view.notice = match r {
                                            Ok(()) => "Регион и база назначены".into(),
                                            Err(e) => e,
                                        };
                                    }));
                                }
                            }
                            if let Some(r) = target
                                .and_then(|id| w.air.results.get(&id))
                                .and_then(|r| r.get(tag))
                            {
                                rows.text(
                                    &format!(
                                        "Последний вылет: час {}\nСамолётов {} · истребители {} · CAS {}\nПотери {} · топливо {:.1}",
                                        r.hour, r.sorties, r.fighters, r.cas, r.losses, r.fuel_used
                                    ),
                                    90.0,
                                    gold(),
                                );
                            }
                        }
                        MobilePage::Armies => {
                            rows.text(
                                "Театры → группы армий → армии. Нажмите армию, чтобы выбрать её дивизии.",
                                62.0,
                                muted(),
                            );
                            if rows.button("+ Создать из выделенных", false, "Создать армию из выделенных дивизий") {
                                let ids = view.selected.iter().copied().collect::<Vec<_>>();
                                match w.create_army(tag, &ids, "") {
                                    Ok(id) => {
                                        acts.push(Box::new(move |_, _, _, view, m| {
                                            view.selected_army = Some(id);
                                            m.page = MobilePage::Army;
                                            m.scroll = 0.;
                                        }));
                                        acts.push(Box::new(move |_, _, w, view, _| {
                                            view.selected = w.command.members(id).collect();
                                        }));
                                    }
                                    Err(e) => acts.push(notice(e)),
                                }
                            }
                            // The touch inspector uses exactly the same hierarchy as desktop:
                            // neither renderer keeps its own army list or duplicate division state.
                            let entries = crate::army_hierarchy_ui::hierarchy_rows(&w.command, tag);
                            let counts = w.command.membership.values().fold(
                                std::collections::BTreeMap::<u64, usize>::new(),
                                |mut counts, id| {
                                    *counts.entry(*id).or_default() += 1;
                                    counts
                                },
                            );
                            for entry in entries {
                                match entry {
                                    crate::army_hierarchy_ui::HierarchyRow::Theater(id) => {
                                        if let Some(t) = w.command.theaters.get(&id) {
                                            rows.text(&format!("ТЕАТР: {}", t.name), 38.0, gold());
                                        }
                                    }
                                    crate::army_hierarchy_ui::HierarchyRow::Group(id) => {
                                        if let Some(g) = w.command.groups.get(&id) {
                                            let marshal = g
                                                .field_marshal
                                                .as_deref()
                                                .and_then(|id| w.command.commanders.get(id))
                                                .map_or("Без фельдмаршала", |c| c.name.as_str());
                                            rows.text(&format!("  {}\n  {}", g.name, marshal), 59.0, text_color());
                                        }
                                    }
                                    crate::army_hierarchy_ui::HierarchyRow::Army(id) => {
                                        let r = rows.rect(68.0);
                                        let a = &w.command.armies[&id];
                                        row_bg(rows.ui, r, Some(id) == army);
                                        rows.ui.painter().rect_filled(
                                            egui::Rect::from_min_size(
                                                r.min + egui::vec2(3.0, 5.0),
                                                egui::vec2(4.0, (r.height() - 10.0).max(1.0)),
                                            ),
                                            0.0,
                                            egui::Color32::from_rgba_unmultiplied(
                                                a.color[0], a.color[1], a.color[2], 255,
                                            ),
                                        );
                                        let portrait = egui::Rect::from_min_size(
                                            r.min + egui::vec2(12.0, 5.0),
                                            egui::vec2(48.0, 57.0),
                                        );
                                        portrait_box(
                                            rows.ui,
                                            rows.ctx,
                                            a.general.as_deref(),
                                            portrait,
                                            muted(),
                                        );
                                        single_line(
                                            rows.ui,
                                            egui::Rect::from_min_size(
                                                r.min + egui::vec2(69.0, 9.0),
                                                egui::vec2((r.width() - 75.0).max(1.0), 24.0),
                                            ),
                                            &format!(
                                                "{} · {} див.",
                                                a.name,
                                                counts.get(&id).copied().unwrap_or(0)
                                            ),
                                            15.0,
                                            gold(),
                                        );
                                        let commander = a
                                            .general
                                            .as_deref()
                                            .and_then(|id| w.command.commanders.get(id))
                                            .map_or("Назначить генерала", |c| c.name.as_str());
                                        single_line(
                                            rows.ui,
                                            egui::Rect::from_min_size(
                                                r.min + egui::vec2(69.0, 39.0),
                                                egui::vec2((r.width() - 75.0).max(1.0), 22.0),
                                            ),
                                            commander,
                                            13.0,
                                            text_color(),
                                        );
                                        if rows
                                            .ui
                                            .allocate_rect(r, egui::Sense::click())
                                            .on_hover_text("Выбрать армию и её дивизии")
                                            .clicked()
                                        {
                                            acts.push(Box::new(move |_, _, w, view, m| {
                                                view.selected_army = Some(id);
                                                view.selected = w.command.members(id).collect();
                                                view.selected_front = None;
                                                view.selected_plan = None;
                                                m.page = MobilePage::Army;
                                                m.scroll = 0.;
                                            }));
                                        }
                                    }
                                }
                            }
                        }
                        MobilePage::Army | MobilePage::Roster => {
                            if rows.button(
                                "Снабжение, топливо и авиация",
                                false,
                                "Открыть тыл и авиацию",
                            ) {
                                acts.push(nav(MobilePage::Logistics));
                            }
                            if let Some(id) = army.and_then(|id| army_model(w, tag, id, &mut m)) {
                                rows.header(&id.name);
                                if page == MobilePage::Roster {
                                    rows.text(
                                        if view.touch_add {
                                            "Мультивыбор: касания добавляют и убирают дивизии."
                                        } else {
                                            "Касание выбирает одну дивизию. Для нескольких включите мультивыбор."
                                        },
                                        66.0,
                                        muted(),
                                    );
                                    // Stable IDs and visible rows only; no per-row stat projection for offscreen units.
                                    let selected = view.selected.clone();
                                    for div_id in &id.division_ids {
                                        let r = rows.rect(64.0);
                                        let d = &w.divisions[div_id];
                                        let is_sel = selected.contains(div_id);
                                        let label = format!(
                                            "{} · {}\nОрг {:.0}% · Состав {:.0}%",
                                            if is_sel { "✓" } else { "□" },
                                            d.name,
                                            d.organization / d.derived.stats.organization.max(1.0) * 100.0,
                                            d.strength() * 100.0
                                        );
                                        row_bg(rows.ui, r, is_sel);
                                        paragraph(
                                            rows.ui,
                                            egui::Rect::from_min_size(
                                                r.min + egui::vec2(9.0, 7.0),
                                                egui::vec2((r.width() - 18.0).max(1.0), (r.height() - 10.0).max(1.0)),
                                            ),
                                            &label,
                                            14.0,
                                            if is_sel { gold() } else { text_color() },
                                        );
                                        let div_id = *div_id;
                                        if rows
                                            .ui
                                            .allocate_rect(r, egui::Sense::click())
                                            .on_hover_text("Выбрать дивизию")
                                            .clicked()
                                        {
                                            acts.push(Box::new(move |_, _, _, view, _| {
                                                if view.touch_add {
                                                    if !view.selected.insert(div_id) {
                                                        view.selected.remove(&div_id);
                                                    }
                                                } else {
                                                    view.selected.clear();
                                                    view.selected.insert(div_id);
                                                }
                                                view.touch_move = false;
                                            }));
                                        }
                                    }
                                } else {
                                    // Commander portrait first, HOI4 keeps it at the top of
                                    // the army inspector so the formation is recognizable.
                                    let header = rows.rect(74.0);
                                    let pic = egui::Rect::from_min_size(
                                        header.min + egui::vec2(4.0, 3.0),
                                        egui::vec2(52.0, 66.0),
                                    );
                                    portrait_box(
                                        rows.ui,
                                        rows.ctx,
                                        id.commander.as_ref().map(|c| c.id.as_str()),
                                        pic,
                                        gold(),
                                    );
                                    single_line(
                                        rows.ui,
                                        egui::Rect::from_min_size(
                                            header.min + egui::vec2(62.0, 8.0),
                                            egui::vec2((header.width() - 66.0).max(1.0), 24.0),
                                        ),
                                        &id.name,
                                        16.0,
                                        gold(),
                                    );
                                    let commander_page = id.commander.as_ref().map_or(
                                        MobilePage::Picker(false),
                                        |c| MobilePage::Commander(c.id.clone()),
                                    );
                                    if rows
                                        .ui
                                        .allocate_rect(header, egui::Sense::click())
                                        .on_hover_text("Командующий армией")
                                        .clicked()
                                    {
                                        acts.push(nav(commander_page.clone()));
                                    }
                                    let title = id.commander.as_ref().map_or(
                                        "Назначить генерала".into(),
                                        |c| format!("Генерал: {} · уровень {}", c.name, c.skill),
                                    );
                                    if rows.button(&title, false, "Открыть карточку командующего") {
                                        acts.push(nav(commander_page));
                                    }
                                    if let Some(group) = w.command.armies[&id.id]
                                        .group
                                        .and_then(|gid| w.command.groups.get(&gid))
                                        .cloned()
                                    {
                                        let marshal = group
                                            .field_marshal
                                            .as_deref()
                                            .and_then(|cid| army_projection::commander(w, cid, "russian"));
                                        let title = marshal.as_ref().map_or(
                                            format!("{} · назначить фельдмаршала", group.name),
                                            |c| format!("{} · {}", group.name, c.name),
                                        );
                                        if rows.button(&title, false, "Командующий группой армий") {
                                            acts.push(nav(marshal.map_or(
                                                MobilePage::Picker(true),
                                                |c| MobilePage::Commander(c.id),
                                            )));
                                        }
                                    } else if rows.button("Создать группу армий", false, "Создать группу армий") {
                                        let army_id = id.id;
                                        acts.push(result(
                                            w.command.create_group(tag, army_id, "").map(|_| ()),
                                            "Группа армий создана",
                                        ));
                                    }
                                    if rows.button(
                                        &format!("Дивизии: {} · открыть состав", id.division_count),
                                        false,
                                        "Открыть список дивизий армии",
                                    ) {
                                        acts.push(nav(MobilePage::Roster));
                                    }
                                    rows.ratio("Организация", id.organization_ratio);
                                    rows.ratio("Прочность", id.strength_ratio);
                                    rows.ratio("Снабжение", id.supply.ratio);
                                    if let Some(reason) = &id.supply.bottleneck_reason {
                                        rows.text(reason, 54.0, muted());
                                    }
                                    rows.text(
                                        &format!(
                                            "Снабжение: {:.2} / {:.2}\nПланов: {} · выполняется: {}",
                                            id.supply.received,
                                            id.supply.requested,
                                            id.plan_ids.len(),
                                            id.executing_plan_ids.len()
                                        ),
                                        58.0,
                                        muted(),
                                    );
                                    rows.ratio("Планирование", id.planning);
                                    let division_ids = id.division_ids.clone();
                                    if rows.button("Выбрать всю армию", false, "Выделить все дивизии армии") {
                                        acts.push(Box::new(move |_, _, _, view, _| {
                                            view.selected = division_ids.iter().copied().collect();
                                            view.touch_move = false;
                                        }));
                                    }
                                    if rows.button(
                                        "Двигать выделенные → выбрать цель на карте",
                                        view.touch_move,
                                        "Отдать приказ на перемещение/атаку",
                                    ) {
                                        acts.push(Box::new(|_, _, _, view, _| {
                                            view.touch_move = true;
                                            view.touch_box = false;
                                            view.open = false;
                                            view.notice =
                                                "ПРИКАЗ: коснитесь провинции. Перетаскивание перемещает карту."
                                                    .into();
                                        }));
                                    }
                                    if rows.button("Стоп: удерживать выделенные", false, "Остановить приказы выделенных дивизий") {
                                        acts.push(Box::new(|world, tag, w, view, _| {
                                            let selected = view.selected.clone();
                                            let r = crate::army_controls::stop_selection(w, world, tag, &selected);
                                            view.notice = r.errors.first().cloned().unwrap_or_else(|| "Дивизии удерживают позиции".into());
                                        }));
                                    }
                                    if rows.button("Вернуть выделенные к плану", false, "Возобновить выполнение планов") {
                                        acts.push(Box::new(|_, tag, w, view, _| {
                                            let ids: Vec<_> = view.selected.iter().copied().collect();
                                            view.notice = match w.resume_plans(tag, &ids) {
                                                Ok(()) => "Дивизии возвращены к плану".into(),
                                                Err(e) => e,
                                            };
                                        }));
                                    }
                                    for (name, tool) in [
                                        ("Создать / изменить фронт", crate::battle_plan_ui::Tool::Front),
                                        ("Линия наступления", crate::battle_plan_ui::Tool::Offensive),
                                        ("Прорыв", crate::battle_plan_ui::Tool::Spearhead),
                                        ("Линия обороны", crate::battle_plan_ui::Tool::Fallback),
                                    ] {
                                        if rows.button(name, false, "Начертить линию на карте") {
                                            acts.push(Box::new(move |_, tag, w, view, _| {
                                                crate::battle_plan_ui::begin_tool(view, w, tag, tool);
                                                view.confirm_drawing = true;
                                            }));
                                        }
                                    }
                                    if rows.button("Группа армий, способности и настройки", false, "Расширенное командование") {
                                        acts.push(Box::new(|_, _, _, view, m| {
                                            m.advanced = true;
                                            view.army_scroll = 0.;
                                        }));
                                    }
                                }
                            } else {
                                rows.text(
                                    "Выделите дивизии на карте и создайте армию. Затем назначьте командующего.",
                                    90.0,
                                    muted(),
                                );
                                if rows.button("Армии / создать армию", false, "Открыть список армий") {
                                    acts.push(nav(MobilePage::Armies));
                                }
                                if rows.button("Посмотреть командующих страны", false, "Открыть кадры") {
                                    acts.push(nav(MobilePage::Picker(false)));
                                }
                            }
                        }
                        MobilePage::Picker(marshal) => {
                            rows.header(if *marshal { "Фельдмаршалы" } else { "Генералы · нажмите для подробностей" });
                            let marshal = *marshal;
                            if army.is_some()
                                && rows.button("Снять командующего", false, "Снять командующего с армии")
                            {
                                acts.push(Box::new(move |_, tag, w, view, _| {
                                    command_picker(view, w, tag, None, marshal);
                                }));
                            }
                            let ids = w
                                .command
                                .commanders
                                .values()
                                .filter(|c| {
                                    c.country == tag
                                        && (!marshal || c.rank == crate::command::Rank::FieldMarshal)
                                })
                                .map(|c| c.id.clone())
                                .collect::<Vec<_>>();
                            if ids.is_empty() {
                                rows.text("В доступных данных нет командующих этой роли.", 70.0, muted());
                            }
                            for cid in ids {
                                let r = rows.rect(64.0);
                                if let Some(c) = army_projection::commander(w, &cid, "russian") {
                                    let label = format!(
                                        "{} · ур. {}\nА{}  З{}  П{}  Л{}",
                                        c.name, c.skill, c.attack, c.defense, c.planning, c.logistics
                                    );
                                    row_bg(rows.ui, r, false);
                                    paragraph(
                                        rows.ui,
                                        egui::Rect::from_min_size(
                                            r.min + egui::vec2(6.0, 5.0),
                                            egui::vec2((r.width() - 12.0).max(1.0), (r.height() - 8.0).max(1.0)),
                                        ),
                                        &label,
                                        14.0,
                                        text_color(),
                                    );
                                    if rows
                                        .ui
                                        .allocate_rect(r, egui::Sense::click())
                                        .on_hover_text("Карточка командующего")
                                        .clicked()
                                    {
                                        acts.push(nav(MobilePage::Commander(cid)));
                                    }
                                }
                            }
                        }
                        MobilePage::Commander(cid) => {
                            if let Some(c) = army_projection::commander(w, cid, "russian").filter(|_| {
                                w.command
                                    .commanders
                                    .get(cid)
                                    .is_some_and(|c| c.country == tag)
                            }) {
                                let portrait = rows.rect(72.0);
                                let pic = egui::Rect::from_min_size(
                                    portrait.min + egui::vec2(6.0, 6.0),
                                    egui::vec2(48.0, 54.0),
                                );
                                portrait_box(rows.ui, rows.ctx, Some(cid), pic, gold());
                                paragraph(
                                    rows.ui,
                                    egui::Rect::from_min_size(
                                        portrait.min + egui::vec2(68.0, 8.0),
                                        egui::vec2((portrait.width() - 74.0).max(1.0), 62.0),
                                    ),
                                    &c.name,
                                    17.0,
                                    gold(),
                                );
                                rows.text(
                                    &format!(
                                        "{} · уровень {}\nОпыт {:.1} · следующий уровень: {}",
                                        if c.rank == crate::command::Rank::FieldMarshal {
                                            "Фельдмаршал"
                                        } else {
                                            "Генерал"
                                        },
                                        c.skill,
                                        c.experience,
                                        c.next_level_xp
                                            .map_or("нет данных".into(), |v| format!("{v:.1}"))
                                    ),
                                    72.0,
                                    text_color(),
                                );
                                rows.text(
                                    &format!(
                                        "Атака: {}    Защита: {}\nПланирование: {}    Логистика: {}",
                                        c.attack, c.defense, c.planning, c.logistics
                                    ),
                                    60.0,
                                    text_color(),
                                );
                                let assignment = w
                                    .command
                                    .armies
                                    .values()
                                    .find(|a| a.general.as_deref() == Some(cid))
                                    .map(|a| a.name.as_str())
                                    .or_else(|| {
                                        w.command
                                            .groups
                                            .values()
                                            .find(|g| g.field_marshal.as_deref() == Some(cid))
                                            .map(|g| g.name.as_str())
                                    })
                                    .unwrap_or("Не назначен");
                                rows.text(&format!("Назначение: {assignment}"), 48.0, muted());
                                if army.is_some()
                                    && rows.button("Назначить на выбранную армию", false, "Назначить генерала")
                                {
                                    let cid = cid.clone();
                                    acts.push(Box::new(move |_, tag, w, view, _| {
                                        command_picker(view, w, tag, Some(&cid), false);
                                    }));
                                }
                                if c.rank == crate::command::Rank::FieldMarshal
                                    && army.is_some()
                                    && rows.button("Назначить на группу армий", false, "Назначить фельдмаршала")
                                {
                                    let cid = cid.clone();
                                    acts.push(Box::new(move |_, tag, w, view, _| {
                                        command_picker(view, w, tag, Some(&cid), true);
                                    }));
                                }
                                if rows.button("Выбрать другого командующего", false, "Открыть список кадров") {
                                    acts.push(nav(MobilePage::Picker(false)));
                                }
                                if c.traits.is_empty() {
                                    rows.text("Черты отсутствуют.", 48.0, muted());
                                }
                                for t in c.traits {
                                    let label = format!(
                                        "{}{}",
                                        t.name,
                                        if t.definition_known { "" } else { " · нет определения" }
                                    );
                                    if rows.button(&label, false, "Подробнее о черте") {
                                        acts.push(nav(MobilePage::Trait(cid.clone(), t.id)));
                                    }
                                }
                                rows.text(
                                    if w.abilities.hq_rules.is_some() {
                                        "HQ доступен через настройки армии."
                                    } else {
                                        "Штаб: подтверждённые правила HQ не импортированы."
                                    },
                                    70.0,
                                    muted(),
                                );
                            } else {
                                rows.text("Командующий недоступен этой стране.", 64.0, muted());
                            }
                        }
                        MobilePage::Trait(commander, trait_id) => {
                            if let Some(c) = army_projection::commander(w, commander, "russian").filter(|_| {
                                w.command
                                    .commanders
                                    .get(commander)
                                    .is_some_and(|c| c.country == tag)
                            }) {
                                if let Some(t) = c.traits.iter().find(|t| &t.id == trait_id) {
                                    rows.header(&t.name);
                                    let description = if !t.definition_known {
                                        "Определение черты отсутствует. Неизвестный ID сохранён, бонусы не выдумываются."
                                    } else if t.description.is_empty()
                                        || t.description == format!("{}_desc", t.id)
                                    {
                                        "Описание черты не переведено."
                                    } else {
                                        &t.description
                                    };
                                    rows.text(description, 110.0, text_color());
                                }
                            }
                        }
                    }
                    rows.y
                });
        });

        let footer = egui::Rect::from_min_size(
            o + egui::vec2(6.0, panel.h - 56.0),
            egui::vec2((panel.w - 12.0).max(1.0), 50.0),
        );
        let cw = (footer.width() - 12.0) / 3.0;
        let back_label = if page == MobilePage::Army { "Армии" } else { "Назад" };
        let back = egui::Rect::from_min_size(footer.min, egui::vec2(cw, 48.0));
        row_bg(ui, back, false);
        ui.painter().text(
            back.center(),
            egui::Align2::CENTER_CENTER,
            back_label,
            egui::FontId::proportional(14.0),
            text_color(),
        );
        if ui.allocate_rect(back, egui::Sense::click()).clicked() {
            let back = match &page {
                MobilePage::Army => MobilePage::Armies,
                MobilePage::Trait(id, _) => MobilePage::Commander(id.clone()),
                MobilePage::Commander(_) => MobilePage::Picker(false),
                _ => MobilePage::Army,
            };
            acts.push(nav(back));
        }
        let multi = egui::Rect::from_min_size(
            footer.min + egui::vec2(cw + 6.0, 0.0),
            egui::vec2(cw, 48.0),
        );
        row_bg(ui, multi, view.touch_add);
        ui.painter().text(
            multi.center(),
            egui::Align2::CENTER_CENTER,
            "Несколько",
            egui::FontId::proportional(14.0),
            if view.touch_add { gold() } else { text_color() },
        );
        if ui.allocate_rect(multi, egui::Sense::click()).clicked() {
            acts.push(Box::new(|_, _, _, view, _| {
                view.touch_add = !view.touch_add;
                view.touch_move = false;
            }));
        }
        let to_map = egui::Rect::from_min_size(
            footer.min + egui::vec2(2.0 * (cw + 6.0), 0.0),
            egui::vec2(cw, 48.0),
        );
        row_bg(ui, to_map, false);
        ui.painter().text(
            to_map.center(),
            egui::Align2::CENTER_CENTER,
            "К карте",
            egui::FontId::proportional(14.0),
            text_color(),
        );
        if ui.allocate_rect(to_map, egui::Sense::click()).clicked() {
            acts.push(Box::new(|_, _, _, view, _| view.open = false));
        }
    });
    for act in acts {
        act(world, tag, w, view, &mut m);
    }
    view.mobile = m;
}

pub fn selection(
    ctx: &egui::Context,
    world: &World,
    tag: &str,
    w: &mut Warfare,
    view: &mut ArmyView,
    panel: Rect,
) {
    egui_theme::style(ctx, Layout::current().compact);
    show_area(ctx, "egui:mobile:selection", panel, |ui| {
        let o = ui.cursor().min;
        let full = egui::Rect::from_min_size(o, egui::vec2(panel.w, panel.h));
        ui.painter().rect_filled(full, 4.0, egui_theme::PANEL);
        ui.painter().rect_stroke(
            full,
            4.0,
            egui::Stroke::new(1.0_f32, gold()),
        );
        single_line(
            ui,
            egui::Rect::from_min_size(
                o + egui::vec2(8.0, 8.0),
                egui::vec2((panel.w - 74.0).max(1.0), 28.0),
            ),
            &format!(
                "Выбрано: {} · {}",
                view.selected.len(),
                if view.touch_move {
                    "ПРИКАЗ"
                } else if view.touch_box {
                    "РАМКА"
                } else if view.touch_add {
                    "МУЛЬТИВЫБОР"
                } else {
                    "ВЫБОР"
                }
            ),
            14.0,
            gold(),
        );
        let close = egui::Rect::from_min_size(
            o + egui::vec2(panel.w - 54.0, 5.0),
            egui::vec2(48.0, 48.0),
        );
        row_bg(ui, close, false);
        if ui.allocate_rect(close, egui::Sense::click()).clicked() {
            view.selected.clear();
            view.selected_army = None;
            view.selected_front = None;
            view.selected_plan = None;
            view.selected_order = None;
            view.touch_move = false;
            view.touch_box = false;
            view.cancel_tool();
        }
        single_line(ui, close, "×", 20.0, text_color());
        paragraph(
            ui,
            egui::Rect::from_min_size(
                o + egui::vec2(8.0, 38.0),
                egui::vec2((panel.w - 16.0).max(1.0), 42.0),
            ),
            if view.touch_move {
                "Коснитесь провинции. Перетаскивание двигает карту."
            } else if view.touch_box {
                "Протяните рамку по карте. Для перемещения карты выключите рамку."
            } else {
                "Касание выбирает дивизию. Перетаскивание двигает карту."
            },
            12.0,
            muted(),
        );
        let bar = egui::Rect::from_min_size(
            o + egui::vec2(5.0, 84.0),
            egui::vec2((panel.w - 10.0).max(1.0), (panel.h - 90.0).max(1.0)),
        );
        crate::egui_army::command_bar(ui, ctx, world, tag, w, view, bar);
    });
}
