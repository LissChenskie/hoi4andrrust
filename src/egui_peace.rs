//! Open-source `egui` peace-conference interface.

use crate::egui_common::{
    backdrop, gold, muted, section, show_area, text_color, truncate, window_frame,
};
use crate::egui_theme;
use crate::peace::{ConferencePhase, PeaceAction, PeaceSystem};
use crate::peace_ui::PeaceView;
use crate::ui_layout::Layout;
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::egui as egui;
use vulkan::prelude::*;
use std::collections::BTreeSet;

pub fn draw(
    ctx: &egui::Context,
    system: &mut PeaceSystem,
    world: &mut World,
    military: &mut Warfare,
    player: Option<&str>,
    view: &mut PeaceView,
) {
    egui_theme::style(ctx, Layout::current().compact);
    let Some(player) = player else {
        return;
    };
    let Some(c) = system
        .conferences
        .values()
        .find(|c| {
            c.phase == ConferencePhase::Demands
                && (c.winners.contains(player) || c.losers.contains(player))
        })
        .cloned()
    else {
        return;
    };
    if view.last_conference != Some(c.id) {
        *view = PeaceView {
            last_conference: Some(c.id),
            ..PeaceView::default()
        };
    }
    let wide = screen_width().min(850.0).max(290.0);
    let height = (screen_height() - 40.0).max(300.0);
    let rect = Rect::new((screen_width() - wide) * 0.5, 20.0, wide, height);
    backdrop(ctx, "egui:peace:backdrop", 214);
    let mut close = false;
    show_area(ctx, "egui:peace:frame", rect, |ui| {
        window_frame(ui, rect, "МИРНАЯ КОНФЕРЕНЦИЯ", &mut close);
    });
    if close {
        return;
    }
    let points = c.points.get(player).copied().unwrap_or(0);
    let used = c.spent.get(player).copied().unwrap_or(0);
    let header = Rect::new(rect.x + 12.0, rect.y + 44.0, rect.w - 24.0, 54.0);
    show_area(ctx, "egui:peace:header", header, |ui| {
        ui.label(
            egui::RichText::new(format!(
                "Победители: {}     Проигравшие: {}",
                c.winners.iter().cloned().collect::<Vec<_>>().join(", "),
                c.losers.iter().cloned().collect::<Vec<_>>().join(", ")
            ))
            .size(12.5)
            .color(text_color()),
        );
        ui.label(
            egui::RichText::new(format!(
                "Очки: {} / {}    |    Требований: {}",
                points.saturating_sub(used),
                points,
                c.demands.len()
            ))
            .size(14.0)
            .color(gold()),
        );
    });
    if !c.winners.contains(player) {
        let body = Rect::new(rect.x + 16.0, rect.y + 108.0, rect.w - 32.0, 70.0);
        show_area(ctx, "egui:peace:loser", body, |ui| {
            ui.label(
                egui::RichText::new(
                    "Страна капитулировала. Ожидается раздел территории победителями.",
                )
                .size(14.0)
                .color(muted()),
            );
        });
        return;
    }
    let states: Vec<u32> = world
        .states
        .iter()
        .filter(|(id, s)| {
            s.owner.as_ref().is_some_and(|o| c.losers.contains(o))
                && !c.demands.iter().any(|d| d.state == **id)
        })
        .map(|(id, _)| *id)
        .collect();
    view.selected_states.retain(|id| states.contains(id));

    let list_width = (rect.w * 0.52).max(175.0);
    let left = Rect::new(rect.x + 12.0, rect.y + 104.0, list_width - 18.0, rect.h - 182.0);
    let right = Rect::new(
        rect.x + list_width + 2.0,
        rect.y + 104.0,
        rect.w - list_width - 15.0,
        rect.h - 182.0,
    );
    show_area(ctx, "egui:peace:list", left, |ui| {
        section(ui, "ШТАТЫ ДЛЯ ТРЕБОВАНИЙ", left.w);
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .max_height(left.h - 26.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(left.w);
                for &id in &states {
                    let state = &world.states[&id];
                    let txt = format!(
                        "{} · {} [{}]",
                        id,
                        state.name.as_deref().unwrap_or("Штат"),
                        state.owner.as_deref().unwrap_or("—")
                    );
                    let selected = view.selected_states.contains(&id);
                    if ui
                        .add_sized(
                            [left.w, 31.0],
                            egui::Button::new(truncate(&txt, left.w - 16.0, 12.0))
                                .selected(selected),
                        )
                        .clicked()
                    {
                        if ui.input(|i| i.modifiers.shift) {
                            if !view.selected_states.remove(&id) {
                                view.selected_states.insert(id);
                            }
                        } else {
                            view.selected_states.clear();
                            view.selected_states.insert(id);
                        }
                        view.selected_state = view.selected_states.iter().next().copied();
                    }
                }
            });
    });

    show_area(ctx, "egui:peace:detail", right, |ui| {
        section(ui, "ТРЕБОВАНИЕ", right.w);
        ui.add_space(4.0);
        let Some(state_id) = view.selected_state.filter(|id| states.contains(id)) else {
            ui.label(egui::RichText::new("Выберите штат слева").size(14.0).color(muted()));
            return;
        };
        let rights = system.rights.get(&state_id).cloned().unwrap_or_default();
        let mut recipients = rights
            .cores
            .into_iter()
            .filter(|tag| tag.len() == 3)
            .collect::<Vec<_>>();
        recipients.sort();
        if !recipients.is_empty() {
            view.selected_recipient = view.selected_recipient.min(recipients.len() - 1);
        }
        let recipient = recipients.get(view.selected_recipient).cloned();
        ui.label(
            egui::RichText::new(format!(
                "Штатов выбрано: {} · {}",
                view.selected_states.len(),
                view.selected_states
                    .iter()
                    .take(4)
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            ))
            .size(12.5)
            .color(text_color()),
        );
        let note = match recipient.as_deref() {
            Some(t) => {
                let puppet = system.subjects.get(t).is_some()
                    || c.demands.iter().any(|d| {
                        matches!(&d.action, PeaceAction::Puppet { country } if country == t)
                    });
                format!("Получатель: {t}{}", if puppet { " · марионетка" } else { "" })
            }
            None => "Нет core-получателя".into(),
        };
        let all_cores = system
            .rights
            .get(&state_id)
            .map(|r| r.cores.iter().cloned().collect::<Vec<_>>().join(", "))
            .unwrap_or_default();
        ui.label(
            egui::RichText::new(truncate(&note, right.w, 12.0))
                .size(12.0)
                .color(muted()),
        )
        .on_hover_text(format!("Все национальные владельцы: {all_cores}"));
        ui.horizontal(|ui| {
            if ui.small_button("◀").clicked() && !recipients.is_empty() {
                view.selected_recipient =
                    (view.selected_recipient + recipients.len() - 1) % recipients.len();
            }
            if ui.small_button("▶").clicked() && !recipients.is_empty() {
                view.selected_recipient = (view.selected_recipient + 1) % recipients.len();
            }
        });
        let recipient = recipients.get(view.selected_recipient).cloned();
        let choices = [
            ("Аннексировать", Some(PeaceAction::Annex)),
            (
                "Передать владельцу core",
                recipient
                    .clone()
                    .map(|country| PeaceAction::ReturnCore { country }),
            ),
            (
                "Освободить страну",
                recipient
                    .clone()
                    .map(|country| PeaceAction::Liberate { country }),
            ),
            (
                "Создать марионетку",
                recipient.map(|country| PeaceAction::Puppet { country }),
            ),
        ];
        for (label, action) in choices {
            if let Some(action) = action {
                let targets = if view.selected_states.is_empty() {
                    BTreeSet::from([state_id])
                } else {
                    view.selected_states.clone()
                };
                let valid = targets.iter().all(|id| match &action {
                    PeaceAction::Annex => true,
                    PeaceAction::ReturnCore { country }
                    | PeaceAction::Liberate { country }
                    | PeaceAction::Puppet { country } => system.is_core(*id, country),
                });
                let price = if valid {
                    targets.iter().try_fold(0u64, |sum, id| {
                        system
                            .demand_price(world, *id, player, &action)
                            .ok()
                            .and_then(|v| sum.checked_add(v))
                    })
                } else {
                    None
                };
                let title = price.map_or_else(
                    || format!("{label}: нет core на каждом штате"),
                    |n| format!("{label}: {n} очк. ({} шт.)", targets.len()),
                );
                if ui
                    .add_sized(
                        [right.w, 32.0],
                        egui::Button::new(truncate(&title, right.w - 14.0, 12.0)),
                    )
                    .clicked()
                {
                    view.notice = system
                        .submit_demand_batch(world, c.id, player, &targets, action)
                        .map(|n| format!("Штатов {} · -{n} очков", targets.len()))
                        .unwrap_or_else(|e| e);
                    view.selected_states.clear();
                    view.selected_state = None;
                }
            }
        }
    });

    let footer = Rect::new(rect.x + 12.0, rect.bottom() - 80.0, rect.w - 24.0, 72.0);
    show_area(ctx, "egui:peace:footer", footer, |ui| {
        if !view.notice.is_empty() {
            ui.label(
                egui::RichText::new(truncate(&view.notice, footer.w, 12.0))
                    .size(12.0)
                    .color(gold()),
            );
        }
        ui.label(
            egui::RichText::new(
                "Цена и распределение очков — предварительная модель; ставки и ИИ ещё не перенесены.",
            )
            .size(10.0)
            .color(muted()),
        );
        let btn_w = (footer.w - 8.0) * 0.5;
        ui.horizontal(|ui| {
            if ui
                .add_sized([btn_w, 36.0], egui::Button::new("Отменить последнее"))
                .clicked()
            {
                view.notice = system
                    .withdraw_latest_demand(c.id, player)
                    .map(|d| {
                        format!(
                            "Требование по штату {} отменено, {} очков возвращено",
                            d.state, d.price
                        )
                    })
                    .unwrap_or_else(|err| err);
            }
            if ui
                .add_sized([btn_w, 36.0], egui::Button::new("Подписать мир"))
                .clicked()
            {
                view.notice = system
                    .finalize(world, military, c.id)
                    .map(|_| "Мир подписан, границы изменены".into())
                    .unwrap_or_else(|e| e);
                view.selected_state = None;
            }
        });
    });
}
