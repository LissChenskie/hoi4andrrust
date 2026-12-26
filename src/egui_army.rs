//! Open-source `egui` army window, selection inspector and battle log.
//! All orders go through the campaign model; imported HOI4 division,
//! commander and equipment art is used when present.

use crate::army_ui::{self, ArmyView, Page};
use crate::egui_common::{
    color, gold, green, icon, muted, progress, show_area, text_color, truncate,
    window_frame,
};
use crate::egui_theme;
use crate::hoi_ui;
use crate::production::{ProductionRules, ProductionState};
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::*;

#[derive(Clone, Copy)]
enum BarAction {
    Select,
    Frame,
    Attack,
    Defend,
    Blitz,
    Strategic,
    Stop,
    Army,
}

const BAR_TILES: [(&str, &str, BarAction, &str); 8] = [
    ("Выбор", "selection", BarAction::Select, "Касание выбирает дивизию; повтор добавляет ещё одну"),
    ("Рамка", "area_defense", BarAction::Frame, "Протяните рамку, чтобы выделить несколько дивизий"),
    ("Атака", "attack", BarAction::Attack, "Выберите провинцию атаки на карте"),
    ("Оборона", "defend", BarAction::Defend, "Нарисуйте линию обороны"),
    ("Прорыв", "blitz", BarAction::Blitz, "Нарисуйте направление прорыва"),
    ("Переброска", "strategic", BarAction::Strategic, "Выберите провинцию стратегической переброски"),
    ("Стоп", "stop", BarAction::Stop, "Остановить приказы выделенных дивизий"),
    ("Армия", "tab", BarAction::Army, "Открыть панель армии и командующего"),
];

fn bar_active(tile: BarAction, view: &ArmyView) -> bool {
    match tile {
        BarAction::Select => view.touch_add,
        BarAction::Frame => view.touch_box,
        BarAction::Attack => view.touch_move && !view.strategic && !view.support_attack,
        BarAction::Strategic => view.strategic && view.touch_move,
        BarAction::Army => view.open,
        _ => false,
    }
}

fn bar_apply(
    action: BarAction,
    world: &World,
    tag: &str,
    w: &mut Warfare,
    view: &mut ArmyView,
) {
    use crate::battle_plan_ui::Tool;
    match action {
        BarAction::Select => {
            view.touch_add = !view.touch_add;
            view.touch_move = false;
            view.touch_box = false;
            view.notice = "Выбор дивизий".into();
        }
        BarAction::Frame => {
            view.touch_box = !view.touch_box;
            view.touch_move = false;
            view.notice = "Выделение рамкой".into();
        }
        BarAction::Attack => {
            view.touch_move = true;
            view.strategic = false;
            view.support_attack = false;
            view.touch_box = false;
            view.notice = "Атака: выберите провинцию на карте".into();
        }
        BarAction::Defend => crate::battle_plan_ui::begin_tool(view, w, tag, Tool::Fallback),
        BarAction::Blitz => crate::battle_plan_ui::begin_tool(view, w, tag, Tool::Spearhead),
        BarAction::Strategic => {
            view.strategic = true;
            view.touch_move = true;
            view.touch_box = false;
            view.notice = "Переброска: выберите провинцию на карте".into();
        }
        BarAction::Stop => {
            view.notice =
                crate::army_controls::stop_selection(w, world, tag, &view.selected).message();
        }
        BarAction::Army => {
            if view.selected_army.is_none() && !view.selected.is_empty() {
                let ids: Vec<_> = view.selected.iter().copied().collect();
                match w.create_army(tag, &ids, "") {
                    Ok(id) => view.selected_army = Some(id),
                    Err(error) => view.notice = error,
                }
            }
            view.show_command(false);
        }
    }
}

pub(crate) fn command_bar(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    world: &World,
    tag: &str,
    w: &mut Warfare,
    view: &mut ArmyView,
    rect: egui::Rect,
) {
    if rect.width() <= 8.0 || rect.height() <= 8.0 {
        return;
    }
    let o = rect.min;
    let gap = 4.0;
    let cell_w = (rect.width() - gap * 3.0) / 4.0;
    let cell_h = (rect.height() - gap) / 2.0;
    let mut pressed: Option<BarAction> = None;
    for (i, (title, key, action, hint)) in BAR_TILES.iter().copied().enumerate() {
        let r = egui::Rect::from_min_size(
            o + egui::vec2((i % 4) as f32 * (cell_w + gap), (i / 4) as f32 * (cell_h + gap)),
            egui::vec2(cell_w, cell_h),
        );
        let on = bar_active(action, view);
        let resp = ui.allocate_rect(r, egui::Sense::click());
        ui.painter().rect_filled(
            r,
            2.0,
            if on {
                egui::Color32::from_rgb(97, 79, 51)
            } else {
                egui_theme::ROW
            },
        );
        ui.painter().rect_stroke(
            r,
            2.0,
            egui::Stroke::new(
                if on { 2.0_f32 } else { 1.0_f32 },
                if on { gold() } else { color(hoi_ui::EDGE) },
            ),
        );
        let image = egui::Rect::from_min_size(
            r.min + egui::vec2(4.0, 3.0),
            egui::vec2((r.width() - 8.0).max(1.0), (r.height() - 17.0).max(1.0)),
        );
        if !icon(ui, ctx, "army", key, image) {
            ui.painter().text(
                image.center(),
                egui::Align2::CENTER_CENTER,
                title,
                egui::FontId::proportional(10.0),
                if on { gold() } else { muted() },
            );
        }
        ui.painter().text(
            r.min + egui::vec2(2.0, r.height() - 14.0),
            egui::Align2::LEFT_TOP,
            truncate(title, r.width() - 4.0, 10.0),
            egui::FontId::proportional(10.0),
            if on { gold() } else { text_color() },
        );
        if resp.on_hover_text(format!("{title}\n{hint}")).clicked() {
            pressed = Some(action);
        }
    }
    if let Some(action) = pressed {
        bar_apply(action, world, tag, w, view);
    }
}

fn order_name(d: &crate::military_model::DivisionOrder) -> &'static str {
    match d {
        crate::military_model::DivisionOrder::Hold => "ОБОРОНА",
        crate::military_model::DivisionOrder::Move { .. } => "ДВИЖЕНИЕ",
        crate::military_model::DivisionOrder::Attack { .. } => "АТАКА",
        crate::military_model::DivisionOrder::SupportAttack { .. } => "ПОДДЕРЖКА АТАКИ",
        crate::military_model::DivisionOrder::Retreat { .. } => "ОТСТУПЛЕНИЕ",
        crate::military_model::DivisionOrder::StrategicRedeployment { .. } => "ПЕРЕБРОСКА",
        crate::military_model::DivisionOrder::Train { .. } => "УЧЕНИЯ",
    }
}

fn result<T>(view: &mut ArmyView, value: Result<T, String>, ok: &str) {
    view.notice = match value {
        Ok(_) => ok.into(),
        Err(e) => e,
    };
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &egui::Context,
    world: &World,
    tag: Option<&str>,
    w: &mut Warfare,
    production: &mut ProductionState,
    production_rules: &ProductionRules,
    selected_province: Option<u32>,
    view: &mut ArmyView,
) {
    if !view.open {
        return;
    }
    egui_theme::style(ctx, Layout::current().compact);
    let a = army_ui::bounds(view);
    if view.page == Page::Command && !view.mobile.advanced {
        if let Some(tag) = tag {
            crate::egui_mobile_army::draw(ctx, world, tag, w, view, a);
        }
        return;
    }
    let compact = Layout::current().compact;
    let mut close = false;
    let title = if matches!(view.page, Page::Recruitment | Page::Templates) {
        "НАБОР И РАЗВЁРТЫВАНИЕ"
    } else {
        "СУХОПУТНЫЕ ВОЙСКА"
    };
    show_area(ctx, "egui:army:frame", a, |ui| {
        window_frame(ui, a, title, &mut close);
    });
    if close {
        view.close();
        return;
    }
    let Some(tag) = tag else {
        return;
    };
    view.selected.retain(|id| {
        w.divisions
            .get(id)
            .is_some_and(|d| d.country == tag && !d.destroyed)
    });
    let x = a.x + 10.0;
    let width = a.w - 20.0;
    let mut y = a.y + 51.0;
    let recruitment = matches!(view.page, Page::Recruitment | Page::Templates);
    let tabs: &[(Page, &str)] = if recruitment {
        &[
            (Page::Recruitment, "НАБОР И РАЗВЁРТЫВАНИЕ"),
            (Page::Templates, "КОНСТРУКТОР ШАБЛОНОВ"),
        ]
    } else {
        &[
            (Page::Divisions, "ДИВИЗИИ"),
            (Page::Command, "КОМАНДОВАНИЕ"),
            (Page::BattleDetails, "БОИ"),
            (Page::Equipment, "ТЕХНИКА"),
            (Page::Data, "ДАННЫЕ"),
        ]
    };
    show_area(ctx, "egui:army:tabs", Rect::new(x, y - 15.0, width, 29.0), |ui| {
        let o = ui.cursor().min;
        let tabw = width / tabs.len() as f32;
        for (i, &(p, label)) in tabs.iter().enumerate() {
            let r = egui::Rect::from_min_size(
                o + egui::vec2(i as f32 * tabw, 0.0),
                egui::vec2(tabw - 3.0, 29.0),
            );
            let selected = view.page == p;
            let resp = ui.allocate_rect(r, egui::Sense::click());
            ui.painter().rect_filled(
                r,
                2.0,
                if selected {
                    egui::Color32::from_rgb(97, 79, 51)
                } else {
                    egui_theme::ROW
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
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                truncate(label, r.width() - 4.0, if compact { 10.0 } else { 11.5 }),
                egui::FontId::proportional(if compact { 10.0 } else { 11.5 }),
                if selected { gold() } else { text_color() },
            );
            if resp.clicked() {
                view.page = p;
                if p == Page::Command {
                    view.mobile.advanced = false;
                }
                view.scroll = 0;
            }
        }
    });
    y += 37.0;
    let (men, xp) = w
        .countries
        .get(tag)
        .map(|c| (c.manpower_pool, c.army_xp))
        .unwrap_or_default();
    let content = Rect::new(x, y + 25.0, width, (a.bottom() - 47.0 - y - 25.0).max(1.0));
    show_area(ctx, "egui:army:stats", Rect::new(x, y, width, 25.0), |ui| {
        let o = ui.cursor().min;
        ui.painter().text(
            o + egui::vec2(2.0, 4.0),
            egui::Align2::LEFT_TOP,
            truncate(
                &format!("Резерв {men} · Опыт {xp:.1} · Выбрано {}", view.selected.len()),
                width - 4.0,
                12.0,
            ),
            egui::FontId::proportional(12.0),
            gold(),
        );
    });
    let content_y = content.y;
    let bottom = content.bottom();
    match view.page {
        Page::Recruitment => {
            crate::egui_recruitment::draw(ctx, world, tag, w, production, selected_province, view, content);
        }
        Page::Templates => {
            crate::egui_division_designer::draw(
                ctx,
                world,
                tag,
                w,
                production,
                selected_province,
                &view.selected,
                &mut view.designer,
                &mut view.notice,
                content,
            );
        }
        Page::Command => {
            crate::egui_army_command::draw(
                ctx,
                tag,
                w,
                view,
                content,
                world,
                production,
                selected_province,
            );
        }
        Page::BattleDetails => crate::egui_battle::draw(ctx, tag, w, view, content),
        Page::Divisions => {
            draw_divisions(ctx, world, tag, w, production, selected_province, view, x, content_y, width, bottom, compact);
        }
        Page::Equipment => draw_equipment(ctx, tag, w, production, production_rules, view, x, content_y, width, compact),
        Page::Battles => draw_battle_log(ctx, w, view, x, content_y, width, bottom),
        Page::Data => draw_data(ctx, tag, w, view, x, content_y, width, bottom),
    }
    show_area(ctx, "egui:army:notice", Rect::new(x, a.bottom() - 22.0, width, 20.0), |ui| {
        let o = ui.cursor().min;
        ui.painter().text(
            o + egui::vec2(2.0, 3.0),
            egui::Align2::LEFT_TOP,
            truncate(&view.notice, width - 4.0, 11.0),
            egui::FontId::proportional(11.0),
            gold(),
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_divisions(
    ctx: &egui::Context,
    world: &World,
    tag: &str,
    w: &mut Warfare,
    production: &mut ProductionState,
    selected_province: Option<u32>,
    view: &mut ArmyView,
    x: f32,
    y: f32,
    width: f32,
    bottom: f32,
    compact: bool,
) {
    show_area(
        ctx,
        "egui:army:divisions",
        Rect::new(x, y, width, (bottom - y).max(1.0)),
        |ui| {
            let o = ui.cursor().min;
            let count = w
                .divisions
                .values()
                .filter(|d| d.country == tag && !d.destroyed)
                .count();
            let expected = w.countries.get(tag).map_or(0, |a| a.history_expected);
            let headline = if count == 0
                && w.countries
                    .get(tag)
                    .is_some_and(|a| !a.history_errors.is_empty())
            {
                "Ошибка загрузки армии · см. вкладку «Данные»".to_owned()
            } else {
                format!("Дивизии {count} / стартовый состав {expected} · ПКМ: приказ")
            };
            ui.painter().text(
                o + egui::vec2(2.0, 2.0),
                egui::Align2::LEFT_TOP,
                truncate(&headline, width - 4.0, 11.0),
                egui::FontId::proportional(11.0),
                text_color(),
            );
            let mut cy = o.y + 22.0;
            let bw = (width - 9.0) / 4.0;
            let buttons = [
                ("СНЯТЬ", false, 0usize),
                ("СТОП", false, 1),
                ("ПЕРЕБРОСКА", view.strategic, 2),
                ("РАСФОРМ.", false, 3),
            ];
            for (label, active, i) in buttons {
                let r = egui::Rect::from_min_size(
                    egui::pos2(o.x + i as f32 * (bw + 3.0), cy),
                    egui::vec2(bw, 28.0),
                );
                let resp = ui.allocate_rect(r, egui::Sense::click());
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
                        1.0_f32,
                        if active { gold() } else { color(hoi_ui::EDGE) },
                    ),
                );
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    truncate(label, r.width() - 4.0, 11.0),
                    egui::FontId::proportional(11.0),
                    if active { gold() } else { text_color() },
                );
                if resp.clicked() {
                    match i {
                        0 => view.selected.clear(),
                        1 => {
                            for id in view.selected.clone() {
                                result(view, w.stop(tag, id, world), "Приказы остановлены");
                            }
                        }
                        2 => view.strategic = !view.strategic,
                        _ => {
                            for id in view.selected.clone() {
                                result(view, w.disband(tag, id, production), "Дивизия расформирована");
                            }
                        }
                    }
                }
            }
            cy += 36.0;
            for (i, (label, active)) in [
                ("Добавлять к выделению", view.touch_add),
                ("Выделение рамкой", view.touch_box),
            ]
            .into_iter()
            .enumerate()
            {
                let hw = (width - 5.0) / 2.0;
                let r = egui::Rect::from_min_size(
                    egui::pos2(o.x + i as f32 * (hw + 5.0), cy),
                    egui::vec2(hw, 28.0),
                );
                let resp = ui.allocate_rect(r, egui::Sense::click());
                ui.painter().rect_filled(
                    r,
                    2.0,
                    if active {
                        egui::Color32::from_rgb(97, 79, 51)
                    } else {
                        egui_theme::ROW
                    },
                );
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    truncate(label, r.width() - 4.0, 10.0),
                    egui::FontId::proportional(10.0),
                    if active { gold() } else { text_color() },
                );
                if resp.clicked() {
                    if i == 0 {
                        view.touch_add = !view.touch_add;
                    } else {
                        view.touch_box = !view.touch_box;
                    }
                }
            }
            cy += 35.0;
            if let Some(province) = selected_province {
                let controller = world.controller_of_province(province).unwrap_or("---");
                ui.painter().text(
                    egui::pos2(o.x, cy + 16.0),
                    egui::Align2::LEFT_TOP,
                    truncate(
                        &format!("Провинция {province} · Контроль {controller}"),
                        (width - 119.0).max(1.0),
                        12.0,
                    ),
                    egui::FontId::proportional(12.0),
                    text_color(),
                );
                if controller != tag && !w.at_war(tag, controller) {
                    let r = egui::Rect::from_min_size(
                        egui::pos2(o.x + width - 116.0, cy),
                        egui::vec2(116.0, 25.0),
                    );
                    if ui
                        .allocate_rect(r, egui::Sense::click())
                        .on_hover_text("Объявить войну этой стране")
                        .clicked()
                    {
                        result(view, w.declare_war(tag, controller, world), "Война объявлена");
                    }
                    ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "ВОЙНА",
                        egui::FontId::proportional(11.0),
                        gold(),
                    );
                }
                cy += 33.0;
            }
            let ids: Vec<_> = w
                .divisions
                .values()
                .filter(|d| d.country == tag && !d.destroyed)
                .map(|d| d.id)
                .collect();
            let row_h = 55.0;
            let rows = ((bottom - cy - 29.0) / row_h).max(0.0) as usize;
            view.scroll = view.scroll.min(ids.len().saturating_sub(rows.max(1)));
            if ids.is_empty() {
                ui.painter().text(
                    egui::pos2(o.x, cy + 18.0),
                    egui::Align2::LEFT_TOP,
                    "Дивизии не загружены. Подробности во вкладке «ДАННЫЕ».",
                    egui::FontId::proportional(12.0),
                    muted(),
                );
            }
            let scroll_h = (bottom - cy - 26.0).max(1.0);
            egui::ScrollArea::vertical()
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(width - 4.0);
                    for id in ids.iter().skip(view.scroll).take(rows.max(1)) {
                        let d = &w.divisions[id];
                        let ro = ui.cursor().min;
                        let r = egui::Rect::from_min_size(ro, egui::vec2(width, 51.0));
                        let active = view.selected.contains(id);
                        let resp = ui.allocate_rect(r, egui::Sense::click());
                        ui.painter().rect_filled(
                            r,
                            2.0,
                            if active {
                                egui_theme::ROW
                            } else {
                                egui_theme::BASE
                            },
                        );
                        let icon_r = egui::Rect::from_min_size(
                            ro + egui::vec2(3.0, 3.0),
                            egui::vec2(29.0, 29.0),
                        );
                        let template_icon = w
                            .countries
                            .get(tag)
                            .and_then(|c| c.templates.get(&d.template))
                            .map(|t| t.icon.as_str())
                            .unwrap_or("");
                        if !icon(ui, ctx, "division_icons", template_icon, icon_r) {
                            ui.painter().rect_filled(icon_r, 2.0, egui_theme::PANEL);
                            ui.painter().text(
                                icon_r.center(),
                                egui::Align2::CENTER_CENTER,
                                "✚",
                                egui::FontId::proportional(14.0),
                                gold(),
                            );
                        }
                        let tx = ro.x + 36.0;
                        let tw = (r.width() - 41.0).max(1.0);
                        ui.painter().text(
                            egui::pos2(tx, ro.y + 4.0),
                            egui::Align2::LEFT_TOP,
                            truncate(
                                &format!("{}  #{}  {}  P{}", d.name, id, order_name(&d.order), d.province),
                                tw,
                                12.0,
                            ),
                            egui::FontId::proportional(12.0),
                            text_color(),
                        );
                        progress(
                            ui,
                            egui::Rect::from_min_size(
                                egui::pos2(tx, ro.y + 20.0),
                                egui::vec2((tw - 4.0) / 2.0, 7.0),
                            ),
                            d.strength() as f32,
                            green(),
                        );
                        progress(
                            ui,
                            egui::Rect::from_min_size(
                                egui::pos2(tx + (tw - 4.0) / 2.0 + 4.0, ro.y + 20.0),
                                egui::vec2((tw - 4.0) / 2.0, 7.0),
                            ),
                            (d.organization / d.derived.stats.organization.max(1.0)) as f32,
                            gold(),
                        );
                        ui.painter().text(
                            egui::pos2(tx, ro.y + 32.0),
                            egui::Align2::LEFT_TOP,
                            truncate(
                                &format!(
                                    "HP {:.0}/{:.0}  ORG {:.0}  supply {:.0}%",
                                    d.hp,
                                    d.derived.stats.hp,
                                    d.organization,
                                    d.supply_fraction * 100.0
                                ),
                                tw,
                                10.0,
                            ),
                            egui::FontId::proportional(10.0),
                            muted(),
                        );
                        let shift = ui.input(|i| i.modifiers.shift);
                        if resp
                            .on_hover_text(format!(
                                "{} · приказ {}\nHP {:.1}/{:.1} · ORG {:.1} · снабжение {:.0}%",
                                d.name,
                                order_name(&d.order),
                                d.hp,
                                d.derived.stats.hp,
                                d.organization,
                                d.supply_fraction * 100.0
                            ))
                            .clicked()
                        {
                            if shift {
                                if !view.selected.insert(*id) {
                                    view.selected.remove(id);
                                }
                            } else {
                                view.selected.clear();
                                view.selected.insert(*id);
                            }
                            view.sync_selection(w);
                        }
                        ui.add_space(4.0);
                    }
                });
            let py = bottom - 22.0;
            for (i, label) in ["НАЗАД", "ДАЛЕЕ"].into_iter().enumerate() {
                let r = egui::Rect::from_min_size(
                    egui::pos2(o.x + i as f32 * 70.0, py),
                    egui::vec2(65.0, 24.0),
                );
                if ui
                    .allocate_rect(r, egui::Sense::click())
                    .on_hover_text(if compact { "Прокрутка списка" } else { "Страница списка" })
                    .clicked()
                {
                    if i == 0 {
                        view.scroll = view.scroll.saturating_sub(rows.max(1));
                    } else {
                        view.scroll = (view.scroll + rows.max(1))
                            .min(ids.len().saturating_sub(rows.max(1)));
                    }
                }
                ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(11.0),
                    text_color(),
                );
            }
        },
    );
}

fn draw_equipment(
    ctx: &egui::Context,
    tag: &str,
    w: &mut Warfare,
    production: &mut ProductionState,
    production_rules: &ProductionRules,
    view: &mut ArmyView,
    x: f32,
    y: f32,
    width: f32,
    compact: bool,
) {
    let models: Vec<_> = w
        .catalogue
        .equipment
        .keys()
        .filter(|id| {
            w.countries
                .get(tag)
                .is_some_and(|c| w.catalogue.equipment_available(id, &c.modifiers))
        })
        .cloned()
        .collect();
    show_area(
        ctx,
        "egui:army:equipment",
        Rect::new(x, y, width, 260.0),
        |ui| {
            let o = ui.cursor().min;
            if models.is_empty() {
                ui.painter().text(
                    o + egui::vec2(2.0, 4.0),
                    egui::Align2::LEFT_TOP,
                    "Доступные модели снаряжения не загружены.",
                    egui::FontId::proportional(13.0),
                    muted(),
                );
                return;
            }
            view.model %= models.len();
            let id = models[view.model].clone();
            let pic = egui::Rect::from_min_size(o + egui::vec2(36.0, 2.0), egui::vec2(46.0, 46.0));
            icon(ui, ctx, "equipment", &id, pic);
            ui.painter().text(
                o + egui::vec2(88.0, 14.0),
                egui::Align2::LEFT_TOP,
                truncate(&id, (width - 130.0).max(20.0), 13.0),
                egui::FontId::proportional(13.0),
                text_color(),
            );
            for (i, label) in ["<", ">"].into_iter().enumerate() {
                let r = egui::Rect::from_min_size(
                    o + egui::vec2(if i == 0 { 0.0 } else { width - 30.0 }, 0.0),
                    egui::vec2(30.0, 28.0),
                );
                if ui.allocate_rect(r, egui::Sense::click()).clicked() {
                    view.model = if i == 0 {
                        (view.model + models.len() - 1) % models.len()
                    } else {
                        (view.model + 1) % models.len()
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
            let e = &w.catalogue.equipment[&id];
            let count = production
                .country(tag)
                .and_then(|p| p.model_stockpile.get(&id))
                .copied()
                .unwrap_or(0);
            ui.painter().text(
                o + egui::vec2(2.0, 58.0),
                egui::Align2::LEFT_TOP,
                truncate(
                    &format!("Склад {count} · Стоимость {:.2} ПМ", e.cost),
                    width - 4.0,
                    13.0,
                ),
                egui::FontId::proportional(13.0),
                gold(),
            );
            let r = egui::Rect::from_min_size(
                o + egui::vec2(2.0, 84.0),
                egui::vec2(190.0_f32.min(width), 30.0),
            );
            if ui
                .allocate_rect(r, egui::Sense::click())
                .on_hover_text("Добавить производственную линию")
                .clicked()
            {
                let res = w.add_production(tag, &id, production, production_rules);
                result(
                    view,
                    res,
                    "Линия создана. Назначьте заводы в разделе «Производство».",
                );
            }
            ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                "СОЗДАТЬ ЛИНИЮ ВЫПУСКА",
                egui::FontId::proportional(if compact { 10.0 } else { 12.0 }),
                gold(),
            );
            ui.painter().text(
                o + egui::vec2(2.0, 128.0),
                egui::Align2::LEFT_TOP,
                "Пополнения получают снаряжение с этого склада ежедневно.",
                egui::FontId::proportional(11.0),
                muted(),
            );
        },
    );
}

fn draw_battle_log(
    ctx: &egui::Context,
    w: &mut Warfare,
    view: &mut ArmyView,
    x: f32,
    y: f32,
    width: f32,
    bottom: f32,
) {
    show_area(
        ctx,
        "egui:army:battle_log",
        Rect::new(x, y, width, (bottom - y).max(1.0)),
        |ui| {
            let o = ui.cursor().min;
            let mut cy = o.y;
            let back = egui::Rect::from_min_size(o, egui::vec2(width, 26.0));
            if ui.allocate_rect(back, egui::Sense::click()).clicked() {
                view.page = Page::BattleDetails;
            }
            ui.painter().rect_filled(back, 2.0, egui_theme::ROW);
            ui.painter().text(
                back.center(),
                egui::Align2::CENTER_CENTER,
                "← Сводка боя",
                egui::FontId::proportional(12.0),
                text_color(),
            );
            cy += 32.0;
            let export = egui::Rect::from_min_size(
                egui::pos2(o.x, cy),
                egui::vec2(width, 26.0),
            );
            if ui
                .allocate_rect(export, egui::Sense::click())
                .on_hover_text("Сохранить почасовой журнал в combat-debug.json")
                .clicked()
            {
                result(
                    view,
                    crate::platform_storage::game_file("combat-debug.json")
                        .and_then(|path| w.export_combat_log(&path)),
                    "Журнал сохранён: combat-debug.json",
                );
            }
            ui.painter().rect_filled(export, 2.0, egui_theme::ROW);
            ui.painter().text(
                export.center(),
                egui::Align2::CENTER_CENTER,
                "Выгрузить журнал JSON",
                egui::FontId::proportional(12.0),
                text_color(),
            );
            cy += 34.0;
            let battles: Vec<_> = w.battles.keys().copied().collect();
            if battles.is_empty() {
                ui.painter().text(
                    egui::pos2(o.x, cy),
                    egui::Align2::LEFT_TOP,
                    "Боёв ещё нет. Объявите войну и прикажите атаковать.",
                    egui::FontId::proportional(12.0),
                    muted(),
                );
                return;
            }
            view.battle %= battles.len();
            for (i, label) in ["<", ">"].into_iter().enumerate() {
                let r = egui::Rect::from_min_size(
                    egui::pos2(o.x + if i == 0 { 0.0 } else { width - 30.0 }, cy),
                    egui::vec2(30.0, 26.0),
                );
                if ui.allocate_rect(r, egui::Sense::click()).clicked() {
                    view.battle = if i == 0 {
                        (view.battle + battles.len() - 1) % battles.len()
                    } else {
                        (view.battle + 1) % battles.len()
                    };
                    view.trace = 0;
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
            {
                let b = w.battles.get_mut(&battles[view.battle]).unwrap();
                b.trace_enabled = true;
            }
            let b = &w.battles[&battles[view.battle]];
            ui.painter().text(
                egui::pos2(o.x + 36.0, cy + 4.0),
                egui::Align2::LEFT_TOP,
                truncate(
                    &format!("Бой {} · Провинция {} · {} ч", b.id, b.province, b.elapsed_hours),
                    (width - 75.0).max(10.0),
                    13.0,
                ),
                egui::FontId::proportional(13.0),
                gold(),
            );
            cy += 46.0;
            let lines = vec![
                format!("Атака: {} в бою + {} в резерве", b.attackers.active.len(), b.attackers.reserves.len()),
                format!("Оборона: {} в бою + {} в резерве", b.defenders.active.len(), b.defenders.reserves.len()),
                format!("Result {:?} / phase {:?}", b.outcome, b.phase),
            ];
            for line in lines {
                ui.painter().text(
                    egui::pos2(o.x, cy),
                    egui::Align2::LEFT_TOP,
                    truncate(&line, width - 4.0, 12.0),
                    egui::FontId::proportional(12.0),
                    text_color(),
                );
                cy += 21.0;
            }
            if let Some(t) = b.history.back() {
                for (i, line) in [
                    format!("Width {:.0}: A {:.0}, D {:.0}", t.width, t.attacker_width, t.defender_width),
                    format!("Тактики: {} / {}", t.attacker_tactic, t.defender_tactic),
                    format!("Потери за час: {} чел., {} ед. техники", t.manpower_losses, t.equipment_losses),
                ]
                .into_iter()
                .enumerate()
                {
                    ui.painter().text(
                        egui::pos2(o.x, cy),
                        egui::Align2::LEFT_TOP,
                        truncate(&line, width - 4.0, 11.0),
                        egui::FontId::proportional(if i == 1 { 11.0 } else { 12.0 }),
                        if i == 2 { gold() } else { text_color() },
                    );
                    cy += if i == 2 { 30.0 } else { 21.0 };
                }
                if !t.attacks.is_empty() {
                    view.trace %= t.attacks.len();
                    for (i, label) in ["НАЗАД", "ДАЛЕЕ"].into_iter().enumerate() {
                        let r = egui::Rect::from_min_size(
                            egui::pos2(o.x + i as f32 * 98.0, cy),
                            egui::vec2(92.0, 23.0),
                        );
                        if ui.allocate_rect(r, egui::Sense::click()).clicked() {
                            view.trace = if i == 0 {
                                (view.trace + t.attacks.len() - 1) % t.attacks.len()
                            } else {
                                (view.trace + 1) % t.attacks.len()
                            };
                        }
                        ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            label,
                            egui::FontId::proportional(11.0),
                            text_color(),
                        );
                    }
                    cy += 40.0;
                    let hit = &t.attacks[view.trace];
                    let detail = vec![
                        format!(
                            "{} -> {}: A {:.2}, {} rolls, {} hits",
                            hit.from,
                            hit.to,
                            hit.effective_attack,
                            hit.rolls,
                            hit.protected_hits + hit.overflow_hits
                        ),
                        format!(
                            "HP -{:.3}, ORG -{:.3}, armor x{:.2}",
                            hit.hp_damage, hit.org_damage, hit.armor_factor
                        ),
                        format!("Shared defense: {} protected rolls", hit.protected),
                    ];
                    for (i, line) in detail.into_iter().enumerate() {
                        ui.painter().text(
                            egui::pos2(o.x, cy),
                            egui::Align2::LEFT_TOP,
                            truncate(&line, width - 4.0, 11.0),
                            egui::FontId::proportional(11.0),
                            if i == 1 { gold() } else { text_color() },
                        );
                        cy += 18.0;
                    }
                    cy += 4.0;
                    let max_mods = ((bottom - cy) / 16.0).max(0.0) as usize;
                    for m in hit.modifiers.iter().take(max_mods) {
                        ui.painter().text(
                            egui::pos2(o.x, cy),
                            egui::Align2::LEFT_TOP,
                            truncate(
                                &format!("{} · {} ×{:.3}", m.source, format!("{:?}", m.stat), m.factor),
                                width - 4.0,
                                10.0,
                            ),
                            egui::FontId::proportional(10.0),
                            muted(),
                        );
                        cy += 16.0;
                    }
                } else if cy < bottom {
                    ui.painter().text(
                        egui::pos2(o.x, cy),
                        egui::Align2::LEFT_TOP,
                        "Detailed rolls are recorded while this battle is inspected.",
                        egui::FontId::proportional(11.0),
                        muted(),
                    );
                }
            }
        },
    );
}

fn draw_data(
    ctx: &egui::Context,
    tag: &str,
    w: &Warfare,
    view: &mut ArmyView,
    x: f32,
    y: f32,
    width: f32,
    bottom: f32,
) {
    show_area(
        ctx,
        "egui:army:data",
        Rect::new(x, y, width, (bottom - y).max(1.0)),
        |ui| {
            let o = ui.cursor().min;
            let mut cy = o.y;
            let history = w.countries.get(tag);
            let lines = vec![
                w.catalogue.rules.target_version.clone(),
                format!(
                    "{} battalions, {} models, {} tactics",
                    w.catalogue.units.len(),
                    w.catalogue.equipment.len(),
                    w.catalogue.tactics.len()
                ),
                format!(
                    "{tag}: imported {} / {} starting divisions",
                    history.map_or(0, |a| a.history_imported),
                    history.map_or(0, |a| a.history_expected)
                ),
            ];
            for (i, line) in lines.into_iter().enumerate() {
                ui.painter().text(
                    egui::pos2(o.x, cy),
                    egui::Align2::LEFT_TOP,
                    truncate(&line, width - 4.0, 12.0),
                    egui::FontId::proportional(12.0),
                    if i != 1 { gold() } else { text_color() },
                );
                cy += 24.0;
            }
            let country_errors = history.map(|a| a.history_errors.as_slice()).unwrap_or(&[]);
            let diagnostics: Vec<_> = country_errors
                .iter()
                .chain(
                    w.diagnostics
                        .iter()
                        .filter(|s| s.starts_with(&format!("{tag} /"))),
                )
                .chain(w.diagnostics.iter().filter(|s| {
                    !s.contains(": no starting land templates") && !s.contains(" / ")
                }))
                .collect();
            let rows = ((bottom - cy - 30.0) / 35.0).max(0.0) as usize;
            view.scroll = view.scroll.min(diagnostics.len().saturating_sub(rows.max(1)));
            for diagnostic in diagnostics.iter().skip(view.scroll).take(rows) {
                let chars: Vec<char> = diagnostic.chars().collect();
                let cut = (width / 6.0).max(1.0) as usize;
                for (i, part) in [chars.iter().take(cut).collect::<String>(), chars.iter().skip(cut).collect::<String>()]
                    .into_iter()
                    .enumerate()
                {
                    ui.painter().text(
                        egui::pos2(o.x, cy + i as f32 * 14.0),
                        egui::Align2::LEFT_TOP,
                        truncate(&part, width - 4.0, 11.0),
                        egui::FontId::proportional(11.0),
                        muted(),
                    );
                }
                cy += 35.0;
            }
            for (i, label) in ["НАЗАД", "ДАЛЕЕ"].into_iter().enumerate() {
                let r = egui::Rect::from_min_size(
                    egui::pos2(o.x + i as f32 * 70.0, bottom - 22.0),
                    egui::vec2(65.0, 24.0),
                );
                if ui.allocate_rect(r, egui::Sense::click()).clicked() {
                    if i == 0 {
                        view.scroll = view.scroll.saturating_sub(rows.max(1));
                    } else {
                        view.scroll = (view.scroll + rows.max(1))
                            .min(diagnostics.len().saturating_sub(rows.max(1)));
                    }
                }
                ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(11.0),
                    text_color(),
                );
            }
        },
    );
}

pub fn draw_selection(
    ctx: &egui::Context,
    world: &World,
    tag: Option<&str>,
    w: &mut Warfare,
    view: &mut ArmyView,
) {
    egui_theme::style(ctx, Layout::current().compact);
    if view.deployment_pick {
        let r = Rect::new(5.0, Layout::current().top + 5.0, (screen_width() - 10.0).min(440.0), 48.0);
        show_area(ctx, "egui:army:deploy_pick", r, |ui| {
            let o = ui.cursor().min;
            let full = egui::Rect::from_min_size(o, egui::vec2(r.w, r.h));
            ui.painter().rect_filled(full, 3.0, egui_theme::PANEL);
            ui.painter().rect_stroke(full, 3.0, egui::Stroke::new(1.0_f32, gold()));
            ui.painter().text(
                o + egui::vec2(8.0, 14.0),
                egui::Align2::LEFT_TOP,
                "Выберите свою провинцию для развёртывания. Esc — назад к набору.",
                egui::FontId::proportional(12.0),
                gold(),
            );
        });
        return;
    }
    if view.open || view.selected.is_empty() || view.plan_tool.is_some() {
        return;
    }
    let Some(tag) = tag else {
        return;
    };
    view.selected.retain(|id| {
        w.divisions
            .get(id)
            .is_some_and(|d| d.country == tag && !d.destroyed)
    });
    let Some(a) = army_ui::interactive_bounds(view) else {
        return;
    };
    if view.touch_ui || screen_width() < 760.0 || screen_height() < 600.0 {
        crate::egui_mobile_army::selection(ctx, world, tag, w, view, a);
        return;
    }
    show_area(ctx, "egui:army:selection", a, |ui| {
        let o = ui.cursor().min;
        let full = egui::Rect::from_min_size(o, egui::vec2(a.w, a.h));
        ui.painter().rect_filled(full, 4.0, egui_theme::PANEL);
        ui.painter().rect_stroke(full, 4.0, egui::Stroke::new(1.0_f32, gold()));
        ui.painter().text(
            o + egui::vec2(8.0, 7.0),
            egui::Align2::LEFT_TOP,
            "ВЫБОР ВОЙСК",
            egui::FontId::proportional(15.0),
            text_color(),
        );
        let x = o.x + 10.0;
        let width = a.w - 20.0;
        let close = egui::Rect::from_min_size(
            o + egui::vec2(a.w - 33.0, 7.0),
            egui::vec2(25.0, 24.0),
        );
        if ui.allocate_rect(close, egui::Sense::click()).clicked() {
            view.selected.clear();
        }
        ui.painter().rect_filled(close, 2.0, egui_theme::ROW);
        ui.painter().text(
            close.center(),
            egui::Align2::CENTER_CENTER,
            "×",
            egui::FontId::proportional(13.0),
            gold(),
        );
        let total = w
            .divisions
            .values()
            .filter(|d| d.country == tag && !d.destroyed)
            .count();
        ui.painter().text(
            egui::pos2(x, o.y + 54.0),
            egui::Align2::LEFT_TOP,
            format!("Выбрано: {} / {total}", view.selected.len()),
            egui::FontId::proportional(13.0),
            gold(),
        );
        let portrait = egui::Rect::from_min_size(
            egui::pos2(x, o.y + 66.0),
            egui::vec2(61.0, 72.0),
        );
        ui.painter().rect_filled(portrait, 2.0, egui_theme::BASE);
        ui.painter().rect_stroke(portrait, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
        let army = crate::army_command_ui::selected_army(view, w);
        let commander = army
            .and_then(|id| w.command.armies.get(&id))
            .and_then(|a| a.general.as_deref());
        let portrait_r = egui::Rect::from_min_size(
            egui::pos2(x + 6.0, o.y + 69.0),
            egui::vec2(49.0, 64.0),
        );
        if !commander.is_some_and(|id| icon(ui, ctx, "portraits", id, portrait_r)) {
            ui.painter().text(
                portrait_r.center(),
                egui::Align2::CENTER_CENTER,
                "★",
                egui::FontId::proportional(28.0),
                muted(),
            );
        }
        let general = army
            .and_then(|id| w.command.armies.get(&id))
            .and_then(|a| a.general.as_ref())
            .and_then(|id| w.command.commanders.get(id))
            .map(|c| c.name.clone());
        let resp = ui.allocate_rect(portrait, egui::Sense::click()).on_hover_text(format!(
            "{}\nНажмите портрет для выбора командующего армии",
            general.as_deref().unwrap_or("Назначить генерала")
        ));
        if resp.clicked() {
            match view.ensure_army(tag, w) {
                Ok(_) => view.show_command(true),
                Err(e) => view.notice = e,
            }
        }
        let name = army
            .and_then(|id| w.command.armies.get(&id))
            .map_or("Объединить в армию".to_owned(), |a| a.name.clone());
        let army_btn = egui::Rect::from_min_size(
            egui::pos2(x + 72.0, o.y + 69.0),
            egui::vec2(width - 72.0, 29.0),
        );
        if ui.allocate_rect(army_btn, egui::Sense::click()).clicked() {
            if army.is_none() {
                let ids: Vec<_> = view.selected.iter().copied().collect();
                match w.create_army(tag, &ids, "") {
                    Ok(id) => view.selected_army = Some(id),
                    Err(e) => view.notice = e,
                }
            } else {
                view.selected_army = army;
            }
            view.page = Page::Command;
            view.open = true;
        }
        ui.painter().rect_filled(army_btn, 2.0, egui_theme::ROW);
        ui.painter().text(
            army_btn.center(),
            egui::Align2::CENTER_CENTER,
            truncate(&name, army_btn.width() - 6.0, 12.0),
            egui::FontId::proportional(12.0),
            gold(),
        );
        ui.painter().text(
            egui::pos2(x + 72.0, o.y + 115.0),
            egui::Align2::LEFT_TOP,
            truncate(
                general.as_deref().unwrap_or("Нажмите портрет: генерал"),
                width - 72.0,
                11.0,
            ),
            egui::FontId::proportional(11.0),
            text_color(),
        );
        ui.painter().text(
            egui::pos2(x + 72.0, o.y + 133.0),
            egui::Align2::LEFT_TOP,
            "ПКМ: приказ · Shift: маршрут",
            egui::FontId::proportional(11.0),
            muted(),
        );
        if screen_width() < 760.0 {
            if let Some(battle) = view
                .selected
                .iter()
                .filter_map(|id| w.divisions.get(id).and_then(|d| d.battle))
                .next()
            {
                let r = egui::Rect::from_min_size(
                    egui::pos2(x + 72.0, o.y + 104.0),
                    egui::vec2(width - 72.0, 28.0),
                );
                if ui.allocate_rect(r, egui::Sense::click()).clicked() {
                    view.show_battle(battle, w);
                }
                ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    "Открыть бой",
                    egui::FontId::proportional(12.0),
                    gold(),
                );
            }
        } else {
            let list_y = o.y + 151.0;
            let list_h = (a.h - 320.0).max(45.0);
            let ids: Vec<_> = view.selected.iter().copied().collect();
            let rows = (list_h / 48.0).max(1.0) as usize;
            let max = ids.len().saturating_sub(rows);
            view.selection_scroll = view.selection_scroll.min(max);
            let _list = egui::Rect::from_min_size(
                egui::pos2(x, list_y),
                egui::vec2(width, list_h),
            );
            egui::ScrollArea::vertical()
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(width);
                    for id in ids.iter().skip(view.selection_scroll).take(rows) {
                        let d = &w.divisions[id];
                        let ro = ui.cursor().min;
                        let r = egui::Rect::from_min_size(ro, egui::vec2(width, 44.0));
                        let resp = ui.allocate_rect(r, egui::Sense::click());
                        ui.painter().rect_filled(r, 2.0, egui_theme::BASE);
                        let icon_r = egui::Rect::from_min_size(
                            ro + egui::vec2(5.0, 10.0),
                            egui::vec2(22.0, 22.0),
                        );
                        let template_icon = w
                            .countries
                            .get(tag)
                            .and_then(|c| c.templates.get(&d.template))
                            .map(|t| t.icon.as_str())
                            .unwrap_or("");
                        if !icon(ui, ctx, "division_icons", template_icon, icon_r) {
                            ui.painter().text(
                                icon_r.center(),
                                egui::Align2::CENTER_CENTER,
                                "✚",
                                egui::FontId::proportional(12.0),
                                gold(),
                            );
                        }
                        ui.painter().text(
                            ro + egui::vec2(36.0, 8.0),
                            egui::Align2::LEFT_TOP,
                            truncate(&d.name, r.width() - if d.battle.is_some() { 100.0 } else { 44.0 }, 12.0),
                            egui::FontId::proportional(12.0),
                            text_color(),
                        );
                        ui.painter().text(
                            ro + egui::vec2(36.0, 27.0),
                            egui::Align2::LEFT_TOP,
                            order_name(&d.order),
                            egui::FontId::proportional(9.0),
                            muted(),
                        );
                        progress(
                            ui,
                            egui::Rect::from_min_size(
                                ro + egui::vec2(36.0, 37.0),
                                egui::vec2((r.width() - 48.0) * 0.48, 4.0),
                            ),
                            d.strength() as f32,
                            green(),
                        );
                        progress(
                            ui,
                            egui::Rect::from_min_size(
                                ro + egui::vec2(36.0 + (r.width() - 48.0) * 0.53, 37.0),
                                egui::vec2((r.width() - 48.0) * 0.47, 4.0),
                            ),
                            (d.organization / d.derived.stats.organization.max(1.0)) as f32,
                            gold(),
                        );
                        if let Some(battle) = d.battle {
                            let br = egui::Rect::from_min_size(
                                ro + egui::vec2(r.width() - 52.0, 4.0),
                                egui::vec2(46.0, 24.0),
                            );
                            if ui.allocate_rect(br, egui::Sense::click()).clicked() {
                                view.show_battle(battle, w);
                            }
                            ui.painter().rect_filled(br, 2.0, egui_theme::ROW);
                            ui.painter().text(
                                br.center(),
                                egui::Align2::CENTER_CENTER,
                                "Бой",
                                egui::FontId::proportional(11.0),
                                gold(),
                            );
                        }
                        let hint = format!(
                            "Провинция {} · Организация {:.1} · Сила {:.0}%",
                            d.province,
                            d.organization,
                            d.strength() * 100.0
                        );
                        let _ = resp.on_hover_text(format!("{}\n{}", d.name, hint));
                        let row_click = ui.allocate_rect(
                            egui::Rect::from_min_size(
                                ro + egui::vec2(0.0, 0.0),
                                egui::vec2(r.width() - if d.battle.is_some() { 54.0 } else { 0.0 }, r.height()),
                            ),
                            egui::Sense::click(),
                        );
                        if row_click.clicked() {
                            view.selected.clear();
                            view.selected.insert(*id);
                        }
                        ui.add_space(4.0);
                    }
                });
            let bar = egui::Rect::from_min_size(
                egui::pos2(x, o.y + a.h - 165.0),
                egui::vec2(width, 125.0),
            );
            command_bar(ui, ctx, world, tag, w, view, bar);
            ui.painter().text(
                egui::pos2(x, o.y + a.h - 35.0),
                egui::Align2::LEFT_TOP,
                truncate(&view.notice, width - 130.0, 11.0),
                egui::FontId::proportional(11.0),
                gold(),
            );
            let more = egui::Rect::from_min_size(
                egui::pos2(o.x + a.w - 124.0, o.y + a.h - 39.0),
                egui::vec2(118.0, 29.0),
            );
            if ui.allocate_rect(more, egui::Sense::click()).clicked() {
                view.open = true;
                view.page = Page::Divisions;
            }
            ui.painter().rect_filled(more, 2.0, egui_theme::ROW);
            ui.painter().text(
                more.center(),
                egui::Align2::CENTER_CENTER,
                "Подробнее",
                egui::FontId::proportional(12.0),
                text_color(),
            );
        }
    });
}
