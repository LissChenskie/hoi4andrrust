//! Open-source `egui` campaign shell: top bar with country metrics,
//! left navigation strip, bottom army dock and map mode buttons.
//! Control arrangement follows the legacy HOI4-like layout (see
//! `ui_layout`); all interactions emit `campaign_ui::Action`s.

use crate::campaign_ui::{Action, Hud, Panel};
use crate::egui_theme;
use crate::hoi_assets;
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;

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

/// Left navigation strip: one row per `Panel::NAV` entry plus the
/// army/navy/air quick buttons.
fn nav(
    ui: &mut egui::Ui,
    h: &Hud,
    actions: &mut Vec<Action>,
) {
    for panel in Panel::NAV.iter() {
        let active = h.active == Some(*panel);
        let response = ui.button(if active { format!("▶ {}", panel.short()) } else { panel.short().to_string() });
        if response.clicked() {
            actions.push(Action::Open(*panel));
        }
    }
    for panel in [Panel::Army, Panel::Navy, Panel::Air] {
        let response = ui.button(panel.title());
        if response.clicked() {
            actions.push(Action::Open(panel));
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
    // Navigation strip.
    let nav_y = if l.compact { 70.0 } else { 35.0 * l.scale };
    let nav_rect = egui::Rect::from_min_size(
        egui::pos2(0.0, nav_y),
        egui::vec2(
            if l.compact { ((l.width - 8.0) / 12.0).max(10.0) } else { 55.0 * l.scale },
            (top - nav_y - 4.0).max(20.0),
        ),
    );
    show_area(ctx, "egui:nav", nav_rect, |ui| {
        nav(ui, h, &mut actions);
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
