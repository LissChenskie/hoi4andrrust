//! egui orders toolbar for the army command UI.
//! Mirrors the legacy toolbar bounds; each button maps to
//! `battle_plan_ui::apply_tool` / `confirm_pending` / `cancel_tool`.

use crate::army_ui::ArmyView;
use crate::battle_plan_ui::{self, apply_tool, confirm_pending};
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;

const ACTIONS: [&str; 22] = [
    "Фронт",
    "Наступление",
    "Прорыв",
    "Оборона",
    "Область",
    "▶ Начать",
    "■ Остановить",
    "Режим",
    "К плану",
    "Исключить",
    "Следующий план",
    "Удалить",
    "Начало фронта",
    "Конец фронта",
    "Разделить фронт",
    "Слить фронты",
    "Резерв +",
    "Резерв −",
    "Удалить фронт",
    "Изменить цель",
    "Группа армий",
    "Новый участок",
];

pub fn draw(
    ctx: &egui::Context,
    view: &mut ArmyView,
    w: &mut Warfare,
    world: &World,
    tag: &str,
) {
    if !view.orders_visible() {
        return;
    }
    // Same early return as the legacy toolbar: an army must be selected.
    if view
        .selected_army
        .filter(|id| w.command.armies.get(id).is_some_and(|a| a.country == tag))
        .is_none()
    {
        return;
    }
    if view.pending_order.is_some() {
        let r = battle_plan_ui::toolbar_bounds();
        let rect = egui::Rect::from_min_size(
            egui::pos2(r.x, r.y),
            egui::vec2(r.w, r.h),
        );
        egui::Area::new("egui:orders_pending".into())
            .fixed_pos(rect.min)
            .constrain_to(rect)
            .show(ctx, |ui| {
                ui.label("Приказ ожидает подтверждения");
                if ui.button("Отмена".to_string()).clicked() {
                    view.cancel_tool();
                }
                if ui.button("Изменить ризунок".to_string()).clicked() {
                    view.pending_order = None;
                }
                if ui.button("Подтвердить".to_string()).clicked() {
                    if let Err(e) = confirm_pending(view, w, world, tag) {
                        view.notice = e;
                    }
                }
            });
        return;
    }
    if view.plan_tool.is_some() {
        let r = battle_plan_ui::toolbar_bounds();
        let rect = egui::Rect::from_min_size(
            egui::pos2(r.x, r.y),
            egui::vec2(r.w, r.h),
        );
        egui::Area::new("egui:orders_drawing".into())
            .fixed_pos(rect.min)
            .constrain_to(rect)
            .show(ctx, |ui| {
                if ui.button("Отмена".to_string()).clicked() {
                    view.cancel_tool();
                }
            });
        return;
    }
    let r = battle_plan_ui::toolbar_bounds();
    let rect = egui::Rect::from_min_size(
        egui::pos2(r.x, r.y),
        egui::vec2(r.w, r.h),
    );
    egui::Area::new("egui:orders".into())
        .fixed_pos(rect.min)
        .constrain_to(rect)
        .show(ctx, |ui| {
            for (i, label) in ACTIONS.iter().enumerate() {
                if ui.button(label.to_string()).clicked() {
                    let _ = apply_tool(i, view, w, world, tag);
                }
            }
        });
}
