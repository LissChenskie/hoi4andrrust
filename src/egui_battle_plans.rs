//! Open-source `egui` battle plan overlay: front lines, offensive arrows,
//! animated march markers, selection handles and drawn previews.

use crate::army_ui::ArmyView;
use crate::battle_plan_render::{
    self, OrderRef,
};
use crate::egui_common::show_area;
use crate::operations::Activation;
use crate::warfare::Warfare;
use crate::world::World;
use crate::battle_plan_ui;
use vulkan::egui as egui;
use vulkan::prelude::*;

fn ecolor(c: Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(
        (c.r.clamp(0.0, 1.0) * 255.0) as u8,
        (c.g.clamp(0.0, 1.0) * 255.0) as u8,
        (c.b.clamp(0.0, 1.0) * 255.0) as u8,
        (c.a.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn ep(p: Vec2, o: egui::Pos2) -> egui::Pos2 {
    egui::pos2(p.x - o.x, p.y - o.y)
}

fn estroke(
    painter: &egui::Painter,
    path: &[Vec2],
    width: f32,
    color: egui::Color32,
    o: egui::Pos2,
) {
    battle_plan_render::stroke_with(path, width, |a, b, c| {
        painter.add(egui::Shape::convex_polygon(
            vec![ep(a, o), ep(b, o), ep(c, o)],
            color,
            egui::Stroke::NONE,
        ));
    });
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ctx: &egui::Context,
    world: &World,
    w: &Warfare,
    view: &mut ArmyView,
    tag: Option<&str>,
    source: Rect,
    area: Rect,
    paused: bool,
) {
    if let Some(tag) = tag {
        view.order_map.sync(world, w, tag);
    }
    show_area(ctx, "egui:battle_plans", area, |ui| {
        let o = ui.cursor().min;
        let p = ui.painter();
        let screen_path = |path: &[Vec2]| battle_plan_render::screen_path(world, path, source, area);
        let time = get_time();
        if tag.is_some() {
            for shape in &view.order_map.shapes {
                let Some(army) = w.command.armies.get(&shape.army) else {
                    continue;
                };
                let base = Color::from_rgba(army.color[0], army.color[1], army.color[2], 255);
                let editing = view.order_handle.is_some_and(|h| h.order == shape.order)
                    || match shape.order {
                        OrderRef::Front(id) => {
                            view.selected_front == Some(id)
                                && view.plan_tool == Some(battle_plan_ui::Tool::Front)
                                && !view.draw_new_front
                                && !view.front_preview.is_empty()
                        }
                        OrderRef::Plan(id) => {
                            view.selected_plan == Some(id)
                                && matches!(
                                    view.plan_tool,
                                    Some(
                                        battle_plan_ui::Tool::Offensive
                                            | battle_plan_ui::Tool::Spearhead
                                            | battle_plan_ui::Tool::EditPlan
                                    )
                                )
                                && !view.line_preview.is_empty()
                        }
                    };
                if editing {
                    continue;
                }
                let selected = match shape.order {
                    OrderRef::Front(id) => view.selected_front == Some(id),
                    OrderRef::Plan(id) => view.selected_plan == Some(id),
                };
                let hovered = view.order_hover == Some(shape.order);
                if let OrderRef::Plan(id) = shape.order {
                    let Some(plan) = w.plans.plans.get(&id) else {
                        continue;
                    };
                    if plan.activation == Activation::Completed && !selected {
                        continue;
                    }
                    let active = plan.activation == Activation::Executing;
                    let color = if active {
                        Color::new(
                            (base.r + 0.18).min(1.0),
                            (base.g + 0.18).min(1.0),
                            (base.b + 0.12).min(1.0),
                            1.0,
                        )
                    } else if plan.activation == Activation::Paused {
                        muted_color()
                    } else {
                        base
                    };
                    let ec = ecolor(color);
                    let phase = battle_plan_render::animation_phase(plan.activation, paused, time);
                    for path in &shape.paths {
                        let pts = screen_path(path);
                        if pts.len() == 1 {
                            p.circle_stroke(
                                ep(pts[0], o),
                                10.0,
                                egui::Stroke::new(3.0_f32, ec),
                            );
                        } else {
                            estroke(
                                p,
                                &pts,
                                if selected || hovered { 17.0 } else { 13.0 },
                                ecolor(Color::new(0.02, 0.04, 0.04, 0.85)),
                                o,
                            );
                            estroke(
                                p,
                                &pts,
                                if selected || hovered { 12.0 } else { 8.0 },
                                ecolor(Color::new(color.r, color.g, color.b, 0.55)),
                                o,
                            );
                            let mut d = phase;
                            while d < battle_plan_render::length(&pts) {
                                let (q, t) = battle_plan_render::sample(&pts, d);
                                let n = vec2(-t.y, t.x);
                                p.line_segment(
                                    [ep(q - n * 5.0 - t * 3.0, o), ep(q + n * 5.0 + t * 3.0, o)],
                                    egui::Stroke::new(2.0_f32, ec),
                                );
                                d += 28.0;
                            }
                        }
                    }
                    for path in &shape.arrows {
                        let pts = screen_path(path);
                        let total = battle_plan_render::length(&pts);
                        if total < 8.0 {
                            continue;
                        }
                        let width = (total * 0.18).clamp(
                            12.0,
                            if plan.order_type == crate::operations::OrderType::Spearhead {
                                18.0
                            } else {
                                34.0
                            },
                        );
                        let (tip, t) = battle_plan_render::sample(&pts, total);
                        let n = vec2(-t.y, t.x);
                        let head = (width * 1.3).min(total * 0.4);
                        let body = battle_plan_render::prefix(&pts, total - head);
                        estroke(
                            p,
                            &body,
                            width + 4.0,
                            ecolor(Color::new(0.01, 0.025, 0.025, 0.8)),
                            o,
                        );
                        estroke(
                            p,
                            &body,
                            width,
                            ecolor(Color::new(color.r, color.g, color.b, 0.65)),
                            o,
                        );
                        p.add(egui::Shape::convex_polygon(
                            vec![
                                ep(tip + t * 2.0, o),
                                ep(tip - t * (head + 2.0) + n * (width + 2.0), o),
                                ep(tip - t * (head + 2.0) - n * (width + 2.0), o),
                            ],
                            ecolor(Color::new(0.01, 0.025, 0.025, 0.8)),
                            egui::Stroke::NONE,
                        ));
                        p.add(egui::Shape::convex_polygon(
                            vec![
                                ep(tip, o),
                                ep(tip - t * head + n * width, o),
                                ep(tip - t * head - n * width, o),
                            ],
                            ecolor(Color::new(color.r, color.g, color.b, 0.65)),
                            egui::Stroke::NONE,
                        ));
                        let mut d = phase + 10.0;
                        while d < total - head * 0.6 {
                            let (q, t) = battle_plan_render::sample(&pts, d);
                            let mc = if active { egui::Color32::WHITE } else { ec };
                            battle_plan_render::marker_with(q, t, width * 0.24, |a, b| {
                                p.line_segment(
                                    [ep(a, o), ep(b, o)],
                                    egui::Stroke::new(2.2_f32, mc),
                                );
                            });
                            d += 28.0;
                        }
                    }
                    if selected || active || hovered {
                        let mut a = screen_path(&[shape.label])[0] + vec2(10.0, -65.0);
                        let title = format!(
                            "{} · {} #{}{}",
                            plan.activation.label(),
                            plan.order_type.label(),
                            id,
                            if active && paused { " · ПАУЗА" } else { "" }
                        );
                        let tw = (crate::measure_ui_text(&title, 12).width + 14.0).min(area.w - 10.0);
                        a.x = a.x.clamp(
                            area.x + 5.0,
                            (area.right() - tw - if area.w >= 760.0 { 220.0 } else { 5.0 })
                                .max(area.x + 5.0),
                        );
                        let box_r = egui::Rect::from_min_size(
                            ep(a, o),
                            egui::vec2(tw, 23.0),
                        );
                        p.rect_filled(
                            box_r,
                            2.0,
                            egui::Color32::from_rgba_unmultiplied(5, 10, 10, 230),
                        );
                        p.text(
                            box_r.min + egui::vec2(5.0, 3.0),
                            egui::Align2::LEFT_TOP,
                            &title,
                            egui::FontId::proportional(12.0),
                            ec,
                        );
                    }
                } else {
                    for (index, path) in shape.paths.iter().enumerate() {
                        let pts = screen_path(path);
                        estroke(
                            p,
                            &pts,
                            if selected || hovered { 9.0 } else { 7.0 },
                            egui::Color32::BLACK,
                            o,
                        );
                        estroke(
                            p,
                            &pts,
                            if selected || hovered { 5.0 } else { 3.0 },
                            ecolor(base),
                            o,
                        );
                        let mut d = 10.0;
                        while d < battle_plan_render::length(&pts) {
                            let (q, t) = battle_plan_render::sample(&pts, d);
                            let n = vec2(-t.y, t.x) * shape.signs[index];
                            p.add(egui::Shape::convex_polygon(
                                vec![ep(q - t * 3.5, o), ep(q + t * 3.5, o), ep(q + n * 8.0, o)],
                                ecolor(base),
                                egui::Stroke::NONE,
                            ));
                            d += 22.0;
                        }
                    }
                }
                if (selected || hovered) && matches!(shape.order, OrderRef::Front(_)) {
                    let a = screen_path(&[shape.label])[0] + vec2(12.0, 8.0);
                    let count = w.command.members(shape.army).count();
                    let title = format!("{} · {} див. · ФРОНТ", army.name, count);
                    let tw = crate::measure_ui_text(&title, 11).width + 12.0;
                    let box_r = egui::Rect::from_min_size(ep(a, o), egui::vec2(tw, 21.0));
                    p.rect_filled(
                        box_r,
                        2.0,
                        egui::Color32::from_rgba_unmultiplied(5, 10, 10, 230),
                    );
                    p.text(
                        box_r.min + egui::vec2(4.0, 2.0),
                        egui::Align2::LEFT_TOP,
                        &title,
                        egui::FontId::proportional(11.0),
                        ecolor(base),
                    );
                }
                if selected {
                    for h in &shape.handles {
                        let pt = ep(battle_plan_render::handle_screen(world, h, source, area), o);
                        p.circle_filled(pt, 7.0, egui::Color32::BLACK);
                        p.circle_stroke(pt, 5.0, egui::Stroke::new(2.0_f32, egui::Color32::WHITE));
                    }
                }
            }
        }
        let project = |x: u32, y: u32| {
            vec2(
                area.x + (x as f32 - source.x) / source.w * area.w,
                area.y + (y as f32 - source.y) / source.h * area.h,
            )
        };
        for edge in view.front_preview.iter().copied().chain(view.front_hover) {
            for s in world
                .geography
                .border_segments
                .get(&edge.key())
                .into_iter()
                .flatten()
            {
                let a = ep(project(s[0], s[1]), o);
                let b = ep(project(s[2], s[3]), o);
                p.line_segment([a, b], egui::Stroke::new(6.0_f32, egui::Color32::BLACK));
                p.line_segment([a, b], egui::Stroke::new(3.0_f32, egui::Color32::WHITE));
            }
        }
        for seg in view.line_preview.windows(2) {
            if let Some((a, b)) = crate::army_controls::project(world, seg[0], source, area)
                .zip(crate::army_controls::project(world, seg[1], source, area))
            {
                p.line_segment(
                    [ep(a, o), ep(b, o)],
                    egui::Stroke::new(8.0_f32, egui::Color32::BLACK),
                );
                p.line_segment(
                    [ep(a, o), ep(b, o)],
                    egui::Stroke::new(4.0_f32, egui::Color32::WHITE),
                );
            }
        }
    });
}

fn muted_color() -> Color {
    crate::hoi_ui::MUTED
}
