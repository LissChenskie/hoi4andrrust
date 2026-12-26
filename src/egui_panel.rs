//! Open-source `egui` campaign panels: country politics, diplomacy, trade,
//! logistics, decisions, province inspector, map palette, modal and time bar.
//! The naval command/designer view remains on the legacy immediate painter
//! until its four sub-views are ported; every other panel uses `egui` widgets.

use crate::campaign_ui::{Action, Hud, Panel};
use crate::egui_theme;
use crate::hoi_assets;
use crate::hoi_ui;
use crate::production::ProductionState;
use crate::resource_economy::{ResourceEconomy, TradeDeal, TradeLaw};
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::*;

pub(crate) fn color(c: Color) -> egui::Color32 {
    egui::Color32::from_rgb(
        (c.r.clamp(0.0, 1.0) * 255.0) as u8,
        (c.g.clamp(0.0, 1.0) * 255.0) as u8,
        (c.b.clamp(0.0, 1.0) * 255.0) as u8,
    )
}
pub(crate) fn r2e(r: Rect) -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(r.x, r.y), egui::vec2(r.w, r.h))
}
pub(crate) fn gold() -> egui::Color32 {
    color(hoi_ui::GOLD)
}
pub(crate) fn muted() -> egui::Color32 {
    color(hoi_ui::MUTED)
}
pub(crate) fn text_color() -> egui::Color32 {
    color(hoi_ui::TEXT)
}
pub(crate) fn green() -> egui::Color32 {
    color(hoi_ui::GREEN)
}
pub(crate) fn show_area(
    ctx: &egui::Context,
    id: &'static str,
    r: Rect,
    f: impl FnOnce(&mut egui::Ui),
) {
    egui::Area::new(id.into())
        .fixed_pos(egui::pos2(r.x, r.y))
        .constrain_to(r2e(r))
        .show(ctx, f);
}

fn paint_image(ui: &mut egui::Ui, _ctx: &egui::Context, id: egui::TextureId, rect: egui::Rect) {
    ui.painter().image(
        id,
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

fn flag(ui: &mut egui::Ui, ctx: &egui::Context, tag: &str, size: egui::Vec2) {
    let rect = egui::Rect::from_min_size(ui.cursor().min, size);
    if let Some(id) = hoi_assets::egui_texture(ctx, "flags", tag) {
        paint_image(ui, ctx, id, rect);
    } else {
        ui.painter().rect_filled(
            rect,
            2.0,
            egui::Color32::from_rgb(45, 52, 54),
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            tag,
            egui::FontId::proportional(11.0),
            gold(),
        );
    }
    ui.advance_cursor_after_rect(rect);
}

pub(crate) fn frame(ui: &mut egui::Ui, r: Rect, title: &str, h: &mut Hud) -> bool {
    let o = ui.cursor().min;
    let full = egui::Rect::from_min_size(o, egui::vec2(r.w, r.h));
    ui.painter().rect_filled(full, 4.0, egui_theme::PANEL);
    ui.painter()
        .rect_stroke(full, 4.0, egui::Stroke::new(1.0_f32, egui_theme::ROW));
    let header = egui::Rect::from_min_size(o, egui::vec2(r.w, 36.0));
    ui.painter()
        .rect_filled(header, 4.0, egui::Color32::from_rgb(30, 36, 38));
    ui.painter().line_segment(
        [egui::pos2(o.x, o.y + 36.0), egui::pos2(o.x + r.w, o.y + 36.0)],
        egui::Stroke::new(1.0_f32, gold()),
    );
    ui.painter().text(
        egui::pos2(o.x + 10.0, o.y + 6.0),
        egui::Align2::LEFT_TOP,
        title,
        egui::FontId::proportional(17.0),
        text_color(),
    );
    let close = ui.allocate_rect(
        egui::Rect::from_min_size(egui::pos2(o.x + r.w - 35.0, o.y + 6.0), egui::vec2(27.0, 25.0)),
        egui::Sense::click(),
    );
    if close.clicked() {
        h.active = None;
        return true;
    }
    false
}

pub(crate) fn section(ui: &mut egui::Ui, title: &str, width: f32) -> egui::Response {
    let o = ui.cursor().min;
    let r = ui.allocate_rect(
        egui::Rect::from_min_size(o, egui::vec2(width, 23.0)),
        egui::Sense::hover(),
    );
    ui.painter().rect_filled(r.rect, 0.0, egui_theme::BASE);
    ui.painter().line_segment(
        [
            egui::pos2(o.x, o.y + 22.0),
            egui::pos2(o.x + width, o.y + 22.0),
        ],
        egui::Stroke::new(1.0_f32, egui_theme::ROW),
    );
    ui.painter().text(
        egui::pos2(o.x + 7.0, o.y + 3.0),
        egui::Align2::LEFT_TOP,
        title,
        egui::FontId::proportional(13.0),
        gold(),
    );
    r
}

const UNIMPLEMENTED: &str = "Раздел пока не подключён к полной симуляции.";
fn info_button(ui: &mut egui::Ui, h: &mut Hud, title: &str, detail: &str, height: f32) {
    if ui
        .add_sized([ui.available_width(), height], egui::Button::new(title))
        .on_hover_text(detail)
        .clicked()
    {
        h.detail = Some(detail.to_owned());
    }
}
fn stub_button(ui: &mut egui::Ui, h: &mut Hud, title: &str, height: f32) {
    info_button(ui, h, title, UNIMPLEMENTED, height);
}

fn politics(ui: &mut egui::Ui, ctx: &egui::Context, h: &mut Hud, tag: &str, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        flag(ui, ctx, tag, egui::vec2(74.0, 46.0));
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(crate::country_display_name(tag)).size(20.0).color(text_color()));
            ui.label(egui::RichText::new("Политика и правительство").size(12.0).color(gold()));
        });
    });
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let o = ui.cursor().min;
        let portrait = ui.allocate_rect(
            egui::Rect::from_min_size(o, egui::vec2(105.0, 127.0)),
            egui::Sense::hover(),
        );
        ui.painter()
            .rect_filled(portrait.rect, 3.0, egui_theme::ROW);
        ui.painter()
            .rect_stroke(portrait.rect, 3.0, egui::Stroke::new(1.0_f32, egui_theme::BASE));
        let key = format!("country_{tag}");
        if let Some(id) = hoi_assets::egui_texture(ctx, "portraits", &key) {
            let r = egui::Rect::from_min_size(
                o + egui::vec2(6.0, 5.0),
                egui::vec2(93.0, 95.0),
            );
            paint_image(ui, ctx, id, r);
        } else {
            ui.painter().text(
                o + egui::vec2(52.0, 50.0),
                egui::Align2::CENTER_CENTER,
                "★",
                egui::FontId::proportional(36.0),
                muted(),
            );
        }
        ui.painter().text(
            o + egui::vec2(6.0, 104.0),
            egui::Align2::LEFT_TOP,
            "Лидер страны",
            egui::FontId::proportional(11.0),
            muted(),
        );
        portrait.on_hover_text(
            "Исторический портрет из локальной HOI4: первый гражданский персонаж, завербованный историей.",
        );
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            stub_button(ui, h, "Правящая партия —", 30.0);
            stub_button(ui, h, "Идеология —", 27.0);
            stub_button(ui, h, "Выборы —", 27.0);
            ui.add_space(8.0);
            for label in ["Демократия", "Фашизм", "Коммунизм", "Нейтралитет"] {
                ui.label(egui::RichText::new(format!("{label}  —")).size(11.0).color(muted()));
            }
        });
    });
    ui.add_space(12.0);
    if ui
        .add_sized(
            [ui.available_width(), 40.0],
            egui::Button::new("Выбрать национальный фокус"),
        )
        .on_hover_text("Открыть дерево национальных фокусов.")
        .clicked()
    {
        actions.push(Action::Open(Panel::Focus));
    }
    ui.add_space(8.0);
    let sections = [
        ("НАЦИОНАЛЬНЫЕ ДУХИ", ["Национальный дух", "Национальный дух", "Национальный дух"]),
        ("ЗАКОНЫ И ПРАВИТЕЛЬСТВО", ["Призыв", "Торговля", "Экономика"]),
        ("ПОЛИТИЧЕСКИЕ СОВЕТНИКИ", ["Советник", "Советник", "Советник"]),
        ("ИССЛЕДОВАНИЯ И ПРОИЗВОДСТВО", ["Конструктор танков", "Конструктор флота", "Промышленность"]),
        ("ВОЕННОЕ РУКОВОДСТВО", ["Армия", "Флот", "Авиация"]),
    ];
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (heading, slots) in sections {
                section(ui, heading, ui.available_width());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let bw = (ui.available_width() - 8.0) / 3.0;
                    for s in slots {
                        if ui
                            .add_sized([bw, 31.0], egui::Button::new(s))
                            .on_hover_text(UNIMPLEMENTED)
                            .clicked()
                        {
                            h.detail = Some(UNIMPLEMENTED.into());
                        }
                    }
                });
                ui.add_space(9.0);
            }
        });
}

fn diplomacy(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    h: &mut Hud,
    world: &World,
    tag: &str,
    w: &Warfare,
    selected_province: Option<u32>,
) {
    if h.diplomacy_country.is_none() {
        h.diplomacy_country = selected_province
            .and_then(|p| world.controller_of_province(p))
            .filter(|t| *t != tag)
            .map(str::to_owned)
            .or_else(|| world.countries.keys().find(|t| t.as_str() != tag).cloned());
    }
    let countries: Vec<_> = world.countries.keys().cloned().collect();
    let target = h.diplomacy_country.clone().unwrap_or_else(|| tag.into());
    ui.horizontal(|ui| {
        if ui.button("◀").clicked() && !countries.is_empty() {
            let n = countries.iter().position(|t| t == &target).unwrap_or(0);
            h.diplomacy_country = Some(countries[(n + countries.len() - 1) % countries.len()].clone());
        }
        flag(ui, ctx, &target, egui::vec2(56.0, 35.0));
        ui.label(
            egui::RichText::new(crate::country_display_name(&target)).size(17.0).color(text_color()),
        );
        if ui.button("▶").clicked() && !countries.is_empty() {
            let n = countries.iter().position(|t| t == &target).unwrap_or(0);
            h.diplomacy_country = Some(countries[(n + 1) % countries.len()].clone());
        }
    });
    ui.add_space(8.0);
    section(ui, "ОТНОШЕНИЯ", ui.available_width());
    let relation = if w.at_war(tag, &target) {
        "В состоянии войны"
    } else if tag == target {
        "Ваша страна"
    } else {
        "В состоянии мира"
    };
    ui.label(egui::RichText::new(relation).size(15.0).color(gold()));
    ui.label(
        egui::RichText::new("Отношение: —     Альянс: —     Разведданные: —")
            .size(12.0)
            .color(gold()),
    );
    ui.add_space(8.0);
    section(ui, "ДИПЛОМАТИЧЕСКИЕ ДЕЙСТВИЯ", ui.available_width());
    ui.add_space(4.0);
    if tag != target && !w.at_war(tag, &target) {
        if ui
            .add_sized(
                [ui.available_width(), 29.0],
                egui::Button::new("Объявить войну"),
            )
            .on_hover_text("Работает в текущем прототипе. Система обоснований и дипломатических ограничений ещё отсутствует.")
            .clicked()
        {
            h.detail = Some(format!("Объявить войну: {target}"));
        }
        ui.add_space(5.0);
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for title in [
                "Обосновать цель войны",
                "Предложить мир",
                "Гарантировать независимость",
                "Улучшить отношения",
                "Предложить военный доступ",
                "Запросить военный доступ",
                "Пакт о ненападении",
                "Пригласить в альянс",
                "Отправить добровольцев",
                "Ленд-лиз",
            ] {
                stub_button(ui, h, title, 29.0);
                ui.add_space(5.0);
            }
        });
}

fn trade(
    ui: &mut egui::Ui,
    h: &mut Hud,
    world: &World,
    tag: &str,
    warfare: &Warfare,
    market: &mut ResourceEconomy,
) {
    const MATERIALS: [(&str, &str); 7] = [
        ("oil", "Нефть"),
        ("steel", "Сталь"),
        ("aluminium", "Алюминий"),
        ("rubber", "Резина"),
        ("tungsten", "Вольфрам"),
        ("chromium", "Хром"),
        ("coal", "Уголь"),
    ];
    let law = market.laws.get(tag).copied().unwrap_or_default();
    let law_text = match law {
        TradeLaw::Unset => "Не импортирован (экспорт 0%)",
        TradeLaw::FreeTrade => "Свободная торговля (80%)",
        TradeLaw::ExportFocus => "Приоритет экспорта (50%)",
        TradeLaw::LimitedExports => "Ограниченный экспорт (25%)",
        TradeLaw::ClosedEconomy => "Закрытая экономика (0%)",
    };
    let automatic = market.automatic_buyers.contains(tag);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Ресурсы: добыча / внутренний остаток / импорт")
                .size(12.0)
                .color(text_color()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_sized(
                    [174.0, 25.0],
                    egui::Button::new(if automatic {
                        "АВТОИМПОРТ: ВКЛ"
                    } else {
                        "АВТОИМПОРТ: ВЫКЛ"
                    })
                    .selected(automatic),
                )
                .clicked()
            {
                if automatic {
                    market.automatic_buyers.remove(tag);
                    market.automatic_deals.retain(|d| d.buyer != tag);
                    h.notice = "Автоимпорт выключен; ручные договоры сохранены".into();
                } else {
                    market.automatic_buyers.insert(tag.into());
                    h.notice = "Автоимпорт включён: дефицит производственных линий будет покрываться при наличии фабрик, ресурсов и маршрутов".into();
                }
            }
        });
    });
    let report = market.last.get(tag);
    for (key, label) in MATERIALS {
        let mined = report
            .and_then(|r| r.extracted.get(key))
            .copied()
            .unwrap_or(0);
        let retained = report
            .and_then(|r| r.available.get(key))
            .copied()
            .unwrap_or(0);
        let imported = report
            .and_then(|r| r.imported.get(key))
            .copied()
            .unwrap_or(0);
        ui.add_sized(
            [ui.available_width(), 23.0],
            egui::Label::new(
                egui::RichText::new(format!("{label}  {mined} / {retained} / +{imported}"))
                    .size(12.0)
                    .color(text_color()),
            ),
        );
    }
    let factories_spent = report.map_or(0, |r| r.factories_spent);
    let factories_received = report.map_or(0, |r| r.factories_received);
    ui.label(
        egui::RichText::new(format!(
            "Фабрики: импорт −{factories_spent} / экспорт +{factories_received} · авто: {}",
            market
                .automatic_deals
                .iter()
                .filter(|d| d.buyer == tag)
                .map(|d| d.factories)
                .sum::<u32>()
        ))
        .size(12.0)
        .color(gold()),
    );
    let total_convoys = warfare
        .logistics
        .countries
        .get(tag)
        .map_or(0, |c| c.convoys);
    let used_convoys = report.map_or(0, |r| r.trade_convoys_used);
    let disrupted = market
        .last_shipments
        .iter()
        .filter(|s| s.buyer == tag && s.delivered < s.contracted)
        .count();
    ui.label(
        egui::RichText::new(format!(
            "Торговые конвои: {used_convoys}/{total_convoys}   Неполные поставки: {disrupted}"
        ))
        .size(12.0)
        .color(if disrupted > 0 { gold() } else { text_color() }),
    );
    if ui
        .add_sized(
            [ui.available_width(), 29.0],
            egui::Button::new(format!("Закон: {law_text}   [сменить]")),
        )
        .clicked()
    {
        let next = match law {
            TradeLaw::Unset | TradeLaw::ClosedEconomy => TradeLaw::FreeTrade,
            TradeLaw::FreeTrade => TradeLaw::ExportFocus,
            TradeLaw::ExportFocus => TradeLaw::LimitedExports,
            TradeLaw::LimitedExports => TradeLaw::ClosedEconomy,
        };
        market.laws.insert(tag.into(), next);
        h.notice = "Новый торговый закон применяется со следующих игровых суток".into();
    }
    ui.add_space(6.0);
    section(ui, "ИМПОРТ — ЦЕНА 1 ФАБРИКА ЗА ДО 8 ЕДИНИЦ", ui.available_width());
    let sellers: Vec<_> = world
        .countries
        .keys()
        .filter(|country| country.as_str() != tag)
        .cloned()
        .collect();
    if sellers.is_empty() {
        return;
    }
    h.trade_partner_index %= sellers.len();
    h.trade_resource_index %= MATERIALS.len();
    let seller = sellers[h.trade_partner_index].clone();
    let (resource, label) = MATERIALS[h.trade_resource_index];
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.add_sized([34.0, 27.0], egui::Button::new("◀")).clicked() {
            h.trade_partner_index = (h.trade_partner_index + sellers.len() - 1) % sellers.len();
        }
        ui.label(
            egui::RichText::new(&seller).size(13.0).color(text_color()),
        );
        if ui.add_sized([34.0, 27.0], egui::Button::new("▶")).clicked() {
            h.trade_partner_index = (h.trade_partner_index + 1) % sellers.len();
        }
    });
    ui.horizontal(|ui| {
        if ui.add_sized([34.0, 27.0], egui::Button::new("◀")).clicked() {
            h.trade_resource_index = (h.trade_resource_index + MATERIALS.len() - 1) % MATERIALS.len();
        }
        ui.label(egui::RichText::new(label).size(13.0).color(text_color()));
        if ui.add_sized([34.0, 27.0], egui::Button::new("▶")).clicked() {
            h.trade_resource_index = (h.trade_resource_index + 1) % MATERIALS.len();
        }
    });
    ui.horizontal(|ui| {
        if ui.add_sized([34.0, 28.0], egui::Button::new("−")).clicked() {
            h.trade_factories = h.trade_factories.saturating_sub(1).max(1);
        }
        ui.label(
            egui::RichText::new(format!("Фабрики на импорт: {}", h.trade_factories))
                .size(12.0)
                .color(text_color()),
        );
        if ui.add_sized([34.0, 28.0], egui::Button::new("+")).clicked() {
            h.trade_factories = (h.trade_factories + 1).min(99);
        }
    });
    ui.horizontal(|ui| {
        let w = ui.available_width();
        let deal = TradeDeal {
            buyer: tag.into(),
            seller: seller.clone(),
            resource: resource.into(),
            factories: h.trade_factories,
        };
        if ui
            .add_sized([w * 0.62 - 3.0, 30.0], egui::Button::new("Купить / изменить"))
            .clicked()
        {
            h.notice = market.set_deal(world, deal).map_or_else(
                |e| e,
                |_| "Торговый договор вступит в силу со следующих игровых суток".into(),
            );
        }
        if ui
            .add_sized([w * 0.38, 30.0], egui::Button::new("Отменить"))
            .clicked()
        {
            h.notice = if market.cancel_deal(tag, &seller, resource) {
                "Договор отменён".into()
            } else {
                "Такого договора нет".into()
            };
        }
    });
}

fn logistics(
    ui: &mut egui::Ui,
    h: &mut Hud,
    tag: &str,
    w: &Warfare,
    prod: &ProductionState,
) {
    let stock_status = prod.country(tag).map_or("Нет производственных данных страны".into(), |c| {
        if !c.starting_import_errors.is_empty() {
            format!("Ошибка стартового импорта: {}", c.starting_import_errors[0])
        } else if c.starting_data_applied && c.starting_stockpile_effects == 0 {
            "В исходных данных нет прямых записей национального запаса. Оснащение частей показано отдельно.".into()
        } else {
            "Склад, техника в частях и нехватка · единое оснащение кампании".into()
        }
    });
    ui.label(egui::RichText::new(stock_status).size(11.0).color(gold()));
    section(
        ui,
        "СНАРЯЖЕНИЕ           СКЛАД       В ЧАСТЯХ      НЕХВАТКА",
        ui.available_width(),
    );
    let mut rows = std::collections::BTreeMap::<String, (u64, u64, u64)>::new();
    if let Some(c) = prod.country(tag) {
        for (model, n) in &c.model_stockpile {
            let key = w
                .catalogue
                .equipment
                .get(model)
                .map_or(model.as_str(), |e| e.archetype.as_str());
            rows.entry(key.into()).or_default().0 += *n;
        }
    }
    let mut need = std::collections::BTreeMap::<String, u64>::new();
    for d in w
        .divisions
        .values()
        .filter(|d| d.country == tag && !d.destroyed)
    {
        for (arch, quantity) in &d.derived.equipment {
            let actual: u64 = d
                .equipment
                .iter()
                .filter(|(id, _)| {
                    w.catalogue
                        .equipment
                        .get(*id)
                        .is_some_and(|e| e.archetype == *arch)
                })
                .map(|(_, n)| u64::from(*n))
                .sum();
            rows.entry(arch.clone()).or_default().2 += actual;
            *need.entry(arch.clone()).or_default() +=
                (quantity.ceil() as u64).saturating_sub(actual);
        }
    }
    for (arch, n) in need {
        if n > 0 {
            rows.entry(arch).or_default().1 = n;
        }
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if rows.is_empty() {
                ui.label(
                    egui::RichText::new("Склад пуст. Создайте производственные линии.")
                        .size(12.0)
                        .color(muted()),
                );
            }
            for (i, (name, (stock, deficit, deployed))) in rows.iter().enumerate() {
                let o = ui.cursor().min;
                let row = ui.allocate_rect(
                    egui::Rect::from_min_size(
                        o,
                        egui::vec2(ui.available_width(), 36.0),
                    ),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(
                    row.rect,
                    0.0,
                    if i % 2 == 1 { egui_theme::ROW } else { egui_theme::BASE },
                );
                ui.horizontal(|ui| {
                    ui.set_width(row.rect.width());
                    ui.label(
                        egui::RichText::new(name).size(12.0).color(text_color()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{stock}     {deployed}     {deficit}"))
                                .size(12.0)
                                .color(if *deficit > 0 {
                                    egui::Color32::from_rgb(209, 122, 103)
                                } else {
                                    green()
                                }),
                        );
                    });
                });
            }
        });
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(if w.logistics.enabled {
            "Доставка: действующая сеть хабов, ж/д и портов; изолированные части не получают складское пополнение."
        } else {
            "Сетевая доставка отключена для этого набора данных."
        })
        .size(11.0)
        .color(muted()),
    );
    let _ = h;
}

fn system_shell(ui: &mut egui::Ui, ctx: &egui::Context, h: &mut Hud, panel: Panel, tag: &str) {
    ui.horizontal(|ui| {
        flag(ui, ctx, tag, egui::vec2(55.0, 34.0));
        ui.add_space(15.0);
        ui.label(egui::RichText::new("Раздел в разработке").size(11.0).color(gold()));
    });
    ui.add_space(12.0);
    let sections: Vec<(&str, Vec<&str>)> = match panel {
        Panel::Agency => vec![
            ("АГЕНТСТВО", vec!["Создать агентство", "Улучшения агентства"]),
            (
                "ОПЕРАТИВНИКИ",
                vec!["Нанять оперативника", "Разведывательная сеть"],
            ),
            ("ОПЕРАЦИИ", vec!["Подготовить операцию", "Контрразведка"]),
        ],
        Panel::Officer => vec![
            (
                "ВОЕННОЕ РУКОВОДСТВО",
                vec![
                    "Главнокомандующий армией",
                    "Главнокомандующий флотом",
                    "Главнокомандующий авиацией",
                ],
            ),
            (
                "ДУХИ И ДОКТРИНЫ",
                vec!["Армейские традиции", "Дух армии", "Военные доктрины"],
            ),
            (
                "КОМАНДОВАНИЕ",
                vec!["Генералы и фельдмаршалы", "Военные академии"],
            ),
        ],
        Panel::Air => vec![
            (
                "ВОЗДУШНЫЕ СИЛЫ",
                vec!["Авиакрылья и авиабазы", "Конструктор самолётов"],
            ),
            (
                "ЗАДАЧИ",
                vec![
                    "Превосходство в воздухе",
                    "Непосредственная поддержка",
                    "Стратегические бомбардировки",
                    "Перехват",
                ],
            ),
        ],
        _ => vec![],
    };
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (heading, items) in sections {
                section(ui, heading, ui.available_width());
                ui.add_space(4.0);
                for item in items {
                    stub_button(ui, h, item, 30.0);
                    ui.add_space(5.0);
                }
                ui.add_space(10.0);
            }
        });
}

/// Draw the right-hand campaign panel on `egui`. Returns true when handled.
pub fn draw_panel(
    ctx: &egui::Context,
    h: &mut Hud,
    world: &World,
    tag: Option<&str>,
    w: &Warfare,
    prod: &ProductionState,
    resources: &mut ResourceEconomy,
    selected_province: Option<u32>,
) -> Vec<Action> {
    let Some(panel) = h.active else {
        return Vec::new();
    };
    if matches!(
        panel,
        Panel::Construction
            | Panel::Production
            | Panel::Research
            | Panel::Army
            | Panel::Focus
            | Panel::Navy
            | Panel::Decisions
            | Panel::Recruitment
    ) {
        return Vec::new();
    }
    egui_theme::style(ctx, Layout::current().compact);
    let l = Layout::current();
    let r = l.primary();
    let mut actions = Vec::new();
    show_area(ctx, "egui:panel", r, |ui| {
        frame(ui, r, panel.title(), h);
        ui.allocate_space(egui::vec2(0.0, 44.0));
        let Some(tag) = tag else {
            return;
        };
        let inner_w = r.w - 22.0;
        ui.set_width(inner_w);
        let mut panel_actions = Vec::new();
        match panel {
            Panel::Politics => politics(ui, ctx, h, tag, &mut panel_actions),
            Panel::Diplomacy => diplomacy(ui, ctx, h, world, tag, w, selected_province),
            Panel::Trade => trade(ui, h, world, tag, w, resources),
            Panel::Logistics => logistics(ui, h, tag, w, prod),
            _ => system_shell(ui, ctx, h, panel, tag),
        }
        for action in &panel_actions {
            if let Action::Open(p) = action {
                h.active = Some(*p);
            }
        }
        actions.extend(panel_actions);
    });
    actions
}

pub fn draw_state(
    ctx: &egui::Context,
    h: &mut Hud,
    world: &World,
    w: &Warfare,
    peace: &crate::peace::PeaceSystem,
    province: u32,
) -> Vec<Action> {
    let r = state_bounds();
    let mut actions = Vec::new();
    show_area(ctx, "egui:state", r, |ui| {
        if frame(ui, r, "Провинция", h) {
            actions.push(Action::CloseState);
        }
        ui.allocate_space(egui::vec2(0.0, 44.0));
        ui.set_width(r.w - 22.0);
        let state = world.state_for_province(province);
        if let Some(tag) = world.controller_of_province(province) {
            flag(ui, ctx, &tag, egui::vec2(52.0, 32.0));
            let b = ui.add_sized(
                [ui.available_width(), 36.0],
                egui::Button::new(crate::country_display_name(&tag)),
            );
            if b.clicked() {
                h.diplomacy_country = Some(tag.to_string());
                actions.push(Action::Open(Panel::Diplomacy));
            }
        }
        ui.label(
            egui::RichText::new(format!(
                "Владелец: {} · Контроль: {}",
                world.owner_of_province(province).unwrap_or("—"),
                world.controller_of_province(province).unwrap_or("—")
            ))
            .size(12.0)
            .color(gold()),
        );
        let terrain = world
            .geography
            .provinces
            .get(&province)
            .map_or("—", |p| p.definition.terrain.as_str());
        let vp = world
            .geography
            .provinces
            .get(&province)
            .map_or(0., |p| p.victory_points);
        let capital = w
            .logistics
            .countries
            .iter()
            .find(|(_, c)| c.capital == Some(province))
            .map(|(tag, _)| tag.as_str());
        ui.label(
            egui::RichText::new(format!(
                "{terrain} · P{province} · VP {vp:.0}{}",
                capital.map_or(String::new(), |tag| format!(" · Столица {tag}"))
            ))
            .size(12.0)
            .color(text_color()),
        );
        section(ui, "ПРОМЫШЛЕННОСТЬ И ИНФРАСТРУКТУРА", ui.available_width());
        if let Some(s) = state {
            ui.label(
                egui::RichText::new(format!(
                    "Фабрики: {} · Военные заводы: {} · Верфи: {} · Инфраструктура: {}",
                    s.economy.civilian_factories,
                    s.economy.military_factories,
                    s.economy.dockyards,
                    s.economy.infrastructure
                ))
                .size(12.0)
                .color(text_color()),
            );
        }
        ui.label(
            egui::RichText::new(format!(
                "Слоты строительства: {}/{}",
                state.map_or(0, |s| s.economy.occupied_shared_slots()),
                state.map_or(0, |s| s.shared_building_slots)
            ))
            .size(12.0)
            .color(gold()),
        );
        if let Some(state) = state {
            if let Some(rights) = peace.rights.get(&state.id) {
                ui.label(
                    egui::RichText::new(format!(
                        "Национальные (core): {}",
                        rights.cores.iter().cloned().collect::<Vec<_>>().join(", ")
                    ))
                    .size(11.0)
                    .color(gold()),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Претензии (claims): {}",
                        rights.claims.iter().cloned().collect::<Vec<_>>().join(", ")
                    ))
                    .size(11.0)
                    .color(muted()),
                );
            }
        }
        if ui
            .add_sized(
                [ui.available_width() * 0.6, 28.0],
                egui::Button::new("Строительство"),
            )
            .clicked()
        {
            actions.push(Action::Open(Panel::Construction));
        }
        if ui
            .add_sized(
                [ui.available_width() * 0.4, 28.0],
                egui::Button::new("Ресурсы"),
            )
            .clicked()
        {
            actions.push(Action::MapMode(1));
        }
    });
    actions
}

pub fn draw_map_palette(ctx: &egui::Context, h: &mut Hud, mode: usize) -> Vec<Action> {
    let mut actions = Vec::new();
    if !h.map_palette {
        return actions;
    }
    let l = Layout::current();
    let r = Rect::new(l.width - 320.0, l.height - 341.0, 315.0, 288.0);
    show_area(ctx, "egui:map_palette", r, |ui| {
        frame(ui, r, "РЕЖИМЫ КАРТЫ", h);
        ui.allocate_space(egui::vec2(0.0, 44.0));
        ui.set_width(r.w - 16.0);
        let items = [
            ("Политическая · F1", Some(0)),
            ("Морская · F2", None),
            ("Воздушная · F3", None),
            ("Снабжение · F4", None),
            ("Местность · F5", Some(2)),
            ("Сопротивление · F6", None),
            ("Подчинение · F7", None),
            ("Ресурсы · F8", Some(1)),
            ("Инфраструктура · F9", None),
            ("Альянсы · F10", None),
        ];
        for (_i, (title, index)) in items.iter().enumerate() {
            let w = r.w - 16.0;
            let b = ui.add_sized(
                [w, 31.0],
                egui::Button::new(*title).selected(*index == Some(mode)),
            );
            if let Some(index) = index {
                if b.clicked() {
                    actions.push(Action::MapMode(*index));
                    h.map_palette = false;
                }
            } else {
                let b = b.on_hover_text("Режим карты будет добавлен позже.");
                if b.clicked() {
                    h.detail = Some((*title).into());
                    h.map_palette = false;
                }
            }
        }
        if ui
            .add_sized(
                [r.w - 16.0, 30.0],
                egui::Button::new("Показать всю карту · Home"),
            )
            .clicked()
        {
            actions.push(Action::Fit);
            h.map_palette = false;
        }
    });
    actions
}

pub fn draw_modal(ctx: &egui::Context, h: &mut Hud) -> Option<Action> {
    if !h.menu && h.detail.is_none() {
        return None;
    }
    let l = Layout::current();
    let width = (l.width - 24.0).min(450.0);
    let height = if h.menu { 355.0 } else { 220.0 };
    let r = Rect::new(
        (l.width - width) * 0.5,
        (l.height - height) * 0.5,
        width,
        height,
    );
    let mut result = None;
    show_area(ctx, "egui:modal", r, |ui| {
        let bg = egui::Rect::from_min_size(egui::pos2(r.x, r.y), egui::vec2(r.w, r.h));
        ui.painter()
            .rect_filled(bg, 0.0, egui::Color32::from_rgb(0, 0, 0));
        frame(ui, r, if h.menu { "МЕНЮ ИГРЫ" } else { "ДЕТАЛЬ" }, h);
        ui.allocate_space(egui::vec2(0.0, 44.0));
        if h.menu {
            let buttons = [
                ("Продолжить", 36.0),
                ("Сохранить игру", 34.0),
                ("Загрузить игру", 34.0),
                ("Перезапустить отображение карты", 34.0),
                ("В главное меню", 34.0),
            ];
            for (title, dh) in buttons {
                let b = ui.add_sized([r.w - 48.0, dh], egui::Button::new(title));
                if b.clicked() {
                    result = Some(match title {
                        "Продолжить" => Action::Resume,
                        "Сохранить игру" => Action::Save,
                        "Загрузить игру" => Action::Load,
                        "Перезапустить отображение карты" => Action::Reload,
                        _ => Action::MainMenu,
                    });
                    return;
                }
            }
        } else {
            let title = h.detail.clone().unwrap_or_default();
            ui.label(egui::RichText::new(&title).size(16.0).color(gold()));
            if let Some(target) = title.strip_prefix("Объявить войну: ") {
                ui.label(
                    egui::RichText::new("Подтвердить объявление войны?")
                        .size(13.0)
                        .color(text_color()),
                );
                if ui
                    .add_sized(
                        [ (r.w - 44.0) * 0.6, 32.0],
                        egui::Button::new("Объявить войну"),
                    )
                    .clicked()
                {
                    h.detail = None;
                    result = Some(Action::DeclareWar(target.into()));
                    return;
                }
            }
            if ui
                .add_sized([r.w - 128.0, 32.0], egui::Button::new("Закрыть"))
                .clicked()
            {
                h.detail = None;
            }
        }
        if ui
            .add_sized([110.0, 32.0], egui::Button::new("Закрыть"))
            .clicked()
        {
            h.detail = None;
            h.menu = false;
        }
    });
    result
}

pub fn draw_time_controls(
    ctx: &egui::Context,
    game: &crate::game::GameState,
) -> (bool, Option<u8>) {
    let r = Layout::current().time();
    let mut pause = false;
    let mut speed = None;
    show_area(ctx, "egui:time", r, |ui| {
        ui.painter()
            .rect_filled(r2e(r), 0.0, egui_theme::BASE);
        let date_rect = Rect::new(r.x + 4.0, r.y + 2.0, r.w - 82.0, r.h - 4.0);
        let dr = ui.allocate_rect(
            egui::Rect::from_min_size(
                egui::pos2(date_rect.x, date_rect.y),
                egui::vec2(date_rect.w, date_rect.h),
            ),
            egui::Sense::click(),
        );
        let months = [
            "янв", "фев", "мар", "апр", "май", "июн", "июл", "авг", "сен", "окт", "ноя", "дек",
        ];
        let month = months
            .get(game.date.month.saturating_sub(1) as usize)
            .unwrap_or(&"—");
        ui.painter().text(
            egui::pos2(date_rect.x + 2.0, date_rect.y + 2.0),
            egui::Align2::LEFT_TOP,
            &format!("{} {} {}", game.date.day, month, game.date.year),
            egui::FontId::proportional(12.0),
            text_color(),
        );
        if dr.clicked() {
            pause = true;
        }
        for n in 1..=5u8 {
            let b = ui.add_sized([12.0, r.h - 9.0], egui::Button::new(n.to_string()));
            if b.clicked() {
                speed = Some(n as u8);
            }
        }
    });
    (pause, speed)
}

pub fn draw_decisions(
    ctx: &egui::Context,
    h: &mut Hud,
    tag: Option<&str>,
    state: &crate::campaign::CampaignState,
) {
    if h.active != Some(Panel::Decisions) {
        return;
    }
    let Some(tag) = tag else {
        return;
    };
    let l = Layout::current();
    let pr = l.primary();
    let x = pr.x + 12.0;
    let width = pr.w - 24.0;
    let y = pr.y + 48.0;
    let bottom = pr.bottom() - 70.0;
    let r = Rect::new(x, y, width, (bottom - y).max(80.0));
    use crate::campaign::Scope;
    let pending: Vec<_> = state
        .pending
        .values()
        .filter(|e| matches!(&e.context.scope, Scope::Country(t) if t == tag))
        .collect();
    let blocked: Vec<_> = state
        .queue
        .values()
        .filter(|a| {
            a.blocked.is_some()
                && (matches!(&a.context.scope, Scope::Global)
                    || matches!(&a.context.scope, Scope::Country(t) if t == tag))
        })
        .collect();
    show_area(ctx, "egui:decisions", r, |ui| {
        ui.set_width(width);
        let half = (width - 6.0) * 0.5;
        ui.horizontal(|ui| {
            if ui
                .add_sized(
                    [half, 30.0],
                    egui::Button::new(format!("Решения ({})", h.decision_view.rows.len()))
                        .selected(!h.decision_view.events),
                )
                .clicked()
            {
                h.decision_view.events = false;
                h.scroll = 0;
            }
            if ui
                .add_sized(
                    [half, 30.0],
                    egui::Button::new(format!("События ({})", pending.len()))
                        .selected(h.decision_view.events),
                )
                .clicked()
            {
                h.decision_view.events = true;
                h.scroll = 0;
            }
        });
        ui.add_space(6.0);
        let pages = if !h.decision_view.events {
            let page_size = (((bottom - y - 38.0) / 142.0).floor() as usize).max(1);
            h.decision_view.rows.len().div_ceil(page_size).max(1)
        } else {
            (pending.len() + blocked.len()).max(1)
        };
        h.scroll = h.scroll.min(pages - 1);
        let footer_h = 34.0;
        let content_h = ((bottom - y) - 44.0 - footer_h).max(60.0);
        egui::ScrollArea::vertical()
            .max_height(content_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(width - 8.0);
                if !h.decision_view.events {
                    let page_size = (((bottom - y - 38.0) / 142.0).floor() as usize).max(1);
                    if h.decision_view.rows.is_empty() {
                        ui.label(
                            egui::RichText::new("Нет видимых решений и активных миссий.")
                                .size(12.0)
                                .color(muted()),
                        );
                    }
                    for row in h
                        .decision_view
                        .rows
                        .iter()
                        .skip(h.scroll * page_size)
                        .take(page_size)
                    {
                        section(ui, &format!("{} · {}", row.category, row.title), width - 8.0);
                        ui.add_space(3.0);
                        ui.label(egui::RichText::new(&row.description).size(11.0));
                        ui.label(
                            egui::RichText::new(&row.status).size(11.0).color(
                                if row.status.starts_with("Заблокировано") {
                                    egui::Color32::from_rgb(230, 130, 110)
                                } else {
                                    muted()
                                },
                            ),
                        );
                        if !row.button.is_empty() {
                            let b = ui.add_sized(
                                [ui.available_width(), 28.0],
                                egui::Button::new(&row.button).selected(row.selectable),
                            );
                            if b.clicked() && row.selectable {
                                h.decision_request = Some(row.id.clone());
                            }
                        }
                        ui.add_space(8.0);
                    }
                } else {
                    if pending.is_empty() && blocked.is_empty() {
                        ui.label(
                            egui::RichText::new("Нет ожидающих событий.")
                                .size(12.0)
                                .color(muted()),
                        );
                    }
                    if let Some(event) = pending.get(h.scroll) {
                        section(ui, &event.event, width - 8.0);
                        ui.add_space(4.0);
                        for (option, raw) in event.options.iter().enumerate() {
                            let name = crate::pdx::atom(raw, "name")
                                .map_or_else(|| format!("Вариант {}", option + 1), str::to_owned);
                            if ui
                                .add_sized([ui.available_width(), 30.0], egui::Button::new(name))
                                .clicked()
                            {
                                h.event_request = Some((event.id, option));
                            }
                        }
                    } else if let Some(a) = blocked.get(h.scroll.saturating_sub(pending.len())) {
                        section(ui, "СЦЕНАРИЙ ЗАБЛОКИРОВАН", width - 8.0);
                        ui.add_space(3.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "{}\n{}",
                                a.source,
                                a.blocked.as_deref().unwrap_or("")
                            ))
                            .size(11.0)
                            .color(muted()),
                        );
                    }
                }
            });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add_sized([40.0, 28.0], egui::Button::new("←")).clicked() {
                h.scroll = h.scroll.saturating_sub(1);
            }
            ui.label(
                egui::RichText::new(format!("{} / {}", h.scroll + 1, pages))
                    .size(12.0)
                    .color(muted()),
            );
            if ui.add_sized([40.0, 28.0], egui::Button::new("→")).clicked() {
                h.scroll = (h.scroll + 1).min(pages - 1);
            }
            if !h.notice.is_empty() {
                ui.label(
                    egui::RichText::new(&h.notice).size(10.0).color(gold()),
                );
            }
        });
    });
}

pub fn state_bounds() -> Rect {
    let l = Layout::current();
    let height = 353.0f32.min(l.height - l.top - 55.0);
    Rect::new(
        0.0,
        l.height - l.bottom - height,
        l.primary().w.min(420.0),
        height,
    )
}
