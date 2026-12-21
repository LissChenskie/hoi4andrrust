//! HOI4-style command tiles for the selected formations.
//!
//! The original game keeps selection, order tools and army navigation in one
//! compact strip at the bottom of the unit panel. The same strip is used by
//! the desktop inspector and by the touch layout, with large enough hit areas
//! for a phone screen.

use crate::{
    army_ui::ArmyView, battle_plan_ui::Tool, hoi_ui as ui, ui_icons::Icon, warfare::Warfare,
    world::World,
};
use vulkan::prelude::*;

#[derive(Clone, Copy)]
enum Action {
    Select,
    Frame,
    Attack,
    Defend,
    Blitz,
    Strategic,
    Stop,
    Army,
}

struct Tile {
    title: &'static str,
    icon: &'static str,
    action: Action,
    hint: &'static str,
}

const TILES: [Tile; 8] = [
    Tile {
        title: "Выбор",
        icon: "selection",
        action: Action::Select,
        hint: "Касание выбирает дивизию; повтор добавляет ещё одну",
    },
    Tile {
        title: "Рамка",
        icon: "area_defense",
        action: Action::Frame,
        hint: "Протяните рамку, чтобы выделить несколько дивизий",
    },
    Tile {
        title: "Атака",
        icon: "attack",
        action: Action::Attack,
        hint: "Выберите провинцию атаки на карте",
    },
    Tile {
        title: "Оборона",
        icon: "defend",
        action: Action::Defend,
        hint: "Нарисуйте линию обороны",
    },
    Tile {
        title: "Прорыв",
        icon: "blitz",
        action: Action::Blitz,
        hint: "Нарисуйте направление прорыва",
    },
    Tile {
        title: "Переброска",
        icon: "strategic",
        action: Action::Strategic,
        hint: "Выберите провинцию стратегической переброски",
    },
    Tile {
        title: "Стоп",
        icon: "stop",
        action: Action::Stop,
        hint: "Остановить приказы выделенных дивизий",
    },
    Tile {
        title: "Армия",
        icon: "tab",
        action: Action::Army,
        hint: "Открыть панель армии и командующего",
    },
];

fn active(tile: &Tile, view: &ArmyView) -> bool {
    match tile.action {
        Action::Select => view.touch_add,
        Action::Frame => view.touch_box,
        Action::Attack => view.touch_move && !view.strategic && !view.support_attack,
        Action::Strategic => view.strategic && view.touch_move,
        Action::Army => view.open,
        _ => false,
    }
}

fn apply(action: Action, world: &World, tag: &str, w: &mut Warfare, view: &mut ArmyView) {
    match action {
        Action::Select => {
            view.touch_add = !view.touch_add;
            view.touch_move = false;
            view.touch_box = false;
            view.notice = "Выбор дивизий".into();
        }
        Action::Frame => {
            view.touch_box = !view.touch_box;
            view.touch_move = false;
            view.notice = "Выделение рамкой".into();
        }
        Action::Attack => {
            view.touch_move = true;
            view.strategic = false;
            view.support_attack = false;
            view.touch_box = false;
            view.notice = "Атака: выберите провинцию на карте".into();
        }
        Action::Defend => crate::battle_plan_ui::begin_tool(view, w, tag, Tool::Fallback),
        Action::Blitz => crate::battle_plan_ui::begin_tool(view, w, tag, Tool::Spearhead),
        Action::Strategic => {
            view.strategic = true;
            view.touch_move = true;
            view.touch_box = false;
            view.notice = "Переброска: выберите провинцию на карте".into();
        }
        Action::Stop => {
            view.notice =
                crate::army_controls::stop_selection(w, world, tag, &view.selected).message();
        }
        Action::Army => {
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

/// Draw the bottom order strip. Returns true when a tile was pressed.
///
/// `tap` is the release point from the shared touch gesture; `None` means the
/// caller is using the desktop mouse and each tile handles its own click.
pub fn draw(
    world: &World,
    tag: &str,
    w: &mut Warfare,
    view: &mut ArmyView,
    rect: Rect,
    tap: Option<Vec2>,
) -> bool {
    if rect.w <= 8.0 || rect.h <= 8.0 {
        return false;
    }
    let gap = 4.0;
    let cell_w = (rect.w - gap * 3.0) / 4.0;
    let cell_h = (rect.h - gap) / 2.0;
    let mut pressed = false;
    for (i, tile) in TILES.iter().enumerate() {
        let r = Rect::new(
            rect.x + (i % 4) as f32 * (cell_w + gap),
            rect.y + (i / 4) as f32 * (cell_h + gap),
            cell_w,
            cell_h,
        );
        let on = active(tile, view);
        ui::row_bg(r, on, false);
        let clicked = tap.is_some_and(|p| r.contains(p))
            || ui::inside(r) && is_mouse_button_pressed(MouseButton::Left);
        let image = Rect::new(
            r.x + 4.0,
            r.y + 3.0,
            (r.w - 8.0).max(1.0),
            (r.h - 17.0).max(1.0),
        );
        if !crate::hoi_assets::command_icon(tile.icon, image) {
            crate::ui_icons::draw(
                Icon::Army,
                image,
                if on { ui::GOLD } else { ui::MUTED },
            );
        }
        ui::label(
            tile.title,
            Rect::new(r.x, r.bottom() - 14.0, r.w, 13.0),
            10.0,
            if on { ui::GOLD } else { ui::TEXT },
        );
        ui::tooltip(r, tile.title, tile.hint);
        if clicked {
            apply(tile.action, world, tag, w, view);
            pressed = true;
        }
    }
    pressed
}
