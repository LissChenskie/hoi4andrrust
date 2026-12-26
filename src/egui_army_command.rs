//! Open-source `egui` army command hierarchy and army detail controls.
//! The tree, pickers, name editing and every action operate on the real
//! Warfare/CommandState data.

use crate::army_ui::ArmyView;
use crate::command::{ArmyId, Rank};
use crate::egui_common::{color, gold, green, icon, muted, section, show_area, text_color, truncate};
use crate::egui_theme;
use crate::hoi_ui;
use crate::production::ProductionState;
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
enum CmdAction {
    SelectArmy(ArmyId),
    PrevArmy,
    NextArmy,
    CreateArmy,
    AddSelected,
    SelectArmyMembers(ArmyId),
    SelectSameTemplate,
    OpenGeneralPicker,
    OpenMarshalPicker,
    AssignCommander(Option<String>, bool),
    ClosePicker,
    ToggleArmyName(u8, String),
    CommitArmyName,
    CreateGroup,
    LeaveGroup,
    DeleteGroup,
    JoinGroup(u64),
    CycleGroup,
    CycleColor,
    DeleteArmy,
    RenameTheater,
    NewTheater,
    CycleTheater,
    ToggleAbilityMarshal,
    ActivateAbility(String),
    AssignHq,
    DeployHq,
    ToggleHqAuto(u64, bool),
    Notice(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HierarchyRow {
    Theater(u64),
    Group(u64),
    Army(ArmyId),
}

fn hierarchy_rows(state: &crate::command::CommandState, country: &str) -> Vec<HierarchyRow> {
    let mut rows = Vec::new();
    for theater in state.theaters.values().filter(|t| t.country == country) {
        rows.push(HierarchyRow::Theater(theater.id));
        for group in state
            .groups
            .values()
            .filter(|g| g.country == country && g.theater == theater.id)
        {
            rows.push(HierarchyRow::Group(group.id));
            rows.extend(
                state
                    .armies
                    .values()
                    .filter(|a| {
                        a.country == country && a.theater == theater.id && a.group == Some(group.id)
                    })
                    .map(|a| HierarchyRow::Army(a.id)),
            );
        }
        rows.extend(
            state
                .armies
                .values()
                .filter(|a| a.country == country && a.theater == theater.id && a.group.is_none())
                .map(|a| HierarchyRow::Army(a.id)),
        );
    }
    for army in state.armies.values().filter(|a| a.country == country) {
        if !rows.contains(&HierarchyRow::Army(army.id)) {
            rows.push(HierarchyRow::Army(army.id));
        }
    }
    rows
}

fn paint_portrait(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    commander_id: Option<&str>,
    rect: egui::Rect,
    fallback_label: &str,
) {
    if commander_id.is_some_and(|id| icon(ui, ctx, "portraits", id, rect)) {
        return;
    }
    ui.painter().rect_filled(rect, 2.0, egui_theme::BASE);
    ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        fallback_label,
        egui::FontId::proportional(14.0),
        muted(),
    );
}

fn commander_tile(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    w: &Warfare,
    id: Option<&str>,
    rect: egui::Rect,
    marshal: bool,
) -> bool {
    let chosen = id.and_then(|id| w.command.commanders.get(id));
    let resp = ui.allocate_rect(rect, egui::Sense::click());
    ui.painter().rect_filled(
        rect,
        2.0,
        if resp.hovered() { egui_theme::ROW } else { egui_theme::PANEL },
    );
    ui.painter()
        .rect_stroke(rect, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
    let photo = egui::Rect::from_min_size(rect.min + egui::vec2(5.0, 5.0), egui::vec2(57.0, rect.height() - 10.0));
    paint_portrait(ui, ctx, id, photo, if marshal { "FM" } else { "GEN" });
    let x = photo.right() + 8.0;
    let width = (rect.right() - x - 5.0).max(4.0);
    let role = if marshal { "Фельдмаршал" } else { "Генерал" };
    ui.painter().text(
        egui::pos2(x, rect.min.y + 4.0),
        egui::Align2::LEFT_TOP,
        role,
        egui::FontId::proportional(10.0),
        gold(),
    );
    if let Some(c) = chosen {
        ui.painter().text(
            egui::pos2(x, rect.min.y + 21.0),
            egui::Align2::LEFT_TOP,
            truncate(&c.name, width, 14.0),
            egui::FontId::proportional(14.0),
            text_color(),
        );
        ui.painter().text(
            egui::pos2(x, rect.min.y + 43.0),
            egui::Align2::LEFT_TOP,
            truncate(&format!("Ур. {}  А{}  З{}  П{}  Л{}", c.skill, c.attack, c.defense, c.planning, c.logistics), width, 11.0),
            egui::FontId::proportional(11.0),
            gold(),
        );
        ui.painter().text(
            egui::pos2(x, rect.min.y + 63.0),
            egui::Align2::LEFT_TOP,
            truncate(&format!("Опыт {:.1}  {} черт", c.experience, c.traits.len()), width, 10.0),
            egui::FontId::proportional(10.0),
            muted(),
        );
        let traits = c.traits.iter().cloned().collect::<Vec<_>>().join(", ");
        resp.clone().on_hover_text(format!(
            "{}\nАтака {}  Защита {}  План {}  Лог {}\nЧерты: {}\nНажмите для назначения/смены",
            c.name, c.attack, c.defense, c.planning, c.logistics, traits
        ));
    } else {
        ui.painter().text(
            egui::pos2(x, rect.min.y + 26.0),
            egui::Align2::LEFT_TOP,
            if marshal { "Назначить фельдмаршала" } else { "Назначить генерала" },
            egui::FontId::proportional(13.0),
            gold(),
        );
    }
    resp.clicked()
}

fn current_assignment<'a>(w: &'a Warfare, commander_id: &str) -> Option<&'a str> {
    w.command
        .armies
        .values()
        .find(|a| a.general.as_deref() == Some(commander_id))
        .map(|a| a.name.as_str())
        .or_else(|| {
            w.command
                .groups
                .values()
                .find(|g| g.field_marshal.as_deref() == Some(commander_id))
                .map(|g| g.name.as_str())
        })
}

fn notice(view: &mut ArmyView, r: Result<(), String>, ok: &str) {
    view.notice = r.map_or_else(|e| e, |_| ok.into());
}

fn assign(tag: &str, w: &mut Warfare, view: &mut ArmyView, id: Option<&str>, marshal: bool) {
    if let Some(army) = view.selected_army {
        let r = if marshal {
            w.command.armies[&army]
                .group
                .ok_or_else(|| "Сначала создайте группу армий".to_owned())
                .and_then(|g| w.command.set_marshal(tag, g, id))
        } else {
            w.command.set_general(tag, army, id)
        };
        if r.is_ok() {
            view.commander_picker = None;
        }
        notice(view, r, "Командующий назначен");
    }
}

/// Pure logic helper kept for callers outside the UI migration.
pub fn selected_army(view: &ArmyView, w: &Warfare) -> Option<ArmyId> {
    crate::army_command_ui::selected_army(view, w)
}

fn draw_hierarchy(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    tag: &str,
    w: &Warfare,
    view: &mut ArmyView,
    width: f32,
    actions: &mut Vec<CmdAction>,
) {
    let o = ui.cursor().min;
    let heading_h = 32.0;
    let heading = egui::Rect::from_min_size(o, egui::vec2(width, heading_h));
    ui.painter().rect_filled(heading, 0.0, egui_theme::BASE);
    ui.painter().text(
        heading.min + egui::vec2(7.0, 7.0),
        egui::Align2::LEFT_TOP,
        "Театры / Группы / Армии",
        egui::FontId::proportional(13.0),
        gold(),
    );
    let toggle = egui::Rect::from_min_size(o + egui::vec2(width - 28.0, 3.0), egui::vec2(27.0, 26.0));
    let tr = ui.allocate_rect(toggle, egui::Sense::click());
    ui.painter().rect_filled(toggle, 2.0, egui_theme::ROW);
    ui.painter().text(
        toggle.center(),
        egui::Align2::CENTER_CENTER,
        if view.hierarchy_collapsed { "+" } else { "-" },
        egui::FontId::proportional(14.0),
        text_color(),
    );
    if tr.clicked() {
        view.hierarchy_collapsed = !view.hierarchy_collapsed;
    }
    ui.allocate_rect(heading, egui::Sense::hover());
    if view.hierarchy_collapsed {
        return;
    }
    let list_h = 170.0_f32;
    let list_rect = egui::Rect::from_min_size(o + egui::vec2(0.0, heading_h + 2.0), egui::vec2(width, list_h));
    ui.painter().rect_filled(list_rect, 2.0, egui_theme::BASE);
    ui.painter().rect_stroke(list_rect, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
    let entries = hierarchy_rows(&w.command, tag);
    let row_h = 44.0_f32;
    let members_by_army = w.command.membership.values().fold(
        std::collections::BTreeMap::<ArmyId, usize>::new(),
        |mut counts, id| {
            *counts.entry(*id).or_default() += 1;
            counts
        },
    );
    let list_resp = ui.allocate_rect(list_rect, egui::Sense::hover());
    if list_resp.hovered() {
        let wheel = ui.input(|i| i.raw_scroll_delta.y);
        if wheel != 0.0 {
            let max_scroll = entries.len().saturating_sub((list_h / row_h).floor().max(1.0) as usize);
            if wheel > 0.0 {
                view.hierarchy_scroll = view.hierarchy_scroll.saturating_sub(1);
            } else {
                view.hierarchy_scroll = (view.hierarchy_scroll + 1).min(max_scroll);
            }
        }
    }
    let visible = (list_h / row_h).floor().max(1.0) as usize;
    let max_scroll = entries.len().saturating_sub(visible);
    view.hierarchy_scroll = view.hierarchy_scroll.min(max_scroll);
    for (index, entry) in entries
        .iter()
        .skip(view.hierarchy_scroll)
        .take(visible)
        .enumerate()
    {
        let row = egui::Rect::from_min_size(
            list_rect.min + egui::vec2(0.0, index as f32 * row_h),
            egui::vec2(width, row_h - 3.0),
        );
        let (selected, indent, title, detail, portrait, army_color, destination) = match *entry {
            HierarchyRow::Theater(id) => {
                let t = &w.command.theaters[&id];
                let count = w
                    .command
                    .armies
                    .values()
                    .filter(|a| a.country == tag && a.theater == id)
                    .count();
                let target = w
                    .command
                    .armies
                    .values()
                    .find(|a| a.country == tag && a.theater == id)
                    .map(|a| a.id);
                (false, 3.0, t.name.clone(), format!("{count} арм."), None, None, target)
            }
            HierarchyRow::Group(id) => {
                let g = &w.command.groups[&id];
                let armies: Vec<_> = w
                    .command
                    .armies
                    .values()
                    .filter(|a| a.country == tag && a.group == Some(id))
                    .collect();
                let target = armies.first().map(|a| a.id);
                let chosen = view
                    .selected_army
                    .is_some_and(|a| armies.iter().any(|other| other.id == a));
                let commander = g
                    .field_marshal
                    .as_deref()
                    .and_then(|id| w.command.commanders.get(id));
                (
                    chosen,
                    12.0,
                    g.name.clone(),
                    format!("{}  {} арм.", commander.map_or("без фельдмаршала", |c| c.name.as_str()), armies.len()),
                    g.field_marshal.clone(),
                    None,
                    target,
                )
            }
            HierarchyRow::Army(id) => {
                let a = &w.command.armies[&id];
                let commander = a.general.as_deref().and_then(|cid| w.command.commanders.get(cid));
                let count = members_by_army.get(&id).copied().unwrap_or(0);
                let cap = commander.and_then(|c| w.command.army_cap(c, id));
                let cap_s = cap.map_or("?".to_owned(), |c| if c == 0 { "∞".to_owned() } else { c.to_string() });
                let detail = format!("{count}/{cap_s} див.  {}", commander.map_or("без генерала", |c| c.name.as_str()));
                (
                    view.selected_army == Some(id),
                    23.0,
                    a.name.clone(),
                    detail,
                    a.general.clone(),
                    Some(a.color),
                    Some(id),
                )
            }
        };

        let resp = ui.allocate_rect(row, egui::Sense::click());
        ui.painter().rect_filled(
            row,
            2.0,
            if selected { egui_theme::ROW } else if index % 2 == 1 { egui::Color32::from_rgb(33, 39, 41) } else { egui_theme::PANEL },
        );
        if selected {
            ui.painter().rect_stroke(row, 2.0, egui::Stroke::new(1.0_f32, gold()));
        }
        if resp.clicked() {
            if let Some(id) = destination {
                actions.push(CmdAction::SelectArmy(id));
            } else {
                actions.push(CmdAction::Notice("В этой группе или театре ещё нет армий".into()));
            }
        }
        let px = row.min.x + indent + 4.0;
        if let Some(rgb) = army_color {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(egui::pos2(px, row.min.y + 6.0), egui::vec2(3.0, row.height() - 12.0)),
                0.0,
                egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
            );
        }
        let image = egui::Rect::from_min_size(egui::pos2(px + 5.0, row.min.y + 4.0), egui::vec2(30.0, 33.0));
        let portrait_shown = portrait.as_deref().is_some_and(|id| icon(ui, ctx, "portraits", id, image));
        if !portrait_shown {
            if !icon(ui, ctx, "army", "army_group", image) {
                ui.painter().rect_filled(image, 2.0, egui_theme::BASE);
                ui.painter().text(image.center(), egui::Align2::CENTER_CENTER, if portrait.is_some() { "O" } else { "A" }, egui::FontId::proportional(12.0), if selected { gold() } else { muted() });
            }
        }
        let text_x = image.right() + 4.0;
        let tw = (row.right() - text_x - 4.0).max(4.0);
        ui.painter().text(
            egui::pos2(text_x, row.min.y + 3.0),
            egui::Align2::LEFT_TOP,
            truncate(&title, tw, 12.0),
            egui::FontId::proportional(12.0),
            if selected { gold() } else { text_color() },
        );
        ui.painter().text(
            egui::pos2(text_x, row.min.y + 22.0),
            egui::Align2::LEFT_TOP,
            truncate(&detail, tw, 10.0),
            egui::FontId::proportional(10.0),
            muted(),
        );
        resp.on_hover_text(format!("{}\n{}", title, detail));
    }
    if entries.len() > visible {
        let by = o.y + heading_h + 2.0 + list_h + 2.0;
        let bw = (width - 5.0) * 0.5;
        let up = egui::Rect::from_min_size(egui::pos2(o.x, by), egui::vec2(bw, 24.0));
        let down = egui::Rect::from_min_size(egui::pos2(o.x + bw + 5.0, by), egui::vec2(bw, 24.0));
        for (r, label, is_up) in [(up, "▲", true), (down, "▼", false)] {
            let rr = ui.allocate_rect(r, egui::Sense::click());
            ui.painter().rect_filled(r, 2.0, egui_theme::ROW);
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.0), text_color());
            if rr.clicked() {
                if is_up {
                    view.hierarchy_scroll = view.hierarchy_scroll.saturating_sub(visible);
                } else {
                    view.hierarchy_scroll = (view.hierarchy_scroll + visible).min(max_scroll);
                }
            }
        }
    }
}

fn draw_picker(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    tag: &str,
    w: &Warfare,
    view: &mut ArmyView,
    width: f32,
    body_h: f32,
    actions: &mut Vec<CmdAction>,
) {
    let mut action = None;
    let o = ui.cursor().min;
    let marshal = view.commander_picker.unwrap_or(false);
    ui.painter().text(
        o + egui::vec2(0.0, 2.0),
        egui::Align2::LEFT_TOP,
        if marshal { "Выбрать фельдмаршала" } else { "Выбрать генерала" },
        egui::FontId::proportional(15.0),
        gold(),
    );
    let clear_rect = egui::Rect::from_min_size(o + egui::vec2(0.0, 28.0), egui::vec2(width, 28.0));
    if ui.allocate_rect(clear_rect, egui::Sense::click()).clicked() {
        action = Some(CmdAction::AssignCommander(None, marshal));
    }
    ui.painter().rect_filled(clear_rect, 2.0, egui_theme::ROW);
    ui.painter().text(clear_rect.center(), egui::Align2::CENTER_CENTER, "Снять назначение", egui::FontId::proportional(12.0), text_color());

    let mut choices: Vec<_> = w
        .command
        .commanders
        .values()
        .filter(|c| c.country == tag && (!marshal || c.rank == Rank::FieldMarshal))
        .cloned()
        .collect();
    choices.sort_by_key(|c| (current_assignment(w, &c.id).is_some(), std::cmp::Reverse(c.skill), c.name.clone()));

    let list_top = o.y + 62.0;
    let list_h = (body_h - 100.0).max(60.0);
    let _rows = ((list_h / 40.0).floor() as usize).max(1);
    for (i, c) in choices.iter().enumerate() {
        let row = egui::Rect::from_min_size(
            egui::pos2(o.x, list_top + i as f32 * 40.0),
            egui::vec2(width, 37.0),
        );
        let assignment = current_assignment(w, &c.id).map(str::to_owned);
        let occupied = assignment.is_some();
        let resp = ui.allocate_rect(row, egui::Sense::click());
        ui.painter().rect_filled(row, 2.0, if occupied { egui_theme::BASE } else if resp.hovered() { egui_theme::ROW } else { egui_theme::PANEL });
        ui.painter().rect_stroke(row, 2.0, egui::Stroke::new(1.0_f32, color(hoi_ui::EDGE)));
        if resp.clicked() {
            if occupied {
                action = Some(CmdAction::Notice(format!("Уже назначен: {}", assignment.as_deref().unwrap_or_default())));
            } else {
                action = Some(CmdAction::AssignCommander(Some(c.id.clone()), marshal));
            }
        }
        paint_portrait(ui, ctx, Some(&c.id), egui::Rect::from_min_size(row.min + egui::vec2(3.0, 2.0), egui::vec2(30.0, row.height() - 4.0)), "O");
        ui.painter().text(egui::pos2(row.min.x + 38.0, row.min.y + 3.0), egui::Align2::LEFT_TOP, truncate(&format!("{}  Ур. {}", c.name, c.skill), width - 43.0, 12.0), egui::FontId::proportional(12.0), if occupied { muted() } else { text_color() });
        let sub = assignment.map_or_else(|| format!("А{}  З{}  П{}  Л{}", c.attack, c.defense, c.planning, c.logistics), |name| format!("Занят: {name}"));
        ui.painter().text(egui::pos2(row.min.x + 38.0, row.min.y + 21.0), egui::Align2::LEFT_TOP, truncate(&sub, width - 43.0, 10.0), egui::FontId::proportional(10.0), if occupied { muted() } else { gold() });
        let traits = c.traits.iter().cloned().collect::<Vec<_>>().join(", ");
        resp.on_hover_text(format!("{}\n{}  Опыт {:.1}\nЧерты: {}", c.name, if occupied { "Уже назначен" } else { "Доступен" }, c.experience, traits));
    }
    if let Some(a) = action {
        actions.push(a);
    }
}

fn apply_action(
    action: CmdAction,
    tag: &str,
    w: &mut Warfare,
    view: &mut ArmyView,
    world: &World,
    production: &mut ProductionState,
    province: Option<u32>,
) {
    match action {
        CmdAction::Notice(msg) => view.notice = msg,
        CmdAction::SelectArmy(id) => {
            view.selected_army = Some(id);
            view.selected = w.command.members(id).collect();
            view.selected_front = None;
            view.selected_plan = None;
            view.selected_order = None;
            view.army_scroll = 0.0;
            view.edit_army_name = false;
        }
        CmdAction::PrevArmy | CmdAction::NextArmy => {
            let armies: Vec<_> = w.command.armies.values().filter(|a| a.country == tag).map(|a| a.id).collect();
            if armies.is_empty() { return; }
            let cur = view.selected_army.filter(|id| armies.contains(id)).unwrap_or(armies[0]);
            let index = armies.iter().position(|a| *a == cur).unwrap_or(0);
            let next = if matches!(action, CmdAction::PrevArmy) {
                armies[(index + armies.len() - 1) % armies.len()]
            } else {
                armies[(index + 1) % armies.len()]
            };
            apply_action(CmdAction::SelectArmy(next), tag, w, view, world, production, province);
        }
        CmdAction::CreateArmy => {
            let ids: Vec<_> = view.selected.iter().copied().collect();
            match w.create_army(tag, &ids, "") {
                Ok(id) => {
                    view.selected_army = Some(id);
                    view.selected = w.command.members(id).collect();
                    view.notice = "Армия создана".into();
                }
                Err(e) => view.notice = e,
            }
        }
        CmdAction::AddSelected => {
            if let Some(id) = view.selected_army {
                let ids: Vec<_> = view.selected.iter().copied().collect();
                notice(view, w.assign_army(tag, id, &ids), "Дивизии назначены");
            }
        }
        CmdAction::SelectArmyMembers(id) => {
            view.selected = w.command.members(id).collect();
            view.notice = "Выбраны дивизии армии".into();
        }
        CmdAction::SelectSameTemplate => {
            if let Some(template) = view
                .selected
                .iter()
                .find_map(|d| w.divisions.get(d))
                .map(|d| d.template.clone())
            {
                view.selected = w
                    .divisions
                    .values()
                    .filter(|d| d.country == tag && !d.destroyed && d.template == template)
                    .map(|d| d.id)
                    .collect();
                view.notice = "Выбраны дивизии по шаблону".into();
            } else {
                view.notice = "Сначала выберите дивизию".into();
            }
        }
        CmdAction::OpenGeneralPicker => { view.commander_picker = Some(false); view.command_scroll = 0; }
        CmdAction::OpenMarshalPicker => { view.commander_picker = Some(true); view.command_scroll = 0; }
        CmdAction::AssignCommander(id, marshal) => assign(tag, w, view, id.as_deref(), marshal),
        CmdAction::ClosePicker => { view.commander_picker = None; }
        CmdAction::ToggleArmyName(target, name) => {
            view.army_name = name;
            view.name_target = target;
            view.edit_army_name = true;
            #[cfg(not(target_arch = "wasm32"))]
            vulkan::platform::show_keyboard(true);
        }
        CmdAction::CommitArmyName => {
            if view.army_name.trim().is_empty() { return; }
            let name = view.army_name.trim().to_owned();
            if let Some(id) = view.selected_army {
                match view.name_target {
                    1 => { if let Some(g) = w.command.armies[&id].group.and_then(|gid| w.command.groups.get_mut(&gid)) { g.name = name; } }
                    2 => { let tid = w.command.armies[&id].theater; if let Some(t) = w.command.theaters.get_mut(&tid) { t.name = name; } }
                    _ => { if let Some(a) = w.command.armies.get_mut(&id) { a.name = name; } }
                }
                w.command.revision += 1;
            }
            view.edit_army_name = false;
            #[cfg(not(target_arch = "wasm32"))]
            vulkan::platform::show_keyboard(false);
        }
        CmdAction::CreateGroup => {
            if let Some(id) = view.selected_army {
                notice(view, w.command.create_group(tag, id, "").map(|_| ()), "Группа армий создана");
            }
        }
        CmdAction::LeaveGroup => {
            if let Some(id) = view.selected_army {
                notice(view, w.command.set_group(tag, id, None), "Армия выведена из группы");
            }
        }
        CmdAction::DeleteGroup => {
            if let Some(id) = view.selected_army {
                if let Some(gid) = w.command.armies[&id].group {
                    notice(view, w.command.delete_group(tag, gid), "Группа удалена");
                }
            }
        }
        CmdAction::JoinGroup(gid) => {
            if let Some(id) = view.selected_army {
                notice(view, w.command.set_group(tag, id, Some(gid)), "Армия включена в группу");
            }
        }
        CmdAction::CycleGroup => {
            let groups: Vec<_> = w.command.groups.values().filter(|g| g.country == tag).map(|g| g.id).collect();
            if !groups.is_empty() { view.group_choice = (view.group_choice + 1) % groups.len(); }
        }
        CmdAction::CycleColor => {
            if let Some(id) = view.selected_army {
                if let Some(a) = w.command.armies.get_mut(&id) {
                    a.color = [a.color[1], a.color[2], a.color[0]];
                    w.command.revision += 1;
                }
            }
        }
        CmdAction::DeleteArmy => {
            if let Some(id) = view.selected_army {
                notice(view, w.command.delete_army(tag, id), "Армия удалена; дивизии свободны");
                view.selected_army = None;
            }
        }
        CmdAction::RenameTheater => {
            if let Some(id) = view.selected_army {
                let name = w.command.theaters.get(&w.command.armies[&id].theater).map(|t| t.name.clone()).unwrap_or_default();
                apply_action(CmdAction::ToggleArmyName(2, name), tag, w, view, world, production, province);
            }
        }
        CmdAction::NewTheater => {
            if let Some(id) = view.selected_army {
                let t = w.command.create_theater(tag, "Новый театр");
                notice(view, w.command.set_theater(tag, id, t), "Театр создан");
            }
        }
        CmdAction::CycleTheater => {
            if let Some(id) = view.selected_army {
                let ts: Vec<_> = w.command.theaters.values().filter(|t| t.country == tag).map(|t| t.id).collect();
                let cur = w.command.armies[&id].theater;
                if let Some(at) = ts.iter().position(|t| *t == cur) {
                    notice(view, w.command.set_theater(tag, id, ts[(at + 1) % ts.len()]), "Театр изменён");
                }
            }
        }
        CmdAction::ToggleAbilityMarshal => { view.ability_marshal = !view.ability_marshal; }
        CmdAction::ActivateAbility(ability) => {
            if let Some(id) = view.selected_army {
                notice(view, w.activate_ability(tag, id, view.ability_marshal, &ability).map(|_| ()), "Способность активирована");
            }
        }
        CmdAction::AssignHq => {
            if let Some(id) = view.selected_army {
                if let Some(&d) = view.selected.first() {
                    notice(view, w.assign_hq(tag, id, d, view.selected_plan), "Штаб назначен");
                } else {
                    view.notice = "Выберите дивизию-штаб".into();
                }
            }
        }
        CmdAction::DeployHq => {
            if let Some(id) = view.selected_army {
                let template = w.countries.get(tag).and_then(|c| {
                    c.templates.values().find(|t| {
                        !t.line.is_empty()
                            && t.line.iter().all(|b| {
                                w.abilities.hq_rules.as_ref().is_some_and(|r| r.unit_ids.contains(&b.unit))
                            })
                    })
                }).map(|t| t.name.clone());
                let result = template
                    .ok_or_else(|| "Нет импортированного шаблона штаба".to_owned())
                    .and_then(|t| {
                        province.ok_or_else(|| "Выберите провинцию для развертывания".to_owned())
                            .and_then(|p| w.deploy_hq(tag, id, &t, p, world, production))
                    });
                notice(view, result.map(|_| ()), "Штаб развёрнут; завершение подготовки в производстве/конвоях");
            }
        }
        CmdAction::ToggleHqAuto(hq_div, automatic) => {
            if let Some(h) = w.abilities.headquarters.get_mut(&hq_div) {
                h.automatic = !automatic;
                if !h.automatic {
                    w.fronts.manual.remove(&hq_div);
                }
            }
        }
    }
}

pub fn draw(
    ctx: &egui::Context,
    tag: &str,
    w: &mut Warfare,
    view: &mut ArmyView,
    r: Rect,
    world: &World,
    production: &mut ProductionState,
    province: Option<u32>,
) {
    egui_theme::style(ctx, Layout::current().compact);
    let armies: Vec<_> = w.command.armies.values().filter(|a| a.country == tag).map(|a| a.id).collect();
    if !view.selected_army.is_some_and(|id| armies.contains(&id)) {
        view.selected_army = armies.first().copied();
    }
    let mut actions: Vec<CmdAction> = Vec::new();
    // Hierarchy block (fixed, not scrolled with details).
    if view.commander_picker.is_none() {
        show_area(ctx, "egui:army_command:hierarchy", Rect::new(r.x, r.y, r.w, 210.0), |ui| {
            draw_hierarchy(ui, ctx, tag, w, view, r.w, &mut actions);
        });
    }
    let body = Rect::new(r.x, r.y + 210.0, r.w, (r.h - 210.0).max(1.0));
    show_area(ctx, "egui:army_command:body", body, |ui| {
        if view.commander_picker.is_some() {
            draw_picker(ui, ctx, tag, w, view, body.w, body.h, &mut actions);
            return;
        }
        let o = ui.cursor().min;
        let width = body.w;
        let mut y = o.y;
        if view.selected_army.is_none() {
            let b = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 31.0));
            if ui.allocate_rect(b, egui::Sense::click()).clicked() {
                actions.push(CmdAction::CreateArmy);
            }
            ui.painter().rect_filled(b, 2.0, egui_theme::ROW);
            ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, "Создать армию из выделенных", egui::FontId::proportional(12.0), text_color());
            y += 37.0;
            ui.painter().text(egui::pos2(o.x, y), egui::Align2::LEFT_TOP, "Выделите дивизии и нажмите + в нижней панели, чтобы создать армию. Затем нажмите её портрет для назначения генерала.", egui::FontId::proportional(14.0), muted());
            y += 95.0;
            section(ui, "ДОСТУПНЫЕ КОМАНДУЮЩИЕ", width);
            y += 30.0;
            for c in w.command.commanders.values().filter(|c| c.country == tag).take(((body.bottom() - y) / 30.0).max(0.0) as usize) {
                ui.painter().text(egui::pos2(o.x, y), egui::Align2::LEFT_TOP, truncate(&format!("{} · ур. {} · А{} З{} П{} Л{}", c.name, c.skill, c.attack, c.defense, c.planning, c.logistics), width, 12.0), egui::FontId::proportional(12.0), text_color());
                y += 30.0;
            }
            return;
        }
        if let Some(marshal) = view.commander_picker {
            section(ui, if marshal { "ВЫБРАТЬ ФЕЛЬДМАРШАЛА" } else { "ВЫБРАТЬ ГЕНЕРАЛА" }, width);
            y += 30.0;
            let b = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 28.0));
            if ui.allocate_rect(b, egui::Sense::click()).clicked() {
                actions.push(CmdAction::AssignCommander(None, marshal));
            }
            ui.painter().rect_filled(b, 2.0, egui_theme::ROW);
            ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, "Без командующего", egui::FontId::proportional(12.0), text_color());
            y += 34.0;
            let mut choices: Vec<_> = w
                .command
                .commanders
                .values()
                .filter(|c| c.country == tag && (!marshal || c.rank == Rank::FieldMarshal))
                .cloned()
                .collect();
            choices.sort_by_key(|c| (current_assignment(w, &c.id).is_some(), std::cmp::Reverse(c.skill), c.name.clone()));
            let rows = ((body.bottom() - y - 36.0) / 40.0).max(0.0) as usize;
            let max = choices.len().saturating_sub(rows.max(1));
            view.command_scroll = view.command_scroll.min(max);
            for (i, c) in choices.iter().skip(view.command_scroll).take(rows).enumerate() {
                let row = egui::Rect::from_min_size(egui::pos2(o.x, y + i as f32 * 40.0), egui::vec2(width, 37.0));
                let assignment = current_assignment(w, &c.id).map(str::to_owned);
                let occupied = assignment.is_some();
                let resp = ui.allocate_rect(row, egui::Sense::click());
                ui.painter().rect_filled(row, 2.0, if occupied { egui_theme::BASE } else { egui_theme::ROW });
                if resp.clicked() {
                    if occupied {
                        actions.push(CmdAction::Notice(format!("Сначала освободите командующего: {}", assignment.as_deref().unwrap_or_default())));
                    } else {
                        actions.push(CmdAction::AssignCommander(Some(c.id.clone()), marshal));
                    }
                }
                paint_portrait(ui, ctx, Some(&c.id), egui::Rect::from_min_size(row.min + egui::vec2(3.0, 2.0), egui::vec2(30.0, row.height() - 4.0)), "O");
                ui.painter().text(egui::pos2(row.min.x + 38.0, row.min.y + 3.0), egui::Align2::LEFT_TOP, truncate(&format!("{}  Ур. {}", c.name, c.skill), width - 43.0, 12.0), egui::FontId::proportional(12.0), if occupied { muted() } else { text_color() });
                let sub = assignment.map_or_else(|| format!("А{}  З{}  П{}  Л{}", c.attack, c.defense, c.planning, c.logistics), |name| format!("Занят: {name}"));
                ui.painter().text(egui::pos2(row.min.x + 38.0, row.min.y + 21.0), egui::Align2::LEFT_TOP, truncate(&sub, width - 43.0, 10.0), egui::FontId::proportional(10.0), if occupied { muted() } else { gold() });
                y += 40.0;
            }
            let back = egui::Rect::from_min_size(egui::pos2(o.x, body.bottom() - 28.0), egui::vec2(width, 27.0));
            if ui.allocate_rect(back, egui::Sense::click()).clicked() {
                actions.push(CmdAction::ClosePicker);
            }
            return;
        }
        let half = (width - 6.0) / 2.0;
        let b1 = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(half, 29.0));
        let b2 = egui::Rect::from_min_size(egui::pos2(o.x + half + 6.0, y), egui::vec2(half, 29.0));
        if ui.allocate_rect(b1, egui::Sense::click()).clicked() { actions.push(CmdAction::CreateArmy); }
        if ui.allocate_rect(b2, egui::Sense::click()).clicked() { actions.push(CmdAction::AddSelected); }
        ui.painter().rect_filled(b1, 2.0, egui_theme::ROW);
        ui.painter().rect_filled(b2, 2.0, egui_theme::ROW);
        ui.painter().text(b1.center(), egui::Align2::CENTER_CENTER, "Создать армию", egui::FontId::proportional(11.0), text_color());
        ui.painter().text(b2.center(), egui::Align2::CENTER_CENTER, "Добавить выделенные", egui::FontId::proportional(11.0), text_color());
        y += 36.0;
        let Some(id) = view.selected_army else {
            ui.painter().text(egui::pos2(o.x, y), egui::Align2::LEFT_TOP, "Выделите дивизии на карте и создайте армию.", egui::FontId::proportional(14.0), muted());
            return;
        };
        let Some(army) = w.command.armies.get(&id).cloned() else { return; };
        let _index = armies.iter().position(|a| *a == id).unwrap_or(0);
        for (b, label, act) in [
            (egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(26.0, 30.0)), "<", CmdAction::PrevArmy),
            (egui::Rect::from_min_size(egui::pos2(o.x + width - 26.0, y), egui::vec2(26.0, 30.0)), ">", CmdAction::NextArmy),
        ] {
            if ui.allocate_rect(b, egui::Sense::click()).clicked() { actions.push(act); }
            ui.painter().rect_filled(b, 2.0, egui_theme::ROW);
            ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(14.0), text_color());
        }
        let name_r = egui::Rect::from_min_size(egui::pos2(o.x + 31.0, y), egui::vec2(width - 62.0, 30.0));
        if ui.allocate_rect(name_r, egui::Sense::click()).clicked() {
            actions.push(CmdAction::ToggleArmyName(0, army.name.clone()));
        }
        ui.painter().rect_filled(name_r, 2.0, if view.edit_army_name && view.name_target == 0 { egui_theme::BASE } else { egui_theme::ROW });
        let shown_name = if view.edit_army_name && view.name_target == 0 { &view.army_name } else { &army.name };
        ui.painter().text(name_r.center(), egui::Align2::CENTER_CENTER, truncate(shown_name, name_r.width() - 10.0, 14.0), egui::FontId::proportional(14.0), if view.edit_army_name && view.name_target == 0 { gold() } else { text_color() });
        y += 38.0;
        if view.edit_army_name {
            let edit_r = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width - 70.0, 28.0));
            let _ = ui.put(edit_r, egui::TextEdit::singleline(&mut view.army_name).desired_width(width - 70.0));
            let ok = egui::Rect::from_min_size(egui::pos2(o.x + width - 64.0, y), egui::vec2(64.0, 28.0));
            if ui.allocate_rect(ok, egui::Sense::click()).clicked() { actions.push(CmdAction::CommitArmyName); }
            ui.painter().rect_filled(ok, 2.0, egui_theme::ROW);
            ui.painter().text(ok.center(), egui::Align2::CENTER_CENTER, "OK", egui::FontId::proportional(12.0), green());
            y += 36.0;
        }
        let members: Vec<_> = w.command.members(id).filter_map(|d| w.divisions.get(&d)).filter(|d| !d.destroyed).collect();
        let count = members.len();
        let avg_org = members.iter().map(|d| d.organization / d.derived.stats.organization.max(1.0)).sum::<f64>() / count.max(1) as f64;
        let avg_strength = members.iter().map(|d| d.strength()).sum::<f64>() / count.max(1) as f64;
        let cap = army.general.as_ref().and_then(|c| w.command.commanders.get(c)).and_then(|c| w.command.cap(c, false)).map_or("?".into(), |v| if v == 0 { "∞".into() } else { v.to_string() });
        ui.painter().text(egui::pos2(o.x, y), egui::Align2::LEFT_TOP, format!("Дивизии: {count}/{cap}  Орг: {:.0}%  Сила: {:.0}%", avg_org * 100.0, avg_strength * 100.0), egui::FontId::proportional(12.0), gold());
        y += 29.0;
        for (i, (label, act)) in [
            ("Выбрать всю армию", CmdAction::SelectArmyMembers(id)),
            ("Выбрать по шаблону", CmdAction::SelectSameTemplate),
        ].into_iter().enumerate() {
            let b = egui::Rect::from_min_size(egui::pos2(o.x + i as f32 * (half + 6.0), y), egui::vec2(half, 28.0));
            if ui.allocate_rect(b, egui::Sense::click()).clicked() { actions.push(act); }
            ui.painter().rect_filled(b, 2.0, egui_theme::ROW);
            ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(10.5), text_color());
        }
        y += 36.0;
        if commander_tile(ui, ctx, w, army.general.as_deref(), egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 88.0)), false) {
            actions.push(CmdAction::OpenGeneralPicker);
        }
        y += 96.0;
        let group = army.group.and_then(|gid| w.command.groups.get(&gid)).cloned();
        if let Some(group) = group {
            let gname = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 24.0));
            let gr = ui.allocate_rect(gname, egui::Sense::click());
            ui.painter().rect_filled(gname, 2.0, egui_theme::BASE);
            ui.painter().text(gname.min + egui::vec2(4.0, 3.0), egui::Align2::LEFT_TOP, truncate(&group.name, width - 8.0, 12.0), egui::FontId::proportional(12.0), text_color());
            if gr.clicked() { actions.push(CmdAction::ToggleArmyName(1, group.name.clone())); }
            y += 26.0;
            if commander_tile(ui, ctx, w, group.field_marshal.as_deref(), egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 88.0)), true) {
                actions.push(CmdAction::OpenMarshalPicker);
            }
            y += 95.0;
            for (i, (label, act)) in [("Выйти из группы", CmdAction::LeaveGroup), ("Удалить группу", CmdAction::DeleteGroup)].into_iter().enumerate() {
                let b = egui::Rect::from_min_size(egui::pos2(o.x + i as f32 * (half + 6.0), y), egui::vec2(half, 27.0));
                if ui.allocate_rect(b, egui::Sense::click()).clicked() { actions.push(act); }
                ui.painter().rect_filled(b, 2.0, egui_theme::ROW);
                ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.0), text_color());
            }
            y += 33.0;
        } else {
            let b = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 29.0));
            if ui.allocate_rect(b, egui::Sense::click()).clicked() { actions.push(CmdAction::CreateGroup); }
            ui.painter().rect_filled(b, 2.0, egui_theme::ROW);
            ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, "Создать группу армий", egui::FontId::proportional(12.0), text_color());
            y += 36.0;
            let groups: Vec<_> = w.command.groups.values().filter(|g| g.country == tag).map(|g| (g.id, g.name.clone())).collect();
            if !groups.is_empty() {
                view.group_choice %= groups.len();
                let (gid, gname) = groups[view.group_choice].clone();
                let b = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 26.0));
                if ui.allocate_rect(b, egui::Sense::click()).clicked() { actions.push(CmdAction::CycleGroup); }
                ui.painter().rect_filled(b, 2.0, egui_theme::BASE);
                ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, "Следующая группа", egui::FontId::proportional(11.0), muted());
                y += 32.0;
                let b = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 29.0));
                if ui.allocate_rect(b, egui::Sense::click()).clicked() { actions.push(CmdAction::JoinGroup(gid)); }
                ui.painter().rect_filled(b, 2.0, egui_theme::ROW);
                ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, truncate(&format!("В группу: {gname}"), width - 10.0, 12.0), egui::FontId::proportional(12.0), text_color());
                y += 36.0;
            }
        }
        y += 36.0;
        for (i, (label, act)) in [("Цвет армии", CmdAction::CycleColor), ("Удалить армию", CmdAction::DeleteArmy)].into_iter().enumerate() {
            let b = egui::Rect::from_min_size(egui::pos2(o.x + i as f32 * (half + 6.0), y), egui::vec2(half, 28.0));
            if ui.allocate_rect(b, egui::Sense::click()).clicked() { actions.push(act); }
            ui.painter().rect_filled(b, 2.0, egui_theme::ROW);
            ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.0), text_color());
        }
        y += 36.0;
        let theater_name = w.command.theaters.get(&army.theater).map(|t| t.name.clone()).unwrap_or_default();
        let tb = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 28.0));
        if ui.allocate_rect(tb, egui::Sense::click()).clicked() { actions.push(CmdAction::RenameTheater); }
        ui.painter().rect_filled(tb, 2.0, egui_theme::BASE);
        ui.painter().text(tb.center(), egui::Align2::CENTER_CENTER, truncate(&format!("Театр: {theater_name}"), width - 10.0, 12.0), egui::FontId::proportional(12.0), text_color());
        y += 34.0;
        for (i, (label, act)) in [("Новый театр", CmdAction::NewTheater), ("Сменить театр", CmdAction::CycleTheater)].into_iter().enumerate() {
            let b = egui::Rect::from_min_size(egui::pos2(o.x + i as f32 * (half + 6.0), y), egui::vec2(half, 28.0));
            if ui.allocate_rect(b, egui::Sense::click()).clicked() { actions.push(act); }
            ui.painter().rect_filled(b, 2.0, egui_theme::ROW);
            ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.0), text_color());
        }
        y += 37.0;
        let power = w.countries.get(tag).and_then(|c| c.command_power);
        ui.painter().text(egui::pos2(o.x, y), egui::Align2::LEFT_TOP, format!("Очки командования: {} / {}", power.map_or_else(|| "нет данных".into(), |p| format!("{p:.1}")), w.command_power_max(tag).map_or_else(|| "?".into(), |p| format!("{p:.1}"))), egui::FontId::proportional(12.0), gold());
        y += 28.0;
        let ab = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 28.0));
        if ui.allocate_rect(ab, egui::Sense::click()).clicked() { actions.push(CmdAction::ToggleAbilityMarshal); }
        ui.painter().rect_filled(ab, 2.0, if view.ability_marshal { egui_theme::ROW } else { egui_theme::BASE });
        ui.painter().text(ab.center(), egui::Align2::CENTER_CENTER, if view.ability_marshal { "Способности фельдмаршала" } else { "Способности генерала" }, egui::FontId::proportional(12.0), text_color());
        y += 34.0;
        let definitions: Vec<_> = w.abilities.definitions.values().map(|d| (d.id.clone(), d.name.clone())).collect();
        if definitions.is_empty() {
            ui.painter().text(egui::pos2(o.x, y), egui::Align2::LEFT_TOP, "Определения способностей не импортированы.", egui::FontId::proportional(12.0), muted());
            y += 40.0;
        }
        for (ability, name) in definitions {
            let cost = w.ability_cost(tag, id, view.ability_marshal, &ability);
            let title = format!("{} · {}", w.catalogue.label(&name), cost.as_ref().map_or_else(|_| "недоступно".into(), |c| format!("{c:.1} CP")));
            let row = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 28.0));
            if ui.allocate_rect(row, egui::Sense::click()).clicked() { actions.push(CmdAction::ActivateAbility(ability)); }
            let tip = cost.map_or_else(|e| e, |c| format!("Цена {c:.2} CP, только назначенным дивизиям; длительность и cooldown из локальных данных"));
            let _ = tip;
            ui.painter().rect_filled(row, 2.0, egui_theme::PANEL);
            ui.painter().text(row.min + egui::vec2(6.0, 5.0), egui::Align2::LEFT_TOP, truncate(&title, width - 12.0, 11.0), egui::FontId::proportional(11.0), text_color());
            y += 33.0;
        }
        y += 7.0;
        section(ui, "ШТАБ АРМИИ", width);
        y += 29.0;
        if w.abilities.hq_rules.is_none() {
            ui.painter().text(egui::pos2(o.x, y), egui::Align2::LEFT_TOP, "Подтверждённые правила HQ 1.19.3 отсутствуют в экспорте.", egui::FontId::proportional(12.0), muted());
        } else {
            let b = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 28.0));
            if ui.allocate_rect(b, egui::Sense::click()).clicked() { actions.push(CmdAction::AssignHq); }
            ui.painter().rect_filled(b, 2.0, egui_theme::ROW);
            ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, "Выделенную дивизию назначить штабом", egui::FontId::proportional(11.0), text_color());
            y += 34.0;
            let h = w.abilities.headquarters.values().find(|h| h.army == id).cloned();
            if ui.allocate_rect(egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 28.0)), egui::Sense::click()).clicked() {
                actions.push(CmdAction::DeployHq);
            }
            ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 28.0)), 2.0, egui_theme::ROW);
            ui.painter().text(egui::pos2(o.x, y), egui::Align2::LEFT_TOP, "Развернуть штаб из своего шаблона", egui::FontId::proportional(11.0), text_color());
            y += 34.0;
            if let Some(h) = h {
                let b = egui::Rect::from_min_size(egui::pos2(o.x, y), egui::vec2(width, 28.0));
                if ui.allocate_rect(b, egui::Sense::click()).clicked() { actions.push(CmdAction::ToggleHqAuto(h.division, h.automatic)); }
                ui.painter().rect_filled(b, 2.0, if h.automatic { egui_theme::ROW } else { egui_theme::BASE });
                ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, if h.automatic { "HQ: авто · переключить" } else { "HQ: ручной · переключить" }, egui::FontId::proportional(11.0), text_color());
                y += 34.0;
                ui.painter().text(egui::pos2(o.x, y), egui::Align2::LEFT_TOP, format!("Расстояние до фронта: {} км", h.distance_km.map_or_else(|| "?".into(), |d| format!("{d:.1}"))), egui::FontId::proportional(12.0), text_color());
            }
        }
    });

    for action in actions {
        apply_action(action, tag, w, view, world, production, province);
    }
}
