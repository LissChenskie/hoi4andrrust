//! HOI4-inspired production management window. All values and controls are
//! backed by real daily simulation in production.rs. Artwork is procedural.
use crate::production::Equipment;
use vulkan::prelude::*;

#[derive(Debug, Default)]
pub struct ProductionView {
    pub open: bool,
    pub selected_line: Option<u64>,
    pub selected_equipment: Option<Equipment>,
    pub catalogue_open: bool,
    pub catalogue_scroll: usize,
    pub switch_target: Option<u64>,
    pub scroll: usize,
    pub notice: String,
    pub drag_source: Option<u64>,
}

impl ProductionView {
    pub fn close(&mut self) {
        self.open = false;
        self.catalogue_open = false;
        self.drag_source = None;
    }
}

pub fn bounds() -> Rect {
    let layout = crate::ui_layout::Layout::current();
    let mut rect = layout.primary();
    if !layout.compact {
        rect.w = (layout.width * 0.67)
            .clamp(540.0, 920.0)
            .min(layout.width - 10.0);
    }
    rect
}

pub fn is_over_panel(point: Vec2, view: &ProductionView) -> bool {
    view.open && bounds().contains(point)
}

pub(crate) fn belongs(e: &crate::military_model::EquipmentDefinition, category: Equipment) -> bool {
    match category {
        Equipment::InfantryKit => e.archetype.contains("infantry"),
        Equipment::SupportKit => e.archetype.contains("support"),
        Equipment::Truck => e.archetype.contains("motorized") || e.archetype.contains("mechanized"),
        Equipment::Aircraft => crate::air_warfare::is_aircraft(e),
        Equipment::FieldEquipment => {
            e.archetype.contains("artillery")
                || e.archetype.contains("anti_tank")
                || e.archetype.contains("anti_air")
                || e.archetype.contains("tank")
        }
    }
}

pub(crate) fn default_model(
    military: &crate::warfare::Warfare,
    tag: &str,
    category: Equipment,
) -> Option<String> {
    let army = military.countries.get(tag)?;
    military
        .catalogue
        .equipment
        .values()
        .filter(|e| {
            military
                .catalogue
                .equipment_available(&e.id, &army.modifiers)
                && e.cost > 0.0
        })
        .filter(|e| belongs(e, category))
        .max_by_key(|e| (e.year, &e.id))
        .map(|e| e.id.clone())
}
