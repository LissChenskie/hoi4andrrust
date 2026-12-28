//! Open-source `egui` campaign shell: top bar with country metrics,
//! horizontal tab row, service buttons, bottom army dock and map mode buttons.
//! Control arrangement follows the legacy HOI4-like layout (see
//! `ui_layout`); all interactions emit `campaign_ui::Action`s.

use crate::campaign_ui::{Action, Hud, Panel};
use crate::egui_theme;
use crate::hoi_assets;
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::Rect;

fn show_area(ctx: &egui::Context, id: &'static str, r: egui::Rect, f: impl FnOnce(&mut egui::Ui)) {
    egui::Area::new(id.into())
        .fixed_pos(r.min)
        .constrain_to(r)
        .show(ctx, f);
}

/// Top bar: country flag/name and metric tiles (power, stability, war
/// support, manpower, factories, fuel, convoys, command, XP).
fn top_bar(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    h: &Hud,
    tag: Option<&str>,
    world: &World,
    w: &Warfare,
    actions: &mut Vec<Action>,
) {
    if Layout::current().compact {
        ui.add_space(40.0);
    }
    if let Some(tag) = tag {
        ui.horizontal(|ui| {
            if let Some(id) = hoi_assets::egui_texture(ctx, "flags", tag) {
                ui.image((id, egui::vec2(45.0, 27.0)));
            }
            ui.label(crate::country_display_name(tag));
        });
    }
    let economy = tag.and_then(|t| world.country_economy(t)).unwrap_or_default();
    let army = tag.and_then(|t| w.countries.get(t));
    let support = tag.and_then(|t| w.logistics.countries.get(t));
    let political = h.politics.as_ref().filter(|p| tag.is_some_and(|t| p.tag.as_str() == t));
    let power = political.and_then(|p| p.values.power);
    let stability = political.and_then(|p| p.values.stability);
    let war_support = political.and_then(|p| p.values.war_support);
    let manpower = army.map_or(0, |a| a.manpower_pool);
    let factories = economy.civilian_factories + economy.military_factories + economy.dockyards;
    let metrics: Vec<(&'static str, String, Option<Action>)> = vec![
        ("power", power.map_or_else(|| "—".into(), |v| format!("{v:.0}")), None),
        ("stability", stability.map_or_else(|| "—".into(), |v| format!("{:.0}%", v * 100.)), None),
        ("war_support", war_support.map_or_else(|| "—".into(), |v| format!("{:.0}%", v * 100.)), None),
        ("manpower", manpower.to_string(), None),
        ("factories", factories.to_string(), None),
        ("fuel", support.map_or_else(|| "—".into(), |c| format!("{:.0}/{:.0}", c.fuel, c.fuel_capacity)), Some(Action::Open(Panel::Air))),
        ("convoys", support.map_or_else(|| "—".into(), |c| format!("{:.0}/{:.0}", c.convoys, c.convoys)), Some(Action::Open(Panel::Air))),
        ("command", tag.and_then(|t| w.countries.get(t)).and_then(|c| c.command_power).map_or_else(|| "—".into(), |p| format!("{p:.1}")), None),
        ("xp", tag.and_then(|t| w.countries.get(t)).map_or_else(|| "—".into(), |a| format!("{:.0}", a.army_xp)), None),
    ];
    ui.horizontal(|ui| {
        for (_, value, action) in metrics {
            let response = ui.button(format!("{value}"));
            if let Some(action) = action {
                if response.clicked() {
                    actions.push(action);
                }
            }
        }
    });
}

/// Original HOI4 interface icon keys (local read-only art under `data/hoi4/ui/equipment`).
fn nav_icon(panel: Panel) -> &'static str {
    match panel {
        Panel::Politics => "FOCUS_FILTER_POLITICAL",
        Panel::Decisions => "topbar_decisionview_button",
        Panel::Research => "topbar_technology",
        Panel::Diplomacy => "topbar_diplomacy",
        Panel::Trade => "topbar_trade_button",
        Panel::Construction => "construction_button",
        Panel::Production => "topbar_production",
        Panel::Recruitment => "deployment_button",
        Panel::Logistics => "supply_hub_icon_strip",
        Panel::Agency => "topbar_intelligence",
        Panel::Officer => "staff_office_button",
        Panel::Focus => "ongoing_focus_goal_icon",
        Panel::Army => "armyoverview_button",
        Panel::Navy => "navyoverview_button",
        Panel::Air => "airoverview_button",
    }
}

fn hotkey(panel: Panel) -> String {
    panel.binding().map_or_else(String::new, |(key, shift)| {
        let name = format!("{key:?}");
        let name = name
            .strip_prefix("Key")
            .or_else(|| name.strip_prefix("Digit"))
            .unwrap_or(&name);
        if shift {
            format!("Shift + {name}")
        } else {
            name.to_owned()
        }
    })
}

/// One HOI4-style top tab with its imported icon, short caption and tooltip.
fn icon_tab(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    o: egui::Pos2,
    r: Rect,
    key: &'static str,
    title: &str,
    caption: Option<&str>,
    active: bool,
) -> bool {
    let rect = egui::Rect::from_min_size(o + egui::vec2(r.x, r.y), egui::vec2(r.w, r.h));
    let response = ui.allocate_rect(rect, egui::Sense::click());
    let bg = if active {
        egui::Color32::from_rgb(92, 82, 57)
    } else if response.hovered() {
        egui::Color32::from_rgb(64, 72, 72)
    } else {
        egui_theme::PANEL
    };
    ui.painter().rect_filled(rect, 2.0, bg);
    ui.painter().rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(
            1.0_f32,
            if active {
                crate::egui_common::gold()
            } else {
                egui_theme::ROW
            },
        ),
    );
    let accent = if active {
        crate::egui_common::gold()
    } else {
        egui_theme::TEXT
    };
    let show_caption = caption.is_some() && r.h >= 28.0 && r.w >= 32.0;
    let icon_size = (if show_caption { r.h - 13.0 } else { r.h - 6.0 })
        .min(r.w - 4.0)
        .max(8.0);
    let icon_rect = egui::Rect::from_min_size(
        egui::pos2(rect.center().x - icon_size * 0.5, rect.min.y + 3.0),
        egui::vec2(icon_size, icon_size),
    );
    if let Some(tex) = hoi_assets::egui_texture(ctx, "equipment", key) {
        ui.painter().image(
            tex,
            icon_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else if let Some(label) = caption {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(8.0),
            accent,
        );
    }
    if show_caption {
        if let Some(label) = caption {
            ui.painter().text(
                egui::pos2(rect.center().x, rect.max.y - 1.0),
                egui::Align2::CENTER_BOTTOM,
                label,
                egui::FontId::proportional(8.0),
                if active {
                    crate::egui_common::gold()
                } else {
                    crate::egui_common::muted()
                },
            );
        }
    }
    response.on_hover_text(title).clicked()
}

/// Horizontal tab row (`Panel::NAV`) plus Army/Navy/Air/Menu buttons.
fn nav(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    l: Layout,
    h: &Hud,
    actions: &mut Vec<Action>,
) {
    // Tab rectangles are already in screen coordinates; do not offset them by
    // the area's cursor position (which includes egui layout spacing).
    let o = egui::pos2(0.0, 0.0);
    let nav_y = if l.compact { 70.0 } else { 35.0 * l.scale };
    let nav_h = (l.top - nav_y - 4.0).max(20.0);
    let nav_start = if l.compact { 4.0 } else { 7.0 };
    let nav_w = if l.compact {
        (l.width - 8.0) / Panel::NAV.len() as f32
    } else {
        55.0 * l.scale
    };
    for (i, panel) in Panel::NAV.iter().enumerate() {
        let key = hotkey(*panel);
        let title = if key.is_empty() {
            panel.title().to_owned()
        } else {
            format!("{} · {key}", panel.title())
        };
        let r = Rect::new(nav_start + i as f32 * nav_w, nav_y, nav_w - 2.0, nav_h);
        let caption = if l.compact { None } else { Some(panel.short()) };
        if icon_tab(
            ui,
            ctx,
            o,
            r,
            nav_icon(*panel),
            &title,
            caption,
            h.active == Some(*panel),
        ) {
            actions.push(Action::Open(*panel));
        }
    }
    if !l.compact {
        let x = l.width - 185.0 * l.scale;
        let size = nav_h;
        let service = [
            (Panel::Army, "Сухопутные войска"),
            (Panel::Navy, "Флот"),
            (Panel::Air, "Авиация"),
        ];
        for (i, (panel, label)) in service.iter().enumerate() {
            let key = hotkey(*panel);
            let title = format!("{label} · {key}");
            let r = Rect::new(x + i as f32 * (size + 3.0), nav_y, size, size);
            if icon_tab(
                ui,
                ctx,
                o,
                r,
                nav_icon(*panel),
                &title,
                None,
                h.active == Some(*panel),
            ) {
                actions.push(Action::Open(*panel));
            }
        }
        let r = Rect::new(l.width - 47.0, nav_y, 39.0, nav_h);
        if icon_tab(ui, ctx, o, r, "backbutton32", "Главное меню · Esc", None, h.menu) {
            actions.push(Action::Menu);
        }
    }
}

/// Bottom army dock: "Все", "+", and army cards.
fn dock(
    ui: &mut egui::Ui,
    w: &Warfare,
    tag: Option<&str>,
    actions: &mut Vec<Action>,
) {
    let n = w
        .divisions
        .values()
        .filter(|d| tag.is_some_and(|t| d.country.as_str() == t) && !d.destroyed)
        .count();
    let response = ui.button(format!("Все: {n}"));
    if response.clicked() {
        actions.push(Action::SelectAll);
    }
    let response = ui.button("+");
    if response.clicked() {
        actions.push(Action::CreateArmy);
    }
    for a in w
        .command
        .armies
        .values()
        .filter(|a| tag.is_some_and(|t| a.country.as_str() == t))
    {
        let response = ui.button(a.name.clone());
        if response.clicked() {
            actions.push(Action::SelectArmy(a.id, false));
        }
    }
}

/// Map mode buttons (first three real modes) and zoom controls.
fn map_mode_buttons(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    for (label, i) in [("Политическая", 0), ("Ресурсы", 1), ("Местность", 2)].into_iter() {
        let response = ui.button(label.to_string());
        if response.clicked() {
            actions.push(Action::MapMode(i));
        }
    }
    let response = ui.button("−");
    if response.clicked() {
        actions.push(Action::Zoom(0.8));
    }
    let response = ui.button("+");
    if response.clicked() {
        actions.push(Action::Zoom(1.25));
    }
    let response = ui.button("⋮");
    if response.clicked() {
        actions.push(Action::Fit);
    }
}

pub fn draw(
    ctx: &egui::Context,
    h: &mut Hud,
    world: &World,
    tag: Option<&str>,
    w: &Warfare,
) -> Vec<Action> {
    let l = Layout::current();
    egui_theme::style(ctx, l.compact);
    let mut actions = Vec::new();
    // Top bar.
    let top = l.top;
    let top_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(l.width, top));
    show_area(ctx, "egui:topbar", top_rect, |ui| {
        top_bar(ui, ctx, h, tag, world, w, &mut actions);
    });
    if l.compact {
        let menu_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(40.0, 38.0));
        show_area(ctx, "egui:menu", menu_rect, |ui| {
            if icon_tab(
                ui,
                ctx,
                egui::pos2(0.0, 0.0),
                Rect::new(4.0, 4.0, 31.0, 29.0),
                "backbutton32",
                "Меню игры · Esc",
                None,
                h.menu,
            ) {
                actions.push(Action::Menu);
            }
        });
    }
    // Horizontal tab row.
    let nav_y = if l.compact { 70.0 } else { 35.0 * l.scale };
    let nav_rect = egui::Rect::from_min_size(
        egui::pos2(0.0, nav_y),
        egui::vec2(l.width, (top - nav_y).max(24.0)),
    );
    show_area(ctx, "egui:nav", nav_rect, |ui| {
        nav(ui, ctx, l, h, &mut actions);
    });
    // Bottom army dock.
    let dock_r = l.army_dock();
    let dock_rect = egui::Rect::from_min_size(
        egui::pos2(dock_r.x, dock_r.y),
        egui::vec2(dock_r.w, dock_r.h),
    );
    show_area(ctx, "egui:dock", dock_rect, |ui| {
        dock(ui, w, tag, &mut actions);
    });
    // Map modes.
    let mode_r = l.map_modes();
    let mode_rect = egui::Rect::from_min_size(
        egui::pos2(mode_r.x, mode_r.y),
        egui::vec2(mode_r.w, mode_r.h),
    );
    show_area(ctx, "egui:modes", mode_rect, |ui| {
        map_mode_buttons(ui, &mut actions);
    });
    actions
}
