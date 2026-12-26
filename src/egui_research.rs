//! Open-source `egui` research slots and technology tree.
//! Uses the cached imported research catalogue, simulation rules and locally
//! imported HOI4 technology art; never grants technologies on its own.

use crate::egui_panel::{gold, green, muted, show_area, text_color};
use crate::egui_theme;
use crate::game::GameDate;
use crate::hoi_assets;
use crate::hoi_ui;
use crate::research::{CountryResearch, ResearchCatalogue, ResearchRules, ResearchWorld, Technology};
use crate::research_ui::{self, ResearchView};
use crate::ui_layout::Layout;
use vulkan::egui as egui;
use vulkan::prelude::*;
use std::collections::BTreeSet;

fn color(c: Color) -> egui::Color32 {
    egui::Color32::from_rgb(
        (c.r.clamp(0.0, 1.0) * 255.0) as u8,
        (c.g.clamp(0.0, 1.0) * 255.0) as u8,
        (c.b.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn r2e(r: Rect) -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(r.x, r.y), egui::vec2(r.w, r.h))
}

fn folder_label(folder: &str) -> &str {
    if folder.contains("doctrine") {
        "Доктрины"
    } else if folder.contains("infantry") {
        "Пехота"
    } else if folder.contains("support") {
        "Поддержка"
    } else if folder.contains("artillery") {
        "Артиллерия"
    } else if folder.contains("armour") || folder.contains("armor") {
        "Бронетехника"
    } else if folder.contains("naval") || folder.contains("ship") {
        "Флот"
    } else if folder.contains("air") {
        "Авиация"
    } else if folder.contains("industry") {
        "Промышленность"
    } else if folder.contains("engineer") || folder.contains("electronic") {
        "Электроника"
    } else if folder == "unplaced" {
        "Без координат"
    } else {
        folder
    }
}

fn tech_color(
    tech_id: &str,
    country: &CountryResearch,
    available: &BTreeSet<String>,
) -> egui::Color32 {
    if country.researched.contains(tech_id) {
        green()
    } else if country
        .slots
        .iter()
        .any(|s| s.active.as_ref().is_some_and(|a| a.tech_id == tech_id))
    {
        gold()
    } else if available.contains(tech_id) {
        text_color()
    } else {
        muted()
    }
}

fn tech_icon(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    id: &str,
    rect: egui::Rect,
    accent: egui::Color32,
) -> bool {
    if let Some(tex) = hoi_assets::egui_texture(ctx, "research", id) {
        ui.painter().image(
            tex,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        true
    } else {
        ui.painter().rect_filled(rect, 2.0, egui_theme::ROW);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "✦",
            egui::FontId::proportional((rect.height() * 0.55).max(10.0)),
            accent,
        );
        false
    }
}

fn frame(ui: &mut egui::Ui, r: Rect, title: &str, close: &mut bool) {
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
    let x = ui.allocate_rect(
        egui::Rect::from_min_size(o + egui::vec2(r.w - 35.0, 6.0), egui::vec2(27.0, 25.0)),
        egui::Sense::click(),
    );
    if x.clicked() {
        *close = true;
    }
}

fn progress(ui: &mut egui::Ui, rect: egui::Rect, fraction: f32) {
    ui.painter()
        .rect_filled(rect, 1.0, egui::Color32::from_rgb(22, 26, 27));
    let fill = rect.width() * fraction.clamp(0.0, 1.0);
    if fill > 0.0 {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, egui::vec2(fill, rect.height())),
            1.0,
            green(),
        );
    }
}

fn truncate(s: &str, width: f32, size: f32) -> String {
    let approx = (width / (size * 0.58).max(1.0)).floor().max(2.0) as usize;
    let mut out = s.chars().take(approx).collect::<String>();
    if s.chars().count() > approx && approx > 1 {
        out.pop();
        out.push('…');
    }
    out
}

fn draw_slots(
    ctx: &egui::Context,
    tag: Option<&str>,
    research: &mut ResearchWorld,
    catalogue: &ResearchCatalogue,
    rules: &ResearchRules,
    date: GameDate,
    view: &mut ResearchView,
) {
    let r = research_ui::bounds(view);
    let mut close = false;
    show_area(ctx, "egui:research:frame", r, |ui| {
        frame(ui, r, "ИССЛЕДОВАНИЯ", &mut close);
    });
    if close {
        view.open = false;
        return;
    }
    let Some(tag) = tag else {
        show_area(ctx, "egui:research:body", r, |ui| {
            ui.allocate_space(egui::vec2(0.0, 52.0));
            ui.label(egui::RichText::new("Выберите страну").size(14.0).color(muted()));
        });
        return;
    };
    let Some(country) = research.country(tag) else {
        return;
    };
    research_ui::refresh_estimates(view, country, catalogue, rules, date, tag);
    let active = country.slots.iter().filter(|s| s.active.is_some()).count();
    let total = if country.research_slots_known {
        country.slots.len().to_string()
    } else {
        "?".into()
    };
    show_area(
        ctx,
        "egui:research:slots:header",
        Rect::new(r.x + 4.0, r.y + 40.0, r.w - 8.0, 44.0),
        |ui| {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(format!("Занято ячеек: {active} / {total}"))
                    .size(14.0)
                    .color(gold()),
            );
        },
    );
    let list = Rect::new(r.x + 10.0, r.y + 84.0, r.w - 20.0, (r.h - 156.0).max(60.0));
    let mut cancel = None;
    show_area(ctx, "egui:research:slots:list", list, |ui| {
        egui::ScrollArea::vertical()
            .max_height(list.h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(list.w - 6.0);
                for (i, slot) in country.slots.iter().enumerate() {
                    let o = ui.cursor().min;
                    let row_h = 79.0;
                    let row = ui.allocate_rect(
                        egui::Rect::from_min_size(o, egui::vec2(list.w - 6.0, row_h)),
                        egui::Sense::click(),
                    );
                    ui.painter().rect_filled(
                        row.rect,
                        3.0,
                        if slot.active.is_some() {
                            egui_theme::ROW
                        } else if i % 2 == 1 {
                            egui::Color32::from_rgb(33, 39, 41)
                        } else {
                            egui_theme::BASE
                        },
                    );
                    let art = egui::Rect::from_min_size(
                        o + egui::vec2(10.0, 18.0),
                        egui::vec2(37.0, 39.0),
                    );
                    let accent = if slot.active.is_some() { gold() } else { muted() };
                    let pictured = slot
                        .active
                        .as_ref()
                        .is_some_and(|a| tech_icon(ui, ctx, &a.tech_id, art, accent));
                    if !pictured {
                        ui.painter()
                            .rect_stroke(art, 2.0, egui::Stroke::new(1.0_f32, accent));
                    }
                    let tx = o.x + 60.0;
                    let tw = (row.rect.right() - tx - 32.0).max(40.0);
                    if let Some(a) = &slot.active {
                        let tech = catalogue.technologies.get(&a.tech_id);
                        let name = tech.map_or(a.tech_id.as_str(), |t| t.name.as_str());
                        let total_cost = tech.map_or(1.0, |t| {
                            t.research_cost * rules.base_tech_cost * a.cost_coefficient
                        });
                        let eta = view
                            .estimates
                            .get(i)
                            .copied()
                            .flatten()
                            .map_or("—".into(), |d| {
                                format!(
                                    "{d} дн. · {}",
                                    date.after_days(d).map_or("—".into(), GameDate::display)
                                )
                            });
                        ui.painter().text(
                            egui::pos2(tx, o.y + 9.0),
                            egui::Align2::LEFT_TOP,
                            truncate(name, tw, 14.0),
                            egui::FontId::proportional(14.0),
                            text_color(),
                        );
                        ui.painter().text(
                            egui::pos2(tx, o.y + 33.0),
                            egui::Align2::LEFT_TOP,
                            format!("До завершения: {eta}"),
                            egui::FontId::proportional(11.0),
                            muted(),
                        );
                        progress(
                            ui,
                            egui::Rect::from_min_size(
                                egui::pos2(tx, o.y + row_h - 16.0),
                                egui::vec2(tw, 7.0),
                            ),
                            (a.progress / total_cost) as f32,
                        );
                    } else {
                        ui.painter().text(
                            egui::pos2(tx, o.y + 15.0),
                            egui::Align2::LEFT_TOP,
                            "Выбрать исследование",
                            egui::FontId::proportional(14.0),
                            gold(),
                        );
                        ui.painter().text(
                            egui::pos2(tx, o.y + 44.0),
                            egui::Align2::LEFT_TOP,
                            format!(
                                "Сохранено: {:.0} / {:.0} дн.",
                                slot.saved_days, rules.max_saved_days
                            ),
                            egui::FontId::proportional(11.0),
                            muted(),
                        );
                    }
                    let stop = egui::Rect::from_min_size(
                        o + egui::vec2(row.rect.width() - 30.0, 8.0),
                        egui::vec2(23.0, 23.0),
                    );
                    if slot.active.is_some()
                        && ui.allocate_rect(stop, egui::Sense::click()).clicked()
                    {
                        cancel = Some(i);
                    } else if row.clicked() {
                        view.preferred_slot = Some(i);
                        view.browsing = true;
                        view.scroll_rows = 0;
                    }
                    row.on_hover_text(
                        "Нажмите, чтобы открыть дерево технологий и выбрать исследование.",
                    );
                }
            });
    });
    if let Some(i) = cancel {
        if let Some(country) = research.countries.get_mut(tag) {
            country.cancel(i);
        }
    }
    show_area(
        ctx,
        "egui:research:slots:footer",
        Rect::new(r.x + 10.0, r.bottom() - 70.0, r.w - 20.0, 62.0),
        |ui| {
            if get_time() < view.completion_until && !view.completion_notice.is_empty() {
                ui.label(
                    egui::RichText::new(&view.completion_notice)
                        .size(11.0)
                        .color(green()),
                );
            } else if !view.notice.is_empty() {
                ui.label(egui::RichText::new(&view.notice).size(11.0).color(gold()));
            }
            if ui
                .add_sized(
                    [ui.available_width(), 31.0],
                    egui::Button::new("Открыть дерево технологий"),
                )
                .clicked()
            {
                view.browsing = true;
                view.scroll_rows = 0;
            }
        },
    );
}

/// Draw clipped parent links and technology cards in screen coordinates.
/// Returns the clicked technology id.
fn draw_tree(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    view: &mut ResearchView,
    tree: Rect,
    nodes: &[&Technology],
    country: &CountryResearch,
    catalogue: &ResearchCatalogue,
    rules: &ResearchRules,
    compact: bool,
) -> Option<String> {
    let origin = egui::pos2(tree.x, tree.y);
    let local = egui::Rect::from_min_size(origin, egui::vec2(tree.w, tree.h));
    let canvas = ui.allocate_rect(local, egui::Sense::click_and_drag());
    ui.painter()
        .rect_filled(local, 0.0, egui::Color32::from_rgb(19, 23, 24));
    if canvas.drag_delta() != egui::Vec2::ZERO {
        view.tree_pan += vec2(canvas.drag_delta().x, canvas.drag_delta().y);
    }
    thread_local! {
        static PINCH: std::cell::RefCell<Option<(egui::Pos2, f32)>> =
            const { std::cell::RefCell::new(None) };
    }
    let touches = vulkan::ui::touch_points();
    if touches.len() >= 2 {
        let (a, b) = (touches[0].1, touches[1].1);
        let center = egui::pos2((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
        let dist = (a - b).length().max(1.0);
        if r2e(tree).contains(center) {
            PINCH.with(|cell| {
                let mut last = cell.borrow_mut();
                if let Some((prev_center, prev_dist)) = *last {
                    view.tree_pan += vec2(center.x - prev_center.x, center.y - prev_center.y);
                    view.tree_zoom = (view.tree_zoom * dist / prev_dist).clamp(0.5, 1.8);
                }
                *last = Some((center, dist));
            });
        }
    } else {
        PINCH.with(|cell| *cell.borrow_mut() = None);
        let wheel = ctx.input(|i| i.raw_scroll_delta.y);
        if wheel != 0.0 && canvas.hovered() {
            view.tree_zoom = (view.tree_zoom * (wheel * 0.0015).exp()).clamp(0.5, 1.8);
        }
    }
    let zoom = view.tree_zoom.clamp(0.5, 1.8);
    let node_w = (if compact { 117.0 } else { 152.0 }) * zoom;
    let node_h = (if compact { 48.0 } else { 53.0 }) * zoom;
    let content_scale = zoom * if compact { 0.8 } else { 1.0 };
    let position = |t: &Technology| {
        view.layout
            .positions
            .get(&t.id)
            .copied()
            .unwrap_or_default()
            * content_scale
    };
    let coords = |pos: Vec2| -> Vec2 {
        (vec2(tree.x + 12.0, tree.y + 34.0) + view.tree_pan + pos).round()
    };
    let saved_clip = ui.clip_rect();
    ui.set_clip_rect(local);

    let mut selected = None;
    for tech in nodes {
        let dest = coords(position(tech));
        let parents: BTreeSet<_> = tech
            .prerequisites
            .iter()
            .chain(&tech.incoming_paths)
            .collect();
        for parent in parents {
            if let Some(p) = catalogue.technologies.get(parent).filter(|p| {
                view.layout.positions.contains_key(&p.id) && catalogue.displayed(&p.id, country)
            }) {
                let start = coords(position(p));
                let horizontal = view.layout.horizontal.contains(&tech.id);
                let (from, to) = if horizontal {
                    (
                        start + vec2(node_w, node_h * 0.5),
                        dest + vec2(0.0, node_h * 0.5),
                    )
                } else {
                    (
                        start + vec2(node_w * 0.5, node_h),
                        dest + vec2(node_w * 0.5, 0.0),
                    )
                };
                let line_color = if country.researched.contains(parent) {
                    green()
                } else {
                    color(hoi_ui::EDGE)
                };
                let stroke = egui::Stroke::new(1.8_f32, line_color);
                let elbow = if horizontal {
                    vec2((from.x + to.x) * 0.5, from.y)
                } else {
                    vec2(from.x, (from.y + to.y) * 0.5)
                };
                let elbow2 = if horizontal {
                    vec2(elbow.x, to.y)
                } else {
                    vec2(to.x, elbow.y)
                };
                let pts = [from, elbow, elbow2, to]
                    .into_iter()
                    .map(|p| egui::pos2(p.x, p.y))
                    .collect::<Vec<_>>();
                for w in pts.windows(2) {
                    ui.painter().line_segment([w[0], w[1]], stroke);
                }
            }
        }
    }
    for tech in nodes {
        let pos = coords(position(tech));
        let area = Rect::new(pos.x, pos.y, node_w, node_h);
        if !area.overlaps(&tree) {
            continue;
        }
        let done = country.researched.contains(&tech.id);
        let active = country
            .slots
            .iter()
            .any(|slot| slot.active.as_ref().is_some_and(|a| a.tech_id == tech.id));
        let accent = tech_color(&tech.id, country, &view.available);
        let is_selected = view.selected.as_deref() == Some(&tech.id);
        let r = r2e(area);
        ui.painter().rect_filled(
            r,
            2.0,
            if is_selected {
                egui::Color32::from_rgb(56, 63, 65)
            } else {
                egui::Color32::from_rgb(40, 46, 48)
            },
        );
        ui.painter().rect_stroke(
            r,
            2.0,
            egui::Stroke::new(if is_selected { 2.5_f32 } else { 1.0_f32 }, accent),
        );
        let badge = egui::Rect::from_min_size(
            r.min + egui::vec2(4.0, 4.0),
            egui::vec2((node_h - 8.0).min(41.0), (node_h - 8.0).min(41.0)),
        );
        let pictured = tech_icon(ui, ctx, &tech.id, badge, accent);
        let text_x = if pictured {
            badge.right() + 5.0
        } else {
            r.left() + 5.0
        };
        let text_w = (r.right() - text_x - 4.0).max(16.0);
        let name_size = ((if compact { 10.0 } else { 11.0 }) * zoom).max(7.0);
        let sub_size = (9.0 * zoom).max(7.0);
        ui.painter().text(
            egui::pos2(text_x, r.min.y + 16.0 * zoom),
            egui::Align2::LEFT_TOP,
            truncate(&tech.name, text_w, name_size),
            egui::FontId::proportional(name_size),
            text_color(),
        );
        let sub = format!(
            "{}  {}  {:.0}д.",
            tech.start_year,
            if done {
                "ГОТОВО"
            } else if active {
                "ИЗУЧАЕТСЯ"
            } else {
                "ТЕХНОЛОГИИ"
            },
            tech.research_cost * rules.base_tech_cost
        );
        ui.painter().text(
            egui::pos2(text_x, r.min.y + 32.0 * zoom),
            egui::Align2::LEFT_TOP,
            truncate(&sub, text_w, sub_size),
            egui::FontId::proportional(sub_size),
            accent,
        );
        let hit = ui.allocate_rect(r, egui::Sense::click());
        let tooltip = format!(
            "{}\n\nID: {} · {}\n{}\nГрафика: {}",
            tech.description,
            tech.id,
            tech.source,
            research_ui::effect_summary(tech),
            if pictured {
                "оригинальная"
            } else {
                "не импортирована"
            }
        );
        let hit = hit.on_hover_text(tooltip);
        if hit.clicked() {
            selected = Some(tech.id.clone());
        }
    }
    ui.set_clip_rect(saved_clip);
    selected
}

fn draw_browsing(
    ctx: &egui::Context,
    tag: Option<&str>,
    research: &mut ResearchWorld,
    catalogue: &ResearchCatalogue,
    rules: &ResearchRules,
    date: GameDate,
    view: &mut ResearchView,
) {
    let r = research_ui::bounds(view);
    let mut close = false;
    show_area(ctx, "egui:research:frame", r, |ui| {
        frame(ui, r, "ТЕХНОЛОГИИ", &mut close);
    });
    if close {
        view.browsing = false;
        return;
    }
    let Some(tag) = tag else {
        show_area(ctx, "egui:research:body", r, |ui| {
            ui.allocate_space(egui::vec2(0.0, 52.0));
            ui.label(egui::RichText::new("Выберите страну").size(14.0).color(muted()));
        });
        return;
    };
    let Some(country) = research.country(tag) else {
        return;
    };
    research_ui::refresh_estimates(view, country, catalogue, rules, date, tag);
    if view.tree_zoom == 0.0 {
        view.tree_zoom = 1.0;
    }
    let compact = Layout::current().compact;
    let folders = crate::research_layout::folders(catalogue);
    if folders.is_empty() {
        show_area(ctx, "egui:research:body", r, |ui| {
            ui.allocate_space(egui::vec2(0.0, 56.0));
            ui.label(
                egui::RichText::new("Технологии не загружены")
                    .size(13.0)
                    .color(muted()),
            );
        });
        return;
    }
    view.folder_index = view.folder_index.min(folders.len() - 1);
    let tabs = Rect::new(r.x + 10.0, r.y + 44.0, r.w - 20.0, 40.0);
    show_area(ctx, "egui:research:tabs", tabs, |ui| {
        egui::ScrollArea::horizontal().max_width(tabs.w).show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, name) in folders.iter().enumerate() {
                    let label = catalogue
                        .folder_names
                        .get(name)
                        .map_or_else(|| folder_label(name).to_owned(), String::clone);
                    if ui
                        .add_sized(
                            [112.0, 30.0],
                            egui::Button::new(truncate(&label, 98.0, 12.0))
                                .selected(view.folder_index == i),
                        )
                        .on_hover_text(name)
                        .clicked()
                    {
                        view.folder_index = i;
                        view.tree_pan = Vec2::ZERO;
                        view.scroll_rows = 0;
                        view.scroll_columns = 0;
                    }
                }
            });
        });
    });
    let folder = &folders[view.folder_index];
    let layout_key = format!("{}:{folder}", catalogue.fingerprint);
    if view.layout_key != layout_key {
        view.layout = crate::research_layout::build(catalogue, folder);
        view.layout_key = layout_key;
        view.selected = None;
        view.tree_pan = Vec2::ZERO;
    }
    let nodes: Vec<&Technology> = catalogue
        .folder_nodes
        .get(folder)
        .into_iter()
        .flatten()
        .filter_map(|id| catalogue.technologies.get(id))
        .filter(|t| {
            t.kind == crate::research::ResearchKind::Standard && catalogue.displayed(&t.id, country)
        })
        .collect();
    let details_h = if compact { 205.0 } else { 168.0 };
    let tree_top = tabs.bottom() + 6.0;
    let tree_h = (r.bottom() - details_h - tree_top - 8.0).max(60.0);
    let tree = Rect::new(r.x + 10.0, tree_top, r.w - 20.0, tree_h);
    let mut clicked = None;
    show_area(ctx, "egui:research:tree", tree, |ui| {
        clicked = draw_tree(
            ui,
            ctx,
            view,
            tree,
            &nodes,
            country,
            catalogue,
            rules,
            compact,
        );
    });
    if let Some(id) = clicked {
        view.selected = Some(id);
    }
    let mut command: Option<(usize, String)> = None;
    let detail = Rect::new(
        r.x + 10.0,
        tree.bottom() + 6.0,
        r.w - 20.0,
        r.bottom() - tree.bottom() - 10.0,
    );
    show_area(ctx, "egui:research:detail", detail, |ui| {
        let o = ui.cursor().min;
        let box_r = egui::Rect::from_min_size(o, egui::vec2(detail.w, detail.h));
        ui.painter()
            .rect_filled(box_r, 3.0, egui::Color32::from_rgb(36, 41, 41));
        ui.painter()
            .rect_stroke(box_r, 3.0, egui::Stroke::new(1.0_f32, egui_theme::ROW));
        ui.allocate_space(egui::vec2(0.0, 5.0));
        let mut available_slot = country.slots.iter().position(|s| s.active.is_none());
        if let Some(preferred) = view.preferred_slot {
            if country.slots.get(preferred).is_some() {
                available_slot = Some(preferred);
            } else {
                view.preferred_slot = None;
            }
        }
        let Some(selected) = view
            .selected
            .as_ref()
            .and_then(|id| catalogue.technologies.get(id))
        else {
            ui.label(
                egui::RichText::new("Выберите технологию в дереве")
                    .size(12.0)
                    .color(muted()),
            );
            return;
        };
        let prereq = if selected.prerequisites.is_empty() {
            "нет".into()
        } else {
            selected
                .prerequisites
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        let key = format!(
            "{tag}:{}:{}:{available_slot:?}:{}",
            country.revision,
            date.display(),
            selected.id
        );
        if view.preview_key != key {
            view.preview_active = None;
            view.preview_days = available_slot.and_then(|slot| {
                let mut sim = country.clone();
                sim.switch(slot, &selected.id, catalogue, rules, date).ok()?;
                view.preview_active = sim.slots[slot].active.clone();
                sim.estimated_days(slot, catalogue, rules, date)
            });
            view.preview_key = key;
        }
        let running = country
            .slots
            .iter()
            .position(|s| s.active.as_ref().is_some_and(|a| a.tech_id == selected.id));
        let preview_eta = running
            .and_then(|i| view.estimates.get(i).copied().flatten())
            .or(view.preview_days);
        let preview = preview_eta.map_or(
            if country.researched.contains(&selected.id) {
                "ИЗУЧЕНО".to_owned()
            } else {
                "НЕДОСТУПНО".to_owned()
            },
            |days| {
                format!(
                    "{} дн. / {}",
                    days,
                    date.after_days(days).map_or("?".to_owned(), GameDate::display)
                )
            },
        );
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&selected.name)
                    .size(if compact { 13.0 } else { 15.0 })
                    .color(gold()),
            );
            ui.label(
                egui::RichText::new(format!(
                    "· Год {} · Срок {}",
                    selected.start_year, preview
                ))
                .size(11.0)
                .color(text_color()),
            );
            if ui.small_button("×").clicked() {
                view.selected = None;
            }
        });
        let reason = catalogue
            .blocking_reason(&selected.id, country)
            .unwrap_or_default();
        if !compact {
            ui.label(
                egui::RichText::new(format!("Требуется: {prereq} · {}", reason))
                    .size(11.0)
                    .color(muted()),
            );
        }
        if let Some(slot) = available_slot {
            let ready = catalogue.can_research(&selected.id, country).is_ok();
            let label = if country.slots[slot].active.is_some() {
                format!("ЗАМЕНИТЬ · ЯЧЕЙКА {}", slot + 1)
            } else {
                format!("ИССЛЕДОВАТЬ · ЯЧЕЙКА {}", slot + 1)
            };
            let btn_w = (detail.w - 20.0).min(340.0);
            if ready {
                if ui
                    .add_sized([btn_w, 28.0], egui::Button::new(label))
                    .clicked()
                {
                    command = Some((slot, selected.id.clone()));
                }
            } else {
                ui.add_enabled(
                    false,
                    egui::Button::new("НЕДОСТУПНО").min_size(egui::vec2(btn_w, 28.0)),
                )
                .on_hover_text(reason.clone());
            }
        }
        let ahead = crate::research::years_ahead(selected, date);
        let bonus_line = if ahead > 0.0 {
            format!("Опережение: {ahead:.2} г. · штраф пересчитывается каждый день")
        } else {
            let active = running
                .and_then(|i| country.slots[i].active.as_ref())
                .or(view.preview_active.as_ref());
            active.map_or("Без штрафа за опережение".into(), |a| {
                format!(
                    "Эффективно: {:.2} дн./сутки",
                    crate::research::daily_speed(selected, country, a, rules, date)
                )
            })
        };
        ui.label(
            egui::RichText::new(bonus_line)
                .size(10.0)
                .color(if ahead > 0.0 { gold() } else { muted() }),
        );
        let summary = if !selected.description.is_empty() {
            selected.description.clone()
        } else {
            format!(
                "Открывает: {}",
                selected.unlocks.iter().cloned().collect::<Vec<_>>().join(", ")
            )
        };
        ui.label(
            egui::RichText::new(truncate(&summary, detail.w - 18.0, 11.0))
                .size(11.0)
                .color(muted()),
        );
        ui.label(
            egui::RichText::new("Эффекты и детали")
                .size(11.0)
                .color(gold()),
        )
        .on_hover_text(format!(
            "{}\n\nТребуется: {prereq}\nКатегории: {}\nИсточник: {}",
            research_ui::effect_summary(selected),
            selected
                .categories
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
            selected.source
        ));
        if !view.notice.is_empty() {
            ui.label(egui::RichText::new(&view.notice).size(11.0).color(gold()));
        }
    });
    if let Some((slot, id)) = command {
        let Some(c) = research.countries.get_mut(tag) else {
            return;
        };
        match c.switch(slot, &id, catalogue, rules, date) {
            Ok(()) => {
                view.notice = format!("Начато: {id}");
                view.browsing = false;
            }
            Err(error) => view.notice = error.into(),
        }
    }
}

pub fn draw(
    ctx: &egui::Context,
    tag: Option<&str>,
    research: &mut ResearchWorld,
    catalogue: &ResearchCatalogue,
    rules: &ResearchRules,
    date: GameDate,
    view: &mut ResearchView,
) {
    if !view.open {
        return;
    }
    egui_theme::style(ctx, Layout::current().compact);
    if view.browsing {
        draw_browsing(ctx, tag, research, catalogue, rules, date, view);
    } else {
        draw_slots(ctx, tag, research, catalogue, rules, date, view);
    }
}
