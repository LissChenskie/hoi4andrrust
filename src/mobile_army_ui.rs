//! State types and cached army projection shared by the `egui` mobile inspector.

use crate::{army_projection, warfare::Warfare};
use vulkan::prelude::*;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum MobilePage {
    #[default]
    Army,
    Armies,
    Logistics,
    Roster,
    Picker(bool),
    Commander(String),
    Trait(String, String),
}

impl MobilePage {
    /// Index of the top tab this page belongs to. Detail pages stay inside
    /// their parent tab so the strip never loses its active highlight.
    pub(crate) fn tab(&self) -> usize {
        match self {
            Self::Army | Self::Commander(_) | Self::Trait(..) => 0,
            Self::Armies => 1,
            Self::Picker(_) => 2,
            Self::Logistics => 3,
            Self::Roster => 4,
        }
    }
}

#[derive(Debug, Default)]
pub struct MobileView {
    pub page: MobilePage,
    pub scroll: f32,
    pub advanced: bool,
    pub air_region: Option<u32>,
    pub air_base: Option<u32>,
    cached_army: Option<(u64, u64, u64, u64, f64, army_projection::ArmyViewModel)>,
}

pub(crate) fn army_model(
    w: &Warfare,
    tag: &str,
    id: u64,
    m: &mut MobileView,
) -> Option<army_projection::ArmyViewModel> {
    let now = get_time();
    let valid = m.cached_army.as_ref().is_some_and(|(a, h, c, p, t, _)| {
        *a == id
            && *h == w.simulated_hours
            && *c == w.command.revision
            && *p == w.plans.revision
            && now - *t < 0.25
    });
    if !valid {
        m.cached_army = army_projection::army(w, tag, id, "russian").ok().map(|vm| {
            (
                id,
                w.simulated_hours,
                w.command.revision,
                w.plans.revision,
                now,
                vm,
            )
        });
    }
    m.cached_army.as_ref().map(|(_, _, _, _, _, vm)| vm.clone())
}
