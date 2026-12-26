//! Open-source `egui` main menu, loading screen, country selection and settings.
//! The map texture is still painted underneath by the existing renderer as a
//! backdrop; all menus, buttons and flags use `egui` with imported HOI4 art.

use crate::egui_common::{
    color, gold, icon, muted, progress, show_area, text_color, truncate, window_frame,
};
use crate::egui_theme;
use crate::hoi_ui;
use crate::ui_layout::Layout;
use crate::world::World;
use crate::{game, warfare, Screen};
use vulkan::egui as egui;
use vulkan::prelude::*;

fn button(ui: &mut egui::Ui, r: egui::Rect, label: &str, active: bool) -> bool {
    let resp = ui.allocate_rect(r, egui::Sense::click());
    ui.painter().rect_filled(
        r,
        3.0,
        if active {
            egui::Color32::from_rgb(97, 79, 51)
        } else {
            egui_theme::ROW
        },
    );
    ui.painter().rect_stroke(
        r,
        3.0,
        egui::Stroke::new(
            if active { 2.0_f32 } else { 1.0_f32 },
            if active { gold() } else { color(hoi_ui::EDGE) },
        ),
    );
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        truncate(label, r.width() - 10.0, 14.0),
        egui::FontId::proportional(14.0),
        if active { gold() } else { text_color() },
    );
    resp.clicked()
}

fn flag(ui: &mut egui::Ui, ctx: &egui::Context, tag: &str, r: egui::Rect) {
    if !icon(ui, ctx, "flags", tag, r) {
        ui.painter().rect_filled(r, 2.0, egui_theme::BASE);
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            tag,
            egui::FontId::proportional(10.0),
            gold(),
        );
    }
}

pub fn draw_loading(ctx: &egui::Context, stage: &str, fraction: f32) {
    egui_theme::style(ctx, Layout::current().compact);
    let full = Rect::new(0.0, 0.0, screen_width(), screen_height());
    show_area(ctx, "egui:menu:loading", full, |ui| {
        let o = ui.cursor().min;
        ui.allocate_rect(
            egui::Rect::from_min_size(o, egui::vec2(full.w, full.h)),
            egui::Sense::click(),
        );
        let x = (full.w - 440.0).max(32.0) * 0.5;
        ui.painter().text(
            o + egui::vec2(x, full.h * 0.4),
            egui::Align2::LEFT_TOP,
            "HOI4 MOBILE",
            egui::FontId::proportional(36.0),
            gold(),
        );
        ui.painter().text(
            o + egui::vec2(x, full.h * 0.4 + 24.0),
            egui::Align2::LEFT_TOP,
            truncate(stage, (full.w - 2.0 * x).max(40.0), 14.0),
            egui::FontId::proportional(14.0),
            text_color(),
        );
        progress(
            ui,
            egui::Rect::from_min_size(
                o + egui::vec2(x, full.h * 0.4 + 76.0),
                egui::vec2((full.w - 2.0 * x).min(440.0), 10.0),
            ),
            fraction,
            gold(),
        );
    });
}

pub fn draw_main_menu(
    ctx: &egui::Context,
    can_continue: bool,
    date: game::GameDate,
    load: &mut bool,
) -> Screen {
    egui_theme::style(ctx, Layout::current().compact);
    let compact = screen_width() < 760.0;
    let full = Rect::new(0.0, 0.0, screen_width(), screen_height());
    let mut next = Screen::MainMenu;
    show_area(ctx, "egui:menu:main", full, |ui| {
        let o = ui.cursor().min;
        ui.allocate_rect(
            egui::Rect::from_min_size(o, egui::vec2(full.w, full.h)),
            egui::Sense::click(),
        );
        let x = if compact { 22.0 } else { 72.0 };
        let width = if compact { (full.w - 44.0).min(360.0) } else { 350.0 };
        ui.painter().text(
            o + egui::vec2(x, if compact { 96.0 } else { 112.0 }),
            egui::Align2::LEFT_TOP,
            "HOI4 MOBILE",
            egui::FontId::proportional(if compact { 37.0 } else { 51.0 }),
            gold(),
        );
        ui.painter().text(
            o + egui::vec2(x + 3.0, if compact { 127.0 } else { 151.0 }),
            egui::Align2::LEFT_TOP,
            "ГЛОБАЛЬНАЯ СТРАТЕГИЯ",
            egui::FontId::proportional(16.0),
            text_color(),
        );
        let y = if compact { 167.0 } else { 198.0 };
        let panel = egui::Rect::from_min_size(
            o + egui::vec2(x - 10.0, y - 12.0),
            egui::vec2(width + 20.0, 320.0),
        );
        ui.painter().rect_filled(panel, 4.0, egui_theme::PANEL);
        ui.painter().rect_stroke(panel, 4.0, egui::Stroke::new(1.0_f32, gold()));
        let items = [
            ("Одиночная игра", can_continue, true),
            ("Продолжить кампанию", false, can_continue),
            ("Сетевая игра (не реализована)", false, false),
            ("Настройки", false, true),
            ("Загрузить сохранение", false, true),
        ];
        for (i, (label, _, enabled)) in items.into_iter().enumerate() {
            let r = egui::Rect::from_min_size(
                o + egui::vec2(x, y + i as f32 * 55.0),
                egui::vec2(width, 45.0),
            );
            let clicked = if enabled {
                button(ui, r, label, false)
            } else {
                ui.allocate_rect(r, egui::Sense::hover())
                    .on_hover_text(if i == 1 {
                        "Кампания ещё не начата. Выберите страну в одиночной игре."
                    } else {
                        "Мультиплеер пока не подключён."
                    });
                ui.painter().rect_filled(r, 3.0, egui_theme::BASE);
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    truncate(label, r.width() - 10.0, 13.0),
                    egui::FontId::proportional(13.0),
                    muted(),
                );
                false
            };
            if clicked {
                match i {
                    0 => next = Screen::CountrySelect,
                    1 => next = Screen::MapViewer,
                    3 => next = Screen::Settings,
                    4 => *load = true,
                    _ => {}
                }
            }
        }
        ui.painter().text(
            o + egui::vec2(x, full.h - 54.0),
            egui::Align2::LEFT_TOP,
            format!("{} · КАМПАНИЯ", date.year),
            egui::FontId::proportional(16.0),
            gold(),
        );
        ui.painter().text(
            o + egui::vec2(x, full.h - 28.0),
            egui::Align2::LEFT_TOP,
            "Независимый прототип · Rust / Android",
            egui::FontId::proportional(12.0),
            muted(),
        );
    });
    next
}

#[allow(clippy::too_many_arguments)]
pub fn draw_country_select(
    ctx: &egui::Context,
    world: &World,
    military: &warfare::Warfare,
    selected_country: &mut Option<String>,
    page: &mut usize,
    date: &mut game::GameDate,
    bookmarks: &[game::GameDate],
    load_error: &str,
    retry_requested: &mut bool,
) -> Screen {
    egui_theme::style(ctx, Layout::current().compact);
    let compact = screen_width() < 760.0;
    let full = Rect::new(0.0, 0.0, screen_width(), screen_height());
    let mut next = Screen::CountrySelect;
    show_area(ctx, "egui:menu:country", full, |ui| {
        let o = ui.cursor().min;
        ui.allocate_rect(
            egui::Rect::from_min_size(o, egui::vec2(full.w, full.h)),
            egui::Sense::click(),
        );
        let width = full.w;
        let height = full.h;
        ui.painter().text(
            o + egui::vec2(24.0, 42.0),
            egui::Align2::LEFT_TOP,
            "ВЫБОР СТРАНЫ",
            egui::FontId::proportional(26.0),
            gold(),
        );
        if button(
            ui,
            egui::Rect::from_min_size(o + egui::vec2(width - 108.0, 15.0), egui::vec2(86.0, 31.0)),
            "Назад",
            false,
        ) || is_key_pressed(KeyCode::Escape)
        {
            next = Screen::MainMenu;
            return;
        }
        let section = egui::Rect::from_min_size(
            o + egui::vec2(24.0, 61.0),
            egui::vec2((width - 225.0).max(50.0), 23.0),
        );
        ui.painter().rect_filled(section, 0.0, egui_theme::BASE);
        ui.painter().text(
            section.min + egui::vec2(7.0, 3.0),
            egui::Align2::LEFT_TOP,
            "СЦЕНАРИЙ",
            egui::FontId::proportional(13.0),
            gold(),
        );
        let dates: Vec<_> = bookmarks
            .iter()
            .filter(|d| matches!(d.year, 1936 | 1939))
            .copied()
            .collect();
        let date_btn = egui::Rect::from_min_size(
            o + egui::vec2(width - 192.0, 58.0),
            egui::vec2(168.0, 28.0),
        );
        if button(ui, date_btn, &format!("{} ▸", date.display()), false) && dates.len() > 1 {
            let pos = dates
                .iter()
                .position(|d| d == date)
                .map_or(0, |i| (i + 1) % dates.len());
            *date = dates[pos];
        }
        let tags = crate::ordered_country_tags(world);
        if tags.is_empty() || !load_error.is_empty() {
            let card_width = (width - 32.0).min(800.0);
            let card = egui::Rect::from_min_size(
                o + egui::vec2((width - card_width) * 0.5, 106.0),
                egui::vec2(card_width, (height - 132.0).clamp(150.0, 300.0)),
            );
            ui.painter().rect_filled(card, 4.0, egui_theme::PANEL);
            ui.painter().rect_stroke(card, 4.0, egui::Stroke::new(1.0_f32, gold()));
            ui.painter().text(
                card.min + egui::vec2(16.0, 15.0),
                egui::Align2::LEFT_TOP,
                if load_error.is_empty() {
                    "Страны не найдены"
                } else {
                    "Не удалось загрузить карту"
                },
                egui::FontId::proportional(if card.width() < 420.0 { 18.0 } else { 20.0 }),
                gold(),
            );
            let msg = if load_error.is_empty() {
                "В данных выбранного сценария нет стран."
            } else {
                load_error
            };
            ui.painter().text(
                card.min + egui::vec2(16.0, 62.0),
                egui::Align2::LEFT_TOP,
                truncate(msg, card.width() - 32.0, 15.0),
                egui::FontId::proportional(15.0),
                text_color(),
            );
            let retry = egui::Rect::from_min_size(
                card.min + egui::vec2(16.0, card.height() - 52.0),
                egui::vec2((card.width() - 32.0).min(260.0), 34.0),
            );
            if button(ui, retry, "Повторить загрузку", false) {
                *retry_requested = true;
            }
            return;
        }
        if !selected_country.as_ref().is_some_and(|t| tags.contains(t)) {
            *selected_country = tags.first().cloned();
        }
        let grid_width = if compact { width - 32.0 } else { width - 390.0 };
        let cols = if compact { 2 } else { 3 };
        let rows = if compact { 3 } else { 4 };
        let per = cols * rows;
        let pages = tags.len().div_ceil(per).max(1);
        *page = (*page).min(pages - 1);
        let cw = (grid_width - 12.0 * (cols - 1) as f32) / cols as f32;
        let ch = if compact { 56.0 } else { 74.0 };
        for (slot, tag) in tags.iter().skip(*page * per).take(per).enumerate() {
            let r = egui::Rect::from_min_size(
                o + egui::vec2(
                    16.0 + (slot % cols) as f32 * (cw + 12.0),
                    106.0 + (slot / cols) as f32 * (ch + 10.0),
                ),
                egui::vec2(cw, ch),
            );
            let chosen = selected_country.as_deref() == Some(tag);
            let resp = ui.allocate_rect(r, egui::Sense::click());
            ui.painter().rect_filled(
                r,
                2.0,
                if chosen {
                    egui::Color32::from_rgb(97, 79, 51)
                } else if slot % 2 == 1 {
                    egui::Color32::from_rgb(33, 39, 41)
                } else {
                    egui_theme::ROW
                },
            );
            ui.painter().rect_stroke(
                r,
                2.0,
                egui::Stroke::new(
                    if chosen { 2.0_f32 } else { 1.0_f32 },
                    if chosen { gold() } else { color(hoi_ui::EDGE) },
                ),
            );
            flag(
                ui,
                ctx,
                tag,
                egui::Rect::from_min_size(r.min + egui::vec2(9.0, 12.0), egui::vec2(47.0, 30.0)),
            );
            ui.painter().text(
                r.min + egui::vec2(67.0, 12.0),
                egui::Align2::LEFT_TOP,
                truncate(crate::country_display_name(tag), cw - 74.0, if compact { 12.0 } else { 15.0 }),
                egui::FontId::proportional(if compact { 12.0 } else { 15.0 }),
                text_color(),
            );
            if !compact {
                ui.painter().text(
                    r.min + egui::vec2(67.0, 40.0),
                    egui::Align2::LEFT_TOP,
                    tag,
                    egui::FontId::proportional(11.0),
                    muted(),
                );
            }
            if resp.clicked() {
                *selected_country = Some(tag.clone());
            }
        }
        let py = 106.0 + rows as f32 * (ch + 10.0) + 6.0;
        if button(
            ui,
            egui::Rect::from_min_size(o + egui::vec2(16.0, py), egui::vec2(38.0, 28.0)),
            "◀",
            false,
        ) {
            *page = page.saturating_sub(1);
        }
        ui.painter().text(
            o + egui::vec2(65.0, py + 4.0),
            egui::Align2::LEFT_TOP,
            format!("{} / {pages}", *page + 1),
            egui::FontId::proportional(13.0),
            text_color(),
        );
        if button(
            ui,
            egui::Rect::from_min_size(o + egui::vec2(grid_width - 22.0, py), egui::vec2(38.0, 28.0)),
            "▶",
            false,
        ) {
            *page = (*page + 1).min(pages - 1);
        }
        let info = if compact {
            egui::Rect::from_min_size(
                o + egui::vec2(16.0, py + 42.0),
                egui::vec2(width - 32.0, (height - py - 126.0).min(245.0)),
            )
        } else {
            egui::Rect::from_min_size(
                o + egui::vec2(width - 350.0, 106.0),
                egui::vec2(325.0, height - 212.0),
            )
        };
        ui.painter().rect_filled(info, 4.0, egui_theme::PANEL);
        ui.painter().rect_stroke(info, 4.0, egui::Stroke::new(1.0_f32, gold()));
        let tag = selected_country.as_deref().unwrap_or("");
        let economy = world.country_economy(tag).unwrap_or_default();
        let header = egui::Rect::from_min_size(
            info.min + egui::vec2(4.0, 4.0),
            egui::vec2(info.width() - 8.0, 36.0),
        );
        ui.painter().rect_filled(header, 3.0, egui::Color32::from_rgb(30, 36, 38));
        ui.painter().text(
            header.min + egui::vec2(8.0, 6.0),
            egui::Align2::LEFT_TOP,
            crate::country_display_name(tag),
            egui::FontId::proportional(16.0),
            text_color(),
        );
        let n = military
            .divisions
            .values()
            .filter(|d| d.country == tag && !d.destroyed)
            .count();
        flag(
            ui,
            ctx,
            tag,
            egui::Rect::from_min_size(info.min + egui::vec2(14.0, 51.0), egui::vec2(63.0, 40.0)),
        );
        let divisions_text = if n == 0
            && military
                .countries
                .get(tag)
                .is_some_and(|a| !a.history_errors.is_empty())
        {
            "ошибка загрузки".to_owned()
        } else {
            n.to_string()
        };
        let div_rect = egui::Rect::from_min_size(
            info.min + egui::vec2(92.0, 56.0),
            egui::vec2((info.width() - 103.0).max(20.0), 30.0),
        );
        let div_resp = ui.allocate_rect(div_rect, egui::Sense::hover());
        ui.painter().text(
            div_rect.min,
            egui::Align2::LEFT_TOP,
            truncate(
                &format!("Дивизии: {} · Регионы: {}", divisions_text, economy.states),
                div_rect.width(),
                13.0,
            ),
            egui::FontId::proportional(13.0),
            gold(),
        );
        if let Some(army) = military
            .countries
            .get(tag)
            .filter(|a| !a.history_errors.is_empty())
        {
            div_resp.on_hover_text(format!(
                "Ошибка загрузки армии\n{}\nПодробности: data/hoi4/military-import-report.json",
                army.history_errors.join("\n")
            ));
        }
        ui.painter().text(
            info.min + egui::vec2(14.0, 106.0),
            egui::Align2::LEFT_TOP,
            truncate(
                &format!(
                    "Фабрики {}   Заводы {}   Верфи {}",
                    economy.civilian_factories, economy.military_factories, economy.dockyards
                ),
                info.width() - 28.0,
                13.0,
            ),
            egui::FontId::proportional(13.0),
            text_color(),
        );
        if info.height() > 210.0 {
            let sec = egui::Rect::from_min_size(
                info.min + egui::vec2(11.0, 148.0),
                egui::vec2(info.width() - 22.0, 23.0),
            );
            ui.painter().rect_filled(sec, 0.0, egui_theme::BASE);
            ui.painter().text(
                sec.min + egui::vec2(7.0, 3.0),
                egui::Align2::LEFT_TOP,
                "ЛИДЕР И ПРАВИТЕЛЬСТВО",
                egui::FontId::proportional(13.0),
                gold(),
            );
            let portrait = egui::Rect::from_min_size(
                info.min + egui::vec2(22.0, 184.0),
                egui::vec2(58.0, 75.0),
            );
            let country_portrait = format!("country_{tag}");
            if !icon(ui, ctx, "portraits", &country_portrait, portrait) {
                ui.painter().rect_filled(portrait, 2.0, egui_theme::BASE);
                ui.painter().text(
                    portrait.center(),
                    egui::Align2::CENTER_CENTER,
                    "★",
                    egui::FontId::proportional(24.0),
                    muted(),
                );
            }
            ui.painter().text(
                info.min + egui::vec2(100.0, 187.0),
                egui::Align2::LEFT_TOP,
                "Политическая система",
                egui::FontId::proportional(13.0),
                text_color(),
            );
            ui.painter().text(
                info.min + egui::vec2(100.0, 215.0),
                egui::Align2::LEFT_TOP,
                "Н/Д",
                egui::FontId::proportional(11.0),
                gold(),
            );
            if info.height() > 340.0 {
                ui.painter().text(
                    info.min + egui::vec2(14.0, info.height() - 91.0),
                    egui::Align2::LEFT_TOP,
                    "Исторические национальные фокусы: загружаются из common/national_focus",
                    egui::FontId::proportional(11.0),
                    muted(),
                );
                ui.painter().text(
                    info.min + egui::vec2(14.0, info.height() - 49.0),
                    egui::Align2::LEFT_TOP,
                    "Сложность: стандартная",
                    egui::FontId::proportional(11.0),
                    muted(),
                );
            }
        }
        let bw = if compact { width - 32.0 } else { 300.0 };
        if button(
            ui,
            egui::Rect::from_min_size(
                o + egui::vec2((width - bw) * 0.5, height - 78.0),
                egui::vec2(bw, 48.0),
            ),
            "НАЧАТЬ ИГРУ",
            true,
        ) {
            next = Screen::MapViewer;
        }
    });
    next
}

pub fn draw_settings(ctx: &egui::Context) -> Screen {
    egui_theme::style(ctx, Layout::current().compact);
    let full = Rect::new(0.0, 0.0, screen_width(), screen_height());
    let mut next = Screen::Settings;
    show_area(ctx, "egui:menu:settings", full, |ui| {
        let o = ui.cursor().min;
        ui.allocate_rect(
            egui::Rect::from_min_size(o, egui::vec2(full.w, full.h)),
            egui::Sense::click(),
        );
        let w = (full.w - 40.0).min(660.0);
        let r = egui::Rect::from_min_size(
            o + egui::vec2(20.0, 28.0),
            egui::vec2(w, (full.h - 106.0).max(360.0)),
        );
        let mut close = is_key_pressed(KeyCode::Escape)
            || button(
                ui,
                egui::Rect::from_min_size(
                    o + egui::vec2(20.0, full.h - 61.0),
                    egui::vec2(180.0, 38.0),
                ),
                "Назад",
                false,
            );
        let rv = Rect::new(r.min.x, r.min.y, r.width(), r.height());
        window_frame(ui, rv, "НАСТРОЙКИ", &mut close);
        if close {
            next = Screen::MainMenu;
        }
        let sec = egui::Rect::from_min_size(
            o + egui::vec2(32.0, 83.0),
            egui::vec2(w - 24.0, 23.0),
        );
        ui.painter().rect_filled(sec, 0.0, egui_theme::BASE);
        ui.painter().text(
            sec.min + egui::vec2(7.0, 3.0),
            egui::Align2::LEFT_TOP,
            "ОТОБРАЖЕНИЕ",
            egui::FontId::proportional(13.0),
            gold(),
        );
        for (i, text) in [
            "Интерфейс автоматически подстраивается под размер окна.",
            "Звук: системный (настройка будет добавлена)",
            "Графика: Vulkan/wgpu, адаптивный интерфейс",
        ]
        .into_iter()
        .enumerate()
        {
            ui.painter().text(
                o + egui::vec2(35.0, 119.0 + i as f32 * 40.0),
                egui::Align2::LEFT_TOP,
                truncate(text, w - 36.0, 13.0),
                egui::FontId::proportional(13.0),
                text_color(),
            );
        }
        let sec2 = egui::Rect::from_min_size(
            o + egui::vec2(32.0, 257.0),
            egui::vec2(w - 24.0, 23.0),
        );
        ui.painter().rect_filled(sec2, 0.0, egui_theme::BASE);
        ui.painter().text(
            sec2.min + egui::vec2(7.0, 3.0),
            egui::Align2::LEFT_TOP,
            "ЛОКАЛЬНЫЕ ДАННЫЕ",
            egui::FontId::proportional(13.0),
            gold(),
        );
        for (i, text) in [
            "Данные игры: data/hoi4 рядом с Cargo.toml",
            "Карта: map/provinces.bmp и map/definition.csv",
            "Состав стран: common и history",
            "Флаги: gfx/flags/*.tga (необязательно)",
            "Автоматический выбор папки пока не реализован.",
        ]
        .into_iter()
        .enumerate()
        {
            ui.painter().text(
                o + egui::vec2(37.0, 296.0 + i as f32 * 30.0),
                egui::Align2::LEFT_TOP,
                truncate(text, w - 34.0, 13.0),
                egui::FontId::proportional(13.0),
                text_color(),
            );
        }
    });
    next
}
