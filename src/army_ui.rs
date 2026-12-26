//! Army view state and map bounds. All orders go through the campaign model.
use crate::warfare::Warfare;
use crate::world::World;
use vulkan::prelude::*;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Divisions,
    Command,
    Templates,
    Recruitment,
    Equipment,
    Battles,
    BattleDetails,
    Data,
}
#[derive(Debug, Default)]
pub struct ArmyView {
    pub open: bool,
    pub orders_enabled: bool,
    pub selected: BTreeSet<u64>,
    pub map_drag: Option<crate::army_controls::Drag>,
    pub pan_last: Option<Vec2>,
    pub right_down: Option<Vec2>,
    pub strategic: bool,
    pub support_attack: bool,
    pub touch_add: bool,
    pub touch_box: bool,
    pub touch_move: bool,
    pub touch_ui: bool,
    pub mobile: crate::mobile_army_ui::MobileView,
    pub pending_order: Option<crate::battle_plan_ui::PendingOrder>,
    pub confirm_drawing: bool,
    pub toolbar_gesture: crate::army_touch::Gesture,
    pub selected_army: Option<crate::command::ArmyId>,
    pub selected_front: Option<crate::frontline::FrontId>,
    pub selected_plan: Option<crate::operations::PlanId>,
    pub plan_advanced: bool,
    pub draw_new_front: bool,
    pub order_map: crate::battle_plan_render::OrderMap,
    pub order_hover: Option<crate::battle_plan_render::OrderRef>,
    pub selected_order: Option<crate::battle_plan_render::OrderRef>,
    pub order_handle: Option<crate::battle_plan_render::Handle>,
    pub group_orders: bool,
    pub ability_marshal: bool,
    pub name_target: u8,
    pub group_choice: usize,
    pub command_touch_last: Option<Vec2>,
    pub line_preview: Vec<u32>,
    pub line_preview_end: Option<u32>,
    pub plan_tool: Option<crate::battle_plan_ui::Tool>,
    pub front_start: Option<crate::frontline::FrontEdge>,
    pub front_hover: Option<crate::frontline::FrontEdge>,
    pub front_preview_end: Option<crate::frontline::FrontEdge>,
    pub front_preview: Vec<crate::frontline::FrontEdge>,
    pub army_scroll: f32,
    pub hierarchy_scroll: usize,
    pub hierarchy_collapsed: bool,
    pub commander_picker: Option<bool>,
    pub command_scroll: usize,
    pub edit_army_name: bool,
    pub army_name: String,
    pub(crate) page: Page,
    pub(crate) scroll: usize,
    pub(crate) selection_scroll: usize,
    pub designer: crate::division_designer_ui::DesignerView,
    pub notice: String,
    pub deployment_province: Option<u32>,
    pub deployment_pick: bool,
    pub recruit_template: usize,
    pub recruit_scroll: usize,
    pub battle_id: Option<u64>,
    pub battle_scroll: usize,
    pub(crate) model: usize,
    pub(crate) battle: usize,
    pub(crate) trace: usize,
}
impl ArmyView {
    pub fn cancel_tool(&mut self) {
        self.plan_tool = None;
        self.pending_order = None;
        self.confirm_drawing = false;
        self.order_handle = None;
        self.plan_advanced = false;
        self.front_start = None;
        self.front_hover = None;
        self.front_preview.clear();
        self.front_preview_end = None;
        self.line_preview.clear();
        self.line_preview_end = None;
    }
    pub fn sync_selection(&mut self, w: &Warfare) {
        let previous = self.selected_army;
        let armies: BTreeSet<_> = self
            .selected
            .iter()
            .filter_map(|id| w.command.membership.get(id).copied())
            .collect();
        self.selected_army = if armies.len() == 1 {
            armies.first().copied()
        } else {
            None
        };
        if previous != self.selected_army {
            self.selected_front = None;
            self.selected_plan = None;
            self.selected_order = None;
        }
    }
    pub fn ensure_army(&mut self, tag: &str, w: &mut Warfare) -> Result<u64, String> {
        let army = crate::army_command_ui::selected_army(self, w)
            .filter(|id| w.command.armies.get(id).is_some_and(|a| a.country == tag));
        let id = if let Some(id) = army {
            id
        } else {
            if self.selected.is_empty() {
                return Err("Сначала выделите дивизии на карте".into());
            }
            w.create_army(tag, &self.selected.iter().copied().collect::<Vec<_>>(), "")?
        };
        self.selected_army = Some(id);
        if self.selected.is_empty() {
            self.selected = w.command.members(id).collect();
        }
        Ok(id)
    }
    pub fn show_army(&mut self, id: u64, w: &Warfare) {
        self.cancel_tool();
        let changed = self.selected_army != Some(id);
        self.selected_army = Some(id);
        self.selected = w.command.members(id).collect();
        if changed {
            self.selected_front = None;
            self.selected_plan = None;
            self.selected_order = None;
        }
        self.open = false;
    }
    pub fn show_command(&mut self, picker: bool) {
        self.cancel_tool();
        self.open = true;
        self.page = Page::Command;
        self.army_scroll = 0.0;
        self.commander_picker = picker.then_some(false);
        self.mobile.advanced = false;
        self.mobile.page = crate::mobile_army_ui::MobilePage::Army;
        self.mobile.scroll = 0.0;
    }
    pub fn show_recruitment(&mut self) {
        self.open = true;
        self.page = Page::Recruitment;
    }
    pub fn show_battle(&mut self, id: u64, w: &Warfare) {
        self.cancel_tool();
        self.open = true;
        self.page = Page::BattleDetails;
        self.battle_id = Some(id);
        self.battle = w.battles.keys().position(|b| *b == id).unwrap_or(0);
        self.trace = 0;
        self.battle_scroll = 0;
    }
    pub fn show_battle_log(&mut self, id: u64, w: &Warfare) {
        self.battle = w.battles.keys().position(|b| *b == id).unwrap_or(0);
        self.page = Page::Battles;
    }
    pub fn navigation_panel(&self) -> crate::campaign_ui::Panel {
        match self.page {
            Page::Recruitment | Page::Templates => crate::campaign_ui::Panel::Recruitment,
            Page::Command
                if !self.mobile.advanced
                    && self.mobile.page == crate::mobile_army_ui::MobilePage::Logistics =>
            {
                crate::campaign_ui::Panel::Air
            }
            Page::Command => crate::campaign_ui::Panel::Officer,
            _ => crate::campaign_ui::Panel::Army,
        }
    }

    pub fn show_template(&mut self, index: usize) {
        self.open = true;
        self.page = Page::Templates;
        self.designer.template_index = index;
        self.designer.draft = None;
    }
    pub fn orders_visible(&self) -> bool {
        self.orders_enabled
            && self.selected_army.is_some()
            && (!self.open
                || self.page == Page::Divisions
                || (self.page == Page::Command && self.mobile.advanced))
    }
    pub fn text_input_active(&self) -> bool {
        self.open
            && ((self.page == Page::Command && self.edit_army_name)
                || (self.page == Page::Templates && self.designer.name_active))
    }
    pub fn close(&mut self) {
        self.open = false;
        self.cancel_tool();
        self.map_drag = None;
        self.pan_last = None;
        self.right_down = None;
    }
}
pub fn bounds(view: &ArmyView) -> Rect {
    let mut r = crate::ui_layout::Layout::current().primary();
    if view.orders_visible() {
        r.h = (crate::battle_plan_ui::toolbar_bounds().y - 46.0 - r.y).max(100.0);
    }
    // The division template editor needs an actual grid, equipment list and
    // inspection pane. Do not squeeze these into the narrow army sidebar.
    if view.page == Page::Templates && view.open {
        r.w = (screen_width() - 10.0).min(1140.0).max(1.0);
    }
    r
}
pub fn is_over_panel(point: Vec2, view: &ArmyView) -> bool {
    interactive_bounds(view).is_some_and(|r| r.contains(point))
}
pub fn interactive_bounds(view: &ArmyView) -> Option<Rect> {
    if view.plan_tool.is_some() && !view.open {
        return None;
    }
    if !view.open
        && !view.selected.is_empty()
        && (view.touch_ui || screen_width() < 760.0 || screen_height() < 600.0)
    {
        return Some(Rect::new(
            0.0,
            crate::ui_layout::Layout::current().top,
            310.0f32.min(screen_width() - 10.0),
            210.0,
        ));
    }
    if view.open {
        Some(bounds(view))
    } else if !view.selected.is_empty() {
        Some(Rect::new(
            0.0,
            crate::ui_layout::Layout::current().top,
            (screen_width() - 10.0).min(310.0).max(1.0),
            ((if view.orders_visible() {
                crate::battle_plan_ui::toolbar_bounds().y - 46.0
            } else {
                screen_height() - crate::ui_layout::Layout::current().bottom - 4.0
            }) - crate::ui_layout::Layout::current().top)
                .max(120.0),
        ))
    } else {
        None
    }
}
pub fn issue_order(
    view: &mut ArmyView,
    w: &mut Warfare,
    world: &World,
    tag: &str,
    province: u32,
    append: bool,
) {
    if view.support_attack
        || is_key_down(KeyCode::LeftControl)
        || is_key_down(KeyCode::RightControl)
    {
        let mut report = crate::army_controls::OrderReport::default();
        for id in view.selected.clone() {
            match w.support_attack(tag, &[id], province, world) {
                Ok(_) => report.accepted += 1,
                Err(e) => report.errors.push(e),
            }
        }
        view.notice = report.message();
        return;
    }
    let report = crate::army_controls::order_selection(
        w,
        world,
        tag,
        &view.selected,
        province,
        view.strategic,
        append,
    );
    view.notice = report.message();
}
#[cfg(test)]
mod interactions {
    use super::*;
    #[test]
    fn selecting_a_division_changes_the_army_context_and_opening_panels_cancels_drawing() {
        let (_, mut w) = crate::frontline::tests::scenario();
        let first = w.create_army("A", &[1, 2], "First").unwrap();
        let second = w.create_army("A", &[3, 4], "Second").unwrap();
        let mut view = ArmyView::default();
        view.show_army(first, &w);
        assert_eq!(view.selected, BTreeSet::from([1, 2]));
        view.selected = BTreeSet::from([3]);
        view.sync_selection(&w);
        assert_eq!(view.selected_army, Some(second));
        view.selected = BTreeSet::from([12]);
        assert_eq!(crate::army_command_ui::selected_army(&view, &w), None);
        view.plan_tool = Some(crate::battle_plan_ui::Tool::Spearhead);
        view.line_preview = vec![17, 18];
        view.close();
        assert!(view.plan_tool.is_none());
        assert!(view.line_preview.is_empty());
        view.show_recruitment();
        assert_eq!(
            view.navigation_panel(),
            crate::campaign_ui::Panel::Recruitment
        );
        view.show_command(true);
        assert_eq!(view.navigation_panel(), crate::campaign_ui::Panel::Officer);
        assert_eq!(view.commander_picker, Some(false));
    }
}
