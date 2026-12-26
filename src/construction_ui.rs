//! The independent construction-screen view. Mimics the UX hierarchy of
//! HOI4 (queue on left, building palette on right) without copying game art.
use crate::construction::{BuildingType, ProjectRef};
use vulkan::prelude::*;

pub struct ConstructionView {
    pub open: bool,
    pub selected_building: BuildingType,
    pub focused_state: Option<u32>,
    pub first_visible_row: usize,
    /// Clicking a building switches from the full queue to map placement.
    pub map_placement: bool,
    /// Active queue-icon drag (also works with a touch pointer).
    pub dragging_project: Option<ProjectRef>,
}

impl Default for ConstructionView {
    fn default() -> Self {
        Self {
            open: false,
            selected_building: BuildingType::CivilianFactory,
            focused_state: None,
            first_visible_row: 0,
            map_placement: false,
            dragging_project: None,
        }
    }
}

impl ConstructionView {
    pub fn close(&mut self) {
        self.open = false;
        self.map_placement = false;
        self.dragging_project = None;
    }
}

pub fn bounds(_view: &ConstructionView) -> Rect {
    crate::ui_layout::Layout::current().primary()
}

pub fn is_over_panel(point: Vec2, view: &ConstructionView) -> bool {
    view.open && bounds(view).contains(point)
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, y, w.max(1.0), h.max(1.0))
}

/// Key of the locally imported HOI4 building icon for this construction type.
pub(crate) fn building_icon_key(building: BuildingType) -> &'static str {
    match building {
        BuildingType::CivilianFactory => "civilian",
        BuildingType::MilitaryFactory => "military",
        BuildingType::Dockyard => "dockyard",
        BuildingType::Infrastructure => "infrastructure",
        BuildingType::SyntheticRefinery => "refinery",
        BuildingType::FuelSilo => "silo",
        BuildingType::RocketSite => "rocket",
        BuildingType::NuclearReactor => "reactor",
    }
}
